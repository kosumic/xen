//! Only WebView handles the first-party session. The start-page preference
//! contains no account identifier, password, URL or cookie.
use nsh_core::storage::Storage;
use url::Url;

pub(super) type Result<T> = std::result::Result<T, &'static str>;

const KEY: &str = "web-sign-in-open";
const SITE: &str = "show-website";
const UNFINISHED: &str = "1";
pub const LOGIN: &str = "https://x.com/i/flow/login";
pub const HOME: &str = "https://x.com/home";

#[cfg(target_os = "android")]
pub(super) use super::android::{page_status, secure};
#[cfg(all(not(target_os = "android"), test))]
pub(super) use super::tests::{page_status, secure};
#[cfg(all(not(target_os = "android"), not(test)))]
pub(super) async fn page_status(_: nsh_core::NodeId) -> Option<PageStatus> {
    None
}
#[cfg(all(not(target_os = "android"), not(test)))]
pub(super) async fn secure(_: bool) -> Result<()> {
    Ok(())
}

pub(super) struct PageStatus {
    pub progress: i32,
    pub page: Option<Page>,
    pub can_go_back: bool,
    #[cfg(target_os = "android")]
    pub home_scroll: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Page {
    Home,
    Login,
    Sensitive,
    Other,
}

impl Page {
    pub fn protected(self) -> bool {
        matches!(self, Self::Login | Self::Sensitive)
    }
}

pub(super) fn page(url: &str) -> Option<Page> {
    let url = Url::parse(url).ok().filter(|url| {
        url.scheme() == "https"
            && url.host_str() == Some("x.com")
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
    })?;
    Some(match url.path().trim_end_matches('/') {
        "/home" => Page::Home,
        "/login" | "/i/flow/login" => Page::Login,
        path => {
            // Verification and settings can open while signed in. Protect
            // those paths without clearing the start-page preference.
            let path = path.trim_start_matches('/').to_ascii_lowercase();
            let mut parts = path.split('/');
            match (parts.next()?, parts.next()) {
                ("login" | "logout" | "signup" | "account" | "settings" | "oauth", _)
                | ("i", Some("flow" | "oauth2" | "authorize")) => Page::Sensitive,
                _ => Page::Other,
            }
        }
    })
}

fn save(value: &str) -> Result<()> {
    Storage::set_item(KEY, value).map_err(|_| "Free up some storage to save the website session.")
}

pub(super) fn saved() -> bool {
    // Retain the same WebView cookie jar across upgrades, including the old
    // reader mode. Every signed-in launch now opens the website.
    matches!(
        Storage::get_item(KEY).as_deref(),
        Some(SITE | "render-home" | "resume-home" | "resume-site" | "website-only")
    )
}

pub(super) async fn open() -> Result<&'static str> {
    // A saved session can redirect to sign-in before Home appears.
    secure(true).await?;
    if saved() {
        return Ok(HOME);
    }
    forget()?;
    #[cfg(target_os = "android")]
    super::android::clear().await?;
    Ok(LOGIN)
}

pub(super) fn remember() -> Result<()> {
    save(SITE)
}

pub(super) fn forget() -> Result<()> {
    #[cfg(target_os = "android")]
    super::android::preview::clear();
    save(UNFINISHED)
}
