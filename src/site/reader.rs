//! The reader is local and read-only. An article never supplies account
//! identity, an arbitrary navigation URL or an authenticated request.
use crate::model::{Media, Post, User, disclosure, timestamp};
use nsh_core::prelude::{ElementRef, Stored, stored, timer};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::HashSet, rc::Rc, time::Duration};
use tokio::sync::oneshot;
use url::Url;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Request {
    Inspect,
    Guard,
    Advance,
    Select(bool),
}

pub enum Response {
    Blocked,
    Waiting,
    Changing,
    Ready {
        ranked: Option<bool>,
        rows: Vec<Row>,
    },
}

struct Pending {
    id: u128,
    reply: oneshot::Sender<Response>,
}

/// Use a fixed script, with no dynamic eval or page-provided code. Treat
/// messages as untrusted. Accept only a single, bounded display response
/// from an outstanding request. Messages cannot navigate or authorize work.
#[derive(Clone, Copy)]
pub struct Document(Stored<Option<Pending>>);

impl Document {
    pub fn new() -> Self {
        Self(stored(None))
    }

    pub fn cancel(self) {
        self.0.replace(None);
    }

    pub fn receive(self, message: &str) {
        if message.len() > 512 * 1024 {
            return;
        }
        let Some((id, body)) = message.split_once(':') else {
            return;
        };
        let Some(id) = id.parse::<u128>().ok() else {
            return;
        };
        if !self
            .0
            .with(|pending| pending.as_ref().is_some_and(|p| p.id == id))
        {
            return;
        }
        if let Some(reply) = serde_json::from_str(body).ok().and_then(response)
            && let Some(pending) = self.0.replace(None)
        {
            let _ = pending.reply.send(reply);
        }
    }

    pub async fn read(self, view: ElementRef, request: Request) -> Option<Response> {
        #[cfg(all(test, not(target_os = "android")))]
        if let Some(reply) = super::tests::rendered_home(request) {
            return response(reply);
        }
        let action = match request {
            Request::Inspect => "inspect",
            Request::Guard => "guard",
            Request::Advance => "more",
            Request::Select(true) => "forYou",
            Request::Select(false) => "following",
        };
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).ok()?;
        let id = u128::from_le_bytes(bytes);
        let (reply, receiver) = oneshot::channel();
        self.0.replace(Some(Pending { id, reply }));
        let script = format!(
            "(() => {{ const read = \n{}; const data = read('{action}'); window.nsh.postMessage('{id}:' + JSON.stringify(data)); }})();",
            include_str!("reader.js"),
        );
        view.inject_java_script(script);
        futures_lite::future::or(async { receiver.await.ok() }, async {
            timer(Duration::from_secs(3)).await;
            self.0.with(|pending| {
                if pending.as_ref().is_some_and(|p| p.id == id) {
                    pending.take();
                }
            });
            None
        })
        .await
    }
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
    photos: Vec<Photo>,
    repost: String,
    replies: String,
    reposts: String,
    likes: String,
    views: String,
    liked: bool,
    reposted: bool,
    saved: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Photo {
    url: String,
    alt: String,
    ratio: Option<f32>,
}

#[derive(Clone, PartialEq)]
pub struct Row {
    pub post: Rc<Post>,
    pub metrics: [String; 4],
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
    fn row(self) -> Option<Row> {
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
            liked: self.liked,
            reposted: self.reposted,
            saved: self.saved,
            repost_by: (!self.repost.trim().is_empty()).then(|| User {
                name: self.repost.chars().take(100).collect(),
                ..Default::default()
            }),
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
                .filter_map(|image| {
                    Some(Media {
                        url: photo(&image.url, "/media/")?.into(),
                        alt: image.alt.chars().take(240).collect(),
                        ratio: image.ratio.filter(|r| (0.05..=20.).contains(r)),
                        ..Default::default()
                    })
                })
                .collect(),
            ..Default::default()
        };
        let metrics = [self.replies, self.reposts, self.likes, self.views].map(|s| {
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

pub fn response(mut value: Value) -> Option<Response> {
    match value.get("state")?.as_str()? {
        "blocked" => return Some(Response::Blocked),
        "waiting" => return Some(Response::Waiting),
        "changing" => return Some(Response::Changing),
        "ready" => {}
        _ => return None,
    }
    let ranked = match value["tab"].as_str() {
        Some("forYou") => Some(true),
        Some("following") => Some(false),
        _ => None,
    };
    let items = match value["rows"].take() {
        Value::Null => Vec::new(),
        Value::Array(items) if items.len() <= 32 => items,
        _ => return None,
    };
    let mut seen = HashSet::new();
    let rows = items
        .into_iter()
        .filter_map(|item| serde_json::from_value::<Article>(item).ok()?.row())
        .filter(|row| seen.insert(row.post.id.clone()))
        .collect();
    Some(Response::Ready { ranked, rows })
}
