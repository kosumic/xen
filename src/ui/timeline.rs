use super::*;
use crate::store::ProfileState;
use nsh_base::input;

/// Keep the shape and spacing of the native timeline while the first page
/// loads. No placeholder is a post or an available account action.
pub fn opening(s: Store, status: &'static str) -> View {
    let long = signal(false);
    set_timeout(std::time::Duration::from_secs(10), move || long.set(true));
    let line = |width| view().h(px(12.)).w(relative(width)).bg(SOFT).rounded_full();
    view()
        .flex_1()
        .child(
            rule()
                .h(px(53.))
                .justify_center()
                .items_center()
                .child(icon(Icon::X, 27.)),
        )
        .child(
            row()
                .px_4()
                .h(px(48.))
                .gap_3()
                .child(label(status, 14., MUTED).flex_1())
                .child(
                    button("Cancel", move || s.close())
                        .h_full()
                        .justify_center()
                        .child(bold("Cancel", 15.).text_color(BLUE)),
                ),
        )
        .child(when(
            move || long.get(),
            move || {
                rule().px_4().pb_3().child(
                    button("Use x.com in Xen", move || s.continue_on_site())
                        .min_h(px(42.))
                        .justify_center()
                        .child(bold("Use x.com in Xen", 15.).text_color(BLUE)),
                )
            },
        ))
        .child(
            view().flex_1().overflow_hidden().children(
                [0.63, 0.8, 0.52, 0.68, 0.45]
                    .into_iter()
                    .enumerate()
                    .map(|(i, width)| {
                        rule()
                            .flex_row()
                            .gap(px(10.))
                            .p_4()
                            .child(view().w(px(42.)).h(px(42.)).rounded_full().bg(SOFT))
                            .child(
                                view()
                                    .flex_1()
                                    .gap_2()
                                    .child(line(0.48))
                                    .child(line(0.94))
                                    .child(line(width))
                                    .child((i % 2 == 0).then(|| {
                                        view().h(px(145.)).mt_1().rounded(px(15.)).bg(SOFT)
                                    }))
                                    .child(line(0.31).mt_2()),
                            )
                    }),
            ),
        )
}

pub fn tab(
    title: &'static str,
    active: impl Fn() -> bool + Copy + 'static,
    action: impl Fn() + 'static,
) -> View {
    button(title, action)
        .flex_1()
        .h(px(46.))
        .items_center()
        .justify_center()
        .child(dynamic(move || {
            if active() {
                bold(title, 15.5)
            } else {
                label(title, 15.5, MUTED).font_weight(FontWeight::MEDIUM)
            }
        }))
        .child(when(active, move || {
            view()
                .absolute()
                .bottom_0()
                .w(px((title.len() as f32 * 7.5).max(44.)))
                .h_1()
                .bg(BLUE)
                .rounded_full()
        }))
}

fn home_tabs(s: Store) -> View {
    rule().flex_row().h(px(46.)).children(
        [(true, "For you"), (false, "Following")]
            .into_iter()
            .map(move |(ranked, title)| {
                tab(
                    title,
                    move || s.ranked.get() == ranked,
                    move || s.home_order(ranked),
                )
            }),
    )
}

fn search_input(s: Store) -> View {
    row()
        .flex_1()
        .gap_2()
        .bg(SOFT)
        .rounded_full()
        .h(px(38.))
        .px(px(13.))
        .child(Icon::Search.draw(18., MUTED, false))
        .child(
            input()
                .test_id("search")
                .label("Search X")
                .auto_capitalize(AutoCapitalize::None)
                .auto_correct(false)
                .placeholder("Search X")
                .value(s.query)
                .on_change(move |q: &str| s.query.set(q.to_owned()))
                .on_submit(move |q: &str| s.search(q, SearchMode::Top))
                .return_key_type(ReturnKeyType::Search)
                .flex_1()
                .h(px(38.))
                .text_size(px(16.))
                .placeholder_color(move || color(MUTED))
                .text_color(INK),
        )
        .child(when(
            move || !s.query.with(String::is_empty),
            move || {
                button("Clear", move || s.search("", SearchMode::Top)).child(icon(Icon::Close, 17.))
            },
        ))
}

fn header(s: Store, key: &Feed) -> View {
    let sub = matches!(key, Feed::Profile(_) | Feed::Replies(_));
    let mut bar = row()
        .h(px(53.))
        .px_4()
        .gap(px(18.))
        .border_color(LINE)
        .border_b(px(if *key == Feed::Home { 0. } else { 0.6 }));
    bar = bar.child(if sub {
        button("Back", move || {
            s.back();
        })
        .items_center()
        .justify_center()
        .h(px(44.))
        .w_8()
        .child(icon(Icon::Back, 24.))
    } else {
        button("Account menu", move || s.panel.set(Some(Panel::Account)))
            .child(dynamic(move || avatar(&s.me.get(), 32.)))
    });
    bar = match key {
        Feed::Home => bar.child(
            button("Home timeline", move || s.top())
                .items_center()
                .justify_center()
                .flex_1()
                .h_12()
                .child(icon(Icon::X, 27.)),
        ),
        Feed::Search(..) => bar.child(search_input(s)),
        other => {
            let title = match other {
                Feed::Profile(_) => s.route.with(|r| {
                    r.profile
                        .as_ref()
                        .map(|u| u.name.clone())
                        .unwrap_or_default()
                }),
                Feed::Replies(_) => "Post".into(),
                Feed::Mentions => "Notifications".into(),
                Feed::Inbox => "Messages".into(),
                _ => "Bookmarks".into(),
            };
            bar.child(bold(title, 20.).flex_1().number_of_lines(1))
        }
    };
    bar = bar.child(
        button("Timeline settings", move || {
            s.panel.set(Some(Panel::Settings))
        })
        .items_center()
        .justify_center()
        .w_8()
        .h(px(44.))
        .child(icon(Icon::Sliders, 22.)),
    );
    let mut header = view().flex_shrink_0().child(bar);
    if *key == Feed::Home {
        header = header.child(home_tabs(s));
    }
    if let Feed::Search(q, selected) = key
        && !q.is_empty()
    {
        let selected = *selected;
        header = header.child(
            rule().flex_row().children(
                [
                    (SearchMode::Top, "Top"),
                    (SearchMode::Latest, "Latest"),
                    (SearchMode::People, "People"),
                ]
                .into_iter()
                .map(|(mode, title)| {
                    let query = q.clone();
                    tab(
                        title,
                        move || mode == selected,
                        move || s.search(&query, mode),
                    )
                }),
            ),
        );
    }
    header
}

pub(super) fn bottom(s: Store, active: &Feed) -> View {
    row()
        .border_t(px(0.6))
        .border_color(LINE)
        .h(px(54.))
        .flex_shrink_0()
        .children(
            [
                (Feed::Home, Icon::Home, "Home"),
                (
                    Feed::Search(String::new(), SearchMode::Top),
                    Icon::Search,
                    "Search",
                ),
                (Feed::Bookmarks, Icon::Bookmark, "Bookmarks"),
                (Feed::Mentions, Icon::Bell, "Notifications"),
                (Feed::Inbox, Icon::Mail, "Messages"),
            ]
            .into_iter()
            .map(|(key, icon, title)| {
                let selected = std::mem::discriminant(active) == std::mem::discriminant(&key);
                button(title, move || {
                    if s.browser.in_reader() {
                        match key {
                            Feed::Home => s.browser.reader.list.scroll_to_offset(px(0.), true),
                            Feed::Search(..) => s.browser.open_page("https://x.com/explore".into()),
                            Feed::Bookmarks => {
                                s.browser.open_page("https://x.com/i/bookmarks".into())
                            }
                            Feed::Mentions => {
                                s.browser.open_page("https://x.com/notifications".into())
                            }
                            Feed::Inbox => s.browser.open_page("https://x.com/i/chat".into()),
                            _ => {}
                        }
                    } else if selected {
                        s.top();
                        s.load(false);
                    } else {
                        s.tab(key.clone());
                    }
                })
                .flex_1()
                .h(px(54.))
                .items_center()
                .justify_center()
                .child(icon.draw(25., INK, selected))
            }),
        )
}

fn retry(s: Store) -> View {
    view()
        .p_5()
        .gap_3()
        .child(label(s.error.get(), 16., MUTED).line_height(px(22.)))
        .child(primary("Try again", move || s.retry()).self_start())
}

fn empty(s: Store) -> View {
    if !s.error.with(String::is_empty) {
        return retry(s);
    }
    let key = s.key();
    if s.read_only() && matches!(&key, Feed::Replies(_) | Feed::Profile(_)) {
        return view().p_5().child(label(
            "Only Home is available until X confirms your profile.",
            15.,
            MUTED,
        ));
    }
    let loading = s.loading.get();
    let title = if loading {
        "Loading…"
    } else {
        match &key {
            Feed::Search(q, _) if q.is_empty() => "Search posts",
            Feed::Search(..) => "No results",
            Feed::Bookmarks => "Save posts for later",
            Feed::Mentions => "No mentions yet",
            Feed::Replies(_) => "No replies yet",
            Feed::Inbox => "No conversations yet",
            Feed::Profile(_) if s.profile_tab.get() == ProfileTab::Media => "No photos or videos",
            Feed::Profile(_) if s.profile_tab.get() == ProfileTab::Replies => "No replies yet",
            _ => "No posts to show",
        }
    };
    let mut result = view().px(px(28.)).py_8().gap_3().child(bold(title, 24.));
    if loading {
        return result;
    }
    if s.page().next.is_some() {
        result = result.child(
            button("Load more", move || s.load(true))
                .py_3()
                .child(label("Load more", 16., BLUE).font_weight(FontWeight::SEMIBOLD)),
        );
    }
    match key {
        Feed::Bookmarks => result.child(
            label("Tap the bookmark on any post to find it here.", 16., MUTED).line_height(px(22.)),
        ),
        Feed::Search(q, _) if q.is_empty() => {
            if s.live() {
                result.child(
                    label(
                        "Enter a topic or @handle to search recent posts.",
                        16.,
                        MUTED,
                    )
                    .line_height(px(22.)),
                )
            } else {
                result
                    .child(
                        label(
                            "Search the offline feed or sign in for recent posts on X.",
                            16.,
                            MUTED,
                        )
                        .line_height(px(22.)),
                    )
                    .children(
                        ["Dolomites", "Manhattan", "@noahellis", "sunrise"]
                            .into_iter()
                            .map(move |q| {
                                button(q, move || s.search(q, SearchMode::Top))
                                    .flex_row()
                                    .items_center()
                                    .gap_4()
                                    .h_12()
                                    .border_b(px(0.6))
                                    .border_color(LINE)
                                    .child(Icon::Search.draw(19., MUTED, false))
                                    .child(label(q, 17., INK))
                            }),
                    )
            }
        }
        _ => result,
    }
}

fn connect_inbox(s: Store) -> View {
    if s.website() {
        return view()
            .p_8()
            .gap_4()
            .child(icon(Icon::Mail, 38.))
            .child(bold("Your messages", 28.))
            .child(
                label(
                    "Private conversations stay in X Chat. Open X to read and send messages.",
                    16.,
                    MUTED,
                )
                .line_height(px(23.)),
            )
            .child(
                primary("Open X Chat", move || {
                    s.external("https://x.com/i/chat".into())
                })
                .min_h(px(44.)),
            );
    }
    let live = s.live();
    let title = if live {
        "Connect inbox"
    } else {
        "Sign in with X"
    };
    let message = if live {
        "X requires permission to read messages to show your inbox. Xen requests conversation names, participants and unread status. Message contents stay in X Chat."
    } else {
        "Sign in to X or open X Chat for private conversations."
    };
    view()
        .p_8()
        .gap_4()
        .child(icon(Icon::Mail, 38.))
        .child(bold("Your messages", 28.))
        .child(label(message, 16., MUTED).line_height(px(23.)))
        .child(
            primary(title, move || {
                if live {
                    s.login(s.client_id(), true);
                } else {
                    s.native_login();
                }
            })
            .min_h(px(44.)),
        )
        .child(
            button("Open X Chat", move || {
                s.external("https://x.com/i/chat".into())
            })
            .py_3()
            .child(label("Open X Chat", 16., BLUE).font_weight(FontWeight::SEMIBOLD)),
        )
}

fn chat(s: Store, chat: Conversation) -> View {
    let link = format!("https://x.com/i/chat/{}", chat.id);
    let title = chat.name;
    button(title.clone(), move || s.external(link.clone()))
        .flex_row()
        .items_center()
        .p_4()
        .gap_3()
        .child(if let Some(user) = &chat.person {
            avatar(user, 48.)
        } else {
            center()
                .bg(SOFT)
                .rounded_full()
                .w_12()
                .h_12()
                .child(icon(Icon::User, 26.))
        })
        .child(
            view()
                .flex_1()
                .gap_1()
                .child(bold(title, 16.).number_of_lines(1))
                .child(
                    chat.person
                        .map(|u| label(format!("@{}", u.username), 15., MUTED)),
                ),
        )
        .child(chat.updated.map(|time| label(ago(time), 14., MUTED)))
        .child(chat.unread.then(|| {
            view()
                .w(px(9.))
                .h(px(9.))
                .rounded_full()
                .bg(BLUE)
                .label("Unread")
        }))
}

fn content(s: Store, key: &Feed) -> View {
    if *key == Feed::Inbox && !s.inbox.get() {
        return connect_inbox(s);
    }
    let people = matches!(key, Feed::Search(_, SearchMode::People));
    let inbox = *key == Feed::Inbox;
    let data = computed(move || {
        if people || inbox {
            s.page()
        } else {
            Page {
                posts: s.rows(),
                ..Page::default()
            }
        }
    });
    let length = move || data.with(|p| p.posts.len() + p.people.len() + p.conversations.len());
    let list = list(length, move |pos| {
        let post = computed(move || data.with(|p| p.posts.get(pos.index()).cloned()));
        dynamic(move || {
            if people {
                data.with(|p| p.people.get(pos.index()).cloned())
                    .map(|u| posts::person(s, u))
            } else if inbox {
                data.with(|p| p.conversations.get(pos.index()).cloned())
                    .map(|c| chat(s, c))
            } else {
                post.get().map(|p| posts::post_row(s, p, false))
            }
        })
    })
    .element_ref(&s.list)
    .keys(move || {
        data.with(|p| {
            p.posts
                .iter()
                .map(|item| item.id.clone())
                .chain(p.people.iter().map(|u| u.id.clone()))
                .chain(p.conversations.iter().map(|c| c.id.clone()))
                .collect::<Vec<_>>()
        })
    })
    .estimated_item_size(px(if people || inbox { 104. } else { 236. }))
    .flex_1()
    .content_padding_bottom(px(90.))
    .keyboard_taps(KeyboardTaps::Handled)
    .scrollbar(false)
    .refreshing(s.loading)
    .on_refresh(move || s.load(false))
    .on_scroll(move |e: &ScrollEvent| {
        s.offset.replace(e.offset.y.0);
    })
    .on_load_more(move || s.more())
    .header(dynamic(move || {
        let route = s.route.get();
        if let Some(user) = route.profile {
            Some(posts::profile(s, &user, true))
        } else if let Some(post) = route.parent {
            Some(posts::post_row(s, post, true))
        } else if inbox {
            Some(view().p_4().child(label(
                "Open a conversation in X Chat to read and reply.",
                15.,
                MUTED,
            )))
        } else {
            None
        }
    }))
    .empty(dynamic(move || empty(s)))
    .footer(when(
        move || length() > 0 && !s.error.with(String::is_empty),
        move || retry(s),
    ));
    let mut content = swipe(s).flex_1().min_h_0().child(list);
    if !inbox {
        content = content.child(when(
            move || !s.read_only(),
            move || {
                button("Compose", move || s.compose(s.route.get().parent, false))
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
                    .child(Icon::Plus.draw(30., WHITE, false))
            },
        ));
    }
    content
}

pub fn screen(s: Store) -> impl IntoElement {
    let active = computed(move || s.key());
    dynamic(move || {
        let key = active.get();
        view()
            .flex_1()
            .min_h_0()
            .child(header(s, &key))
            .child((key == Feed::Home).then(|| {
                dynamic(move || {
                    s.profile_state.get().map(|state| {
                        let title = match state {
                            ProfileState::Checking => "Confirming your profile with X…",
                            _ => "Read-only Home",
                        };
                        rule()
                            .flex_row()
                            .items_center()
                            .px_4()
                            .min_h(px(38.))
                            .gap_2()
                            .child(label(title, 14., MUTED).flex_1())
                            .child(match state {
                                ProfileState::Retry(_) => {
                                    button("Retry check", move || s.retry_profile())
                                        .min_h(px(38.))
                                        .justify_center()
                                        .child(bold("Retry check", 14.).text_color(BLUE))
                                }
                                ProfileState::Limited(_) => {
                                    button("Details", move || s.panel.set(Some(Panel::Account)))
                                        .min_h(px(38.))
                                        .justify_center()
                                        .child(bold("Details", 14.).text_color(BLUE))
                                }
                                ProfileState::Checking => view(),
                            })
                    })
                })
            }))
            .child(content(s, &key))
            .child(when(move || !s.read_only(), move || bottom(s, &key)))
    })
}
