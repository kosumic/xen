//! The only disk record is an authenticated Home snapshot in app-private
//! cache storage. Session changes invalidate both pending reads and writes.
mod bitmap;

use super::{keystore, location, login, on_ui, web_view};
use crate::site::{
    cache::{
        MAX_AGE,
        record::{Archive, Card, Crop, Entry, MAX_FILE, Sample},
    },
    preview::{CachedCard, CachedRow, SavedFeed, SavedHome},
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
    display: [u16; 4],
}

fn display() -> [u16; 4] {
    let size = window();
    [
        size.width.0.round() as u16,
        size.height.0.round() as u16,
        (font_scale() * 100.).round() as u16,
        dark() as u16,
    ]
}

async fn capture(node: NodeId, scroll: i32, session: u64, pictures: bool) -> Option<Frame> {
    let display = display();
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
        Ok(Some(Frame {
            pixels,
            session,
            display,
        }))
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
    let still = |index| {
        let image = sample.stills.iter().find(|image| image.row == index)?;
        optional(|env| bitmap::encode_still(env, image))
    };
    let [w, h, ..] = frame.display;
    let bounds = |area: &Crop| area.pixels(w.into(), h.into());
    let mut end = 0;
    let entries = sample
        .rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| {
            let photo = still(Some(index)).or_else(|| crop(row.photo, 360));
            let card = row.card.and_then(|area| {
                let (left, top, width, height) = bounds(&area)?;
                if top < end || left > 2 || width + 3 < i32::from(w) {
                    return None;
                }
                end = top + height;
                let video = if let Some([x, vw, vh]) = row.continuation {
                    photo.as_ref()?;
                    if row.post.media != Some(crate::site::cache::Media::Video)
                        || vw < 112
                        || vh < 2
                        || x.saturating_add(vw) > w.saturating_add(1)
                        || vh > h.saturating_add(h / 2)
                    {
                        return None;
                    }
                    Some([x, height as u16, vw, vh])
                } else if let Some(rect) = row.frame {
                    // WebView draws a black surface in place of playing
                    // video. The still is layered in exactly this space.
                    photo.as_ref()?;
                    let (x, y, vw, vh) = bounds(&rect)?;
                    if x < left || y < top || x + vw > left + width || y + vh > end {
                        return None;
                    }
                    Some([(x - left) as u16, (y - top) as u16, vw as u16, vh as u16])
                } else if row.post.media == Some(crate::site::cache::Media::Video)
                    && photo.is_none()
                {
                    return None;
                } else {
                    None
                };
                Some(Card {
                    image: crop(Some(area), 1080)?,
                    height: height as u16,
                    video,
                })
            });
            Entry {
                saved: time,
                post: row.post,
                avatar: crop(row.avatar, 88),
                photo,
                card,
            }
        })
        .collect();
    let mut archive = previous.unwrap_or_default();
    if archive.display != frame.display {
        archive.sizes.clear();
        archive.typography = None;
        archive.footer = None;
        for entry in &mut archive.posts {
            entry.card = None;
        }
    }
    archive.display = frame.display;
    archive.typography = sample.typography.or(archive.typography);
    if let Some(footer) = crop(sample.footer, 1080) {
        archive.footer = Some(footer);
    }
    if !sample.labels.is_empty() {
        archive.labels = sample.labels;
        archive.sizes = sample.sizes;
    }
    if let Some(icon) = still(None).or_else(|| crop(sample.account, 80)) {
        archive.account = Some(icon);
    }
    archive.merge(sample.tab, entries, time);
    archive.encode(time)
}

async fn save(frame: Frame, sample: Sample) -> Option<()> {
    let path = path()?;
    blocking(move || {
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
            return None;
        }
        Some(())
    })
    .await
    .ok()?
}

fn restore(data: &[u8], time: u64, display: [u16; 4]) -> Option<SavedHome> {
    // Preserve the existing single-picture format on upgrade.
    if data.starts_with(&[0xff, 0xd8]) {
        return bitmap::legacy(data).map(SavedHome::Image);
    }
    let archive = Archive::decode(data, time)?;
    let posts = archive
        .posts
        .into_iter()
        .map(|entry| {
            // A saved card already contains the avatar and any static
            // photo. A video needs its separately captured still as well.
            let card = entry
                .card
                .filter(|_| archive.display == display)
                .and_then(|card| {
                    Some(CachedCard {
                        image: bitmap::thumbnail(card.image)?,
                        height: card.height,
                        video: card.video,
                    })
                });
            let photo = if card.as_ref().is_none_or(|c| c.video.is_some()) {
                entry.photo.and_then(bitmap::thumbnail)
            } else {
                None
            };
            let card = card.filter(|c| c.video.is_none() || photo.is_some());
            let avatar = if card.is_none() {
                entry.avatar.and_then(bitmap::thumbnail)
            } else {
                None
            };
            CachedRow {
                post: entry.post,
                saved: entry.saved,
                avatar,
                photo,
                card,
            }
        })
        .collect();
    Some(SavedHome::Posts(SavedFeed {
        posts,
        tab: archive.tab,
        labels: archive.labels,
        typography: archive.typography.filter(|_| archive.display == display),
        sizes: if archive.display == display {
            archive.sizes
        } else {
            Vec::new()
        },
        footer: (archive.display == display)
            .then(|| archive.footer.and_then(bitmap::thumbnail))
            .flatten(),
        account: archive.account.and_then(bitmap::thumbnail),
    }))
}

pub(crate) fn load() -> impl Future<Output = Option<SavedHome>> {
    let path = path();
    let session = current();
    let display = display();
    let task = blocking(move || {
        let path = path?;
        let _io = FILE_IO.lock().unwrap();
        if current() != session {
            return None;
        }
        let _ = fs::remove_file(path.with_extension("tmp"));
        let time = now()?;
        let saved = read(&path, time).and_then(|data| restore(&data[8..], time, display));
        if saved.is_none() && *SESSION.lock().unwrap() == session {
            let _ = fs::remove_file(path);
        }
        saved
    });
    async move {
        let saved = task.await.ok()??;
        (current() == session).then_some(saved)
    }
}

const CHECK_HOME: &str = concat!(
    "(() => { if (window.top !== window || location.href !== 'https://x.com/home') return;\n",
    include_str!("../preview.js"),
    "\nconst sample = sampleHome(__PIXELS__); if (sample) window.nsh.postMessage('xen:preview:__TICKET__:' + JSON.stringify(sample)); })();"
);

#[derive(Default)]
struct Probe {
    waiting: Option<u64>,
    result: Option<Sample>,
}

impl Probe {
    fn receive(&mut self, message: &str) {
        if let Some((ticket, json)) = message.split_once(':')
            && let Ok(ticket) = ticket.parse::<u64>()
            && self.waiting == Some(ticket)
        {
            self.waiting = None;
            self.result = Sample::parse(json);
        }
    }
}

// The first visible posts can arrive just after a one-second location poll.
// Start checking for a stable viewport then, without polling the WebView
// more often throughout the lifetime of the app.
#[derive(Clone, Copy)]
pub(crate) struct Recorder {
    owner: Owner,
    state: Stored<Option<Recording>>,
    reply: Stored<Probe>,
    started: Stored<Option<u64>>,
}

impl Recorder {
    pub(crate) fn new() -> Self {
        Self {
            owner: Owner::current(),
            state: stored(Some(Recording::default())),
            reply: stored(Probe::default()),
            started: stored(None),
        }
    }

    pub(crate) fn receive(self, message: &str) {
        self.reply.with(|probe| probe.receive(message));
    }

    pub(crate) fn first_posts(self, browser: crate::site::Browser) {
        let Some(node) = browser.view.node() else {
            return;
        };
        let session = current();
        // The first live feed may follow sign-in or appear before the
        // document finishes. Start once when Android confirms this Home.
        if browser.page.get() != Some(login::Page::Home)
            || browser.restricted.get()
            || self.started.replace(Some(session)) == Some(session)
        {
            return;
        }
        self.owner.run(|| {
            spawn(async move {
                // Let the live frame and any restored scroll position settle.
                // Both samples must still be on a fully loaded, visible Home.
                for delay in [80, 200] {
                    timer(Duration::from_millis(delay)).await;
                    if session != current()
                        || browser.view.node() != Some(node)
                        || browser.waiting.get().is_some()
                        || lifecycle() != Lifecycle::Active
                    {
                        return;
                    }
                    let Some(status) = super::page_status(node).await else {
                        return;
                    };
                    self.tick(browser, status.home_scroll).await;
                }
            })
        });
    }

    pub(crate) async fn tick(self, browser: crate::site::Browser, scroll: Option<i32>) {
        // Only one pair of probes may own the WebView reply at a time.
        let Some(mut state) = self.state.replace(None) else {
            return;
        };
        state.tick(browser, scroll, self.reply).await;
        self.state.replace(Some(state));
    }
}

#[derive(Default)]
struct Recording {
    session: u64,
    previous: Option<i32>,
    saved: Option<(i32, u64)>,
    cooldown: u8,
    ticket: u64,
}

impl Recording {
    // Verify the same posts, offsets and pictures both before and after the
    // draw. An account switch or delayed reply discards the entire sample.
    async fn sample(
        &mut self,
        browser: crate::site::Browser,
        reply: Stored<Probe>,
        pixels: bool,
    ) -> Option<Sample> {
        self.ticket = self.ticket.wrapping_add(1);
        reply.replace(Probe {
            waiting: Some(self.ticket),
            result: None,
        });
        browser.view.inject_java_script(
            CHECK_HOME
                .replace("__TICKET__", &self.ticket.to_string())
                .replace("__PIXELS__", if pixels { "true" } else { "false" }),
        );
        for _ in 0..if pixels { 8 } else { 4 } {
            timer(Duration::from_millis(25)).await;
            if reply.with(|probe| probe.waiting.is_none()) {
                break;
            }
        }
        let sample = reply.replace(Probe::default()).result?;
        (current() == self.session
            && lifecycle() == Lifecycle::Active
            && keyboard_height().0 == 0.
            && !browser.restricted.get()
            && browser.page.get() == Some(login::Page::Home)
            && login::saved())
        .then_some(sample)
    }

    async fn tick(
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
            || browser.restricted.get()
            || !login::saved()
        {
            return;
        }
        self.cooldown = 2;
        let Some(node) = browser.view.node() else {
            return;
        };
        let Some(mut sample) = self.sample(browser, reply, false).await else {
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
            || sample.footer.is_some()
            || sample.account.is_some()
            || sample
                .rows
                .iter()
                .any(|row| row.avatar.is_some() || row.photo.is_some() || row.card.is_some());
        if let Some(frame) = capture(node, y, session, pictures).await
            && let Some(mut checked) = self.sample(browser, reply, true).await
        {
            // A video can advance between samples. Compare its visible
            // bounds and post identity, never the changing frame bytes.
            let stills = std::mem::take(&mut checked.stills);
            if checked != sample {
                return;
            }
            sample.stills = stills;
            // A failed write should be retried even if the feed stays still.
            if save(frame, sample).await.is_some() {
                self.saved = Some(stamp);
                self.cooldown = 3;
            }
        }
    }
}
