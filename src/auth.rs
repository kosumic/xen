//! Account lifetime, encrypted grant storage and the optional OAuth 2.0 flow.
use std::rc::Rc;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use nsh_core::{
    platform::HttpRequest,
    prelude::{Stored, stored},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use url::Url;

use crate::{
    api::USER_FIELDS,
    decode,
    http::{API, Error, Result, form, send},
    model::{User, now},
    site,
};

pub const CALLBACK: &str = "dev.kosumi.xen://oauth";
// The old OAuth transport remains available to the host's synthetic test
// harness. Android has no developer sign-in or native API network grant.
pub const DEVELOPER_SIGN_IN: bool = !cfg!(target_os = "android");
pub const BUILT_IN_CLIENT: Option<&str> = option_env!("X_CLIENT_ID");
const SCOPES: &str = "tweet.read tweet.write users.read like.write bookmark.read bookmark.write follows.read follows.write media offline.access";

#[derive(Clone, Serialize, Deserialize)]
struct Pending {
    client: String,
    state: String,
    verifier: String,
    started: i64,
    inbox: bool,
}

fn nonce() -> Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| Error::from("Could not start a secure sign-in."))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

impl Pending {
    fn new(client: &str, inbox: bool) -> Result<Self> {
        if client.is_empty()
            || client.len() > 512
            || !client
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._~=-".contains(&b))
        {
            return Err("Enter only the public client ID, without spaces.".into());
        }
        Ok(Self {
            client: client.into(),
            state: nonce()?,
            verifier: nonce()?,
            started: now(),
            inbox,
        })
    }

    fn url(&self) -> String {
        let scope = if self.inbox {
            format!("{SCOPES} dm.read")
        } else {
            SCOPES.to_owned()
        };
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(self.verifier.as_bytes()));
        let query = form(&[
            ("response_type", "code"),
            ("client_id", &self.client),
            ("redirect_uri", CALLBACK),
            ("scope", &scope),
            ("state", &self.state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ]);
        format!("https://x.com/i/oauth2/authorize?{query}")
    }

    fn expired(&self) -> bool {
        !(0..=600_000).contains(&now().saturating_sub(self.started))
    }

    fn code(&self, callback: &str) -> Result<String> {
        if self.expired() {
            return Err("Sign-in timed out. Start again.".into());
        }
        let invalid = || Error::from("Invalid sign-in callback. Start again.");
        let url = Url::parse(callback).map_err(|_| invalid())?;
        let mut states = url.query_pairs().filter(|(k, _)| k == "state");
        if callback.split('?').next() != Some(CALLBACK)
            || url.fragment().is_some()
            || !states.next().is_some_and(|(_, v)| v == self.state)
            || states.next().is_some()
        {
            return Err(invalid());
        }
        let mut codes = url.query_pairs().filter(|(k, _)| k == "code");
        let code = codes
            .next()
            .map(|(_, v)| v.into_owned())
            .filter(|v| !v.is_empty())
            .ok_or(Error::Cancelled)?;
        if codes.next().is_some() || url.query_pairs().any(|(k, _)| k == "error") {
            return Err(invalid());
        }
        Ok(code)
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Tokens {
    access: String,
    refresh: Option<String>,
    expires: i64,
}

async fn token(params: &[(&str, &str)]) -> Result<Tokens> {
    let request = HttpRequest::post(format!("{API}/oauth2/token"), form(params))
        .header("Content-Type", "application/x-www-form-urlencoded");
    let data = send(request).await?;
    let access = data["access_token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::from("X did not issue a token."))?;
    let lifetime = data["expires_in"]
        .as_i64()
        .unwrap_or(7200)
        .clamp(0, 31_536_000);
    Ok(Tokens {
        access: access.into(),
        refresh: data["refresh_token"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        expires: now() + (lifetime - 60) * 1000,
    })
}

#[derive(Clone, Serialize, Deserialize)]
struct Session {
    client: String,
    me: User,
    tokens: Tokens,
    inbox: bool,
}

// A new permission grant is reversible. Keep the previous account until it succeeds.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Record {
    pending: Option<Pending>,
    session: Option<Session>,
    #[serde(default)]
    website: Option<site::Account>,
}

#[cfg(target_os = "android")]
struct Vault(nsh_secure_storage::SecureStorage);

#[cfg(target_os = "android")]
impl Vault {
    fn new() -> Self {
        Self(nsh_secure_storage::SecureStorage::new(Default::default()))
    }

    async fn read(&self) -> Result<Record> {
        let error = || Error::from("Could not read the saved sign-in on this device.");
        let stored = self
            .0
            .read("account", &Default::default())
            .await
            .map_err(|_| error())?;
        match stored {
            Some(value) => {
                serde_json::from_str(&zeroize::Zeroizing::new(value)).map_err(|_| error())
            }
            None => Ok(Record::default()),
        }
    }

    async fn write(&self, record: &Record) -> Result<()> {
        let data =
            if record.session.is_none() && record.pending.is_none() && record.website.is_none() {
                None
            } else {
                Some(zeroize::Zeroizing::new(
                    serde_json::to_string(record)
                        .map_err(|_| Error::from("Could not save sign-in."))?,
                ))
            };
        self.0
            .write(
                "account",
                data.as_ref().map(|value| value.as_str()),
                &Default::default(),
            )
            .await
            .map_err(|_| Error::from("Could not update the saved sign-in. Try again."))
    }
}

// The headless host has no Android Keystore. It never writes account data to disk.
#[cfg(not(target_os = "android"))]
struct Vault(std::cell::RefCell<Record>);

#[cfg(not(target_os = "android"))]
impl Vault {
    fn new() -> Self {
        Self(Default::default())
    }
    async fn read(&self) -> Result<Record> {
        Ok(self.0.borrow().clone())
    }
    async fn write(&self, record: &Record) -> Result<()> {
        self.0.replace(record.clone());
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct Auth {
    record: Stored<Record>,
    // Serialize token rotation, cancellation and sign-out, including the Keystore write.
    gate: Stored<Rc<Mutex<Vault>>>,
    generation: Stored<u64>,
}

impl Auth {
    pub fn new() -> Self {
        Self {
            record: stored(Record::default()),
            gate: stored(Rc::new(Mutex::new(Vault::new()))),
            generation: stored(0),
        }
    }

    pub fn generation(self) -> u64 {
        self.generation.get()
    }

    pub fn pending(self) -> bool {
        self.record.with(|r| r.pending.is_some())
    }

    pub fn account(self) -> Option<(User, bool)> {
        self.record.with(|r| {
            r.website
                .as_ref()
                .map(|s| (s.me.clone(), false))
                .or_else(|| r.session.as_ref().map(|s| (s.me.clone(), s.inbox)))
        })
    }

    pub fn website(self) -> Option<Rc<site::Session>> {
        self.record
            .with(|r| r.website.as_ref().map(|s| s.session.clone()))
    }

    // Persist rotation under the same lock as sign-out. Recheck the current
    // account after waiting: a delayed response must never restore an old grant.
    pub async fn save_rotation(self) -> Result<()> {
        let Some(session) = self.website().filter(|s| s.unsaved().is_some()) else {
            return Ok(());
        };
        let lock = self.gate.get();
        let vault = lock.lock().await;
        if self
            .website()
            .is_none_or(|current| !Rc::ptr_eq(&session, &current))
        {
            return Ok(());
        }
        if let Some(revision) = session.unsaved() {
            vault.write(&self.record.get()).await?;
            session.saved(revision);
        }
        Ok(())
    }

    pub async fn connect(self, account: site::Account, current: impl Fn() -> bool) -> Result<()> {
        let lock = self.gate.get();
        let vault = lock.lock().await;
        if !current() || self.account().is_some() {
            return Err(Error::Cancelled);
        }
        let record = Record {
            website: Some(account),
            ..Default::default()
        };
        vault.write(&record).await?;
        if !current() {
            vault.write(&self.record.get()).await?;
            return Err(Error::Cancelled);
        }
        self.record.replace(record);
        self.generation.with(|n| *n += 1);
        Ok(())
    }

    pub async fn restore(self, client: &str) -> Result<Option<String>> {
        let lock = self.gate.get();
        let vault = lock.lock().await;
        let mut record = vault.read().await?;
        if !DEVELOPER_SIGN_IN {
            // An upgrade must not reactivate a previous OAuth session.
            record.session = None;
            record.pending = None;
        }
        if !client.is_empty()
            && (record.pending.as_ref().is_some_and(|p| p.client != client)
                || record.session.as_ref().is_some_and(|s| s.client != client))
        {
            record = Record::default();
            vault.write(&record).await?;
        } else if record.pending.as_ref().is_some_and(Pending::expired) {
            record.pending = None;
            vault.write(&record).await?;
        }
        let id = record
            .pending
            .as_ref()
            .map(|p| p.client.clone())
            .or_else(|| record.session.as_ref().map(|s| s.client.clone()));
        self.record.replace(record);
        Ok(id)
    }

    pub async fn begin(self, client: &str, inbox: bool) -> Result<String> {
        if !DEVELOPER_SIGN_IN || self.website().is_some() {
            return Err(Error::Cancelled);
        }
        let pending = Pending::new(client, inbox)?;
        let url = pending.url();
        let lock = self.gate.get();
        let vault = lock.lock().await;
        let mut record = self.record.get();
        record.pending = Some(pending);
        vault.write(&record).await?;
        self.record.replace(record);
        Ok(url)
    }

    pub async fn cancel(self) -> Result<()> {
        let lock = self.gate.get();
        let vault = lock.lock().await;
        let mut record = self.record.get();
        if record.pending.take().is_some() {
            self.record.replace(record.clone());
            vault.write(&record).await?;
        }
        Ok(())
    }

    pub async fn finish(self, callback: &str) -> Result<bool> {
        let pending = self
            .record
            .with(|r| r.pending.clone())
            .ok_or(Error::Cancelled)?;
        let code = pending.code(callback)?;
        let tokens = token(&[
            ("client_id", &pending.client),
            ("code", &code),
            ("code_verifier", &pending.verifier),
            ("redirect_uri", CALLBACK),
            ("grant_type", "authorization_code"),
        ])
        .await
        .map_err(|e| {
            if e == Error::Expired {
                Error::from("X rejected this sign-in. Start again.")
            } else {
                e
            }
        })?;
        let profile = HttpRequest::get(format!("{API}/users/me?user.fields={USER_FIELDS}"))
            .header("Authorization", format!("Bearer {}", tokens.access));
        let me = decode::user(&send(profile).await?["data"])
            .ok_or_else(|| Error::from("Could not load your X profile."))?;
        let lock = self.gate.get();
        let vault = lock.lock().await;
        if !self
            .record
            .with(|r| r.pending.as_ref().is_some_and(|p| p.state == pending.state))
        {
            return Err(Error::Cancelled);
        }
        if self
            .account()
            .is_some_and(|(previous, _)| previous.id != me.id)
        {
            return Err("Use the same X account for your inbox.".into());
        }
        let record = Record {
            pending: None,
            website: None,
            session: Some(Session {
                client: pending.client,
                me,
                tokens,
                inbox: pending.inbox,
            }),
        };
        vault.write(&record).await?;
        self.record.replace(record);
        self.generation.with(|n| *n += 1);
        Ok(pending.inbox)
    }

    pub async fn logout(self) -> Result<()> {
        let lock = self.gate.get();
        let vault = lock.lock().await;
        vault.write(&Record::default()).await?;
        if let Some(session) = self.website() {
            session.revoke();
        }
        self.record.replace(Record::default());
        self.generation.with(|n| *n += 1);
        Ok(())
    }

    async fn access(self, generation: u64, rejected: Option<&str>) -> Result<(String, bool)> {
        let lock = self.gate.get();
        let vault = lock.lock().await;
        if self.generation() != generation {
            return Err(Error::Cancelled);
        }
        let mut record = self.record.get();
        let account = record.session.as_mut().ok_or(Error::Expired)?;
        if account.tokens.expires > now() && rejected != Some(account.tokens.access.as_str()) {
            return Ok((account.tokens.access.clone(), false));
        }
        let refresh = account.tokens.refresh.as_deref().ok_or(Error::Expired)?;
        let mut tokens = token(&[
            ("client_id", &account.client),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh),
        ])
        .await?;
        if tokens.refresh.is_none() {
            tokens.refresh = Some(refresh.to_owned());
        }
        let access = tokens.access.clone();
        account.tokens = tokens;
        vault.write(&record).await?;
        self.record.replace(record);
        Ok((access, true))
    }

    pub async fn request(self, generation: u64, request: HttpRequest) -> Result<Value> {
        let (access, refreshed) = self.access(generation, None).await?;
        let make = |token: &str| {
            send(
                request
                    .clone()
                    .header("Authorization", format!("Bearer {token}")),
            )
        };
        // Retry only an explicit rejection, never a timeout on a write operation.
        let result = match make(&access).await {
            Err(Error::Expired) if !refreshed => {
                let (new, _) = self.access(generation, Some(&access)).await?;
                make(&new).await
            }
            other => other,
        };
        if self.generation() != generation {
            return Err(Error::Cancelled);
        }
        result
    }
}
