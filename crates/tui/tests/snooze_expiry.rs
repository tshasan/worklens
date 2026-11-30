use std::path::PathBuf;

use jiff::{Timestamp, ToSpan};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use worklens_core::marks::{self, Marks};
use worklens_core::{CoreConfig, Raw, Snapshot, build_snapshot};
use worklens_tui::{App, Msg, Options, update};

fn app(raw: &str, now: Timestamp, mark: impl FnOnce(&mut Marks, &Snapshot)) -> App {
    let cfg = CoreConfig::default();
    let raw: Raw = serde_json::from_str(raw).unwrap();
    let snapshot = build_snapshot(raw, &cfg, now);
    let mut marks = Marks::default();
    marks::mark_all_seen(&mut marks, &snapshot, now);
    mark(&mut marks, &snapshot);
    App::new(
        cfg,
        Options {
            cache_minutes: None,
            agent: None,
            dir: PathBuf::from("/tmp"),
            keys: Vec::new(),
        },
        Some(snapshot.raw),
        marks,
        now,
    )
}

fn rows(app: &App) -> Vec<String> {
    let snapshot = app.snapshot.as_ref().unwrap();
    app.rows.iter().map(|&i| snapshot.id(snapshot.entry(i)).to_string()).collect()
}

#[test]
fn the_only_work_item_returns_at_its_deadline_without_saving_marks() {
    let now: Timestamp = "2026-11-03T20:00:00Z".parse().unwrap();
    let expires = now + 1.hour();
    let mut app = app(include_str!("../../store/fixtures/raw.json"), now, |marks, snapshot| {
        let entry = snapshot.entry(snapshot.find("1995008").unwrap());
        marks::mark_snoozed(marks, snapshot, entry, Some(expires), now);
    });
    let saved = app.marks.clone();
    assert!(app.rows.is_empty());
    assert!(update(&mut app, Msg::Tick, expires - 1.millisecond()).is_empty());
    assert!(app.rows.is_empty());
    assert!(!app.dirty);

    assert!(update(&mut app, Msg::Tick, expires).is_empty());
    assert_eq!(rows(&app), ["1995008"]);
    assert_eq!(app.counts[app.tab], 1);
    assert!(app.dirty);
    assert_eq!(app.marks, saved);

    assert!(update(&mut app, Msg::Tick, expires + 1.millisecond()).is_empty());
    assert!(!app.dirty);
}

#[test]
fn simultaneous_expiries_keep_selection_and_later_snoozes() {
    let now: Timestamp = "2026-11-03T20:00:00Z".parse().unwrap();
    let expires = now + 1.hour();
    let later = now + 2.hours();
    let mut app = app(include_str!("../../store/fixtures/busy.json"), now, |marks, snapshot| {
        for (id, deadline) in [
            ("1990298", Some(expires)),
            ("1990361", Some(expires)),
            ("1990396", Some(later)),
            ("1990631", None),
        ] {
            let entry = snapshot.entry(snapshot.find(id).unwrap());
            marks::mark_snoozed(marks, snapshot, entry, deadline, now);
        }
        let done = snapshot.entry(snapshot.find("1990809").unwrap());
        marks::mark_done(marks, snapshot, done, now);
    });
    let selected_id = |app: &App| app.snapshot.as_ref().unwrap().id(app.selected().unwrap()).to_string();
    let selected = selected_id(&app);
    let count = app.counts[app.tab];

    update(&mut app, Msg::Tick, expires);
    let visible = rows(&app);
    assert!(visible.iter().any(|id| id == "1990298"));
    assert!(visible.iter().any(|id| id == "1990361"));
    assert_eq!(app.counts[app.tab], count + 2);
    assert_eq!(selected_id(&app), selected);
    for hidden in ["1990396", "1990631", "1990809"] {
        assert!(!visible.iter().any(|id| id == hidden));
    }

    update(&mut app, Msg::Tick, later + 1.second());
    assert!(rows(&app).iter().any(|id| id == "1990396"));
    assert_eq!(app.counts[app.tab], count + 3);
    assert_eq!(selected_id(&app), selected);
}

#[test]
fn snoozing_from_the_queue_sets_an_idle_wakeup() {
    let zone = jiff::tz::TimeZone::system();
    let now = jiff::civil::date(2026, 11, 3)
        .at(9, 0, 0, 0)
        .to_zoned(zone.clone())
        .unwrap()
        .timestamp();
    let deadline = jiff::civil::date(2026, 11, 4).at(9, 0, 0, 0).to_zoned(zone).unwrap().timestamp();
    let mut app = app(include_str!("../../store/fixtures/raw.json"), now, |_, _| {});
    assert_eq!(rows(&app), ["1995008"]);
    for code in [KeyCode::Char('z'), KeyCode::Char('1'), KeyCode::Char('d'), KeyCode::Enter] {
        update(&mut app, Msg::Key(KeyEvent::new(code, KeyModifiers::NONE)), now);
    }
    assert!(app.rows.is_empty());

    update(&mut app, Msg::Tick, deadline);
    assert_eq!(rows(&app), ["1995008"]);
}

#[test]
fn rebuilding_for_a_budget_change_preserves_a_future_wakeup() {
    let now: Timestamp = "2026-11-03T20:00:00Z".parse().unwrap();
    let expires = now + 1.hour();
    let mut app = app(include_str!("../../store/fixtures/raw.json"), now, |marks, snapshot| {
        let entry = snapshot.entry(snapshot.find("1995008").unwrap());
        marks::mark_snoozed(marks, snapshot, entry, Some(expires), now);
    });
    for code in [
        KeyCode::Char('s'),
        KeyCode::Tab,
        KeyCode::Down,
        KeyCode::Enter,
        KeyCode::Backspace,
        KeyCode::Backspace,
        KeyCode::Char('8'),
        KeyCode::Enter,
        KeyCode::Esc,
    ] {
        update(&mut app, Msg::Key(KeyEvent::new(code, KeyModifiers::NONE)), now);
    }
    assert_eq!(app.snapshot.as_ref().unwrap().sprint.as_ref().unwrap().budget, 8.0);
    assert!(app.rows.is_empty());

    update(&mut app, Msg::Tick, expires);
    assert_eq!(rows(&app), ["1995008"]);
}
