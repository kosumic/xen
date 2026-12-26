//! Xen's WebView only lives while the sign-in page is open. The only ordinary
//! storage entry here is a marker to recover from a killed sign-in process.
use nsh_core::storage::Storage;
use tokio::sync::Mutex;
use url::Url;

use super::Session;
use crate::http::{Error, Result};

const DIRTY: &str = "web-sign-in-open";
pub const URL: &str = "https://x.com/i/flow/login";
static TRANSITION: Mutex<()> = Mutex::const_new(());

#[cfg(target_os = "android")]
pub(crate) use super::android::progress;

#[cfg(not(target_os = "android"))]
pub(crate) async fn progress(_: nsh_core::NodeId) -> Option<i32> {
    None
}

pub fn trusted(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| {
        url.scheme() == "https"
            && url.host_str() == Some("x.com")
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
    })
}

pub async fn recover() -> Result<()> {
    if Storage::get_item(DIRTY).is_some() {
        close().await?;
    }
    Ok(())
}

pub async fn open() -> Result<()> {
    let _guard = TRANSITION.lock().await;
    Storage::set_item(DIRTY, "1").map_err(|_| Error::from("Free up some storage to sign in."))?;
    #[cfg(target_os = "android")]
    {
        super::android::secure(true).await?;
        super::android::clear().await?;
    }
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
