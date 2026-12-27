//! An experimental, first-party website session. This transport is separate
//! from OAuth and can never fall through to a metered v2 request.
#[cfg(target_os = "android")]
mod android;
mod decode;
pub mod login;
mod operations;
pub mod reader;
#[cfg(all(test, not(target_os = "android")))]
mod tests;
mod transport;

use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use tokio::sync::{Mutex, Notify};
use zeroize::Zeroize;

use crate::{
    http::{Error, Result},
    model::User,
};
use operations::Catalog;

/// Coarse progress only. No URLs, request headers or response text reach the UI.
#[derive(Clone, Copy, PartialEq)]
pub enum Verification {
    Closing,
    Home,
    Download,
    Reading,
    Viewer,
    Saving,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Account {
    pub me: User,
    pub session: Rc<Session>,
}

// Never implement Debug for a grant, include it in a URL or store it in NSH
// preferences. Only the Android Keystore-backed vault serializes this value.
#[derive(Serialize, Deserialize)]
pub struct Session {
    token: RefCell<String>,
    csrf: RefCell<String>,
    // CookieManager only exposes the initial name/value pairs. When X
    // renews either cookie, retain its deadline across app restarts.
    #[serde(default)]
    token_until: Cell<Option<i64>>,
    #[serde(default)]
    csrf_until: Cell<Option<i64>>,
    #[serde(skip)]
    revision: Cell<u64>,
    #[serde(skip)]
    saved: Cell<u64>,
    #[serde(skip)]
    retry_after: Cell<i64>,
    #[serde(skip)]
    revoked: Cell<bool>,
    #[serde(skip)]
    cancelled: Notify,
    #[serde(skip)]
    catalog: Mutex<Option<Catalog>>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.token.get_mut().zeroize();
        self.csrf.get_mut().zeroize();
    }
}

impl Session {
    fn valid_value(value: &str) -> bool {
        !value.is_empty()
            && value.len() <= 512
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~%=".contains(&b))
    }

    fn from_sign_in(header: &str) -> Result<Option<Self>> {
        let invalid = || Error::from("X returned an invalid sign-in. Start again.");
        let read = |name: &str| {
            let mut values = header.split(';').filter_map(|part| {
                let (key, value) = part.trim().split_once('=')?;
                (key == name).then_some(value)
            });
            let Some(value) = values.next().filter(|s| !s.is_empty()) else {
                return Ok(None);
            };
            if values.next().is_some() || !Self::valid_value(value) {
                return Err(invalid());
            }
            Ok(Some(value))
        };
        Ok(match (read("auth_token")?, read("ct0")?) {
            (Some(token), Some(csrf)) => Some(Self {
                token: RefCell::new(token.to_owned()),
                csrf: RefCell::new(csrf.to_owned()),
                token_until: Cell::new(None),
                csrf_until: Cell::new(None),
                revision: Cell::new(0),
                saved: Cell::new(0),
                retry_after: Cell::new(0),
                revoked: Cell::new(false),
                cancelled: Notify::new(),
                catalog: Mutex::new(None),
            }),
            _ => None,
        })
    }

    pub async fn verify(self: Rc<Self>, report: impl Fn(Verification)) -> Result<Account> {
        let data = self
            .query_with_progress("Viewer", json!({"withCommunitiesMemberships":true}), &report)
            .await
            .map_err(|error| match error {
                Error::Expired => Error::from("X didn’t authorize this session for Xen. A website login alone may not grant access."),
                other => other,
            })?;
        // Only X's authenticated viewer identifies the account. No identity
        // supplied by a web message, deep link or local cookie is trusted.
        let me = decode::user(&data["viewer"]["user_results"]["result"]).ok_or_else(|| {
            Error::from("X didn’t confirm your account. Complete sign-in on X and try again.")
        })?;
        Ok(Account { me, session: self })
    }

    pub fn revoke(&self) {
        self.revoked.set(true);
        self.cancelled.notify_waiters();
        self.token.borrow_mut().zeroize();
        self.csrf.borrow_mut().zeroize();
    }

    pub fn unsaved(&self) -> Option<u64> {
        (!self.revoked.get() && self.saved.get() != self.revision.get())
            .then(|| self.revision.get())
    }

    pub fn saved(&self, revision: u64) {
        self.saved.set(revision);
    }
}
