use nsh_core::{element::ClipboardWrite, prelude::*};
use nsh_extra::share::{self, ShareRequest};
use regex::Regex;
use std::{rc::Rc, sync::LazyLock};

use super::{Panel, ReaderSheet, Store};
use crate::{api::Client, http::Error, model::*};

impl Store {
    pub fn select(self, panel: Panel, post: Rc<Post>) {
        self.selected.set(Some(post));
        self.panel.set(Some(panel));
    }

    pub fn view_media(self, post: Rc<Post>, index: usize) {
        self.image_index.set(index);
        if self.browser.in_reader() {
            self.browser
                .reader
                .sheet
                .set(Some(ReaderSheet::Photos(post)));
        } else {
            self.select(Panel::Viewer, post);
        }
    }

    pub fn close_media(self) {
        if self.browser.in_reader() {
            self.browser.reader.sheet.set(None);
        } else {
            self.close();
        }
    }

    pub fn slide(self, delta: f32) {
        if delta.abs() < 55. {
            return;
        }
        let media = if self.panel.get() == Some(Panel::Viewer) {
            self.selected.get()
        } else if let Some(ReaderSheet::Photos(post)) = self.browser.reader.sheet.get() {
            Some(post)
        } else {
            None
        };
        if let Some(post) = media {
            let count = post.media.len();
            let index = self.image_index.get();
            if delta < 0. && index + 1 < count {
                self.image_index.set(index + 1);
            }
            if delta > 0. && index > 0 {
                self.image_index.set(index - 1);
            }
        } else if self.key() == Feed::Home && self.panel.get().is_none() {
            if delta > 0. && self.ranked.get() {
                self.panel.set(Some(Panel::Account));
            } else if (delta > 0.) != self.ranked.get() {
                self.home_order(delta > 0.);
            }
        }
    }

    pub fn hide(self, post: &Post) {
        self.settings(|p| {
            p.filters.hidden.insert(post.id.clone());
        });
        self.close();
        if self.key() == Feed::Replies(post.id.clone()) {
            self.back();
        }
        self.notify("Post hidden");
        self.undo.set(Some(post.id.clone()));
    }

    pub fn undo_hide(self) {
        if let Some(id) = self.undo.get() {
            self.settings(|p| {
                p.filters.hidden.remove(&id);
            });
            self.notify("Post restored");
        }
    }

    pub fn mute(self, post: &Post) {
        let name = format!("@{}", post.author.username);
        self.settings(|p| {
            let words = &mut p.filters.words;
            if !words
                .split(',')
                .any(|s| s.trim().eq_ignore_ascii_case(&name))
            {
                if !words.is_empty() {
                    words.push_str(", ");
                }
                words.push_str(&name);
            }
        });
        self.close();
        if self.key() == Feed::Replies(post.id.clone()) {
            self.back();
        }
        self.notify(format!("{name} muted"));
    }

    pub fn copy(self, value: String) {
        self.task(async move {
            if matches!(set_clipboard_text(value).await, ClipboardWrite::Failed) {
                self.notify("Could not copy to clipboard.");
            } else {
                self.notify("Copied to clipboard");
            }
        });
    }

    pub fn share(self, post: &Post) {
        let live = self.live() || self.browser.in_reader();
        let content = if live {
            post.url()
        } else if !post.text.is_empty() {
            post.text.clone()
        } else {
            format!("Post by @{}", post.author.username)
        };
        self.task(async move {
            if !share::available().await {
                self.copy(content);
                return;
            }
            let request = if live {
                ShareRequest::new().url(content)
            } else {
                ShareRequest::new().text(content)
            };
            if share::show(request).await.is_err() {
                self.notify("Could not share this post.");
            }
        });
    }

    pub fn external(self, url: String) {
        self.task(async move {
            if !url.starts_with("https://") || !open_url(url).await {
                self.notify("Could not open link.");
            }
        });
    }

    pub fn open_link(self, text: &str) {
        static HANDLE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"(?i)^(?:@|https://(?:www\.)?(?:x|twitter)\.com/)([a-z0-9_]{1,15})/?(?:\?.*)?$",
            )
            .unwrap()
        });
        static STATUS: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)^https://(?:www\.)?(?:x|twitter)\.com/(?:i/web|\w+)/status/(\d+)")
                .unwrap()
        });
        let request = self.serial.get();
        let account = self.auth.generation();
        let client = Client::from_auth(self.auth);
        if text.starts_with('#') {
            self.search(text, SearchMode::Top);
        } else if let Some(m) = HANDLE.captures(text) {
            let name = m[1].to_string();
            let local = self.pages.with(|pages| {
                let users = pages
                    .values()
                    .flat_map(|p| &p.posts)
                    .map(|post| &post.author);
                let me = self.me.get();
                std::iter::once(&me)
                    .chain(users)
                    .find(|u| u.username.eq_ignore_ascii_case(&name))
                    .cloned()
            });
            self.task(async move {
                let result = match (local, client) {
                    (Some(user), _) => Ok(user),
                    (_, Some(api)) => api.profile(&name).await,
                    _ => Err(Error::from("Account unavailable offline.")),
                };
                if self.current_response(account, request, &result) {
                    match result {
                        Ok(user) => self.profile(user),
                        Err(e) => self.failure(e),
                    }
                }
            });
        } else if let (Some(m), Some(api)) = (STATUS.captures(text), client) {
            let id = m[1].to_string();
            let cached = self.pages.with(|pages| {
                pages
                    .values()
                    .flat_map(|p| &p.posts)
                    .find(|p| p.id == id)
                    .cloned()
            });
            self.task(async move {
                let result = match cached {
                    Some(post) => Ok(post),
                    None => api.post(&id).await,
                };
                if !self.current_response(account, request, &result) {
                    return;
                }
                match result {
                    Ok(post) if self.prefs.with(|p| p.filters.allows(&post)) => self.thread(post),
                    Ok(_) => self.notify("Post unavailable or hidden."),
                    Err(e) => self.failure(e),
                }
            });
        } else {
            self.external(text.to_owned());
        }
    }

    pub fn relationship(self, user: &User) -> Relationship {
        self.relations
            .with(|r| r.get(&user.id).copied())
            .unwrap_or_else(|| user.relationship())
    }

    pub fn follow(self, user: &User) {
        if self.read_only() {
            return;
        }
        let id = user.id.clone();
        if self.me.with(|me| me.id == id)
            || !self.cache.with(|cache| cache.following.insert(id.clone()))
        {
            return;
        }
        let status = self.relationship(user);
        let username = user.username.clone();
        let generation = self.auth.generation();
        self.task(async move {
            let enable = status == Relationship::Follow;
            if !enable {
                let label = if status == Relationship::Pending {
                    "Cancel request"
                } else {
                    "Unfollow"
                };
                let confirm = nsh_base::alert_dialog()
                    .title(format!("{label} @{username}?"))
                    .cancel("keep", "Keep")
                    .destructive("remove", label)
                    .show()
                    .await;
                if generation != self.auth.generation() {
                    return;
                }
                if !confirm.is_ok_and(|r| r.action.as_deref() == Some("remove")) {
                    self.cache.with(|c| c.following.remove(&id));
                    return;
                }
            }
            let result = if let Some(client) = Client::from_auth(self.auth) {
                client.follow(&id, enable).await
            } else if enable {
                Ok(Relationship::Following)
            } else {
                Ok(Relationship::Follow)
            };
            if generation != self.auth.generation() {
                return;
            }
            self.cache.with(|c| c.following.remove(&id));
            match result {
                Ok(status) => self.relations.update(|r| {
                    r.insert(id, status);
                }),
                Err(e) => self.failure(e),
            }
        });
    }

    pub(super) fn patch(self, id: &str, apply: impl Fn(&mut Post)) {
        let change = |post: &mut Rc<Post>| {
            if post.id == id {
                apply(Rc::make_mut(post));
            }
        };
        self.pages.update(|pages| {
            for post in pages.values_mut().flat_map(|p| p.posts.iter_mut()) {
                change(post);
            }
        });
        self.route.update(|r| {
            if let Some(post) = &mut r.parent {
                change(post);
            }
        });
        self.cache.with(|cache| {
            for (route, _, _) in &mut cache.previous {
                if let Some(post) = &mut route.parent {
                    change(post);
                }
            }
        });
        self.selected.update(|selected| {
            if let Some(post) = selected {
                change(post);
            }
        });
        self.save_offline();
    }

    pub fn toggle(self, post: Rc<Post>, action: Action) {
        if self.read_only() {
            return;
        }
        let key = (post.id.clone(), action);
        if !self.cache.with(|c| c.busy.insert(key.clone())) {
            return;
        }
        let enabled = !post.active(action);
        let generation = self.auth.generation();
        let change = move |enabled| {
            self.cache.with(|c| {
                c.actions.insert(key.clone(), enabled);
            });
            self.patch(&key.0, |p| p.apply(action, enabled));
        };
        change(enabled);
        self.task(async move {
            let result = if let Some(client) = Client::from_auth(self.auth) {
                client.toggle(action, &post.id, enabled).await
            } else {
                Ok(())
            };
            if self.auth.generation() != generation {
                return;
            }
            self.cache
                .with(|c| c.busy.remove(&(post.id.clone(), action)));
            if let Err(e) = result {
                change(!enabled);
                self.failure(e);
            } else if action == Action::Bookmark {
                if self.live() {
                    self.pages.update(|pages| {
                        let posts = &mut pages.entry(Feed::Bookmarks).or_default().posts;
                        posts.retain(|p| p.id != post.id);
                        if enabled {
                            let mut saved = post.clone();
                            Rc::make_mut(&mut saved).saved = true;
                            posts.insert(0, saved);
                        }
                    });
                }
                self.notify(if enabled {
                    "Added to Bookmarks"
                } else {
                    "Bookmark removed"
                });
            }
        });
    }
}
