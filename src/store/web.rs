use super::{Mode, Panel, Store};
use crate::{
    http::Error,
    site::{Session, Verification, login, reader},
};
use nsh_core::{WebLoad, prelude::*};
use std::{rc::Rc, time::Duration};

#[derive(Clone, Default, PartialEq)]
pub enum WebState {
    #[default]
    Opening,
    Ready,
    Verifying(Verification),
    RetryCheck(String),
    Failed(String),
}

/// The signed-in website stays in one mounted Android view. This state is
/// deliberately separate from an account authorized for Xen's native requests.
#[derive(Clone, Copy)]
pub struct Browser {
    pub view: ElementRef,
    pub hosted: Stored<bool>,
    pub browsing: Signal<bool>,
    pub problem: Signal<Option<&'static str>>,
    pub rows: Signal<Vec<reader::Row>>,
    pub reading: Signal<Option<u128>>,
    page: Signal<Option<login::Page>>,
    can_go_back: Stored<bool>,
}

impl Browser {
    pub(super) fn new() -> Self {
        Self {
            view: element_ref(),
            hosted: stored(false),
            browsing: signal(false),
            problem: signal(None),
            rows: signal(Vec::new()),
            reading: signal(None),
            page: signal(None),
            can_go_back: stored(false),
        }
    }

    pub fn home(self) {
        self.problem.set(None);
        self.view.load(WebLoad::new(login::HOME, vec![]).unwrap());
    }

    pub fn at_home(self) -> bool {
        self.page.get() == Some(login::Page::Home) && self.problem.get().is_none()
    }

    pub fn in_reader(self) -> bool {
        self.rows.with(|rows| !rows.is_empty())
    }

    pub fn leave_reader(self) {
        self.reading.set(None);
        self.rows.set(Vec::new());
    }

    pub fn open_post(self, post: &crate::model::Post) {
        self.leave_reader();
        // The reader validated both components of this canonical x.com URL.
        if let Some(request) = WebLoad::new(post.url(), vec![]) {
            self.view.load(request);
        }
    }

    pub(super) fn back(self) -> bool {
        if self.in_reader() {
            self.leave_reader();
        } else if self.at_home() {
            // Back from the timeline backgrounds the app. Never return to
            // the password form in the web view's navigation history.
            return false;
        } else if self.can_go_back.get() && self.problem.get().is_none() {
            self.view.go_back();
        } else {
            self.home();
        }
        true
    }
}

impl Verification {
    pub fn description(self) -> &'static str {
        match self {
            Self::Closing => "Closing the sign-in page…",
            Self::Home => "Loading your X home page…",
            Self::Download => "Downloading X’s website files…",
            Self::Reading => "Reading X’s website settings…",
            Self::Viewer => "Confirming your profile with X…",
            Self::Saving => "Saving your account on this device…",
        }
    }

    fn interruption(self, error: &Error) -> String {
        let action = match self {
            Self::Home => "loading your X home page",
            Self::Download => "downloading X’s website files",
            _ => "confirming your profile",
        };
        match error {
            Error::Timeout => format!("Timed out while {action}."),
            Error::Unavailable => format!("X was unavailable while {action}."),
            Error::Connection => format!("Lost the connection while {action}."),
            Error::Website { .. } => match self {
                Self::Home => format!(
                    "Xen couldn’t load your X home page. {error} Check x.com for sign-in or verification prompts."
                ),
                Self::Download => {
                    format!("A public X website file didn’t load. {error} Try again later.")
                }
                _ => format!(
                    "Xen couldn’t confirm your profile. {error} Check x.com for verification prompts. Website sign-in alone may not grant Xen access."
                ),
            },
            _ => error.to_string(),
        }
    }
}

impl Store {
    pub fn website(self) -> bool {
        self.auth.website().is_some()
    }

    fn web_current(self, serial: u64) -> bool {
        self.login_serial.get() == serial && self.panel.get() == Some(Panel::WebLogin)
    }

    fn sign_in_deadline(self, serial: u64) {
        self.owner.run(|| {
            set_timeout(Duration::from_secs(600), move || {
                if self.web_current(serial) && !self.browser.browsing.get() {
                    self.fail_web("Sign-in timed out. Start again.".into());
                }
            });
        });
    }

    pub fn native_login(self) {
        self.begin_web(false);
    }

    pub fn open_site(self) {
        self.begin_web(true);
    }

    fn begin_web(self, hosted: bool) {
        if self.live() || self.signing.get() {
            return;
        }
        let resume = hosted && login::saved();
        dismiss_keyboard();
        let serial = self.login_serial.replace(self.login_serial.get() + 1) + 1;
        self.browser.hosted.replace(hosted);
        self.browser.browsing.set(resume);
        self.browser.page.set(None);
        self.browser.leave_reader();
        self.browser.can_go_back.replace(false);
        self.browser.problem.set(None);
        self.web_state.set(WebState::Opening);
        self.web_reading.replace(false);
        self.web_incomplete.set(false);
        self.panel.set(Some(Panel::WebLogin));
        self.task(async move {
            let result = login::open(resume).await;
            if !self.web_current(serial) {
                return;
            }
            match result {
                Ok(()) => {
                    self.web_state.set(WebState::Ready);
                    if !resume {
                        self.sign_in_deadline(serial);
                    }
                }
                Err(e) => self.web_error(&e.to_string()),
            }
        });
    }

    pub fn web_page(self, page: login::Page, can_go_back: bool, loaded: bool) {
        if self.panel.get() != Some(Panel::WebLogin) || self.web_state.get() != WebState::Ready {
            return;
        }
        let browser = self.browser;
        if !browser.hosted.get() {
            if page == login::Page::Home {
                self.web_continue(true);
            }
            return;
        }
        browser.can_go_back.replace(can_go_back);
        let changed = browser.page.get_untracked() != Some(page);
        if changed {
            browser.page.set(Some(page));
            browser.leave_reader();
        }
        if changed || loaded {
            browser.problem.set(None);
        }
        if page == login::Page::Login && browser.browsing.get() {
            browser.browsing.set(false);
            // X can ask for a new login hours later. Never let the previous
            // form's deadline interrupt a fresh sign-in.
            let serial = self.login_serial.replace(self.login_serial.get() + 1) + 1;
            self.sign_in_deadline(serial);
            if let Err(e) = login::forget() {
                self.notify(e.to_string());
            }
        }
        if page == login::Page::Home && !browser.browsing.get() {
            // This is a display transition, not proof of identity. X's own
            // page decides whether the visitor can see any account content.
            dismiss_keyboard();
            browser.browsing.set(true);
            if self.prefs.with_untracked(|p| p.preview) {
                self.settings(|p| p.preview = false);
                self.mode.set(Mode::Welcome);
            }
            if let Err(e) = login::remember() {
                self.notify(e.to_string());
            }
            self.task(async move {
                if let Err(e) = login::persist().await {
                    self.notify(e.to_string());
                }
            });
        }
        if browser.browsing.get() && (changed || loaded) {
            browser.view.inject_java_script(concat!(
                "(() => { if (window.top !== window || location.origin !== 'https://x.com') return;\n",
                include_str!("../site/filter.js"),
                "\nfilterTimeline(); })();",
            ));
        }
    }

    pub fn read_home(self) {
        let browser = self.browser;
        if !browser.browsing.get() || !browser.at_home() || browser.reading.get().is_some() {
            return;
        }
        let mut bytes = [0; 16];
        if getrandom::fill(&mut bytes).is_err() {
            self.notify("Couldn’t start the reader.");
            return;
        }
        let id = u128::from_le_bytes(bytes);
        browser.reading.set(Some(id));
        browser.view.inject_java_script(reader::snapshot(id));
        let serial = self.login_serial.get();
        self.owner.run(|| {
            set_timeout(Duration::from_secs(3), move || {
                if self.web_current(serial) && browser.reading.get() == Some(id) {
                    browser.reading.set(None);
                    self.notify("Couldn’t open the reader. You can keep reading on x.com.");
                }
            });
        });
    }

    /// A page message can only supply untrusted display data for one explicit
    /// reader request. It cannot sign in, open a URL or trigger a write.
    pub fn read_message(self, message: &str) {
        let browser = self.browser;
        let Some(id) = browser.reading.get() else {
            return;
        };
        if !browser.browsing.get() || !browser.at_home() {
            return;
        }
        let Some(rows) = self
            .prefs
            .with_untracked(|p| reader::response(message, id, &p.filters))
        else {
            return;
        };
        browser.reading.set(None);
        if rows.is_empty() {
            self.notify(
                "No readable posts yet. Wait for your Home timeline or scroll to more posts.",
            );
        } else {
            browser.rows.set(rows);
        }
    }

    pub fn clear_site(self) {
        let serial = self.login_serial.get();
        self.task(async move {
            let answer = nsh_base::alert_dialog()
                .title("Sign out of Xen?")
                .description("Remove x.com cookies and site storage from Xen on this device. Other browsers and apps stay signed in.")
                .cancel("keep", "Cancel")
                .destructive("clear", "Sign out")
                .close_on_escape(true)
                .close_on_backdrop_press(true)
                .show().await;
            if self.web_current(serial) && self.browser.browsing.get()
                && answer.is_ok_and(|a| a.action.as_deref() == Some("clear")) {
                if let Err(e) = login::forget() {
                    self.notify(e.to_string());
                }
                self.browser.browsing.set(false);
                self.close();
            }
        });
    }

    pub fn web_error(self, message: &str) {
        if self.panel.get() != Some(Panel::WebLogin)
            || !matches!(self.web_state.get(), WebState::Ready | WebState::Opening)
        {
            return;
        }
        self.fail_web(message.to_owned());
    }

    fn fail_web(self, message: String) {
        self.stop_web();
        self.web_state.set(WebState::Failed(message));
    }

    pub(super) fn stop_web(self) {
        self.login_serial.with(|serial| *serial += 1);
        self.browser.leave_reader();
        self.browser.browsing.set(false);
        if let Some(attempt) = self.verifying.replace(None) {
            attempt.revoke();
        }
        if matches!(self.web_state.get(), WebState::Ready | WebState::Opening) {
            self.task(async move {
                if let Err(e) = login::close().await {
                    self.notify(e.to_string());
                }
            });
        }
    }

    pub fn web_continue(self, automatic: bool) {
        // A local cookie read must not toggle the controls under the user's
        // finger or cause repeated accessibility events while X settles.
        if self.browser.hosted.get()
            || self.web_state.get() != WebState::Ready
            || self.web_reading.replace(true)
        {
            return;
        }
        let serial = self.login_serial.get();
        self.task(async move {
            let result = login::session().await;
            if !self.web_current(serial) {
                return;
            }
            self.web_reading.replace(false);
            let session = match result {
                Err(e) => return self.web_error(&e.to_string()),
                Ok(None) => {
                    if !automatic {
                        self.web_incomplete.set(true);
                    }
                    return;
                }
                Ok(Some(session)) => Rc::new(session),
            };
            dismiss_keyboard();
            // Unmount the page and remove its site data even when X later
            // rejects the native request, or the user cancels during verification.
            self.web_state
                .set(WebState::Verifying(Verification::Closing));
            self.verifying.replace(Some(session.clone()));
            let closed = login::close().await;
            if !self.web_current(serial) {
                return;
            }
            match closed {
                Ok(()) => self.check_account(session),
                Err(e) => self.fail_web(e.to_string()),
            }
        });
    }

    pub fn retry_check(self) {
        if self.panel.get() == Some(Panel::WebLogin)
            && matches!(self.web_state.get(), WebState::RetryCheck(_))
            && let Some(session) = self.verifying.get()
        {
            self.check_account(session);
        }
    }

    fn check_account(self, session: Rc<Session>) {
        let serial = self.login_serial.get();
        self.web_state.set(WebState::Verifying(Verification::Home));
        self.task(async move {
            let report = move |step| {
                if self.web_current(serial) {
                    self.web_state.set(WebState::Verifying(step));
                }
            };
            let result = session.verify(report).await;
            if !self.web_current(serial) {
                return;
            }
            match result {
                Ok(account) => {
                    report(Verification::Saving);
                    let saved = self
                        .auth
                        .connect(account, || self.web_current(serial))
                        .await;
                    if !self.web_current(serial) {
                        return;
                    }
                    match saved {
                        Ok(()) => {
                            self.verifying.replace(None);
                            self.connected(false);
                        }
                        Err(e) => self.fail_web(e.to_string()),
                    }
                }
                Err(e) => {
                    let WebState::Verifying(step) = self.web_state.get() else {
                        return;
                    };
                    let message = step.interruption(&e);
                    if matches!(e, Error::Timeout | Error::Connection | Error::Unavailable) {
                        self.web_state.set(WebState::RetryCheck(message));
                    } else {
                        self.fail_web(message);
                    }
                }
            }
        });
    }
}
