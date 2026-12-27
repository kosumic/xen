//! A first-party website session stays in Android WebView. Ordinary app
//! storage records only whether to resume x.com or clear an unfinished login.
use nsh_core::storage::Storage;
use tokio::sync::Mutex;
use url::Url;

use super::Session;
use crate::http::{Error, Result};

const DIRTY: &str = "web-sign-in-open";
// The 0.4.0 test build recorded the website as the fallback even when the
// native lookup had failed before it could request Home. Give that session
// one launch with split-file support. Keep subsequent site choices separate.
const LEGACY_HOME: &str = "resume-home";
const LEGACY_FALLBACK: &str = "resume-site";
const RESUME: &str = "website-only";
pub const URL: &str = "https://x.com/i/flow/login";
pub const HOME: &str = "https://x.com/home";
static TRANSITION: Mutex<()> = Mutex::const_new(());

#[cfg(target_os = "android")]
pub(crate) use super::android::page_status;

pub(crate) struct PageStatus {
    pub progress: i32,
    pub page: Option<Page>,
    pub can_go_back: bool,
}

#[cfg(all(not(target_os = "android"), not(test)))]
pub(crate) async fn page_status(_: nsh_core::NodeId) -> Option<PageStatus> {
    None
}

#[cfg(all(not(target_os = "android"), test))]
pub(crate) use super::tests::page_status;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Page {
    Home,
    Login,
    Other,
}

/// Classify the top-level location without keeping its URL or query string.
pub(crate) fn page(url: &str) -> Option<Page> {
    let url = Url::parse(url).ok().filter(|url| {
        url.scheme() == "https"
            && url.host_str() == Some("x.com")
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
    })?;
    Some(match url.path() {
        "/home" | "/home/" => Page::Home,
        "/login" | "/i/flow/login" | "/i/flow/login/" => Page::Login,
        _ => Page::Other,
    })
}

pub fn saved() -> bool {
    matches!(
        Storage::get_item(DIRTY).as_deref(),
        Some(RESUME | LEGACY_HOME | LEGACY_FALLBACK)
    )
}

pub fn upgrade_home() -> bool {
    matches!(
        Storage::get_item(DIRTY).as_deref(),
        Some(LEGACY_HOME | LEGACY_FALLBACK)
    )
}

fn mark(value: &str) -> Result<()> {
    Storage::set_item(DIRTY, value).map_err(|_| Error::from("Free up some storage to sign in."))
}

pub fn remember() -> Result<()> {
    mark(RESUME)
}

pub fn forget() -> Result<()> {
    mark("1")
}

pub async fn recover() -> Result<()> {
    if Storage::get_item(DIRTY).is_some() && !saved() {
        close().await?;
    }
    Ok(())
}

pub async fn open(resume: bool) -> Result<()> {
    let _guard = TRANSITION.lock().await;
    if !resume {
        forget()?;
    }
    #[cfg(target_os = "android")]
    {
        super::android::secure(true).await?;
        if !resume {
            super::android::clear().await?;
        }
    }
    Ok(())
}

pub async fn persist() -> Result<()> {
    #[cfg(target_os = "android")]
    super::android::flush().await?;
    Ok(())
}

pub async fn close() -> Result<()> {
    let _guard = TRANSITION.lock().await;
    #[cfg(target_os = "android")]
    {
        // Give the native mount a frame to dispose of the WebView first.
        nsh_core::prelude::timer(std::time::Duration::from_millis(50)).await;
        let cleared = super::android::clear().await;
        super::android::secure(false).await?;
        cleared?;
    }
    Storage::remove_item(DIRTY);
    Ok(())
}

pub async fn session() -> Result<Option<Session>> {
    #[cfg(target_os = "android")]
    let cookies = super::android::cookies().await?;
    #[cfg(all(not(target_os = "android"), not(test)))]
    let cookies = String::new();
    #[cfg(all(not(target_os = "android"), test))]
    let cookies = super::tests::sign_in_fixture();
    Session::from_sign_in(&cookies)
}
