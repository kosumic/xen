//! Bind each action to the grant it started with. Website accounts use only
//! the website transport. A failed request cannot switch to OAuth.
use nsh_core::platform::HttpRequest;
use serde_json::{Value, json};
use std::rc::Rc;

use crate::{
    auth::Auth,
    decode,
    http::{API, Error, Result, form},
    model::{Action, Feed, Media, Page, Post, Relationship, SearchMode, User},
    site,
};

pub const USER_FIELDS: &str = "name,username,verified,profile_image_url,profile_banner_url,description,public_metrics,connection_status";
const FIELDS: &[(&str, &str)] = &[
    (
        "expansions",
        "author_id,attachments.media_keys,referenced_posts",
    ),
    (
        "post.fields",
        "created_at,public_metrics,attachments,note_post,paid_partnership,entities",
    ),
    ("user.fields", USER_FIELDS),
    (
        "media.fields",
        "type,url,preview_image_url,alt_text,width,height,variants,duration_ms",
    ),
];

pub struct Client {
    auth: Auth,
    generation: u64,
    user_id: String,
    inbox: bool,
    website: Option<Rc<site::Session>>,
}

impl Client {
    pub fn from_auth(auth: Auth) -> Option<Self> {
        let (user, inbox) = auth.account()?;
        Some(Self {
            auth,
            generation: auth.generation(),
            user_id: user.id,
            inbox,
            website: auth.website(),
        })
    }

    async fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value> {
        let request = HttpRequest::get(format!("{API}{path}?{}", form(query)));
        self.auth.request(self.generation, request).await
    }

    async fn write(&self, path: &str, body: Option<Value>) -> Result<Value> {
        let url = format!("{API}{path}");
        let request = match body {
            Some(body) => {
                HttpRequest::post(url, body.to_string()).header("Content-Type", "application/json")
            }
            None => HttpRequest::new("DELETE", url),
        };
        self.auth.request(self.generation, request).await
    }

    pub async fn page(&self, feed: &Feed, cursor: Option<&str>) -> Result<Page> {
        if let Some(session) = &self.website {
            return session.page(feed, cursor).await;
        }
        let mut params = FIELDS.to_vec();
        params.push(("max_results", "20"));
        let user = format!("/users/{}", self.user_id);
        let reply_query;
        let path = match feed {
            Feed::Home => format!("{user}/timelines/reverse_chronological"),
            Feed::ForYou => return Err("For you is unavailable.".into()),
            Feed::Mentions => format!("{user}/mentions"),
            Feed::Bookmarks => format!("{user}/bookmarks"),
            Feed::Profile(id) => format!("/users/{id}/tweets"),
            Feed::Replies(id) => {
                reply_query = format!("in_reply_to_tweet_id:{id}");
                params.push(("query", &reply_query));
                "/tweets/search/recent".into()
            }
            Feed::Search(q, SearchMode::People) => {
                let mut args = vec![
                    ("query", q.trim_start_matches('@')),
                    ("user.fields", USER_FIELDS),
                    ("max_results", "20"),
                ];
                if let Some(next) = cursor {
                    args.push(("next_token", next));
                }
                return Ok(decode::people(&self.get("/users/search", &args).await?));
            }
            Feed::Search(q, mode) => {
                params.push(("query", q));
                params.push((
                    "sort_order",
                    if *mode == SearchMode::Top {
                        "relevancy"
                    } else {
                        "recency"
                    },
                ));
                "/tweets/search/recent".into()
            }
            Feed::Inbox => {
                if !self.inbox {
                    return Err("Connect your inbox first.".into());
                }
                let mut args = vec![
                    ("max_results", "25"),
                    (
                        "chat_conversation.fields",
                        "id,group_name,unread,updated_at",
                    ),
                    ("expansions", "participant_ids"),
                    ("user.fields", USER_FIELDS),
                ];
                if let Some(next) = cursor {
                    args.push(("pagination_token", next));
                }
                let data = self.get("/chat/conversations", &args).await?;
                return Ok(decode::conversations(&data, &self.user_id));
            }
        };
        if let Some(next) = cursor {
            let key = if matches!(feed, Feed::Search(..) | Feed::Replies(_)) {
                "next_token"
            } else {
                "pagination_token"
            };
            params.push((key, next));
        }
        Ok(decode::timeline(&self.get(&path, &params).await?))
    }

    pub async fn profile(&self, username: &str) -> Result<User> {
        if let Some(session) = &self.website {
            return session.profile(username).await;
        }
        let data = self
            .get(
                &format!("/users/by/username/{username}"),
                &[("user.fields", USER_FIELDS)],
            )
            .await?;
        decode::user(&data["data"]).ok_or_else(|| "Account unavailable.".into())
    }

    pub async fn post(&self, id: &str) -> Result<Rc<Post>> {
        if let Some(session) = &self.website {
            return session.post(id).await;
        }
        let data = self.get(&format!("/tweets/{id}"), FIELDS).await?;
        decode::timeline(&data)
            .posts
            .pop()
            .ok_or_else(|| "Post unavailable or hidden.".into())
    }

    pub async fn follow(&self, id: &str, follow: bool) -> Result<Relationship> {
        if let Some(session) = &self.website {
            return session.follow(id, follow).await;
        }
        let path = format!("/users/{}/following", self.user_id);
        let data = if follow {
            self.write(&path, Some(json!({"target_user_id": id})))
                .await?
        } else {
            self.write(&format!("{path}/{id}"), None).await?
        };
        Ok(if data["data"]["pending_follow"] == true {
            Relationship::Pending
        } else if data["data"]["following"] == true {
            Relationship::Following
        } else {
            Relationship::Follow
        })
    }

    pub async fn toggle(&self, action: Action, id: &str, enabled: bool) -> Result<()> {
        if let Some(session) = &self.website {
            return session.toggle(action, id, enabled).await;
        }
        let name = match action {
            Action::Like => "likes",
            Action::Repost => "retweets",
            Action::Bookmark => "bookmarks",
        };
        let path = format!("/users/{}/{name}", self.user_id);
        if enabled {
            self.write(&path, Some(json!({"tweet_id": id}))).await?;
        } else {
            self.write(&format!("{path}/{id}"), None).await?;
        }
        Ok(())
    }

    pub async fn publish(
        &self,
        text: &str,
        photos: &[Media],
        reply_to: Option<&str>,
        quote: Option<&str>,
    ) -> Result<String> {
        if let Some(session) = &self.website {
            if !photos.is_empty() {
                return Err("Photo uploads are unavailable for website accounts.".into());
            }
            return session.publish(text, reply_to, quote).await;
        }
        let mut body = json!({});
        if !text.is_empty() {
            body["text"] = json!(text);
        }
        if let Some(id) = reply_to {
            body["reply"] = json!({ "in_reply_to_tweet_id": id });
        }
        if let Some(id) = quote {
            body["quote_tweet_id"] = json!(id);
        }
        let mut ids = Vec::new();
        for photo in photos {
            let (_, bytes) = photo
                .url
                .split_once(',')
                .ok_or_else(|| Error::from("Invalid photo."))?;
            let data = self
                .write(
                    "/media/upload",
                    Some(json!({"media":bytes, "media_category":"tweet_image"})),
                )
                .await?;
            let id = data["data"]["id"]
                .as_str()
                .ok_or_else(|| Error::from("Photo upload failed. Please try again."))?;
            ids.push(id.to_owned());
        }
        if !ids.is_empty() {
            body["media"] = json!({"media_ids":ids});
        }
        let result = self.write("/tweets", Some(body)).await?;
        result["data"]["id"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| Error::from("X did not confirm this post."))
    }
}
