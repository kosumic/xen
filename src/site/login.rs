//! Only WebView handles the first-party session. The app stores a choice of
//! starting page, never an account identifier, password, URL or cookie.
use nsh_core::storage::Storage;
use url::Url;

pub(super) type Result<T> = std::result::Result<T, &'static str>;

const KEY: &str = "web-sign-in-open";
const SITE: &str = "show-website";
const UNFINISHED: &str = "1";
pub const LOGIN: &str = "https://x.com/i/flow/login";
pub const HOME: &str = "https://x.com/home";

#[cfg(target_os = "android")]
pub(super) use super::android::page_status;
#[cfg(all(not(target_os = "android"), test))]
pub(super) use super::tests::page_status;
#[cfg(all(not(target_os = "android"), not(test)))]
pub(super) async fn page_status(_: nsh_core::NodeId) -> Option<PageStatus> {
    None
}

pub(super) struct PageStatus {
    pub progress: i32,
    pub page: Option<Page>,
    pub can_go_back: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Page {
    Home,
    Login,
    Other,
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
        _ => Page::Other,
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
    #[cfg(target_os = "android")]
    super::android::secure().await?;
    if saved() {
        return Ok(HOME);
    }
    save(UNFINISHED)?;
    #[cfg(target_os = "android")]
    super::android::clear().await?;
    Ok(LOGIN)
}

pub(super) fn remember() -> Result<()> {
    save(SITE)
}

pub(super) fn forget() -> Result<()> {
    save(UNFINISHED)
}
