use super::*;
use nsh_core::element::ImageSrc;
use std::rc::Rc;

pub fn source(url: &str) -> ImageSrc {
    match url {
        "me" => asset!("me.jpg").into(),
        "lena" => asset!("lena.jpg").into(),
        "kai" => asset!("kai.jpg").into(),
        "maya" => asset!("maya.jpg").into(),
        "leo" => asset!("leo.jpg").into(),
        "peaks" => asset!("peaks.jpg").into(),
        "city" => asset!("city.jpg").into(),
        "lake" => asset!("lake.jpg").into(),
        "ridge" => asset!("ridge.jpg").into(),
        _ => url.to_owned().into(),
    }
}

fn tile(s: Store, post: Rc<Post>, index: usize) -> View {
    let item = &post.media[index];
    let title = if item.video.is_some() {
        "Play video".to_owned()
    } else if !item.alt.is_empty() {
        item.alt.clone()
    } else if post.media.len() > 1 {
        format!("Open photo {}", index + 1)
    } else {
        "Open photo".to_owned()
    };
    let open = post.clone();
    let mut tile = button(title, move || {
        if s.browser.in_reader() {
            s.browser.open_post(&open);
        } else {
            s.view_media(open.clone(), index);
        }
    })
    .role(AccessibilityRole::ImageButton)
    .flex_1()
    .items_center()
    .justify_center()
    .child(
        image(source(&item.url))
            .fade_duration(110.)
            .w_full()
            .h_full()
            .object_fit(ResizeMode::Cover),
    );
    if item.video.is_some() {
        let seconds = (item.duration_ms + 500) / 1000;
        let duration = if item.looping {
            "GIF".to_owned()
        } else if seconds == 0 {
            "Video".to_owned()
        } else {
            format!("{}:{:02}", seconds / 60, seconds % 60)
        };
        tile = tile
            .child(
                center()
                    .absolute()
                    .w(px(40.))
                    .h(px(40.))
                    .rounded_full()
                    .bg(BLACK.opacity(0.6))
                    .border(px(1.5))
                    .border_color(WHITE)
                    .child(Icon::Play.draw(21., WHITE, true)),
            )
            .child(
                view()
                    .absolute()
                    .bottom_2()
                    .left_2()
                    .p_1()
                    .rounded(px(5.))
                    .bg(BLACK.opacity(0.66))
                    .child(label(duration, 12., WHITE).font_weight(FontWeight::SEMIBOLD)),
            );
    }
    tile
}

pub fn gallery(s: Store, post: Rc<Post>) -> Option<View> {
    let count = post.media.len().min(4);
    if count == 0 {
        return None;
    }
    let ratio = if count == 1 {
        post.media[0].ratio.unwrap_or(1.52).clamp(0.8, 2.)
    } else {
        1.68
    };
    let split = if count == 4 { 2 } else { 1 };
    let column = |indices: std::ops::Range<usize>| {
        view()
            .flex_1()
            .gap(px(2.))
            .children(indices.map(|i| tile(s, post.clone(), i)))
    };
    Some(
        view()
            .flex_row()
            .gap(px(2.))
            .w_full()
            .rounded(px(16.))
            .overflow_hidden()
            .mt(px(10.))
            .bg(SOFT)
            .aspect_ratio(ratio)
            .child(column(0..split))
            .child((count > 1).then(|| column(split..count))),
    )
}

pub fn viewer(s: Store, post: Rc<Post>) -> View {
    let len = post.media.len();
    let pictures = post.clone();
    let photo = element_ref();
    let zoomed = signal(false);
    let zoom = move || {
        photo.zoom_to(if zoomed.get() { 1. } else { 2.5 }, None, true);
    };
    view()
        .flex_1()
        .p_safe_area()
        .bg(BLACK)
        .pan_enabled(move || !zoomed.get())
        .on_pan_end(move |e: &PanEvent| {
            if e.cancelled || zoomed.get() {
                return;
            }
            let (x, y) = (e.translation.x.0, e.translation.y.0);
            if y.abs() > 72. && y.abs() > x.abs() {
                s.close();
            } else {
                s.slide(x);
            }
        })
        .child(
            row()
                .h(px(54.))
                .px_3()
                .child(
                    button("Close media", move || s.close())
                        .w(px(46.))
                        .h(px(46.))
                        .items_center()
                        .justify_center()
                        .child(Icon::Close.draw(24., WHITE, false)),
                )
                .child(center().flex_1().child((len > 1).then(|| {
                    bold(move || format!("{} of {len}", s.image_index.get() + 1), 16.)
                        .text_color(WHITE)
                })))
                .child(center().w(px(46.)).child(dynamic(move || {
                    if pictures.media.get(s.image_index.get())?.video.is_some() {
                        return None;
                    }
                    let (title, icon) = if zoomed.get() {
                        ("Reset zoom", Icon::ZoomOut)
                    } else {
                        ("Zoom in", Icon::ZoomIn)
                    };
                    Some(
                        button(title, zoom)
                            .w(px(46.))
                            .h(px(46.))
                            .items_center()
                            .justify_center()
                            .child(icon.draw(24., WHITE, false)),
                    )
                }))),
        )
        .child(dynamic(move || {
            let item = post.media.get(s.image_index.get())?;
            let mut content = center().flex_1();
            if let Some(url) = &item.video {
                content = content.child(
                    video(url.clone())
                        .poster(item.url.to_string())
                        .paused(false)
                        .controls(true)
                        .repeat(item.looping)
                        .muted(item.looping)
                        .flex_1()
                        .w_full()
                        .on_error(move |_: &str| s.notify("Could not play this video.")),
                );
            } else {
                let height = signal(1.);
                let ratio = item.ratio;
                content = content.child(
                    scroll()
                        .w_full()
                        .flex_1()
                        .scrollbar(false)
                        .bounces(false)
                        .zoom_range(1., 5.)
                        .center_content(true)
                        .element_ref(&photo)
                        .on_layout(move |frame: &Bounds<Points>| {
                            let size = frame.size;
                            let natural = ratio.map_or(size.height.0, |r| size.width.0 / r);
                            height.set(natural.min(size.height.0).max(1.));
                        })
                        .on_scroll(move |event: &ScrollEvent| zoomed.set(event.zoom_scale > 1.01))
                        .child(
                            image(source(&item.url))
                                .object_fit(ResizeMode::Contain)
                                .w_full()
                                .h(move || px(height.get()))
                                .on_press(move |e: &PressEvent| {
                                    if e.clicks == 2 {
                                        zoom();
                                    }
                                })
                                .label(item.alt.clone()),
                        ),
                );
            }
            Some(content.child((!item.alt.is_empty()).then(|| {
                label(item.alt.clone(), 15., WHITE)
                    .line_height(px(21.))
                    .p(px(18.))
                    .number_of_lines(4)
            })))
        }))
        .child((len > 1).then(|| {
            row().h(px(62.)).justify_center().gap(px(36.)).children(
                [
                    (Icon::Left, "Previous photo", 100.),
                    (Icon::Right, "Next photo", -100.),
                ]
                .into_iter()
                .map(|(icon, title, delta)| {
                    let disabled = move || {
                        if delta > 0. {
                            s.image_index.get() == 0
                        } else {
                            s.image_index.get() + 1 >= len
                        }
                    };
                    button(title, move || {
                        zoomed.set(false);
                        s.slide(delta);
                    })
                    .w(px(48.))
                    .h(px(48.))
                    .items_center()
                    .justify_center()
                    .disabled(disabled)
                    .opacity(move || if disabled() { 0.3 } else { 1.0_f32 })
                    .child(icon.draw(26., WHITE, false))
                }),
            )
        }))
}
