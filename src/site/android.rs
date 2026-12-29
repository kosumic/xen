//! Android's app-private WebView. No form contents, external browser profiles
//! or other applications are involved.
mod keystore;
pub(super) mod preview;

use nsh::{
    jni::{
        self, JNIEnv,
        objects::{JObject, JString, JValue},
    },
    native_view, presenting_activity, with_env,
};
use nsh_core::prelude::{blocking, run_on_main_thread};

use super::login::Result;
use super::login::{self, PageStatus};

async fn on_ui<T: Send + 'static>(
    f: impl FnOnce(&mut JNIEnv<'_>) -> jni::errors::Result<T> + Send + 'static,
) -> Result<T> {
    run_on_main_thread(move || with_env(f))
        .await
        .ok()
        .and_then(std::result::Result::ok)
        .ok_or("Android couldn’t open a private sign-in. Check Android System WebView.")
}

fn manager<'a>(env: &mut JNIEnv<'a>) -> jni::errors::Result<JObject<'a>> {
    env.call_static_method(
        "android/webkit/CookieManager",
        "getInstance",
        "()Landroid/webkit/CookieManager;",
        &[],
    )?
    .l()
}

// NSH wraps the WebView in a single-child native view.
fn web_view<'a>(
    env: &mut JNIEnv<'a>,
    node: nsh_core::NodeId,
) -> jni::errors::Result<Option<JObject<'a>>> {
    let Some(host) = native_view(env, node)? else {
        return Ok(None);
    };
    if !env.is_instance_of(host.as_obj(), "android/view/ViewGroup")? {
        return Ok(None);
    }
    let page = env
        .call_method(
            host.as_obj(),
            "getChildAt",
            "(I)Landroid/view/View;",
            &[JValue::Int(0)],
        )?
        .l()?;
    if page.is_null() || !env.is_instance_of(&page, "android/webkit/WebView")? {
        return Ok(None);
    }
    Ok(Some(page))
}

fn location(env: &mut JNIEnv<'_>, page: &JObject<'_>) -> jni::errors::Result<Option<String>> {
    let url = env
        .call_method(page, "getUrl", "()Ljava/lang/String;", &[])?
        .l()?;
    if url.is_null() {
        return Ok(None);
    }
    Ok(Some(env.get_string(&JString::from(url))?.into()))
}

/// History changes within a document can skip both NSH navigation callbacks.
pub(crate) async fn page_status(node: nsh_core::NodeId) -> Option<PageStatus> {
    on_ui(move |env| {
        let Some(page) = web_view(env, node)? else {
            return Ok(None);
        };
        let progress = env.call_method(&page, "getProgress", "()I", &[])?.i()?;
        let can_go_back = env.call_method(&page, "canGoBack", "()Z", &[])?.z()?;
        let url = location(env, &page)?;
        let home_scroll = if url.as_deref() == Some(login::HOME) && progress == 100 {
            Some(env.call_method(&page, "getScrollY", "()I", &[])?.i()?)
        } else {
            None
        };
        Ok(Some(PageStatus {
            progress,
            page: url.as_deref().and_then(login::page),
            can_go_back,
            home_scroll,
        }))
    })
    .await
    .ok()
    .flatten()
}

pub(super) async fn secure(enabled: bool) -> Result<()> {
    on_ui(move |env| {
        let activity = presenting_activity(env)?.ok_or(jni::errors::Error::NullPtr("activity"))?;
        let window = env
            .call_method(
                activity.as_obj(),
                "getWindow",
                "()Landroid/view/Window;",
                &[],
            )?
            .l()?;
        // FLAG_SECURE belongs to the activity and survives WebView navigation.
        const FLAG_SECURE: i32 = 0x2000;
        let method = if enabled { "addFlags" } else { "clearFlags" };
        env.call_method(window, method, "(I)V", &[JValue::Int(FLAG_SECURE)])?;
        Ok(())
    })
    .await
    .map_err(|_| "Android couldn’t update screenshot protection. Try again.")
}

/// Finishing the activity destroys its WebView even if the process survives.
/// Move only Xen's own root task. Android can still reclaim it normally.
pub(super) async fn leave_home() -> Result<()> {
    on_ui(|env| {
        let activity = presenting_activity(env)?.ok_or(jni::errors::Error::NullPtr("activity"))?;
        let moved = env
            .call_method(
                activity.as_obj(),
                "moveTaskToBack",
                "(Z)Z",
                &[JValue::Bool(jni::sys::JNI_FALSE)],
            )?
            .z()?;
        if !moved {
            // If another app owns the task, return to its previous activity.
            env.call_method(activity.as_obj(), "finish", "()V", &[])?;
        }
        Ok(())
    })
    .await
    .map_err(|_| "Couldn’t leave Home. Try again.")
}

/// Android may perform disk I/O while persisting first-party cookies.
pub(super) async fn flush() -> Result<()> {
    blocking(|| {
        with_env(|env| {
            let jar = manager(env)?;
            env.call_method(&jar, "flush", "()V", &[])?;
            Ok(())
        })
    })
    .await
    .ok()
    .and_then(std::result::Result::ok)
    .ok_or("Android couldn’t finish saving changes to the website session.")
}

pub(super) async fn clear() -> Result<()> {
    on_ui(|env| {
        let jar = manager(env)?;
        env.call_method(
            &jar,
            "removeAllCookies",
            "(Landroid/webkit/ValueCallback;)V",
            &[JValue::Object(&JObject::null())],
        )?;
        let storage = env
            .call_static_method(
                "android/webkit/WebStorage",
                "getInstance",
                "()Landroid/webkit/WebStorage;",
                &[],
            )?
            .l()?;
        env.call_method(storage, "deleteAllData", "()V", &[])?;
        Ok(())
    })
    .await?;
    // Removal is asynchronous. Never let a new sign-in reuse an old account.
    for _ in 0..30 {
        if !on_ui(|env| {
            let jar = manager(env)?;
            env.call_method(&jar, "hasCookies", "()Z", &[])?.z()
        })
        .await?
        {
            // Persist the empty cookie jar before opening the sign-in page.
            return flush().await;
        }
        nsh_core::prelude::timer(std::time::Duration::from_millis(50)).await;
    }
    Err("Android couldn’t clear the sign-in window. Close Xen and try again.")
}
