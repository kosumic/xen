use super::{Panel, Store};
use crate::{http::Error, site::login};
use nsh_core::prelude::{dismiss_keyboard, set_timeout};
use std::{rc::Rc, time::Duration};

#[derive(Clone, Default, PartialEq)]
pub enum WebState {
    #[default]
    Opening,
    Ready,
    Verifying,
    Failed(String),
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
        self.web_busy.set(false);
        self.panel.set(Some(Panel::WebLogin));
        self.task(async move {
            let result = login::open().await;
            if !self.web_current(serial) {
                return;
            }
            match result {
                Ok(()) => {
                    self.web_state.set(WebState::Ready);
                    self.web_loading.set(true);
                    self.owner.run(|| {
                        set_timeout(Duration::from_secs(40), move || {
                            if self.web_current(serial) && self.web_loading.get() {
                                self.web_error(
                                    "X took too long to load. Check your connection and try again.",
                                );
                            }
                        });
                        set_timeout(Duration::from_secs(600), move || {
                            if self.web_current(serial) && self.web_state.get() == WebState::Ready {
                                self.web_error("Sign-in timed out. Start again.");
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
        self.login_serial.with(|serial| *serial += 1);
        self.web_state.set(WebState::Failed(message.to_owned()));
        self.clean_web();
    }

    pub(super) fn clean_web(self) {
        self.task(async move {
            if let Err(e) = login::close().await {
                self.notify(e.to_string());
            }
        });
    }

    pub fn web_continue(self, automatic: bool) {
        if self.web_state.get() != WebState::Ready || self.web_busy.get() {
            return;
        }
        let serial = self.login_serial.get();
        self.web_busy.set(true);
        self.task(async move {
            let result = login::session().await;
            if !self.web_current(serial) {
                return;
            }
            self.web_busy.set(false);
            let session = match result {
                Err(e) => return self.web_error(&e.to_string()),
                Ok(None) => {
                    if !automatic {
                        self.notify("Finish signing in on x.com first.");
                    }
                    return;
                }
                Ok(Some(session)) => Rc::new(session),
            };
            dismiss_keyboard();
            // Unmount the page and remove its site data even when X later
            // rejects the native request, or the user cancels during verification.
            self.web_state.set(WebState::Verifying);
            self.verifying.replace(Some(session.clone()));
            let result = async {
                login::close().await?;
                if !self.web_current(serial) {
                    return Err(Error::Cancelled);
                }
                let account = session.verify().await?;
                self.auth
                    .connect(account, || self.web_current(serial))
                    .await
            }
            .await;
            if !self.web_current(serial) {
                return;
            }
            self.verifying.replace(None);
            match result {
                Ok(()) => self.connected(false),
                Err(e) => self.web_state.set(WebState::Failed(e.to_string())),
            }
        });
    }
}
