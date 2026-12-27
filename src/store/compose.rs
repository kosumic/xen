use base64::{Engine as _, engine::general_purpose::STANDARD};
use nsh_core::{picker::PickRequest, prelude::*};
use std::rc::Rc;

use super::{Panel, Route, Store};
use crate::{api::Client, model::*};

#[derive(Clone, Copy)]
pub struct Draft {
    pub text: Signal<String>,
    pub photos: Signal<Vec<Media>>,
    pub quote: Signal<bool>,
    pub picking: Signal<bool>,
    pub sending: Signal<bool>,
    serial: Stored<u64>,
}

impl Draft {
    pub(super) fn new() -> Self {
        Self {
            text: signal(String::new()),
            photos: signal(vec![]),
            quote: signal(false),
            picking: signal(false),
            sending: signal(false),
            serial: stored(0),
        }
    }

    pub(super) fn clear(self, quote: bool) {
        self.serial.with(|s| *s += 1);
        self.picking.set(false);
        self.sending.set(false);
        self.text.set(String::new());
        self.photos.set(Vec::new());
        self.quote.set(quote);
    }

    pub fn remaining(self) -> i32 {
        280 - self.text.with(|s| post_length(s))
    }

    pub fn valid(self) -> bool {
        !self.picking.get()
            && !self.sending.get()
            && self.remaining() >= 0
            && (self.quote.get()
                || !self.photos.with(Vec::is_empty)
                || self.text.with(|s| !s.trim().is_empty()))
    }
}

impl Store {
    pub fn compose(self, selected: Option<Rc<Post>>, quote: bool) {
        if self.read_only() {
            return;
        }
        self.draft.clear(quote);
        self.selected.set(selected);
        self.panel.set(Some(Panel::Compose));
    }

    pub fn cancel_compose(self) {
        let draft = self.draft;
        if draft.sending.get() {
            return;
        }
        if draft.photos.with(Vec::is_empty) && draft.text.with(|text| text.trim().is_empty()) {
            self.close();
            return;
        }
        let serial = draft.serial.get();
        self.task(async move {
            let answer = nsh_base::alert_dialog()
                .title("Discard this post?")
                .description("Your text and attachments will be lost.")
                .cancel("keep", "Keep editing")
                .destructive("discard", "Discard")
                .close_on_escape(true)
                .close_on_backdrop_press(true)
                .show()
                .await;
            if draft.serial.get() == serial
                && !draft.sending.get()
                && answer.is_ok_and(|choice| choice.action.as_deref() == Some("discard"))
            {
                self.close();
            }
        });
    }

    pub fn pick(self) {
        let draft = self.draft;
        let limit = 4_usize.saturating_sub(draft.photos.with(Vec::len));
        if limit == 0 || draft.picking.get() || draft.sending.get() {
            return;
        }
        let serial = draft.serial.get();
        draft.picking.set(true);
        self.task(async move {
            let mut request = PickRequest::new(limit > 1, limit as u32);
            request.max_dimension = Some(DevicePixels(1600));
            request.quality = Some(Percentage(0.88));
            let files = pick_images(request).await;
            if draft.serial.get() != serial {
                return;
            }
            for file in files.into_iter().take(limit) {
                if !matches!(
                    file.mime.as_str(),
                    "image/jpeg" | "image/png" | "image/webp"
                ) || file.len > 5_000_000
                    || file.data.bytes().is_empty()
                {
                    self.notify("Choose a JPG, PNG or WebP photo up to 5 MB.");
                    continue;
                }
                let ratio = (file.size.height.0 > 0)
                    .then(|| file.size.width.0 as f32 / file.size.height.0 as f32);
                let url = format!(
                    "data:{};base64,{}",
                    file.mime,
                    STANDARD.encode(file.data.bytes())
                );
                draft.photos.update(|photos| {
                    photos.push(Media {
                        url: url.into(),
                        ratio,
                        ..Media::default()
                    })
                });
            }
            draft.picking.set(false);
        });
    }

    pub fn publish(self) {
        let draft = self.draft;
        if self.read_only() || !draft.valid() {
            return;
        }
        let serial = draft.serial.get();
        let generation = self.auth.generation();
        let selected = self.selected.get();
        let (parent, quote) = if draft.quote.get() {
            (None, selected)
        } else {
            (selected, None)
        };
        let text = draft.text.get().trim().to_owned();
        let media = draft.photos.get();
        draft.sending.set(true);
        self.task(async move {
            let reply_to = parent.as_ref().map(|p| p.id.clone());
            let result = if let Some(client) = Client::from_auth(self.auth) {
                client
                    .publish(
                        &text,
                        &media,
                        reply_to.as_deref(),
                        quote.as_ref().map(|p| p.id.as_str()),
                    )
                    .await
            } else {
                Ok(format!("local{}", now()))
            };
            if draft.serial.get() != serial || self.auth.generation() != generation {
                return;
            }
            draft.sending.set(false);
            let id = match result {
                Ok(id) => id,
                Err(e) => {
                    self.failure(e);
                    return;
                }
            };
            let post = Rc::new(Post {
                id,
                text,
                media,
                quote,
                reply_to,
                created: now(),
                author: self.me.get(),
                ..Post::default()
            });
            self.pages.update(|pages| {
                pages
                    .entry(Feed::Home)
                    .or_default()
                    .posts
                    .insert(0, post.clone());
                if self.live() {
                    if let Some(profile) = pages.get_mut(&Feed::Profile(post.author.id.clone())) {
                        profile.posts.insert(0, post.clone());
                    }
                    if let Some(parent) = &parent {
                        pages
                            .entry(Feed::Replies(parent.id.clone()))
                            .or_default()
                            .posts
                            .insert(0, post.clone());
                    }
                }
            });
            self.close();
            if let Some(parent) = parent {
                self.patch(&parent.id, |p| p.replies += 1);
            } else {
                self.cache.with(|c| c.previous.clear());
                self.ranked.set(false);
                self.navigate(Route::default(), ProfileTab::Posts, 0.);
            }
            self.save_offline();
            self.notify(if self.live() {
                "Post sent"
            } else {
                "Saved on this device"
            });
        });
    }
}
