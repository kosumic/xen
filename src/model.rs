//! The feed model is shared by the authenticated and local timelines.
use std::{collections::HashSet, rc::Rc, sync::LazyLock};

use chrono::DateTime;
use regex::Regex;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

pub fn now() -> i64 {
    nsh_core::time::unix_ms() as i64
}

pub fn timestamp(value: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|t| t.timestamp_millis())
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct User {
    pub id: String,
    pub name: String,
    pub username: String,
    pub verified: bool,
    pub profile_image_url: String,
    pub profile_banner_url: String,
    pub description: String,
    pub public_metrics: Metrics,
    pub connection_status: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Metrics {
    pub followers_count: u64,
    pub following_count: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Relationship {
    #[default]
    Follow,
    Following,
    Pending,
}

impl User {
    pub fn relationship(&self) -> Relationship {
        if self
            .connection_status
            .iter()
            .any(|s| s == "follow_request_sent")
        {
            Relationship::Pending
        } else if self.connection_status.iter().any(|s| s == "following") {
            Relationship::Following
        } else {
            Relationship::Follow
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Media {
    // Local photographs can be several MB. Share them between the draft, timeline and viewer.
    pub url: Rc<str>,
    pub alt: String,
    pub ratio: Option<f32>,
    pub video: Option<String>,
    pub looping: bool,
    pub duration_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Post {
    pub id: String,
    pub author: User,
    pub text: String,
    pub created: i64,
    pub media: Vec<Media>,
    pub repost_by: Option<User>,
    pub reply_to: Option<String>,
    pub quote: Option<Rc<Post>>,
    pub replies: u64,
    pub reposts: u64,
    pub likes: u64,
    pub views: u64,
    pub saved: bool,
    pub liked: bool,
    pub reposted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Like,
    Repost,
    Bookmark,
}

impl Post {
    pub fn url(&self) -> String {
        format!("https://x.com/{}/status/{}", self.author.username, self.id)
    }

    pub fn active(&self, action: Action) -> bool {
        match action {
            Action::Like => self.liked,
            Action::Repost => self.reposted,
            Action::Bookmark => self.saved,
        }
    }

    pub fn apply(&mut self, action: Action, enabled: bool) {
        if self.active(action) == enabled {
            return;
        }
        let delta = if enabled { 1 } else { -1 };
        match action {
            Action::Like => {
                self.liked = enabled;
                self.likes = self.likes.saturating_add_signed(delta);
            }
            Action::Repost => {
                self.reposted = enabled;
                self.reposts = self.reposts.saturating_add_signed(delta);
            }
            Action::Bookmark => self.saved = enabled,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Conversation {
    pub id: String,
    pub name: String,
    pub person: Option<User>,
    pub updated: Option<i64>,
    pub unread: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub enum SearchMode {
    #[default]
    Top,
    Latest,
    People,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ProfileTab {
    #[default]
    Posts,
    Replies,
    Media,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Feed {
    #[default]
    Home,
    // Cache the website's personalized feed separately from Following.
    ForYou,
    Search(String, SearchMode),
    Bookmarks,
    Mentions,
    Profile(String),
    Replies(String),
    Inbox,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Page {
    pub posts: Vec<Rc<Post>>,
    pub people: Vec<User>,
    pub conversations: Vec<Conversation>,
    pub next: Option<String>,
}

impl Page {
    pub fn extend(&mut self, other: Self) {
        self.posts.extend(other.posts);
        self.people.extend(other.people);
        self.conversations.extend(other.conversations);
        self.next = other.next;
        let mut ids = HashSet::new();
        self.posts.retain(|post| ids.insert(post.id.clone()));
        ids.clear();
        self.people.retain(|user| ids.insert(user.id.clone()));
        ids.clear();
        self.conversations
            .retain(|chat| ids.insert(chat.id.clone()));
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filters {
    pub words: String,
    pub hide_reposts: bool,
    pub hidden: HashSet<String>,
}

impl Filters {
    pub fn allows(&self, post: &Post) -> bool {
        if self.hidden.contains(&post.id)
            || (self.hide_reposts && post.repost_by.is_some())
            || post.quote.as_ref().is_some_and(|quote| !self.allows(quote))
        {
            return false;
        }
        let mut terms = self
            .words
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty());
        !terms.any(|term| {
            let term = term.to_lowercase();
            let matched = |user: &User| {
                term.strip_prefix('@')
                    .is_some_and(|id| user.username.eq_ignore_ascii_case(id))
                    || user.name.to_lowercase().contains(&term)
            };
            matched(&post.author)
                || post.repost_by.as_ref().is_some_and(matched)
                || post.text.to_lowercase().contains(&term)
        })
    }
}

pub fn disclosure(text: &str) -> bool {
    static AD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?im)(?:^|[^\pL\pN_])#(?:ad|spon(?:con)?|sponsored(?:_?(?:post|content))?|paid_?(?:partnership|promotion|ad)|advertisement)\b",
            r"|^\s*(?:paid partnership with|sponsored by)\s",
            r"|^\s*(?:\[(?:ad|sponsored)\]|(?:ad|sponsored(?: post| content)?|paid (?:promotion|advertisement))\s*[:|])(?:\s|$)",
        )).unwrap()
    });
    if text.is_ascii() {
        return AD.is_match(text);
    }
    // Match full-width hashtags and typographic letters without modifying the post.
    let normalized: String = text
        .nfkc()
        .filter(|c| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}'))
        .collect();
    AD.is_match(&normalized)
}

pub fn count(value: u64) -> String {
    for (scale, suffix) in [(1_000_000_000, "B"), (1_000_000, "M"), (1_000, "K")] {
        if value >= scale {
            let n = value as f64 / scale as f64;
            let number = if n >= 100. {
                format!("{n:.0}")
            } else {
                format!("{n:.1}")
            };
            return format!("{}{suffix}", number.trim_end_matches(".0"));
        }
    }
    value.to_string()
}

pub fn ago(created: i64) -> String {
    match (now().saturating_sub(created) / 60_000).max(0) {
        0 => "now".into(),
        minutes @ 1..60 => format!("{minutes}m"),
        minutes @ 60..1440 => format!("{}h", minutes / 60),
        minutes @ 1440..10080 => format!("{}d", minutes / 1440),
        _ => DateTime::from_timestamp_millis(created)
            .map(|d| d.format("%b %-d").to_string())
            .unwrap_or_default(),
    }
}

pub static LINKS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)https://[^\s]+[^\s.,!?;:)]|(?:\B@)[a-z0-9_]{1,15}\b|\B#[\pL\pN_]+").unwrap()
});

// X's v3 character ranges. A URL counts as a short link, an emoji sequence as one wide glyph.
pub fn post_length(text: &str) -> i32 {
    static URL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)https?://[^\s]+[^\s.,!?;:)]").unwrap());
    let normalized: String = text.trim().nfc().collect();
    let weight = |s: &str| -> i32 {
        s.graphemes(true)
            .map(|g| {
                if g.contains(['\u{200d}', '\u{fe0f}', '\u{20e3}'])
                    || g.chars()
                        .next()
                        .is_some_and(|c| matches!(c as u32, 0x1f1e6..=0x1faff))
                {
                    2
                } else {
                    g.chars()
                        .map(|ch| match ch as u32 {
                            0..=4351 | 8192..=8205 | 8208..=8223 | 8242..=8247 => 1,
                            _ => 2,
                        })
                        .sum::<i32>()
                }
            })
            .sum()
    };
    let mut size = 0;
    let mut end = 0;
    for url in URL.find_iter(&normalized) {
        size += weight(&normalized[end..url.start()]) + 23;
        end = url.end();
    }
    size + weight(&normalized[end..])
}
