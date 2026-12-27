use nsh_core::{platform::HttpRequest, prelude::HttpResponse};
use serde_json::{Value, json};
use std::time::Duration;
use zeroize::Zeroize;

use super::{
    Session, Verification, decode,
    operations::{self, Catalog, Operation},
};
use crate::{
    http::{Error, REQUEST_TIMEOUT, Result, fetch_response, form},
    model::{Action, Feed, Page, Post, Relationship, SearchMode, User, now},
};

const ORIGIN: &str = "https://x.com";
const AGENT: &str = concat!("Xen/", env!("CARGO_PKG_VERSION"), " (Android)");
const INVALID: &str = "X returned a response Xen couldn’t read.";
// NSH's Android client already times out a stalled connection/read. These
// are whole-response limits, including the transfer of the full body.
const CHECK_TIMEOUT: Duration = Duration::from_secs(90);
const BUNDLE_TIMEOUT: Duration = Duration::from_secs(240);

fn error_code(error: &Value) -> Option<u16> {
    error["code"]
        .as_u64()
        .filter(|code| (1..=9999).contains(code))
        .map(|code| code as u16)
}

fn status(response: &HttpResponse) -> Result<()> {
    match response.status() {
        200..=299 => Ok(()),
        401 => Err(Error::Expired),
        429 => Err(Error::RateLimited),
        status @ (300..=399 | 402..=404 | 422) => {
            // A refusal may also carry an X error code. Ignore redirect
            // destinations, free-form messages and large error documents.
            let code = if matches!(status, 402 | 403) && response.body.len() <= 64 * 1024 {
                serde_json::from_slice::<Value>(&response.body)
                    .ok()
                    .and_then(|data| error_code(&data["errors"][0]))
            } else {
                None
            };
            Err(Error::Website { status, code })
        }
        408 => Err(Error::Timeout),
        500 | 502..=504 => Err(Error::Unavailable),
        _ => Err("X couldn’t complete that request. Try again later.".into()),
    }
}

// Never display or log bodies from the website. They can contain private data.
// Even HTTP 200 can be a verification challenge or refusal.
fn json_response(response: &HttpResponse) -> Result<Value> {
    status(response)?;
    let data: Value = serde_json::from_slice(&response.body).map_err(|_| Error::from(INVALID))?;
    if let Some(error) = data["errors"].as_array().and_then(|errors| errors.first()) {
        return Err(match error_code(error) {
            Some(88) => Error::RateLimited,
            Some(89 | 353) => Error::Expired,
            Some(144) => "This post is unavailable.".into(),
            Some(187) => "X reports this post was already sent.".into(),
            code => Error::Website {
                status: response.status(),
                code,
            },
        });
    }
    if !data.is_object() || !data["error"].is_null() {
        return Err(INVALID.into());
    }
    Ok(data)
}

impl Session {
    // Accept updates to the two existing credentials only from the original
    // HTTPS site. Never extend the scope of a domain- or path-limited cookie.
    fn update_cookie(&self, header: &str) -> Result<()> {
        let mut parts = header.split(';').map(str::trim);
        let Some((name, value)) = parts.next().and_then(|pair| pair.split_once('=')) else {
            return Ok(());
        };
        let (target, until) = match name {
            "auth_token" => (&self.token, &self.token_until),
            "ct0" => (&self.csrf, &self.csrf_until),
            _ => return Ok(()),
        };
        let mut root = false;
        let mut secure = false;
        let mut max_age = None;
        let mut expires = None;
        for attr in parts {
            let (key, arg) = attr.split_once('=').unwrap_or((attr, ""));
            match key.to_ascii_lowercase().as_str() {
                "domain" if !arg.trim_start_matches('.').eq_ignore_ascii_case("x.com") => {
                    return Ok(());
                }
                "path" => root = arg == "/",
                "secure" => secure = true,
                "max-age" => max_age = arg.parse::<i64>().ok(),
                "expires" => expires = chrono::DateTime::parse_from_rfc2822(arg).ok(),
                _ => {}
            }
        }
        if !root {
            return Ok(());
        }
        let current = now();
        let deadline = max_age
            .map(|age| current.saturating_add(age.saturating_mul(1000)))
            .or_else(|| expires.map(|t| t.timestamp_millis()));
        if value.is_empty() || deadline.is_some_and(|t| t <= current) {
            self.revoke();
            return Err(Error::Expired);
        }
        if secure
            && Self::valid_value(value)
            && (target.borrow().as_str() != value || deadline != until.get())
        {
            target.replace(value.to_owned()).zeroize();
            until.set(deadline);
            self.revision.set(self.revision.get() + 1);
        }
        Ok(())
    }

    fn active(&self) -> Result<()> {
        if self.revoked.get() {
            Err(Error::Cancelled)
        } else if [self.token_until.get(), self.csrf_until.get()]
            .into_iter()
            .flatten()
            .any(|t| t <= now())
        {
            self.revoke();
            Err(Error::Expired)
        } else {
            Ok(())
        }
    }

    async fn fetch(&self, req: HttpRequest, limit: Duration) -> Result<HttpResponse> {
        self.active()?;
        // Dropping the awaiting future cancels NSH's in-flight request.
        let result = futures_lite::future::or(fetch_response(req, limit), async {
            self.cancelled.notified().await;
            Err(Error::Cancelled)
        })
        .await;
        self.active()?;
        result
    }

    async fn send(&self, req: HttpRequest, limit: Duration) -> Result<HttpResponse> {
        self.active()?;
        if self.retry_after.get() > now() {
            return Err(Error::RateLimited);
        }
        // Absolute origin plus slash. No user URLs, credential-bearing CDN
        // requests, automatic redirects, delegated signers or app bearer keys.
        if !req.url.starts_with("https://x.com/") {
            return Err(Error::Cancelled);
        }
        let revision = self.revision.get();
        let req = req
            .header("User-Agent", AGENT)
            .header(
                "Cookie",
                format!(
                    "auth_token={}; ct0={}",
                    self.token.borrow(),
                    self.csrf.borrow()
                ),
            )
            .header("x-csrf-token", self.csrf.borrow().as_str());
        let response = self.fetch(req, limit).await?;
        if response.status() == 429
            && let Some(until) = response.header("retry-after").and_then(|hint| {
                hint.parse::<u32>()
                    .ok()
                    .map(|seconds| now() + i64::from(seconds) * 1000)
                    .or_else(|| {
                        chrono::DateTime::parse_from_rfc2822(hint)
                            .ok()
                            .map(|t| t.timestamp_millis())
                    })
            })
        {
            self.retry_after.set(self.retry_after.get().max(until));
        }
        // Concurrent responses can arrive out of order. An older request
        // may neither replace a newer grant nor silently sign it out.
        if revision == self.revision.get() {
            for (key, value) in &response.head.headers {
                if key.eq_ignore_ascii_case("set-cookie") {
                    self.update_cookie(value)?;
                }
            }
        } else if response.status() == 401 {
            return Err(Error::Cancelled);
        }
        Ok(response)
    }

    async fn website_file(&self, url: &str, report: &dyn Fn(Verification)) -> Result<Vec<u8>> {
        if !url.starts_with("https://abs.twimg.com/") {
            return Err(Error::Cancelled);
        }
        report(Verification::Download);
        // Static files must never go through the credentialed send() path.
        let asset = self
            .fetch(
                HttpRequest::get(url).header("User-Agent", AGENT),
                BUNDLE_TIMEOUT,
            )
            .await?;
        status(&asset)?;
        report(Verification::Reading);
        if asset.body.trim_ascii_start().starts_with(b"<") {
            return Err("X returned a page instead of a website file. Check x.com for verification prompts.".into());
        }
        Ok(asset.body)
    }

    async fn load_catalog(&self, report: &dyn Fn(Verification)) -> Result<Catalog> {
        report(Verification::Home);
        let page = self
            .send(
                HttpRequest::get("https://x.com/home").header("Accept", "text/html"),
                CHECK_TIMEOUT,
            )
            .await?;
        status(&page)?;
        let body = zeroize::Zeroizing::new(page.body);
        let html = std::str::from_utf8(&body).map_err(|_| Error::from(INVALID))?;
        let url = operations::bundle(html)?;
        let asset = self.website_file(url, report).await?;
        // Parsing a multi-megabyte website asset must not block the UI thread.
        nsh_core::prelude::blocking(move || {
            let html = std::str::from_utf8(&body).map_err(|_| Error::from(INVALID))?;
            let client = std::str::from_utf8(&asset).map_err(|_| Error::from(INVALID))?;
            Catalog::new(html, client)
        })
        .await
        .map_err(|_| Error::from(INVALID))?
    }

    async fn operation(&self, name: &str, report: &dyn Fn(Verification)) -> Result<Operation> {
        let mut guard = self.catalog.lock().await;
        self.active()?;
        let catalog = match guard.as_ref() {
            Some(catalog) => catalog,
            None => guard.insert(self.load_catalog(report).await?),
        };
        if let Some(url) = catalog.additional_file(name) {
            let asset = self.website_file(url, report).await?;
            let mut catalog = guard.take().ok_or(Error::Cancelled)?;
            let name = name.to_owned();
            *guard = Some(
                nsh_core::prelude::blocking(move || {
                    let client = std::str::from_utf8(&asset).map_err(|_| Error::from(INVALID))?;
                    catalog.add_queries(&name, client);
                    Ok::<_, Error>(catalog)
                })
                .await
                .map_err(|_| Error::from(INVALID))??,
            );
        }
        self.active()?;
        guard.as_ref().ok_or(Error::Cancelled)?.get(name)
    }

    pub(super) async fn query(&self, name: &str, vars: Value) -> Result<Value> {
        self.query_with_progress(name, vars, &|_| {}).await
    }

    async fn query_with_progress(
        &self,
        name: &str,
        vars: Value,
        report: &dyn Fn(Verification),
    ) -> Result<Value> {
        let op = self.operation(name, report).await?;
        let endpoint = format!("{ORIGIN}/i/api/graphql/{}/{name}", op.id);
        let request = if op.write || matches!(name, "HomeLatestTimeline" | "HomeTimeline") {
            let body = json!({"variables": vars, "queryId": op.id, "features": op.features});
            HttpRequest::post(endpoint, body.to_string()).header("Content-Type", "application/json")
        } else {
            let params = form(&[
                ("variables", &vars.to_string()),
                ("features", &op.features.to_string()),
                ("fieldToggles", &op.fields.to_string()),
            ]);
            HttpRequest::get(format!("{endpoint}?{params}"))
        };
        let limit = if name == "Viewer" {
            CHECK_TIMEOUT
        } else {
            report(Verification::Timeline);
            REQUEST_TIMEOUT
        };
        let response = self
            .send(request.header("Accept", "application/json"), limit)
            .await?;
        if matches!(response.status(), 404 | 422) {
            // A later, user-initiated request can refresh the operation names.
            // Never automatically replay a request, especially a write.
            *self.catalog.lock().await = None;
        }
        let mut json = json_response(&response)?;
        if !json["data"].is_object() {
            return Err(INVALID.into());
        }
        Ok(json["data"].take())
    }

    pub async fn page(&self, feed: &Feed, cursor: Option<&str>) -> Result<Page> {
        self.page_with_progress(feed, cursor, &|_| {}).await
    }

    pub async fn first_home(&self, report: impl Fn(Verification)) -> Result<Page> {
        self.page_with_progress(&Feed::Home, None, &report).await
    }

    async fn page_with_progress(
        &self,
        feed: &Feed,
        cursor: Option<&str>,
        report: &dyn Fn(Verification),
    ) -> Result<Page> {
        let (operation, mut vars) = match feed {
            Feed::Home | Feed::ForYou => (
                if *feed == Feed::Home {
                    "HomeLatestTimeline"
                } else {
                    "HomeTimeline"
                },
                json!({"requestContext": if cursor.is_none() {"launch"} else {"ptr"},
                    "latestControlAvailable":true,"withCommunity":true}),
            ),
            Feed::Mentions => ("NotificationsTimeline", json!({"timeline_type":"Mentions"})),
            Feed::Bookmarks => ("Bookmarks", json!({})),
            Feed::Profile(id) => (
                "UserTweetsAndReplies",
                json!({
                    "userId":id,"withCommunity":true,"withVoice":true,"withQuickPromoteEligibilityTweetFields":false
                }),
            ),
            Feed::Replies(id) => (
                "TweetDetail",
                json!({
                    "focalTweetId":id,"referrer":"tweet","with_rux_injections":false,
                    "rankingMode":"Relevance","withCommunity":true,"withVoice":true,
                    "withQuickPromoteEligibilityTweetFields":false,"withBirdwatchNotes":true
                }),
            ),
            Feed::Search(query, mode) => (
                "SearchTimeline",
                json!({
                    "rawQuery":query,"querySource":"typed_query",
                    "product":match mode {
                        SearchMode::People => "People",
                        SearchMode::Top => "Top",
                        SearchMode::Latest => "Latest",
                    }
                }),
            ),
            Feed::Inbox => return Err("Open X Chat to see private messages.".into()),
        };
        vars["count"] = json!(20);
        vars["includePromotedContent"] = json!(false);
        if let Some(cursor) = cursor {
            vars["cursor"] = json!(cursor);
        }
        let data = self.query_with_progress(operation, vars, report).await?;
        decode::timeline(&data, feed)
    }

    pub async fn profile(&self, name: &str) -> Result<User> {
        let data = self
            .query(
                "UserByScreenName",
                json!({
                    "screen_name":name, "withGrokTranslatedBio":false
                }),
            )
            .await?;
        decode::user(&data["user"]["result"]).ok_or_else(|| "Account unavailable.".into())
    }

    pub async fn post(&self, id: &str) -> Result<std::rc::Rc<Post>> {
        let data = self.query("TweetResultByRestId", json!({
            "tweetId":id,"includePromotedContent":false,"withCommunity":true,"withVoice":false
        })).await?;
        decode::post(&data["tweetResult"]["result"])
            .filter(|post| post.id == id)
            .map(std::rc::Rc::new)
            .ok_or_else(|| "Post unavailable or hidden.".into())
    }

    pub async fn follow(&self, id: &str, follow: bool) -> Result<Relationship> {
        let change = if follow { "create" } else { "destroy" };
        let request = HttpRequest::post(
            format!("{ORIGIN}/i/api/1.1/friendships/{change}.json"),
            form(&[("user_id", id)]),
        )
        .header("Content-Type", "application/x-www-form-urlencoded");
        let data = json_response(&self.send(request, REQUEST_TIMEOUT).await?)?;
        if data["id_str"] == id {
            if data["follow_request_sent"] == true {
                return Ok(Relationship::Pending);
            }
            if let Some(following) = data["following"].as_bool() {
                return Ok(if following {
                    Relationship::Following
                } else {
                    Relationship::Follow
                });
            }
        }
        Err("X didn’t confirm this change.".into())
    }

    pub async fn toggle(&self, action: Action, id: &str, enabled: bool) -> Result<()> {
        let (name, key) = match (action, enabled) {
            (Action::Like, true) => ("FavoriteTweet", "favorite_tweet"),
            (Action::Like, false) => ("UnfavoriteTweet", "unfavorite_tweet"),
            (Action::Bookmark, true) => ("CreateBookmark", "tweet_bookmark_put"),
            (Action::Bookmark, false) => ("DeleteBookmark", "tweet_bookmark_delete"),
            (Action::Repost, true) => ("CreateRetweet", "create_retweet"),
            (Action::Repost, false) => ("DeleteRetweet", "unretweet"),
        };
        let vars = match (action, enabled) {
            (Action::Repost, false) => json!({"source_tweet_id":id,"dark_request":false}),
            (Action::Repost, true) => json!({"tweet_id":id,"dark_request":false}),
            _ => json!({"tweet_id":id}),
        };
        let data = self.query(name, vars).await?;
        if data[key] == "Done" || data[key] == true || data[key].is_object() {
            Ok(())
        } else {
            Err("X didn’t confirm this change.".into())
        }
    }

    pub async fn publish(
        &self,
        text: &str,
        reply: Option<&str>,
        quote: Option<&str>,
    ) -> Result<String> {
        let mut vars = json!({
            "tweet_text":text,"dark_request":false,
            "media":{"media_entities":[],"possibly_sensitive":false},
            "semantic_annotation_ids":[]
        });
        if let Some(id) = reply {
            vars["reply"] = json!({"in_reply_to_tweet_id":id,"exclude_reply_user_ids":[]});
        }
        if let Some(id) = quote {
            vars["attachment_url"] = json!(format!("https://x.com/i/web/status/{id}"));
        }
        let data = self.query("CreateTweet", vars).await?;
        data["create_tweet"]["tweet_results"]["result"]["rest_id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| "X didn’t confirm this post. Check your profile before retrying.".into())
    }
}
