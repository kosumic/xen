//! Synthetic top-level WebView locations. The browser tests run the actual
//! page filter, including document reuse and changes made after page load.
use super::login::{self, Page, PageStatus};
use nsh_core::platform::{Idiom, Os};
use nsh_engine::{Clock, EngineConfig, Environment, Points, Root, Size};
use nsh_testing::{Headless, MemoryStorage, StubNetwork};
use std::{
    cell::RefCell,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

type Location = Arc<Mutex<&'static str>>;
thread_local! {
    static CURRENT: RefCell<Location> = RefCell::default();
}

pub(super) async fn page_status(_: nsh_core::NodeId) -> Option<PageStatus> {
    let url = CURRENT.with_borrow(|location| *location.lock().unwrap());
    Some(PageStatus {
        progress: 100,
        page: Some(login::page(url)?),
        can_go_back: url != login::HOME,
    })
}

fn navigate(app: &mut Headless, url: &'static str) -> Result<(), String> {
    CURRENT.with_borrow(|location| *location.lock().unwrap() = url);
    app.wait(Duration::from_millis(1100))
}

fn start(storage: Arc<MemoryStorage>) -> Result<(Headless, Arc<StubNetwork>), String> {
    let location = Arc::new(Mutex::new(login::LOGIN));
    CURRENT.set(location.clone());
    let clock = Clock::manual(SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000));
    let network =
        Arc::new(StubNetwork::new::<nsh_testing::StubRoute>([]).with_clock(clock.clone()));
    let root = Root::new::<crate::App>(move || CURRENT.set(location.clone()));
    let mut config = EngineConfig::new(root);
    config.environment = Environment {
        os: Os::Android,
        idiom: Idiom::Phone,
        ..Default::default()
    };
    config.viewport = Size::new(Points(410.), Points(890.));
    config.storage = Some(storage);
    config.network = Some(network.clone());
    config.clock = clock;
    let mut app = Headless::start(config).map_err(|e| e.to_string())?;
    app.wait_for("id:x.com")?;
    Ok((app, network))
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
    assert_eq!(login::page("https://x.com/homework"), Some(Page::Other));
    assert_eq!(
        login::page("https://x.com/login/?next=/home"),
        Some(Page::Login)
    );
}
