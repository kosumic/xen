use super::*;
use crate::{
    auth::CALLBACK,
    site::login as website,
    store::{ProfileState, Theme, WebState},
};
use nsh_base::input;
use nsh_core::WebLoad;
use std::{rc::Rc, time::Duration};

pub(super) fn option(
    title: impl Into<String>,
    icon_name: Icon,
    press: impl Fn() + 'static,
) -> View {
    let title = title.into();
    button(title.clone(), press)
        .flex_row()
        .items_center()
        .px_5()
        .min_h(px(55.))
        .gap(px(18.))
        .child(icon(icon_name, 23.))
        .child(
            label(title, 17., INK)
                .font_weight(FontWeight::MEDIUM)
                .flex_1(),
        )
}

fn heading(s: Store, title: &'static str) -> View {
    rule()
        .flex_row()
        .items_center()
        .h(px(54.))
        .px_3()
        .gap(px(14.))
        .child(
            button("Close", move || s.close())
                .w_10()
                .h_10()
                .items_center()
                .justify_center()
                .child(icon(Icon::Back, 24.)),
        )
        .child(bold(title, 20.))
}

fn account(s: Store) -> View {
    if let Some(state) = s.profile_state.get() {
        let message = match &state {
            ProfileState::Checking => "Confirming your profile with X…".to_owned(),
            ProfileState::Retry(detail) | ProfileState::Limited(detail) => {
                format!("Xen couldn’t confirm your profile. {detail} You can still read Home.")
            }
        };
        return view().flex_1().child(
            scroll()
                .flex_1()
                .child(
                    view()
                        .p_5()
                        .gap_3()
                        .child(icon(Icon::X, 30.))
                        .child(bold("Read-only Home", 21.))
                        .child(label(message, 15., MUTED).line_height(px(21.)))
                        .child(matches!(state, ProfileState::Retry(_)).then(|| {
                            primary("Retry check", move || s.retry_profile()).self_start()
                        })),
                )
                .child(option("Timeline settings", Icon::Sliders, move || {
                    s.panel.set(Some(Panel::Settings))
                }))
                .child(
                    (state != ProfileState::Checking)
                        .then(|| option("Use x.com in Xen", Icon::X, move || s.continue_on_site())),
                )
                .child(option("Sign out", Icon::Close, move || s.logout(false))),
        );
    }
    let live = s.live();
    view().flex_1().child(
        scroll()
            .flex_1()
            .child(posts::profile(s, &s.me.get(), false))
            .child(option("Profile", Icon::User, move || s.profile(s.me.get())))
            .child(option("Bookmarks", Icon::Bookmark, move || {
                s.tab(Feed::Bookmarks)
            }))
            .child(option("Timeline settings", Icon::Sliders, move || {
                s.panel.set(Some(Panel::Settings))
            }))
            .child(rule().my_2())
            .child(if live {
                option("Sign out", Icon::X, move || s.logout(false))
            } else {
                option("Sign in with X", Icon::X, move || s.native_login())
            })
            .child(
                (!live)
                    .then(|| option("Exit offline preview", Icon::Close, move || s.logout(false))),
            ),
    )
}

fn muted_words(s: Store) -> View {
    let words = signal(s.prefs.with_untracked(|p| p.filters.words.clone()));
    let field = input()
        .test_id("muted")
        .label("Muted words")
        .value(words)
        .on_change(move |text: &str| words.set(text.to_owned()))
        .auto_capitalize(AutoCapitalize::None)
        .placeholder("Add words or accounts")
        .bg(SOFT)
        .rounded(px(12.))
        .h(px(50.))
        .text_size(px(16.))
        .placeholder_color(move || color(MUTED))
        .text_color(INK)
        .px_3();
    let save = primary("Save", move || {
        s.settings(|p| p.filters.words = words.get().trim().to_owned());
        s.close();
    });
    let hint =
        "Hide posts containing any of these words, phrases or @handles. Separate them with commas.";
    view()
        .p_5()
        .gap(px(10.))
        .child(bold("Muted words", 19.))
        .child(label(hint, 15., MUTED).line_height(px(21.)))
        .child(field)
        .child(save.self_end())
}

fn settings(s: Store) -> View {
    let reposts = option("Hide reposts", Icon::Repost, move || {
        s.settings(|p| p.filters.hide_reposts = !p.filters.hide_reposts)
    })
    .child(when(
        move || s.prefs.with(|p| p.filters.hide_reposts),
        || Icon::Check.draw(20., BLUE, false),
    ));
    let hidden = dynamic(move || {
        let count = s.prefs.with(|p| p.filters.hidden.len());
        (count > 0).then(|| {
            option(
                format!("Restore hidden posts ({count})"),
                Icon::Back,
                move || {
                    s.settings(|p| p.filters.hidden.clear());
                    s.notify("Hidden posts restored");
                },
            )
        })
    });
    let theme = dynamic(move || {
        let (name, next) = match s.prefs.with(|p| p.theme) {
            Theme::System => ("system", Theme::Dark),
            Theme::Dark => ("dark", Theme::Light),
            Theme::Light => ("light", Theme::System),
        };
        option(format!("Appearance · {name}"), Icon::Moon, move || {
            s.settings(|p| p.theme = next)
        })
    });
    let hint = if s.website() {
        "Following and For you come from your X account. Xen hides promoted posts and common sponsorship disclosures on this device."
    } else {
        "Following shows your timeline in order. For you sorts the same posts by likes and reposts. Xen hides promoted posts and common sponsorship disclosures."
    };
    let options = scroll()
        .flex_1()
        .keyboard_taps(KeyboardTaps::Handled)
        .child(muted_words(s))
        .child(reposts)
        .child(hidden)
        .child(rule().my(px(10.)))
        .child(theme)
        .child(label(hint, 14., MUTED).line_height(px(20.)).p_5())
        .child((!s.live()).then(|| option("Sign in with X", Icon::X, move || s.native_login())))
        .child((!s.live()).then(|| option("Use x.com in Xen", Icon::Home, move || s.open_site())))
        .child((!s.live() && crate::auth::DEVELOPER_SIGN_IN).then(|| {
            option("Developer sign-in", Icon::Sliders, move || {
                s.login(s.client_id(), false)
            })
        }));
    view()
        .flex_1()
        .child(heading(s, "Timeline settings"))
        .child(options)
}

fn setup(s: Store) -> View {
    let client = signal(s.client_id());
    let disabled = move || client.with(|id| id.trim().is_empty());
    let field = input()
        .test_id("client")
        .label("OAuth 2.0 Client ID")
        .auto_capitalize(AutoCapitalize::None)
        .auto_correct(false)
        .value(client)
        .on_change(move |id: &str| client.set(id.to_owned()))
        .on_submit(move |id: &str| {
            dismiss_keyboard();
            s.login(id.to_owned(), false);
        })
        .placeholder("OAuth 2.0 Client ID")
        .border_1()
        .border_color(LINE)
        .rounded(px(8.))
        .h(px(54.))
        .px_3()
        .text_size(px(16.))
        .text_color(INK)
        .placeholder_color(move || color(MUTED));
    let authorize = primary("Continue to X", move || {
        dismiss_keyboard();
        s.login(client.get(), false);
    })
    .min_h(px(44.))
    .disabled(disabled)
    .opacity(move || if disabled() { 0.5 } else { 1.0_f32 });
    let copy = button("Copy callback", move || s.copy(CALLBACK.into()))
        .flex_row()
        .items_center()
        .gap(px(10.))
        .min_h(px(38.))
        .child(Icon::Link.draw(19., BLUE, false))
        .child(label(CALLBACK, 16., BLUE));
    let console = button("Open developer console", move || {
        s.external("https://console.x.com/".into())
    })
    .child(label("Open developer console", 16., BLUE).font_weight(FontWeight::SEMIBOLD));
    let guide = "Optional X API access for developers. Register Xen as a Native App with OAuth 2.0 and this callback URL.";
    let hint = "Never enter a password, client secret or access token here. You sign in on X. X API usage may cost credits.";
    let form = view()
        .p_6()
        .gap(px(18.))
        .child(icon(Icon::X, 38.))
        .child(bold("Set up X sign-in", 26.).font_weight(FontWeight::EXTRA_BOLD))
        .child(label(guide, 16., MUTED).line_height(px(22.)))
        .child(copy)
        .child(console)
        .child(field)
        .child(authorize)
        .child(label(hint, 14., MUTED).line_height(px(20.)));
    view()
        .flex_1()
        .child(heading(s, "Developer sign-in"))
        .child(
            scroll()
                .flex_1()
                .keyboard_taps(KeyboardTaps::Handled)
                .child(form),
        )
}

fn login(s: Store) -> View {
    let signing = move || {
        let message = "After you authorize Xen, you’ll return here automatically.";
        let content = view()
            .p(px(28.))
            .gap_4()
            .child(icon(Icon::X, 36.))
            .child(bold("Finish signing in on X", 26.).font_weight(FontWeight::EXTRA_BOLD))
            .child(label(message, 16., MUTED).line_height(px(22.)))
            .child(primary("Cancel", move || s.close()).min_h(px(44.)));
        view().child(heading(s, "Sign in with X")).child(content)
    };
    view()
        .flex_1()
        .child(when(move || s.signing.get(), signing).otherwise(move || setup(s)))
}

fn watch_sign_in(s: Store, browser: ElementRef) -> Signal<Option<i32>> {
    // This task belongs to the WebView, including the time after the loading
    // notice disappears. X can change history and publish its session later.
    let progress = signal(None);
    spawn(async move {
        loop {
            timer(Duration::from_secs(1)).await;
            if lifecycle() != nsh_core::platform::Lifecycle::Active {
                continue;
            }
            if let Some(node) = browser.node()
                && let Some(status) = website::page_status(node).await
            {
                let percent = status.progress;
                progress.set((1..100).contains(&percent).then_some(percent));
                // The current page can already be home while its images load.
                // Progress alone says nothing about authentication.
                if let Some(page) = status.page {
                    s.web_page(page, status.can_go_back, false);
                }
            }
            // A dialog can appear without changing the URL. The platform
            // may have no navigation update while the reader is on top.
            s.observe_home();
        }
    });
    progress
}

fn web_progress(progress: Signal<Option<i32>>) -> View {
    let slow = signal(false);
    set_timeout(Duration::from_secs(8), move || slow.set(true));
    center().min_h(px(34.)).px_3().child(label(
        move || match (slow.get(), progress.get()) {
            (false, None) => "Loading x.com…".to_owned(),
            (false, Some(p)) => format!("Loading x.com… {p}%"),
            (true, None) => "X is still loading. You can wait or reload.".to_owned(),
            (true, Some(p)) => format!("X is still loading · {p}%"),
        },
        14.,
        MUTED,
    ))
}

fn web_failure(s: Store, title: &'static str, message: String, retry_check: bool) -> View {
    let handoff = s.browser.handoff.get();
    let retry = if retry_check {
        primary("Retry check", move || s.retry_check())
    } else if handoff {
        primary("Use x.com in Xen", move || s.continue_on_site())
    } else if s.browser.hosted.get() && !s.browser.reader.automatic.get() {
        primary("Try again", move || s.open_site())
    } else {
        primary("Try again", move || s.native_login())
    };
    view()
        .flex_1()
        .p_6()
        .gap_4()
        .child(bold(title, 24.))
        .child(label(message, 16., MUTED).line_height(px(23.)))
        .child(retry_check.then(|| {
            label(
                "Retry without signing in again. Cancelling discards this sign-in.",
                15.,
                MUTED,
            )
            .line_height(px(21.))
        }))
        .child(retry.self_start().min_h(px(44.)))
        .child((handoff && retry_check).then(|| {
            button("Use x.com in Xen", move || s.continue_on_site())
                .min_h(px(44.))
                .justify_center()
                .child(bold("Use x.com in Xen", 16.).text_color(BLUE))
        }))
        .child(
            (!handoff && !s.browser.hosted.get() && !retry_check).then(|| {
                button("Use x.com in Xen", move || s.open_site())
                    .min_h(px(44.))
                    .justify_center()
                    .child(bold("Use x.com in Xen", 16.).text_color(BLUE))
            }),
        )
        .child(
            button("Cancel", move || s.close())
                .py_3()
                .child(bold("Cancel", 16.)),
        )
}

fn sign_in_footer(s: Store) -> View {
    let hosted = s.browser.hosted.get() && !s.browser.reader.automatic.get();
    row()
        .border_t(px(0.6))
        .border_color(LINE)
        .px_4()
        .py_2()
        .gap_3()
        .child(
            label(
                move || {
                    if !network().online() {
                        "You’re offline. Reconnect to finish signing in."
                    } else if hosted {
                        "Sign in on x.com. Your timeline stays open here in Xen."
                    } else {
                        "Sign in on X. Home opens automatically."
                    }
                },
                13.,
                MUTED,
            )
            .line_height(px(17.))
            .flex_1(),
        )
}

fn sign_in_action(s: Store, browser: ElementRef) -> View {
    row().flex_1().justify_end().child(
        when(
            || keyboard_height().0 > 0.,
            || {
                button("Hide keyboard", dismiss_keyboard)
                    .min_h(px(44.))
                    .px_2()
                    .justify_center()
                    .child(bold("Hide keyboard", 14.).text_color(BLUE))
            },
        )
        .otherwise(move || {
            button("Reload sign-in", move || {
                if s.web_reading.get() {
                    return;
                }
                dismiss_keyboard();
                // Always open the public login URL with a new GET. Never
                // resubmit a form or replay a verification redirect.
                browser.load(WebLoad::new(website::URL, vec![]).unwrap());
            })
            .min_h(px(44.))
            .px_2()
            .justify_center()
            .child(bold("Reload", 15.).text_color(BLUE))
        }),
    )
}

fn site_header(s: Store) -> View {
    rule()
        .flex_row()
        .items_center()
        .h(px(44.))
        .px_2()
        .child(
            button("Go to X home", move || s.browser.home())
                .w(px(44.))
                .h_full()
                .items_center()
                .justify_center()
                .child(icon(Icon::Home, 21.)),
        )
        .child(
            label("Xen · x.com", 15., MUTED)
                .flex_1()
                .px_2()
                .number_of_lines(1),
        )
        .child(when(
            move || {
                s.browser.at_home()
                    && (!s.browser.reader.automatic.get() || s.browser.reader.paused.get())
            },
            move || {
                button("Read natively", move || s.use_native_home())
                    .h_full()
                    .px_2()
                    .justify_center()
                    .child(
                        label(
                            move || {
                                if s.browser.reader.busy.get() {
                                    "Opening…"
                                } else {
                                    "Read natively"
                                }
                            },
                            14.,
                            BLUE,
                        )
                        .font_weight(FontWeight::BOLD),
                    )
            },
        ))
        .child(
            button("Sign out", move || s.clear_site())
                .h_full()
                .px_2()
                .justify_center()
                .child(bold("Sign out", 14.).text_color(BLUE)),
        )
}

fn web_login(s: Store) -> View {
    let browser = s.browser.view;
    let header = when(
        move || s.browser.browsing.get(),
        move || {
            // Preserve the WebView viewport without mounting a second set
            // of controls behind the native Home screen.
            when(move || !s.browser.in_reader(), move || site_header(s))
                .otherwise(|| view().h(px(44.)))
        },
    )
    .otherwise(move || {
        when(
            move || {
                !matches!(s.web_state.get(), WebState::Verifying(_)) && !s.browser.handoff.get()
            },
            move || {
                heading(s, "Sign in · x.com").child(when(
                    move || s.web_state.get() == WebState::Ready,
                    move || sign_in_action(s, browser),
                ))
            },
        )
    });
    let page = dynamic(move || match s.web_state.get() {
        WebState::Opening => center().flex_1().child(label("Opening x.com…", 16., MUTED)),
        WebState::Ready => {
            let loading = signal(true);
            let progress = watch_sign_in(s, browser);
            // Honor the site's cache headers so a retry can reuse X's
            // scripts. Sign-in data is cleared separately in site::login.
            let initial = if website::saved() {
                website::HOME
            } else {
                website::URL
            };
            let x = web_view(initial.to_owned())
                .element_ref(&browser)
                .accessibility_elements_hidden(move || s.browser.in_reader())
                .flex_1()
                .java_script_enabled(true)
                .allow_navigation(["x.com"])
                .on_message(move |message: &str| {
                    if s.browser.at_home() && s.browser.browsing.get() {
                        s.browser.reader.document.receive(message);
                    }
                })
                .on_navigation_state_change(move |e: &WebNavigation| {
                    let Some(page) = website::page(&e.url) else {
                        s.web_error("Sign-in must stay on https://x.com.");
                        return;
                    };
                    loading.set(e.loading);
                    if e.loading && s.browser.in_reader() {
                        s.browser.leave_reader();
                    }
                    if !e.loading {
                        s.web_page(page, e.can_go_back, true);
                    }
                })
                .on_error(move |message: &str| {
                    if s.browser.browsing.get() {
                        loading.set(false);
                        s.browser.leave_reader();
                        if message.contains("not granted") {
                            s.notify("This link leaves x.com and can’t open here.");
                        } else {
                            s.browser.problem.set(Some("Couldn’t load this page. Check your connection."));
                        }
                        return;
                    }
                    s.web_error(if message.contains("not granted") {
                        "Only x.com is allowed here. Sign in with your X username instead of an external provider."
                    } else if !network().online() {
                        "You’re offline. Reconnect and try again."
                    } else {
                        "Couldn’t load X sign-in. Check your connection and Android System WebView."
                    });
                });
            view()
                .flex_1()
                .child(when(
                    move || loading.get() && !s.browser.browsing.get(),
                    move || web_progress(progress),
                ))
                .child(dynamic(move || {
                    s.browser.problem.get().map(|message| {
                        row()
                            .px_3()
                            .py_2()
                            .gap_2()
                            .child(label(message, 14., MUTED).flex_1())
                            .child(primary("Home", move || s.browser.home()))
                    })
                }))
                .child(x)
                // Give X's own submit button the full area above the keyboard.
                .child(when(
                    move || !s.browser.browsing.get() && keyboard_height().0 <= 0.,
                    move || sign_in_footer(s),
                ))
        }
        WebState::Verifying(step) => timeline::opening(s, step.description()),
        WebState::RetryCheck(message) => web_failure(s, "Couldn’t load Home", message, true),
        WebState::Failed(title, message) => web_failure(s, title, message, false),
    });
    view()
        .flex_1()
        .child(
            view()
                .flex_1()
                .accessibility_elements_hidden(move || s.browser.in_reader())
                .pointer_events(move || {
                    if s.browser.in_reader() {
                        PointerEvents::None
                    } else {
                        PointerEvents::Auto
                    }
                })
                .child(header)
                .child(page),
        )
        .child(when(
            move || s.browser.in_reader(),
            move || reader::screen(s),
        ))
}

fn compose(s: Store) -> View {
    let draft = s.draft;
    let selected = s.selected.get();
    let quote = draft.quote.get();
    let reply = selected.is_some() && !quote;
    let placeholder = if quote {
        "Add a comment"
    } else if reply {
        "Post your reply"
    } else {
        "What’s happening?"
    };
    let name_line = if s.live() {
        format!("Posting as @{}", s.me.get().username)
    } else {
        "Offline · Only visible on this device".into()
    };
    view()
        .flex_1()
        .child(
            row()
                .justify_between()
                .h(px(56.))
                .px_4()
                .child(
                    button("Cancel", move || s.cancel_compose())
                        .disabled(draft.sending)
                        .py_2()
                        .pr_3()
                        .child(icon(Icon::Close, 24.)),
                )
                .child(dynamic(move || {
                    let title = if draft.sending.get() {
                        "Sending…"
                    } else if reply {
                        "Reply"
                    } else {
                        "Post"
                    };
                    primary(title, move || s.publish())
                        .disabled(move || !draft.valid())
                        .opacity(move || if draft.valid() { 1. } else { 0.5_f32 })
                })),
        )
        .child(selected.map(|post| {
            view()
                .px_4()
                .gap_2()
                .py_3()
                .child(name(&post.author, 15.5))
                .child(
                    label(post.text.clone(), 16., INK)
                        .line_height(px(21.))
                        .number_of_lines(3),
                )
                .child(
                    label(if quote { "Quoting " } else { "Replying to " }, 15., MUTED)
                        .child(text(format!("@{}", post.author.username)).text_color(BLUE)),
                )
        }))
        .child(
            view()
                .flex_row()
                .gap_3()
                .p_4()
                .flex_1()
                .min_h_0()
                .child(avatar(&s.me.get(), 42.))
                .child(
                    input()
                        .test_id("draft")
                        .label(placeholder)
                        .auto_focus(true)
                        .multiline(true)
                        .value(draft.text)
                        .disabled(draft.sending)
                        .on_change(move |v: &str| draft.text.set(v.to_owned()))
                        .placeholder(placeholder)
                        .pt(px(6.))
                        .text_size(px(20.))
                        .line_height(px(26.))
                        .text_color(INK)
                        .flex_1()
                        .placeholder_color(move || color(MUTED)),
                ),
        )
        .child(dynamic(move || {
            let photos = draft.photos.get();
            (!photos.is_empty()).then(|| {
                row()
                    .px_4()
                    .pb_3()
                    .gap(px(6.))
                    .children(photos.into_iter().enumerate().map(|(index, item)| {
                        view()
                            .flex_1()
                            .max_w(px(116.))
                            .h(px(86.))
                            .rounded(px(12.))
                            .overflow_hidden()
                            .bg(SOFT)
                            .child(
                                image(media::source(&item.url))
                                    .w_full()
                                    .h_full()
                                    .object_fit(ResizeMode::Cover),
                            )
                            .child(
                                button(format!("Remove photo {}", index + 1), move || {
                                    draft.photos.update(|items| {
                                        if index < items.len() {
                                            items.remove(index);
                                        }
                                    });
                                })
                                .absolute()
                                .items_center()
                                .justify_center()
                                .disabled(draft.sending)
                                .right(px(5.))
                                .top(px(5.))
                                .bg(BLACK.opacity(0.75))
                                .rounded_full()
                                .w(px(27.))
                                .h(px(27.))
                                .child(Icon::Close.draw(16., WHITE, false)),
                            )
                    }))
            })
        }))
        .child(
            row()
                .justify_between()
                .border_t(px(0.6))
                .border_color(LINE)
                .px_3()
                .h(px(52.))
                .gap(px(10.))
                .child((!s.website()).then(|| {
                    button("Add photos", move || s.pick())
                        .items_center()
                        .justify_center()
                        .w(px(42.))
                        .h(px(44.))
                        .disabled(move || {
                            draft.sending.get()
                                || draft.picking.get()
                                || draft.photos.with(Vec::len) >= 4
                        })
                        .opacity(move || {
                            if draft.photos.with(Vec::len) >= 4 {
                                0.4
                            } else {
                                1.0_f32
                            }
                        })
                        .child(Icon::Photo.draw(23., BLUE, false))
                }))
                .child(
                    label(name_line, 14., BLUE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .flex_shrink_1(),
                )
                .child(
                    label(move || draft.remaining().to_string(), 14., MUTED)
                        .text_color(move || if draft.remaining() < 0 { RED } else { MUTED }),
                ),
        )
}

fn menu(s: Store, post: Rc<Post>) -> View {
    let repost = post.clone();
    let quote = post.clone();
    let copy = post.clone();
    let original = post.clone();
    let hide = post.clone();
    let live = s.live();
    view()
        .pb_3()
        .child(
            view()
                .self_center()
                .my_3()
                .w(px(38.))
                .h_1()
                .bg(LINE)
                .rounded_full(),
        )
        .child((!s.read_only()).then(|| {
            option(
                if post.reposted {
                    "Undo repost"
                } else {
                    "Repost"
                },
                Icon::Repost,
                move || {
                    s.close();
                    s.toggle(repost.clone(), Action::Repost);
                },
            )
        }))
        .child((!s.read_only()).then(|| {
            option("Quote", Icon::Reply, move || {
                s.compose(Some(quote.clone()), true)
            })
        }))
        .child(option(
            if live { "Copy post link" } else { "Copy text" },
            Icon::Link,
            move || {
                s.close();
                s.copy(if live { copy.url() } else { copy.text.clone() });
            },
        ))
        .child(live.then(|| {
            option("Open on X", Icon::X, move || {
                s.close();
                s.external(original.url());
            })
        }))
        .child(option("Hide this post", Icon::Close, move || s.hide(&hide)))
        .child(option(
            format!("Mute @{}", post.author.username),
            Icon::Mute,
            move || s.mute(&post),
        ))
        .child(option("Cancel", Icon::Close, move || s.close()))
}

pub fn show(s: Store, panel: Panel) -> View {
    let overlay = view().absolute().top_0().bottom_0().left_0().right_0();
    let sheet = view()
        .bg(BG)
        .pb(move || px(safe_area().bottom.0.max(keyboard_height().0)));
    if panel == Panel::Viewer {
        return overlay.child(s.selected.get().map(|post| media::viewer(s, post)));
    }
    if matches!(panel, Panel::Account | Panel::Menu) {
        let backdrop = button("Dismiss", move || s.close())
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .right_0()
            .bg(BLACK.opacity(0.46));
        let overlay = overlay.child(backdrop);
        if panel == Panel::Menu {
            return overlay.justify_end().child(
                sheet
                    .rounded_t(px(20.))
                    .child(s.selected.get().map(|post| menu(s, post))),
            );
        }
        return overlay.child(
            sheet
                .pt_safe_area()
                .w(relative(0.82))
                .h_full()
                .child(account(s)),
        );
    }
    let page = match panel {
        Panel::Settings => settings(s),
        Panel::Login if crate::auth::DEVELOPER_SIGN_IN => login(s),
        Panel::WebLogin => web_login(s),
        Panel::Compose => compose(s),
        _ => unreachable!(),
    };
    overlay.child(sheet.flex_1().pt_safe_area().child(page))
}
