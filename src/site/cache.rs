//! Plain, offline Home content. The page cannot hand the app arbitrary
//! navigation targets, markup, image data, or instructions to replay.
use super::login;
use serde::{Deserialize, Serialize};

pub(super) const MAX_AGE: u64 = 24 * 60 * 60;

#[derive(Clone, PartialEq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Media {
    Photo,
    Video,
}

#[derive(Clone, PartialEq, Hash, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Post {
    pub id: String,
    pub handle: String,
    pub name: String,
    pub text: String,
    pub media: Option<Media>,
    pub published: Option<u64>,
}

impl Post {
    /// Only a simple, local X post link may open from the cache. Compose a
    /// fresh path so no query string or redirect can survive a restart.
    pub fn target(&self) -> Option<String> {
        if !(1..=15).contains(&self.handle.len())
            || !self
                .handle
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || self.id.is_empty()
            || self.id.starts_with('0')
            || self.id.len() > 20
            || !self.id.bytes().all(|b| b.is_ascii_digit())
            || self.id.parse::<u64>().is_err()
        {
            return None;
        }
        let origin = login::HOME.strip_suffix("/home")?;
        Some(format!("{origin}/{}/status/{}", self.handle, self.id))
    }
}

#[cfg(any(target_os = "android", test))]
pub(super) mod record {
    use super::*;

    const MAX_POSTS: usize = 30;
    const MAX_BATCH: usize = 12;
    const MAX_MESSAGE: usize = 64 * 1024;
    pub const MAX_FILE: usize = 3 * 1024 * 1024;
    const PREFIX: &[u8] = b"XenHome2\0";

    // Viewport-relative edges in ten-thousandths. They refer only to the
    // bitmap Xen drew itself. No web-supplied image reaches a decoder.
    #[derive(PartialEq, Hash, Deserialize)]
    pub struct Crop([u16; 4]);

    impl Crop {
        pub fn pixels(&self, w: i32, h: i32) -> Option<(i32, i32, i32, i32)> {
            let [l, t, r, b] = self.0;
            if l >= r || t >= b || r > 10000 || b > 10000 || w <= 0 || h <= 0 {
                return None;
            }
            let edge =
                |size: i32, fraction: u16| (i64::from(size) * i64::from(fraction) / 10000) as i32;
            let x = edge(w, l);
            let y = edge(h, t);
            let width = edge(w, r) - x;
            let height = edge(h, b) - y;
            (width > 1 && height > 1).then_some((x, y, width, height))
        }
    }

    #[derive(PartialEq, Hash, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Row {
        pub post: Post,
        pub avatar: Option<Crop>,
        pub photo: Option<Crop>,
    }

    #[derive(PartialEq, Hash, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Sample {
        pub tab: u16,
        pub rows: Vec<Row>,
    }

    fn valid(post: &Post) -> bool {
        post.target().is_some()
            && post.name.chars().count() <= 100
            && !post.name.chars().any(char::is_control)
            && post.text.chars().count() <= 2000
            && !post.text.chars().any(|c| c.is_control() && c != '\n')
            && (!post.text.trim().is_empty() || post.media.is_some())
    }

    impl Sample {
        pub fn parse(message: &str) -> Option<Self> {
            if message.len() > MAX_MESSAGE {
                return None;
            }
            let sample: Self = serde_json::from_str(message).ok()?;
            if sample.rows.len() > MAX_BATCH || sample.rows.iter().any(|row| !valid(&row.post)) {
                return None;
            }
            Some(sample)
        }
    }

    #[derive(Deserialize, Serialize)]
    pub struct Entry {
        pub saved: u64,
        pub post: Post,
        pub avatar: Option<String>,
        pub photo: Option<String>,
    }

    impl Entry {
        fn fresh(&self, now: u64) -> bool {
            now.checked_sub(self.saved).is_some_and(|age| age < MAX_AGE)
        }

        // Scrolling the top of a post behind the header can leave only its
        // photo visible (or vice versa). Keep the parts seen a moment ago.
        fn fill_gaps(&mut self, old: &mut Entry) {
            if self.post.name.is_empty() {
                self.post.name = std::mem::take(&mut old.post.name);
            }
            self.post.published = self.post.published.or(old.post.published);
            if self.avatar.is_none() {
                self.avatar = old.avatar.take();
            }
            if self.post.text.is_empty() {
                self.post.text = std::mem::take(&mut old.post.text);
            } else if self.post.text != old.post.text {
                return;
            }
            if self.post.media.is_none() {
                self.post.media = old.post.media.clone();
            }
            if self.post.media == Some(Media::Photo) && self.photo.is_none() {
                self.photo = old.photo.take();
            }
        }
    }

    #[derive(Default, Deserialize, Serialize)]
    pub struct Archive {
        pub tab: u16,
        pub posts: Vec<Entry>,
    }

    impl Archive {
        /// Keep the latest viewport first in reading order. Scrolling back
        /// over a post updates that post without duplicating it.
        pub fn merge(&mut self, tab: u16, mut batch: Vec<Entry>, now: u64) {
            if self.tab != tab {
                self.posts.clear();
                self.tab = tab;
            }
            for entry in &mut batch {
                if let Some(old) = self.posts.iter_mut().find(|old| {
                    old.post.id == entry.post.id
                        && old.post.handle == entry.post.handle
                        && old.fresh(now)
                }) {
                    entry.fill_gaps(old);
                }
            }
            let mut seen = std::collections::HashSet::new();
            self.posts = batch
                .into_iter()
                .chain(self.posts.drain(..))
                .filter(|entry| entry.fresh(now))
                .filter(|entry| seen.insert(entry.post.id.clone()))
                .take(MAX_POSTS)
                .collect();
        }

        /// The leading creation time is shared with Xen's original JPEG
        /// preview. The encrypted payload distinguishes posts from images.
        pub fn encode(&mut self, now: u64) -> Option<Vec<u8>> {
            // Discard pictures beyond the budget before doing a potentially
            // large serialization. Allow room for the Keystore envelope.
            let mut remaining = MAX_FILE - 64;
            if let Some(end) = self.posts.iter().position(|entry| {
                let size = entry.avatar.as_ref().map_or(0, String::len)
                    + entry.photo.as_ref().map_or(0, String::len);
                remaining = remaining.saturating_sub(size);
                remaining == 0
            }) {
                self.posts.truncate(end);
            }
            while !self.posts.is_empty() {
                let mut bytes = now.to_be_bytes().to_vec();
                bytes.extend(PREFIX);
                serde_json::to_writer(&mut bytes, self).ok()?;
                if bytes.len() <= MAX_FILE - 64 {
                    return Some(bytes);
                }
                self.posts.pop();
            }
            None
        }

        pub fn decode(payload: &[u8], now: u64) -> Option<Self> {
            if payload.len() > MAX_FILE {
                return None;
            }
            let mut archive: Self = serde_json::from_slice(payload.strip_prefix(PREFIX)?).ok()?;
            if archive.posts.len() > MAX_POSTS {
                return None;
            }
            archive
                .posts
                .retain(|entry| entry.fresh(now) && valid(&entry.post));
            (!archive.posts.is_empty()).then_some(archive)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn entry(id: u64, saved: u64) -> Entry {
            Entry {
                saved,
                post: Post {
                    id: id.to_string(),
                    handle: "native_1".into(),
                    name: "River trail".into(),
                    text: "Time for a walk. 🌲\n明天见".into(),
                    media: Some(Media::Photo),
                    published: Some(1),
                },
                avatar: Some("avatar".into()),
                photo: Some("photo".into()),
            }
        }

        #[test]
        fn only_plain_posts_and_local_status_targets_are_accepted() {
            let make = |post: &Post| {
                serde_json::json!({
                    "tab": 1,
                    "rows": [{"post": post, "avatar": [1000,0,2000,1000], "photo": [0,2000,10000,5000]}]
                })
            };
            let mut post = entry(42, 1).post;
            let sample = Sample::parse(&make(&post).to_string()).unwrap();
            let row = &sample.rows[0];
            assert_eq!(
                row.post.target().as_deref(),
                Some("https://x.com/native_1/status/42")
            );
            assert_eq!(
                row.avatar.as_ref().unwrap().pixels(400, 800),
                Some((40, 0, 40, 80))
            );
            assert_eq!(
                row.photo.as_ref().unwrap().pixels(400, 800),
                Some((0, 160, 400, 240))
            );
            for rect in [[0, 0, 10_001, 10_000], [900, 0, 800, 100], [0, 0, 1, 1]] {
                assert!(Crop(rect).pixels(400, 800).is_none());
            }
            let mut message = make(&post);
            message["rows"][0]["post"]["url"] = "https://example.com".into();
            assert!(Sample::parse(&message.to_string()).is_none());
            assert!(Sample::parse(&"a".repeat(MAX_MESSAGE + 1)).is_none());
            for id in [
                "0",
                "01",
                "18446744073709551616",
                "10?view=full",
                "1/../../login",
            ] {
                post.id = id.into();
                assert!(Sample::parse(&make(&post).to_string()).is_none());
            }
            post.id = "5".into();
            for handle in [
                "",
                "someone@host",
                "example.org",
                "../home",
                "longer_than_15_chars",
            ] {
                post.handle = handle.into();
                assert!(Sample::parse(&make(&post).to_string()).is_none());
            }
        }

        #[test]
        fn overlapping_screens_keep_one_copy_and_previously_visible_details() {
            let mut saved = Archive::default();
            saved.merge(1, vec![entry(1, 4), entry(2, 4)], 4);
            let mut partial = entry(2, 7);
            partial.avatar = None;
            partial.post.name.clear();
            partial.post.media = None;
            partial.photo = None;
            saved.merge(1, vec![partial, entry(3, 7)], 7);
            let bytes = saved.encode(7).unwrap();
            let restored = Archive::decode(&bytes[8..], 12).unwrap();
            let posts = restored.posts;
            assert_eq!(
                posts.iter().map(|p| &*p.post.id).collect::<Vec<_>>(),
                ["2", "3", "1"]
            );
            assert_eq!(posts[0].post.name, "River trail");
            assert_eq!(posts[0].avatar.as_deref(), Some("avatar"));
            assert_eq!(posts[0].photo.as_deref(), Some("photo"));
            assert_eq!(posts[0].saved, 7);
            let mut edit = entry(2, 8);
            edit.post.text = "New text".into();
            edit.photo = None;
            saved.merge(1, vec![edit], 8);
            assert_eq!(saved.posts[0].post.text, "New text");
            assert!(saved.posts[0].photo.is_none());
            saved.merge(2, vec![entry(4, 9)], 9);
            assert_eq!(saved.posts.len(), 1);
            assert_eq!(saved.posts[0].post.id, "4");
        }

        #[test]
        fn old_posts_expire_individually_even_in_a_newer_file() {
            let mut saved = Archive::default();
            saved.merge(1, vec![entry(1, 1), entry(2, 5)], 5);
            let encoded = saved.encode(5).unwrap();
            let payload = &encoded[8..];
            let saved = Archive::decode(payload, MAX_AGE + 1).unwrap();
            assert_eq!(saved.posts.len(), 1);
            assert_eq!(saved.posts[0].post.id, "2");
            assert!(Archive::decode(payload, MAX_AGE + 5).is_none());
            assert!(Archive::decode(payload, 0).is_none());
            assert!(Archive::decode(&payload[..payload.len() - 1], 5).is_none());
            assert!(Archive::decode(b"unknown", 5).is_none());
        }

        #[test]
        fn the_cache_evicts_older_posts_to_fit_both_limits() {
            let mut saved = Archive::default();
            for id in 1..=45 {
                saved.merge(1, vec![entry(id, id)], id);
            }
            assert_eq!(saved.posts.len(), 30);
            assert_eq!(saved.posts.last().unwrap().post.id, "16");
            for row in saved.posts.iter_mut().take(4) {
                row.photo = Some("A".repeat(1024 * 1024));
            }
            let bytes = saved.encode(45).unwrap();
            assert!(bytes.len() < MAX_FILE);
            let restored = Archive::decode(&bytes[8..], 45).unwrap();
            assert_eq!(restored.posts[0].post.id, "45");
            assert_eq!(restored.posts.len(), 2);
        }
    }
}
