//! The only disk record is an authenticated Home snapshot in app-private
//! cache storage. Session changes invalidate both pending reads and writes.
mod bitmap;

use super::{keystore, location, login, on_ui, web_view};
use crate::site::{
    cache::{
        MAX_AGE,
        record::{Archive, Crop, Entry, MAX_FILE, Sample},
    },
    preview::{CachedRow, SavedHome},
};
use nsh::{
    jni::{JNIEnv, errors::Result},
    with_env,
};
use nsh_core::{NodeId, cache_dir, platform::Lifecycle, prelude::*};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

static SESSION: Mutex<u64> = Mutex::new(0);
// Serialize background read/merge/write work without blocking account
// invalidation or a foreground WebView on image or Keystore work.
static FILE_IO: Mutex<()> = Mutex::new(());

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

fn current() -> u64 {
    *SESSION.lock().unwrap()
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
    pixels: Option<bitmap::Bitmap>,
    session: u64,
}

async fn capture(node: NodeId, scroll: i32, session: u64, pictures: bool) -> Option<Frame> {
    on_ui(move |env| {
        let Some(page) = web_view(env, node)? else {
            return Ok(None);
        };
        if current() != session
            || location(env, &page)?.as_deref() != Some(login::HOME)
            || env.call_method(&page, "getProgress", "()I", &[])?.i()? != 100
            || env.call_method(&page, "getScrollY", "()I", &[])?.i()? != scroll
            || !env.call_method(&page, "hasWindowFocus", "()Z", &[])?.z()?
            || !env.call_method(&page, "isShown", "()Z", &[])?.z()?
        {
            return Ok(None);
        }
        let pixels = if pictures {
            bitmap::draw(env, &page, scroll)?
        } else {
            None
        };
        Ok(Some(Frame { pixels, session }))
    })
    .await
    .ok()
    .flatten()
}

fn read(path: &Path, time: u64) -> Option<Vec<u8>> {
    if fs::metadata(path).ok()?.len() > MAX_FILE as u64 {
        return None;
    }
    let encrypted = fs::read(path).ok()?;
    let data = optional(|env| keystore::open(env, &encrypted))?;
    let timestamp = u64::from_be_bytes(data.get(..8)?.try_into().ok()?);
    (time.checked_sub(timestamp)? < MAX_AGE).then_some(data)
}

fn encode(frame: &Frame, sample: Sample, time: u64, previous: Option<Archive>) -> Option<Vec<u8>> {
    if sample.rows.is_empty() {
        // A partially mounted feed mustn't replace usable posts with a picture.
        if previous.is_some_and(|previous| previous.tab == sample.tab) {
            return None;
        }
        let mut bytes = time.to_be_bytes().to_vec();
        let pixels = frame.pixels.as_ref()?;
        bytes.extend(optional(|env| pixels.full(env))?);
        return Some(bytes);
    }
    let crop = |rect: Option<Crop>, edge| {
        let pixels = frame.pixels.as_ref()?;
        let rect = rect?;
        optional(|env| pixels.thumbnail(env, &rect, edge))
    };
    let entries = sample
        .rows
        .into_iter()
        .map(|row| Entry {
            saved: time,
            post: row.post,
            avatar: crop(row.avatar, 88),
            photo: crop(row.photo, 360),
        })
        .collect();
    let mut archive = previous.unwrap_or_default();
    archive.merge(sample.tab, entries, time);
    archive.encode(time)
}

async fn save(frame: Frame, sample: Sample) {
    let Some(path) = path() else { return };
    let _ = blocking(move || {
        let _io = FILE_IO.lock().unwrap();
        if current() != frame.session {
            return None;
        }
        let time = now()?;
        let previous = read(&path, time).and_then(|data| Archive::decode(&data[8..], time));
        let bytes = encode(&frame, sample, time, previous);
        if let Some(bitmap) = frame.pixels {
            optional(|env| {
                bitmap.recycle(env)?;
                Ok(Some(()))
            });
        }
        let bytes = bytes?;
        if bytes.len() > MAX_FILE - 64 {
            return None;
        }
        let encrypted = optional(|env| keystore::seal(env, &bytes))?;
        if encrypted.len() > MAX_FILE {
            return None;
        }
        fs::create_dir_all(path.parent()?).ok()?;
        let tmp = path.with_extension("tmp");
        if fs::write(&tmp, encrypted).is_err() {
            let _ = fs::remove_file(&tmp);
            return None;
        }
        let session = SESSION.lock().unwrap();
        if *session != frame.session || fs::rename(&tmp, &path).is_err() {
            let _ = fs::remove_file(&tmp);
        }
        Some(())
    })
    .await;
}

fn restore(data: &[u8], time: u64) -> Option<SavedHome> {
    // Preserve the existing single-picture format on upgrade.
    if data.starts_with(&[0xff, 0xd8]) {
        return optional(|env| bitmap::decode(env, data)).map(SavedHome::Image);
    }
    let archive = Archive::decode(data, time)?;
    let posts = archive
        .posts
        .into_iter()
        .map(|entry| CachedRow {
            post: entry.post,
            saved: entry.saved,
            avatar: optional(|env| bitmap::thumbnail(env, entry.avatar)),
            photo: optional(|env| bitmap::thumbnail(env, entry.photo)),
        })
        .collect();
    Some(SavedHome::Posts(posts))
}

pub(crate) async fn load() -> Option<SavedHome> {
    let path = path()?;
    let session = current();
    let result = blocking(move || {
        let _io = FILE_IO.lock().unwrap();
        if current() != session {
            return None;
        }
        let _ = fs::remove_file(path.with_extension("tmp"));
        let time = now()?;
        let saved = read(&path, time).and_then(|data| restore(&data[8..], time));
        if saved.is_none() && *SESSION.lock().unwrap() == session {
            let _ = fs::remove_file(path);
        }
        saved
    })
    .await
    .ok()?;
    (current() == session).then_some(result).flatten()
}

const CHECK_HOME: &str = concat!(
    "(() => { if (window.top !== window || location.href !== 'https://x.com/home') return;\n",
    include_str!("../preview.js"),
    "\nconst sample = sampleHome(); if (sample) window.nsh.postMessage('xen:preview:__TICKET__:' + JSON.stringify(sample)); })();"
);

#[derive(Default)]
pub(crate) struct Probe {
    waiting: Option<u64>,
    result: Option<Sample>,
}

impl Probe {
    pub fn receive(&mut self, message: &str) {
        if let Some((ticket, json)) = message.split_once(':')
            && let Ok(ticket) = ticket.parse::<u64>()
            && self.waiting == Some(ticket)
        {
            self.waiting = None;
            self.result = Sample::parse(json);
        }
    }
}

#[derive(Default)]
pub(crate) struct Recorder {
    session: u64,
    previous: Option<i32>,
    saved: Option<(i32, u64)>,
    cooldown: u8,
    ticket: u64,
}

impl Recorder {
    // Verify the same posts, offsets and pictures both before and after the
    // draw. An account switch or delayed reply discards the entire sample.
    async fn sample(
        &mut self,
        browser: crate::site::Browser,
        reply: Stored<Probe>,
    ) -> Option<Sample> {
        self.ticket = self.ticket.wrapping_add(1);
        reply.replace(Probe {
            waiting: Some(self.ticket),
            result: None,
        });
        browser
            .view
            .inject_java_script(CHECK_HOME.replace("__TICKET__", &self.ticket.to_string()));
        for _ in 0..4 {
            timer(Duration::from_millis(25)).await;
            if reply.with(|probe| probe.waiting.is_none()) {
                break;
            }
        }
        let sample = reply.replace(Probe::default()).result?;
        (current() == self.session
            && lifecycle() == Lifecycle::Active
            && keyboard_height().0 == 0.
            && !browser.protected.get()
            && browser.page.get() == Some(login::Page::Home)
            && login::saved())
        .then_some(sample)
    }

    pub(crate) async fn tick(
        &mut self,
        browser: crate::site::Browser,
        scroll: Option<i32>,
        reply: Stored<Probe>,
    ) {
        let session = current();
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
        if self.previous.replace(y) != Some(y) {
            self.cooldown = self.cooldown.min(2);
            return;
        }
        if self.cooldown != 0
            || keyboard_height().0 != 0.
            || browser.protected.get()
            || !login::saved()
        {
            return;
        }
        self.cooldown = 2;
        let Some(node) = browser.view.node() else {
            return;
        };
        let Some(sample) = self.sample(browser, reply).await else {
            return;
        };
        // Also notice tab changes and nested scrolling at an unchanged
        // WebView offset. Don't draw or write identical posts repeatedly.
        // A change detector avoids retaining the post text in this task.
        let mut hasher = DefaultHasher::new();
        sample.hash(&mut hasher);
        let stamp = (y, hasher.finish());
        if self.saved == Some(stamp) {
            self.cooldown = 4;
            return;
        }
        let pictures = sample.rows.is_empty()
            || sample
                .rows
                .iter()
                .any(|row| row.avatar.is_some() || row.photo.is_some());
        if let Some(frame) = capture(node, y, session, pictures).await
            && self.sample(browser, reply).await.as_ref() == Some(&sample)
        {
            self.saved = Some(stamp);
            self.cooldown = 3;
            spawn(save(frame, sample));
        }
    }
}
