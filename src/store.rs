//! The application owns long-running tasks. Navigating away from a row must not cancel a write.
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Duration,
};

use nsh_core::{platform::Appearance, prelude::*, storage::Storage};
use serde::{Deserialize, Serialize};

use crate::{
    api::Client,
    auth::{Auth, BUILT_IN_CLIENT, DEVELOPER_SIGN_IN},
    http::Error,
    model::*,
    sample,
};

mod actions;
mod compose;
mod reader;
mod web;
pub use compose::Draft;
pub use reader::Sheet as ReaderSheet;
pub use web::{Browser, ProfileState, WebState};

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    fn apply(self) {
        set_color_scheme(match self {
            Self::System => Appearance::System,
            Self::Light => Appearance::Light,
            Self::Dark => Appearance::Dark,
        });
    }
}

#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub client: String,
    pub preview: bool,
    pub theme: Theme,
    pub filters: Filters,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Panel {
    Account,
    Settings,
    Login,
    WebLogin,
    Compose,
    Menu,
    Viewer,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Starting,
    Welcome,
    Browsing,
}

#[derive(Clone, Default, PartialEq)]
pub struct Route {
    pub feed: Feed,
    pub profile: Option<User>,
    pub parent: Option<Rc<Post>>,
}

#[derive(Default)]
struct Cache {
    actions: HashMap<(String, Action), bool>,
    busy: HashSet<(String, Action)>,
    following: HashSet<String>,
    previous: Vec<(Route, ProfileTab, f32)>,
    // A live tab is reusable only after its first successful response. A newly
    // bookmarked post on its own isn't a complete first page of Bookmarks.
    tabs: HashMap<Feed, f32>,
    other_home_offset: f32,
    retry_append: bool,
}

#[derive(Clone, Copy)]
pub struct Store {
    owner: Owner,
    auth: Auth,
    cache: Stored<Cache>,
    pages: Signal<HashMap<Feed, Page>>,
    serial: Stored<u64>,
    login_serial: Stored<u64>,
    pub mode: Signal<Mode>,
    pub prefs: Signal<Preferences>,
    pub me: Signal<User>,
    pub inbox: Signal<bool>,
    pub signing: Signal<bool>,
    pub web_state: Signal<WebState>,
    pub web_reading: Stored<bool>,
    pub browser: Browser,
    verifying: Stored<Option<Rc<crate::site::Session>>>,
    pub profile_state: Signal<Option<ProfileState>>,
    pub route: Signal<Route>,
    pub profile_tab: Signal<ProfileTab>,
    pub ranked: Signal<bool>,
    pub query: Signal<String>,
    pub panel: Signal<Option<Panel>>,
    pub selected: Signal<Option<Rc<Post>>>,
    pub image_index: Signal<usize>,
    pub loading: Signal<bool>,
    pub error: Signal<String>,
    pub toast: Signal<String>,
    toast_id: Stored<u64>,
    pub undo: Signal<Option<String>>,
    pub list: ElementRef,
    pub offset: Stored<f32>,
    pub draft: Draft,
    relations: Signal<HashMap<String, Relationship>>,
}

impl Store {
    pub fn new() -> Self {
        Self::with_browser(Browser::new())
    }

    pub(crate) fn with_browser(browser: Browser) -> Self {
        let store = Self {
            owner: Owner::current(),
            auth: Auth::new(),
            cache: stored(Cache::default()),
            pages: signal(HashMap::new()),
            serial: stored(0),
            login_serial: stored(0),
            mode: signal(Mode::Starting),
            prefs: signal(Preferences::default()),
            me: signal(sample::guest()),
            inbox: signal(false),
            signing: signal(false),
            web_state: signal(WebState::Opening),
            web_reading: stored(false),
            browser,
            verifying: stored(None),
            profile_state: signal(None),
            route: signal(Route::default()),
            profile_tab: signal(ProfileTab::default()),
            ranked: signal(false),
            query: signal(String::new()),
            panel: signal(None),
            selected: signal(None),
            image_index: signal(0),
            loading: signal(false),
            error: signal(String::new()),
            toast: signal(String::new()),
            toast_id: stored(0),
            undo: signal(None),
            list: element_ref(),
            offset: stored(0.),
            draft: Draft::new(),
            relations: signal(HashMap::new()),
        };
        on_back_press(move || store.back());
        store.task(async move {
            store.restore().await;
            if !DEVELOPER_SIGN_IN {
                return;
            }
            loop {
                // Listen to launch URLs as well as callbacks delivered to a running process.
                let url = next_url_scheme_open().await;
                if store.signing.get() && store.auth.pending() {
                    store.authorized(&url).await;
                }
            }
        });
        store
    }

    pub fn task(self, f: impl Future<Output = ()> + 'static) {
        self.owner.run(|| {
            spawn(async move {
                f.await;
                // A local vault failure does not undo a server-confirmed action.
                if self.auth.save_rotation().await.is_err() {
                    self.notify(
                        "Couldn’t save the renewed session. You may need to sign in again.",
                    );
                }
            });
        });
    }

    pub fn notify(self, message: impl Into<String>) {
        let id = self.toast_id.replace(self.toast_id.get() + 1) + 1;
        self.undo.set(None);
        self.toast.set(message.into());
        self.owner.run(|| {
            set_timeout(Duration::from_secs(4), move || {
                if self.toast_id.get() == id {
                    self.toast.set(String::new());
                    self.undo.set(None);
                }
            });
        });
    }

    pub fn live(self) -> bool {
        self.read_only() || self.me.with(|me| me.id != "me")
    }

    pub fn read_only(self) -> bool {
        self.profile_state.with(Option::is_some)
    }

    pub fn client_id(self) -> String {
        BUILT_IN_CLIENT
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| self.prefs.with(|p| p.client.clone()))
    }

    fn save(self, key: &str, value: &impl Serialize) {
        if serde_json::to_string(value)
            .ok()
            .and_then(|s| Storage::set_item(key, s).ok())
            .is_none()
        {
            self.notify("Could not save changes on this device.");
        }
    }

    pub fn settings(self, update: impl FnOnce(&mut Preferences)) {
        self.prefs.update(update);
        let prefs = self.prefs.get_untracked();
        self.save("settings", &prefs);
        prefs.theme.apply();
    }

    async fn restore(self) {
        if let Err(e) = crate::site::login::recover().await {
            self.notify(e.to_string());
        }
        if let Some(saved) = Storage::get_item("settings") {
            match serde_json::from_str::<Preferences>(&saved) {
                Ok(prefs) => {
                    prefs.theme.apply();
                    self.prefs.set(prefs);
                }
                Err(_) => self.notify("Could not restore your saved settings."),
            }
        }
        if crate::site::login::saved() {
            self.mode.set(Mode::Welcome);
            if crate::site::login::prefer_native() {
                self.native_login();
            } else {
                self.open_site();
            }
            return;
        }
        match self.auth.restore(&self.client_id()).await {
            Ok(Some(client)) if self.client_id().is_empty() => self.settings(|p| p.client = client),
            Err(e) => self.notify(e.to_string()),
            _ => {}
        }
        if self.auth.account().is_some() {
            self.connected(false);
        } else if self.prefs.with(|p| p.preview) {
            self.preview();
        } else {
            self.mode.set(Mode::Welcome);
        }
        if self.auth.pending() {
            self.signing.set(true);
            self.panel.set(Some(Panel::Login));
        }
    }

    fn reset(self, me: User, posts: Vec<Rc<Post>>) {
        self.cache.replace(Cache::default());
        self.pages.set(HashMap::from([(
            Feed::Home,
            Page {
                posts,
                ..Page::default()
            },
        )]));
        self.me.set(me);
        self.relations.set(HashMap::new());
        self.ranked.set(false);
        self.query.set(String::new());
        self.selected.set(None);
        self.draft.clear(false);
        self.navigate(Route::default(), ProfileTab::Posts, 0.);
    }

    pub fn preview(self) {
        if self.live() || self.signing.get() {
            return;
        }
        let posts = Storage::get_item("offline")
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(sample::timeline);
        self.reset(sample::guest(), posts);
        self.settings(|p| p.preview = true);
        self.mode.set(Mode::Browsing);
    }

    fn save_offline(self) {
        if !self.live() {
            self.pages.with_untracked(|pages| {
                if let Some(home) = pages.get(&Feed::Home) {
                    self.save("offline", &home.posts);
                }
            });
        }
    }

    pub fn login(self, client: String, inbox: bool) {
        if !DEVELOPER_SIGN_IN || self.signing.get() || self.website() || self.live() && !inbox {
            return;
        }
        self.panel.set(Some(Panel::Login));
        let client = client.trim().to_owned();
        if client.is_empty() {
            return;
        }
        self.signing.set(true);
        let serial = self.login_serial.get();
        self.task(async move {
            let result = self.auth.begin(&client, inbox).await;
            if serial != self.login_serial.get() {
                return;
            }
            match result {
                Ok(url) => {
                    if self.client_id() != client {
                        self.settings(|p| p.client = client);
                    }
                    if !open_url(url).await
                        && self.login_serial.get() == serial
                        && self.signing.get()
                    {
                        self.close();
                        self.notify("Could not open the browser.");
                    }
                }
                Err(e) => {
                    self.signing.set(false);
                    self.notify(e.to_string());
                }
            }
        });
    }

    async fn authorized(self, callback: &str) {
        let serial = self.login_serial.get();
        let result = self.auth.finish(callback).await;
        if self.login_serial.get() != serial {
            return;
        }
        match result {
            Ok(inbox) => {
                self.signing.set(false);
                self.connected(inbox);
            }
            Err(e) => {
                self.close();
                self.notify(e.to_string());
            }
        }
    }

    fn connected(self, open_inbox: bool) {
        let Some((me, inbox)) = self.auth.account() else {
            return;
        };
        self.inbox.set(inbox);
        self.panel.set(None);
        if self.prefs.with(|p| p.preview) {
            self.settings(|p| p.preview = false);
        }
        let changed = self.me.with(|user| user.id != me.id);
        if changed {
            self.reset(me, Vec::new());
        } else {
            self.me.set(me);
        }
        self.mode.set(Mode::Browsing);
        if open_inbox {
            self.tab(Feed::Inbox);
        } else if changed {
            self.load(false);
        }
    }

    pub fn logout(self, expired: bool) {
        if self.read_only() {
            self.leave_native(expired);
            return;
        }
        self.serial.with(|s| *s += 1);
        self.login_serial.with(|s| *s += 1);
        self.task(async move {
            if let Err(e) = self.auth.logout().await {
                self.notify(e.to_string());
                self.loading.set(false);
                return;
            }
            self.signing.set(false);
            self.inbox.set(false);
            self.settings(|p| p.preview = false);
            self.reset(sample::guest(), Vec::new());
            self.mode.set(Mode::Welcome);
            if expired {
                self.notify(Error::Expired.to_string());
            }
        });
    }

    fn failure(self, error: Error) {
        match error {
            Error::Expired => self.logout(true),
            Error::Cancelled => {}
            other => self.notify(other.to_string()),
        }
    }

    // A response for an old screen cannot change the current screen. A
    // revoked session, however, applies to every screen of the same account.
    fn current_response<T>(self, account: u64, screen: u64, result: &Result<T, Error>) -> bool {
        if account != self.auth.generation() {
            return false;
        }
        if screen == self.serial.get() {
            return true;
        }
        if matches!(result, Err(Error::Expired)) {
            self.logout(true);
        }
        false
    }

    pub fn key(self) -> Feed {
        self.route.with(|r| r.feed.clone())
    }

    fn feed_key(self, feed: &Feed) -> Feed {
        if *feed == Feed::Home && self.website() && self.ranked.get() {
            Feed::ForYou
        } else {
            feed.clone()
        }
    }

    pub fn page(self) -> Page {
        let key = self.feed_key(&self.key());
        if self.live() {
            return self
                .pages
                .with(|p| p.get(&key).cloned().unwrap_or_default());
        }
        let mut page = self
            .pages
            .with(|p| p.get(&Feed::Home).cloned().unwrap_or_default());
        match key {
            Feed::Home | Feed::ForYou => {}
            Feed::Search(q, SearchMode::People) => {
                let mut ids = HashSet::new();
                let q = q.to_lowercase();
                page.people = page
                    .posts
                    .iter()
                    .map(|post| &post.author)
                    .filter(|user| {
                        !q.is_empty()
                            && ids.insert(user.id.clone())
                            && format!("{} @{}", user.name, user.username)
                                .to_lowercase()
                                .contains(&q)
                    })
                    .cloned()
                    .collect();
                page.posts.clear();
            }
            Feed::Search(q, _) => {
                let q = q.to_lowercase();
                page.posts.retain(|p| {
                    !q.is_empty()
                        && format!("{} {} @{}", p.text, p.author.name, p.author.username)
                            .to_lowercase()
                            .contains(&q)
                });
            }
            Feed::Mentions => page.posts.retain(|p| p.text.contains("@alexreed")),
            Feed::Bookmarks => page.posts.retain(|p| p.saved),
            Feed::Profile(id) => page.posts.retain(|p| p.author.id == id),
            Feed::Replies(id) => page.posts.retain(|p| p.reply_to.as_deref() == Some(&id)),
            Feed::Inbox => page.posts.clear(),
        }
        page
    }

    pub fn rows(self) -> Vec<Rc<Post>> {
        let mut rows = self.page().posts;
        let key = self.key();
        let tab = self.profile_tab.get();
        self.prefs.with(|p| {
            rows.retain(|post| {
                p.filters.allows(post)
                    && (!matches!(key, Feed::Profile(_))
                        || match tab {
                            ProfileTab::Posts => post.reply_to.is_none(),
                            ProfileTab::Replies => post.reply_to.is_some(),
                            ProfileTab::Media => !post.media.is_empty(),
                        })
            })
        });
        if (key == Feed::Home && self.ranked.get() && !self.website())
            || (!self.live() && matches!(key, Feed::Search(_, SearchMode::Top)))
        {
            rows.sort_by_key(|p| std::cmp::Reverse(p.likes.saturating_add(p.reposts)));
        }
        rows
    }

    fn merge(self, key: Feed, mut page: Page, append: bool) {
        let bookmarks = key == Feed::Bookmarks;
        self.cache.with(|cache| {
            if matches!(
                key,
                Feed::Home | Feed::ForYou | Feed::Mentions | Feed::Inbox | Feed::Bookmarks
            ) {
                cache.tabs.entry(key.clone()).or_default();
            }
            for post in &mut page.posts {
                if bookmarks {
                    cache
                        .actions
                        .insert((post.id.clone(), Action::Bookmark), true);
                }
                for action in [Action::Like, Action::Repost, Action::Bookmark] {
                    if let Some(&value) = cache.actions.get(&(post.id.clone(), action)) {
                        let post = Rc::make_mut(post);
                        match action {
                            Action::Like => post.liked = value,
                            Action::Repost => post.reposted = value,
                            Action::Bookmark => post.saved = value,
                        }
                    }
                }
            }
        });
        self.pages.update(|pages| {
            if bookmarks {
                let ids = page
                    .posts
                    .iter()
                    .map(|p| p.id.as_str())
                    .collect::<HashSet<_>>();
                for post in pages.values_mut().flat_map(|p| p.posts.iter_mut()) {
                    if ids.contains(post.id.as_str()) {
                        Rc::make_mut(post).saved = true;
                    }
                }
            }
            if !append {
                pages.remove(&key);
            }
            pages.entry(key).or_default().extend(page);
        });
    }

    pub fn load(self, append: bool) {
        let key = self.feed_key(&self.key());
        // Before X confirms a viewer the only available reads are the two
        // Home feeds. This path cannot construct an account or a write client.
        let pending = if self.read_only() {
            if !matches!(key, Feed::Home | Feed::ForYou) {
                return;
            }
            self.verifying.get()
        } else {
            None
        };
        let client = Client::from_auth(self.auth);
        if pending.is_none() && client.is_none() {
            return;
        }
        if matches!(&key, Feed::Search(q, _) if q.is_empty())
            || key == Feed::Inbox && !self.inbox.get()
        {
            return;
        }
        let next = append.then(|| self.page().next).flatten();
        if self.loading.get() || append && next.is_none() {
            return;
        }
        let request = self.serial.get();
        let account = self.auth.generation();
        let login = self.login_serial.get();
        self.loading.set(true);
        self.error.set(String::new());
        self.task(async move {
            let result = if let Some(session) = pending {
                let result = session.page(&key, next.as_deref()).await;
                // Verification can promote this same session while a page
                // loads. A sign-out or a new sign-in always changes login.
                if login != self.login_serial.get() {
                    return;
                }
                if request != self.serial.get() {
                    if matches!(result, Err(Error::Expired)) {
                        self.logout(true);
                    }
                    return;
                }
                result
            } else if let Some(client) = client {
                let result = client.page(&key, next.as_deref()).await;
                if !self.current_response(account, request, &result) {
                    return;
                }
                result
            } else {
                return;
            };
            match result {
                Ok(mut page) => {
                    if next.is_some() && page.next == next {
                        page.next = None;
                    }
                    self.merge(key, page, append);
                }
                Err(e @ (Error::Expired | Error::Cancelled)) => self.failure(e),
                Err(e) => {
                    self.cache.with(|cache| cache.retry_append = append);
                    self.error.set(e.to_string());
                }
            }
            self.loading.set(false);
        });
    }

    pub fn more(self) {
        if self.error.with(String::is_empty)
            && (!self.rows().is_empty()
                || matches!(
                    self.key(),
                    Feed::Search(_, SearchMode::People) | Feed::Inbox
                ))
        {
            self.load(true);
        }
    }

    pub fn retry(self) {
        self.load(self.cache.with(|cache| cache.retry_append));
    }

    pub fn top(self) {
        self.list.scroll_to_offset(px(0.), true);
    }

    pub fn home_order(self, ranked: bool) {
        if self.ranked.get() == ranked {
            self.top();
            self.load(false);
            return;
        }
        if self.website() {
            let before = self.feed_key(&Feed::Home);
            self.ranked.set(ranked);
            let after = self.feed_key(&Feed::Home);
            let position = self.cache.with(|cache| {
                if let Some(pos) = cache.tabs.get_mut(&before) {
                    *pos = self.offset.get();
                }
                cache.tabs.get(&after).copied()
            });
            self.navigate(
                Route::default(),
                ProfileTab::Posts,
                position.unwrap_or_default(),
            );
            if position.is_none() {
                self.load(false);
            }
            return;
        }
        let offset = self
            .cache
            .with(|cache| std::mem::replace(&mut cache.other_home_offset, self.offset.get()));
        self.ranked.set(ranked);
        self.restore_scroll(offset);
    }

    fn navigate(self, route: Route, tab: ProfileTab, offset: f32) {
        dismiss_keyboard();
        self.serial.with(|s| *s += 1);
        self.loading.set(false);
        self.error.set(String::new());
        self.panel.set(None);
        self.profile_tab.set(tab);
        self.route.set(route);
        self.restore_scroll(offset);
    }

    fn restore_scroll(self, offset: f32) {
        self.offset.replace(offset);
        let serial = self.serial.get();
        self.owner.run(|| {
            set_timeout(Duration::from_millis(17), move || {
                if self.serial.get() == serial {
                    self.list.scroll_to_offset(px(offset), false);
                }
            });
        });
    }

    pub fn tab(self, feed: Feed) {
        if self.read_only() && feed != Feed::Home {
            self.notify("Only Home is available until X confirms your profile.");
            return;
        }
        let current = self.key();
        let saved = self.cache.with(|cache| {
            // A tap on the navigation bar from a thread leaves its underlying tab.
            let (base, offset) = cache
                .previous
                .first()
                .map_or((&current, self.offset.get()), |(route, _, offset)| {
                    (&route.feed, *offset)
                });
            if let Some(position) = cache.tabs.get_mut(&self.feed_key(base)) {
                *position = offset;
            } else if !self.live() && matches!(base, Feed::Home | Feed::Mentions | Feed::Bookmarks)
            {
                cache.tabs.insert(base.clone(), offset);
            }
            cache.previous.clear();
            cache.tabs.get(&self.feed_key(&feed)).copied()
        });
        if let Feed::Search(q, _) = &feed {
            self.query.set(q.to_owned());
        }
        self.navigate(
            Route {
                feed,
                ..Route::default()
            },
            ProfileTab::Posts,
            saved.unwrap_or_default(),
        );
        if saved.is_none() {
            self.load(false);
        }
    }

    pub fn search(self, value: &str, mode: SearchMode) {
        self.tab(Feed::Search(value.trim().to_owned(), mode));
    }

    fn push(self, route: Route) {
        let previous = (self.route.get(), self.profile_tab.get(), self.offset.get());
        self.cache.with(|cache| cache.previous.push(previous));
        self.navigate(route, ProfileTab::Posts, 0.);
        self.load(false);
    }

    pub fn profile(self, user: User) {
        self.push(Route {
            feed: Feed::Profile(user.id.clone()),
            profile: Some(user),
            parent: None,
        });
    }

    pub fn thread(self, post: Rc<Post>) {
        self.push(Route {
            feed: Feed::Replies(post.id.clone()),
            parent: Some(post),
            profile: None,
        });
    }

    pub fn close(self) {
        dismiss_keyboard();
        if self.panel.get() == Some(Panel::WebLogin) {
            self.stop_web();
            self.web_state.set(WebState::Opening);
        }
        if self.panel.get() == Some(Panel::Compose) {
            self.draft.clear(false);
        }
        if self.panel.get() == Some(Panel::Login) && self.signing.get() {
            self.signing.set(false);
            self.login_serial.with(|s| *s += 1);
            self.task(async move {
                if let Err(e) = self.auth.cancel().await {
                    self.notify(e.to_string());
                }
            });
        }
        self.panel.set(None);
        self.selected.set(None);
    }

    pub fn back(self) -> bool {
        if self.panel.get() == Some(Panel::WebLogin) && self.browser.browsing.get() {
            return self.browser.back();
        }
        if self.panel.get() == Some(Panel::Compose) {
            self.cancel_compose();
            return true;
        }
        if self.panel.get().is_some() {
            self.close();
        } else if let Some((route, tab, offset)) = self.cache.with(|cache| cache.previous.pop()) {
            self.navigate(route, tab, offset);
        } else if matches!(self.key(), Feed::Search(q,_) if !q.is_empty()) {
            self.search("", SearchMode::Top);
        } else if self.key() != Feed::Home {
            self.tab(Feed::Home);
        } else {
            return false;
        }
        true
    }
}
