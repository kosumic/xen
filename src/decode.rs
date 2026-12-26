//! Resolve the X API's post, user and media expansions before exposing a page to the UI.
use std::{collections::HashMap, rc::Rc, sync::LazyLock};

use regex::Regex;
use serde_json::Value;

use crate::model::{Conversation, Media, Page, Post, User, disclosure, now, timestamp};

pub(crate) fn items(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

pub(crate) fn string(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

pub fn user(value: &Value) -> Option<User> {
    let user: User = serde_json::from_value(value.clone()).ok()?;
    (!user.id.is_empty() && !user.username.is_empty()).then_some(user)
}

fn users(response: &Value) -> HashMap<String, User> {
    items(&response["includes"]["users"])
        .iter()
        .filter_map(user)
        .map(|u| (u.id.clone(), u))
        .collect()
}

fn pagination(response: &Value) -> Option<String> {
    response["meta"]["next_token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

pub fn people(response: &Value) -> Page {
    Page {
        people: items(&response["data"]).iter().filter_map(user).collect(),
        next: pagination(response),
        ..Page::default()
    }
}

pub fn conversations(response: &Value, me: &str) -> Page {
    let users = users(response);
    let conversations = items(&response["data"])
        .iter()
        .filter_map(|item| {
            let peers: Vec<_> = items(&item["participant_ids"])
                .iter()
                .filter_map(Value::as_str)
                .filter(|&id| id != me)
                .filter_map(|id| users.get(id))
                .collect();
            let name = item["group_name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    peers
                        .iter()
                        .map(|u| u.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                });
            Some(Conversation {
                id: item["id"].as_str()?.to_owned(),
                name: if name.is_empty() {
                    "Conversation".to_owned()
                } else {
                    name
                },
                person: if let [peer] = peers.as_slice() {
                    Some((*peer).clone())
                } else {
                    None
                },
                updated: timestamp(string(&item["updated_at"])),
                unread: item["unread"] == true,
            })
        })
        .collect();
    Page {
        conversations,
        next: pagination(response),
        ..Page::default()
    }
}

fn reference<'a>(post: &'a Value, kind: &str) -> Option<&'a str> {
    let refs = post
        .get("referenced_posts")
        .unwrap_or(&post["referenced_tweets"]);
    items(refs)
        .iter()
        .find(|r| r["type"] == kind || (kind == "reposted" && r["type"] == "retweeted"))?
        .get("id")?
        .as_str()
}

fn content(post: &Value) -> &str {
    post["note_post"]["text"]
        .as_str()
        .or_else(|| post["note_tweet"]["text"].as_str())
        .unwrap_or_else(|| string(&post["text"]))
}

// Placements can carry the label on the wrapper, the underlying post, or a
// paid partnership object. Both X transports must make the same decision.
pub(crate) fn paid_placement(item: &Value) -> bool {
    if !item.is_object() {
        return false;
    }
    [
        "promotedMetadata",
        "promoted_metadata",
        "adMetadata",
        "ad_metadata",
    ]
    .iter()
    .any(|k| !item[*k].is_null() && item[*k] != false)
        || [
            "paid_partnership",
            "paidPartnership",
            "is_paid_partnership",
            "isPaidPartnership",
            "is_paid_partnership_label",
            "promoted",
            "is_promoted",
            "is_ad",
        ]
        .iter()
        .any(|k| item[*k] == true)
        || [
            "paid_partnership",
            "paid_partnership_info",
            "paidPartnership",
        ]
        .iter()
        .any(|k| {
            let label = &item[*k];
            label["is_paid_partnership"] == true
                || label["is_paid_partnership_label"] == true
                || label["isPaidPartnership"] == true
        })
}

fn promoted(post: &Value) -> bool {
    let short = string(&post["text"]);
    let full = content(post);
    paid_placement(post)
        || paid_placement(&post["note_post"])
        || paid_placement(&post["note_tweet"])
        || disclosure(full)
        || (full != short && disclosure(short))
}

pub(crate) fn attachment(media: &Value) -> Option<Media> {
    let url = media["url"]
        .as_str()
        .or_else(|| media["preview_image_url"].as_str())?;
    Some(media_item(
        url,
        &media["variants"],
        media,
        string(&media["alt_text"]),
        media["type"] == "animated_gif",
        &media["duration_ms"],
    ))
}

pub(crate) fn media_item(
    url: &str,
    variants: &Value,
    dimensions: &Value,
    alt: &str,
    looping: bool,
    duration: &Value,
) -> Media {
    let video = items(variants)
        .iter()
        .filter(|v| {
            v["content_type"] == "video/mp4"
                && string(&v["url"]).starts_with("https://video.twimg.com/")
        })
        .max_by_key(|v| {
            v["bit_rate"]
                .as_u64()
                .or_else(|| v["bitrate"].as_u64())
                .unwrap_or_default()
        })
        .map(|v| string(&v["url"]).to_string());
    let ratio = dimensions["width"]
        .as_f64()
        .zip(dimensions["height"].as_f64())
        .filter(|(w, h)| *w > 0. && *h > 0.)
        .map(|(w, h)| (w / h) as f32);
    Media {
        url: url.into(),
        alt: alt.to_owned(),
        ratio,
        video,
        looping,
        duration_ms: duration.as_u64().unwrap_or_default(),
    }
}

pub fn timeline(response: &Value) -> Page {
    static TRAILING_LINK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\s*https://t\.co/\w+$").unwrap());
    let users = users(response);
    let includes = &response["includes"];
    let media: HashMap<_, _> = items(&includes["media"])
        .iter()
        .filter_map(|m| Some((m["media_key"].as_str()?, attachment(m)?)))
        .collect();
    let referenced: HashMap<_, _> = items(includes.get("posts").unwrap_or(&includes["tweets"]))
        .iter()
        .filter_map(|p| Some((p["id"].as_str()?, p)))
        .collect();
    let parse = |post: &Value| -> Option<Post> {
        let author = users.get(post["author_id"].as_str()?)?.clone();
        let photos: Vec<_> = items(&post["attachments"]["media_keys"])
            .iter()
            .filter_map(|key| media.get(key.as_str()?).cloned())
            .collect();
        let counts = &post["public_metrics"];
        let mut text = content(post).to_owned();
        if !photos.is_empty()
            || reference(post, "quoted").is_some_and(|id| referenced.contains_key(id))
        {
            text = TRAILING_LINK.replace(&text, "").into_owned();
        }
        for link in items(&post["entities"]["urls"]) {
            let expanded = string(&link["expanded_url"]);
            let source = string(&link["url"]);
            if expanded.starts_with("https://") && !source.is_empty() {
                text = text.replace(source, expanded);
            }
        }
        Some(Post {
            id: post["id"].as_str()?.into(),
            author,
            text,
            media: photos,
            created: timestamp(string(&post["created_at"])).unwrap_or_else(now),
            reply_to: reference(post, "replied_to").map(str::to_owned),
            likes: counts["like_count"].as_u64().unwrap_or_default(),
            replies: counts["reply_count"].as_u64().unwrap_or_default(),
            reposts: counts["repost_count"]
                .as_u64()
                .or_else(|| counts["retweet_count"].as_u64())
                .unwrap_or_default(),
            views: counts["impression_count"].as_u64().unwrap_or_default(),
            ..Post::default()
        })
    };
    let rows = if response["data"].is_object() {
        std::slice::from_ref(&response["data"])
    } else {
        items(&response["data"])
    };
    let posts = rows
        .iter()
        .filter_map(|row| {
            let repost = reference(row, "reposted");
            let original = match repost {
                Some(id) => *referenced.get(id)?,
                None => row,
            };
            let quote = reference(original, "quoted").and_then(|id| referenced.get(id).copied());
            if promoted(row) || promoted(original) || quote.is_some_and(promoted) {
                return None;
            }
            let mut post = parse(original)?;
            if repost.is_some() {
                post.repost_by = Some(
                    users
                        .get(string(&row["author_id"]))
                        .cloned()
                        .unwrap_or_else(|| User {
                            name: "Someone".into(),
                            ..User::default()
                        }),
                );
            }
            post.quote = quote.and_then(parse).map(Rc::new);
            Some(Rc::new(post))
        })
        .collect();
    Page {
        posts,
        next: pagination(response),
        ..Page::default()
    }
}
