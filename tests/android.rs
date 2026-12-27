//! Exercise the Android UI through NSH's native headless engine. No requests leave this process.
use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

use nsh_core::platform::{Idiom, NetworkKind, Os};
use nsh_engine::{Clock, EngineConfig, Environment, Points, Root, Size};
use nsh_testing::{DialogAnswer, Headless, MemoryStorage, StubNetwork, StubRoute};

const LEAD: &str = "The Milky Way over the Dolomites. Worth every minute in the cold.";
const SECOND: &str =
    "I moved all my social apps off my home screen. Now I open the weather app 40 times a day.";

fn start(
    storage: Arc<MemoryStorage>,
    routes: Vec<(String, StubRoute)>,
) -> Result<(Headless, Arc<StubNetwork>), String> {
    let clock = Clock::manual(SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000));
    let network = Arc::new(StubNetwork::new(routes).with_clock(clock.clone()));
    let mut config = EngineConfig::new(Root::of::<xen::App>().url_schemes(["dev.kosumi.xen"]));
    config.viewport = Size::new(Points(410.), Points(890.));
    config.environment = Environment {
        os: Os::Android,
        idiom: Idiom::Phone,
        ..Default::default()
    };
    config.clock = clock;
    config.storage = Some(storage);
    config.network = Some(network.clone());
    Ok((Headless::start(config).map_err(|e| e.to_string())?, network))
}

fn offline() -> Result<Headless, String> {
    let (mut app, _) = start(MemoryStorage::new([]), vec![])?;
    app.wait_for("Explore offline")?;
    app.press("Explore offline")?;
    app.wait_for(LEAD)?;
    Ok(app)
}

#[test]
fn following_is_chronological_and_for_you_changes_the_order() -> Result<(), String> {
    let mut app = offline()?;
    let before = |app: &Headless, a: &str, b: &str| {
        let texts = app.screen().texts();
        let at = |s| texts.iter().position(|v| *v == s).unwrap();
        at(a) < at(b)
    };
    assert!(before(&app, LEAD, SECOND));
    app.press("For you")?;
    assert!(before(&app, SECOND, LEAD));
    app.press("Following")?;
    assert!(before(&app, LEAD, SECOND));
    Ok(())
}

#[test]
fn muting_words_and_handles_applies_to_both_tabs_and_search() -> Result<(), String> {
    let mut app = offline()?;
    app.press("label:Timeline settings")?;
    app.type_text("id:muted", "doLOmites, @noahellis")?;
    app.press("Save")?;
    for text in [LEAD, SECOND] {
        assert!(!app.screen().texts().contains(&text));
    }
    app.press("For you")?;
    assert!(!app.screen().texts().contains(&LEAD));
    app.press("label:Search")?;
    app.press("Dolomites")?;
    app.wait_for("No results")
}

#[test]
fn bookmarking_opening_a_thread_and_removing_a_bookmark() -> Result<(), String> {
    let mut app = offline()?;
    app.press("label:Bookmark >> nth=0")?;
    app.press("label:Bookmarks")?;
    app.wait_for(LEAD)?;
    assert!(!app.screen().texts().contains(&SECOND));
    app.press(LEAD)?;
    app.wait_for("Post")?;
    app.back()?;
    app.press("label:Remove bookmark")?;
    app.wait_for("Save posts for later")
}

#[test]
fn offline_posts_and_search_survive_a_restart_without_network_requests() -> Result<(), String> {
    let storage = MemoryStorage::new([]);
    let (mut app, network) = start(storage.clone(), vec![])?;
    app.wait_for("Explore offline")?;
    app.press("Explore offline")?;
    app.press("label:Compose")?;
    app.type_text("id:draft", "An early walk")?;
    app.press("Post")?;
    app.wait_for("An early walk")?;
    assert!(network.requests().is_empty());
    drop(app);
    let (mut app, network) = start(storage, vec![])?;
    app.wait_for("An early walk")?;
    app.press("label:Search")?;
    app.type_text("id:search", "early walk")?;
    app.submit("id:search")?;
    app.wait_for("An early walk")?;
    assert!(!app.screen().texts().contains(&LEAD));
    assert!(network.requests().is_empty());
    Ok(())
}

use nsh_core::platform::{HttpBody, HttpRequest};
use nsh_testing::StubResponse;
use serde_json::{Value, json};
use url::Url;

type Routes = Vec<(String, StubRoute)>;
const TOKEN: &str = "POST https://api.x.com/2/oauth2/token";
const HOME: &str = "GET https://api.x.com/2/users/100/timelines/reverse_chronological*";

fn response(status: u16, data: Value) -> StubResponse {
    let mut reply = StubResponse::default();
    reply.status = status;
    reply.body = data.to_string().into_bytes();
    reply.headers = vec![("content-type".into(), "application/json".into())];
    reply
}

fn route(url: &str, data: Value) -> (String, StubRoute) {
    (url.to_owned(), response(200, data).into())
}

fn user() -> Value {
    json!({"id":"100","name":"Sam Lee","username":"sam"})
}

fn page(posts: Value) -> Value {
    json!({"data":posts,"includes":{"users":[user()]}})
}

fn timeline() -> Value {
    page(
        json!([{"id":"1","author_id":"100","text":"Quiet morning","public_metrics":{"like_count":7}}]),
    )
}

fn routes() -> Routes {
    vec![
        route(
            TOKEN,
            json!({"access_token":"test-grant","expires_in":7200,"refresh_token":"renew-me"}),
        ),
        route("GET https://api.x.com/2/users/me*", json!({"data":user()})),
        route(HOME, timeline()),
    ]
}

fn param(url: &Url, key: &str) -> String {
    url.query_pairs()
        .find_map(|(k, v)| (k == key).then(|| v.into_owned()))
        .unwrap_or_default()
}

fn authorization(app: &mut Headless) -> Result<Url, String> {
    app.wait_for("Sign in with X")?;
    app.press("Developer sign-in")?;
    if app.screen().id("id:client").is_ok() {
        app.type_text("id:client", "public-test-client")?;
        app.press("Continue to X")?;
    }
    app.wait_for("Finish signing in on X")?;
    let url = app
        .screen()
        .opened_urls()
        .last()
        .ok_or("No browser authorization request")?;
    Url::parse(url).map_err(|e| e.to_string())
}

fn complete(app: &mut Headless, url: &Url) -> Result<(), String> {
    let state = param(url, "state");
    assert!(!state.is_empty());
    app.open_with_url(&format!("dev.kosumi.xen://oauth?code=sample&state={state}"))
}

fn sign_in(routes: Routes) -> Result<(Headless, Arc<StubNetwork>), String> {
    let (mut app, network) = start(MemoryStorage::new([]), routes)?;
    let url = authorization(&mut app)?;
    complete(&mut app, &url)?;
    Ok((app, network))
}

fn body(request: &HttpRequest) -> &[u8] {
    match &request.body {
        HttpBody::Bytes(body) => body,
        _ => &[],
    }
}

#[test]
fn login_uses_x_pkce_rejects_unrelated_callbacks_and_does_not_replay_a_grant() -> Result<(), String>
{
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use sha2::{Digest, Sha256};
    let storage = MemoryStorage::new([]);
    let (mut app, network) = start(storage.clone(), routes())?;
    let first = authorization(&mut app)?;
    assert_eq!(first.host_str(), Some("x.com"));
    assert_eq!(param(&first, "redirect_uri"), "dev.kosumi.xen://oauth");
    assert_eq!(param(&first, "code_challenge_method"), "S256");
    assert!(!param(&first, "scope").contains("dm.read"));
    app.open_with_url("dev.kosumi.xen://oauth?code=bad&state=wrong")?;
    app.wait_for("Invalid sign-in callback. Start again.")?;
    assert!(network.requests().is_empty());
    let second = authorization(&mut app)?;
    assert_ne!(param(&second, "state"), param(&first, "state"));
    complete(&mut app, &second)?;
    app.wait_for("Quiet morning")?;
    complete(&mut app, &second)?;
    let requests = network.requests();
    let exchanges = requests
        .iter()
        .filter(|r| r.url.ends_with("/oauth2/token"))
        .collect::<Vec<_>>();
    assert_eq!(exchanges.len(), 1);
    let form: std::collections::HashMap<_, _> =
        url::form_urlencoded::parse(body(exchanges[0])).collect();
    let verifier = &form["code_verifier"];
    assert_eq!(
        URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())),
        param(&second, "code_challenge")
    );
    assert!(!form.contains_key("client_secret"));
    for value in storage.entries().values() {
        for secret in [verifier.as_ref(), "renew-me", "test-grant"] {
            assert!(!value.contains(secret));
        }
    }
    Ok(())
}

#[test]
fn cancellation_preserves_the_public_client_id_for_the_next_sign_in() -> Result<(), String> {
    let storage = MemoryStorage::new([]);
    let (mut app, network) = start(storage.clone(), routes())?;
    let url = authorization(&mut app)?;
    app.press("Cancel")?;
    complete(&mut app, &url)?;
    assert!(network.requests().is_empty());
    drop(app);
    let (mut app, _) = start(storage, routes())?;
    app.wait_for("Sign in with X")?;
    app.press("Developer sign-in")?;
    app.wait_for("Finish signing in on X")?;
    assert_eq!(app.screen().opened_urls().len(), 1);
    Ok(())
}

#[test]
fn disclosure_flags_and_ad_hashtags_are_removed_but_adventure_is_not_an_ad() -> Result<(), String> {
    let mut routes = routes();
    routes[2] = route(
        HOME,
        page(json!([
            {"id":"3","author_id":"100","text":"Paid content","promoted_metadata":{}},
            {"id":"1","author_id":"100","text":"Buy now","is_ad":true},
            {"id":"4","author_id":"100","text":"Get 20% off #AD"},
            {"id":"6","author_id":"100","text":"Sponsor","paid_partnership":true},
            {"id":"7","author_id":"100","text":"Hidden details","note_post":{"text":"Sponsored by Example"}},
            {"id":"8","author_id":"100","text":"Paid partnership with Example"},
            {"id":"9","author_id":"100","text":"Sale ＃ＡＤ"},
            {"id":"10","author_id":"100","text":"Coupon #a\u{200b}d"},
            {"id":"11","author_id":"100","text":"Shop now\nSponsored by Example"},
            {"id":"12","author_id":"100","text":"[Ad] New arrival"},
            {"id":"13","author_id":"100","text":"#ad","note_post":{"text":"A longer pitch"}},
            {"id":"14","author_id":"100","text":"A paid collaboration","paid_partnership":{"is_paid_partnership":true}},
            {"id":"15","author_id":"100","text":"Short pitch","note_post":{"text":"Another campaign","isPaidPartnership":true}},
            {"id":"5","author_id":"100","text":"#adventure"},
            {"id":"2","author_id":"100","text":"Quiet morning"}
        ])),
    );
    let (mut app, _) = sign_in(routes)?;
    app.wait_for("Quiet morning")?;
    assert!(app.screen().texts().contains(&"#adventure"));
    for text in [
        "Paid content",
        "Buy now",
        "Get 20% off #AD",
        "Sponsor",
        "Sponsored by Example",
        "Paid partnership with Example",
        "Sale ＃ＡＤ",
        "Coupon #a\u{200b}d",
        "Shop now\nSponsored by Example",
        "[Ad] New arrival",
        "A longer pitch",
        "A paid collaboration",
        "Another campaign",
        LEAD,
    ] {
        assert!(
            !app.screen().texts().contains(&text),
            "Unexpected post {text}"
        );
    }
    Ok(())
}

#[test]
fn switching_tabs_reuses_the_timeline_until_the_reader_refreshes_it() -> Result<(), String> {
    let mut routes = routes();
    routes.push(route(
        "GET https://api.x.com/2/users/100/mentions*",
        page(json!([{"id":"2","author_id":"100","text":"Hello Sam"}])),
    ));
    let (mut app, network) = sign_in(routes)?;
    app.wait_for("Quiet morning")?;
    for _ in 0..2 {
        app.press("label:Notifications")?;
        app.wait_for("Hello Sam")?;
        app.press("label:Home")?;
        app.wait_for("Quiet morning")?;
    }
    let reads = |path: &str| {
        network
            .requests()
            .iter()
            .filter(|r| r.url.contains(path))
            .count()
    };
    assert_eq!(reads("/timelines/"), 1);
    assert_eq!(reads("/mentions"), 1);
    app.press("label:Home")?;
    app.wait_for("Quiet morning")?;
    assert_eq!(reads("/timelines/"), 2);
    Ok(())
}

#[test]
fn retrying_a_failed_refresh_does_not_skip_to_an_older_page() -> Result<(), String> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let mut routes = routes();
    let refreshes = AtomicUsize::new(0);
    routes[2] = (
        HOME.into(),
        StubRoute::Handler(Arc::new(move |request, reply| {
            let url = Url::parse(&request.url).unwrap();
            if !param(&url, "pagination_token").is_empty() {
                reply.send(response(200, page(json!([]))));
                return;
            }
            match refreshes.fetch_add(1, Ordering::SeqCst) {
                0 => {
                    let mut data = timeline();
                    data["meta"] = json!({"next_token":"next"});
                    reply.send(response(200, data));
                }
                1 => reply.send(response(429, json!({}))),
                _ => reply.send(response(
                    200,
                    page(json!([
                        {"id":"2","author_id":"100","text":"Fresh morning"}
                    ])),
                )),
            };
        })),
    );
    let (mut app, _) = sign_in(routes)?;
    app.wait_for("Quiet morning")?;
    app.press("label:Home")?;
    app.wait_for("Try again")?;
    app.press("Try again")?;
    app.wait_for("Fresh morning")
}

#[test]
fn quoted_and_reposted_promotions_are_filtered_before_the_feed_is_displayed() -> Result<(), String>
{
    let mut routes = routes();
    routes[2] = route(
        HOME,
        json!({
            "data":[
                {"id":"1","author_id":"100","text":"Look at this","referenced_posts":[{"id":"8","type":"quoted"}]},
                {"id":"2","author_id":"100","text":"Repost","referenced_posts":[{"id":"9","type":"reposted"}]},
                {"id":"3","author_id":"100","text":"Legacy","referenced_tweets":[{"id":"8","type":"retweeted"}]},
                {"id":"4","author_id":"100","text":"Normal repost","referenced_posts":[{"id":"7","type":"reposted"}]}
            ],
            "includes":{"users":[user()],"posts":[
                {"id":"8","author_id":"100","text":"Offer #sponsored"},
                {"id":"9","author_id":"100","text":"Paid offer","paid_partnership":true},
                {"id":"7","author_id":"100","text":"Organic"}
            ]}
        }),
    );
    let (mut app, _) = sign_in(routes)?;
    app.wait_for("Organic")?;
    assert!(app.screen().texts().contains(&"Sam Lee reposted"));
    for text in [
        "Offer #sponsored",
        "Paid offer",
        "Look at this",
        "Legacy",
        "Repost",
    ] {
        assert!(!app.screen().texts().contains(&text));
    }
    Ok(())
}

#[test]
fn a_failed_like_restores_the_previous_number_and_action() -> Result<(), String> {
    let mut routes = routes();
    routes.push((
        "POST https://api.x.com/2/users/100/likes".into(),
        response(403, json!({})).into(),
    ));
    let (mut app, _) = sign_in(routes)?;
    app.wait_for("Quiet morning")?;
    app.press("label:Like")?;
    app.wait_for("Check X API credits and app permissions.")?;
    app.wait_for("label:Like")?;
    assert!(app.screen().texts().contains(&"7"));
    Ok(())
}

#[test]
fn hidden_posts_can_be_undone_persisted_and_restored_without_muting_the_author()
-> Result<(), String> {
    let storage = MemoryStorage::new([]);
    let (mut app, _) = start(storage.clone(), vec![])?;
    app.wait_for("Explore offline")?;
    app.press("Explore offline")?;
    app.wait_for(LEAD)?;
    app.press("label:More actions >> nth=0")?;
    app.press("Hide this post")?;
    app.wait_for("Undo")?;
    assert!(!app.screen().texts().contains(&LEAD));
    app.press("Undo")?;
    app.wait_for(LEAD)?;
    app.press("label:More actions >> nth=0")?;
    app.press("Hide this post")?;
    drop(app);
    let (mut app, _) = start(storage, vec![])?;
    app.wait_for(SECOND)?;
    assert!(!app.screen().texts().contains(&LEAD));
    app.press("label:Search")?;
    app.press("sunrise")?;
    app.wait_for("My favorite part of a sunrise shoot is the walk back to town when the bakeries are opening.")?;
    app.press("label:Timeline settings")?;
    app.press("Restore hidden posts (1)")?;
    app.back()?;
    app.press("label:Home")?;
    app.wait_for(LEAD)
}

#[test]
fn an_entire_page_of_ads_still_offers_the_next_page() -> Result<(), String> {
    let mut routes = routes();
    routes[2] = (
        HOME.into(),
        StubRoute::Handler(Arc::new(|request, reply| {
            let url = Url::parse(&request.url).unwrap();
            let data = if param(&url, "pagination_token") == "more" {
                timeline()
            } else {
                let mut data = page(
                    json!([{"id":"5","author_id":"100","text":"A paid post","paid_partnership":true}]),
                );
                data["meta"] = json!({"next_token":"more"});
                data
            };
            reply.send(response(200, data));
        })),
    );
    let (mut app, _) = sign_in(routes)?;
    app.wait_for("Load more")?;
    assert!(!app.screen().texts().contains(&"A paid post"));
    app.press("Load more")?;
    app.wait_for("Quiet morning")
}

#[test]
fn previews_are_never_substituted_when_a_live_session_is_revoked() -> Result<(), String> {
    let mut routes = routes();
    routes[0] = (
        TOKEN.into(),
        StubRoute::Handler(Arc::new(|request, reply| {
            if String::from_utf8_lossy(body(&request)).contains("grant_type=refresh_token") {
                reply.send(response(400, json!({"error":"invalid_grant"})));
            } else {
                reply.send(response(
                    200,
                    json!({"access_token":"temporary","refresh_token":"stale","expires_in":1}),
                ));
            }
        })),
    );
    let (mut app, network) = sign_in(routes)?;
    app.wait_for("Session expired. Sign in again.")?;
    app.wait_for("Explore offline")?;
    assert!(!app.screen().texts().contains(&LEAD));
    assert!(
        !network
            .requests()
            .iter()
            .any(|r| r.url.contains("timelines/"))
    );
    Ok(())
}

#[test]
fn a_401_renews_once_and_a_network_failure_can_be_retried_by_the_reader() -> Result<(), String> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let mut routes = routes();
    routes[0] = (
        TOKEN.into(),
        StubRoute::Handler(Arc::new(|request, reply| {
            let refresh =
                String::from_utf8_lossy(body(&request)).contains("grant_type=refresh_token");
            reply.send(response(
                200,
                if refresh {
                    json!({"access_token":"new","expires_in":7200})
                } else {
                    json!({"access_token":"old","refresh_token":"renew","expires_in":7200})
                },
            ));
        })),
    );
    let calls = AtomicUsize::new(0);
    routes[2] = (
        HOME.into(),
        StubRoute::Handler(Arc::new(move |request, reply| {
            let mut answer = response(200, timeline());
            if request.headers.iter().any(|(_, v)| v == "Bearer old") {
                answer = response(401, json!({}));
            } else if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                answer.error = Some("offline".into());
            }
            reply.send(answer);
        })),
    );
    let (mut app, network) = sign_in(routes)?;
    app.wait_for("Connection failed. Try again.")?;
    assert_eq!(
        network
            .requests()
            .iter()
            .filter(|r| r.url.ends_with("/oauth2/token"))
            .count(),
        2
    );
    app.press("Try again")?;
    app.wait_for("Quiet morning")?;
    assert!(
        network
            .requests()
            .last()
            .unwrap()
            .headers
            .iter()
            .any(|(_, v)| v == "Bearer new")
    );
    Ok(())
}

#[test]
fn a_photo_can_be_selected_removed_and_published_without_text() -> Result<(), String> {
    use nsh_core::picker::PickedFile;
    let mut routes = routes();
    routes.push(route(
        "POST https://api.x.com/2/media/upload",
        json!({"data":{"id":"51"}}),
    ));
    routes.push(route(
        "POST https://api.x.com/2/tweets",
        json!({"data":{"id":"88"}}),
    ));
    let (mut app, network) = sign_in(routes)?;
    app.wait_for("Quiet morning")?;
    app.press("label:Compose")?;
    app.answer_picks_myself();
    let photo = || {
        PickedFile::new(
            "image.jpg",
            "image/jpeg",
            nsh_core::ImageData::new(include_bytes!("../assets/kai.jpg")),
        )
    };
    for index in 0..2 {
        app.press("label:Add photos")?;
        app.answer_pick(vec![photo()])?;
        app.wait_for("label:Remove photo 1")?;
        if index == 0 {
            app.press("label:Remove photo 1")?;
        }
    }
    assert!(!network.requests().iter().any(|r| r.url.contains("/media/")));
    app.press("Post")?;
    app.wait_for("Post sent")?;
    let requests = network.requests();
    let writes = requests
        .iter()
        .filter(|r| r.method == "POST" && !r.url.ends_with("token"))
        .collect::<Vec<_>>();
    assert_eq!(writes.len(), 2);
    assert!(writes[0].url.ends_with("/media/upload"));
    assert_eq!(
        serde_json::from_slice::<Value>(body(writes[1])).unwrap(),
        json!({"media":{"media_ids":["51"]}})
    );
    Ok(())
}

#[test]
fn tapping_a_photo_opens_that_attachment_and_its_caption() -> Result<(), String> {
    let mut routes = routes();
    let mut data = page(
        json!([{"id":"12","author_id":"100","text":"A trip https://t.co/abc","attachments":{"media_keys":["a","b","c"]}}]),
    );
    data["includes"]["media"] = json!([
        {"media_key":"a","url":"https://pbs.twimg.com/first.jpg","alt_text":"The pass"},
        {"media_key":"b","url":"https://pbs.twimg.com/second.jpg","alt_text":"The lake"},
        {"media_key":"c","url":"https://pbs.twimg.com/third.jpg","alt_text":"The stars"}
    ]);
    routes[2] = route(HOME, data);
    let (mut app, _) = sign_in(routes)?;
    app.wait_for("A trip")?;
    app.press("label:The lake")?;
    app.wait_for("2 of 3")?;
    app.wait_for("The lake")?;
    app.press("label:Next photo")?;
    app.wait_for("3 of 3")?;
    app.wait_for("The stars")?;
    app.back()?;
    app.wait_for("A trip")
}

#[test]
fn a_long_post_has_a_preview_and_the_thread_shows_the_full_note() -> Result<(), String> {
    let mut routes = routes();
    let note = format!("{}End of the walk.", "Through the woods. ".repeat(20));
    routes[2] = route(
        HOME,
        page(json!([{
            "id":"11","author_id":"100","text":"Short excerpt","note_post":{"text":note}
        }])),
    );
    routes.push(route(
        "GET https://api.x.com/2/tweets/search/recent*",
        page(json!([])),
    ));
    let (mut app, _) = sign_in(routes)?;
    app.wait_for("label:Open post")?;
    let visible = app.screen().texts().join(" ");
    assert!(visible.contains("Through the woods."));
    assert!(visible.contains("Show more"));
    assert!(!visible.contains("End of the walk."));
    app.press("label:Open post")?;
    app.wait_for(&note)?;
    app.back()?;
    assert!(app.screen().texts().join(" ").contains("Show more"));
    Ok(())
}

#[test]
fn composer_counts_wide_text_short_links_and_joined_emoji() -> Result<(), String> {
    let mut app = offline()?;
    app.press("label:Compose")?;
    app.type_text(
        "id:draft",
        "漢字 👩🏽‍💻 https://example.org/news/long-path-a-long-long-way",
    )?;
    app.wait_for("249")?;
    app.type_text("id:draft", &format!(" {}", "漢".repeat(127)))?;
    app.wait_for("-6")
}

#[test]
fn closing_an_unfinished_post_can_keep_the_text_or_discard_it() -> Result<(), String> {
    let mut app = offline()?;
    app.answer_dialogs_myself();
    app.press("label:Compose")?;
    app.type_text("id:draft", "A quiet morning")?;
    app.press("Cancel")?;
    app.answer_dialog(DialogAnswer::Press("Keep editing".into()))?;
    app.wait_for("265")?;
    app.back()?;
    app.answer_dialog(DialogAnswer::Press("Discard".into()))?;
    app.wait_for(LEAD)?;
    app.press("label:Compose")?;
    app.wait_for("280")?;
    app.press("Cancel")?;
    assert!(app.pending_dialog().is_none());
    Ok(())
}

#[test]
fn quotes_and_replies_use_distinct_post_relationships() -> Result<(), String> {
    let mut routes = routes();
    routes.push(route(
        "POST https://api.x.com/2/tweets",
        json!({"data":{"id":"2"}}),
    ));
    let (mut app, network) = sign_in(routes)?;
    app.wait_for("Quiet morning")?;
    app.press("label:Reply")?;
    app.type_text("id:draft", "Here too!")?;
    app.press("text:Reply")?;
    app.wait_for("Post sent")?;
    app.press("label:More actions >> nth=1")?;
    app.press("Quote")?;
    app.type_text("id:draft", "From this morning")?;
    app.press("Post")?;
    app.wait_for("From this morning")?;
    let writes = network
        .requests()
        .iter()
        .filter(|r| r.url.ends_with("/tweets"))
        .map(|r| serde_json::from_slice::<Value>(body(r)).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        writes,
        vec![
            json!({"text":"Here too!","reply":{"in_reply_to_tweet_id":"1"}}),
            json!({"text":"From this morning","quote_tweet_id":"1"})
        ]
    );
    Ok(())
}

#[test]
fn top_and_latest_search_request_different_sort_orders() -> Result<(), String> {
    let mut routes = routes();
    routes.push((
        "GET https://api.x.com/2/tweets/search/recent*".into(),
        StubRoute::Handler(Arc::new(|request, reply| {
            let url = Url::parse(&request.url).unwrap();
            let text = match (
                param(&url, "query").as_str(),
                param(&url, "sort_order").as_str(),
            ) {
                ("morning walks", "relevancy") => "Most relevant walk",
                ("morning walks", "recency") => "Newest walk",
                _ => "Other",
            };
            reply.send(response(
                200,
                page(json!([{"id":"5","author_id":"100","text":text}])),
            ));
        })),
    ));
    let (mut app, _) = sign_in(routes)?;
    app.wait_for("Quiet morning")?;
    app.press("label:Search")?;
    app.type_text("id:search", "morning walks")?;
    app.submit("id:search")?;
    app.wait_for("Most relevant walk")?;
    app.press("Latest")?;
    app.wait_for("Newest walk")?;
    assert!(!app.screen().texts().contains(&"Most relevant walk"));
    Ok(())
}

#[test]
fn people_search_opens_a_profile_and_honors_a_pending_follow_request() -> Result<(), String> {
    let mut routes = routes();
    let author =
        json!({"id":"42","name":"Lou Hill","username":"lou","description":"On the trail."});
    routes.extend([
        route("GET https://api.x.com/2/users/search*",json!({"data":[author]})),
        route("GET https://api.x.com/2/tweets/search/recent*",json!({"data":[]})),
        route("GET https://api.x.com/2/users/42/tweets*",json!({
            "data":[{"id":"9","author_id":"42","text":"On the hill"}],"includes":{"users":[author]}
        })),
        route("POST https://api.x.com/2/users/100/following",json!({"data":{"following":false,"pending_follow":true}})),
    ]);
    let (mut app, network) = sign_in(routes)?;
    app.wait_for("Quiet morning")?;
    app.press("label:Search")?;
    app.type_text("id:search", "@lou")?;
    app.submit("id:search")?;
    app.press("People")?;
    app.wait_for("Lou Hill")?;
    app.press("label:Lou Hill >> nth=0")?;
    app.wait_for("On the hill")?;
    app.press("label:Follow @lou")?;
    app.wait_for("Pending")?;
    app.back()?;
    app.wait_for("label:Pending @lou")?;
    let requests = network.requests();
    let follow = requests
        .iter()
        .find(|r| r.url.ends_with("/following"))
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(body(follow)).unwrap()["target_user_id"],
        "42"
    );
    Ok(())
}

#[test]
fn cancelling_inbox_access_leaves_the_signed_in_feed_usable() -> Result<(), String> {
    let (mut app, network) = sign_in(routes())?;
    app.wait_for("Quiet morning")?;
    app.press("label:Messages")?;
    app.wait_for("Connect inbox")?;
    assert!(!network.requests().iter().any(|r| r.url.contains("/chat/")));
    app.press("Connect inbox")?;
    app.wait_for("Finish signing in on X")?;
    let url = Url::parse(app.screen().opened_urls().last().unwrap()).unwrap();
    assert!(
        param(&url, "scope")
            .split_whitespace()
            .any(|s| s == "dm.read")
    );
    app.press("Cancel")?;
    app.press("label:Home")?;
    app.wait_for("Quiet morning")?;
    assert!(!network.requests().iter().any(|r| r.url.contains("/chat/")));
    Ok(())
}

#[test]
fn connected_inbox_requests_metadata_and_opens_a_conversation_in_x_chat() -> Result<(), String> {
    let mut routes = routes();
    routes.push(route("GET https://api.x.com/2/chat/conversations*",json!({
        "data":[{"id":"77","participant_ids":["100","42"],"unread":true,"updated_at":"2026-02-01T10:00:00Z"}],
        "includes":{"users":[user(),{"id":"42","name":"Lou Hill","username":"lou"}]}
    })));
    let (mut app, network) = sign_in(routes)?;
    app.wait_for("Quiet morning")?;
    app.press("label:Messages")?;
    app.press("Connect inbox")?;
    app.wait_for("Finish signing in on X")?;
    let url = Url::parse(app.screen().opened_urls().last().unwrap()).unwrap();
    complete(&mut app, &url)?;
    app.wait_for("Lou Hill")?;
    app.wait_for("label:Unread")?;
    app.press("Lou Hill")?;
    assert_eq!(
        app.screen().opened_urls().last().unwrap(),
        "https://x.com/i/chat/77"
    );
    assert_eq!(
        network
            .requests()
            .iter()
            .filter(|r| r.url.contains("/chat/"))
            .count(),
        1
    );
    Ok(())
}

#[test]
fn switching_accounts_while_granting_inbox_access_does_not_mix_sessions() -> Result<(), String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    let mut routes = routes();
    let granted = AtomicBool::new(false);
    routes[1] = (
        "GET https://api.x.com/2/users/me*".into(),
        StubRoute::Handler(Arc::new(move |_, reply| {
            let me = if granted.swap(true, Ordering::SeqCst) {
                json!({"id":"200","username":"other","name":"Other account"})
            } else {
                user()
            };
            reply.send(response(200, json!({"data":me})));
        })),
    );
    let (mut app, network) = sign_in(routes)?;
    app.wait_for("Quiet morning")?;
    app.press("label:Messages")?;
    app.press("Connect inbox")?;
    app.wait_for("Finish signing in on X")?;
    let url = Url::parse(app.screen().opened_urls().last().unwrap()).unwrap();
    complete(&mut app, &url)?;
    app.wait_for("Use the same X account for your inbox.")?;
    app.press("label:Home")?;
    app.wait_for("Quiet morning")?;
    assert!(
        !network
            .requests()
            .iter()
            .any(|r| r.url.contains("/chat/") || r.url.contains("/users/200/"))
    );
    Ok(())
}

#[test]
fn signing_out_removes_the_active_account_and_requires_a_new_grant() -> Result<(), String> {
    let (mut app, network) = sign_in(routes())?;
    app.wait_for("Quiet morning")?;
    app.press("label:Account menu")?;
    app.press("Sign out")?;
    app.wait_for("Explore offline")?;
    assert!(!app.screen().texts().contains(&"Quiet morning"));
    let old = Url::parse(app.screen().opened_urls().last().unwrap()).unwrap();
    complete(&mut app, &old)?;
    assert_eq!(
        network
            .requests()
            .iter()
            .filter(|r| r.url.ends_with("/oauth2/token"))
            .count(),
        1
    );
    app.press("Developer sign-in")?;
    app.wait_for("Finish signing in on X")?;
    assert_ne!(
        param(&old, "state"),
        param(
            &Url::parse(app.screen().opened_urls().last().unwrap()).unwrap(),
            "state"
        )
    );
    Ok(())
}

#[test]
fn normal_sign_in_needs_no_developer_setup_and_can_be_cancelled() -> Result<(), String> {
    let (mut app, network) = start(MemoryStorage::new([]), vec![])?;
    app.wait_for("Sign in with X")?;
    app.press("Sign in with X")?;
    app.wait_for("Sign in · x.com")?;
    assert!(app.screen().id("id:client").is_err());
    assert!(app.screen().opened_urls().is_empty());
    app.open_with_url("dev.kosumi.xen://oauth?code=unrelated&state=anything")?;
    app.press("label:Close")?;
    app.wait_for("Explore offline")?;
    app.press("Explore offline")?;
    app.wait_for(LEAD)?;
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn typing_gives_the_hosted_form_room_and_hides_reload_and_the_footer() -> Result<(), String> {
    let (mut app, network) = start(MemoryStorage::new([]), vec![])?;
    app.wait_for("Sign in with X")?;
    app.press("Sign in with X")?;
    app.wait_for("Sign in on X. Home opens automatically.")?;
    app.set_environment("keyboard opens", |env| env.keyboard_height = Points(320.))?;
    app.wait_for("Hide keyboard")?;
    assert!(
        !app.screen()
            .texts()
            .contains(&"Sign in on X. Home opens automatically.")
    );
    assert!(!app.screen().texts().contains(&"Reload"));
    app.press("Hide keyboard")?;
    app.set_environment("keyboard closes", |env| env.keyboard_height = Points(0.))?;
    app.wait_for("Reload")?;
    app.wait_for("Sign in on X. Home opens automatically.")?;
    assert!(network.requests().is_empty());
    assert!(app.screen().opened_urls().is_empty());
    Ok(())
}

#[test]
fn incomplete_sign_in_stays_open_across_network_changes() -> Result<(), String> {
    let (mut app, network) = start(MemoryStorage::new([]), vec![])?;
    app.wait_for("Sign in with X")?;
    app.press("Sign in with X")?;
    app.wait_for("Sign in on X. Home opens automatically.")?;
    assert!(!app.screen().texts().contains(&"Continue"));
    assert!(app.screen().id("label:Check sign-in").is_err());
    app.wait(Duration::from_secs(12))?;
    let incomplete = "Sign in on X. Home opens automatically.";
    app.wait_for(incomplete)?;
    app.set_environment("disconnect", |env| env.network.kind = NetworkKind::None)?;
    app.wait_for("You’re offline. Reconnect to finish signing in.")?;
    app.set_environment("reconnect", |env| env.network.kind = NetworkKind::Wifi)?;
    app.wait_for(incomplete)?;
    app.press("label:Reload sign-in")?;
    app.wait_for("Sign in on X. Home opens automatically.")?;
    app.press("label:Close")?;
    app.wait_for("Explore offline")?;
    assert!(network.requests().is_empty());
    assert!(app.screen().opened_urls().is_empty());
    Ok(())
}

#[test]
fn slow_sign_in_stays_open_and_reload_keeps_the_original_deadline() -> Result<(), String> {
    let (mut app, network) = start(MemoryStorage::new([]), vec![])?;
    app.wait_for("Sign in with X")?;
    app.press("Sign in with X")?;
    app.wait_for("Loading x.com…")?;
    app.wait(Duration::from_secs(9))?;
    app.wait_for("X is still loading. You can wait or reload.")?;
    app.wait(Duration::from_secs(40))?;
    app.press("label:Reload sign-in")?;
    assert!(app.screen().id("label:Check sign-in").is_err());
    app.wait_for("Sign in on X. Home opens automatically.")?;
    app.wait(Duration::from_secs(552))?;
    app.wait_for("Sign-in timed out. Start again.")?;
    app.press("Try again")?;
    app.wait_for("Loading x.com…")?;
    app.press("label:Close")?;
    app.wait_for("Explore offline")?;
    assert!(network.requests().is_empty());
    assert!(app.screen().opened_urls().is_empty());
    Ok(())
}

#[test]
fn cancelling_sign_in_from_preview_does_not_shorten_the_next_attempt() -> Result<(), String> {
    let mut app = offline()?;
    app.press("label:Account menu")?;
    app.press("Sign in with X")?;
    app.wait_for("Loading x.com…")?;
    app.wait(Duration::from_secs(120))?;
    app.back()?;
    app.wait_for(LEAD)?;
    app.press("label:Account menu")?;
    app.press("Sign in with X")?;
    app.wait_for("Loading x.com…")?;
    // The first attempt's ten minutes have now elapsed.
    app.wait(Duration::from_secs(490))?;
    app.press("label:Reload sign-in")?;
    app.back()?;
    app.wait_for(LEAD)?;
    assert!(app.screen().opened_urls().is_empty());
    Ok(())
}
