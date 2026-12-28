//! A single, disposable Home image. Only the WebView draw runs on the UI
//! thread. The live page never waits on the codec, Keystore or filesystem.
use super::{keystore, location, login, on_ui, web_view};
use nsh::{
    jni::{
        JNIEnv,
        errors::Result,
        objects::{GlobalRef, JByteArray, JObject, JValue},
    },
    with_env,
};
use nsh_core::{NodeId, cache_dir, element::ImageSrc, platform::Lifecycle, prelude::*};
use std::{
    fs,
    path::PathBuf,
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const MAX_FILE: u64 = 3 * 1024 * 1024;
const MAX_PIXELS: i32 = 1_800_000;
const MAX_AGE: u64 = 24 * 60 * 60;
// Invalidate even an image that's already being encoded when sign-out starts.
static SESSION: Mutex<u64> = Mutex::new(0);

fn path() -> Option<PathBuf> {
    Some(cache_dir()?.join("home-v1.bin"))
}

pub(crate) fn clear() {
    let mut session = SESSION.lock().unwrap();
    *session = session.wrapping_add(1);
    if let Some(path) = path() {
        let _ = fs::remove_file(path.with_extension("tmp"));
        let _ = fs::remove_file(path);
    }
}

fn now() -> Option<u64> {
    Some(SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs())
}

// A missing key or an unreadable image is a cache miss. Never send Java
// exceptions from the optional preview through the app's error UI or log.
fn optional<T>(work: impl FnOnce(&mut JNIEnv<'_>) -> Result<Option<T>>) -> Option<T> {
    with_env(|env| {
        let result = work(env);
        if env.exception_check()? {
            env.exception_clear()?;
            return Ok(None);
        }
        result
    })
    .ok()
    .flatten()
}

struct Frame {
    bitmap: GlobalRef,
    session: u64,
}

async fn capture(node: NodeId, scroll: i32) -> Option<Frame> {
    let session = *SESSION.lock().unwrap();
    on_ui(move |env| {
        let Some(page) = web_view(env, node)? else {
            return Ok(None);
        };
        // The document's signal alone must never authorize capturing a view.
        if location(env, &page)?.as_deref() != Some(login::HOME)
            || env.call_method(&page, "getProgress", "()I", &[])?.i()? != 100
            || env.call_method(&page, "getScrollY", "()I", &[])?.i()? != scroll
            || !env.call_method(&page, "hasWindowFocus", "()Z", &[])?.z()?
            || !env.call_method(&page, "isShown", "()Z", &[])?.z()?
        {
            return Ok(None);
        }
        let w = env.call_method(&page, "getWidth", "()I", &[])?.i()?;
        let h = env.call_method(&page, "getHeight", "()I", &[])?.i()?;
        if w < 1 || h < 1 {
            return Ok(None);
        }
        let scale = (MAX_PIXELS as f64 / w as f64 / h as f64).sqrt().min(1.);
        let width = (w as f64 * scale) as i32;
        let height = (h as f64 * scale) as i32;
        let config = env
            .get_static_field(
                "android/graphics/Bitmap$Config",
                "ARGB_8888",
                "Landroid/graphics/Bitmap$Config;",
            )?
            .l()?;
        let bitmap = env
            .call_static_method(
                "android/graphics/Bitmap",
                "createBitmap",
                "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
                &[
                    JValue::Int(width),
                    JValue::Int(height),
                    JValue::Object(&config),
                ],
            )?
            .l()?;
        let canvas = env.new_object(
            "android/graphics/Canvas",
            "(Landroid/graphics/Bitmap;)V",
            &[JValue::Object(&bitmap)],
        )?;
        env.call_method(
            &canvas,
            "scale",
            "(FF)V",
            &[JValue::Float(scale as f32), JValue::Float(scale as f32)],
        )?;
        // View.draw itself doesn't translate the canvas for a scrolled child.
        env.call_method(
            &canvas,
            "translate",
            "(FF)V",
            &[JValue::Float(0.), JValue::Float(-(scroll as f32))],
        )?;
        env.call_method(
            &page,
            "draw",
            "(Landroid/graphics/Canvas;)V",
            &[JValue::Object(&canvas)],
        )?;
        Ok(Some(Frame {
            bitmap: env.new_global_ref(bitmap)?,
            session,
        }))
    })
    .await
    .ok()
    .flatten()
}

fn encode(env: &mut JNIEnv<'_>, bitmap: &JObject<'_>, time: u64) -> Result<Option<Vec<u8>>> {
    let format = env
        .get_static_field(
            "android/graphics/Bitmap$CompressFormat",
            "JPEG",
            "Landroid/graphics/Bitmap$CompressFormat;",
        )?
        .l()?;
    let output = env.new_object("java/io/ByteArrayOutputStream", "()V", &[])?;
    let success = env
        .call_method(
            bitmap,
            "compress",
            "(Landroid/graphics/Bitmap$CompressFormat;ILjava/io/OutputStream;)Z",
            &[
                JValue::Object(&format),
                JValue::Int(88),
                JValue::Object(&output),
            ],
        )?
        .z()?;
    env.call_method(bitmap, "recycle", "()V", &[])?;
    if !success {
        return Ok(None);
    }
    let bytes = env.call_method(output, "toByteArray", "()[B", &[])?.l()?;
    let mut content = time.to_be_bytes().to_vec();
    content.extend(env.convert_byte_array(JByteArray::from(bytes))?);
    keystore::seal(env, &content)
}

async fn save(frame: Frame) {
    let Some(path) = path() else { return };
    let _ = blocking(move || {
        let time = now()?;
        let encrypted = optional(|env| encode(env, frame.bitmap.as_obj(), time))?;
        if encrypted.len() as u64 > MAX_FILE {
            return None;
        }
        fs::create_dir_all(path.parent()?).ok()?;
        let session = SESSION.lock().unwrap();
        if *session == frame.session {
            let tmp = path.with_extension("tmp");
            if fs::write(&tmp, encrypted)
                .and_then(|_| fs::rename(&tmp, path))
                .is_err()
            {
                let _ = fs::remove_file(tmp);
            }
        }
        Some(())
    })
    .await;
}

#[derive(Default)]
pub(crate) struct Recorder {
    session: u64,
    previous: Option<i32>,
    saved: Option<i32>,
    cooldown: u8,
    ticket: u64,
}

impl Recorder {
    // Check before and after the actual draw. Late or missing replies,
    // keyboard activity and any navigation discard the frame.
    async fn eligible(&mut self, browser: crate::site::Browser, reply: Stored<u64>) -> bool {
        self.ticket += 1;
        reply.replace(0);
        browser.view.inject_java_script(
            include_str!("../preview.js").replace("__TICKET__", &self.ticket.to_string()),
        );
        for _ in 0..4 {
            timer(Duration::from_millis(25)).await;
            if reply.get() == self.ticket {
                break;
            }
        }
        reply.get() == self.ticket
            && lifecycle() == Lifecycle::Active
            && keyboard_height().0 == 0.
            && !browser.protected.get()
            && browser.page.get() == Some(login::Page::Home)
            && login::saved()
    }

    pub(crate) async fn tick(
        &mut self,
        browser: crate::site::Browser,
        scroll: Option<i32>,
        reply: Stored<u64>,
    ) {
        // A new account can start at exactly the same Home scroll offset.
        let session = *SESSION.lock().unwrap();
        if self.session != session {
            self.session = session;
            self.previous = None;
            self.saved = None;
            self.cooldown = 0;
        }
        self.cooldown = self.cooldown.saturating_sub(1);
        let Some(y) = scroll else {
            self.previous = None;
            self.saved = None;
            return;
        };
        if self.previous.replace(y) != Some(y)
            || self.cooldown != 0
            || self.saved == Some(y)
            || keyboard_height().0 != 0.
            || browser.protected.get()
            || !login::saved()
        {
            return;
        }
        self.cooldown = 4;
        if let Some(node) = browser.view.node()
            && self.eligible(browser, reply).await
            && let Some(frame) = capture(node, y).await
            && self.eligible(browser, reply).await
        {
            self.saved = Some(y);
            self.cooldown = 10;
            // Keep checking for in-page sign-out and verification redirects
            // even when the device takes a long time to encode or encrypt.
            spawn(save(frame));
        }
    }
}

fn decode(env: &mut JNIEnv<'_>, encoded: &[u8]) -> Result<Option<ImageSrc>> {
    let bytes = env.byte_array_from_slice(encoded)?;
    let bitmap = env
        .call_static_method(
            "android/graphics/BitmapFactory",
            "decodeByteArray",
            "([BII)Landroid/graphics/Bitmap;",
            &[
                JValue::Object(&bytes),
                JValue::Int(0),
                JValue::Int(encoded.len() as i32),
            ],
        )?
        .l()?;
    if bitmap.is_null() {
        return Ok(None);
    }
    let w = env.call_method(&bitmap, "getWidth", "()I", &[])?.i()?;
    let h = env.call_method(&bitmap, "getHeight", "()I", &[])?.i()?;
    let Some(len) = w.checked_mul(h).filter(|n| (1..=MAX_PIXELS).contains(n)) else {
        return Ok(None);
    };
    let pixels = env.new_int_array(len)?;
    env.call_method(
        &bitmap,
        "getPixels",
        "([IIIIIII)V",
        &[
            JValue::Object(&pixels),
            JValue::Int(0),
            JValue::Int(w),
            JValue::Int(0),
            JValue::Int(0),
            JValue::Int(w),
            JValue::Int(h),
        ],
    )?;
    env.call_method(bitmap, "recycle", "()V", &[])?;
    let mut colors = vec![0; len as usize];
    env.get_int_array_region(&pixels, 0, &mut colors)?;
    let rgba: Vec<u8> = colors
        .into_iter()
        .flat_map(|color| color.rotate_left(8).to_be_bytes())
        .collect();
    Ok(Some(ImageSrc::rgba(w as u32, h as u32, rgba)))
}

pub(crate) async fn load() -> Option<ImageSrc> {
    let path = path()?;
    let session = *SESSION.lock().unwrap();
    let result = blocking(move || {
        let _ = fs::remove_file(path.with_extension("tmp"));
        let read = || {
            if fs::metadata(&path).ok()?.len() > MAX_FILE {
                return None;
            }
            let record = fs::read(&path).ok()?;
            let data = optional(|env| keystore::open(env, &record))?;
            let timestamp = u64::from_be_bytes(data.get(..8)?.try_into().ok()?);
            if now()?.checked_sub(timestamp)? > MAX_AGE {
                return None;
            }
            optional(|env| decode(env, &data[8..]))
        };
        let image = read();
        if image.is_none() && *SESSION.lock().unwrap() == session {
            let _ = fs::remove_file(path);
        }
        image
    })
    .await
    .ok()?;
    (*SESSION.lock().unwrap() == session)
        .then_some(result)
        .flatten()
}
