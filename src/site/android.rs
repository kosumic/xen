//! Only Xen's own sign-in surface uses WebView. Never read form contents or
//! execute scripts in the page. No browser profiles or other apps are involved.
use nsh::{
    jni::{
        self, JNIEnv,
        objects::{JObject, JString, JValue},
    },
    native_view, presenting_activity, with_env,
};
use nsh_core::prelude::{blocking, run_on_main_thread};
use zeroize::Zeroizing;

use crate::http::{Error, Result};

async fn on_ui<T: Send + 'static>(
    f: impl FnOnce(&mut JNIEnv<'_>) -> jni::errors::Result<T> + Send + 'static,
) -> Result<T> {
    run_on_main_thread(move || with_env(f))
        .await
        .ok()
        .and_then(std::result::Result::ok)
        .ok_or_else(|| {
            Error::from("Android couldn’t open a private sign-in. Check Android System WebView.")
        })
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

/// Android's estimate for the current document, never a sign-in signal.
/// NSH wraps the WebView in a single-child native view. If the wrapper is
/// unavailable, fall back to the regular loading message.
pub(crate) async fn progress(node: nsh_core::NodeId) -> Option<i32> {
    on_ui(move |env| {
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
        Ok(Some(env.call_method(page, "getProgress", "()I", &[])?.i()?))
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
        // FLAG_SECURE keeps sign-in out of screenshots and the recent-apps preview.
        env.call_method(
            window,
            if enabled { "addFlags" } else { "clearFlags" },
            "(I)V",
            &[JValue::Int(0x2000)],
        )?;
        Ok(())
    })
    .await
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
            // Persist the empty cookie jar before the recovery marker is
            // removed. CookieManager.flush() may block on disk I/O.
            return blocking(|| {
                with_env(|env| {
                    let jar = manager(env)?;
                    env.call_method(&jar, "flush", "()V", &[])?;
                    Ok(())
                })
            })
            .await
            .ok()
            .and_then(std::result::Result::ok)
            .ok_or_else(|| Error::from("Android couldn’t finish clearing sign-in data."));
        }
        nsh_core::prelude::timer(std::time::Duration::from_millis(50)).await;
    }
    Err("Android couldn’t clear the sign-in window. Close Xen and try again.".into())
}

pub(super) async fn cookies() -> Result<Zeroizing<String>> {
    on_ui(|env| {
        let jar = manager(env)?;
        let origin = env.new_string("https://x.com/")?;
        let value = env
            .call_method(
                jar,
                "getCookie",
                "(Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&origin)],
            )?
            .l()?;
        if value.is_null() {
            return Ok(Zeroizing::new(String::new()));
        }
        let value = JString::from(value);
        Ok(Zeroizing::new(env.get_string(&value)?.into()))
    })
    .await
}
