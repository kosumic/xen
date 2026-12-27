//! Rust reading view over the current, already loaded x.com Home page.
use super::*;
use crate::site::reader::Row;

fn article(s: Store, item: &Row) -> View {
    let post = &item.post;
    let target = post.clone();
    let share = post.clone();
    let mut details = row().justify_between().mt_2().mb_1();
    for (glyph, value) in [Icon::Reply, Icon::Repost, Icon::Heart]
        .into_iter()
        .zip(&item.metrics)
    {
        details = details.child(
            row()
                .gap_1()
                .child(glyph.draw(18., MUTED, false))
                .child(label(value.clone(), 13., MUTED)),
        );
    }
    details = details.child(
        button("Share post", move || s.share(&share))
            .min_h(px(36.))
            .min_w(px(36.))
            .justify_center()
            .items_end()
            .child(Icon::Share.draw(18., MUTED, false)),
    );
    let text = if post.text.is_empty() && post.media.is_empty() {
        label("View post on X", 16., BLUE)
    } else {
        label(post.text.clone(), 16., INK).line_height(px(21.))
    };
    rule()
        .flex_row()
        .gap(px(10.))
        .px_4()
        .pt_3()
        .bg(BG)
        .on_press(move |_: &PressEvent| s.browser.open_post(&target))
        .child(avatar(&post.author, 42.))
        .child(
            view()
                .flex_1()
                .min_w_0()
                .child(
                    row()
                        .gap_1()
                        .child(name(&post.author, 15.5))
                        .child(
                            label(format!("@{}", post.author.username), 14.5, MUTED)
                                .number_of_lines(1)
                                .flex_shrink(2.),
                        )
                        .child(label(format!("· {}", ago(post.created)), 14.5, MUTED)),
                )
                .child(text)
                .child(media::gallery(s, post.clone()))
                .child(details),
        )
}

pub fn screen(s: Store) -> View {
    let rows = s.browser.rows;
    let back = move || s.browser.leave_reader();
    let header = rule()
        .flex_row()
        .items_center()
        .h(px(54.))
        .px_3()
        .gap_3()
        .child(
            button("Back to x.com", back)
                .w_10()
                .h_10()
                .justify_center()
                .items_center()
                .child(icon(Icon::Back, 24.)),
        )
        .child(bold("Home", 20.).flex_1())
        .child(label("Reader", 14., MUTED).px_2());
    let posts = list(
        move || rows.with(Vec::len),
        move |position| {
            dynamic(move || {
                rows.with(|items| items.get(position.index()).map(|post| article(s, post)))
            })
        },
    )
    .keys(move || rows.with(|items| items.iter().map(|r| r.post.id.clone()).collect::<Vec<_>>()))
    .flex_1()
    .scrollbar(false)
    .estimated_item_size(px(220.))
    .footer(
        center()
            .p_5()
            .gap_3()
            .child(label("These are the posts loaded on Home.", 14., MUTED))
            .child(primary("Continue on x.com", back)),
    );
    view()
        .absolute()
        .top_0()
        .left_0()
        .bottom_0()
        .right_0()
        .bg(BG)
        .child(header)
        .child(posts)
}
