//! Home can show local rows between the live controls before X supplies
//! its timeline. Cached posts and pictures never cross into JavaScript.
mod home;

#[cfg(target_os = "android")]
use super::android::preview::load;

use super::{
    BACKGROUND, BLUE, Browser, PhoneLayout, SLOW_START_SECONDS, Screen, action,
    cache::{MAX_AGE, Media, Post},
    login,
};
use nsh_core::{
    element::{Image, ImageSrc},
    prelude::*,
};
use std::{
    cell::Cell,
    rc::Rc,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const INK: AdaptiveColor = AdaptiveColor::rgb(0x0f1419, 0xd9d9d9);
const SECONDARY: AdaptiveColor = AdaptiveColor::rgb(0x536471, 0x7c838a);
const RULE: AdaptiveColor = AdaptiveColor::rgb(0xeff3f4, 0x2f3336);
const SURFACE: AdaptiveColor = AdaptiveColor::rgb(0xeff3f4, 0x16181c);
const AVATAR: f32 = 48.;
const ROW_PADDING: f32 = 12.;

#[derive(Clone, PartialEq)]
pub(super) struct CachedCard {
    pub image: ImageSrc,
    pub height: u16,
    pub video: Option<[u16; 4]>,
}

#[derive(Clone, PartialEq)]
pub(super) struct CachedRow {
    pub post: Post,
    pub saved: u64,
    pub avatar: Option<ImageSrc>,
    pub photo: Option<ImageSrc>,
    pub card: Option<CachedCard>,
}

#[derive(Clone, Default, PartialEq)]
pub(super) struct SavedFeed {
    pub posts: Arc<[CachedRow]>,
    pub tab: u16,
    pub labels: Vec<String>,
    pub sizes: Vec<[u16; 2]>,
    pub typography: Option<[u16; 2]>,
    pub footer: Option<ImageSrc>,
    pub account: Option<ImageSrc>,
}

// The host-side NSH descriptor has no Android cache.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
#[derive(PartialEq)]
pub(super) enum SavedHome {
    Image(ImageSrc),
    Posts(SavedFeed),
}

#[derive(Clone, Copy)]
pub(super) struct Preview {
    request: Stored<u64>,
    content: Signal<Option<Rc<SavedHome>>>,
    loading: Signal<bool>,
    // Row and its top in the viewport, only after the user scrolls.
    position: Stored<Option<(usize, i32)>>,
    // Zero opens the site's account drawer. Timelines are one-based.
    pending: Stored<Option<u16>>,
}

impl Preview {
    pub fn new() -> Self {
        Self {
            request: stored(0),
            content: signal(None),
            loading: signal(false),
            position: stored(None),
            pending: stored(None),
        }
    }

    // Reserve the request before spawning, so even a page that becomes
    // interactive in the same frame can invalidate the pending read.
    pub fn restore(self, online_start: bool) -> impl Future<Output = ()> {
        let ticket = self.request.get().wrapping_add(1);
        self.request.replace(ticket);
        self.loading.set(false);
        // Start disk and Keystore work while the first WebView is being built.
        let read = self.content.get_untracked().is_none().then(load);
        async move {
            let Some(read) = read else { return };
            let saved = read.await;
            if self.request.get() == ticket && login::saved() && keyboard_height().0 == 0. {
                // Only show placeholders after a miss. A cache hit goes
                // straight to real posts without an intermediate frame.
                self.loading.set(online_start && saved.is_none());
                self.content.set(saved.map(Rc::new));
            }
        }
    }

    pub fn dismiss(self) {
        self.request.replace(self.request.get().wrapping_add(1));
        self.position.replace(None);
        self.pending.replace(None);
        self.loading.set(false);
        self.content.set(None);
    }

    // Compare locally. Only a scroll distance goes back to the website.
    // Never search for a missing post or hold up the switch to live Home.
    pub fn scroll_distance(self, app: Browser, layout: &str) -> Option<i32> {
        let (index, top) = self.position.get()?;
        let content = self.content.get_untracked()?;
        let SavedHome::Posts(feed) = &*content else {
            return None;
        };
        let id = &feed.posts.get(index)?.post.id;
        let top = top.checked_add(home::height(app).round() as i32)?;
        if layout.len() > 2048 {
            return None;
        }
        let rows: Vec<(&str, i32)> = serde_json::from_str(layout).ok()?;
        let (_, y) = rows.into_iter().find(|(post, _)| *post == id)?;
        y.checked_sub(top).filter(|v| (1..=100_000).contains(v))
    }

    pub fn showing(self) -> bool {
        self.content.get().is_some() || self.loading.get()
    }

    pub fn reveal_retry(self, height: u16) {
        // Always prioritize the live Retry button, even when there's no
        // room for a post below it or we only have a legacy screenshot.
        if height as f32 + 160. > window().height.0 - safe_area().top.0 - safe_area().bottom.0
            || !matches!(
                self.content.get_untracked().as_deref(),
                Some(SavedHome::Posts(_))
            )
        {
            self.dismiss();
        }
    }

    pub fn covers_controls(self, app: Browser) -> bool {
        match self.content.get().as_deref() {
            Some(SavedHome::Posts(_)) => home::live_height(app).is_none(),
            Some(SavedHome::Image(_)) => true,
            None => self.loading.get() && home::live_height(app).is_none(),
        }
    }

    // No separate mode or navigation while Home refreshes. Offer actions
    // only if the page stalls or the connection fails.
    fn recovery(self, app: Browser) -> impl IntoElement {
        dynamic(move || {
            let bar = view()
                .bg(BACKGROUND)
                .px_4()
                .pr(px(88.))
                .border_b(px(0.5))
                .border_color(RULE);
            let actions = view().flex_row().items_center().justify_end().gap_3();
            let (title, actions) = match app.screen.get() {
                Screen::Offline | Screen::Failed(_) => (
                    if app.screen.get() == Screen::Offline {
                        "You’re offline"
                    } else {
                        "Couldn’t refresh"
                    },
                    actions
                        .child(action("Close", move || self.dismiss()))
                        .child(action("Try again", move || app.open())),
                ),
                Screen::Website(url) if app.waiting.get() == Some(SLOW_START_SECONDS) => (
                    "X is still loading.",
                    actions.child(action("Reload", move || {
                        if matches!(
                            self.content.get_untracked().as_deref(),
                            Some(SavedHome::Image(_))
                        ) {
                            self.dismiss();
                        }
                        app.reload(url);
                    })),
                ),
                _ => return None,
            };
            let title = text(title).text_color(SECONDARY);
            Some(if window().width.0 < 104. + 245. * font_scale() {
                bar.pt_2().child(title).child(actions)
            } else {
                bar.flex_row()
                    .gap_2()
                    .items_center()
                    .child(title.flex_1())
                    .child(actions)
            })
        })
    }

    fn feed(self, app: Browser, feed: &SavedFeed, list: ElementRef) -> View {
        let posts = feed.posts.clone();
        let typography = feed
            .typography
            .map(|value| value.map(|n| f32::from(n) / font_scale()))
            .unwrap_or([17., 22.]);
        let oldest = posts.iter().map(|row| row.saved).min().unwrap_or_else(now);
        let clock = signal(now());
        // Stop updating timestamps when the live feed replaces these posts.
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
        let heights = stored(vec![Cell::new(0.); posts.len()]);
        let row = move |(i, post): (usize, &CachedRow)| {
            post_row(app, post, clock, typography).on_layout(move |bounds: &Bounds<Points>| {
                heights.with(|rows| rows[i].set(bounds.size.height.0));
            })
        };

        // Only size the first batch once. Changes to X's header must leave
        // the scroll view and its measured post positions intact.
        let first = untracked(|| first_screen(app, &posts));
        let mut rows = view()
            .w_full()
            .children(posts.iter().enumerate().take(first).map(row));
        if first < posts.len() {
            let more = signal(false);
            request_animation_frame(move |_| more.set(true));
            rows = rows.child(when(more, move || {
                posts
                    .iter()
                    .enumerate()
                    .skip(first)
                    .map(row)
                    .collect::<Vec<_>>()
            }));
        }
        let rows = rows
            .child(when(
                move || {
                    matches!(app.screen.get(), Screen::Offline | Screen::Failed(_))
                        || app.waiting.get() == Some(SLOW_START_SECONDS)
                },
                move || {
                    view()
                        .items_center()
                        .p_4()
                        .child(action("Clear saved posts", move || {
                            self.dismiss();
                            #[cfg(target_os = "android")]
                            super::android::preview::clear();
                        }))
                },
            ))
            .pb(px(88.));
        view().flex_1().bg(BACKGROUND).child(
            scroll()
                .element_ref(&list)
                .test_id("saved-feed")
                .flex_1()
                .scrollbar(false)
                .on_scroll(move |event: &ScrollEvent| {
                    // Follow the post in the upper third, below X's sticky tabs.
                    let mut top = -event.offset.y.0;
                    let position = heights.with(|rows| {
                        if top >= -1. {
                            return None;
                        }
                        for (i, height) in rows.iter().enumerate() {
                            let bottom = top + height.get();
                            if bottom > event.size.height.0 / 3. {
                                return Some((i, top.round() as i32));
                            }
                            top = bottom;
                        }
                        None
                    });
                    self.position.replace(position);
                })
                .child(rows),
        )
    }

    fn expire(self, time: u64) {
        let current = self.content.get_untracked();
        if let Some(SavedHome::Posts(feed)) = current.as_deref() {
            let fresh = feed
                .posts
                .iter()
                .filter(|row| time.saturating_sub(row.saved) < MAX_AGE)
                .cloned()
                .collect::<Arc<[_]>>();
            if fresh.is_empty() {
                self.dismiss();
            } else {
                self.position.replace(None);
                self.content.set(Some(Rc::new(SavedHome::Posts(SavedFeed {
                    posts: fresh,
                    ..feed.clone()
                }))));
            }
        }
    }

    pub fn overlay(self, app: Browser) -> impl IntoElement {
        dynamic(move || {
            let body = match self.content.get().as_deref() {
                Some(SavedHome::Image(src)) => view()
                    .flex_1()
                    .bg(BACKGROUND)
                    .child(self.recovery(app))
                    .child(
                        cached_image(src.clone())
                            .w_full()
                            .h_full()
                            .accessibility_elements_hidden(true),
                    ),
                Some(SavedHome::Posts(feed)) => self.home(app, feed),
                None if self.loading.get() => self.home(app, &SavedFeed::default()),
                None => return None,
            };
            Some(
                view()
                    .test_id(if self.loading.get() {
                        "loading-home"
                    } else {
                        "home-preview"
                    })
                    .absolute()
                    .inset_0()
                    .pointer_events(PointerEvents::BoxNone)
                    .child(body),
            )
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

fn cached_image(source: ImageSrc) -> Image {
    image(source).fade_duration(0.)
}

// A card has a known height. A reflowed post is at least as tall as
// its padded avatar, even when there's no text to measure.
fn first_screen(app: Browser, posts: &[CachedRow]) -> usize {
    let insets = safe_area();
    let mut remaining =
        window().height.0 - insets.top.0 - insets.bottom.0 - home::height(app) - home::BAR;
    for (i, row) in posts.iter().enumerate() {
        remaining -= match &row.card {
            Some(card) => f32::from(card.height),
            None => AVATAR + ROW_PADDING * 2.,
        };
        if remaining <= 0. {
            return i + 1;
        }
    }
    posts.len()
}

fn post_row(app: Browser, row: &CachedRow, clock: Signal<u64>, [size, line]: [f32; 2]) -> View {
    let post = &row.post;
    let handle = format!("@{}", post.handle);
    let name = if post.name.is_empty() {
        &handle
    } else {
        &post.name
    };
    let open = post.clone();
    let media = match post.media {
        Some(Media::Video) => "Video. ",
        Some(Media::Photo) => "Photo. ",
        None => "",
    };
    let button = view()
        .role(AccessibilityRole::Button)
        .label(format!("{name}. {}. {media}Open post on X", post.text))
        .on_press(move |_: &PressEvent| app.open_cached(&open))
        .active(|style| style.bg(SURFACE));
    if let Some(card) = &row.card {
        let height = card.video.map_or(card.height, |[_, y, _, h]| {
            card.height.max(y.saturating_add(h))
        });
        let still = card
            .video
            .zip(row.photo.clone())
            .map(|([x, y, w, h], frame)| {
                view()
                    .absolute()
                    .left(px(x.into()))
                    .top(px(y.into()))
                    .w(px(w.into()))
                    .h(px(h.into()))
                    .rounded(px(14.))
                    .overflow_hidden()
                    .child(
                        cached_image(frame)
                            .w_full()
                            .h_full()
                            .object_fit(ResizeMode::Cover),
                    )
            });
        return button
            .w_full()
            .h(px(
                f32::from(height) + if height > card.height { 12. } else { 0. }
            ))
            .flex_shrink_0()
            .child(
                cached_image(card.image.clone())
                    .w_full()
                    .h(px(card.height.into()))
                    .object_fit(ResizeMode::Cover),
            )
            .child(still)
            .child(
                (height > card.height)
                    .then(|| view().absolute().w_full().bottom_0().h(px(0.5)).bg(RULE)),
            );
    }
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
        .w(px(AVATAR))
        .h(px(AVATAR))
        .flex_shrink_0()
        .rounded_full()
        .overflow_hidden()
        .items_center()
        .justify_center()
        .bg(SURFACE);
    let avatar = match &row.avatar {
        Some(src) => avatar.child(
            cached_image(src.clone())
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
                    .text_size(px(size))
                    .text_color(INK)
                    .number_of_lines(1)
                    .flex_shrink_1(),
            )
            .child(
                text(metadata)
                    .text_size(px(size - 1.))
                    .text_color(SECONDARY)
                    .number_of_lines(1)
                    .flex_shrink_1(),
            ),
    );
    if !post.text.is_empty() {
        content = content.child(
            text(post.text.clone())
                .text_color(INK)
                .text_size(px(size))
                .line_height(px(line))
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
                    cached_image(photo.clone())
                        .w_full()
                        .max_h(px(396.))
                        .object_fit(ResizeMode::Contain),
                )
                .child((post.media == Some(Media::Video)).then(|| {
                    view()
                        .absolute()
                        .left(px(8.))
                        .bottom(px(8.))
                        .rounded(px(4.))
                        .bg(rgba(0x000000b0))
                        .px_2()
                        .py_1()
                        .child(text("Video").text_color(rgb(0xffffff)).text_size(px(12.)))
                })),
        );
    } else if let Some(media) = &post.media {
        let title = match media {
            Media::Photo => "Photo · Open on X",
            Media::Video => "Video · Open on X",
        };
        content = content.child(text(title).text_color(SECONDARY).text_size(px(14.)).mt_2());
    }
    button
        .flex_row()
        .gap(px(8.))
        .pl(px(8.))
        .pr(px(12.))
        .py(px(ROW_PADDING))
        .border_b(px(0.5))
        .border_color(RULE)
        .child(avatar)
        .child(content)
}

#[cfg(not(target_os = "android"))]
async fn load() -> Option<SavedHome> {
    #[cfg(test)]
    return super::tests::saved_preview();
    #[cfg(not(test))]
    None
}
