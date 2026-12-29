//! Exercise the website-only Android app with no account or live network.
use nsh_core::platform::{Idiom, NetworkKind, Os};
use nsh_engine::{Clock, EngineConfig, Environment, Points, Root, Size};
use nsh_testing::{Headless, MemoryStorage, StubNetwork};
use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

fn start() -> Result<(Headless, Arc<StubNetwork>), String> {
    let clock = Clock::manual(SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000));
    let network =
        Arc::new(StubNetwork::new::<nsh_testing::StubRoute>([]).with_clock(clock.clone()));
    let mut config = EngineConfig::new(Root::of::<xen::App>());
    config.viewport = Size::new(Points(410.), Points(890.));
    config.environment = Environment {
        os: Os::Android,
        idiom: Idiom::Phone,
        ..Default::default()
    };
    config.clock = clock;
    config.storage = Some(MemoryStorage::new([]));
    config.network = Some(network.clone());
    let mut app = Headless::start(config).map_err(|e| e.to_string())?;
    app.wait_for("id:x.com")?;
    Ok((app, network))
}

#[test]
fn the_website_uses_the_screen_without_a_native_launcher_or_toolbar() -> Result<(), String> {
    let (app, network) = start()?;
    let area = app.screen().layout("id:x.com")?.unwrap();
    assert!(!area.hidden && !area.clipped);
    assert_eq!(area.bounds.size, Size::new(Points(410.), Points(890.)));
    assert!(app.screen().texts().is_empty());
    assert!(app.screen().opened_urls().is_empty());
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn bottom_navigation_clears_the_gesture_area_or_keyboard_once() -> Result<(), String> {
    let (mut app, _) = start()?;
    app.set_environment("gesture navigation", |env| {
        env.safe_area.top = Points(24.);
        env.safe_area.bottom = Points(24.);
    })?;
    for keyboard in [0., 320., 0.] {
        app.set_environment("keyboard", |env| env.keyboard_height = Points(keyboard))?;
        let bounds = app.screen().layout("id:x.com")?.unwrap().bounds;
        assert_eq!(bounds.origin.y, Points(24.));
        assert_eq!(bounds.size.height, Points(890. - 24. - keyboard.max(24.)));
    }
    Ok(())
}

#[test]
fn scrolling_pages_extend_under_system_bars_and_keep_dialogs_clear() -> Result<(), String> {
    let (mut app, _) = start()?;
    app.set_environment("gesture navigation", |env| {
        env.safe_area.top = Points(24.);
        env.safe_area.bottom = Points(24.);
    })?;
    let original = app.screen().id("id:x.com")?;
    let report = |app: &mut Headless, message: &str| {
        app.engine().control().dispatch_event(
            original,
            nsh_core::EventKind::Message,
            nsh_core::EventPayload::Map(vec![(
                "data",
                nsh_core::PayloadValue::Str(message.into()),
            )]),
        );
        app.wait(Duration::from_millis(100))
    };
    let height = |app: &Headless| -> Result<Points, String> {
        assert_eq!(app.screen().id("id:x.com")?, original);
        Ok(app.screen().layout("id:x.com")?.unwrap().bounds.size.height)
    };
    report(&mut app, "xen:home-tabs")?;
    assert_eq!(height(&app)?, Points(842.)); // sign-in
    home(&mut app)?;
    report(&mut app, "xen:home-tabs")?;
    assert_eq!(height(&app)?, Points(866.));
    app.wait(Duration::from_secs(3))?;
    assert_eq!(height(&app)?, Points(866.)); // the loading indicator overlays the feed
    report(&mut app, "xen:ready")?;
    assert_eq!(height(&app)?, Points(890.));
    assert_eq!(
        app.screen().layout("id:x.com")?.unwrap().bounds.origin.y,
        Points(0.)
    );
    app.set_environment("keyboard", |env| env.keyboard_height = Points(320.))?;
    assert_eq!(height(&app)?, Points(546.));
    app.set_environment("close keyboard", |env| env.keyboard_height = Points(0.))?;
    assert_eq!(height(&app)?, Points(890.));
    report(&mut app, "xen:tabs")?;
    assert_eq!(height(&app)?, Points(866.));
    report(&mut app, "xen:no-tabs")?;
    assert_eq!(height(&app)?, Points(842.));
    report(&mut app, "xen:home-tabs")?;
    navigate(&mut app, "https://x.com/explore")?;
    report(&mut app, "xen:home-tabs")?; // late message from Home
    assert_eq!(height(&app)?, Points(866.));
    for path in ["https://x.com/example", "https://x.com/example/status/123"] {
        location(&mut app, path, true)?;
        report(&mut app, "xen:tabs")?;
        // Web tabs already contain the gesture inset while X is loading.
        location(&mut app, path, true)?;
        assert_eq!(height(&app)?, Points(866.));
        report(&mut app, "xen:detail-tabs")?;
        assert_eq!(height(&app)?, Points(890.));
        navigate(&mut app, path)?;
        assert_eq!(height(&app)?, Points(890.));
        report(&mut app, "xen:tabs")?; // sheet over the post
        assert_eq!(height(&app)?, Points(866.));
    }
    navigate(&mut app, "https://x.com/settings")?;
    report(&mut app, "xen:detail-tabs")?;
    assert_eq!(height(&app)?, Points(842.));
    Ok(())
}

#[test]
fn a_slow_connection_offers_reload_and_gives_the_form_room_above_the_keyboard() -> Result<(), String>
{
    let (mut app, network) = start()?;
    let original = app.screen().id("id:x.com")?;
    app.wait(Duration::from_secs(10))?;
    app.wait_for("Reload")?;
    app.set_environment("keyboard opens", |env| env.keyboard_height = Points(320.))?;
    assert!(!app.screen().shows("Reload"));
    assert_eq!(
        app.screen().layout("id:x.com")?.unwrap().bounds.size.height,
        Points(570.)
    );
    app.set_environment("keyboard closes", |env| env.keyboard_height = Points(0.))?;
    app.press("Reload")?;
    app.wait(Duration::from_secs(1))?;
    assert!(!app.screen().shows("Reload"));
    app.wait(Duration::from_secs(8))?;
    app.wait_for("Reload")?;
    assert_eq!(app.screen().id("id:x.com")?, original);
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn switching_networks_does_not_replace_a_form_or_open_another_app() -> Result<(), String> {
    let (mut app, network) = start()?;
    let original = app.screen().id("id:x.com")?;
    app.set_environment("disconnect", |env| env.network.kind = NetworkKind::None)?;
    app.wait(Duration::from_secs(12))?;
    app.set_environment("reconnect", |env| env.network.kind = NetworkKind::Wifi)?;
    assert_eq!(app.screen().id("id:x.com")?, original);
    assert!(app.screen().opened_urls().is_empty());
    assert!(network.requests().is_empty());
    Ok(())
}

fn page_error(app: &mut Headless, reason: &str) -> Result<(), String> {
    let id = app.screen().id("id:x.com")?;
    app.engine().control().dispatch_event(
        id,
        nsh_core::EventKind::Error,
        nsh_core::EventPayload::Error {
            message: reason.into(),
        },
    );
    app.wait(Duration::from_millis(100))
}

fn home(app: &mut Headless) -> Result<(), String> {
    navigate(app, "https://x.com/home")
}

fn navigate(app: &mut Headless, url: &str) -> Result<(), String> {
    location(app, url, false)
}

fn location(app: &mut Headless, url: &str, loading: bool) -> Result<(), String> {
    let id = app.screen().id("id:x.com")?;
    app.engine().control().dispatch_event(
        id,
        nsh_core::EventKind::NavigationStateChange,
        nsh_core::EventPayload::Map(vec![
            ("url", nsh_core::PayloadValue::Str(url.into())),
            ("loading", nsh_core::PayloadValue::Bool(loading)),
        ]),
    );
    app.wait(Duration::from_millis(100))
}

#[test]
fn a_blocked_external_link_does_not_displace_the_page() -> Result<(), String> {
    let (mut app, _) = start()?;
    let original = app.screen().id("id:x.com")?;
    home(&mut app)?;
    page_error(&mut app, "ERR_ACCESS_DENIED")?;
    app.wait_for("This link leaves x.com and can’t open in Xen.")?;
    app.wait(Duration::from_secs(6))?;
    assert!(app.screen().texts().is_empty());
    assert_eq!(app.screen().id("id:x.com")?, original);
    assert!(app.screen().opened_urls().is_empty());
    Ok(())
}

#[test]
fn offline_errors_can_be_retried_without_an_api_or_an_offline_timeline() -> Result<(), String> {
    let (mut app, network) = start()?;
    app.set_environment("disconnect", |env| env.network.kind = NetworkKind::None)?;
    page_error(
        &mut app,
        "failed to load https://x.com/i/flow/login?secret=private",
    )?;
    app.wait_for("You’re offline. Reconnect and try again.")?;
    assert!(!app.screen().texts().iter().any(|t| t.contains("private")));
    assert!(!app.screen().shows("Clear local session"));
    app.set_environment("reconnect", |env| env.network.kind = NetworkKind::Wifi)?;
    app.press("Try again")?;
    app.wait_for("id:x.com")?;
    assert!(network.requests().is_empty());
    Ok(())
}

#[test]
fn recovery_keeps_the_session_unless_the_user_confirms_sign_out() -> Result<(), String> {
    use nsh_testing::DialogAnswer;
    let (mut app, _) = start()?;
    home(&mut app)?;
    page_error(&mut app, "offline")?;
    app.answer_dialogs_myself();
    app.press("Clear local session")?;
    app.answer_dialog(DialogAnswer::Press("Cancel".into()))?;
    app.press("Try again")?;
    app.wait_for("id:x.com")?;
    page_error(&mut app, "offline")?;
    app.press("Clear local session")?;
    app.answer_dialog(DialogAnswer::Press("Sign out".into()))?;
    app.wait_for("id:x.com")?;
    page_error(&mut app, "offline")?;
    assert!(!app.screen().shows("Clear local session"));
    Ok(())
}
