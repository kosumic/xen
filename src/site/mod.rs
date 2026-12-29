//! One WebView owns all X screens. Rust handles Android navigation, local
//! session recovery and load errors. Rust never parses posts or credentials.
#[cfg(target_os = "android")]
mod android;
mod login;
mod preview;
#[cfg(all(test, not(target_os = "android")))]
mod tests;

use login::Page;
use nsh_core::{WebLoad, prelude::*};
use std::time::Duration;

const PAGE_SCRIPT: &str = concat!(
    "(() => { if (window.top !== window || location.origin !== 'https://x.com') return;\n",
    include_str!("filter.js"),
    "\nfilterTimeline();\n",
    include_str!("navigation.js"),
    "\nfitMobileNavigation(`",
    include_str!("navigation.css"),
    "`);\n",
    include_str!("video.js"),
    "\nkeepInlineVideoPlaying();\n",
    include_str!("accounts.js"),
    "\nwatchAccountChanges(); })();"
);
const BACKGROUND: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0x000000);
const TEXT: AdaptiveColor = AdaptiveColor::rgb(0x0f1419, 0xe7e9ea);
const MUTED: AdaptiveColor = AdaptiveColor::rgb(0x536471, 0x8b98a5);
const BLUE: AdaptiveColor = AdaptiveColor::rgb(0x006fb9, 0x1d9bf0);
const SLOW_START_SECONDS: u8 = 8;

// Android can finish the document while X is still showing its logo. Ask
// only whether interactive UI is visible, never for text or form values.
const CHECK_READY: &str = concat!(
    "(() => { if (window.top !== window || location.origin !== 'https://x.com') return;\n",
    include_str!("ready.js"),
    "\nwatchStartup(() => window.nsh.postMessage('xen:ready')); })();"
);

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Preparing,
    Website(&'static str),
    Failed(&'static str),
}

#[derive(Clone, Copy)]
struct Browser {
    owner: Owner,
    view: ElementRef,
    screen: Signal<Screen>,
    page: Stored<Option<Page>>,
    protected: Stored<bool>,
    signing_in: Stored<bool>,
    phone_tabs: Signal<bool>,
    back_available: Stored<bool>,
    menu_back: Stored<(u64, Option<bool>)>,
    notice: Signal<Option<&'static str>>,
}

impl Browser {
    fn open(self) {
        self.page.replace(None);
        self.phone_tabs.set(false);
        self.protected.replace(true);
        self.back_available.replace(false);
        self.notice.set(None);
        self.screen.set(Screen::Preparing);
        self.owner.run(|| {
            spawn(async move {
                self.screen.set(match login::open().await {
                    Ok(url) => Screen::Website(url),
                    Err(message) => Screen::Failed(message),
                });
            })
        });
    }

    fn notify(self, message: &'static str) {
        self.notice.set(Some(message));
        self.owner.run(|| {
            set_timeout(Duration::from_secs(4), move || {
                if self.notice.get() == Some(message) {
                    self.notice.set(None);
                }
            })
        });
    }

    // Only ask on Back from a loaded Home with history. Checking once
    // avoids observing every timeline mutation just to detect a drawer.
    async fn keep_home_open(self, node: nsh_core::NodeId) -> bool {
        let ticket = self.menu_back.get().0.wrapping_add(1);
        self.menu_back.replace((ticket, None));
        self.view.inject_java_script(format!(
            "(() => {{
                if (window !== window.top || location.origin !== 'https://x.com') return;
                const handled = window[Symbol.for('dev.kosumi.xen.navigation')]?.closeHomeMenu();
                window.nsh.postMessage('xen:back:{ticket}:' + (handled ? 'menu' : 'home'));
            }})();"
        ));
        // A busy or old WebView may never reply. Do not trap the user.
        for _ in 0..10 {
            timer(Duration::from_millis(16)).await;
            let (current, reply) = self.menu_back.get();
            if current != ticket || reply == Some(true) {
                return true;
            }
            if reply == Some(false) {
                break;
            }
        }
        // Don't background a post or prompt that opened while we waited.
        self.view.node() != Some(node)
            || !login::saved()
            || self.protected.get()
            || keyboard_height().0 > 0.
            || login::page_status(node)
                .await
                .is_some_and(|s| s.page != Some(Page::Home))
    }

    fn back(self) -> bool {
        if !matches!(self.screen.get(), Screen::Website(_)) {
            return false;
        }
        if keyboard_height().0 > 0. {
            dismiss_keyboard();
            return true;
        }
        if !login::saved() {
            // Let Android close a public login form on Back.
            if !self.back_available.get()
                || !matches!(
                    self.page.get(),
                    Some(Page::Other | Page::Sensitive | Page::Accounts)
                )
            {
                return false;
            }
            self.view.go_back();
            return true;
        }
        let Some(node) = self.view.node() else {
            return false;
        };
        self.owner.run(|| {
            spawn(async move {
                // A post can open and receive Back between two URL checks.
                // Resolve both the route and history at the time of the press.
                let status = login::page_status(node).await;
                if self.view.node() != Some(node) || !login::saved() {
                    return;
                }
                let page = status
                    .as_ref()
                    .and_then(|s| s.page)
                    .or_else(|| self.page.get());
                if matches!(page, Some(Page::Home) | None) {
                    if status.as_ref().is_some_and(|s| {
                        s.page == Some(Page::Home) && s.can_go_back && s.progress == 100
                    }) && !self.protected.get()
                        && self.keep_home_open(node).await
                    {
                        return;
                    }
                    // Keep the timeline (including a pending Home load) and
                    // never walk backward through login history from it.
                    if let Err(message) = login::leave_home().await {
                        self.notify(message);
                    }
                } else if status.map_or_else(|| self.back_available.get(), |s| s.can_go_back) {
                    self.view.go_back();
                } else {
                    self.load(login::HOME);
                }
            })
        });
        true
    }

    fn load(self, url: &'static str) {
        dismiss_keyboard();
        self.view
            .load(WebLoad::new(url, vec![]).expect("static X URL"));
    }

    fn protect_screen(self, enabled: bool) {
        if self.protected.replace(enabled) == enabled {
            return;
        }
        self.owner.run(|| {
            spawn(async move {
                // A redirect may already have changed the destination.
                if self.protected.get() == enabled
                    && let Err(message) = login::secure(enabled).await
                {
                    self.screen.set(Screen::Failed(message));
                }
            })
        });
    }

    fn navigated(self, page: Page, can_go_back: bool, loading: bool) {
        if !matches!(self.screen.get(), Screen::Website(_)) {
            return;
        }
        if page.protected() || loading {
            self.phone_tabs.set(false);
        }
        // Discard the old image even if X immediately redirects away from
        // sign-in, before Android finishes loading the login document.
        #[cfg(target_os = "android")]
        if page.protected()
            && !self.signing_in.get()
            && (!self.protected.get() || self.page.get().is_none())
        {
            android::preview::clear();
        }
        // X can move a signed-out user to a landing page outside /i/flow
        // while the page still asks for their email, password or a code.
        if page == Page::Login {
            self.signing_in.replace(true);
        } else if page == Page::Home && !loading {
            self.signing_in.replace(false);
        }
        // The previous form may still be visible during a page load.
        let protect = page.protected() || self.signing_in.get();
        if protect || !loading {
            self.protect_screen(protect);
        }
        if loading {
            return;
        }
        self.back_available.replace(can_go_back);
        let previous = self.page.replace(Some(page));
        if previous == Some(page) {
            return;
        }
        match page {
            Page::Home
                if !login::saved() || matches!(previous, Some(Page::Accounts | Page::Login)) =>
            {
                // Flush after adding or switching accounts, including when
                // Home was already the preferred start page.
                if let Err(message) = login::remember() {
                    self.notify(message);
                }
                #[cfg(target_os = "android")]
                self.owner.run(|| {
                    spawn(async move {
                        if let Err(message) = android::flush().await {
                            self.notify(message);
                        }
                    })
                });
            }
            Page::Login if login::saved() && previous != Some(Page::Accounts) => {
                if let Err(message) = login::forget() {
                    self.notify(message);
                }
            }
            _ => {}
        }
        // X can switch from sign-in to the timeline without a document load.
        if page != Page::Login {
            self.view.inject_java_script(PAGE_SCRIPT);
        }
    }

    fn website(self, initial: &'static str) -> View {
        self.signing_in.replace(initial == login::LOGIN);
        // Only a recognized mobile tab bar can take over the bottom inset.
        // Older WebViews do not expose it through env(safe-area-inset-bottom).
        effect(move || {
            if self.phone_tabs.get() {
                let bottom = safe_area().bottom.0;
                let typing = keyboard_height().0 > 0.;
                self.view.inject_java_script(format!(
                    "if (window === window.top && location.origin === 'https://x.com') \
                     window[Symbol.for('dev.kosumi.xen.navigation')]?.setInsets({bottom}, {typing});"
                ));
            }
        });
        // Count only foreground seconds. None ends startup checks for this
        // WebView, including when returning from the background.
        let waiting = signal(Some(0u8));
        let preview = preview::Preview::start(initial);
        let reload = move || {
            preview.dismiss();
            waiting.set(Some(0));
            self.load(initial);
        };
        #[cfg(target_os = "android")]
        let reply = stored(0u64);
        // History-only navigations can skip both WebView callbacks. Keep the
        // URL classification local and pause the check in the background.
        spawn(async move {
            #[cfg(target_os = "android")]
            let mut recorder = android::preview::Recorder::default();
            loop {
                timer(Duration::from_secs(1)).await;
                if lifecycle() != nsh_core::platform::Lifecycle::Active {
                    continue;
                }
                if let Some(seconds) = waiting.get() {
                    if seconds < SLOW_START_SECONDS {
                        waiting.set(Some(seconds + 1));
                    }
                    if keyboard_height().0 > 0. {
                        preview.dismiss();
                    }
                    self.view.inject_java_script(CHECK_READY);
                }
                if let Some(node) = self.view.node()
                    && let Some(status) = login::page_status(node).await
                    && let Some(page) = status.page
                {
                    if page != Page::Home {
                        preview.dismiss();
                    }
                    self.navigated(page, status.can_go_back, status.progress < 100);
                    #[cfg(target_os = "android")]
                    if waiting.get().is_none() {
                        recorder.tick(self, status.home_scroll, reply).await;
                    }
                }
            }
        });
        let x = web_view(initial.to_owned())
            .test_id("x.com")
            .element_ref(&self.view)
            .flex_1()
            // Reserve the gesture area on ordinary pages without cropping
            // the read-only Home preview covering this WebView on startup.
            .mb(move || {
                if self.phone_tabs.get() {
                    px(0.)
                } else {
                    px((safe_area().bottom.0 - keyboard_height().0).max(0.))
                }
            })
            .pointer_events(move || {
                if preview.showing() {
                    PointerEvents::None
                } else {
                    PointerEvents::Auto
                }
            })
            .accessibility_elements_hidden(move || preview.showing())
            .java_script_enabled(true)
            .allow_navigation(["x.com"])
            // On Android the early hook can run on the previous document.
            // Installing again after load is safe and covers that race.
            .injected_java_script_before_content(PAGE_SCRIPT.to_owned())
            .injected_java_script(PAGE_SCRIPT.to_owned())
            .on_message(move |message: &str| {
                // No account or post data. Session state and screenshot
                // protection still come from Android navigation.
                if matches!(message, "xen:tabs" | "xen:no-tabs") {
                    let active = message == "xen:tabs" && !self.protected.get();
                    if self.phone_tabs.get() != active {
                        self.phone_tabs.set(active);
                    }
                }
                if message == "xen:ready" {
                    preview.dismiss();
                    waiting.set(None);
                }
                if let Some((ticket, result)) = message
                    .strip_prefix("xen:back:")
                    .and_then(|s| s.split_once(':'))
                    && let Ok(ticket) = ticket.parse::<u64>()
                    && self.menu_back.get() == (ticket, None)
                    && matches!(result, "menu" | "home")
                {
                    self.menu_back.replace((ticket, Some(result == "menu")));
                }
                if message == "xen:account-change" {
                    preview.dismiss();
                    #[cfg(target_os = "android")]
                    android::preview::clear();
                }
                #[cfg(target_os = "android")]
                if let Some(ticket) = message
                    .strip_prefix("xen:preview:")
                    .and_then(|s| s.parse().ok())
                {
                    reply.replace(ticket);
                }
            })
            .on_navigation_state_change(move |event: &WebNavigation| {
                let Some(page) = login::page(&event.url) else {
                    self.screen
                        .set(Screen::Failed("This page is outside x.com."));
                    return;
                };
                if page != Page::Home {
                    preview.dismiss();
                }
                self.navigated(page, event.can_go_back, event.loading);
                if !event.loading && waiting.get().is_some() {
                    self.view.inject_java_script(CHECK_READY);
                }
            })
            .on_error(move |message: &str| {
                if message.contains("not granted") || message.contains("ERR_ACCESS_DENIED") {
                    self.notify("This link leaves x.com and can’t open in Xen.");
                } else {
                    self.screen.set(Screen::Failed(if !network().online() {
                        "You’re offline. Reconnect and try again."
                    } else {
                        "Check your connection and Android System WebView, then try again."
                    }));
                }
            });
        view()
            .flex_1()
            .child(when(
                move || {
                    waiting.get() == Some(SLOW_START_SECONDS)
                        && !preview.showing()
                        && keyboard_height().0 == 0.
                },
                move || {
                    view()
                        .flex_row()
                        .items_center()
                        .px_4()
                        .child(text("X is still loading.").flex_1().text_color(MUTED))
                        .child(action("Reload", reload))
                },
            ))
            .child(
                view()
                    .flex_1()
                    .child(x)
                    .child(preview.overlay(waiting, reload)),
            )
            // The loading line must not resize the page or shift Saved Home.
            .child(when(
                move || waiting.get().is_some_and(|s| s >= 2) && keyboard_height().0 == 0.,
                || {
                    let bar = view()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .pointer_events(PointerEvents::None)
                        .role(AccessibilityRole::Progressbar)
                        .label("Loading X")
                        .h(px(2.))
                        .bg(BLUE);
                    if reduce_motion() {
                        bar
                    } else {
                        bar.animate_pulse()
                    }
                },
            ))
    }

    fn confirm_sign_out(self) {
        self.owner.run(|| {
            spawn(async move {
                let answer = nsh_base::alert_dialog()
                    .title("Sign out of all accounts in Xen?")
                    .description("Xen will clear its cookies, site data and saved Home preview on this device. You’ll stay signed in to other apps and browsers.")
                    .cancel("cancel", "Cancel")
                    .destructive("clear", "Sign out")
                    .close_on_backdrop_press(true)
                    .close_on_escape(true)
                    .show()
                    .await;
                if answer.is_ok_and(|a| a.action.as_deref() == Some("clear")) {
                    match login::request_clear() {
                        Ok(()) => self.open(),
                        Err(message) => self.notify(message),
                    }
                }
            })
        });
    }

    fn failure(self, message: &'static str) -> View {
        view()
            .flex_1()
            // Wait until the generic error has replaced the WebView.
            .on_layout(move |_: &_| {
                if matches!(self.screen.get(), Screen::Failed(_)) {
                    self.protect_screen(false);
                }
            })
            .justify_center()
            .p_6()
            .gap_3()
            .child(
                text("Couldn’t open X")
                    .text_size(px(25.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(TEXT),
            )
            .child(
                text(message)
                    .text_size(px(16.))
                    .line_height(px(23.))
                    .text_color(MUTED),
            )
            .child(action("Try again", move || self.open()).self_start())
            .child(login::saved().then(|| {
                action("Clear local session", move || self.confirm_sign_out()).self_start()
            }))
    }
}

fn action(title: &'static str, run: impl Fn() + 'static) -> View {
    view()
        .role(AccessibilityRole::Button)
        .label(title)
        .min_h(px(44.))
        .justify_center()
        .on_press(move |_: &PressEvent| run())
        .child(
            text(title)
                .text_size(px(16.))
                .font_weight(FontWeight::BOLD)
                .text_color(BLUE),
        )
}

pub fn root() -> View {
    let app = Browser {
        owner: Owner::current(),
        view: element_ref(),
        screen: signal(Screen::Preparing),
        page: stored(None),
        protected: stored(true),
        signing_in: stored(false),
        phone_tabs: signal(false),
        back_available: stored(false),
        menu_back: stored((0, None)),
        notice: signal(None),
    };
    on_back_press(move || app.back());
    app.open();
    view()
        .flex_1()
        .bg(BACKGROUND)
        .pt_safe_area()
        .pb(move || {
            if matches!(app.screen.get(), Screen::Website(_)) {
                keyboard_height()
            } else {
                px(safe_area().bottom.0.max(keyboard_height().0))
            }
        })
        .child(dynamic(move || match app.screen.get() {
            Screen::Preparing => view()
                .flex_1()
                .items_center()
                .justify_center()
                .child(text("Opening x.com…").text_color(MUTED)),
            Screen::Website(url) => app.website(url),
            Screen::Failed(message) => app.failure(message),
        }))
        .child(dynamic(move || {
            app.notice
                .get()
                .map(|message| text(message).p_3().text_color(TEXT).bg(BACKGROUND))
        }))
}
