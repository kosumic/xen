//! One WebView owns all X screens. Rust handles Android navigation, local
//! session recovery and load errors. Rust never parses posts or credentials.
#[cfg(target_os = "android")]
mod android;
mod login;
#[cfg(all(test, not(target_os = "android")))]
mod tests;

use login::Page;
use nsh_core::{WebLoad, prelude::*};
use std::time::Duration;

const FILTER: &str = concat!(
    "(() => { if (window.top !== window || location.origin !== 'https://x.com') return;\n",
    include_str!("filter.js"),
    "\nfilterTimeline(); })();"
);
const BACKGROUND: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0x000000);
const TEXT: AdaptiveColor = AdaptiveColor::rgb(0x0f1419, 0xe7e9ea);
const MUTED: AdaptiveColor = AdaptiveColor::rgb(0x536471, 0x8b98a5);
const BLUE: AdaptiveColor = AdaptiveColor::rgb(0x006fb9, 0x1d9bf0);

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
    back_available: Stored<bool>,
    notice: Signal<Option<&'static str>>,
}

impl Browser {
    fn open(self) {
        self.page.replace(None);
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

    fn back(self) -> bool {
        if !matches!(self.screen.get(), Screen::Website(_)) {
            return false;
        }
        if keyboard_height().0 > 0. {
            dismiss_keyboard();
            return true;
        }
        // Do not take the user back through a sign-in form from Home.
        if !matches!(self.page.get(), Some(Page::Other | Page::Sensitive)) {
            return false;
        }
        if self.back_available.get() {
            self.view.go_back();
        } else if login::saved() {
            self.load(login::HOME);
        } else {
            return false;
        }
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
        // A form can still be visible while its destination loads. Protect
        // sensitive pages immediately and release only on a completed page.
        if page.protected() || !loading {
            self.protect_screen(page.protected());
        }
        if loading {
            return;
        }
        self.back_available.replace(can_go_back);
        if self.page.replace(Some(page)) == Some(page) {
            return;
        }
        match page {
            Page::Home => {
                // Home is a start-page hint. Only X decides whether to show
                // posts, a sign-in flow or a verification prompt.
                // Record it in navigation order, even on a fast redirect.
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
            Page::Login if login::saved() => {
                if let Err(message) = login::forget() {
                    self.notify(message);
                }
            }
            _ => {}
        }
        // X can switch from sign-in to the timeline without a document load.
        if page != Page::Login {
            self.view.inject_java_script(FILTER);
        }
    }

    fn website(self, initial: &'static str) -> View {
        let loading = signal(true);
        let slow = signal(false);
        set_timeout(Duration::from_secs(9), move || slow.set(true));
        // History-only navigations can skip both WebView callbacks. Keep the
        // URL classification local and pause the check in the background.
        spawn(async move {
            loop {
                timer(Duration::from_secs(1)).await;
                if lifecycle() != nsh_core::platform::Lifecycle::Active {
                    continue;
                }
                if let Some(node) = self.view.node()
                    && let Some(status) = login::page_status(node).await
                {
                    if status.progress == 100 {
                        loading.set(false);
                    }
                    if let Some(page) = status.page {
                        self.navigated(page, status.can_go_back, status.progress < 100);
                    }
                }
            }
        });
        let x = web_view(initial.to_owned())
            .test_id("x.com")
            .element_ref(&self.view)
            .flex_1()
            .java_script_enabled(true)
            .allow_navigation(["x.com"])
            // On Android the early hook can run on the previous document.
            // Installing again after load is safe and covers that race.
            .injected_java_script_before_content(FILTER.to_owned())
            .injected_java_script(FILTER.to_owned())
            .on_navigation_state_change(move |event: &WebNavigation| {
                let Some(page) = login::page(&event.url) else {
                    self.screen
                        .set(Screen::Failed("This page is outside x.com."));
                    return;
                };
                if !event.loading {
                    loading.set(false);
                }
                self.navigated(page, event.can_go_back, event.loading);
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
                move || loading.get() && slow.get() && keyboard_height().0 == 0.,
                move || {
                    view()
                        .flex_row()
                        .items_center()
                        .px_4()
                        .child(text("X is still loading.").flex_1().text_color(MUTED))
                        .child(action("Reload", move || self.load(initial)))
                },
            ))
            .child(x)
    }

    fn confirm_sign_out(self) {
        self.owner.run(|| {
            spawn(async move {
                let answer = nsh_base::alert_dialog()
                    .title("Sign out of Xen?")
                    .description("Remove x.com cookies and site data from Xen on this device. Other apps and browsers stay signed in.")
                    .cancel("cancel", "Cancel")
                    .destructive("clear", "Sign out")
                    .close_on_backdrop_press(true)
                    .close_on_escape(true)
                    .show()
                    .await;
                if answer.is_ok_and(|a| a.action.as_deref() == Some("clear")) {
                    match login::forget() {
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
        back_available: stored(false),
        notice: signal(None),
    };
    on_back_press(move || app.back());
    app.open();
    view()
        .flex_1()
        .bg(BACKGROUND)
        .pt_safe_area()
        .pb(move || px(safe_area().bottom.0.max(keyboard_height().0)))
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
