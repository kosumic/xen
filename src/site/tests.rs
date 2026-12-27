//! All responses are synthetic. This host-only harness never needs an X account.
use std::{
    cell::RefCell,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

use nsh_core::platform::{HttpBody, HttpCache, Idiom, Os};
use nsh_core::prelude::{IntoElement, component};
use nsh_engine::{Clock, EngineConfig, Environment, Points, Root, Size};
use nsh_testing::{DialogAnswer, Headless, MemoryStorage, StubNetwork, StubResponse, StubRoute};
use serde_json::{Value, json};

use super::{Session, decode, login, reader};
use crate::model::{Feed, Filters};

type TestPage = Arc<Mutex<(&'static str, bool)>>;
thread_local! {
    // Each test shares only its own simulated WebView with NSH's app thread.
    static WEB_PAGE: RefCell<TestPage> = RefCell::default();
    static DOCUMENT: RefCell<Arc<Mutex<Value>>> = RefCell::default();
}

fn document(value: Value) {
    DOCUMENT.with_borrow(|doc| *doc.lock().unwrap() = value);
}

pub(super) fn rendered_home(request: reader::Request) -> Option<Value> {
    DOCUMENT.with_borrow(|doc| {
        let mut current = doc.lock().unwrap();
        if current.is_null() {
            return None;
        }
        match request {
            reader::Request::Inspect | reader::Request::Guard => Some(current.clone()),
            reader::Request::Advance => {
                if let Some(next) = current.get_mut("next").map(Value::take) {
                    *current = next;
                }
                Some(json!({"state":"changing"}))
            }
            reader::Request::Select(ranked) => {
                let key = if ranked { "forYou" } else { "following" };
                *current = current[key].take();
                Some(json!({"state":"changing"}))
            }
        }
    })
}

// Only this synthetic host supplies an independent account grant. Tests for
// the Android sign-in path run the actual App, which has no such provider.
#[component]
fn DirectFixture() -> impl IntoElement {
    let mut browser = crate::store::Browser::new();
    browser.session_provider = Some(|| Session::from_sign_in(&sign_in_fixture()));
    crate::ui::screen(crate::store::Store::with_browser(browser))
}

fn set_page(url: &'static str, signed_in: bool) {
    WEB_PAGE.with_borrow(|page| *page.lock().unwrap() = (url, signed_in));
}

pub(crate) async fn page_status(_: nsh_core::NodeId) -> Option<login::PageStatus> {
    let url = WEB_PAGE.with_borrow(|page| page.lock().unwrap().0);
    let page = login::page(url);
    let home = page == Some(login::Page::Home);
    Some(login::PageStatus {
        // Assets may still be loading when the website completes sign-in.
        progress: if home { 72 } else { 100 },
        page,
        can_go_back: !home,
    })
}

pub(super) fn sign_in_fixture() -> String {
    if !WEB_PAGE.with_borrow(|p| p.lock().unwrap().1) {
        return String::new();
    }
    "auth_token=local-only-grant; ct0=fixture-csrf; unrelated=private-sample".to_owned()
}

fn user() -> Value {
    json!({"rest_id":"123","core":{"screen_name":"lee","name":"Lee"},
        "avatar":{"image_url":"https://pbs.twimg.com/profile_images/a_normal.jpg"},
        "legacy":{"friends_count":43,"followers_count":99}})
}

fn tweet(id: &str, text: &str) -> Value {
    json!({"rest_id":id, "core":{"user_results":{"result":user()}},
        "legacy":{"full_text":text, "created_at":"Wed Oct 10 20:19:24 +0000 2018","favorite_count":7}})
}

fn item(tweet: Value) -> Value {
    json!({"entryId":format!("tweet-{}",tweet["rest_id"]),"content":{
        "entryType":"TimelineTimelineItem","itemContent":{"itemType":"TimelineTweet",
        "tweet_results":{"result":tweet}}}})
}

fn timeline(entries: Value) -> Value {
    json!({"home":{"home_timeline_urt":{"instructions":[{"type":"TimelineAddEntries","entries":entries}]}}})
}

fn response(status: u16, body: &str) -> StubResponse {
    let mut response = StubResponse::default();
    response.status = status;
    response.body = body.as_bytes().to_vec();
    response
}

fn route(method: &str, status: u16, body: &str) -> (String, StubRoute) {
    (method.to_string(), response(status, body).into())
}

type App = (Headless, Arc<StubNetwork>, Arc<MemoryStorage>);
const HOME_PAGE: &str = "GET https://x.com/home";
const SCRIPT: &str = "GET https://abs.twimg.com/responsive-web/client-web/main.demo.js";
const VIEWER: &str = "GET https://x.com/i/api/graphql/sample_Viewer/Viewer*";
const HTML: &str =
    r#"<script src="https://abs.twimg.com/responsive-web/client-web/main.demo.js"></script>"#;

fn sign_in(status: u16, viewer: Value, routes: Vec<(String, StubRoute)>) -> Result<App, String> {
    start(native_routes(status, viewer, routes))
}

fn native_routes(
    status: u16,
    viewer: Value,
    mut routes: Vec<(String, StubRoute)>,
) -> Vec<(String, StubRoute)> {
    let script = [
        "Viewer", "HomeLatestTimeline", "HomeTimeline", "Bookmarks", "FavoriteTweet",
        "CreateTweet", "SearchTimeline", "NotificationsTimeline", "TweetDetail"
    ]
        .iter()
        .map(|name| {
            let ty = if matches!(*name, "FavoriteTweet" | "CreateTweet") {
                "mutation"
            } else {
                "query"
            };
            format!(
                r#"{{queryId:"sample_{name}",operationName:"{name}",operationType:"{ty}",metadata:{{featureSwitches:["sample_flag"],fieldToggles:[]}}}}"#
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    routes.extend([
        route(HOME_PAGE, 200, HTML),
        route(SCRIPT, 200, &script),
        route(VIEWER, status, &viewer.to_string()),
    ]);
    routes
}

fn start(routes: Vec<(String, StubRoute)>) -> Result<App, String> {
    let (mut app, network, storage) = open_login(routes)?;
    set_page(login::HOME, true);
    app.wait(Duration::from_millis(1050))?;
    Ok((app, network, storage))
}

fn launch(
    storage: Arc<MemoryStorage>,
    routes: Vec<(String, StubRoute)>,
    location: &'static str,
) -> Result<App, String> {
    start_host(storage, routes, location, true)
}

fn start_host(
    storage: Arc<MemoryStorage>,
    routes: Vec<(String, StubRoute)>,
    location: &'static str,
    direct_fixture: bool,
) -> Result<App, String> {
    let page = Arc::new(Mutex::new((location, false)));
    WEB_PAGE.set(page.clone());
    let doc = Arc::new(Mutex::new(Value::Null));
    DOCUMENT.set(doc.clone());
    let clock = Clock::manual(SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000));
    let network = Arc::new(StubNetwork::new(routes).with_clock(clock.clone()));
    let setup = move || {
        WEB_PAGE.set(page.clone());
        DOCUMENT.set(doc.clone());
    };
    let root = if direct_fixture {
        Root::new::<DirectFixture>(setup)
    } else {
        Root::new::<crate::App>(setup)
    };
    let mut config = EngineConfig::new(root.url_schemes(["dev.kosumi.xen"]));
    config.environment = Environment {
        os: Os::Android,
        idiom: Idiom::Phone,
        ..Default::default()
    };
    config.viewport = Size::new(Points(410.), Points(890.));
    config.storage = Some(storage.clone());
    config.network = Some(network.clone());
    config.clock = clock;
    let app = Headless::start(config).map_err(|e| e.to_string())?;
    Ok((app, network, storage))
}

fn open_login(routes: Vec<(String, StubRoute)>) -> Result<App, String> {
    let (mut app, network, storage) = launch(MemoryStorage::new([]), routes, login::URL)?;
    app.wait_for("Sign in with X")?;
    app.press("Sign in with X")?;
    app.wait_for("Sign in on X. Home opens automatically.")?;
    Ok((app, network, storage))
}

fn article(id: u64, text: &str) -> Value {
    json!({
        "path": format!("/lee/status/{id}"),
        "date": "2026-01-22T15:03:55Z",
        "name": "Lee",
        "text": text,
    })
}

#[test]
fn signed_in_home_opens_natively_and_does_not_repeat_the_refused_request() -> Result<(), String> {
    let (mut app, network, storage) = start_host(
        MemoryStorage::new([]),
        vec![
            route(HOME, 403, "Not allowed"),
            route(VIEWER, 403, "Not allowed"),
        ],
        login::URL,
        false,
    )?;
    app.wait_for("Sign in with X")?;
    app.press("Sign in with X")?;
    app.wait_for("Sign in on X. Home opens automatically.")?;
    document(json!({"state":"waiting"}));
    set_page(login::HOME, true);
    app.wait(Duration::from_secs(2))?;
    app.wait_for("Xen · x.com")?;
    assert!(!app.screen().texts().contains(&"Read natively"));
    document(json!({
        "state":"ready","tab":"following",
        "rows":[article(5, "Mountain sunrise"), article(4, "Great deal #ad")],
        "next": {
            "state":"ready","tab":"following",
            "rows":[article(5,"Mountain sunrise"), article(3, "Last night")],
            "forYou": {
                "state":"ready","tab":"forYou",
                "rows":[article(9, "A recommendation")]
            }
        }
    }));
    app.wait(Duration::from_secs(2))?;
    app.wait_for("Mountain sunrise")?;
    app.wait_for("Following")?;
    assert!(!app.screen().texts().contains(&"Great deal #ad"));
    app.press("Load more posts")?;
    app.wait(Duration::from_millis(650))?;
    app.wait_for("Last night")?;
    assert_eq!(
        app.screen()
            .texts()
            .iter()
            .filter(|&&t| t == "Mountain sunrise")
            .count(),
        1
    );
    app.press("For you")?;
    app.wait(Duration::from_millis(650))?;
    app.wait_for("A recommendation")?;
    assert!(!app.screen().texts().contains(&"Mountain sunrise"));
    assert!(network.requests().is_empty());
    let saved = serde_json::to_string(&storage.entries()).unwrap();
    for private in [
        "Mountain sunrise",
        "Last night",
        "A recommendation",
        "fixture-csrf",
        "local-only-grant",
    ] {
        assert!(!saved.contains(private));
    }
    Ok(())
}

#[test]
fn a_saved_site_session_returns_to_native_home_and_yields_to_x_prompts() -> Result<(), String> {
    let storage = MemoryStorage::new([("web-sign-in-open".into(), "website-only".into())]);
    let (mut app, network, storage) = start_host(storage, vec![], login::HOME, false)?;
    document(json!({"state":"ready", "rows":[article(4,"A saved session")]}));
    app.wait(Duration::from_secs(2))?;
    app.wait_for("A saved session")?;
    // Do not offer tabs that X did not render or keep showing posts through a prompt.
    assert!(!app.screen().texts().contains(&"Following"));
    document(json!({"state":"blocked"}));
    app.wait(Duration::from_secs(2))?;
    app.wait_for("Xen · x.com")?;
    assert!(!app.screen().texts().contains(&"A saved session"));
    set_page("https://x.com/account/access", true);
    document(json!({"state":"ready", "rows":[article(3,"New posts after verification")]}));
    app.wait(Duration::from_secs(2))?;
    assert!(
        !app.screen()
            .texts()
            .contains(&"New posts after verification")
    );
    set_page(login::HOME, true);
    app.wait(Duration::from_secs(2))?;
    app.wait_for("New posts after verification")?;
    app.press("label:Account menu")?;
    app.answer_dialogs_myself();
    app.press("Sign out")?;
    app.answer_dialog(DialogAnswer::Press("Sign out".into()))?;
    app.wait_for("Explore offline")?;
    assert!(network.requests().is_empty());
    drop(app);
    let (mut app, network, _) = start_host(storage, vec![], login::URL, false)?;
    app.wait_for("Sign in with X")?;
    assert!(
        !app.screen()
            .texts()
            .contains(&"New posts after verification")
    );
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn local_home_controls_hide_and_restore_posts_without_touching_the_account() -> Result<(), String> {
    let storage = MemoryStorage::new([("web-sign-in-open".into(), "resume-site".into())]);
    let (mut app, network, _) = start_host(storage, vec![], login::HOME, false)?;
    let mut repost = article(15, "The repost");
    repost["repost"] = json!("Maya");
    document(json!({"state":"ready","rows":[article(14, "The original"), repost]}));
    app.wait(Duration::from_secs(2))?;
    app.wait_for("The original")?;
    app.wait_for("The repost")?;
    app.press("label:Account menu")?;
    app.press("Hide reposts")?;
    assert!(!app.screen().texts().contains(&"The repost"));
    app.press("label:More actions")?;
    app.press("Hide this post")?;
    app.wait_for("All loaded posts are hidden.")?;
    app.press("Undo")?;
    app.wait_for("The original")?;
    app.press("label:Account menu")?;
    app.press("Show reposts")?;
    app.wait_for("The repost")?;
    assert!(network.requests().is_empty());
    assert!(app.screen().opened_urls().is_empty());
    Ok(())
}

#[test]
fn a_late_tab_change_cannot_cover_a_challenge_or_restore_an_expired_account() -> Result<(), String>
{
    let storage = MemoryStorage::new([("web-sign-in-open".into(), "resume-home".into())]);
    let (mut app, network, storage) = start_host(storage, vec![], login::HOME, false)?;
    document(json!({
        "state":"ready", "tab":"following", "rows":[article(56,"Before challenge")],
        "forYou":{"state":"blocked"}
    }));
    app.wait(Duration::from_secs(2))?;
    app.wait_for("Before challenge")?;
    app.press("For you")?;
    app.wait(Duration::from_millis(500))?;
    app.wait_for("Xen · x.com")?;
    assert!(!app.screen().texts().contains(&"Before challenge"));
    set_page(login::URL, false);
    document(json!({"state":"ready", "tab":"forYou", "rows":[article(12,"Late recommendation")]}));
    app.wait(Duration::from_secs(10))?;
    app.wait_for("Sign in · x.com")?;
    assert!(!app.screen().texts().contains(&"Late recommendation"));
    assert!(network.requests().is_empty());
    drop(app);
    let (mut app, _, _) = start_host(storage, vec![], login::URL, false)?;
    app.wait_for("Sign in with X")
}

#[test]
fn reaching_the_last_post_preserves_the_list_and_allows_a_manual_retry() -> Result<(), String> {
    let storage = MemoryStorage::new([("web-sign-in-open".into(), "resume-home".into())]);
    let (mut app, network, _) = start_host(storage, vec![], login::HOME, false)?;
    document(json!({"state":"ready","rows":[article(100,"The last post")]}));
    app.wait(Duration::from_secs(2))?;
    app.wait_for("The last post")?;
    app.press("Load more posts")?;
    app.wait(Duration::from_secs(7))?;
    app.wait_for("No more posts loaded yet.")?;
    app.wait_for("The last post")?;
    document(json!({"state":"ready","rows":[article(99,"More posts became available")]}));
    app.press("Load more posts")?;
    app.wait(Duration::from_millis(500))?;
    app.wait_for("More posts became available")?;
    app.wait_for("The last post")?;
    assert!(!app.screen().texts().contains(&"No more posts loaded yet."));
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn explicit_website_choice_keeps_the_page_visible_until_the_user_switches() -> Result<(), String> {
    let (mut app, network, _) = start_host(MemoryStorage::new([]), vec![], login::URL, false)?;
    app.wait_for("Use x.com in Xen")?;
    app.press("Use x.com in Xen")?;
    app.wait_for("Sign in on x.com. Your timeline stays open here in Xen.")?;
    document(json!({"state":"ready", "rows":[article(8,"An ordinary post")]}));
    set_page(login::HOME, true);
    app.wait(Duration::from_secs(3))?;
    app.wait_for("Read natively")?;
    assert!(!app.screen().texts().contains(&"An ordinary post"));
    app.press("Read natively")?;
    app.wait_for("An ordinary post")?;
    app.press("label:Show x.com")?;
    app.wait(Duration::from_secs(3))?;
    app.wait_for("Read natively")?;
    assert!(!app.screen().texts().contains(&"An ordinary post"));
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn website_choice_keeps_x_open_without_a_profile_request_or_a_native_grant() -> Result<(), String> {
    let routes = vec![route(HOME_PAGE, 200, HTML), route(VIEWER, 403, "denied")];
    let (mut app, network, storage) = launch(MemoryStorage::new([]), routes, login::URL)?;
    app.wait_for("Sign in with X")?;
    app.press("Use x.com in Xen")?;
    app.wait_for("Sign in on x.com. Your timeline stays open here in Xen.")?;
    assert!(!app.screen().texts().contains(&"Check sign-in"));
    set_page("https://x.com/account/access?next=/home", true);
    app.wait(Duration::from_secs(3))?;
    app.wait_for("Sign in · x.com")?;
    set_page(
        "https://x.com/home?source=private-page#private-content",
        true,
    );
    app.wait(Duration::from_secs(2))?;
    app.wait_for("Xen · x.com")?;
    assert!(!app.screen().texts().contains(&"Sign in · x.com"));
    app.wait(Duration::from_secs(605))?;
    app.wait_for("Sign out")?;
    assert!(network.requests().is_empty());
    assert!(app.screen().opened_urls().is_empty());
    let saved = serde_json::to_string(&storage.entries()).unwrap();
    for private in [
        "local-only-grant",
        "fixture-csrf",
        "private-page",
        "private-content",
    ] {
        assert!(!saved.contains(private));
    }
    drop(app);

    // WebView owns the session. Reopening the app never needs to import it.
    let (mut app, network, storage) = launch(storage, vec![], login::HOME)?;
    app.wait_for("Xen · x.com")?;
    app.answer_dialogs_myself();
    app.press("Sign out")?;
    app.answer_dialog(DialogAnswer::Press("Cancel".into()))?;
    app.wait_for("Xen · x.com")?;
    app.press("Sign out")?;
    app.answer_dialog(DialogAnswer::Press("Sign out".into()))?;
    app.wait_for("Explore offline")?;
    assert!(!app.screen().texts().contains(&"Xen · x.com"));
    assert!(network.requests().is_empty());
    drop(app);

    let (mut app, network, _) = launch(storage, vec![], login::URL)?;
    app.wait_for("Sign in with X")?;
    assert!(!app.screen().texts().contains(&"Xen · x.com"));
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn an_unfinished_or_expired_website_session_does_not_resume() -> Result<(), String> {
    let (mut app, _, storage) = launch(MemoryStorage::new([]), vec![], login::URL)?;
    app.wait_for("Sign in with X")?;
    app.press("Use x.com in Xen")?;
    app.wait_for("Reload")?;
    set_page("https://x.com.example.org/home", true);
    app.wait(Duration::from_secs(3))?;
    assert!(!app.screen().texts().contains(&"Xen · x.com"));
    drop(app);
    let (mut app, network, storage) = launch(storage, vec![], login::URL)?;
    app.wait_for("Sign in with X")?;
    app.press("Use x.com in Xen")?;
    app.wait_for("Reload")?;
    set_page(login::HOME, true);
    app.wait(Duration::from_secs(2))?;
    app.wait_for("Xen · x.com")?;
    app.wait(Duration::from_secs(592))?;
    set_page(login::URL, false);
    app.wait(Duration::from_secs(12))?;
    app.wait_for("Sign in · x.com")?;
    app.wait_for("Reload")?;
    assert!(network.requests().is_empty());
    drop(app);
    let (mut app, _, _) = launch(storage, vec![], login::URL)?;
    app.wait_for("Sign in with X")?;
    assert!(!app.screen().texts().contains(&"Xen · x.com"));
    Ok(())
}

#[test]
fn signing_out_after_entering_from_preview_never_displays_example_posts() -> Result<(), String> {
    let (mut app, network, storage) = launch(MemoryStorage::new([]), vec![], login::URL)?;
    app.wait_for("Explore offline")?;
    app.press("Explore offline")?;
    app.wait_for("Following")?;
    app.press("label:Timeline settings")?;
    app.press("Use x.com in Xen")?;
    app.wait_for("Reload")?;
    set_page(login::HOME, true);
    app.wait(Duration::from_secs(3))?;
    app.wait_for("Xen · x.com")?;
    app.answer_dialogs_myself();
    app.press("Sign out")?;
    app.answer_dialog(DialogAnswer::Press("Sign out".into()))?;
    app.wait_for("Explore offline")?;
    assert!(!app.screen().texts().contains(&"Following"));
    assert!(network.requests().is_empty());
    drop(app);
    let (mut app, _, _) = launch(storage, vec![], login::URL)?;
    app.wait_for("Explore offline")
}

#[test]
fn reader_keeps_ordinary_posts_in_order_and_never_opens_page_supplied_destinations() {
    let entry = |path: &str, text: &str| {
        json!({
            "path": path, "date": "2026-01-22T15:03:55Z", "name": "Lee", "text": text,
            "avatar":"https://pbs.twimg.com.evil.test/profile_images/a.jpg",
            "photos":[{"url":"https://pbs.twimg.com/media/photo?format=jpg&name=small",
                       "alt":"Mountain at dusk", "ratio":1.5},
                      {"url":"http://pbs.twimg.com/media/photo"}, {"url":"file:///etc/example"},
                      {"url":"https://pbs.twimg.com@elsewhere.test/media/photo"}]
        })
    };
    let posts = json!([
        entry("/lee/status/2", "An adventure"),
        entry("/lee/status/1", "New drink ＃ａｄ"),
        entry("/lee/status/2", "Duplicate"),
        entry("//elsewhere.test/status/22", "Unexpected host"),
        entry("/name/status/12?next=1", "Unexpected query"),
        entry("/lee/status/41", "Muted phrase"),
        entry("/drew/status/40", "Another adventure")
    ]);
    let filters = Filters {
        words: "muted phrase".into(),
        ..Default::default()
    };
    assert!(reader::response(Value::Null).is_none());
    assert!(reader::response(json!({"state":"unknown","rows":posts})).is_none());
    let Some(reader::Response::Ready { mut rows, .. }) =
        reader::response(json!({"state":"ready","rows":posts}))
    else {
        panic!("Expected a readable page");
    };
    rows.retain(|row| filters.allows(&row.post));
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].post.url(), "https://x.com/lee/status/2");
    assert_eq!(rows[0].post.text, "An adventure");
    assert!(rows[0].post.author.profile_image_url.is_empty());
    assert_eq!(rows[0].post.media.len(), 1);
    assert_eq!(rows[0].post.media[0].alt, "Mountain at dusk");
    assert_eq!(rows[0].post.media[0].ratio, Some(1.5));
    assert_eq!(rows[1].post.url(), "https://x.com/drew/status/40");
}

const HOME: &str = "POST https://x.com/i/api/graphql/sample_HomeLatestTimeline/HomeLatestTimeline";
const FOR_YOU: &str = "POST https://x.com/i/api/graphql/sample_HomeTimeline/HomeTimeline";
fn viewer() -> Value {
    json!({"data":{"viewer":{"user_results":{"result":user()}}}})
}

fn feed(post: Value) -> String {
    json!({"data":timeline(json!([item(post)]))}).to_string()
}

const PROFILE_ONLY: &str =
    r#"{queryId:"sample_Viewer",operationName:"Viewer",operationType:"query"}"#;
const SPLIT_HOME: &str = r#"
    {queryId:"sample_HomeLatestTimeline",operationName:"HomeLatestTimeline",operationType:"query",metadata:{featureSwitches:["include_context"],fieldToggles:[]}},
    {queryId:"sample_HomeTimeline",operationName:"HomeTimeline",operationType:"query"}
"#;
const HOME_FILE: &str = "GET https://abs.twimg.com/responsive-web/client-web/shared~bundle.Compose~bundle.HomeTimeline~bundle.LoggedInMain.*";

#[test]
fn both_home_tabs_use_the_sites_separate_file_without_sending_it_account_data() -> Result<(), String>
{
    for hint in [
        r#"<link rel="preload" href="https://abs.twimg.com/responsive-web/client-web/shared~bundle.Compose~bundle.HomeTimeline~bundle.LoggedInMain.123456789abcdef0a.js">"#,
        r#"<script>let names={85:"shared~bundle.Compose~bundle.HomeTimeline~bundle.LoggedInMain"},hashes={85:"123456789abcdef0"}</script>"#,
    ] {
        let html = format!(
            r#"{HTML}{hint}<script>let flags={{"include_context":{{"value":true}}}}</script>"#
        );
        let (mut app, network, _) = start(vec![
            route(HOME_PAGE, 200, &html),
            route(SCRIPT, 200, PROFILE_ONLY),
            route(
                "GET https://abs.twimg.com/responsive-web/client-web/shared~bundle.Compose~bundle.HomeTimeline~bundle.LoggedInMain.123456789abcdef0a.js",
                200,
                SPLIT_HOME,
            ),
            route(HOME, 200, &feed(tweet("24", "Following a split timeline"))),
            route(
                FOR_YOU,
                200,
                &feed(tweet("25", "Recommended from a split timeline")),
            ),
            route(VIEWER, 200, &viewer().to_string()),
        ])?;
        app.wait_for("Following a split timeline")?;
        app.wait_for("label:Compose")?;
        app.press("For you")?;
        app.wait_for("Recommended from a split timeline")?;
        let requests = network.requests();
        let files: Vec<_> = requests
            .iter()
            .filter(|r| r.url.starts_with("https://abs.twimg.com/"))
            .collect();
        assert_eq!(files.len(), 2);
        for request in files {
            assert!(!request.follow_redirects);
            assert!(!request.headers.iter().any(|(key, _)| matches!(
                key.to_ascii_lowercase().as_str(),
                "cookie" | "x-csrf-token" | "authorization"
            )));
        }
        let req = requests
            .iter()
            .find(|r| r.url.ends_with("/HomeLatestTimeline"))
            .unwrap();
        let HttpBody::Bytes(body) = &req.body else {
            panic!("Expected a timeline request")
        };
        assert_eq!(
            serde_json::from_slice::<Value>(body).unwrap()["features"]["include_context"],
            true
        );
    }
    Ok(())
}

#[test]
fn saved_session_with_a_modern_loader_can_open_home_without_repeating_sign_in() -> Result<(), String>
{
    let storage = MemoryStorage::new([("web-sign-in-open".into(), "resume-site".into())]);
    let routes = vec![
        route(
            HOME_PAGE,
            200,
            r#"<link rel="modulepreload" href="https://abs.twimg.com/x-web/x-web/entry-client-logged-in-abc123.js" crossorigin="" fetchpriority="high" />"#,
        ),
        route(
            "GET https://abs.twimg.com/x-web/x-web/entry-client-logged-in-abc123.js",
            200,
            r#"import("./assets/startup-dynamic-demo.js")"#,
        ),
        route(HOME_FILE, 200, SPLIT_HOME),
        route(
            "GET https://abs.twimg.com/responsive-web/client-web/main.*",
            200,
            PROFILE_ONLY,
        ),
        route(HOME, 200, &feed(tweet("26", "A compatible Home page"))),
        route(VIEWER, 200, &viewer().to_string()),
    ];
    let (mut app, network, _) = launch(storage, routes, login::HOME)?;
    set_page(login::HOME, true);
    app.wait(Duration::from_secs(2))?;
    app.wait_for("A compatible Home page")?;
    app.wait_for("label:Compose")?;
    assert_eq!(
        network
            .requests()
            .iter()
            .filter(|req| req.url.ends_with("/HomeLatestTimeline"))
            .count(),
        1
    );
    assert!(
        !network
            .requests()
            .iter()
            .any(|req| req.url.contains("startup-dynamic") || req.url.contains("api.x.com"))
    );
    Ok(())
}

#[test]
fn missing_home_metadata_and_server_errors_are_distinct_and_do_not_replay() -> Result<(), String> {
    for (file, status, reason) in [
        (
            PROFILE_ONLY,
            200,
            "couldn’t find Following in X’s website files",
        ),
        (SPLIT_HOME, 404, "HTTP 404"),
        (SPLIT_HOME, 422, "HTTP 422"),
    ] {
        let (mut app, network, _) = start(vec![
            route(HOME_PAGE, 200, HTML),
            route(SCRIPT, 200, PROFILE_ONLY),
            route(HOME_FILE, 200, file),
            route(HOME, status, "private website response"),
        ])?;
        app.wait_for("Couldn’t load Home")?;
        let message = app.screen().texts().join(" ");
        assert!(message.contains(reason), "{message}");
        assert!(!message.contains("private website response"));
        assert_eq!(network.requests().len(), if status == 200 { 3 } else { 4 });
        app.press("Use x.com in Xen")?;
        app.wait_for("Xen · x.com")?;
        assert_eq!(network.requests().len(), if status == 200 { 3 } else { 4 });
    }
    Ok(())
}

#[test]
fn a_refused_or_redirected_home_file_stops_before_any_account_request() -> Result<(), String> {
    for (status, response, reason) in [
        (403, "denied", "HTTP 403"),
        (302, "moved", "HTTP 302"),
        (200, "<html>Verification required</html>", "Check x.com"),
    ] {
        let (mut app, network, _) = start(vec![
            route(HOME_PAGE, 200, HTML),
            route(SCRIPT, 200, PROFILE_ONLY),
            route(HOME_FILE, status, response),
        ])?;
        app.wait_for("Couldn’t load Home")?;
        let message = app.screen().texts().join(" ");
        assert!(message.contains(reason), "{message}");
        assert_eq!(network.requests().len(), 3);
        assert!(
            network
                .requests()
                .iter()
                .all(|r| !r.follow_redirects && !r.url.contains("/i/api/"))
        );
    }
    Ok(())
}

#[test]
fn a_missing_profile_definition_does_not_discard_an_available_timeline() -> Result<(), String> {
    let (mut app, network, _) = start(vec![
        route(HOME_PAGE, 200, HTML),
        route(SCRIPT, 200, SPLIT_HOME),
        route(HOME, 200, &feed(tweet("27", "Still readable"))),
    ])?;
    app.wait_for("Still readable")?;
    app.wait_for("Read-only Home")?;
    assert!(app.screen().id("label:Compose").is_err());
    app.press("Details")?;
    assert!(
        app.screen()
            .texts()
            .join(" ")
            .contains("couldn’t find account verification")
    );
    assert_eq!(network.requests().len(), 3);
    Ok(())
}

#[test]
fn account_sign_in_uses_native_timelines_and_keeps_session_on_device() -> Result<(), String> {
    let (mut app, network, storage) = sign_in(
        200,
        viewer(),
        vec![
            route(HOME, 200, &feed(tweet("1", "From the people I follow"))),
            route(FOR_YOU, 200, &feed(tweet("2", "Recommended on X"))),
        ],
    )?;
    app.wait_for("From the people I follow")?;
    app.wait_for("label:Compose")?;
    app.press("For you")?;
    app.wait_for("Recommended on X")?;
    assert!(!app.screen().texts().contains(&"From the people I follow"));
    app.press("Following")?;
    app.wait_for("From the people I follow")?;
    app.press("label:Account menu")?;
    app.wait_for("@lee")?;
    app.press("Sign out")?;
    app.wait_for("Explore offline")?;
    assert!(app.screen().opened_urls().is_empty());
    assert!(!app.screen().texts().contains(&"From the people I follow"));
    let prefs = serde_json::to_string(&storage.entries()).unwrap();
    for private in [
        "local-only-grant",
        "fixture-csrf",
        "From the people",
        "Recommended on X",
    ] {
        assert!(!prefs.contains(private));
    }
    let requests = network.requests();
    assert_eq!(
        requests
            .iter()
            .filter(|req| req.url.ends_with("/HomeLatestTimeline"))
            .count(),
        1
    );
    for request in requests {
        assert!(!request.url.contains("local-only-grant"));
        assert!(!request.url.contains("fixture-csrf"));
        assert!(!request.url.contains("api.x.com"));
        assert!(!request.follow_redirects);
        assert_eq!(request.cache, HttpCache::NoStore);
        let header = |key: &str| {
            request
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v.as_str())
        };
        assert!(header("authorization").is_none());
        if request.url.starts_with("https://x.com/") {
            assert_eq!(
                header("Cookie"),
                Some("auth_token=local-only-grant; ct0=fixture-csrf")
            );
            assert_eq!(header("x-csrf-token"), Some("fixture-csrf"));
        } else {
            assert!(request.url.starts_with("https://abs.twimg.com/"));
            assert!(header("cookie").is_none() && header("x-csrf-token").is_none());
        }
        if let HttpBody::Bytes(body) = &request.body
            && !body.is_empty()
        {
            let body: Value = serde_json::from_slice(body).unwrap();
            assert_eq!(body["variables"]["includePromotedContent"], false);
        }
    }
    Ok(())
}

#[test]
fn no_account_is_created_from_a_challenge_or_malformed_viewer() -> Result<(), String> {
    for (status, data) in [
        (
            403,
            json!({"errors":[{"code":326,"message":"secret-response"}]}),
        ),
        (
            200,
            json!({"errors":[{"code":326,"message":"secret-response"}]}),
        ),
        (200, json!({"data":{"viewer":null}})),
        (302, json!({})),
    ] {
        let (mut app, network, _) = sign_in(
            status,
            data,
            vec![route(HOME, 200, &feed(tweet("1", "Before challenge")))],
        )?;
        app.wait_for("Couldn’t confirm your profile")?;
        assert!(app.screen().id("label:Retry check").is_err());
        assert!(
            !app.screen()
                .texts()
                .iter()
                .any(|s| s.contains("secret-response"))
        );
        app.press("Cancel")?;
        app.wait_for("Explore offline")?;
        assert!(!app.screen().texts().contains(&"Before challenge"));
        assert_eq!(network.requests().len(), 4);
    }
    Ok(())
}

#[test]
fn sign_in_distinguishes_redirects_refusals_and_website_errors() -> Result<(), String> {
    let mut redirect = response(302, "private redirect body");
    redirect.headers = vec![(
        "Location".into(),
        "https://x.com/account/access?flow=private".into(),
    )];
    for (request, reply, count, step, reason) in [
        (
            HOME_PAGE,
            redirect,
            1,
            "load your X home page",
            "X redirected the request (HTTP 302)",
        ),
        (
            HOME_PAGE,
            response(403, "private home page"),
            1,
            "load your X home page",
            "X refused this request (HTTP 403)",
        ),
        (
            SCRIPT,
            response(403, "private file response"),
            2,
            "public X website file",
            "X refused this request (HTTP 403)",
        ),
        (
            HOME,
            response(403, "private timeline"),
            3,
            "load your Following timeline",
            "X refused this request (HTTP 403)",
        ),
        (
            VIEWER,
            response(403, r#"{"errors":[{"code":326,"message":"private"}]}"#),
            4,
            "confirm your profile",
            "X refused this request (HTTP 403, X code 326)",
        ),
        (
            VIEWER,
            response(200, r#"{"errors":[{"code":326,"message":"private"}]}"#),
            4,
            "confirm your profile",
            "X returned an error (HTTP 200, X code 326)",
        ),
        (
            VIEWER,
            response(
                200,
                r#"{"errors":[{"code":123456789,"message":"private"}]}"#,
            ),
            4,
            "confirm your profile",
            "X returned an error (HTTP 200)",
        ),
    ] {
        let mut routes = vec![(request.into(), reply.into())];
        if request == VIEWER {
            routes.push(route(HOME, 200, &feed(tweet("1", "First page"))));
        }
        let (mut app, network, storage) = sign_in(200, viewer(), routes)?;
        app.wait_for(if request == VIEWER {
            "Couldn’t confirm your profile"
        } else {
            "Couldn’t load Home"
        })?;
        let message = app.screen().texts().join(" ");
        assert!(
            message.contains(step) && message.contains(reason),
            "{message}"
        );
        assert!(!message.contains("private") && !message.contains("123456789"));
        assert!(!message.contains("Retry check"));
        assert_eq!(message.contains("Check x.com"), request != SCRIPT);
        assert!(app.screen().opened_urls().is_empty());
        assert_eq!(network.requests().len(), count);
        assert!(network.requests().iter().all(|r| !r.follow_redirects));
        assert!(
            !storage
                .entries()
                .values()
                .any(|v| v.contains("local-only-grant"))
        );
    }
    Ok(())
}

#[test]
fn home_is_readable_while_profile_is_slow_and_does_not_reload_on_success() -> Result<(), String> {
    let mut home = response(200, HTML);
    home.delay = Duration::from_secs(32);
    let mut script = response(200, r#"{queryId:"sample_Viewer","#);
    script.parts = vec![
        (Duration::from_secs(45), br#"operationName:"Viewer","#.to_vec()),
        (Duration::from_secs(45), br#"operationType:"query"},"#.to_vec()),
        (Duration::from_secs(45), br#"{queryId:"sample_HomeLatestTimeline",operationName:"HomeLatestTimeline",operationType:"query"}"#.to_vec()),
    ];
    let mut profile = response(200, &viewer().to_string());
    profile.delay = Duration::from_secs(35);
    let (mut app, network, _) = start(vec![
        (HOME_PAGE.into(), home.into()),
        (SCRIPT.into(), script.into()),
        (VIEWER.into(), profile.into()),
        route(HOME, 200, &feed(tweet("100", "My first post"))),
    ])?;
    app.wait_for("Loading your X home page…")?;
    app.wait(Duration::from_secs(35))?;
    app.wait_for("Downloading X’s website files…")?;
    app.wait(Duration::from_secs(136))?;
    app.wait_for("Confirming your profile with X…")?;
    app.wait_for("My first post")?;
    assert!(app.screen().id("label:Like").is_err());
    assert!(app.screen().id("label:Compose").is_err());
    app.wait(Duration::from_secs(36))?;
    app.wait_for("My first post")?;
    app.wait_for("label:Like")?;
    app.wait_for("label:Compose")?;
    assert_eq!(network.requests().len(), 4);
    Ok(())
}

#[test]
fn retrying_a_timed_out_profile_check_reuses_the_pending_sign_in() -> Result<(), String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    let first = AtomicBool::new(true);
    let check = StubRoute::Handler(Arc::new(move |_, reply| {
        let mut result = response(200, &viewer().to_string());
        result.open = first.swap(false, Ordering::SeqCst);
        reply.send(result);
    }));
    let (mut app, network, storage) = sign_in(
        200,
        viewer(),
        vec![
            (VIEWER.into(), check),
            route(HOME, 200, &feed(tweet("101", "After a retry"))),
        ],
    )?;
    app.wait_for("Confirming your profile with X…")?;
    app.wait(Duration::from_secs(100))?;
    app.wait_for("After a retry")?;
    app.wait_for("Retry check")?;
    assert!(
        storage
            .entries()
            .values()
            .all(|v| !v.contains("local-only-grant"))
    );
    app.press("Retry check")?;
    app.wait_for("After a retry")?;
    app.wait_for("label:Like")?;
    let requests = network.requests();
    assert_eq!(requests.len(), 5);
    assert_eq!(
        requests
            .iter()
            .filter(|r| r.url.contains("/Viewer?"))
            .count(),
        2
    );
    assert_eq!(requests.iter().filter(|r| r.method == "POST").count(), 1);
    assert!(app.screen().opened_urls().is_empty());
    Ok(())
}

#[test]
fn a_broken_public_download_can_retry_without_leaking_credentials() -> Result<(), String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    let first = AtomicBool::new(true);
    let script = StubRoute::Handler(Arc::new(move |_, reply| {
        let mut result = response(
            200,
            r#"{queryId:"sample_HomeLatestTimeline",operationName:"HomeLatestTimeline",operationType:"query"}"#,
        );
        if first.swap(false, Ordering::SeqCst) {
            result.error = Some("private network diagnostics".into());
        }
        reply.send(result);
    }));
    let (mut app, network, _) = sign_in(
        200,
        viewer(),
        vec![(SCRIPT.into(), script), route(HOME, 403, "{}")],
    )?;
    app.wait_for("Lost the connection while downloading X’s website files.")?;
    assert!(
        !app.screen()
            .texts()
            .join(" ")
            .contains("private network diagnostics")
    );
    app.press("Retry check")?;
    app.wait_for("Couldn’t load Home")?;
    let message = app.screen().texts().join(" ");
    assert!(message.contains("Following timeline") && message.contains("HTTP 403"));
    assert!(app.screen().id("label:Retry check").is_err());
    let requests = network.requests();
    let downloads: Vec<_> = requests
        .iter()
        .filter(|r| r.url.starts_with("https://abs.twimg.com/"))
        .collect();
    assert_eq!(downloads.len(), 2);
    for req in downloads {
        assert!(!req.follow_redirects);
        assert!(req.headers.iter().all(|(name, _)| !matches!(
            name.to_ascii_lowercase().as_str(),
            "authorization" | "cookie" | "x-csrf-token"
        )));
    }
    assert!(!requests.iter().any(|r| r.url.contains("/Viewer?")));
    Ok(())
}

#[test]
fn a_pending_check_cannot_outlive_cancellation_or_the_sign_in_deadline() -> Result<(), String> {
    for cancel in [true, false] {
        let (mut app, network, storage) = start(vec![route(HOME_PAGE, 503, "private detail")])?;
        app.wait_for("X was unavailable while loading your X home page.")?;
        app.wait_for("Retry check")?;
        assert!(!app.screen().texts().join(" ").contains("private detail"));
        if cancel {
            app.press("Cancel")?;
        }
        app.wait(Duration::from_secs(601))?;
        if !cancel {
            app.wait_for("Sign-in timed out. Start again.")?;
            app.press("Cancel")?;
        }
        app.wait_for("Explore offline")?;
        assert!(app.screen().id("label:Retry check").is_err());
        assert_eq!(network.requests().len(), 1);
        assert!(
            storage
                .entries()
                .values()
                .all(|v| !v.contains("fixture-csrf"))
        );
    }
    Ok(())
}

#[test]
fn expired_website_session_returns_to_sign_in_without_oauth_or_preview() -> Result<(), String> {
    let (mut app, network, _) = sign_in(200, viewer(), vec![route(HOME, 401, "{}")])?;
    app.wait_for("Session expired. Sign in again.")?;
    app.wait_for("Sign in with X")?;
    assert!(app.screen().opened_urls().is_empty());
    assert!(
        network
            .requests()
            .iter()
            .all(|r| !r.url.contains("api.x.com"))
    );
    Ok(())
}

#[test]
fn blocked_action_rolls_back_without_repeating_or_disclosing_response_text() -> Result<(), String> {
    let (mut app, network, _) = sign_in(
        200,
        viewer(),
        vec![
            route(HOME, 200, &feed(tweet("1", "Quiet morning"))),
            route(
                "POST https://x.com/i/api/graphql/sample_FavoriteTweet/FavoriteTweet",
                200,
                r#"{"errors":[{"code":326,"message":"secret-response"}]}"#,
            ),
        ],
    )?;
    app.wait_for("Quiet morning")?;
    app.wait_for("label:Like")?;
    app.press("label:Like")?;
    app.wait_for("X returned an error (HTTP 200, X code 326).")?;
    assert!(!app.screen().texts().join(" ").contains("secret-response"));
    app.wait_for("label:Like")?;
    assert!(app.screen().texts().contains(&"7"));
    assert_eq!(
        network
            .requests()
            .iter()
            .filter(|r| r.url.ends_with("/FavoriteTweet"))
            .count(),
        1
    );
    Ok(())
}

#[test]
fn a_page_of_ads_cannot_leak_through_quotes_reposts_or_modules() {
    let mut ad = tweet("1", "Buy something");
    ad["legacy"]["paid_partnership"] = json!(true);
    let mut quote = tweet("2", "Quote");
    quote["quoted_status_result"] = json!({"result":ad});
    let mut repost = tweet("3", "Repost");
    repost["legacy"]["retweeted_status_result"] = json!({"result":quote});
    let mut placement = item(tweet("4", "Undisclosed placement"));
    placement["content"]["itemContent"]["promotedMetadata"] = json!({});
    let mut label = item(tweet("5", "Another placement"));
    label["entryId"] = json!("promoted-tweet-5");
    let mut note = tweet("6", "A long note");
    note["note_tweet"]["note_tweet_results"]["result"]["text"] = json!("Limited time #sponsored");
    let module = json!({"entryId":"module","content":{"items":[
        {"item":placement["content"]},
        {"item":item(tweet("7","An adventure"))["content"]}
    ]}});
    let data = timeline(
        json!([item(ad),item(quote),item(repost),placement,label,item(note),
        module,item(tweet("7","An adventure")), {"content":{"cursorType":"Bottom","value":"page2"}}]),
    );
    let page = decode::timeline(&data, &Feed::Home).unwrap();
    assert_eq!(page.posts.len(), 1);
    assert_eq!(page.posts[0].text, "An adventure");
    assert_eq!(page.next.as_deref(), Some("page2"));
}

#[test]
fn sponsored_wrappers_do_not_reveal_promotions_or_hide_nearby_organic_posts() {
    let mut quote = tweet("10", "Quoted a paid post");
    quote["quoted_status_result"] = json!({
        "paid_partnership": {"is_paid_partnership_label":true},
        "result": tweet("11", "Quoted campaign")
    });
    let mut repost = tweet("12", "Shared an ad");
    repost["legacy"]["retweeted_status_result"] = json!({
        "promoted_metadata":{},
        "result":tweet("13", "Campaign")
    });
    let mut placement = item(tweet("14", "Featured"));
    placement["content"]["itemContent"]["tweet_results"]["promotedMetadata"] = json!({});
    let mut normal = tweet("15", "My favorite sponge #sponge");
    normal["paid_partnership"] = json!({"is_paid_partnership_label":false});
    let page = decode::timeline(
        &timeline(json!([
            item(quote),
            item(repost),
            placement,
            item(normal),
            item(tweet("16", "Sponsored post: Take a look")),
            item(tweet("17", "Buy one today #sponcon")),
            item(tweet("18", "#Sponsored_Content")),
            item(tweet("19", "Paid advertisement: New product"))
        ])),
        &Feed::ForYou,
    )
    .unwrap();
    assert_eq!(page.posts.len(), 1);
    assert_eq!(page.posts[0].text, "My favorite sponge #sponge");
}

#[test]
fn native_posts_keep_repost_context_long_text_media_and_engagement() {
    let mut post = tweet("1", "Short");
    post["note_tweet"]["note_tweet_results"]["result"] = json!({
        "text":"Longer &amp; complete https://t.co/clip"});
    post["legacy"]["extended_entities"]["media"] = json!([{
        "type":"video","media_url_https":"https://pbs.twimg.com/media/cover.jpg",
        "url":"https://t.co/clip","ext_alt_text":"A clip","original_info":{"width":1280,"height":720},
        "video_info":{"duration_millis":5000,"variants":[
            {"content_type":"video/mp4","bitrate":44,"url":"https://video.twimg.com/low.mp4"},
            {"content_type":"video/mp4","bitrate":99,"url":"https://video.twimg.com/high.mp4"}
        ]}
    }]);
    post["legacy"]["bookmarked"] = json!(true);
    post["legacy"]["favorited"] = json!(true);
    post["views"]["count"] = json!("897");
    let mut repost = tweet("2", "RT");
    repost["legacy"]["retweeted_status_result"] = json!({"result":post});
    let result =
        decode::post(&json!({"__typename":"TweetWithVisibilityResults","tweet":repost})).unwrap();
    assert_eq!(result.text, "Longer & complete");
    assert_eq!(
        result.media[0].video.as_deref(),
        Some("https://video.twimg.com/high.mp4")
    );
    assert_eq!(result.media[0].alt, "A clip");
    assert_eq!(result.views, 897);
    assert_eq!(result.repost_by.unwrap().username, "lee");
    assert_eq!(result.created, 1_539_202_764_000);
    assert!(result.saved && result.liked);
}

#[test]
fn only_a_complete_unambiguous_x_session_can_start_verification() {
    assert!(login::page(login::URL) == Some(login::Page::Login));
    for url in [
        "https://x.com.evil.test/home",
        "http://x.com/home",
        "https://user@x.com/home",
        "https://x.com:8443/home",
        "https://x.com@elsewhere.test/home",
        "file:///tmp/",
    ] {
        assert!(login::page(url).is_none());
    }
    for header in [
        "",
        "ct0=only",
        "auth_token=only",
        "other_auth_token=t; ct0=c",
        "auth_token=one; auth_token=two; ct0=c",
        "auth_token=t; ct0=a\r\nforged:value",
    ] {
        assert!(!matches!(Session::from_sign_in(header), Ok(Some(_))));
    }
}

#[test]
fn in_page_login_waits_for_home_and_the_grant_then_checks_once() -> Result<(), String> {
    let (mut app, network, _) = open_login(vec![route(HOME_PAGE, 503, "")])?;
    set_page("https://x.com/account/access?next=/home", true);
    assert!(app.screen().id("label:Check sign-in").is_err());
    app.wait(Duration::from_secs(3))?;
    assert!(network.requests().is_empty());
    set_page("https://x.com/home?source=test#section", false);
    app.wait(Duration::from_secs(3))?;
    assert!(network.requests().is_empty());
    set_page("https://x.com/home?source=test#section", true);
    app.wait(Duration::from_secs(3))?;
    app.wait_for("Retry check")?;
    app.wait(Duration::from_secs(5))?;
    assert_eq!(network.requests().len(), 1);
    Ok(())
}

#[test]
fn closed_sign_in_ignores_a_late_web_session() -> Result<(), String> {
    let (mut app, network, _) = open_login(vec![])?;
    set_page("https://x.com/home/", false);
    app.wait(Duration::from_secs(3))?;
    app.press("label:Close")?;
    set_page("https://x.com/home/", true);
    app.wait(Duration::from_secs(3))?;
    app.wait_for("Explore offline")?;
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn cancel_during_network_verification_stops_account_access() -> Result<(), String> {
    let mut response = response(200, HTML);
    response.delay = Duration::from_secs(2);
    let (mut app, network, storage) = start(vec![(HOME_PAGE.into(), response.into())])?;
    // The checking screen also covers local cleanup, before the request starts.
    app.wait_for("Loading your X home page…")?;
    app.wait(Duration::from_millis(200))?;
    assert_eq!(network.requests().len(), 1);
    app.press("Cancel")?;
    app.wait(Duration::from_secs(3))?;
    app.wait_for("Explore offline")?;
    assert_eq!(network.requests().len(), 1);
    assert!(
        !storage
            .entries()
            .values()
            .any(|s| s.contains("local-only-grant"))
    );
    Ok(())
}

#[test]
fn an_unrecognized_website_or_external_script_never_gets_a_followup_request() -> Result<(), String>
{
    for html in [
        "<html><h1>Verify your account</h1></html>",
        r#"<script src="http://abs.twimg.com/responsive-web/client-web/main.demo.js"></script>"#,
        r#"<script src="https://abs.twimg.com.example.org/responsive-web/client-web/main.demo.js"></script>"#,
        r#"<script src="https://abs.twimg.com/responsive-web/client-web/main.ok.js?redirect=evil"></script>"#,
        r#"<script src="https://x.com/home"></script>"#,
    ] {
        let (mut app, network, _) = start(vec![route("GET https://x.com/home", 200, html)])?;
        app.wait_for("Couldn’t load Home")?;
        assert_eq!(network.requests().len(), 1);
        assert!(app.screen().opened_urls().is_empty());
    }
    Ok(())
}

#[test]
fn a_hidden_post_does_not_block_access_to_the_next_page() -> Result<(), String> {
    let page = StubRoute::Handler(Arc::new(|request, reply| {
        let HttpBody::Bytes(bytes) = &request.body else {
            panic!("Expected a timeline request")
        };
        let body: Value = serde_json::from_slice(bytes).unwrap();
        let result = match body["variables"]["cursor"].as_str() {
            None => timeline(json!([
                item(tweet("44","Paid offer #ad")),
                {"content":{"cursorType":"Bottom","value":"older"}}
            ])),
            Some("older") => timeline(json!([item(tweet(
                "45",
                "An organic post on the next page"
            ))])),
            _ => panic!("unexpected cursor"),
        };
        let mut response = StubResponse::default();
        response.status = 200;
        response.body = json!({"data":result}).to_string().into_bytes();
        reply.send(response);
    }));
    let (mut app, network, _) = sign_in(200, viewer(), vec![(HOME.into(), page)])?;
    app.wait_for("Load more")?;
    assert!(!app.screen().texts().contains(&"Paid offer #ad"));
    app.press("Load more")?;
    app.wait_for("An organic post on the next page")?;
    assert_eq!(
        network
            .requests()
            .iter()
            .filter(|req| req.url.ends_with("/HomeLatestTimeline"))
            .count(),
        2
    );
    Ok(())
}

#[test]
fn website_tabs_search_and_chat_do_not_request_developer_access() -> Result<(), String> {
    let (mut app, network, _) = sign_in(
        200,
        viewer(),
        vec![
            route(HOME, 200, &feed(tweet("101", "Weekly notes"))),
            route(
                "GET https://x.com/i/api/graphql/sample_SearchTimeline/SearchTimeline*",
                200,
                &feed(tweet("102", "Search hit")),
            ),
            route(
                "GET https://x.com/i/api/graphql/sample_Bookmarks/Bookmarks*",
                200,
                &feed(tweet("103", "Saved notes")),
            ),
            route(
                "GET https://x.com/i/api/graphql/sample_NotificationsTimeline/NotificationsTimeline*",
                200,
                &feed(tweet("104", "A mention")),
            ),
        ],
    )?;
    app.wait_for("Weekly notes")?;
    app.wait_for("label:Search")?;
    app.press("label:Search")?;
    app.type_text("id:search", "notes & news")?;
    app.submit("id:search")?;
    app.wait_for("Search hit")?;
    app.press("label:Bookmarks")?;
    app.wait_for("Saved notes")?;
    app.press("label:Notifications")?;
    app.wait_for("A mention")?;
    app.press("label:Messages")?;
    app.wait_for("Open X Chat")?;
    assert!(app.screen().opened_urls().is_empty());
    assert!(!app.screen().texts().contains(&"Connect inbox"));
    app.press("Open X Chat")?;
    assert_eq!(
        app.screen().opened_urls().last().map(|s| s.as_str()),
        Some("https://x.com/i/chat")
    );
    assert!(
        network
            .requests()
            .iter()
            .all(|r| !r.url.contains("api.x.com"))
    );
    Ok(())
}

#[test]
fn website_composer_requires_confirmation_before_adding_a_post() -> Result<(), String> {
    let (mut app, network, _) = sign_in(
        200,
        viewer(),
        vec![
            route(HOME, 200, &feed(tweet("100", "A quiet morning"))),
            route(
                "POST https://x.com/i/api/graphql/sample_CreateTweet/CreateTweet",
                200,
                r#"{"data":{"create_tweet":{"tweet_results":{"result":{"rest_id":"109"}}}}}"#,
            ),
        ],
    )?;
    app.wait_for("A quiet morning")?;
    app.wait_for("label:Compose")?;
    app.press("label:Compose")?;
    app.type_text("id:draft", "Testing a text post")?;
    assert!(
        network
            .requests()
            .iter()
            .all(|r| !r.url.ends_with("/CreateTweet"))
    );
    app.press("Post")?;
    app.wait_for("Post sent")?;
    app.wait_for("Testing a text post")?;
    assert_eq!(
        network
            .requests()
            .iter()
            .filter(|r| r.url.ends_with("/CreateTweet"))
            .count(),
        1
    );
    assert!(
        network
            .requests()
            .iter()
            .all(|r| !r.url.starts_with("https://api.x.com"))
    );
    Ok(())
}

#[test]
fn server_cookie_changes_are_origin_scoped_and_expiry_ends_the_session() -> Result<(), String> {
    let mut first = StubResponse::default();
    first.status = 200;
    first.body = feed(tweet("11", "Signed in")).into_bytes();
    first.headers = [
        "ct0=fresh-csrf; Path=/; Secure; Domain=.x.com",
        "ct0=untrusted; Path=/; Secure; Domain=elsewhere.test",
        "auth_token=rotated; Path=/; Secure; HttpOnly",
        "auth_token=restricted; Path=/settings; Secure; HttpOnly",
        "other=private; Path=/; Secure",
    ]
    .into_iter()
    .map(|line| ("Set-Cookie".into(), line.into()))
    .collect();
    let mut expired = StubResponse::default();
    expired.status = 200;
    expired.body = feed(tweet("12", "Should not be displayed")).into_bytes();
    expired.headers = vec![(
        "set-cookie".to_owned(),
        "auth_token=; Max-Age=0; Path=/; Secure".into(),
    )];
    let (mut app, network, storage) = sign_in(
        200,
        viewer(),
        vec![
            (HOME.into(), first.into()),
            (FOR_YOU.into(), expired.into()),
        ],
    )?;
    app.wait_for("Signed in")?;
    app.press("For you")?;
    app.wait_for("Session expired. Sign in again.")?;
    app.wait_for("Explore offline")?;
    assert!(!app.screen().texts().contains(&"Should not be displayed"));
    let after = network
        .requests()
        .into_iter()
        .find(|req| req.url.ends_with("/HomeTimeline"))
        .unwrap();
    assert!(after.headers.iter().any(
        |(k, v)| k.eq_ignore_ascii_case("Cookie") && v == "auth_token=rotated; ct0=fresh-csrf"
    ));
    assert!(
        after
            .headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("x-csrf-token") && v == "fresh-csrf")
    );
    assert!(
        !storage
            .entries()
            .values()
            .any(|v| v.contains("fresh-csrf") || v.contains("rotated"))
    );
    Ok(())
}

#[test]
fn a_response_after_sign_out_cannot_restore_an_account_or_show_its_posts() -> Result<(), String> {
    let mut late = StubResponse::default();
    late.status = 200;
    late.body = feed(tweet("1", "Late account data")).into_bytes();
    late.headers = vec![(
        "set-cookie".to_owned(),
        "auth_token=newer; Secure; HttpOnly; Path=/".to_owned(),
    )];
    late.delay = Duration::from_secs(3);
    let (mut app, network, _) = sign_in(
        200,
        viewer(),
        vec![
            route(HOME, 200, &feed(tweet("0", "First page"))),
            (FOR_YOU.into(), late.into()),
        ],
    )?;
    app.wait_for("label:Compose")?;
    app.press("For you")?;
    app.wait(Duration::from_millis(100))?;
    app.press("label:Account menu")?;
    app.press("Sign out")?;
    app.wait_for("Explore offline")?;
    app.wait(Duration::from_secs(4))?;
    app.wait_for("Sign in with X")?;
    assert!(
        network
            .requests()
            .iter()
            .any(|req| req.url.ends_with("/HomeTimeline"))
    );
    assert!(!app.screen().texts().contains(&"Late account data"));
    Ok(())
}

#[test]
fn retry_waits_for_the_interval_x_provided() -> Result<(), String> {
    let mut limited = StubResponse::default();
    limited.status = 429;
    limited.headers = vec![("Retry-After".into(), "60".into())];
    let (mut app, network, _) = sign_in(200, viewer(), vec![(HOME.into(), limited.into())])?;
    let attempts = || {
        network
            .requests()
            .iter()
            .filter(|req| req.url.ends_with("/HomeLatestTimeline"))
            .count()
    };
    app.wait_for("X rate limit reached. Try again later.")?;
    app.press("Retry check")?;
    app.wait_for("X rate limit reached. Try again later.")?;
    assert_eq!(attempts(), 1);
    app.wait(Duration::from_secs(61))?;
    app.press("Retry check")?;
    app.wait_for("X rate limit reached. Try again later.")?;
    assert_eq!(attempts(), 2);
    Ok(())
}

#[test]
fn an_expired_account_is_removed_even_after_the_reader_changes_tabs() -> Result<(), String> {
    let mut late = StubResponse::default();
    late.status = 200;
    late.body = feed(tweet("1", "Late account data")).into_bytes();
    late.headers = vec![(
        "set-cookie".to_owned(),
        "auth_token=; Max-Age=0; Path=/; Secure; HttpOnly".to_owned(),
    )];
    late.delay = Duration::from_secs(3);
    let (mut app, _, _) = sign_in(
        200,
        viewer(),
        vec![
            route(HOME, 200, &feed(tweet("2", "Other tab"))),
            (FOR_YOU.into(), late.into()),
        ],
    )?;
    app.wait_for("label:Compose")?;
    app.press("For you")?;
    app.wait(Duration::from_millis(100))?;
    app.press("Following")?;
    app.wait_for("Other tab")?;
    app.wait(Duration::from_secs(4))?;
    app.wait_for("Explore offline")?;
    assert!(!app.screen().texts().contains(&"Late account data"));
    assert!(!app.screen().texts().contains(&"Other tab"));
    Ok(())
}

#[test]
fn a_renewed_cookie_is_never_sent_after_its_server_deadline() -> Result<(), String> {
    let mut first = StubResponse::default();
    first.status = 200;
    first.body = feed(tweet("1", "Temporary session")).into_bytes();
    first.headers = vec![(
        "Set-Cookie".into(),
        "ct0=short-lived; Max-Age=60; Path=/; Secure".into(),
    )];
    let (mut app, network, _) = sign_in(
        200,
        viewer(),
        vec![
            (HOME.into(), first.into()),
            route(FOR_YOU, 200, &feed(tweet("2", "After the deadline"))),
        ],
    )?;
    app.wait_for("Temporary session")?;
    app.wait(Duration::from_secs(61))?;
    app.press("For you")?;
    app.wait_for("Explore offline")?;
    assert!(
        !network
            .requests()
            .iter()
            .any(|req| req.url.ends_with("/HomeTimeline"))
    );
    Ok(())
}

#[test]
fn existing_website_login_opens_native_home_without_another_sign_in_or_tap() -> Result<(), String> {
    let storage = MemoryStorage::new([("web-sign-in-open".into(), "resume-home".into())]);
    let routes = native_routes(
        200,
        viewer(),
        vec![route(HOME, 200, &feed(tweet("37", "The new native Home")))],
    );
    let (mut app, network, storage) = launch(storage, routes, login::HOME)?;
    set_page(login::HOME, true);
    app.wait(Duration::from_secs(2))?;
    app.wait_for("The new native Home")?;
    app.wait_for("label:Compose")?;
    assert!(!app.screen().texts().contains(&"Xen · x.com"));
    assert!(!app.screen().texts().contains(&"Check sign-in"));
    assert!(
        network
            .requests()
            .iter()
            .all(|req| !req.url.contains("api.x.com"))
    );
    assert_eq!(
        network
            .requests()
            .iter()
            .filter(|req| req.url.ends_with("/HomeLatestTimeline"))
            .count(),
        1
    );
    assert!(
        !storage
            .entries()
            .values()
            .any(|v| v.contains("The new native Home") || v.contains("local-only-grant"))
    );
    Ok(())
}

#[test]
fn profile_only_refusal_keeps_the_permitted_feed_without_account_actions() -> Result<(), String> {
    let (mut app, network, storage) = sign_in(
        403,
        json!({"message":"private response"}),
        vec![
            route(HOME, 200, &feed(tweet("11", "Ordinary timeline post"))),
            route(FOR_YOU, 200, &feed(tweet("12", "A recommendation"))),
        ],
    )?;
    app.wait_for("Read-only Home")?;
    app.wait_for("Ordinary timeline post")?;
    for button in ["Compose", "Like", "Repost", "Bookmark", "Reply", "Messages"] {
        assert!(app.screen().id(&format!("label:{button}")).is_err());
    }
    app.press("For you")?;
    app.wait_for("A recommendation")?;
    app.press("Following")?;
    app.wait_for("Ordinary timeline post")?;
    app.press("label:More actions")?;
    assert!(!app.screen().texts().contains(&"Repost"));
    assert!(!app.screen().texts().contains(&"Quote"));
    app.press("Cancel")?;
    app.press("Details")?;
    let text = app.screen().texts().join(" ");
    assert!(text.contains("HTTP 403") && !text.contains("private response"));
    assert!(!text.contains("Retry check") && !text.contains("Profile"));
    app.press("Sign out")?;
    app.wait_for("Explore offline")?;
    assert_eq!(
        network
            .requests()
            .iter()
            .filter(|req| req.url.contains("/Viewer?"))
            .count(),
        1
    );
    assert!(
        network
            .requests()
            .iter()
            .all(|req| !req.url.contains("api.x.com"))
    );
    assert!(
        !storage
            .entries()
            .values()
            .any(|v| v.contains("Ordinary timeline post") || v.contains("local-only-grant"))
    );
    drop(app);
    let (mut app, network, _) = launch(storage, vec![], login::HOME)?;
    app.wait_for("Sign in with X")?;
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn denied_home_stops_before_profile_and_the_same_site_can_resume() -> Result<(), String> {
    let (mut app, network, storage) =
        sign_in(200, viewer(), vec![route(HOME, 403, "sensitive denial")])?;
    app.wait_for("Couldn’t load Home")?;
    let summary = app.screen().texts().join(" ");
    assert!(summary.contains("Following timeline") && summary.contains("HTTP 403"));
    assert!(!summary.contains("sensitive denial") && !summary.contains("Retry check"));
    assert!(app.screen().id("label:Compose").is_err());
    app.press("Use x.com in Xen")?;
    app.wait_for("Xen · x.com")?;
    app.wait(Duration::from_secs(3))?;
    app.wait_for("Sign out")?;
    assert!(!app.screen().texts().contains(&"Sign in · x.com"));
    assert_eq!(
        network
            .requests()
            .iter()
            .filter(|req| req.url.ends_with("/HomeLatestTimeline"))
            .count(),
        1
    );
    assert!(
        !network
            .requests()
            .iter()
            .any(|req| req.url.contains("/Viewer?") || req.url.contains("api.x.com"))
    );
    drop(app);
    let (mut app, network, _) = launch(storage, vec![], login::HOME)?;
    set_page(login::HOME, true);
    app.wait(Duration::from_secs(2))?;
    app.wait_for("Xen · x.com")?;
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn a_late_profile_cannot_restore_home_after_sign_out() -> Result<(), String> {
    let mut profile = response(200, &viewer().to_string());
    profile.delay = Duration::from_secs(45);
    let (mut app, _, storage) = sign_in(
        200,
        viewer(),
        vec![
            route(HOME, 200, &feed(tweet("30", "Private post"))),
            (VIEWER.into(), profile.into()),
        ],
    )?;
    app.wait_for("Private post")?;
    app.wait_for("Confirming your profile with X…")?;
    app.press("label:Account menu")?;
    app.press("Sign out")?;
    app.wait(Duration::from_secs(60))?;
    app.wait_for("Sign in with X")?;
    assert!(!app.screen().texts().contains(&"Private post"));
    assert!(app.screen().id("label:Compose").is_err());
    assert!(
        !storage
            .entries()
            .values()
            .any(|v| v.contains("Private post") || v.contains("local-only-grant"))
    );
    Ok(())
}

#[test]
fn expired_profile_clears_a_timeline_that_was_already_open() -> Result<(), String> {
    let mut profile = response(401, "expired token details");
    profile.delay = Duration::from_secs(5);
    let (mut app, _, _) = sign_in(
        200,
        viewer(),
        vec![
            route(HOME, 200, &feed(tweet("30", "Transient post"))),
            (VIEWER.into(), profile.into()),
        ],
    )?;
    app.wait_for("Transient post")?;
    app.wait(Duration::from_secs(6))?;
    app.wait_for("Session expired. Sign in again.")?;
    app.wait_for("Sign in with X")?;
    assert!(!app.screen().texts().contains(&"Transient post"));
    Ok(())
}

#[test]
fn a_slow_home_tab_survives_the_profile_arriving_mid_load() -> Result<(), String> {
    let mut profile = response(200, &viewer().to_string());
    profile.delay = Duration::from_secs(7);
    let mut ranked = response(200, &feed(tweet("19", "Ranked result")));
    ranked.delay = Duration::from_secs(12);
    let (mut app, network, _) = sign_in(
        200,
        viewer(),
        vec![
            route(HOME, 200, &feed(tweet("30", "First result"))),
            (VIEWER.into(), profile.into()),
            (FOR_YOU.into(), ranked.into()),
        ],
    )?;
    app.wait_for("First result")?;
    app.press("For you")?;
    app.wait(Duration::from_secs(8))?;
    app.wait_for("label:Compose")?;
    app.wait(Duration::from_secs(5))?;
    app.wait_for("Ranked result")?;
    app.press("Following")?;
    app.wait_for("First result")?;
    assert_eq!(
        network
            .requests()
            .iter()
            .filter(|r| r.url.ends_with("/HomeLatestTimeline") || r.url.ends_with("/HomeTimeline"))
            .count(),
        2
    );
    Ok(())
}

#[test]
fn a_thread_opened_while_confirming_loads_replies_after_verification() -> Result<(), String> {
    let mut profile = response(200, &viewer().to_string());
    profile.delay = Duration::from_secs(12);
    let mut reply = tweet("39", "A reply from the thread");
    reply["legacy"]["in_reply_to_status_id_str"] = json!("37");
    let (mut app, network, _) = sign_in(
        200,
        viewer(),
        vec![
            route(HOME, 200, &feed(tweet("37", "A post to open"))),
            (VIEWER.into(), profile.into()),
            route(
                "GET https://x.com/i/api/graphql/sample_TweetDetail/TweetDetail*",
                200,
                &feed(reply),
            ),
        ],
    )?;
    app.wait_for("A post to open")?;
    app.press("A post to open")?;
    app.wait_for("Post")?;
    app.wait_for("Only Home is available until X confirms your profile.")?;
    assert!(app.screen().id("label:Reply").is_err());
    assert!(
        !network
            .requests()
            .iter()
            .any(|r| r.url.contains("/TweetDetail?"))
    );
    app.wait(Duration::from_secs(13))?;
    app.wait_for("A reply from the thread")?;
    app.wait_for("A post to open")?;
    app.back()?;
    app.wait_for("Following")?;
    assert_eq!(
        network
            .requests()
            .iter()
            .filter(|r| r.url.ends_with("/HomeLatestTimeline"))
            .count(),
        1
    );
    Ok(())
}

#[test]
fn a_profile_rate_limit_keeps_existing_home_and_respects_the_wait() -> Result<(), String> {
    let mut limited = response(429, "private");
    limited.headers = vec![("Retry-After".into(), "60".into())];
    let (mut app, network, _) = sign_in(
        200,
        viewer(),
        vec![
            route(HOME, 200, &feed(tweet("9", "Home already loaded"))),
            (VIEWER.into(), limited.into()),
        ],
    )?;
    app.wait_for("Read-only Home")?;
    app.press("Retry check")?;
    app.wait_for("Read-only Home")?;
    app.wait_for("Home already loaded")?;
    assert!(app.screen().id("label:Compose").is_err());
    let attempts = || {
        network
            .requests()
            .iter()
            .filter(|r| r.url.contains("/Viewer?"))
            .count()
    };
    assert_eq!(attempts(), 1);
    app.wait(Duration::from_secs(61))?;
    app.press("Retry check")?;
    app.wait_for("Read-only Home")?;
    assert_eq!(attempts(), 2);
    assert_eq!(
        network
            .requests()
            .iter()
            .filter(|r| r.url.ends_with("/HomeLatestTimeline"))
            .count(),
        1
    );
    Ok(())
}
