//! Translate X website responses into the same native model as the other feeds.
//! Only render actual timeline items. Exclude injected modules, paid placements,
//! hidden content, and unavailable user/post placeholders before caching anything.
use chrono::DateTime;
use serde_json::Value;
use std::rc::Rc;

use crate::{
    decode::{items, media_item, paid_placement, string},
    http::{Error, Result},
    model::{Feed, Media, Metrics, Page, Post, SearchMode, User, disclosure, now, timestamp},
};

fn id(value: &Value) -> Option<&str> {
    value
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 24 && s.bytes().all(|b| b.is_ascii_digit()))
}

fn count(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse().ok())
        .unwrap_or_default()
}

fn image(value: &Value) -> &str {
    value
        .as_str()
        .filter(|url| url.starts_with("https://pbs.twimg.com/"))
        .unwrap_or_default()
}

fn promoted(item: &Value) -> bool {
    let key = string(&item["entryId"]).to_ascii_lowercase();
    let placement = string(&item["clientEventInfo"]["component"]).to_ascii_lowercase();
    key.split(['-', '_'])
        .any(|part| matches!(part, "promoted" | "ad"))
        || placement.split(['-', '_']).any(|part| part == "promoted")
        || placement.starts_with("ad_")
        || paid_placement(item)
}

pub fn user(value: &Value) -> Option<User> {
    if promoted(value)
        || matches!(
            string(&value["__typename"]),
            "UserUnavailable" | "UserTombstone"
        )
    {
        return None;
    }
    let core = &value["core"];
    let legacy = &value["legacy"];
    let username = core["screen_name"]
        .as_str()
        .or_else(|| legacy["screen_name"].as_str())?;
    if username.is_empty()
        || !username
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return None;
    }
    let mut connections = vec![];
    for key in ["following", "follow_request_sent"] {
        if legacy[key] == true || value["relationship_perspectives"][key] == true {
            connections.push(key.to_owned());
        }
    }
    let avatar = value["avatar"]
        .get("image_url")
        .unwrap_or(&legacy["profile_image_url_https"]);
    Some(User {
        id: id(&value["rest_id"])
            .or_else(|| id(&legacy["id_str"]))?
            .to_owned(),
        name: core["name"]
            .as_str()
            .or_else(|| legacy["name"].as_str())
            .unwrap_or(username)
            .to_owned(),
        username: username.to_owned(),
        verified: value["is_blue_verified"] == true
            || value["verification"]["verified"] == true
            || legacy["verified"] == true,
        profile_image_url: image(avatar).replace("_normal.", "_bigger."),
        profile_banner_url: image(&legacy["profile_banner_url"]).into(),
        description: string(&legacy["description"]).into(),
        public_metrics: Metrics {
            following_count: count(&legacy["friends_count"]),
            followers_count: count(&legacy["followers_count"]),
        },
        connection_status: connections,
    })
}

fn media(item: &Value) -> Option<Media> {
    let url = image(&item["media_url_https"]);
    if url.is_empty() {
        return None;
    }
    let info = &item["video_info"];
    Some(media_item(
        url,
        &info["variants"],
        &item["original_info"],
        string(&item["ext_alt_text"]),
        item["type"] == "animated_gif",
        &info["duration_millis"],
    ))
}

fn expand(mut text: String, entity_set: &Value) -> String {
    for link in items(&entity_set["urls"]) {
        let source = string(&link["url"]);
        let url = string(&link["expanded_url"]);
        if source.starts_with("https://t.co/") && url.starts_with("https://") {
            text = text.replace(source, url);
        }
    }
    text
}

pub fn post(result: &Value) -> Option<Post> {
    parse(result, 0)
}

fn parse(mut value: &Value, depth: u8) -> Option<Post> {
    if depth > 5 || promoted(value) {
        return None;
    }
    if value["__typename"] == "TweetWithVisibilityResults" {
        if !value["tweetInterstitial"].is_null() || !value["tweet_interstitial"].is_null() {
            return None;
        }
        value = &value["tweet"];
    }
    let legacy = value.get("legacy")?;
    let note = &value["note_tweet"]["note_tweet_results"]["result"];
    let short = string(&legacy["full_text"]);
    let full = note["text"].as_str().unwrap_or(short);
    if promoted(value)
        || promoted(legacy)
        || paid_placement(&legacy["retweeted_status_result"])
        || paid_placement(&value["quoted_status_result"])
        || promoted(note)
        || disclosure(short)
        || (full != short && disclosure(full))
        || matches!(
            string(&value["__typename"]),
            "TweetUnavailable" | "TweetTombstone"
        )
    {
        return None;
    }
    let author = user(&value["core"]["user_results"]["result"])?;
    if let Some(original) = legacy
        .get("retweeted_status_result")
        .filter(|v| !v.is_null())
    {
        let mut inner = parse(&original["result"], depth + 1)?;
        inner.repost_by = Some(author);
        return Some(inner);
    }
    let quoted = &value["quoted_status_result"]["result"];
    let quote = if quoted.is_null()
        || matches!(
            string(&quoted["__typename"]),
            "TweetUnavailable" | "TweetTombstone"
        ) {
        None
    } else {
        Some(Rc::new(parse(quoted, depth + 1)?))
    };
    let entities = &legacy["entities"];
    let pictures = legacy["extended_entities"]
        .get("media")
        .unwrap_or(&entities["media"]);
    let mut text = full.to_string();
    let mut attachments = Vec::new();
    for item in items(pictures) {
        if let Some(attachment) = media(item) {
            if let Some(link) = item["url"]
                .as_str()
                .filter(|s| s.starts_with("https://t.co/"))
            {
                text = text.replace(link, "");
            }
            attachments.push(attachment);
        }
    }
    if quote.is_some()
        && let Some(link) = legacy["quoted_status_permalink"]["url"].as_str()
    {
        text = text.trim_end_matches(link).to_owned();
    }
    let text = expand(expand(text, &note["entity_set"]), entities)
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    let date = string(&legacy["created_at"]);
    let created = timestamp(date).or_else(|| {
        DateTime::parse_from_str(date, "%a %b %e %T %z %Y")
            .ok()
            .map(|t| t.timestamp_millis())
    });
    Some(Post {
        id: id(&value["rest_id"])
            .or_else(|| id(&legacy["id_str"]))?
            .into(),
        author,
        text: text.trim().to_owned(),
        created: created.unwrap_or_else(now),
        media: attachments,
        repost_by: None,
        reply_to: id(&legacy["in_reply_to_status_id_str"]).map(str::to_owned),
        quote,
        replies: count(&legacy["reply_count"]),
        reposts: count(&legacy["retweet_count"]),
        likes: count(&legacy["favorite_count"]),
        views: count(&value["views"]["count"]),
        liked: legacy["favorited"] == true,
        saved: legacy["bookmarked"] == true,
        reposted: legacy["retweeted"] == true,
    })
}

fn instructions(data: &Value, depth: u8) -> Option<&[Value]> {
    if depth > 8 {
        return None;
    }
    if let Some(list) = data["instructions"].as_array() {
        return Some(list);
    }
    data.as_object()?
        .values()
        .filter(|v| v.is_object())
        .find_map(|v| instructions(v, depth + 1))
}

fn entry(item: &Value, page: &mut Page, feed: &Feed) {
    if promoted(item) {
        return;
    }
    let content = item
        .get("content")
        .or_else(|| item.get("item"))
        .unwrap_or(item);
    if promoted(content) {
        return;
    }
    if content["cursorType"] == "Bottom" {
        page.next = content["value"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 8192)
            .map(str::to_owned);
        return;
    }
    for child in items(&content["items"]) {
        entry(child, page, feed);
    }
    let value = &content["itemContent"];
    if promoted(value)
        || paid_placement(&value["tweet_results"])
        || paid_placement(&value["user_results"])
    {
        return;
    }
    if matches!(feed, Feed::Search(_, SearchMode::People)) {
        if let Some(person) = user(&value["user_results"]["result"]) {
            page.people.push(person);
        }
    } else if let Some(post) = post(&value["tweet_results"]["result"]) {
        if let Feed::Profile(owner) = feed
            && &post.author.id != owner
            && post.repost_by.as_ref().is_none_or(|user| &user.id != owner)
        {
            return;
        }
        if let Feed::Replies(parent) = feed
            && post.reply_to.as_deref() != Some(parent.as_str())
        {
            return;
        }
        page.posts.push(Rc::new(post));
    }
}

pub fn timeline(data: &Value, feed: &Feed) -> Result<Page> {
    let instructions = instructions(data, 0)
        .ok_or_else(|| Error::from("X didn’t provide a timeline Xen could read."))?;
    let mut page = Page::default();
    for action in instructions {
        if promoted(action) {
            continue;
        }
        for item in items(&action["entries"])
            .iter()
            .chain(items(&action["moduleItems"]))
            .chain(action.get("entry"))
        {
            entry(item, &mut page, feed);
        }
    }
    // Use the same ID de-duplication for modules and subsequent pages.
    let mut unique = Page::default();
    unique.extend(page);
    Ok(unique)
}
