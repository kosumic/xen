//! Android views, text, inputs and virtual lists. Only a system appearance change retints the palette.
mod icons;
mod media;
mod panels;
mod posts;
mod reader;
mod timeline;

use nsh_core::prelude::*;

use crate::{
    model::*,
    store::{Mode, Panel, Store},
};
use icons::{Icon, icon};

const INK: AdaptiveColor = AdaptiveColor::rgb(0x0f1419, 0xe7e9ea);
const BG: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0x000000);
const MUTED: AdaptiveColor = AdaptiveColor::rgb(0x536471, 0x8b98a5);
const LINE: AdaptiveColor = AdaptiveColor::rgb(0xeff3f4, 0x2f3336);
const SOFT: AdaptiveColor = AdaptiveColor::rgb(0xeff3f4, 0x16181c);
const BLUE: AdaptiveColor = AdaptiveColor::rgb(0x1d9bf0, 0x1d9bf0);
const WHITE: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0xffffff);
const BLACK: AdaptiveColor = AdaptiveColor::rgb(0, 0);
const RED: AdaptiveColor = AdaptiveColor::rgb(0xf4212e, 0xf4212e);

fn center() -> View {
    view().items_center().justify_center()
}
fn row() -> View {
    view().flex_row().items_center()
}
fn rule() -> View {
    view().border_b(px(0.6)).border_color(LINE)
}
fn label(s: impl IntoReactive<SharedString>, size: f32, color: AdaptiveColor) -> Text {
    text(s).text_size(px(size)).text_color(color)
}
fn bold(s: impl IntoReactive<SharedString>, size: f32) -> Text {
    label(s, size, INK).font_weight(FontWeight::BOLD)
}

fn button(title: impl Into<SharedString>, action: impl Fn() + 'static) -> View {
    view()
        .role(AccessibilityRole::Button)
        .label(title.into())
        .active(|s| s.opacity(0.56))
        .on_press(move |_: &PressEvent| action())
}

fn primary(title: &'static str, action: impl Fn() + 'static) -> View {
    button(title, action)
        .items_center()
        .justify_center()
        .bg(BLUE)
        .rounded_full()
        .min_h(px(36.))
        .px(px(20.))
        .child(bold(title, 16.).text_color(WHITE))
}

fn avatar(user: &User, size: f32) -> View {
    let mut view = center()
        .bg(SOFT)
        .w(px(size))
        .h(px(size))
        .rounded_full()
        .overflow_hidden()
        .flex_shrink_0()
        .label(user.name.clone());
    if user.profile_image_url.is_empty() {
        view = view.child(Icon::User.draw(size * 0.6, MUTED, false));
    } else {
        view = view.child(
            image(media::source(&user.profile_image_url))
                .w_full()
                .h_full()
                .fade_duration(0.)
                .object_fit(ResizeMode::Cover),
        );
    }
    view
}

fn name(user: &User, size: f32) -> View {
    row()
        .gap(px(3.))
        .flex_shrink_1()
        .min_w_0()
        .child(
            bold(user.name.clone(), size)
                .number_of_lines(1)
                .flex_shrink_1(),
        )
        .child(user.verified.then(|| Icon::Badge.draw(size, BLUE, true)))
}

fn swipe(s: Store) -> View {
    view()
        .pan_activation(PanActivation {
            active_offset_x: Some(px(24.)),
            fail_offset_y: Some(px(15.)),
            ..Default::default()
        })
        .on_pan_end(move |e: &PanEvent| {
            let (dx, dy) = (e.translation.x.0, e.translation.y.0);
            if !e.cancelled && dx.abs() > dy.abs() {
                s.slide(dx);
            }
        })
}

fn welcome(s: Store) -> View {
    view()
        .flex_1()
        .px(px(32.))
        .w_full()
        .max_w(px(510.))
        .self_center()
        .child(center().h(px(62.)).child(icon(Icon::X, 31.)))
        .child(when(
            move || s.mode.get() == Mode::Welcome,
            move || {
                view()
                    .flex_1()
                    .child(
                        view().justify_center().flex_1().child(
                            bold("See what’s happening in the world right now.", 34.)
                                .font_weight(FontWeight::EXTRA_BOLD)
                                .line_height(px(42.)),
                        ),
                    )
                    .child(
                        view()
                            .pb(px(28.))
                            .gap(px(14.))
                            .child(
                                button("Sign in with X", move || s.open_site())
                                    .items_center()
                                    .justify_center()
                                    .h(px(50.))
                                    .bg(INK)
                                    .rounded_full()
                                    .child(bold("Sign in with X", 17.).text_color(BG)),
                            )
                            .child(center().child(label(
                                "x.com in Xen · Local ad filtering",
                                14.,
                                MUTED,
                            )))
                            .child(
                                button("Explore offline", move || s.preview())
                                    .items_center()
                                    .justify_center()
                                    .h(px(50.))
                                    .border(px(1.5))
                                    .border_color(LINE)
                                    .rounded_full()
                                    .child(bold("Explore offline", 17.)),
                            )
                            .child(
                                center()
                                    .gap(px(8.))
                                    .mt(px(14.))
                                    .child(
                                        button("Native sign-in (experimental)", move || {
                                            s.native_login()
                                        })
                                        .min_h(px(44.))
                                        .justify_center()
                                        .child(
                                            bold("Native sign-in (experimental)", 15.)
                                                .text_color(BLUE),
                                        ),
                                    )
                                    .child(label("Xen · Independent X client", 14., MUTED))
                                    .child(crate::auth::DEVELOPER_SIGN_IN.then(|| {
                                        button("Developer sign-in", move || {
                                            s.login(s.client_id(), false)
                                        })
                                        .h(px(40.))
                                        .justify_center()
                                        .child(
                                            label("Developer sign-in", 14., BLUE)
                                                .font_weight(FontWeight::MEDIUM),
                                        )
                                    })),
                            ),
                    )
            },
        ))
}

pub fn root() -> View {
    let s = Store::new();
    view()
        .flex_1()
        .bg(BG)
        .child(when(
            move || s.panel.get() != Some(Panel::WebLogin),
            move || {
                view().flex_1().p_safe_area().child(
                    when(
                        move || s.mode.get() == Mode::Browsing,
                        move || timeline::screen(s),
                    )
                    .otherwise(move || welcome(s)),
                )
            },
        ))
        .child(dynamic(move || {
            s.panel.get().map(|panel| panels::show(s, panel))
        }))
        .child(when(
            move || !s.toast.with(String::is_empty),
            move || {
                row()
                    .absolute()
                    .left(px(20.))
                    .right(move || {
                        let compose_visible = s.mode.get() == Mode::Browsing
                            && s.panel.get().is_none()
                            && s.key() != Feed::Inbox;
                        px(if compose_visible { 90. } else { 20. })
                    })
                    .bottom(move || px((safe_area().bottom.0 + 68.).max(keyboard_height().0 + 12.)))
                    .bg(BLUE)
                    .p(px(14.))
                    .rounded(px(12.))
                    .child(
                        label(move || SharedString::from(s.toast.get()), 15., WHITE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .flex_1(),
                    )
                    .child(when(
                        move || s.undo.get().is_some(),
                        move || {
                            button("Undo", move || s.undo_hide())
                                .px_2()
                                .child(bold("Undo", 15.).text_color(WHITE))
                        },
                    ))
            },
        ))
}
