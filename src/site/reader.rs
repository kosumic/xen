//! The reader is local and read-only. An article never supplies account
//! identity, an arbitrary navigation URL or an authenticated request.
use crate::model::{Filters, Media, Post, User, disclosure, timestamp};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::HashSet, rc::Rc};
use url::Url;

/// Only a locally generated numeric request ID is interpolated. Page contents
/// are data, never code. Keep the page's own script policy intact.
pub fn snapshot(id: u128) -> String {
    format!(
        "(() => {{ const articles = {}; window.nsh.postMessage('{id}:' + JSON.stringify(articles)); }})();",
        include_str!("reader.js")
    )
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Article {
    path: String,
    name: String,
    avatar: String,
    verified: bool,
    date: String,
    text: String,
    photos: Vec<String>,
    replies: String,
    reposts: String,
    likes: String,
}

#[derive(Clone, PartialEq)]
pub struct Row {
    pub post: Rc<Post>,
    pub metrics: [String; 3],
}

fn photo(src: &str, prefix: &str) -> Option<String> {
    let url = Url::parse(src).ok()?;
    (src.len() <= 512
        && url.scheme() == "https"
        && url.host_str() == Some("pbs.twimg.com")
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.path().starts_with(prefix)
        && url.fragment().is_none()
        && url
            .query_pairs()
            .all(|(key, _)| matches!(key.as_ref(), "name" | "format")))
    .then(|| url.to_string())
}

impl Article {
    fn row(self, filters: &Filters) -> Option<Row> {
        let mut path = self.path.strip_prefix('/')?.split('/');
        let handle = path.next()?;
        if handle.is_empty()
            || handle.len() > 15
            || !handle
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_')
            || path.next()? != "status"
        {
            return None;
        }
        let id = path.next()?;
        if path.next().is_some()
            || id.is_empty()
            || id.len() > 20
            || !id.bytes().all(|c| c.is_ascii_digit())
            || self.text.len() > 40_000
            || disclosure(&self.text)
        {
            return None;
        }
        let post = Post {
            id: id.into(),
            text: self.text,
            created: timestamp(&self.date)?,
            author: User {
                name: if self.name.trim().is_empty() {
                    handle.to_owned()
                } else {
                    self.name.chars().take(100).collect()
                },
                username: handle.into(),
                verified: self.verified,
                profile_image_url: photo(&self.avatar, "/profile_images/").unwrap_or_default(),
                ..Default::default()
            },
            media: self
                .photos
                .iter()
                .take(4)
                .filter_map(|url| {
                    Some(Media {
                        url: photo(url, "/media/")?.into(),
                        ..Default::default()
                    })
                })
                .collect(),
            ..Default::default()
        };
        if !filters.allows(&post) {
            return None;
        }
        let metrics = [self.replies, self.reposts, self.likes].map(|s| {
            if s.len() <= 12 && s.chars().all(|c| c.is_alphanumeric() || "., ".contains(c)) {
                s
            } else {
                String::new()
            }
        });
        Some(Row {
            post: Rc::new(post),
            metrics,
        })
    }
}

pub fn response(message: &str, id: u128, filters: &Filters) -> Option<Vec<Row>> {
    let payload = message.strip_prefix(&format!("{id}:"))?;
    if payload.len() > 512 * 1024 {
        return None;
    }
    Some(rows(serde_json::from_str(payload).ok()?, filters))
}

fn rows(value: Value, filters: &Filters) -> Vec<Row> {
    let Value::Array(items) = value else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    items
        .into_iter()
        .take(32)
        .filter_map(|item| serde_json::from_value::<Article>(item).ok()?.row(filters))
        .filter(|row| seen.insert(row.post.id.clone()))
        .collect()
}
