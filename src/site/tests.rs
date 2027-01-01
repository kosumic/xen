//! Synthetic top-level WebView locations. The browser tests run the actual
//! page filter, including document reuse and changes made after page load.
use super::{
    cache::Post,
    login::{self, Page, PageStatus},
    preview::{CachedRow, SavedFeed, SavedHome},
};
use nsh_core::platform::{Idiom, NetworkKind, Os};
use nsh_engine::{Clock, EngineConfig, Environment, Points, Root, Size};
use nsh_testing::{Headless, MemoryStorage, StubNetwork};
use std::{
    cell::RefCell,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

#[derive(Default)]
struct WebView {
    url: &'static str,
    preview: Option<Preview>,
    backgrounded: bool,
}

#[derive(Clone, Copy)]
enum Preview {
    Image,
    Posts,
}

pub(super) fn saved_preview() -> Option<SavedHome> {
    let preview = CURRENT.with_borrow(|view| view.lock().unwrap().preview)?;
    Some(match preview {
        Preview::Image => SavedHome::Image(nsh_core::element::ImageSrc::rgba(1, 1, [0, 0, 0, 255])),
        Preview::Posts => SavedHome::Posts(SavedFeed {
            account: None,
            tab: 2,
            labels: vec!["For you".into(), "Following".into(), "Reading".into()],
            sizes: Vec::new(),
            typography: None,
            footer: None,
            posts: (1..=20)
                .map(|id| CachedRow {
                    post: Post {
                        id: id.to_string(),
                        name: "Lee".into(),
                        handle: "lee".into(),
                        text: format!("Saved post {id}"),
                        media: None,
                        published: None,
                    },
                    saved: 1_800_000_000,
                    avatar: None,
                    photo: None,
                    card: None,
                })
                .collect(),
        }),
    })
}

thread_local! {
    static CURRENT: RefCell<Arc<Mutex<WebView>>> = RefCell::default();
}

pub(super) async fn leave_home() -> login::Result<()> {
    CURRENT.with_borrow(|view| view.lock().unwrap().backgrounded = true);
    Ok(())
}

pub(super) async fn page_status(_: nsh_core::NodeId) -> Option<PageStatus> {
    let url = CURRENT.with_borrow(|view| view.lock().unwrap().url);
    Some(PageStatus {
        progress: 100,
        page: Some(login::page(url)?),
        can_go_back: url != login::HOME,
    })
}

fn navigate(app: &mut Headless, url: &'static str) -> Result<(), String> {
    CURRENT.with_borrow(|view| view.lock().unwrap().url = url);
    app.wait(Duration::from_millis(1100))
}

fn controls_appear(app: &mut Headless) -> Result<(), String> {
    message(app, "xen:ready")
}

fn message(app: &mut Headless, data: &str) -> Result<(), String> {
    let id = app.screen().id("id:x.com")?;
    app.engine().control().dispatch_event(
        id,
        nsh_core::EventKind::Message,
        nsh_core::EventPayload::Map(vec![("data", nsh_core::PayloadValue::Str(data.into()))]),
    );
    app.wait(Duration::from_millis(100))
}

fn start(storage: Arc<MemoryStorage>) -> Result<(Headless, Arc<StubNetwork>), String> {
    launch(storage, None)
}

fn launch(
    storage: Arc<MemoryStorage>,
    preview: Option<Preview>,
) -> Result<(Headless, Arc<StubNetwork>), String> {
    boot(storage, preview, NetworkKind::Wifi)
}

fn boot(
    storage: Arc<MemoryStorage>,
    preview: Option<Preview>,
    connection: NetworkKind,
) -> Result<(Headless, Arc<StubNetwork>), String> {
    let view = Arc::new(Mutex::new(WebView {
        url: if preview.is_some() {
            login::HOME
        } else {
            login::LOGIN
        },
        preview,
        backgrounded: false,
    }));
    CURRENT.set(view.clone());
    let clock = Clock::manual(SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000));
    let network =
        Arc::new(StubNetwork::new::<nsh_testing::StubRoute>([]).with_clock(clock.clone()));
    let root = Root::new::<crate::App>(move || CURRENT.set(view.clone()));
    let mut config = EngineConfig::new(root);
    config.environment = Environment {
        os: Os::Android,
        idiom: Idiom::Phone,
        ..Default::default()
    };
    config.environment.network.kind = connection;
    config.viewport = Size::new(Points(410.), Points(890.));
    config.storage = Some(storage);
    config.network = Some(network.clone());
    config.clock = clock;
    let mut app = Headless::start(config).map_err(|e| e.to_string())?;
    if connection != NetworkKind::None {
        app.wait_for("id:x.com")?;
    }
    Ok((app, network))
}

#[test]
fn opening_and_closing_posts_and_profiles_keeps_the_same_full_height_webview() -> Result<(), String>
{
    for header_first in [true, false] {
        let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
        let (mut app, _) = start(storage)?;
        app.set_environment("Pixel gesture navigation", |env| {
            env.safe_area.top = Points(68.);
            env.safe_area.bottom = Points(24.);
        })?;
        navigate(&mut app, login::HOME)?;
        message(&mut app, "xen:home-tabs:116")?;
        controls_appear(&mut app)?;
        let original = app.screen().id("id:x.com")?;
        let full_height = |app: &Headless| -> Result<(), String> {
            assert_eq!(app.screen().id("id:x.com")?, original);
            let bounds = app.screen().layout("id:x.com")?.unwrap().bounds;
            assert_eq!(bounds.origin.y, Points(0.));
            assert_eq!(bounds.size.height, Points(890.));
            Ok(())
        };
        full_height(&app)?;
        for destination in [
            "https://x.com/lee/status/42",
            "https://x.com/i/web/status/42?ref=home",
            "https://x.com/Lee_2",
            "https://x.com/lee/media?ref=profile",
        ] {
            for (url, header) in [
                (destination, "xen:detail-tabs"),
                (login::HOME, "xen:home-tabs:116"),
            ] {
                // The website can switch headers before Android observes the new URL,
                // or the new URL can arrive while the old header is still visible.
                if header_first {
                    message(&mut app, header)?;
                    full_height(&app)?;
                }
                navigate(&mut app, url)?;
                full_height(&app)?;
                message(&mut app, header)?;
                full_height(&app)?;
            }
        }
        navigate(&mut app, "https://x.com/lee/status/42/photo/1")?;
        assert_eq!(
            app.screen().layout("id:x.com")?.unwrap().bounds.origin.y,
            Points(68.)
        );
    }
    Ok(())
}

#[test]
fn back_follows_the_visible_page_even_during_fast_in_page_navigation() -> Result<(), String> {
    let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
    let (mut app, _) = launch(storage, Some(Preview::Image))?;
    let original = app.screen().id("id:x.com")?;
    controls_appear(&mut app)?;
    let post = "https://x.com/lee/status/42";
    for (from, to, should_leave) in [(login::HOME, post, false), (post, login::HOME, true)] {
        navigate(&mut app, from)?;
        // A history-only change immediately followed by Back. No WebView
        // navigation callback or polling interval in between.
        CURRENT.with_borrow(|view| view.lock().unwrap().url = to);
        app.back()?;
        app.wait(Duration::from_millis(100))?;
        let left = CURRENT.with_borrow(|view| view.lock().unwrap().backgrounded);
        assert_eq!(left, should_leave, "Back from {to}");
        assert_eq!(app.screen().id("id:x.com")?, original);
    }
    Ok(())
}

#[test]
fn a_cached_image_yields_to_the_same_webview_without_a_manual_step() -> Result<(), String> {
    let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
    let (mut app, network) = launch(storage, Some(Preview::Image))?;
    let id = app.screen().id("id:x.com")?;
    app.wait_for("id:home-preview")?;
    navigate(&mut app, login::HOME)?;
    assert!(app.screen().texts().is_empty());
    controls_appear(&mut app)?;
    assert_eq!(app.screen().count("id:home-preview")?, 0);
    assert_eq!(app.screen().id("id:x.com")?, id);
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn a_saved_image_never_covers_sign_in_verification_or_another_page() -> Result<(), String> {
    let (app, _) = launch(MemoryStorage::new([]), Some(Preview::Image))?;
    assert_eq!(app.screen().count("id:home-preview")?, 0);
    for url in [
        login::LOGIN,
        "https://x.com/account/access",
        "https://x.com/account/switch",
        "https://x.com/i/jf/onboarding/web/login",
        "https://x.com/i/chat",
        "https://x.com/settings",
    ] {
        let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
        let (mut app, _) = launch(storage, Some(Preview::Image))?;
        app.wait_for("id:home-preview")?;
        navigate(&mut app, url)?;
        assert_eq!(app.screen().count("id:home-preview")?, 0);
        navigate(&mut app, login::HOME)?;
        assert_eq!(app.screen().count("id:home-preview")?, 0);
    }
    Ok(())
}

#[test]
fn a_stalled_page_keeps_the_preview_and_offers_reload() -> Result<(), String> {
    let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
    let (mut app, _) = launch(storage, Some(Preview::Image))?;
    app.wait_for("id:home-preview")?;
    app.wait(Duration::from_secs(9))?;
    app.wait_for("Reload")?;
    assert_eq!(app.screen().count("id:home-preview")?, 1);
    app.press("Reload")?;
    assert_eq!(app.screen().count("id:home-preview")?, 0);
    Ok(())
}

#[test]
fn saved_posts_start_in_home_and_live_controls_do_not_replace_the_list() -> Result<(), String> {
    let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
    let (mut app, _) = launch(storage, Some(Preview::Posts))?;
    app.set_environment("Pixel", |env| {
        env.safe_area.top = Points(68.);
        env.safe_area.bottom = Points(24.);
        env.font_scale = 1.3;
    })?;
    app.wait_for("Saved post 1")?;
    for control in [
        "For you",
        "Following",
        "Reading",
        "Compose a post",
        "Home",
        "Search",
    ] {
        app.wait_for(control)?;
    }
    let list = app.screen().id("id:saved-feed")?;
    let web = app.screen().id("id:x.com")?;
    let bounds = app.screen().layout("id:saved-feed")?.unwrap().bounds;
    assert_eq!(bounds.origin.y, Points(184.));
    assert_eq!(bounds.origin.y + bounds.size.height, Points(810.));
    navigate(&mut app, login::HOME)?;
    message(&mut app, "xen:home-tabs:116")?;
    assert_eq!(app.screen().id("id:saved-feed")?, list);
    assert_eq!(
        app.screen().layout("id:saved-feed")?.unwrap().bounds,
        bounds
    );
    message(&mut app, "xen:home-tabs:178")?; // a live event arrived
    assert_eq!(
        app.screen()
            .layout("id:saved-feed")?
            .unwrap()
            .bounds
            .origin
            .y,
        Points(246.)
    );
    app.wait_for("Saved post 1")?;
    message(&mut app, "xen:ready")?;
    assert_eq!(app.screen().id("id:x.com")?, web);
    assert!(!app.screen().shows("Saved post 1"));
    Ok(())
}

#[test]
fn a_failed_timeline_keeps_the_web_retry_above_the_same_saved_posts() -> Result<(), String> {
    let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
    let (mut app, _) = launch(storage, Some(Preview::Posts))?;
    navigate(&mut app, login::HOME)?;
    message(&mut app, "xen:home-tabs:116")?;
    let list = app.screen().id("id:saved-feed")?;
    let web = app.screen().id("id:x.com")?;
    message(&mut app, "xen:home-retry:348")?;
    app.wait(Duration::from_secs(10))?;
    assert_eq!(
        app.screen()
            .layout("id:saved-feed")?
            .unwrap()
            .bounds
            .origin
            .y,
        Points(348.)
    );
    assert_eq!(app.screen().id("id:saved-feed")?, list);
    assert!(!app.screen().shows("Reload"));
    message(&mut app, "xen:home-retry:0")?;
    assert_eq!(
        app.screen()
            .layout("id:saved-feed")?
            .unwrap()
            .bounds
            .origin
            .y,
        Points(116.)
    );
    message(&mut app, "xen:ready")?;
    assert_eq!(app.screen().id("id:x.com")?, web);
    assert!(!app.screen().shows("Saved post 1"));
    Ok(())
}

#[test]
fn only_a_fresh_home_document_restores_saved_posts_after_startup() -> Result<(), String> {
    let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
    let (mut app, _) = launch(storage, Some(Preview::Posts))?;
    let web = app.screen().id("id:x.com")?;
    navigate(&mut app, login::HOME)?;
    controls_appear(&mut app)?;
    // Back from a profile and repeated Home callbacks keep the live feed.
    navigate(&mut app, "https://x.com/lee")?;
    navigate(&mut app, login::HOME)?;
    let document = |app: &mut Headless, url: &str, loading: bool| {
        app.engine().control().dispatch_event(
            web,
            nsh_core::EventKind::NavigationStateChange,
            nsh_core::EventPayload::Map(vec![
                ("url", nsh_core::PayloadValue::Str(url.into())),
                ("loading", nsh_core::PayloadValue::Bool(loading)),
            ]),
        );
        app.wait(Duration::from_millis(100))
    };
    document(&mut app, login::HOME, false)?;
    assert!(!app.screen().shows("Saved post 1"));
    document(&mut app, "https://x.com/home?from=link", true)?;
    assert!(!app.screen().shows("Saved post 1"));
    document(&mut app, login::HOME, true)?;
    app.wait_for("Saved post 1")?;
    controls_appear(&mut app)?;
    assert!(!app.screen().shows("Saved post 1"));
    assert_eq!(app.screen().id("id:x.com")?, web);
    Ok(())
}

#[test]
fn a_signed_in_launch_without_saved_posts_can_navigate_before_x_loads() -> Result<(), String> {
    for control in [
        "Search",
        "Notifications",
        "Direct Messages",
        "Compose a post",
    ] {
        let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
        let (mut app, network) = start(storage)?;
        let web = app.screen().id("id:x.com")?;
        app.wait_for("Loading Home")?;
        assert_eq!(app.screen().count("id:saved-feed")?, 0);
        app.press(control)?;
        assert!(!app.screen().shows("Loading Home"), "{control}");
        assert_eq!(app.screen().id("id:x.com")?, web);
        assert!(network.requests().is_empty());
    }
    Ok(())
}

#[test]
fn empty_home_gives_way_to_live_posts_prompts_and_recovery() -> Result<(), String> {
    for event in [
        "xen:ready",
        "xen:ready:[[\"42\",116]]",
        "xen:home-retry:160",
        "xen:account-change",
    ] {
        let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
        let (mut app, _) = start(storage)?;
        let web = app.screen().id("id:x.com")?;
        navigate(&mut app, login::HOME)?;
        message(&mut app, "xen:home-tabs:116")?;
        app.wait_for("Loading Home")?;
        app.wait(Duration::from_secs(8))?;
        app.wait_for("Reload")?;
        assert!(!app.screen().shows("Clear saved posts"));
        message(&mut app, event)?;
        assert!(!app.screen().shows("Loading Home"), "{event}");
        assert_eq!(app.screen().id("id:x.com")?, web);
    }
    let (app, _) = start(MemoryStorage::new([]))?;
    assert!(!app.screen().shows("Loading Home"));
    Ok(())
}

#[test]
fn home_actions_work_while_waiting_for_the_first_live_post() -> Result<(), String> {
    for control in ["Search", "Notifications", "Compose a post", "Saved post 1"] {
        let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
        let (mut app, _) = launch(storage, Some(Preview::Posts))?;
        app.wait_for("Saved post 1")?;
        let web = app.screen().id("id:x.com")?;
        app.press(control)?;
        assert!(!app.screen().shows("Saved post 1"), "{control}");
        assert_eq!(app.screen().id("id:x.com")?, web);
    }
    Ok(())
}

#[test]
fn saved_home_can_scroll_to_the_last_post_return_to_the_top_and_clear() -> Result<(), String> {
    let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
    let (mut app, network) = boot(storage, Some(Preview::Posts), NetworkKind::None)?;
    app.wait_for("Saved post 1")?;
    for control in ["Home", "Following"] {
        app.scroll("id:saved-feed", Points(3000.))?;
        app.wait_for("Saved post 20")?;
        app.press("Saved post 20")?;
        app.wait_for("Reconnect to open this post on X.")?;
        app.press(control)?;
        app.wait_for("Saved post 1")?;
    }
    app.scroll("id:saved-feed", Points(3000.))?;
    app.press("Clear saved posts")?;
    app.wait_for("You’re offline. Reconnect and try again.")?;
    assert!(!app.screen().shows("Saved post 1"));
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn restored_posts_yield_to_live_home_even_after_scrolling() -> Result<(), String> {
    for (scroll, ready) in [
        (false, "xen:ready"),
        (true, "xen:ready"),
        (true, r#"xen:ready:[["11",1100],["12",1200]]"#),
        (true, r#"xen:ready:[["98765",100]]"#),
        (true, "xen:ready:invalid layout"),
    ] {
        let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
        let (mut app, network) = launch(storage, Some(Preview::Posts))?;
        app.wait_for("Saved post 1")?;
        for label in ["Saved Home", "Show live", "Live ready", "Clear saved posts"] {
            assert!(!app.screen().shows(label));
        }
        let live = app.screen().id("id:x.com")?;
        if scroll {
            app.scroll("id:saved-feed", Points(476.))?;
        }
        message(&mut app, ready)?;
        assert_eq!(app.screen().count("id:home-preview")?, 0);
        assert_eq!(app.screen().id("id:x.com")?, live);
        assert!(network.requests().is_empty());
    }
    Ok(())
}

#[test]
fn a_prompt_or_account_change_always_ends_saved_reading() -> Result<(), String> {
    for event in ["xen:ready", "xen:account-change"] {
        let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
        let (mut app, _) = launch(storage, Some(Preview::Posts))?;
        app.wait_for("id:home-preview")?;
        app.scroll("id:saved-feed", Points(600.))?;
        message(&mut app, event)?;
        assert_eq!(app.screen().count("id:home-preview")?, 0);
    }
    let (app, _) = launch(MemoryStorage::new([]), Some(Preview::Posts))?;
    assert_eq!(app.screen().count("id:home-preview")?, 0);
    Ok(())
}

#[test]
fn opening_the_keyboard_immediately_uncovers_the_website() -> Result<(), String> {
    for saved in [None, Some(Preview::Image), Some(Preview::Posts)] {
        let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
        let (mut app, _) = launch(storage, saved)?;
        navigate(&mut app, login::HOME)?;
        app.set_environment("keyboard opens", |env| env.keyboard_height = Points(320.))?;
        assert!(!app.screen().shows("Loading Home"));
        assert_eq!(app.screen().count("id:home-preview")?, 0);
        app.set_environment("keyboard closes", |env| env.keyboard_height = Points(0.))?;
        assert_eq!(app.screen().count("id:home-preview")?, 0);
        assert!(!app.screen().shows("Loading Home"));
    }
    Ok(())
}

#[test]
fn a_failed_home_refresh_preserves_saved_reading_and_retry() -> Result<(), String> {
    let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
    let (mut app, network) = launch(storage, Some(Preview::Posts))?;
    app.wait_for("Saved post 1")?;
    app.wait(Duration::from_secs(9))?;
    app.press("Reload")?;
    app.wait_for("Saved post 1")?;
    let id = app.screen().id("id:x.com")?;
    app.engine().control().dispatch_event(
        id,
        nsh_core::EventKind::Error,
        nsh_core::EventPayload::Error {
            message: "Connection failed".into(),
        },
    );
    app.wait_for("Close")?;
    app.wait_for("Saved post 1")?;
    app.press("Try again")?;
    app.wait_for("id:x.com")?;
    app.wait_for("Saved post 1")?;
    controls_appear(&mut app)?;
    assert_eq!(app.screen().count("id:home-preview")?, 0);
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn cold_offline_start_opens_saved_home_or_clear_recovery_without_waiting() -> Result<(), String> {
    for saved in [Some(Preview::Posts), None] {
        let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
        let (mut app, network) = boot(storage, saved, NetworkKind::None)?;
        if saved.is_some() {
            app.wait_for("Saved post 1")?;
            app.wait_for("You’re offline")?;
            app.wait(Duration::from_secs(10))?;
            assert!(!app.screen().shows("Reload"));
            app.press("Close")?;
        }
        app.wait_for("You’re offline. Reconnect and try again.")?;
        assert_eq!(app.screen().count("id:x.com")?, 0);
        assert!(network.requests().is_empty());
        app.set_environment("connect", |env| env.network.kind = NetworkKind::Wifi)?;
        // The reader was already dismissed. Keep recovery under user control.
        app.press("Try again")?;
        app.wait_for("id:x.com")?;
    }
    Ok(())
}

#[test]
fn reconnecting_while_reading_refreshes_home_without_losing_the_list() -> Result<(), String> {
    let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
    let (mut app, network) = launch(storage, Some(Preview::Posts))?;
    app.wait_for("Saved post 1")?;
    let id = app.screen().id("id:x.com")?;
    app.set_environment("disconnect", |env| env.network.kind = NetworkKind::None)?;
    app.engine().control().dispatch_event(
        id,
        nsh_core::EventKind::Error,
        nsh_core::EventPayload::Error {
            message: "Connection failed".into(),
        },
    );
    app.wait_for("Close")?;
    app.press("Saved post 1")?;
    app.wait_for("Reconnect to open this post on X.")?;
    assert_eq!(app.screen().count("id:x.com")?, 0);
    app.scroll("id:saved-feed", Points(430.))?;
    app.set_environment("reconnect", |env| env.network.kind = NetworkKind::Wifi)?;
    app.wait_for("id:x.com")?;
    app.wait_for("id:saved-feed")?;
    controls_appear(&mut app)?;
    assert_eq!(app.screen().count("id:home-preview")?, 0);
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn a_loaded_document_with_only_the_logo_still_offers_recovery() -> Result<(), String> {
    let storage = MemoryStorage::new([]);
    let (mut app, network) = start(storage.clone())?;
    let before = storage.entries();
    let page = app.screen().id("id:x.com")?;
    // WebView already reports a complete document, but X hasn't drawn its UI.
    navigate(&mut app, login::LOGIN)?;
    assert!(!app.screen().shows("Reload"));
    app.wait(Duration::from_secs(8))?;
    app.wait_for("Reload")?;
    controls_appear(&mut app)?;
    assert!(!app.screen().shows("Reload"));
    assert_eq!(storage.entries(), before);
    app.wait(Duration::from_secs(12))?;
    assert!(app.screen().texts().is_empty());
    assert_eq!(app.screen().id("id:x.com")?, page);
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn public_sign_in_redirects_do_not_resume_a_session_before_home() -> Result<(), String> {
    let storage = MemoryStorage::new([]);
    let (mut app, _) = start(storage.clone())?;
    let signed_out = storage.entries();
    for url in [
        login::LOGIN,
        "https://x.com/",
        "https://x.com/i/login",
        "https://x.com/continue?step=sign-in",
    ] {
        navigate(&mut app, url)?;
        assert_eq!(storage.entries(), signed_out, "{url}");
    }
    navigate(&mut app, login::HOME)?;
    assert_ne!(storage.entries(), signed_out);
    Ok(())
}

#[test]
fn a_saved_session_can_redirect_through_login_before_the_document_finishes() -> Result<(), String> {
    let storage = MemoryStorage::new([("web-sign-in-open".into(), "show-website".into())]);
    let (mut app, _) = launch(storage, Some(Preview::Image))?;
    app.wait_for("id:home-preview")?;
    let id = app.screen().id("id:x.com")?;
    app.engine().control().dispatch_event(
        id,
        nsh_core::EventKind::NavigationStateChange,
        nsh_core::EventPayload::Map(vec![
            ("url", nsh_core::PayloadValue::Str(login::LOGIN.into())),
            ("loading", nsh_core::PayloadValue::Bool(true)),
        ]),
    );
    app.wait(Duration::from_millis(50))?;
    assert_eq!(app.screen().count("id:home-preview")?, 0);
    for url in ["https://x.com/continue", login::HOME] {
        navigate(&mut app, url)?;
        assert_eq!(app.screen().count("id:home-preview")?, 0);
    }
    Ok(())
}

#[test]
fn account_pages_keep_the_gesture_inset_despite_late_tab_messages() -> Result<(), String> {
    let (mut app, _) = start(MemoryStorage::new([]))?;
    app.set_environment("gesture navigation", |env| {
        env.safe_area.bottom = Points(24.);
    })?;
    controls_appear(&mut app)?;
    for (url, inset) in [
        (login::HOME, false),
        ("https://x.com/lee/status/42", false),
        ("https://x.com/account/access?next=/home", true),
        ("https://x.com/account/switch", true),
        ("https://x.com/i/jf/onboarding/web", true),
        ("https://x.com/i/jf/onboarding/web/login", true),
        ("https://x.com/search?q=login", false),
        ("https://x.com/i/flow/two_factor_authentication", true),
        ("https://x.com/settings/password", true),
        ("https://x.com/accounting/status/12", false),
        ("https://x.com/lee/status/42/photo/1", false),
        ("https://x.com/i/oauth2/authorize", true),
        (login::HOME, false),
        (login::LOGIN, true),
    ] {
        navigate(&mut app, url)?;
        message(&mut app, "xen:tabs")?;
        let height = app.screen().layout("id:x.com")?.unwrap().bounds.size.height;
        assert_eq!(height, Points(if inset { 866. } else { 890. }), "{url}");
    }
    Ok(())
}

#[test]
fn sign_in_only_resumes_after_home_finishes_loading() -> Result<(), String> {
    let storage = MemoryStorage::new([]);
    let (mut app, _) = start(storage.clone())?;
    let signed_out = storage.entries();
    let id = app.screen().id("id:x.com")?;
    for (url, loading) in [
        (login::HOME, true),
        ("https://x.com/account/access", true),
        (login::HOME, true),
        (login::HOME, false),
    ] {
        app.engine().control().dispatch_event(
            id,
            nsh_core::EventKind::NavigationStateChange,
            nsh_core::EventPayload::Map(vec![
                ("url", nsh_core::PayloadValue::Str(url.into())),
                ("loading", nsh_core::PayloadValue::Bool(loading)),
            ]),
        );
        app.wait(Duration::from_millis(50))?;
        assert_eq!(
            storage.entries() == signed_out,
            loading,
            "{url}, loading={loading}"
        );
    }
    Ok(())
}

#[test]
fn retry_reopens_sign_in_after_a_connection_error() -> Result<(), String> {
    let (mut app, _) = start(MemoryStorage::new([]))?;
    let id = app.screen().id("id:x.com")?;
    app.engine().control().dispatch_event(
        id,
        nsh_core::EventKind::Error,
        nsh_core::EventPayload::Error {
            message: "Connection failed".into(),
        },
    );
    app.wait_for("Try again")?;
    assert_eq!(app.screen().count("id:x.com")?, 0);
    app.press("Try again")?;
    app.wait_for("id:x.com")?;
    assert_eq!(app.screen().count("id:home-preview")?, 0);
    Ok(())
}

#[test]
fn sign_in_verification_home_and_conversations_stay_in_one_website() -> Result<(), String> {
    let storage = MemoryStorage::new([]);
    let (mut app, network) = start(storage.clone())?;
    let website = app.screen().id("id:x.com")?;
    for url in [
        login::LOGIN,
        "https://x.com/account/access?token=private-challenge",
        "https://x.com/home?source=private-query#private-title",
        "https://x.com/i/chat/private-conversation",
        "https://x.com/lee/status/42",
        login::HOME,
    ] {
        navigate(&mut app, url)?;
        assert_eq!(app.screen().id("id:x.com")?, website);
        assert!(app.screen().texts().is_empty());
    }
    assert!(app.screen().opened_urls().is_empty());
    assert!(network.requests().is_empty());
    assert_eq!(storage.entries().len(), 1);
    assert!(!format!("{:?}", storage.entries()).contains("private-"));
    Ok(())
}

#[test]
fn saved_website_and_reader_sessions_remain_signed_in_on_upgrade() -> Result<(), String> {
    for marker in [
        "render-home",
        "show-website",
        "website-only",
        "resume-site",
        "resume-home",
    ] {
        let storage = MemoryStorage::new([("web-sign-in-open".into(), marker.into())]);
        let (mut app, network) = start(storage.clone())?;
        // Opening the app must not discard an existing WebView session.
        assert_eq!(
            storage
                .entries()
                .get("web-sign-in-open")
                .map(String::as_str),
            Some(marker)
        );
        navigate(&mut app, login::HOME)?;
        controls_appear(&mut app)?;
        app.wait(Duration::from_secs(12))?;
        assert!(app.screen().texts().is_empty());
        assert_eq!(app.screen().count("id:x.com")?, 1);
        assert!(network.requests().is_empty());
        drop(app);
        let (mut app, _) = start(storage)?;
        navigate(&mut app, login::HOME)?;
        assert_eq!(app.screen().count("id:x.com")?, 1);
    }
    Ok(())
}

#[test]
fn adding_an_account_keeps_the_existing_session_through_the_chooser_and_login() -> Result<(), String>
{
    let storage = MemoryStorage::new([]);
    let (mut app, network) = start(storage.clone())?;
    navigate(&mut app, login::HOME)?;
    let saved = storage.entries();
    let website = app.screen().id("id:x.com")?;
    for page in [
        "https://x.com/account/switch",
        "https://x.com/i/jf/onboarding/web/login",
        "https://x.com/i/flow/login?redirect_after_login=%2Fhome",
    ] {
        navigate(&mut app, page)?;
        assert_eq!(app.screen().id("id:x.com")?, website);
        assert_eq!(storage.entries(), saved);
    }
    assert!(network.requests().is_empty());
    drop(app);

    // An interrupted account addition must still resume the existing session.
    let (mut app, _) = start(storage.clone())?;
    assert_eq!(storage.entries(), saved);
    assert_eq!(app.screen().count("id:home-preview")?, 0);
    navigate(&mut app, login::HOME)?;
    controls_appear(&mut app)?;
    assert!(app.screen().texts().is_empty());
    Ok(())
}

#[test]
fn a_return_to_login_cancels_session_resumption() -> Result<(), String> {
    let storage = MemoryStorage::new([]);
    let (mut app, network) = start(storage.clone())?;
    let signed_out = storage.entries();
    navigate(&mut app, "https://x.com/account/access?next=/home")?;
    assert_eq!(storage.entries(), signed_out);
    navigate(&mut app, login::HOME)?;
    assert_ne!(storage.entries(), signed_out);
    navigate(&mut app, login::LOGIN)?;
    assert_eq!(storage.entries(), signed_out);
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn only_the_exact_https_site_can_be_home() {
    for url in [
        "https://x.com.evil.test/home",
        "https://x.com@evil.test/home",
        "https://user@x.com/home",
        "https://x.com:8443/home",
        "http://x.com/home",
        "file:///home",
        "javascript:void(0)",
    ] {
        assert_eq!(login::page(url), None);
    }
    assert_eq!(login::page("https://x.com/home/?a=1#top"), Some(Page::Home));
    assert!(login::page("https://x.com/homework").is_some_and(|p| p != Page::Home));
    assert_eq!(
        login::page("https://x.com/login/?next=/home"),
        Some(Page::Login)
    );
}
