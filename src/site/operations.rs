//! Read the names and argument schema of the website's published persisted
//! operations. Only known operation names and opaque URL-safe IDs are usable.
//! Never execute downloaded code or use application keys from website assets.
use regex::Regex;
use serde_json::Value;
use std::{collections::HashMap, sync::LazyLock};

use crate::http::{Error, Result};

pub const UNAVAILABLE: &str = "X’s website doesn’t offer this operation to Xen right now.";
const READ: &[&str] = &[
    "Viewer",
    "HomeTimeline",
    "HomeLatestTimeline",
    "TweetDetail",
    "TweetResultByRestId",
    "UserByScreenName",
    "UserTweetsAndReplies",
    "SearchTimeline",
    "NotificationsTimeline",
    "Bookmarks",
];
const WRITE: &[&str] = &[
    "FavoriteTweet",
    "UnfavoriteTweet",
    "CreateBookmark",
    "DeleteBookmark",
    "CreateRetweet",
    "DeleteRetweet",
    "CreateTweet",
];

#[derive(Clone)]
pub struct Operation {
    pub id: String,
    pub write: bool,
    pub features: Value,
    pub fields: Value,
}

#[derive(Default)]
pub struct Catalog {
    entries: HashMap<String, Operation>,
}

pub fn bundle(html: &str) -> Result<&str> {
    static SCRIPT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r#"(?i)<script\b[^>]*?\s+src\s*=\s*["']("#,
            r"https://abs\.twimg\.com/(?:responsive-web/client-web(?:-legacy)?/main\.[a-z0-9_-]+",
            r"|x-web/x-web/entry-client-(?:logged-in-)?[a-z0-9]+)\.js)",
            r#"["']"#,
        ))
        .unwrap()
    });
    let Some(script) = SCRIPT.captures(html).and_then(|m| m.get(1)) else {
        if html.contains("entry-client-logged-out-") {
            return Err(Error::Expired);
        }
        return Err(UNAVAILABLE.into());
    };
    Ok(script.as_str())
}

fn switches(html: &str) -> HashMap<&str, bool> {
    static FLAG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#""([a-zA-Z0-9_]{1,160})"\s*:\s*\{\s*"value"\s*:\s*(true|false)\b"#).unwrap()
    });
    FLAG.captures_iter(html)
        .filter_map(|m| Some((m.get(1)?.as_str(), &m[2] == "true")))
        .collect()
}

fn flags(names: Option<regex::Match<'_>>, enabled: &HashMap<&str, bool>) -> Value {
    let list: Vec<String> = names
        .and_then(|names| serde_json::from_str(names.as_str()).ok())
        .unwrap_or_default();
    Value::Object(
        list.into_iter()
            .take(160)
            .filter(|key| {
                key.len() <= 160 && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
            .map(|name| {
                let on = enabled.get(name.as_str()).copied().unwrap_or(false);
                (name, Value::Bool(on))
            })
            .collect(),
    )
}

impl Catalog {
    pub fn new(html: &str, client: &str) -> Result<Self> {
        static DEFINITION: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(concat!(
                r#""?queryId"?\s*:\s*"([a-zA-Z0-9_-]{6,128})"\s*,\s*"#,
                r#""?operationName"?\s*:\s*"([a-zA-Z0-9_]{1,96})"\s*,\s*"#,
                r#""?operationType"?\s*:\s*"(query|mutation)""#,
                r#"(?:\s*,\s*"?metadata"?\s*:\s*\{\s*"#,
                r#""?featureSwitches"?\s*:\s*(\[[^\]]*\])\s*,\s*"#,
                r#""?fieldToggles"?\s*:\s*(\[[^\]]*\]))?"#,
            ))
            .unwrap()
        });
        let enabled = switches(html);
        let mut catalog = Self::default();
        for m in DEFINITION.captures_iter(client) {
            let name = &m[2];
            let write = &m[3] == "mutation";
            let allow = if write { WRITE } else { READ };
            if allow.contains(&name) {
                catalog.entries.insert(
                    name.to_string(),
                    Operation {
                        id: m[1].to_owned(),
                        write,
                        features: flags(m.get(4), &enabled),
                        fields: flags(m.get(5), &HashMap::new()),
                    },
                );
            }
        }
        if catalog.entries.is_empty() {
            return Err(UNAVAILABLE.into());
        }
        Ok(catalog)
    }

    pub fn get(&self, name: &str) -> Result<Operation> {
        self.entries
            .get(name)
            .cloned()
            .ok_or_else(|| UNAVAILABLE.into())
    }
}
