//! A temporary reader above the live WebView. It has no publishing
//! controls. A tap can only open the corresponding post on X.
use super::{
    BACKGROUND, BLUE, Browser, SLOW_START_SECONDS, Screen, action,
    cache::{MAX_AGE, Media, Post},
    login,
};
use nsh_core::{element::ImageSrc, prelude::*};
use std::{
    rc::Rc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const INK: AdaptiveColor = AdaptiveColor::rgb(0x0f1419, 0xd9d9d9);
const SECONDARY: AdaptiveColor = AdaptiveColor::rgb(0x536471, 0x7c838a);
const RULE: AdaptiveColor = AdaptiveColor::rgb(0xeff3f4, 0x2f3336);
const SURFACE: AdaptiveColor = AdaptiveColor::rgb(0xeff3f4, 0x16181c);

#[derive(Clone, PartialEq)]
pub(super) struct CachedRow {
    pub post: Post,
    pub saved: u64,
    pub avatar: Option<ImageSrc>,
    pub photo: Option<ImageSrc>,
}

// The host-side NSH descriptor has no Android cache.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
#[derive(PartialEq)]
pub(super) enum SavedHome {
    Image(ImageSrc),
    Posts(Vec<CachedRow>),
}

#[derive(Clone, Copy)]
pub(super) struct Preview {
    request: Stored<u64>,
    content: Signal<Option<Rc<SavedHome>>>,
    reading: Stored<bool>,
}

impl Preview {
    pub fn new() -> Self {
        Self {
            request: stored(0),
            content: signal(None),
            reading: stored(false),
        }
    }

    // Reserve the request before spawning, so even a page that becomes
    // interactive in the same frame can invalidate the pending read.
    pub fn restore(self) -> impl Future<Output = ()> {
        let ticket = self.request.get().wrapping_add(1);
        self.request.replace(ticket);
        async move {
            if self.content.get_untracked().is_some() || self.request.get() != ticket {
                return;
            }
            let saved = load().await;
            if self.request.get() == ticket && login::saved() && keyboard_height().0 == 0. {
                self.content.set(saved.map(Rc::new));
            }
        }
    }

    pub fn dismiss(self) {
        self.request.replace(self.request.get().wrapping_add(1));
        self.reading.replace(false);
        self.content.set(None);
    }

    pub fn ready(self, posts: bool) {
        // Never replace a list while the reader is scrolling. A prompt or
        // route change still takes priority over the saved posts.
        if !posts || !self.reading.get() {
            self.dismiss();
        }
    }

    pub fn showing(self) -> bool {
        self.content.get().is_some()
    }

    fn controls(self, app: Browser) -> impl IntoElement {
        dynamic(move || {
            let bar = view().flex_row().items_center().justify_end().gap_3();
            match app.screen.get() {
                Screen::Preparing => bar,
                Screen::Offline | Screen::Failed(_) => bar
                    .child(action("Close", move || self.dismiss()))
                    .child(action("Try again", move || app.open())),
                Screen::Website(url) => bar
                    .child(when(
                        move || app.waiting.get() == Some(SLOW_START_SECONDS),
                        move || {
                            action("Reload", move || {
                                if matches!(
                                    self.content.get_untracked().as_deref(),
                                    Some(SavedHome::Image(_))
                                ) {
                                    self.dismiss();
                                }
                                app.waiting.set(Some(0));
                                app.load(url);
                            })
                        },
                    ))
                    .child(action("Show live", move || self.dismiss())),
            }
        })
    }

    fn header(self, app: Browser, title: impl Fn() -> View + 'static) -> impl IntoElement {
        dynamic(move || {
            // Reserve room for the longest pair of actions even before
            // Reload appears. Changing text size must not remount the list.
            let bar = view().px_4();
            if window().width.0 < 32. + 260. * font_scale() {
                bar.child(title()).child(self.controls(app))
            } else {
                bar.flex_row()
                    .gap_2()
                    .items_center()
                    .child(title().flex_1().min_w_0())
                    .child(self.controls(app))
            }
        })
    }

    fn image(self, app: Browser, src: ImageSrc) -> View {
        view()
            .flex_1()
            .child(
                image(src)
                    .w_full()
                    .h_full()
                    .accessibility_elements_hidden(true),
            )
            .child(
                view()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bg(BACKGROUND)
                    .child(self.header(app, move || {
                        view().child(
                            text(move || {
                                if matches!(app.screen.get(), Screen::Offline | Screen::Failed(_))
                                    || app.waiting.get() == Some(SLOW_START_SECONDS)
                                {
                                    "Saved Home"
                                } else {
                                    "Saved Home · Updating…"
                                }
                            })
                            .text_color(INK),
                        )
                    })),
            )
    }

    fn feed(self, app: Browser, posts: &[CachedRow]) -> View {
        let count = posts.len();
        let latest = posts.first().map_or(0, |row| row.saved);
        let oldest = posts.iter().map(|row| row.saved).min().unwrap_or(latest);
        let clock = signal(now());
        // This task belongs to the temporary reader and ends on dismissal.
        spawn(async move {
            loop {
                timer(Duration::from_secs(60)).await;
                let time = now();
                if time.saturating_sub(oldest) >= MAX_AGE {
                    self.expire(time);
                    return;
                }
                clock.set(time);
            }
        });
        let status = move || {
            let state = match app.screen.get() {
                Screen::Offline => "Offline",
                Screen::Failed(_) => "Couldn’t refresh",
                Screen::Website(_) if app.waiting.get().is_none() => "Live ready",
                _ => "Updating…",
            };
            format!("{state} · {}", ago(clock.get(), latest))
        };
        let header = view()
            .py_2()
            .min_h(px(56.))
            .border_b(px(0.5))
            .border_color(RULE)
            .child(self.header(app, move || {
                view()
                    .child(
                        text("Saved Home")
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(18.))
                            .text_color(INK),
                    )
                    .child(text(status).text_size(px(13.)).text_color(SECONDARY))
            }));
        let rows = view()
            .w_full()
            .children(posts.iter().map(|row| post_row(app, row, clock)))
            .child(
                view()
                    .items_center()
                    .p_4()
                    .child(
                        text(format!(
                            "{count} saved post{}",
                            if count == 1 { "" } else { "s" }
                        ))
                        .text_color(SECONDARY),
                    )
                    .child(action("Clear saved posts", move || {
                        self.dismiss();
                        #[cfg(target_os = "android")]
                        super::android::preview::clear();
                    })),
            )
            .pb(move || safe_area().bottom);
        view().flex_1().child(header).child(
            scroll()
                .test_id("saved-feed")
                .flex_1()
                .scrollbar(false)
                .on_scroll(move |event: &ScrollEvent| {
                    if event.offset.y.0.abs() > 1. {
                        self.reading.replace(true);
                    }
                })
                .child(rows),
        )
    }

    fn expire(self, time: u64) {
        let current = self.content.get_untracked();
        if let Some(SavedHome::Posts(posts)) = current.as_deref() {
            let fresh = posts
                .iter()
                .filter(|row| time.saturating_sub(row.saved) < MAX_AGE)
                .cloned()
                .collect::<Vec<_>>();
            if fresh.is_empty() {
                self.dismiss();
            } else {
                self.content.set(Some(Rc::new(SavedHome::Posts(fresh))));
            }
        }
    }

    pub fn overlay(self, app: Browser) -> impl IntoElement {
        dynamic(move || {
            self.content.get().map(|saved| {
                let body = match &*saved {
                    SavedHome::Image(src) => self.image(app, src.clone()),
                    SavedHome::Posts(posts) => self.feed(app, posts),
                };
                view()
                    .absolute()
                    .inset_0()
                    .bg(BACKGROUND)
                    .child(body)
                    .child(when(
                        move || {
                            matches!(app.screen.get(), Screen::Website(_))
                                && app.waiting.get().is_some_and(|s| s >= 2)
                        },
                        || {
                            view()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .h(px(2.))
                                .bg(BLUE)
                                .role(AccessibilityRole::Progressbar)
                                .label("Loading X")
                                .pointer_events(PointerEvents::None)
                        },
                    ))
            })
        })
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn age(now: u64, timestamp: u64) -> String {
    let seconds = now.saturating_sub(timestamp);
    match seconds {
        0..60 => "now".into(),
        60..3600 => format!("{}m", seconds / 60),
        3600..86400 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86400),
    }
}

fn ago(now: u64, timestamp: u64) -> String {
    let elapsed = age(now, timestamp);
    if elapsed == "now" {
        "just now".into()
    } else {
        format!("{elapsed} ago")
    }
}

fn post_row(app: Browser, row: &CachedRow, clock: Signal<u64>) -> View {
    let post = &row.post;
    let handle = format!("@{}", post.handle);
    let name = if post.name.is_empty() {
        &handle
    } else {
        &post.name
    };
    let author = if name == &handle {
        String::new()
    } else {
        handle.clone()
    };
    let published = post.published;
    let metadata = move || match published {
        Some(created) => format!("{author} · {}", age(clock.get(), created)),
        None => author.clone(),
    };
    let avatar = view()
        .w(px(48.))
        .h(px(48.))
        .flex_shrink_0()
        .rounded_full()
        .overflow_hidden()
        .items_center()
        .justify_center()
        .bg(SURFACE);
    let avatar = match &row.avatar {
        Some(src) => avatar.child(
            image(src.clone())
                .w_full()
                .h_full()
                .object_fit(ResizeMode::Cover),
        ),
        None => avatar.child(
            text(
                post.handle
                    .chars()
                    .next()
                    .unwrap_or('?')
                    .to_ascii_uppercase()
                    .to_string(),
            )
            .text_size(px(21.))
            .text_color(INK),
        ),
    };
    let mut content = view().flex_1().min_w_0().child(
        view()
            .flex_row()
            .items_center()
            .gap_1()
            .child(
                text(name.clone())
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(16.))
                    .text_color(INK)
                    .number_of_lines(1)
                    .flex_shrink_1(),
            )
            .child(
                text(metadata)
                    .text_size(px(15.))
                    .text_color(SECONDARY)
                    .number_of_lines(1)
                    .flex_shrink_1(),
            ),
    );
    if !post.text.is_empty() {
        content = content.child(
            text(post.text.clone())
                .text_color(INK)
                .text_size(px(16.))
                .line_height(px(21.))
                .mt(px(3.)),
        );
    }
    if let Some(photo) = &row.photo {
        content = content.child(
            view()
                .mt_2()
                .rounded(px(14.))
                .overflow_hidden()
                .bg(SURFACE)
                .child(
                    image(photo.clone())
                        .w_full()
                        .max_h(px(396.))
                        .object_fit(ResizeMode::Contain),
                ),
        );
    } else if let Some(media) = &post.media {
        let title = match media {
            Media::Photo => "Photo · Open on X",
            Media::Video => "Video · Open on X",
        };
        content = content.child(text(title).text_color(SECONDARY).text_size(px(14.)).mt_2());
    }
    let open = post.clone();
    view()
        .role(AccessibilityRole::Button)
        .label(format!("{name}. {}. Open post on X", post.text))
        .on_press(move |_: &PressEvent| app.open_cached(&open))
        .active(|style| style.bg(SURFACE))
        .flex_row()
        .gap(px(8.))
        .pl(px(8.))
        .pr(px(12.))
        .py(px(12.))
        .border_b(px(0.5))
        .border_color(RULE)
        .child(avatar)
        .child(content)
}

async fn load() -> Option<SavedHome> {
    #[cfg(target_os = "android")]
    return super::android::preview::load().await;
    #[cfg(all(test, not(target_os = "android")))]
    return super::tests::saved_preview();
    #[cfg(all(not(test), not(target_os = "android")))]
    None
}
