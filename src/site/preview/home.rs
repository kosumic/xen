//! Only fill in missing Home controls until X has mounted its real ones.
//! The list keeps its scroll view across that handoff.
use super::*;
use nsh_core::canvas::{LineCap, LineJoin, svg_path};

pub(super) const BAR: f32 = 56.;

pub(super) fn live_height(app: Browser) -> Option<f32> {
    if !matches!(app.screen.get(), Screen::Website(_)) {
        return None;
    }
    let height = match app.phone_layout.get() {
        PhoneLayout::HomeTimeline(height) => height,
        _ => 0,
    }
    .max(app.retry_height.get());
    (height > 0).then_some(height.into())
}

pub(super) fn height(app: Browser) -> f32 {
    live_height(app).unwrap_or_else(|| (44. * font_scale()).ceil().max(48.) * 2.)
}

fn bottom(app: Browser) -> f32 {
    match app.screen.get() {
        Screen::Website(_) => safe_area().bottom.0,
        _ => 0., // already reserved by the root
    }
}

fn icon(path: &str) -> impl IntoElement {
    let path = svg_path(path);
    canvas(move || {
        Painter::new()
            .stroke_style(if dark() { INK.dark } else { INK.light })
            .line_width(2_f32)
            .line_cap(LineCap::Round)
            .line_join(LineJoin::Round)
            .stroke_path(&path)
    })
    .w(px(24.))
    .h(px(24.))
}

fn button(label: &str, run: impl Fn() + 'static) -> View {
    view()
        .label(label.to_owned())
        .role(AccessibilityRole::Button)
        .items_center()
        .justify_center()
        .on_press(move |_: &PressEvent| run())
        .active(|style| style.bg(SURFACE))
}

fn open(app: Browser, path: &'static str) {
    let origin = login::HOME.trim_end_matches("/home");
    app.open_from_home(format!("{origin}{path}"));
}

fn footer(app: Browser, list: ElementRef, strip: Option<ImageSrc>) -> View {
    let links = [
        ("Home", "", "M3 10L12 3L21 10V21H15V14H9V21H3Z"),
        (
            "Search",
            "/explore",
            "M17 10A7 7 0 1 1 3 10A7 7 0 1 1 17 10M15 15L22 22",
        ),
        (
            "Grok",
            "/i/grok",
            "M18 5A9 9 0 0 0 5 18M6 19A9 9 0 0 0 19 6M2 22L10 11L22 2L14 13Z",
        ),
        (
            "Notifications",
            "/notifications",
            "M4 17L5 9A7 7 0 0 1 19 9L20 17ZM9 18A3 3 0 0 0 15 18",
        ),
        ("Direct Messages", "/i/chat", "M4 16A9 9 0 1 1 9 20L3 21Z"),
    ];
    let fallback = strip.is_none();
    view()
        .flex_row()
        .flex_1()
        .bg(BACKGROUND)
        .border_t(px(0.5))
        .border_color(RULE)
        .child(strip.map(|src| {
            cached_image(src)
                .absolute()
                .inset_0()
                .w_full()
                .h_full()
                .object_fit(ResizeMode::Contain)
                .pointer_events(PointerEvents::None)
        }))
        .children(links.map(|(title, path, d)| {
            button(title, move || {
                if path.is_empty() {
                    list.scroll_to(Default::default(), false);
                } else {
                    open(app, path);
                }
            })
            .flex_1()
            .h(px(BAR))
            .child(fallback.then(|| icon(d)))
        }))
}

fn compose(app: Browser) -> View {
    button("Compose a post", move || open(app, "/compose/post"))
        .absolute()
        .right(px(16.))
        .bottom(move || px(bottom(app) + BAR + 16.))
        .w(px(BAR))
        .h(px(BAR))
        .rounded_full()
        .bg(rgb(0x1d9bf0))
        .child(view().w(px(16.)).h(px(2.)).bg(rgb(0xffffff)))
        .child(view().absolute().w(px(2.)).h(px(16.)).bg(rgb(0xffffff)))
}

// One static drawing keeps the first layout small on an empty cache.
// Only the real Home controls are interactive while the website starts.
fn loading_feed() -> View {
    view()
        .flex_1()
        .bg(BACKGROUND)
        .role(AccessibilityRole::Progressbar)
        .label("Loading Home")
        .child(
            canvas(|| {
                let screen = window();
                let width = (screen.width.0 - 92.).max(0.);
                let color = if dark() { SURFACE.dark } else { SURFACE.light };
                let mut paint = Painter::new()
                    .fill_style(color)
                    .stroke_style(color)
                    .line_width(12_f32)
                    .line_cap(LineCap::Round);
                let mut y = 0.;
                for end in [0.72, 0.46, 0.85, 0.58].into_iter().cycle() {
                    if y >= screen.height.0 {
                        break;
                    }
                    paint = paint
                        .begin_path()
                        .arc(32_f32, y + 40., AVATAR / 2., 0_f32, std::f32::consts::TAU)
                        .fill()
                        .begin_path();
                    for (line, fraction) in [0.45, 1., 0.96, end].into_iter().enumerate() {
                        let top = y + 26. + line as f32 * 24.;
                        paint = paint
                            .move_to(70_f32, top)
                            .line_to(70. + width * fraction, top);
                    }
                    paint = paint
                        .stroke()
                        .fill_rect(0_f32, y + 132., screen.width.0, 1_f32);
                    y += 133.;
                }
                paint
            })
            .flex_1(),
        )
}

impl Preview {
    fn select(self, app: Browser, index: u16) {
        if !network().online() {
            app.notify("Reconnect to use X.");
            return;
        }
        self.pending.replace(Some(index));
        if live_height(app).is_some() {
            self.activate_pending(app);
        } else {
            app.notify("Opening when X loads…");
        }
    }

    pub(in crate::site) fn activate_pending(self, app: Browser) {
        if let Some(index) = self.pending.replace(None) {
            app.notice.set(None);
            app.view.inject_java_script(format!(
                "if (window === window.top && location.href === '{}') \
                 window[Symbol.for('dev.kosumi.xen.navigation')]?.activateHome({index});",
                login::HOME,
            ));
        }
    }

    fn header(self, app: Browser, feed: &SavedFeed, list: ElementRef) -> View {
        let mut avatar = view()
            .w(px(36.))
            .h(px(36.))
            .rounded_full()
            .overflow_hidden()
            .bg(SURFACE)
            .items_center()
            .justify_center();
        avatar = if let Some(src) = &feed.account {
            avatar.child(
                cached_image(src.clone())
                    .w_full()
                    .h_full()
                    .object_fit(ResizeMode::Cover),
            )
        } else {
            avatar.child(icon(
                "M16 8A4 4 0 1 1 8 8A4 4 0 1 1 16 8M4 21A8 7 0 0 1 20 21",
            ))
        };
        let top = view()
            .flex_1()
            .items_center()
            .justify_center()
            .child(icon("M2 1H7L22 23H17ZM2 23L10 13M14 10L22 1"))
            .child(
                button("Account menu", move || self.select(app, 0))
                    .absolute()
                    .left(px(10.))
                    .w(px(52.))
                    .h_full()
                    .child(avatar),
            );
        let labels = if feed.labels.len() < 2 {
            vec!["For you".to_owned(), "Following".to_owned()]
        } else {
            feed.labels.clone()
        };
        let mut tabs = view().flex_row().h_full();
        let wide = labels.len() > 2;
        if !wide {
            tabs = tabs.w_full();
        }
        let selected = if feed.posts.is_empty() {
            0
        } else {
            feed.tab.max(1)
        };
        for (i, label) in labels.into_iter().enumerate() {
            let index = i as u16 + 1;
            let current = selected == index;
            let mut tab = button(&label, move || {
                if current {
                    list.scroll_to(Default::default(), false);
                } else {
                    self.select(app, index);
                }
            })
            .h_full();
            let mut size = 18.;
            if wide && let Some(&[width, font]) = feed.sizes.get(i) {
                tab = tab.w(px(width.into())).flex_shrink_0();
                // WebView already includes Android’s text scale in the CSS size.
                size = f32::from(font) / font_scale();
            } else if wide {
                tab = tab.px_4();
            } else {
                tab = tab.flex_1();
            }
            tabs = tabs.child(
                tab.child(
                    view()
                        .h_full()
                        .justify_center()
                        .child(
                            text(label)
                                .text_size(px(size))
                                .number_of_lines(1)
                                .font_weight(if current {
                                    FontWeight::BOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if current { INK } else { SECONDARY }),
                        )
                        .child(current.then(|| {
                            view()
                                .absolute()
                                .bottom_0()
                                .w_full()
                                .h(px(4.))
                                .rounded_full()
                                .bg(BLUE)
                        })),
                ),
            );
        }
        let row = view().flex_1().border_b(px(0.5)).border_color(RULE);
        view().flex_1().bg(BACKGROUND).child(top).child(if wide {
            row.child(scroll().horizontal().scrollbar(false).flex_1().child(tabs))
        } else {
            row.child(tabs)
        })
    }

    pub(super) fn home(self, app: Browser, feed: &SavedFeed) -> View {
        let list = element_ref();
        let header = self.header(app, feed, list);
        let controls = move || {
            if live_height(app).is_some() {
                PointerEvents::None
            } else {
                PointerEvents::Auto
            }
        };
        let opacity = move || {
            if live_height(app).is_some() {
                0_f32
            } else {
                1_f32
            }
        };
        view()
            .flex_1()
            .pointer_events(PointerEvents::BoxNone)
            .child(
                view()
                    .h(move || px(height(app)))
                    .opacity(opacity)
                    .pointer_events(controls)
                    .accessibility_elements_hidden(move || live_height(app).is_some())
                    .child(header),
            )
            .child(if feed.posts.is_empty() {
                loading_feed()
            } else {
                self.feed(app, feed, list)
            })
            .child(self.recovery(app))
            .child(
                view()
                    .h(move || px(bottom(app) + BAR))
                    .opacity(opacity)
                    .pointer_events(controls)
                    .accessibility_elements_hidden(move || live_height(app).is_some())
                    .child(footer(app, list, feed.footer.clone())),
            )
            .child(compose(app))
    }
}
