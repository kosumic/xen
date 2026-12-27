use super::*;
use chrono::DateTime;
use std::rc::Rc;
use unicode_segmentation::UnicodeSegmentation;

const PINK: AdaptiveColor = AdaptiveColor::rgb(0xf91880, 0xf91880);
const GREEN: AdaptiveColor = AdaptiveColor::rgb(0x00ba7c, 0x00ba7c);

fn action(
    title: &'static str,
    icon: Icon,
    n: u64,
    color: AdaptiveColor,
    filled: bool,
    press: impl Fn() + 'static,
) -> View {
    button(title, press)
        .flex_row()
        .items_center()
        .h(px(36.))
        .min_w(px(24.))
        .gap_1()
        .hit_slop(Edges::all(px(4.)))
        .child(icon.draw(18., color, filled))
        .child((n > 0).then(|| label(count(n), 12.5, color).number_of_lines(1)))
}

fn actions(s: Store, post: &Rc<Post>, large: bool) -> View {
    if s.read_only() {
        let share = post.clone();
        return row()
            .justify_between()
            .items_center()
            .mt(px(2.))
            .children(
                [
                    (Icon::Reply, post.replies),
                    (Icon::Repost, post.reposts),
                    (Icon::Heart, post.likes),
                    (Icon::Stats, post.views),
                ]
                .into_iter()
                .map(|(glyph, n)| {
                    row()
                        .items_center()
                        .gap_1()
                        .child(glyph.draw(17., MUTED, false))
                        .child((n > 0).then(|| label(count(n), 12.5, MUTED).number_of_lines(1)))
                }),
            )
            .child(action(
                "Share post",
                Icon::Share,
                0,
                MUTED,
                false,
                move || s.share(&share),
            ));
    }
    let reply = post.clone();
    let repost = post.clone();
    let like = post.clone();
    let bookmark = post.clone();
    let share = post.clone();
    let details = post.clone();
    row()
        .justify_between()
        .mt(px(2.))
        .child(action(
            "Reply",
            Icon::Reply,
            post.replies,
            MUTED,
            false,
            move || s.compose(Some(reply.clone()), false),
        ))
        .child(action(
            if post.reposted {
                "Undo repost"
            } else {
                "Repost"
            },
            Icon::Repost,
            post.reposts,
            if post.reposted { GREEN } else { MUTED },
            false,
            move || s.select(Panel::Menu, repost.clone()),
        ))
        .child(action(
            if post.liked { "Unlike" } else { "Like" },
            Icon::Heart,
            post.likes,
            if post.liked { PINK } else { MUTED },
            post.liked,
            move || s.toggle(like.clone(), Action::Like),
        ))
        .child((!large).then(|| {
            button("Open post", move || s.thread(details.clone()))
                .flex_row()
                .items_center()
                .h(px(36.))
                .gap_1()
                .flex_shrink_1()
                .overflow_hidden()
                .child(Icon::Stats.draw(17., MUTED, false))
                .child(label(count(post.views), 12.5, MUTED).number_of_lines(1))
        }))
        .child(
            row()
                .gap(px(5.))
                .child(action(
                    if post.saved {
                        "Remove bookmark"
                    } else {
                        "Bookmark"
                    },
                    Icon::Bookmark,
                    0,
                    if post.saved { BLUE } else { MUTED },
                    post.saved,
                    move || s.toggle(bookmark.clone(), Action::Bookmark),
                ))
                .child(action(
                    "Share post",
                    Icon::Share,
                    0,
                    MUTED,
                    false,
                    move || s.share(&share),
                )),
        )
}

// Keep very long notes readable in a list without cutting a link or a joined emoji.
fn excerpt(text: &str) -> &str {
    let mut lines = 1;
    let Some(mut end) = text
        .grapheme_indices(true)
        .enumerate()
        .find_map(|(n, (i, g))| {
            if g.ends_with('\n') {
                lines += 1;
            }
            (n == 280 || lines > 8).then_some(i)
        })
    else {
        return text;
    };
    if let Some(link) = LINKS
        .find_iter(text)
        .find(|m| m.start() < end && end < m.end())
    {
        end = link.start();
    } else if !text[end..].starts_with(char::is_whitespace)
        && let Some(space) = text[..end].rfind(char::is_whitespace)
        && end - space <= 24
        && space > 0
    {
        end = space;
    }
    text[..end].trim_end()
}

pub(super) fn body_text(s: Store, post: &Rc<Post>, large: bool) -> Text {
    let size = if large { 20. } else { 16. };
    // Page text is display data only. The reader's containing button opens
    // the validated post on X, including for links and truncated text.
    let reader = s.browser.in_reader();
    let copy = post.clone();
    let mut body = label("", size, INK)
        .line_height(px(if large { 26. } else { 21. }))
        .mt(px(if large { 12. } else { 1. }))
        .when(!large && !reader, move |v| {
            v.on_press(move |_: &PressEvent| s.thread(copy.clone()))
        });
    let visible = if large {
        &post.text
    } else {
        excerpt(&post.text)
    };
    let mut end = 0;
    for link in LINKS.find_iter(visible) {
        if link.start() > end {
            body = body.child(text(visible[end..link.start()].to_owned()));
        }
        let target = link.as_str().to_owned();
        let link_text = text(target.clone()).text_color(BLUE);
        body = body.child(if reader {
            link_text
        } else {
            link_text.on_press(move |_: &PressEvent| s.open_link(&target))
        });
        end = link.end();
    }
    if end < visible.len() {
        body = body.child(text(visible[end..].to_owned()));
    }
    if visible.len() < post.text.len() {
        body = body
            .child(text("… "))
            .child(text("Show more").text_color(BLUE));
    }
    body
}

fn quoted(s: Store, post: &Rc<Post>) -> View {
    let quote = post.clone();
    view()
        .mt(px(9.))
        .p_3()
        .border_1()
        .border_color(LINE)
        .rounded(px(14.))
        .on_press(move |_: &PressEvent| s.thread(quote.clone()))
        .child(
            row()
                .gap(px(5.))
                .mb(px(6.))
                .child(avatar(&post.author, 20.))
                .child(name(&post.author, 14.))
                .child(
                    label(
                        format!("@{} · {}", post.author.username, ago(post.created)),
                        14.,
                        MUTED,
                    )
                    .flex_shrink_1()
                    .number_of_lines(1),
                ),
        )
        .child(
            label(post.text.clone(), 15., INK)
                .line_height(px(20.))
                .number_of_lines(5),
        )
        .child(media::gallery(s, post.clone()))
}

fn content(s: Store, post: &Rc<Post>, large: bool) -> View {
    let date = DateTime::from_timestamp_millis(post.created)
        .map(|t| t.format("%-d %b %Y %H:%M UTC").to_string())
        .unwrap_or_default();
    view()
        .child((!post.text.is_empty()).then(|| body_text(s, post, large)))
        .child(media::gallery(s, post.clone()))
        .child(post.quote.as_ref().map(|q| quoted(s, q)))
        .child(large.then(|| {
            rule().py_3().child(label(
                format!("{date} · {} Views", count(post.views)),
                14.,
                MUTED,
            ))
        }))
        .child(actions(s, post, large))
}

pub fn post_row(s: Store, post: Rc<Post>, large: bool) -> View {
    let author = post.author.clone();
    let profile = move || s.profile(author.clone());
    let menu = post.clone();
    let byline = if large {
        view().gap(px(1.)).items_start()
    } else {
        row().gap_1()
    };
    rule()
        .px_4()
        .pt_3()
        .pb(px(3.))
        .bg(BG)
        .child(post.repost_by.as_ref().map(|by| {
            row()
                .gap(px(7.))
                .pl(px(27.))
                .pb(px(5.))
                .child(Icon::Repost.draw(15., MUTED, false))
                .child(
                    label(format!("{} reposted", by.name), 13., MUTED)
                        .font_weight(FontWeight::SEMIBOLD),
                )
        }))
        .child(
            view()
                .flex_row()
                .gap(px(10.))
                .child(
                    button(post.author.name.clone(), profile.clone())
                        .self_start()
                        .child(avatar(&post.author, 42.)),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w_0()
                        .child(
                            row()
                                .gap_1()
                                .child(
                                    byline
                                        .flex_1()
                                        .min_w_0()
                                        .on_press(move |_: &PressEvent| profile())
                                        .child(name(&post.author, if large { 17. } else { 15.5 }))
                                        .child(
                                            label(
                                                format!("@{}", post.author.username),
                                                14.5,
                                                MUTED,
                                            )
                                            .number_of_lines(1)
                                            .flex_shrink(2.),
                                        )
                                        .child((!large).then(|| {
                                            label(format!("· {}", ago(post.created)), 14.5, MUTED)
                                        })),
                                )
                                .child(
                                    button("More actions", move || {
                                        s.select(Panel::Menu, menu.clone())
                                    })
                                    .h(px(20.))
                                    .w(px(28.))
                                    .items_end()
                                    .justify_center()
                                    .hit_slop(Edges::all(px(9.)))
                                    .child(Icon::More.draw(19., MUTED, false)),
                                ),
                        )
                        .child((!large).then(|| content(s, &post, false))),
                ),
        )
        .child(large.then(|| content(s, &post, true)))
}

pub fn follow(s: Store, user: &User) -> impl IntoElement {
    let user = user.clone();
    dynamic(move || {
        if s.read_only() || s.me.with(|me| me.id == user.id) {
            return None;
        }
        let status = s.relationship(&user);
        let label = match status {
            Relationship::Follow => "Follow",
            Relationship::Following => "Following",
            Relationship::Pending => "Pending",
        };
        let enable = status == Relationship::Follow;
        let target = user.clone();
        Some(
            button(format!("{label} @{}", user.username), move || {
                s.follow(&target)
            })
            .items_center()
            .justify_center()
            .rounded_full()
            .min_h(px(34.))
            .border_1()
            .border_color(if enable { INK } else { LINE })
            .bg(if enable { INK } else { BG })
            .px(px(18.))
            .child(bold(label, 15.).text_color(if enable { BG } else { INK })),
        )
    })
}

pub fn person(s: Store, user: User) -> View {
    let a = user.clone();
    let b = user.clone();
    rule()
        .flex_row()
        .p_4()
        .gap_3()
        .child(
            button(user.name.clone(), move || s.profile(a.clone()))
                .self_start()
                .child(avatar(&user, 44.)),
        )
        .child(
            view()
                .flex_1()
                .gap_1()
                .child(
                    row()
                        .gap_2()
                        .child(
                            view()
                                .flex_1()
                                .on_press(move |_: &PressEvent| s.profile(b.clone()))
                                .child(name(&user, 16.))
                                .child(
                                    label(format!("@{}", user.username), 15., MUTED)
                                        .number_of_lines(1),
                                ),
                        )
                        .child(follow(s, &user)),
                )
                .child((!user.description.is_empty()).then(|| {
                    label(user.description, 15., INK)
                        .line_height(px(20.))
                        .number_of_lines(3)
                })),
        )
}

pub fn profile(s: Store, user: &User, full: bool) -> View {
    let banner = full && !user.profile_banner_url.is_empty();
    let stats = &user.public_metrics;
    rule()
        .child(banner.then(|| {
            view().w_full().bg(SOFT).aspect_ratio(3.).child(
                image(media::source(&user.profile_banner_url))
                    .w_full()
                    .h_full()
                    .object_fit(ResizeMode::Cover),
            )
        }))
        .child(
            view()
                .p(px(18.))
                .gap(px(5.))
                .child(
                    row()
                        .justify_between()
                        .child(
                            view()
                                .p(px(if full { 4. } else { 0. }))
                                .mt(px(if banner { -57. } else { 0. }))
                                .bg(BG)
                                .rounded_full()
                                .child(avatar(user, if full { 78. } else { 68. })),
                        )
                        .child(full.then(|| follow(s, user))),
                )
                .child(name(user, 21.))
                .child(label(format!("@{}", user.username), 15., MUTED))
                .child((!user.description.is_empty()).then(|| {
                    label(user.description.clone(), 15., INK)
                        .line_height(px(21.))
                        .mt(px(5.))
                }))
                .child(
                    (stats.following_count + stats.followers_count > 0).then(|| {
                        row()
                            .mt(px(6.))
                            .gap_1()
                            .child(bold(count(stats.following_count), 14.))
                            .child(label("Following", 14., MUTED).mr_3())
                            .child(bold(count(stats.followers_count), 14.))
                            .child(label("Followers", 14., MUTED))
                    }),
                ),
        )
        .child(full.then(|| {
            row().children(
                [
                    (ProfileTab::Posts, "Posts"),
                    (ProfileTab::Replies, "Replies"),
                    (ProfileTab::Media, "Media"),
                ]
                .into_iter()
                .map(move |(tab, title)| {
                    timeline::tab(
                        title,
                        move || s.profile_tab.get() == tab,
                        move || {
                            s.profile_tab.set(tab);
                            s.top();
                        },
                    )
                }),
            )
        }))
}
