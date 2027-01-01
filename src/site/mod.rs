//! One WebView owns all X screens. Rust handles Android navigation, local
//! session recovery, load errors and a local cache. Only X handles credentials.
#[cfg(target_os = "android")]
mod android;
mod cache;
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
    include_str!("block.js"),
    "\n",
    include_str!("navigation.js"),
    "\nfitMobileNavigation(`",
    include_str!("navigation.css"),
    "`, watchPostBlocks);\n",
    include_str!("autoplay.js"),
    "\n",
    include_str!("video.js"),
    "\nkeepInlineVideoPlaying();\n",
    include_str!("accounts.js"),
    "\nwatchAccountChanges(); })();"
);
// Document start and completion install the page helpers. A location
// change only needs to refresh the existing observers, without sending
// all their source through the Android bridge again.
const REFRESH_PAGE: &str = r#"if (window === window.top && location.origin === 'https://x.com') {
    window[Symbol.for('dev.kosumi.xen.filter')]?.();
    window[Symbol.for('dev.kosumi.xen.navigation')]?.refresh();
    window[Symbol.for('dev.kosumi.xen.video')]?.refresh();
}"#;
const BACKGROUND: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0x000000);
const TEXT: AdaptiveColor = AdaptiveColor::rgb(0x0f1419, 0xe7e9ea);
const MUTED: AdaptiveColor = AdaptiveColor::rgb(0x536471, 0x8b98a5);
const BLUE: AdaptiveColor = AdaptiveColor::rgb(0x006fb9, 0x1d9bf0);
const SLOW_START_SECONDS: u8 = 8;
const HOME_RECOVERY_SECONDS: u8 = 12;

// Android can finish the document while X is still showing its logo.
// The first live Home layout can also restore a scrolled post.
const CHECK_READY: &str = concat!(
    "(() => { if (window.top !== window || location.origin !== 'https://x.com') return;\n",
    include_str!("ready.js"),
    "\nwatchStartup(rows => window.nsh.postMessage(rows ? 'xen:ready:' + JSON.stringify(rows) : 'xen:ready'),",
    " height => window.nsh.postMessage('xen:home-retry:' + height)); })();"
);
// Ask the existing startup observer to recheck the page before reloading.
// The counter lives outside the document so a reload cannot reset it.
const RECOVER_HOME: &str = "if (window === window.top && location.href === 'https://x.com/home') \
    window[Symbol.for('dev.kosumi.xen.startup')]?.(() => location.reload());";

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Preparing,
    Website(&'static str),
    Offline,
    Failed(&'static str),
}

#[derive(Clone, Copy, PartialEq)]
enum PhoneLayout {
    Page,
    BottomTabs,
    HomeTimeline(u16),
    Detail,
}

#[derive(Clone, Copy)]
struct Browser {
    owner: Owner,
    view: ElementRef,
    screen: Signal<Screen>,
    // Layout can be ready before Android reports 100% document progress.
    // Keep provisional locations separate from completed session changes.
    location: Stored<Option<Page>>,
    page: Stored<Option<Page>>,
    // Keep autoplay and Home sampling off during sign-in and sensitive redirects.
    restricted: Stored<bool>,
    signing_in: Stored<bool>,
    phone_layout: Signal<PhoneLayout>,
    back_available: Stored<bool>,
    menu_back: Stored<(u64, Option<bool>)>,
    preview: preview::Preview,
    retry_height: Signal<u16>,
    waiting: Signal<Option<u8>>,
    pending_url: Stored<Option<String>>,
    notice: Signal<Option<&'static str>>,
}

impl Browser {
    fn open(self) {
        self.location.replace(None);
        self.retry_height.set(0);
        self.page.replace(None);
        self.phone_layout.set(PhoneLayout::Page);
        self.restricted.replace(true);
        self.back_available.replace(false);
        self.notice.set(None);
        self.waiting.set(Some(0));
        self.screen.set(Screen::Preparing);
        if !login::saved() {
            self.preview.dismiss();
            self.pending_url.replace(None);
            self.owner.run(|| {
                spawn(async move {
                    self.screen.set(match login::prepare_sign_in().await {
                        Ok(()) => Screen::Website(login::LOGIN),
                        Err(message) => Screen::Failed(message),
                    });
                })
            });
            return;
        }
        if self.pending_url.with(|target| target.is_some()) {
            self.preview.dismiss();
        } else {
            // Begin the read before building the first WebView. A known
            // offline start needs only the saved feed and recovery actions.
            let online = network().online();
            let restore = self.preview.restore(online);
            if !online {
                self.owner.run(|| {
                    spawn(async move {
                        restore.await;
                        self.screen.set(Screen::Offline);
                    })
                });
                return;
            }
            self.owner.run(|| spawn(restore));
        }
        self.screen.set(Screen::Website(login::HOME));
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
            || self.restricted.get()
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
                    Some(
                        Page::Post | Page::Profile | Page::Other | Page::Sensitive | Page::Accounts
                    )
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
                    }) && !self.restricted.get()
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

    fn load(self, url: &str) {
        dismiss_keyboard();
        self.view
            .load(WebLoad::new(url, vec![]).expect("no custom request headers"));
    }

    fn reload(self, initial: &'static str) {
        self.retry_height.set(0);
        self.waiting.set(Some(0));
        // A link tapped in cached Home can still be loading. Retry the
        // destination the user chose, even if Android still reports Home.
        if let Some(target) = self.pending_url.get() {
            self.load(&target);
        } else if initial == login::HOME && self.location.get() == Some(Page::Home) {
            self.view.reload();
        } else {
            self.load(initial);
        }
    }

    fn open_cached(self, post: &cache::Post) {
        if !network().online() {
            self.notify("Reconnect to open this post on X.");
            return;
        }
        if let Some(url) = post.target() {
            self.open_from_home(url);
        }
    }

    fn open_from_home(self, url: String) {
        if !login::saved() {
            return;
        }
        if !network().online() {
            self.notify("Reconnect to use X.");
            return;
        }
        match self.screen.get() {
            Screen::Preparing => {
                self.pending_url.replace(Some(url));
            }
            Screen::Website(_) => {
                self.pending_url.replace(Some(url.clone()));
                self.preview.dismiss();
                self.waiting.set(Some(0));
                self.load(&url);
            }
            Screen::Offline | Screen::Failed(_) => {
                self.pending_url.replace(Some(url));
                self.open();
            }
        }
    }

    fn navigated(self, page: Page, can_go_back: bool, loading: bool) {
        if !matches!(self.screen.get(), Screen::Website(_)) {
            return;
        }
        let previous_location = self.location.replace(Some(page));
        let changed = previous_location != Some(page);
        if page != Page::Home {
            self.retry_height.set(0);
        }
        if page.sensitive() {
            self.phone_layout.set(PhoneLayout::Page);
            self.pending_url.replace(None);
            // A login redirect can finish before the next document callback.
            #[cfg(target_os = "android")]
            if !self.signing_in.get() && (!self.restricted.get() || self.page.get().is_none()) {
                android::preview::clear();
            }
        } else if changed {
            // History and the replacement header arrive independently. Keep
            // a recognized reading surface full height until the page can
            // report the new header or explicitly release the inset.
            match (self.phone_layout.get(), previous_location, page) {
                (
                    PhoneLayout::HomeTimeline(_) | PhoneLayout::Detail,
                    _,
                    Page::Post | Page::Profile,
                ) => {
                    self.phone_layout.set(PhoneLayout::Detail);
                }
                (PhoneLayout::Detail, Some(Page::Post | Page::Profile), Page::Home) => {
                    self.phone_layout.set(PhoneLayout::HomeTimeline(0));
                }
                (PhoneLayout::HomeTimeline(_) | PhoneLayout::Detail, _, _) => {
                    self.phone_layout.set(PhoneLayout::BottomTabs);
                }
                _ => {}
            }
        }
        // X can move a signed-out user to a landing page outside /i/flow
        // while the page still asks for their email, password or a code.
        if page == Page::Login {
            self.signing_in.replace(true);
        } else if page == Page::Home && !loading {
            self.signing_in.replace(false);
        }
        // The previous form may still be visible during a page load.
        let restricted = page.sensitive() || self.signing_in.get();
        if (restricted || !loading) && self.restricted.replace(restricted) != restricted {
            self.update_playback();
        }
        if loading {
            if changed && !restricted && login::saved() {
                // A history navigation can already have its controls.
                // Reconcile just once, never reset the inset on each poll.
                self.view.inject_java_script(REFRESH_PAGE);
            }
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
            self.view.inject_java_script(REFRESH_PAGE);
            self.update_playback();
            if page == Page::Home && self.waiting.get().is_none() {
                self.view.inject_java_script(CHECK_READY);
            }
        }
    }

    // The page can still report itself visible underneath cached posts. Only
    // allow Xen to start a clip when the user can see the live timeline.
    fn update_playback(self) {
        let active = lifecycle() == nsh_core::platform::Lifecycle::Active
            && keyboard_height().0 == 0.
            && self.waiting.get().is_none()
            && !self.preview.showing()
            && !self.restricted.get();
        let autoplay = active && !network().constrained;
        if self.view.node().is_some() {
            self.view.inject_java_script(format!(
                "if (window === window.top && location.origin === 'https://x.com') \
                 window[Symbol.for('dev.kosumi.xen.video')]?.setActive({active}, {autoplay});"
            ));
        }
    }

    fn update_layout(self, message: &str) {
        let requested = match message {
            "xen:no-tabs" => PhoneLayout::Page,
            "xen:tabs" => PhoneLayout::BottomTabs,
            "xen:detail-tabs" => PhoneLayout::Detail,
            "xen:home-tabs" => PhoneLayout::HomeTimeline(0),
            _ => {
                let Some(height) = message
                    .strip_prefix("xen:home-tabs:")
                    .and_then(|value| value.parse::<u16>().ok())
                    .filter(|height| (44..=320).contains(height))
                else {
                    return;
                };
                PhoneLayout::HomeTimeline(height)
            }
        };
        // X can mount the tabs before the last script finishes loading.
        // Keep the ordinary insets for account prompts and sign-in.
        let layout = match self.location.get() {
            None => PhoneLayout::Page,
            Some(page)
                if page.sensitive()
                    || self.signing_in.get()
                    || (self.restricted.get() && !login::saved()) =>
            {
                PhoneLayout::Page
            }
            Some(Page::Home) if matches!(requested, PhoneLayout::HomeTimeline(_)) => requested,
            Some(Page::Post | Page::Profile | Page::Other) if requested == PhoneLayout::Detail => {
                requested
            }
            // History-only navigation can also deliver the header first.
            // Hold the existing inset until Android catches up with the URL.
            Some(Page::Home | Page::Post | Page::Profile)
                if self.under_status_bar()
                    && matches!(
                        requested,
                        PhoneLayout::HomeTimeline(_) | PhoneLayout::Detail
                    ) =>
            {
                return;
            }
            _ if requested == PhoneLayout::Page => PhoneLayout::Page,
            _ => PhoneLayout::BottomTabs,
        };
        if self.phone_layout.get() != layout {
            self.phone_layout.set(layout);
        }
        if matches!(layout, PhoneLayout::HomeTimeline(1..)) {
            self.preview.activate_pending(self);
        }
    }

    // Only recognized scrolling headers can keep controls clear of the
    // status bar. Editors, dialogs and sign-in keep their native inset.
    fn under_status_bar(self) -> bool {
        matches!(self.screen.get(), Screen::Website(_))
            && matches!(
                self.phone_layout.get(),
                PhoneLayout::HomeTimeline(_) | PhoneLayout::Detail
            )
            && self.waiting.get().is_none()
            && !self.preview.showing()
            && keyboard_height().0 == 0.
    }

    fn website(self, initial: &'static str) -> View {
        self.signing_in.replace(initial == login::LOGIN);
        effect(move || self.update_playback());
        // Older WebViews do not expose the system insets through CSS.
        // Scrolling changes neither the insets nor the WebView's bounds.
        effect(move || {
            if self.phone_layout.get() != PhoneLayout::Page {
                let bottom = safe_area().bottom.0;
                let top = if self.under_status_bar() {
                    safe_area().top.0
                } else {
                    0.
                };
                let typing = keyboard_height().0 > 0.;
                self.view.inject_java_script(format!(
                    "if (window === window.top && location.origin === 'https://x.com') \
                     window[Symbol.for('dev.kosumi.xen.navigation')]?.setInsets({bottom}, {typing}, {top});"
                ));
            }
        });
        // Count only foreground seconds. None ends startup checks for this
        // WebView, including when returning from the background.
        let waiting = self.waiting;
        let preview = self.preview;
        effect(move || {
            if keyboard_height().0 > 0. && preview.showing() {
                preview.dismiss();
            }
        });
        let reload = move || self.reload(initial);
        #[cfg(target_os = "android")]
        let recorder = android::preview::Recorder::new();
        // History-only navigations can skip both WebView callbacks. Keep the
        // URL classification local and pause the check in the background.
        spawn(async move {
            let mut recovery = HOME_RECOVERY_SECONDS;
            loop {
                timer(Duration::from_secs(1)).await;
                if lifecycle() != nsh_core::platform::Lifecycle::Active {
                    continue;
                }
                if let Some(seconds) = waiting.get()
                    && seconds < SLOW_START_SECONDS
                    && self.retry_height.get() == 0
                {
                    waiting.set(Some(seconds + 1));
                }
                if waiting.get().is_some() {
                    self.view.inject_java_script(CHECK_READY);
                    if recovery > 0 {
                        recovery -= 1;
                        if recovery == 0
                            && initial == login::HOME
                            && self.location.get() == Some(Page::Home)
                            && self.pending_url.get().is_none()
                            && waiting.get() == Some(SLOW_START_SECONDS)
                            && self.retry_height.get() == 0
                            && keyboard_height().0 == 0.
                            && network().online()
                        {
                            self.view.inject_java_script(RECOVER_HOME);
                        }
                    }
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
                        recorder.tick(self, status.home_scroll).await;
                    }
                }
            }
        });
        let destination = self
            .pending_url
            .get()
            .filter(|_| initial == login::HOME)
            .unwrap_or_else(|| initial.to_owned());
        let x = web_view(destination)
            .test_id("x.com")
            .element_ref(&self.view)
            .flex_1()
            // Reserve the gesture area on ordinary pages without cropping
            // the cached timeline covering this WebView on startup.
            .mb(move || {
                if self.phone_layout.get() != PhoneLayout::Page {
                    px(0.)
                } else {
                    px((safe_area().bottom.0 - keyboard_height().0).max(0.))
                }
            })
            .pointer_events(move || {
                if preview.covers_controls(self) {
                    PointerEvents::None
                } else {
                    PointerEvents::Auto
                }
            })
            .accessibility_elements_hidden(move || preview.covers_controls(self))
            .java_script_enabled(true)
            .allow_navigation(["x.com"])
            // On Android the early hook can run on the previous document.
            // Installing again after load is safe and covers that race.
            .injected_java_script_before_content(PAGE_SCRIPT.to_owned())
            .injected_java_script(PAGE_SCRIPT.to_owned())
            .on_message(move |message: &str| {
                // Only Android navigation can confirm the session state.
                if message == "xen:home-visible"
                    && self.location.get() == Some(Page::Home)
                    && waiting.get().is_some()
                {
                    self.view.inject_java_script(CHECK_READY);
                }
                if message == "xen:video-attached" {
                    self.update_playback();
                }
                self.update_layout(message);
                if let Some(height) = message.strip_prefix("xen:home-retry:")
                    .and_then(|value| value.parse::<u16>().ok())
                    && self.location.get() == Some(Page::Home)
                    && !self.signing_in.get()
                    && login::saved()
                {
                    self.retry_height.set(height);
                    waiting.set(Some(0));
                    if height > 0 {
                        preview.reveal_retry(height);
                    }
                }
                if message == "xen:home-selection" {
                    preview.dismiss();
                }
                if message == "xen:ready" || message.starts_with("xen:ready:") {
                    self.retry_height.set(0);
                    #[cfg(target_os = "android")]
                    if message.starts_with("xen:ready:") {
                        recorder.first_posts(self);
                    }
                    if let Some(layout) = message.strip_prefix("xen:ready:")
                        && let Some(distance) = preview.scroll_distance(self, layout)
                    {
                        self.view.inject_java_script(format!(
                            "if (window === window.top && location.href === '{}' && !scrollY && !document.hidden) \
                             scrollTo({{top:{distance},behavior:'instant'}});",
                            login::HOME,
                        ));
                    }
                    self.pending_url.replace(None);
                    // A scroll never pins the cache over a usable timeline.
                    // Also invalidate an in-flight read if the site won the race.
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
                    self.pending_url.replace(None);
                    preview.dismiss();
                    #[cfg(target_os = "android")]
                    android::preview::clear();
                }
                #[cfg(target_os = "android")]
                if let Some(sample) = message.strip_prefix("xen:preview:") {
                    recorder.receive(sample);
                }
            })
            .on_navigation_state_change(move |event: &WebNavigation| {
                let Some(page) = login::page(&event.url) else {
                    self.pending_url.replace(None);
                    preview.dismiss();
                    self.screen
                        .set(Screen::Failed("This page is outside x.com."));
                    return;
                };
                if page != Page::Home {
                    preview.dismiss();
                } else if event.loading
                    && event.url == login::HOME
                    && self.page.get() == Some(Page::Home)
                    && self.location.get() == Some(Page::Home)
                    && waiting.get().is_none()
                    && self.pending_url.get().is_none()
                    && !self.restricted.get()
                    && login::saved()
                    && keyboard_height().0 == 0.
                {
                    // A fresh Home document can replace a still-running
                    // WebView. Never put a preview over an in-page Back.
                    waiting.set(Some(0));
                    self.phone_layout.set(PhoneLayout::Page);
                    self.owner.run(|| spawn(preview.restore(true)));
                }
                self.navigated(page, event.can_go_back, event.loading);
                if !event.loading && waiting.get().is_some() {
                    self.view.inject_java_script(CHECK_READY);
                }
            })
            .on_error(move |message: &str| {
                self.pending_url.replace(None);
                if message.contains("not granted") || message.contains("ERR_ACCESS_DENIED") {
                    self.notify("This link leaves x.com and can’t open in Xen.");
                } else {
                    if login::saved()
                        && !self.signing_in.get()
                        && matches!(self.page.get(), Some(Page::Home) | None)
                    {
                        self.owner.run(|| spawn(preview.restore(false)));
                    } else {
                        preview.dismiss();
                    }
                    self.screen.set(if !network().online() {
                        Screen::Offline
                    } else {
                        Screen::Failed(
                            "Check your connection and Android System WebView, then try again.",
                        )
                    });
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
            .child(x)
            // The loading line must not resize the page or shift the feed.
            .child(when(
                move || {
                    waiting.get().is_some_and(|s| s >= 2)
                        && !preview.showing()
                        && keyboard_height().0 == 0.
                },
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
                    .description("Xen will clear its cookies, site data and saved Home posts on this device. You’ll stay signed in to other apps and browsers.")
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
        let host = view().flex_1();
        // Expose only one set of recovery actions to screen readers.
        if self.preview.showing() {
            return host;
        }
        host.justify_center()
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
        location: stored(None),
        page: stored(None),
        restricted: stored(true),
        signing_in: stored(false),
        phone_layout: signal(PhoneLayout::Page),
        back_available: stored(false),
        menu_back: stored((0, None)),
        preview: preview::Preview::new(),
        retry_height: signal(0),
        waiting: signal(Some(0)),
        pending_url: stored(None),
        notice: signal(None),
    };
    on_back_press(move || app.back());
    // Refresh cached Home on reconnect. Leave sign-in and other pages alone.
    effect(move || {
        if app.screen.get() == Screen::Offline
            && app.preview.showing()
            && lifecycle() == nsh_core::platform::Lifecycle::Active
            && network().online()
        {
            app.open();
        }
    });
    app.open();
    view()
        .flex_1()
        .bg(BACKGROUND)
        .pt(move || {
            if app.under_status_bar() {
                px(0.)
            } else {
                safe_area().top
            }
        })
        .pb(move || {
            if matches!(app.screen.get(), Screen::Website(_)) {
                keyboard_height()
            } else {
                px(safe_area().bottom.0.max(keyboard_height().0))
            }
        })
        .child(
            view()
                .flex_1()
                .child(dynamic(move || match app.screen.get() {
                    Screen::Preparing if login::saved() => view().flex_1(),
                    Screen::Preparing => view()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .child(text("Opening x.com…").text_color(MUTED)),
                    Screen::Website(url) => app.website(url),
                    Screen::Offline => app.failure("You’re offline. Reconnect and try again."),
                    Screen::Failed(message) => app.failure(message),
                }))
                .child(app.preview.overlay(app)),
        )
        .child(dynamic(move || {
            app.notice.get().map(|message| {
                view()
                    .absolute()
                    .bottom(move || px(safe_area().bottom.0 + keyboard_height().0 + 90.))
                    .left(px(12.))
                    .right(px(88.))
                    .pointer_events(PointerEvents::None)
                    .child(text(message).p_3().text_color(TEXT).bg(BACKGROUND))
            })
        }))
}
