use std::path::PathBuf;

use jiff::{Timestamp, ToSpan as _};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use worklens_core::CoreConfig;
use worklens_core::marks::Marks;
use worklens_core::raw::Raw;
use worklens_tui::{App, Effect, Msg, Options, update};

fn cache() -> Raw {
    serde_json::from_str(include_str!("../../store/fixtures/bugzilla_only.json")).unwrap()
}

fn app(raw: Option<Raw>, cache_minutes: Option<f64>, now: Timestamp) -> App {
    let opts = Options {
        cache_minutes,
        agent: None,
        dir: PathBuf::from("/tmp"),
        keys: Vec::new(),
    };
    App::new(CoreConfig::default(), opts, raw, Marks::default(), now)
}

fn refreshes(effects: &[Effect]) -> bool {
    effects.iter().any(|effect| matches!(effect, Effect::Refresh))
}

#[test]
fn fresh_cache_refreshes_at_its_expiry_without_a_keypress() {
    let raw = cache();
    let opened = raw.fetched_at + 2.minutes();
    let expires = raw.fetched_at + 10.minutes();
    let mut app = app(Some(raw), Some(10.0), opened);

    assert!(!refreshes(&app.start(opened)));
    assert!(!refreshes(&update(&mut app, Msg::Tick, expires - 1.milliseconds())));
    assert!(refreshes(&update(&mut app, Msg::Tick, expires)));
}

#[test]
fn missing_or_expired_cache_refreshes_on_start() {
    let raw = cache();
    let opened = raw.fetched_at + 10.minutes();

    assert!(refreshes(&app(Some(raw), Some(10.0), opened).start(opened)));
    assert!(refreshes(&app(None, Some(10.0), opened).start(opened)));
}

#[test]
fn cached_mode_still_allows_explicit_refresh() {
    let raw = cache();
    let opened = raw.fetched_at + 15.minutes();
    let mut app = app(Some(raw), None, opened);

    assert!(!refreshes(&app.start(opened)));
    assert!(!refreshes(&update(&mut app, Msg::Tick, opened + 1.hours())));
    assert!(refreshes(&update(
        &mut app,
        Msg::Key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE)),
        opened + 1.hours()
    )));
}

#[test]
fn zero_cache_minutes_fetches_on_start_without_repeating() {
    let raw = cache();
    let opened = raw.fetched_at + 15.minutes();
    let mut app = app(Some(raw), Some(0.0), opened);

    assert!(refreshes(&app.start(opened)));
    update(&mut app, Msg::Fetched(Err("offline".into())), opened + 1.seconds());
    assert!(!refreshes(&update(&mut app, Msg::Tick, opened + 2.seconds())));
}

#[test]
fn successful_refresh_schedules_from_the_new_cache() {
    let mut raw = cache();
    let opened = raw.fetched_at + 10.minutes();
    let completed = opened + 11.minutes();
    let mut app = app(Some(cache()), Some(10.0), opened);

    assert!(refreshes(&app.start(opened)));
    assert!(!refreshes(&update(&mut app, Msg::Tick, completed)));
    raw.fetched_at = completed;
    update(&mut app, Msg::Fetched(Ok(Box::new(raw))), completed);
    assert!(!refreshes(&update(&mut app, Msg::Tick, completed + 9.minutes())));
    assert!(refreshes(&update(&mut app, Msg::Tick, completed + 10.minutes())));
}

#[test]
fn failed_refresh_retries_on_the_configured_interval() {
    let raw = cache();
    let opened = raw.fetched_at + 10.minutes();
    let mut app = app(Some(raw), Some(10.0), opened);

    assert!(refreshes(&app.start(opened)));
    update(&mut app, Msg::Fetched(Err("offline".into())), opened + 1.minutes());
    assert!(!refreshes(&update(&mut app, Msg::Tick, opened + 4.minutes())));
    app.opts.cache_minutes = Some(5.0);
    assert!(refreshes(&update(&mut app, Msg::Tick, opened + 5.minutes())));
}
