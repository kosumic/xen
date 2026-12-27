//! Native presentation of the articles rendered by X in this WebView.
//! The only way to request more or switch tabs is a gesture in the reader.
use super::{Panel, Store, WebState};
use crate::{
    model::Post,
    site::{
        login,
        reader::{self, Request, Response, Row},
    },
};
use nsh_core::prelude::*;
use std::{rc::Rc, time::Duration};

#[derive(Clone, PartialEq)]
pub enum Sheet {
    Options,
    Post(Rc<Post>),
    Photos(Rc<Post>),
}

#[derive(Clone, Copy)]
pub struct Reader {
    pub rows: Signal<Vec<Row>>,
    pub ranked: Signal<Option<bool>>,
    pub automatic: Stored<bool>,
    pub paused: Signal<bool>,
    pub document: reader::Document,
    pub visible: Signal<bool>,
    pub busy: Signal<bool>,
    pub sheet: Signal<Option<Sheet>>,
    pub list: ElementRef,
    pub stalled: Signal<bool>,
    epoch: Stored<u64>,
    checking: Stored<bool>,
    failures: Stored<u8>,
}

impl Reader {
    pub fn new() -> Self {
        Self {
            rows: signal(Vec::new()),
            ranked: signal(None),
            automatic: stored(false),
            paused: signal(false),
            document: reader::Document::new(),
            visible: signal(false),
            busy: signal(false),
            sheet: signal(None),
            list: element_ref(),
            stalled: signal(false),
            epoch: stored(0),
            checking: stored(false),
            failures: stored(0),
        }
    }

    pub fn clear(self) {
        self.epoch.with(|epoch| *epoch += 1);
        self.document.cancel();
        self.failures.replace(0);
        self.checking.replace(false);
        self.busy.set(false);
        self.sheet.set(None);
        self.visible.set(false);
        self.ranked.set(None);
        self.stalled.set(false);
        self.rows.set(Vec::new());
    }

    pub fn back(self) -> bool {
        if self.sheet.get().is_some() {
            self.sheet.set(None);
            true
        } else if !self.automatic.get() {
            self.clear();
            true
        } else {
            // Android backgrounds Home instead of revealing sign-in history.
            false
        }
    }

    fn append(self, items: Vec<Row>) -> bool {
        let mut added = false;
        self.rows.update(|rows| {
            for incoming in items {
                if let Some(old) = rows.iter_mut().find(|r| r.post.id == incoming.post.id) {
                    *old = incoming;
                } else {
                    rows.push(incoming);
                    added = true;
                }
            }
            // Keep a bounded window in memory. No posts go to preferences.
            let overflow = rows.len().saturating_sub(256);
            rows.drain(..overflow);
        });
        added
    }
}

impl Store {
    fn reader_current(self, epoch: u64) -> bool {
        self.browser.reader.epoch.get() == epoch
            && self.panel.get() == Some(Panel::WebLogin)
            && self.web_state.get() == WebState::Ready
            && self.browser.browsing.get()
            && self.browser.at_home()
    }

    /// The navigation observer calls this on Home only. Once the list is
    /// open, check for a blocking prompt without reading any article text.
    pub fn observe_home(self) {
        let reader = self.browser.reader;
        if !self.reader_current(reader.epoch.get())
            || reader.busy.get()
            || reader.paused.get()
            || reader.checking.get()
        {
            return;
        }
        if !reader.visible.get() {
            if reader.automatic.get() {
                self.read_home();
            }
            return;
        }
        let epoch = reader.epoch.get();
        reader.checking.replace(true);
        self.task(async move {
            let reply = reader.document.read(self.browser.view, Request::Guard).await;
            if !self.reader_current(epoch) {
                return;
            }
            reader.checking.replace(false);
            let same_tab = matches!(reply, Some(Response::Ready { ranked, .. }) if ranked == reader.ranked.get());
            if !same_tab {
                reader.clear();
            }
        });
    }

    pub fn read_home(self) {
        self.read_page(Request::Inspect);
    }

    pub fn more_home(self) {
        if self.browser.in_reader() {
            self.read_page(Request::Advance);
        }
    }

    pub fn select_home(self, ranked: bool) {
        let reader = self.browser.reader;
        if reader.visible.get() && reader.ranked.get().is_some() {
            if reader.ranked.get() == Some(ranked) {
                reader.list.scroll_to_offset(px(0.), true);
            } else {
                self.read_page(Request::Select(ranked));
            }
        }
    }

    pub fn refresh_home(self) {
        let reader = self.browser.reader;
        if reader.busy.get() || !reader.visible.get() {
            return;
        }
        reader.clear();
        reader.automatic.replace(true);
        reader.paused.set(false);
        self.browser.home();
    }

    pub fn show_site(self) {
        self.browser.reader.paused.set(true);
        self.browser.leave_reader();
    }

    fn read_page(self, request: Request) {
        let reader = self.browser.reader;
        if reader.busy.get() || !self.reader_current(reader.epoch.get()) {
            return;
        }
        // A user gesture supersedes any guard check in flight.
        let epoch = reader.epoch.replace(reader.epoch.get() + 1) + 1;
        reader.checking.replace(false);
        reader.busy.set(true);
        reader.stalled.set(false);
        self.task(async move {
            let mut reply = reader.document.read(self.browser.view, request).await;
            if !self.reader_current(epoch) {
                return;
            }
            if reply.is_some() {
                reader.failures.replace(0);
            }
            let changing = matches!(request, Request::Advance | Request::Select(_));
            if changing && !matches!(reply, Some(Response::Changing)) {
                reader.clear();
                return;
            }
            // Allow the site's virtual list to settle after a gesture. Never
            // repeat that gesture and never advance another page on a timer.
            for delay in [300, 450, 700, 1000, 1500, 2000] {
                if changing {
                    timer(Duration::from_millis(delay)).await;
                    if !self.reader_current(epoch) {
                        return;
                    }
                    reply = reader
                        .document
                        .read(self.browser.view, Request::Inspect)
                        .await;
                    if !self.reader_current(epoch) {
                        return;
                    }
                }
                match reply.take() {
                    Some(Response::Ready { ranked, rows }) if !rows.is_empty() => {
                        match request {
                            Request::Advance if ranked == reader.ranked.get() => {
                                if !reader.append(rows) {
                                    continue;
                                }
                            }
                            Request::Advance => {
                                reader.clear();
                                return;
                            }
                            Request::Select(wanted) if Some(wanted) != ranked => continue,
                            _ => {
                                reader.ranked.set(ranked);
                                reader.rows.set(rows);
                                reader.visible.set(true);
                                reader.paused.set(false);
                                if changing {
                                    reader.list.scroll_to_offset(px(0.), false);
                                }
                            }
                        }
                        reader.busy.set(false);
                        return;
                    }
                    Some(Response::Waiting | Response::Ready { .. }) if changing => continue,
                    Some(Response::Blocked) => {
                        if reader.visible.get() {
                            reader.clear();
                        } else {
                            reader.busy.set(false);
                        }
                        return;
                    }
                    None => {
                        // A just-mounted document can be replaced while the
                        // first snapshot is in flight. Retry only a read.
                        if request == Request::Inspect && reader.failures.get() < 2 {
                            reader.failures.with(|count| *count += 1);
                            reader.busy.set(false);
                            return;
                        }
                        // Prefer a usable site to a stale screen if the page
                        // can't be inspected or the platform aborts the read.
                        self.show_site();
                        return;
                    }
                    _ => break,
                }
            }
            reader.busy.set(false);
            match request {
                Request::Advance => reader.stalled.set(true),
                Request::Select(_) => self.show_site(),
                _ if !reader.automatic.get() => {
                    self.notify("Wait for Home to load on X, then try again.")
                }
                _ => {}
            }
        });
    }

    pub fn use_native_home(self) {
        self.browser.reader.automatic.replace(true);
        self.browser.reader.paused.set(false);
        if let Err(e) = login::remember(true) {
            self.notify(e.to_string());
        }
        self.read_home();
    }
}
