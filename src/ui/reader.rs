//! Home is a native list. X's own page still owns sign-in, account changes
//! and destinations such as replies, profiles and messages.
use super::*;
use crate::{site::reader::Row, store::ReaderSheet};
use std::rc::Rc;

fn article(s: Store, item: &Row) -> View {
    let post = &item.post;
    let target = post.clone();
    let more = post.clone();
    let share = post.clone();
    let author = post.author.username.clone();
    let mut details = row().justify_between().mt_1();
    for ((title, glyph, on, accent), value) in [
        ("Replies", Icon::Reply, false, MUTED),
        (
            "Reposts",
            Icon::Repost,
            post.reposted,
            AdaptiveColor::rgb(0x00875b, 0x00ba7c),
        ),
        (
            "Likes",
            Icon::Heart,
            post.liked,
            AdaptiveColor::rgb(0xe71365, 0xf91880),
        ),
        ("Views", Icon::Stats, false, MUTED),
    ]
    .into_iter()
    .zip(&item.metrics)
    {
        let tint = if on { accent } else { MUTED };
        let open = post.clone();
        details = details.child(
            button(format!("{title} {value} · Open post on X"), move || {
                s.browser.open_post(&open)
            })
            .flex_row()
            .items_center()
            .min_h(px(38.))
            .min_w(px(24.))
            .gap_1()
            .flex_shrink_1()
            .child(glyph.draw(17., tint, glyph == Icon::Heart && on))
            .child(
                label(value.clone(), 12.5, tint)
                    .number_of_lines(1)
                    .flex_shrink_1(),
            ),
        );
    }
    let mark = post.clone();
    details = details
        .child(
            button("Open on X to bookmark", move || s.browser.open_post(&mark))
                .min_h(px(38.))
                .min_w(px(25.))
                .items_center()
                .justify_center()
                .child(Icon::Bookmark.draw(17., if post.saved { BLUE } else { MUTED }, post.saved)),
        )
        .child(
            button("Share post", move || s.share(&share))
                .min_h(px(38.))
                .min_w(px(25.))
                .justify_center()
                .items_end()
                .child(Icon::Share.draw(18., MUTED, false)),
        );
    let text = if post.text.is_empty() && post.media.is_empty() {
        Some(label("View post on X", 16., BLUE))
    } else {
        (!post.text.is_empty()).then(|| posts::body_text(s, post, false))
    };
    rule()
        .bg(BG)
        .px_4()
        .pt_3()
        .child(post.repost_by.as_ref().map(|user| {
            row()
                .pl(px(24.))
                .pb_1()
                .gap_2()
                .child(Icon::Repost.draw(15., MUTED, false))
                .child(
                    bold(format!("{} reposted", user.name), 13.)
                        .text_color(MUTED)
                        .number_of_lines(1),
                )
        }))
        .child(
            view()
                .flex_row()
                .gap(px(10.))
                .child(
                    button(format!("Open @{author}"), move || {
                        s.browser.open_page(format!("https://x.com/{author}"))
                    })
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
                                .child(name(&post.author, 15.5))
                                .child(
                                    label(format!("@{}", post.author.username), 14.5, MUTED)
                                        .number_of_lines(1)
                                        .flex_shrink(2.),
                                )
                                .child(label(format!("· {}", ago(post.created)), 14.5, MUTED))
                                .child(view().flex_1())
                                .child(
                                    button("More actions", move || {
                                        s.browser
                                            .reader
                                            .sheet
                                            .set(Some(ReaderSheet::Post(more.clone())))
                                    })
                                    .w(px(32.))
                                    .h(px(24.))
                                    .items_end()
                                    .justify_center()
                                    .child(Icon::More.draw(20., MUTED, false)),
                                ),
                        )
                        .child(
                            view()
                                .role(AccessibilityRole::Button)
                                .label("Open post")
                                .on_press(move |_: &PressEvent| s.browser.open_post(&target))
                                .child(text),
                        )
                        .child(media::gallery(s, post.clone()))
                        .child(details),
                ),
        )
}

fn bar(s: Store) -> View {
    let reader = s.browser.reader;
    rule()
        .flex_shrink_0()
        .child(
            row()
                .h(px(53.))
                .px_4()
                .child(
                    button("Account menu", move || {
                        reader.sheet.set(Some(ReaderSheet::Options))
                    })
                    .w(px(40.))
                    .h(px(44.))
                    .justify_center()
                    .child(avatar(&User::default(), 32.)),
                )
                .child(
                    button("Home timeline", move || {
                        reader.list.scroll_to_offset(px(0.), true)
                    })
                    .flex_1()
                    .h_full()
                    .items_center()
                    .justify_center()
                    .child(icon(Icon::X, 27.)),
                )
                .child(
                    button("Show x.com", move || s.show_site())
                        .w(px(40.))
                        .h(px(44.))
                        .justify_center()
                        .items_end()
                        .child(icon(Icon::Link, 21.)),
                ),
        )
        .child(when(
            move || reader.ranked.get().is_some(),
            move || {
                row().h(px(46.)).children(
                    [(true, "For you"), (false, "Following")].into_iter().map(
                        move |(ranked, title)| {
                            timeline::tab(
                                title,
                                move || reader.ranked.get() == Some(ranked),
                                move || s.select_home(ranked),
                            )
                        },
                    ),
                )
            },
        ))
}

fn options(s: Store) -> View {
    let reader = s.browser.reader;
    let explanation = "X supplies the posts. Xen filters and displays them on this device. Open a post on X to reply or react.";
    view()
        .pb_2()
        .child(bold("Home", 21.).px_5().pb_2())
        .child(
            label(explanation, 15., MUTED)
                .line_height(px(21.))
                .px_5()
                .pb_3(),
        )
        .child(panels::option("Refresh Home", Icon::Home, move || {
            reader.sheet.set(None);
            s.refresh_home();
        }))
        .child(panels::option("Show x.com", Icon::Link, move || {
            s.show_site()
        }))
        .child(dynamic(move || {
            let hidden = s.prefs.with(|p| p.filters.hide_reposts);
            let title = if hidden {
                "Show reposts"
            } else {
                "Hide reposts"
            };
            panels::option(title, Icon::Repost, move || {
                s.settings(|p| p.filters.hide_reposts = !hidden);
                reader.sheet.set(None);
            })
        }))
        .child(when(
            move || s.prefs.with(|p| !p.filters.hidden.is_empty()),
            move || {
                panels::option("Restore hidden posts", Icon::Check, move || {
                    s.settings(|p| p.filters.hidden.clear());
                    reader.sheet.set(None);
                })
            },
        ))
        .child(panels::option("Sign out", Icon::Close, move || {
            reader.sheet.set(None);
            s.clear_site();
        }))
}

fn post_menu(s: Store, post: Rc<Post>) -> View {
    let link = post.url();
    let id = post.id.clone();
    let reader = s.browser.reader;
    view()
        .pb_2()
        .child(panels::option("Open on X", Icon::X, move || {
            s.browser.open_post(&post)
        }))
        .child(panels::option("Copy post link", Icon::Link, move || {
            reader.sheet.set(None);
            s.copy(link.clone());
        }))
        .child(panels::option("Hide this post", Icon::Close, move || {
            s.settings(|p| {
                p.filters.hidden.insert(id.clone());
            });
            reader.sheet.set(None);
            s.notify("Post hidden");
            s.undo.set(Some(id.clone()));
        }))
}

fn sheet(s: Store, which: ReaderSheet) -> View {
    let overlay = view().absolute().top_0().left_0().bottom_0().right_0();
    let menu = match which {
        ReaderSheet::Options => options(s),
        ReaderSheet::Post(post) => post_menu(s, post),
        ReaderSheet::Photos(post) => return overlay.child(media::viewer(s, post)),
    };
    overlay
        .justify_end()
        .child(
            button("Dismiss", move || s.browser.reader.sheet.set(None))
                .absolute()
                .top_0()
                .left_0()
                .bottom_0()
                .right_0()
                .bg(BLACK.opacity(0.50)),
        )
        .child(
            view()
                .bg(BG)
                .rounded_t(px(20.))
                .max_h(relative(0.92))
                .child(
                    view()
                        .self_center()
                        .my_3()
                        .w(px(38.))
                        .h_1()
                        .rounded_full()
                        .bg(LINE),
                )
                .child(scroll().flex_shrink_1().child(menu)),
        )
}

pub fn screen(s: Store) -> View {
    let reader = s.browser.reader;
    let rows = computed(move || {
        s.prefs.with(|p| {
            reader.rows.with(|items| {
                items
                    .iter()
                    .filter(|row| p.filters.allows(&row.post))
                    .cloned()
                    .collect::<Vec<_>>()
            })
        })
    });
    let previous = stored(0.);
    let posts = list(
        move || rows.with(Vec::len),
        move |position| {
            let item = computed(move || rows.with(|items| items.get(position.index()).cloned()));
            dynamic(move || item.get().map(|post| article(s, &post)))
        },
    )
    .element_ref(&reader.list)
    .keys(move || rows.with(|items| items.iter().map(|r| r.post.id.clone()).collect::<Vec<_>>()))
    .flex_1()
    .content_padding_bottom(px(76.))
    .scrollbar(false)
    .estimated_item_size(px(220.))
    .refreshing(false)
    .on_refresh(move || s.refresh_home())
    .on_scroll(move |e: &ScrollEvent| {
        let y = e.offset.y.0;
        let before = previous.replace(y);
        if y > before
            && y > 16.
            && y + e.size.height.0 + 160. >= e.content_size.height.0
            && !reader.stalled.get()
            && !reader.busy.get()
        {
            s.more_home();
        }
    })
    .empty(
        center()
            .p_5()
            .gap_3()
            .child(label("All loaded posts are hidden.", 15., MUTED))
            .child(primary("Load more", move || s.more_home())),
    )
    .footer(when(
        move || !rows.with(Vec::is_empty),
        move || {
            center()
                .py_2()
                .gap_1()
                .child(when(
                    move || reader.stalled.get(),
                    move || label("No more posts loaded yet.", 14., MUTED),
                ))
                .child(
                    button("Load more posts", move || s.more_home())
                        .min_h(px(44.))
                        .justify_center()
                        .child(label(
                            move || {
                                if reader.busy.get() {
                                    "Loading…"
                                } else {
                                    "Load more posts"
                                }
                            },
                            15.,
                            BLUE,
                        )),
                )
        },
    ));
    let show_overlay = move || reader.sheet.get().is_some();
    view()
        .absolute()
        .top_0()
        .left_0()
        .bottom_0()
        .right_0()
        .bg(BG)
        .child(
            view()
                .flex_1()
                .accessibility_elements_hidden(show_overlay)
                .child(bar(s))
                .child(
                    view()
                        .flex_1()
                        .min_h_0()
                        .pan_activation(PanActivation {
                            active_offset_x: Some(px(24.)),
                            fail_offset_y: Some(px(15.)),
                            ..Default::default()
                        })
                        .on_pan_end(move |e: &PanEvent| {
                            let (x, y) = (e.translation.x.0, e.translation.y.0);
                            if !e.cancelled
                                && x.abs() > 55.
                                && x.abs() > y.abs()
                                && reader.ranked.get() != Some(x > 0.)
                            {
                                s.select_home(x > 0.);
                            }
                        })
                        .child(posts)
                        .child(
                            button("Compose on X", move || {
                                s.browser.open_page("https://x.com/compose/post".into())
                            })
                            .absolute()
                            .right(px(18.))
                            .bottom(px(18.))
                            .w(px(58.))
                            .h(px(58.))
                            .rounded_full()
                            .bg(BLUE)
                            .items_center()
                            .justify_center()
                            .shadow_md()
                            .child(Icon::Plus.draw(30., WHITE, false)),
                        ),
                )
                .child(timeline::bottom(s, &Feed::Home)),
        )
        .child(dynamic(move || {
            reader.sheet.get().map(|which| sheet(s, which))
        }))
}
