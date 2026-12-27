//! Read the names and argument schema of the website's published persisted
//! operations. Only known operation names and opaque URL-safe IDs are usable.
//! Never execute downloaded code or use application keys from website assets.
use regex::Regex;
use serde_json::Value;
use std::{collections::HashMap, sync::LazyLock};

use crate::http::{Error, Result};

// X publishes the Home queries separately from the main website file.
// Prefer the page's version. These public, content-addressed files are for
// recognized site layouts that omit the filename (including x-web). They
// supply query metadata only and are never used to retry an HTTP refusal.
const HOME_FILE: &str = "https://abs.twimg.com/responsive-web/client-web/shared~bundle.Compose~bundle.HomeTimeline~bundle.LoggedInMain.b3f26b94e581c6fda.js";
const READ_FILE: &str = "https://abs.twimg.com/responsive-web/client-web/main.b0524d472895dea6a.js";
const HOME: &[&str] = &["HomeTimeline", "HomeLatestTimeline"];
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

pub struct Catalog {
    entries: HashMap<String, Operation>,
    enabled: HashMap<String, bool>,
    home_file: Option<String>,
    read_file: Option<&'static str>,
}

pub fn bundle(html: &str) -> Result<&str> {
    static SCRIPT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r#"(?i)<(?:script\b[^>]*?\s+src|link\b[^>]*?\s+href)\s*=\s*["']("#,
            r"https://abs\.twimg\.com/(?:responsive-web/client-web(?:-legacy)?/main\.[a-z0-9_-]+",
            r"|x-web/x-web/entry-client-(?:logged-in-)?[a-z0-9_]+)\.js)",
            r#"["']"#,
        ))
        .unwrap()
    });
    let Some(script) = SCRIPT.captures(html).and_then(|m| m.get(1)) else {
        if html.contains("entry-client-logged-out-") {
            return Err(Error::Expired);
        }
        return Err("Xen couldn’t identify X’s website files on Home.".into());
    };
    Ok(script.as_str())
}

/// Accept only the known Home filename and a hex content hash. Never follow
/// arbitrary imports, links, paths or query strings from a page.
fn home_file(html: &str) -> String {
    const STEM: &str = "https://abs.twimg.com/responsive-web/client-web/shared~bundle.Compose~bundle.HomeTimeline~bundle.LoggedInMain";
    static DIRECT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r#"<(?:link|script)\b[^>]*?\s(?:href|src)\s*=\s*["']({}\.[a-f0-9]{{16,32}}\.js)["']"#,
            regex::escape(STEM)
        ))
        .unwrap()
    });
    if let Some(file) = DIRECT.captures(html).and_then(|m| m.get(1)) {
        return file.as_str().to_owned();
    }
    // The older client lists chunk names and hashes in two numeric maps.
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"[{,]\s*"?([0-9]{1,8})"?\s*:\s*"shared~bundle\.Compose~bundle\.HomeTimeline~bundle\.LoggedInMain""#).unwrap()
    });
    static HASH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"[{,]\s*"?([0-9]{1,8})"?\s*:\s*"([a-f0-9]{16})""#).unwrap());
    if let Some(name) = NAME.captures(html)
        && let Some(hash) = HASH.captures_iter(html).find(|m| m[1] == name[1])
    {
        return format!("{STEM}.{}a.js", &hash[2]);
    }
    HOME_FILE.to_owned()
}

fn switches(html: &str) -> HashMap<String, bool> {
    static FLAG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#""([a-zA-Z0-9_]{1,160})"\s*:\s*\{\s*"value"\s*:\s*(true|false)\b"#).unwrap()
    });
    FLAG.captures_iter(html)
        .map(|m| (m[1].to_owned(), &m[2] == "true"))
        .collect()
}

fn flags(names: Option<regex::Match<'_>>, enabled: &HashMap<String, bool>) -> Value {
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
        let modern = bundle(html)?.contains("/x-web/");
        let mut catalog = Self {
            entries: HashMap::new(),
            enabled: switches(html),
            home_file: None,
            read_file: modern.then_some(READ_FILE),
        };
        catalog.index(client, READ, WRITE);
        // Newer entry scripts can be just a loader. An HTML challenge or an
        // unrecognized script is not a reason to make more requests.
        if catalog.entries.is_empty()
            && !(modern
                && !client.trim_start().starts_with('<')
                && (client.contains("import(") || client.contains("import ")))
        {
            return Err("Xen couldn’t read X’s website configuration.".into());
        }
        if HOME.iter().any(|name| !catalog.entries.contains_key(*name)) {
            catalog.home_file = Some(home_file(html));
        }
        Ok(catalog)
    }

    pub fn additional_file(&self, name: &str) -> Option<&str> {
        if self.entries.contains_key(name) {
            None
        } else if HOME.contains(&name) {
            self.home_file.as_deref()
        } else if READ.contains(&name) {
            self.read_file
        } else {
            None
        }
    }

    pub fn add_queries(&mut self, name: &str, client: &str) {
        if HOME.contains(&name) {
            self.home_file = None;
            self.index(client, HOME, &[]);
        } else {
            self.read_file = None;
            self.index(client, READ, &[]);
        }
    }

    fn index(&mut self, client: &str, queries: &[&str], mutations: &[&str]) {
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
        for m in DEFINITION.captures_iter(client) {
            let name = &m[2];
            let write = &m[3] == "mutation";
            let allow = if write { mutations } else { queries };
            if allow.contains(&name) && !self.entries.contains_key(name) {
                self.entries.insert(
                    name.to_string(),
                    Operation {
                        id: m[1].to_owned(),
                        write,
                        features: flags(m.get(4), &self.enabled),
                        fields: flags(m.get(5), &HashMap::new()),
                    },
                );
            }
        }
    }

    pub fn get(&self, name: &str) -> Result<Operation> {
        let label = match name {
            "HomeLatestTimeline" => "Following",
            "HomeTimeline" => "For you",
            "Viewer" => "account verification",
            _ => "this feature",
        };
        self.entries
            .get(name)
            .cloned()
            .ok_or(Error::MissingOperation(label))
    }
}
