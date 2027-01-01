//! Only WebView handles the first-party session. The start-page preference
//! contains no account identifier, password, URL or cookie.
use nsh_core::storage::Storage;
use url::Url;

pub(super) type Result<T> = std::result::Result<T, &'static str>;

const KEY: &str = "web-sign-in-open";
const SITE: &str = "show-website";
const UNFINISHED: &str = "1";
const CLEAR_ALL: &str = "clear-all-accounts";
pub const LOGIN: &str = "https://x.com/i/flow/login";
pub const HOME: &str = "https://x.com/home";

#[cfg(target_os = "android")]
pub(super) use super::android::{leave_home, page_status};
#[cfg(all(not(target_os = "android"), test))]
pub(super) use super::tests::{leave_home, page_status};
#[cfg(all(not(target_os = "android"), not(test)))]
pub(super) async fn page_status(_: nsh_core::NodeId) -> Option<PageStatus> {
    None
}
#[cfg(all(not(target_os = "android"), not(test)))]
pub(super) async fn leave_home() -> Result<()> {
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
    Post,
    Profile,
    Login,
    Accounts,
    Sensitive,
    Other,
}

pub(super) fn valid_handle(name: &str) -> bool {
    (1..=15).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub(super) fn valid_post_id(id: &str) -> bool {
    !id.starts_with('0')
        && id.len() <= 20
        && id.bytes().all(|b| b.is_ascii_digit())
        && id.parse::<u64>().is_ok()
}

impl Page {
    pub fn sensitive(self) -> bool {
        matches!(self, Self::Login | Self::Accounts | Self::Sensitive)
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
        "/account/switch" | "/i/jf/onboarding/web" => Page::Accounts,
        path if path.starts_with("/i/jf/onboarding/web/") => Page::Accounts,
        path => {
            // Verification and settings can open while signed in. Keep them
            // out of the cache without clearing the start-page preference.
            let path = path.trim_start_matches('/').to_ascii_lowercase();
            let mut parts = path.split('/');
            match (parts.next()?, parts.next()) {
                ("login" | "logout" | "signup" | "account" | "settings" | "oauth", _)
                | ("i", Some("flow" | "oauth2" | "authorize")) => Page::Sensitive,
                _ if path.split_once("/status/").is_some_and(|(name, id)| {
                    (name == "i/web" || valid_handle(name)) && valid_post_id(id)
                }) =>
                {
                    Page::Post
                }
                // A profile URL can arrive before the site's Back button,
                // banner or tabs. Only the page can confirm its layout.
                (name, None | Some("with_replies" | "highlights" | "media" | "articles"))
                    if parts.next().is_none()
                        && valid_handle(name)
                        && !matches!(
                            name,
                            "i" | "home"
                                | "explore"
                                | "search"
                                | "notifications"
                                | "messages"
                                | "compose"
                                | "jobs"
                                | "tos"
                                | "privacy"
                        ) =>
                {
                    Page::Profile
                }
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

pub(super) async fn prepare_sign_in() -> Result<()> {
    // X can open the login form while other accounts are still signed in.
    // Only an explicit local reset may erase the shared website session.
    // Keep the reset pending across a failed clear or a process restart.
    #[cfg(target_os = "android")]
    if Storage::get_item(KEY).as_deref() == Some(CLEAR_ALL) {
        super::android::clear().await?;
    }
    forget()
}

pub(super) fn request_clear() -> Result<()> {
    #[cfg(target_os = "android")]
    super::android::preview::clear();
    save(CLEAR_ALL)
}

pub(super) fn remember() -> Result<()> {
    save(SITE)
}

pub(super) fn forget() -> Result<()> {
    #[cfg(target_os = "android")]
    super::android::preview::clear();
    save(UNFINISHED)
}
