use super::{Mode, Panel, Store};
use crate::{
    http::Error,
    model::{Feed, Page, User},
    sample,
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
    Failed(&'static str, String),
}

/// Home can already be visible while X decides whether to provide the
/// account identity. None means there is no provisional account.
#[derive(Clone, PartialEq)]
pub enum ProfileState {
    Checking,
    Retry(String),
    Limited(String),
}

/// The signed-in website stays in one mounted Android view. This state is
/// deliberately separate from an account authorized for Xen's native requests.
#[derive(Clone, Copy)]
pub struct Browser {
    pub view: ElementRef,
    pub hosted: Stored<bool>,
    // The WebView has unmounted, but its own site data is still available
    // for an explicit return to x.com if native Home isn't available.
    pub handoff: Stored<bool>,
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
            handoff: stored(false),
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
            Self::Home => "Loading your X home page…",
            Self::Download => "Downloading X’s website files…",
            Self::Reading => "Reading X’s website settings…",
            Self::Timeline => "Loading posts from Following…",
        }
    }

    fn interruption(self, error: &Error) -> String {
        let action = match self {
            Self::Home => "loading your X home page",
            Self::Download => "downloading X’s website files",
            Self::Reading => "reading X’s website settings",
            Self::Timeline => "loading your Following timeline",
        };
        match error {
            Error::Timeout => format!("Timed out while {action}."),
            Error::Unavailable => format!("X was unavailable while {action}."),
            Error::Connection => format!("Lost the connection while {action}."),
            Error::Website {
                status: 404 | 422, ..
            } => {
                format!("There was a problem {action}. {error}")
            }
            Error::Website { .. } => match self {
                Self::Home => format!(
                    "Xen couldn’t load your X home page. {error} Check x.com for sign-in or verification prompts."
                ),
                Self::Download => {
                    format!("A public X website file didn’t load. {error} Try again later.")
                }
                _ => format!(
                    "Xen couldn’t load your Following timeline. {error} Check x.com for verification prompts."
                ),
            },
            _ => error.to_string(),
        }
    }
}

impl Store {
    pub fn website(self) -> bool {
        self.read_only() || self.auth.website().is_some()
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
        let resume = login::saved();
        dismiss_keyboard();
        let serial = self.login_serial.replace(self.login_serial.get() + 1) + 1;
        self.browser.hosted.replace(hosted);
        self.browser.browsing.set(hosted && resume);
        self.browser.handoff.replace(false);
        self.browser.page.set(None);
        self.browser.leave_reader();
        self.browser.can_go_back.replace(false);
        self.browser.problem.set(None);
        self.web_state.set(WebState::Opening);
        self.web_reading.replace(false);
        self.panel.set(Some(Panel::WebLogin));
        self.task(async move {
            let result = login::open(resume).await;
            if !self.web_current(serial) {
                return;
            }
            match result {
                Ok(()) => {
                    self.web_state.set(WebState::Ready);
                    if !hosted || !resume {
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
            browser.page.set(Some(page));
            if page == login::Page::Home {
                self.web_continue();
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
        self.web_state
            .set(WebState::Failed("Couldn’t finish sign-in", message));
    }

    pub(super) fn stop_web(self) {
        self.login_serial.with(|serial| *serial += 1);
        self.browser.leave_reader();
        self.browser.browsing.set(false);
        if let Some(attempt) = self.verifying.replace(None) {
            attempt.revoke();
        }
        if self.browser.handoff.replace(false)
            || matches!(self.web_state.get(), WebState::Ready | WebState::Opening)
        {
            if login::saved()
                && let Err(e) = login::forget()
            {
                self.notify(e.to_string());
            }
            self.task(async move {
                if let Err(e) = login::close().await {
                    self.notify(e.to_string());
                }
            });
        }
    }

    fn web_continue(self) {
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
            if !self.browser.at_home() {
                return;
            }
            let session = match result {
                Err(e) => return self.web_error(&e.to_string()),
                Ok(None) => return,
                Ok(Some(session)) => Rc::new(session),
            };
            dismiss_keyboard();
            // Leave x.com before the native request. The pending session is
            // never an identity and is never written to the account vault.
            if login::upgrade_home()
                && let Err(e) = login::remember()
            {
                return self.fail_web(e.to_string());
            }
            self.browser.handoff.replace(true);
            self.verifying.replace(Some(session.clone()));
            self.load_first_home(session);
        });
    }

    pub fn retry_check(self) {
        if self.panel.get() == Some(Panel::WebLogin)
            && matches!(self.web_state.get(), WebState::RetryCheck(_))
            && let Some(session) = self.verifying.get()
        {
            self.load_first_home(session);
        }
    }

    fn load_first_home(self, session: Rc<Session>) {
        let serial = self.login_serial.get();
        self.web_state.set(WebState::Verifying(Verification::Home));
        self.task(async move {
            let report = move |step| {
                if self.web_current(serial) {
                    self.web_state.set(WebState::Verifying(step));
                }
            };
            let result = session.first_home(report).await;
            if !self.web_current(serial) {
                return;
            }
            match result {
                Ok(page) => self.start_home(page, session),
                Err(Error::Expired) => self.leave_native(true),
                Err(e) => {
                    let WebState::Verifying(step) = self.web_state.get() else {
                        return;
                    };
                    let message = step.interruption(&e);
                    if matches!(
                        e,
                        Error::Timeout
                            | Error::Connection
                            | Error::Unavailable
                            | Error::RateLimited
                    ) {
                        self.web_state.set(WebState::RetryCheck(message));
                    } else {
                        self.native_failure("Couldn’t load Home", message);
                    }
                }
            }
        });
    }

    fn start_home(self, page: Page, session: Rc<Session>) {
        // A real, decoded Home page is sufficient for reading. Never show
        // preview data, infer a viewer from a post, or reload page one.
        if self.prefs.with(|p| p.preview) {
            self.settings(|p| p.preview = false);
        }
        self.inbox.set(false);
        self.profile_state.set(Some(ProfileState::Checking));
        self.reset(User::default(), Vec::new());
        self.merge(Feed::Home, page, false);
        self.mode.set(Mode::Browsing);
        self.confirm_profile(session);
    }

    fn current_home(self, serial: u64) -> bool {
        self.login_serial.get() == serial && self.read_only()
    }

    pub fn retry_profile(self) {
        if matches!(self.profile_state.get(), Some(ProfileState::Retry(_)))
            && let Some(session) = self.verifying.get()
        {
            self.profile_state.set(Some(ProfileState::Checking));
            self.confirm_profile(session);
        }
    }

    fn confirm_profile(self, session: Rc<Session>) {
        let serial = self.login_serial.get();
        self.task(async move {
            let result = session.verify().await;
            if !self.current_home(serial) {
                return;
            }
            let account = match result {
                Ok(account) => account,
                Err(Error::Expired | Error::Cancelled) => return self.leave_native(true),
                Err(
                    e @ (Error::Connection
                    | Error::Timeout
                    | Error::Unavailable
                    | Error::RateLimited),
                ) => {
                    self.profile_state
                        .set(Some(ProfileState::Retry(e.to_string())));
                    return;
                }
                // A profile-only refusal doesn't invalidate the Home page
                // that X already returned. Never retry the refused operation.
                Err(
                    e @ (Error::MissingOperation(_)
                    | Error::Website {
                        status: 403,
                        code: None,
                    }),
                ) => {
                    self.profile_state
                        .set(Some(ProfileState::Limited(e.to_string())));
                    return;
                }
                // A verification challenge, redirect or malformed identity
                // must not be accepted as a signed-in account.
                Err(e) => {
                    self.native_failure(
                        "Couldn’t confirm your profile",
                        format!("{e} Check x.com for verification prompts."),
                    );
                    return;
                }
            };
            // Remove the temporary WebView session before persisting the
            // confirmed account. Cancelling the handoff invalidates both.
            let cleared = login::close().await;
            if !self.current_home(serial) {
                return;
            }
            if let Err(e) = cleared {
                return self.native_failure("Couldn’t close sign-in", e.to_string());
            }
            self.browser.handoff.replace(false);
            let me = account.me.clone();
            let saved = self
                .auth
                .connect(account, || self.current_home(serial))
                .await;
            if !self.current_home(serial) {
                return;
            }
            if let Err(e) = saved {
                return self.native_failure("Couldn’t save your account", e.to_string());
            }
            self.verifying.replace(None);
            self.me.set(me);
            self.profile_state.set(None);
            // A reader may already have opened a post or author. Fetch the
            // details they requested, leaving their place on Home intact.
            if matches!(self.key(), Feed::Replies(_) | Feed::Profile(_)) {
                self.load(false);
            }
        });
    }

    fn discard_pending(self) {
        self.login_serial.with(|serial| *serial += 1);
        if let Some(session) = self.verifying.replace(None) {
            session.revoke();
        }
        if self.read_only() {
            self.profile_state.set(None);
            self.reset(sample::guest(), Vec::new());
            self.mode.set(Mode::Welcome);
        }
    }

    fn native_failure(self, title: &'static str, message: String) {
        self.discard_pending();
        self.web_state.set(WebState::Failed(title, message));
        self.panel.set(Some(Panel::WebLogin));
    }

    pub(super) fn leave_native(self, expired: bool) {
        self.discard_pending();
        self.stop_web();
        self.panel.set(None);
        if expired {
            self.notify(Error::Expired.to_string());
        }
    }

    pub fn continue_on_site(self) {
        if !self.browser.handoff.get()
            || matches!(self.profile_state.get(), Some(ProfileState::Checking))
        {
            return;
        }
        if let Err(e) = login::remember() {
            return self.notify(e.to_string());
        }
        self.discard_pending();
        self.open_site();
    }
}
