use super::{Panel, Store};
use crate::{
    http::Error,
    site::{Session, Verification, login},
};
use nsh_core::prelude::{dismiss_keyboard, set_timeout};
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

    pub fn web_login(self) {
        if self.live() || self.signing.get() {
            return;
        }
        dismiss_keyboard();
        let serial = self.login_serial.replace(self.login_serial.get() + 1) + 1;
        self.web_state.set(WebState::Opening);
        self.web_reading.replace(false);
        self.web_incomplete.set(false);
        self.panel.set(Some(Panel::WebLogin));
        self.task(async move {
            let result = login::open().await;
            if !self.web_current(serial) {
                return;
            }
            match result {
                Ok(()) => {
                    self.web_state.set(WebState::Ready);
                    // One deadline covers the sign-in page, account check and
                    // any retries. A pending session stays in memory only.
                    self.owner.run(|| {
                        set_timeout(Duration::from_secs(600), move || {
                            if self.web_current(serial) {
                                self.fail_web("Sign-in timed out. Start again.".into());
                            }
                        });
                    });
                }
                Err(e) => self.web_error(&e.to_string()),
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
        if self.web_state.get() != WebState::Ready || self.web_reading.replace(true) {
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
