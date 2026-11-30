use std::path::PathBuf;

use jiff::Timestamp;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use worklens_core::CoreConfig;
use worklens_core::marks::Marks;
use worklens_core::raw::Raw;
use worklens_core::section::Section;
use worklens_tui::{App, Msg, Options, update, view};

fn now() -> Timestamp {
    "2026-11-03T20:00:00Z".parse().unwrap()
}

fn app(w: u16, h: u16) -> App {
    app_from("raw.json", w, h)
}

fn app_with_raw(w: u16, h: u16, edit: impl FnOnce(&mut serde_json::Value)) -> App {
    app_edited("raw.json", w, h, edit)
}

fn app_from(fixture: &str, w: u16, h: u16) -> App {
    app_edited(fixture, w, h, |_| {})
}

fn app_edited(fixture: &str, w: u16, h: u16, edit: impl FnOnce(&mut serde_json::Value)) -> App {
    let path = format!("{}/../store/fixtures/{fixture}", env!("CARGO_MANIFEST_DIR"));
    let mut value: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    edit(&mut value);
    let raw: Raw = serde_json::from_value(value).unwrap();
    let opts = Options {
        cache_minutes: None,
        agent: None,
        dir: PathBuf::from("/tmp"),
        keys: Vec::new(),
    };
    let mut app = App::new(CoreConfig::default(), opts, Some(raw), Marks::default(), now());
    update(&mut app, Msg::Resize(w, h), now());
    app
}

fn screen(app: &App) -> String {
    let (w, h) = app.size;
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|f| view(app, f)).unwrap();
    let buf = terminal.backend().buffer();
    (0..h)
        .map(|y| {
            let mut row = String::new();
            let mut x = 0;
            while x < w {
                let symbol = buf[(x, y)].symbol();
                row.push_str(symbol);
                x += u16::try_from(unicode_width::UnicodeWidthStr::width(symbol).max(1)).unwrap_or(1);
            }
            row.trim_end().to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn at_the_end(s: &str, hint: &str) -> bool {
    let line = s.lines().find(|l| l.contains(hint)).expect("a scroll hint");
    let range = line.split(" lines").next().unwrap().rsplit("│ ").next().unwrap().trim();
    let (shown, total) = range.split_once(" of ").unwrap();
    shown.split_once('–').unwrap().1 == total
}

fn press(app: &mut App, code: KeyCode) {
    update(app, Msg::Key(KeyEvent::new(code, KeyModifiers::NONE)), now());
}

#[test]
fn narrow_terminal_stacks_the_list_over_the_detail() {
    let s = screen(&app(80, 24));
    assert!(s.lines().next().unwrap().contains("worklens"), "{s}");
    assert!(s.contains("Waiting on you 1"), "the group heading names the section in full:\n{s}");
    assert!(s.contains("ni? "), "{s}");
    assert!(s.contains("1995008"), "{s}");
    assert!(
        s.contains("needinfo from a@mozilla.com, 4 days"),
        "the reason is in the detail:\n{s}"
    );
    assert!(s.lines().last().unwrap().contains("↑↓ move"), "{s}");
}

#[test]
fn wide_terminal_puts_them_side_by_side() {
    let s = screen(&app(170, 30));
    assert!(s.contains("Waiting on you 1"), "{s}");
    let tabs = line_with(&s, "On you 1");
    assert!(tabs.contains("Overview   Timeline"), "detail tabs share the section tab row:\n{s}");
    assert!(s.contains("D321987 · needs-review"), "{s}");
}

#[test]
fn help_fits_80x24() {
    let mut a = app(80, 24);
    press(&mut a, KeyCode::Char('?'));
    let s = screen(&a);
    assert!(s.lines().any(|l| l.contains("Keys") && l.contains("Actions")), "{s}");
    assert!(s.lines().any(|l| l.contains("Tab        Switch detail tab")), "{s}");
    assert!(line_with(&s, "Go to On you").contains("gw"), "{s}");
    assert!(s.contains("Keys · vim too: j k l h ^d ^u gg G"), "{s}");
    let grid = line_with(&s, "gb Bugzilla");
    assert!(grid.contains("yy ID"), "go and copy sit side by side: {grid}");
    assert!(line_with(&s, "Go ").contains("Copy"), "{s}");
    for chord in [
        "gj Jira",
        "gp Phabricator",
        "gl Lando",
        "gt Try push",
        "ga Landing push",
        "yb ",
        "yr ",
        "yf ",
        "d  Done",
        "z  Snooze",
        "c  Coding agent",
        "C  Check out",
    ] {
        assert!(s.contains(chord), "{chord}:\n{s}");
    }
    for retired in ["B  ", "J  ", "P  ", "R  ", "F  "] {
        assert!(!s.lines().any(|l| l.contains(&format!(" {retired}"))), "{retired} is retired:\n{s}");
    }
    assert!(s.contains("*   important"), "the last help line still fits:\n{s}");
    assert!(!s.contains("scroll ·"), "{s}");
}

#[test]
fn the_telemetry_tab_shows_only_on_an_item_with_metrics() {
    let metrics = |bugs: serde_json::Value| {
        serde_json::from_value(serde_json::json!({
            "fetchedAt":"2026-11-03T19:00:00Z","metrics":[{
                "name":"example.counter","expires":"161","disabled":false,
                "notificationEmails":["me@mozilla.com"],"bugs":bugs,"dataReviews":[],
                "sourceUrl":"https://example.org/metrics.yaml","definitionLastSeen":"2026-11-02 00:00:00"
            }]
        }))
        .unwrap()
    };
    for (w, h) in [(80, 24), (140, 30)] {
        let mut a = app(w, h);
        let mut raw = a.snapshot.take().unwrap().raw;
        raw.telemetry = Some(metrics(serde_json::json!([42])));
        update(&mut a, Msg::Fetched(Ok(Box::new(raw))), now());
        assert!(!screen(&a).contains("Telemetry"), "{}", screen(&a));
        assert!(!screen(&a).contains("Drift   "), "no drift, so no Drift tab:\n{}", screen(&a));
        for _ in 0..4 {
            press(&mut a, KeyCode::Tab);
        }
        assert!(
            screen(&a).contains("needinfo from"),
            "four tabs on wraps to Overview:\n{}",
            screen(&a)
        );

        let mut a = app(w, h);
        let mut raw = a.snapshot.take().unwrap().raw;
        raw.telemetry = Some(metrics(serde_json::json!([1995008])));
        update(&mut a, Msg::Fetched(Ok(Box::new(raw))), now());
        assert!(screen(&a).contains("Telemetry"), "{}", screen(&a));
        for _ in 0..4 {
            press(&mut a, KeyCode::Tab);
        }
        let s = screen(&a);
        assert!(s.contains("name this bug") && s.contains("example.counter"), "{s}");
    }
}

#[test]
fn approval_channel_and_metric_evidence_remain_reachable_at_both_sizes() {
    for (w, h) in [(80, 24), (140, 30)] {
        let mut a = app(w, h);
        let mut raw = a.snapshot.take().unwrap().raw;
        raw.revisions[0].projects = Some(vec!["PHID-PROJ-data".into()]);
        raw.bugs[0].release_flags.insert("cf_status_firefox161".into(), "fixed".into());
        raw.users.insert("PHID-PROJ-data".into(), "#needs-data-classification".into());
        raw.telemetry = Some(
            serde_json::from_value(serde_json::json!({
                "fetchedAt":"2026-11-03T19:00:00Z","metrics":[{
                    "name":"example.counter","expires":"161","disabled":false,
                    "notificationEmails":["me@mozilla.com"],"bugs":[1995008],"dataReviews":[],
                    "sourceUrl":"https://example.org/metrics.yaml","definitionLastSeen":"2026-11-02 00:00:00"
                }]
            }))
            .unwrap(),
        );
        update(&mut a, Msg::Fetched(Ok(Box::new(raw))), now());
        let mut seen = String::new();
        for _ in 0..30 {
            seen.push_str(&screen(&a));
            press(&mut a, KeyCode::PageDown);
        }
        assert!(
            seen.contains("classification required"),
            "classification evidence unreachable at {w}x{h}"
        );
        assert!(seen.contains("Bugzilla reports fixed"), "channel evidence unreachable at {w}x{h}");
        for _ in 0..4 {
            press(&mut a, KeyCode::Tab);
        }
        let mut seen = String::new();
        for _ in 0..10 {
            seen.push_str(&screen(&a));
            press(&mut a, KeyCode::PageDown);
        }
        assert!(seen.contains("example.counter"), "metric identity unreachable at {w}x{h}");
        assert!(
            seen.contains("Expired on current Nightly"),
            "expiry evidence unreachable at {w}x{h}"
        );
    }
}

#[test]
fn integration_evidence_and_menu_only_destination_fit_both_sizes() {
    for (w, h) in [(80, 24), (140, 30)] {
        let mut a = app(w, h);
        let mut raw = a.snapshot.take().unwrap().raw;
        raw.landings = Some(
            serde_json::from_value(serde_json::json!({
                "revisions":[321987],"repositories":[{
                    "repository":"autoland","checkedAt":"2026-11-03T19:00:00Z",
                    "pushLimit":100,"scannedPushes":1,"oldestPush":"2026-11-03T10:00:00Z","error":null,
                    "matches":[{"revision":321987,"commit":"1".repeat(40),"pushRevision":"2".repeat(40),
                        "url":format!("https://treeherder.mozilla.org/jobs?repo=autoland&revision={}", "2".repeat(40)),
                        "pushedAt":"2026-11-03T10:00:00Z","health":null,"healthError":"No jobs available"}]
                }]
            }))
            .unwrap(),
        );
        update(&mut a, Msg::Fetched(Ok(Box::new(raw))), now());
        let mut seen = String::new();
        for _ in 0..25 {
            seen.push_str(&screen(&a));
            let previous = a.pane_scroll;
            press(&mut a, KeyCode::PageDown);
            if previous == a.pane_scroll {
                break;
            }
        }
        assert!(seen.contains(&"1".repeat(12)), "matched commit unreachable at {w}x{h}");
        assert!(
            !seen.lines().any(|l| l.contains("Commit") && l.contains(&"1".repeat(13))),
            "commits read as 12-character hashes at {w}x{h}:\n{}",
            seen.lines().filter(|l| l.contains(&"1".repeat(13))).collect::<Vec<_>>().join("\n")
        );
        assert!(seen.contains("No jobs"), "missing health must remain visible at {w}x{h}: {seen}");
        let at = a
            .actions()
            .iter()
            .position(|action| action.label.contains("autoland push"))
            .unwrap();
        press(&mut a, KeyCode::Char(' '));
        for _ in 0..at {
            press(&mut a, KeyCode::Down);
        }
        let s = screen(&a);
        assert!(s.contains("autoland push"), "{s}");
        assert!(!s.contains("[]"), "a menu-only action must not advertise a shortcut: {s}");
    }
}

#[test]
fn landing_guidance_and_the_first_action_target_the_same_requirement() {
    for (w, h) in [(80, 24), (140, 30)] {
        let mut a = landing_app(w, h);
        let mut raw = a.snapshot.take().unwrap().raw;
        raw.revisions[0].projects = Some(vec!["PHID-PROJ-data".into()]);
        raw.users.insert("PHID-PROJ-data".into(), "#needs-data-classification".into());
        update(&mut a, Msg::Fetched(Ok(Box::new(raw))), now());
        assert_eq!(a.section(), Section::Waiting);
        let s = screen(&a);
        assert!(s.contains("Resolve data classification"), "{s}");
        assert!(a.actions()[0].label.contains("Resolve data classification"));
        press(&mut a, KeyCode::Enter);
        let effects = update(&mut a, Msg::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)), now());
        assert!(
            matches!(&effects[..], [worklens_tui::Effect::Open(url), worklens_tui::Effect::RecordUsage(_)] if url.ends_with("/D321987"))
        );
        let effects = update(&mut a, Msg::Key(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE)), now());
        assert!(
            matches!(&effects[..], [worklens_tui::Effect::Open(url), worklens_tui::Effect::RecordUsage(_)] if url.ends_with("/D321987"))
        );
    }
}

#[test]
fn dependency_owner_and_destination_remain_reachable_at_both_sizes() {
    for (w, h) in [(80, 24), (140, 30)] {
        let mut a = app(w, h);
        let mut raw = a.snapshot.take().unwrap().raw;
        raw.bugs[0].depends_on = vec![worklens_core::BugId(123)];
        let mut bug: worklens_core::raw::Bug = serde_json::from_value(serde_json::to_value(&raw.bugs[0]).unwrap()).unwrap();
        bug.id = worklens_core::BugId(123);
        bug.assigned_to = "alice@mozilla.com".into();
        raw.dependencies.bugs.insert(bug.id, bug);
        update(&mut a, Msg::Fetched(Ok(Box::new(raw))), now());
        let seen = paged(&mut a);
        assert!(seen.iter().any(|l| l.contains("Depends: bug 123")), "{seen:?}");
        assert!(seen.iter().any(|l| l.contains("alice@mozilla.com")), "{seen:?}");
        assert!(a.actions().iter().any(|a| a.label.contains("dependency bug 123")));
    }
}

#[test]
fn help_on_a_large_screen_is_centered_rows_with_a_tag_grid() {
    let mut a = app(140, 30);
    press(&mut a, KeyCode::Char('?'));
    let s = screen(&a);
    let keys = s.lines().find(|l| l.contains("Keys")).unwrap();
    assert!(keys.starts_with(&" ".repeat(20)), "centered, not stretched:\n{s}");
    assert!(!s.contains('╭'), "no boxes:\n{s}");
    assert!(s.lines().any(|l| l.contains("r?# group review")), "{s}");
}

#[test]
fn detail_evidence_is_a_table_by_source() {
    let s = screen(&app(140, 30));
    assert!(s.lines().any(|l| l.contains("Bugzilla     1995008 · ASSIGNED")), "{s}");
    assert!(s.lines().any(|l| l.contains("Phabricator  D321987 · needs-review")), "{s}");
}

#[test]
fn waiting_lists_direct_reviews_first_and_labels_group_requests() {
    let mut a = app_with_raw(220, 50, |raw| {
        let mut direct = raw["revisions"][0].clone();
        direct["id"] = 321988.into();
        direct["author"] = "PHID-USER-them".into();
        direct["title"] = "Direct request patch".into();
        let mut group = direct.clone();
        group["id"] = 321989.into();
        group["bug"] = 1995009.into();
        group["title"] = "Group request patch".into();
        let mut critical = raw["bugs"][0].clone();
        critical["id"] = 1995009.into();
        critical["severity"] = "S1".into();
        critical["flags"] = serde_json::json!([]);
        raw["bugs"].as_array_mut().unwrap().push(critical);
        raw["revisions"].as_array_mut().unwrap().extend([group, direct]);
        raw["toReview"] = serde_json::json!([321988]);
        raw["groupReview"] = serde_json::json!({ "321989": "PHID-PROJ-reviewers" });
    });
    press(&mut a, KeyCode::Char('1'));
    let s = screen(&a);
    let direct = line_with(&s, "direct review");
    let group = line_with(&s, "group review");
    assert!(direct.contains("D321988 Direct request patch"), "{s}");
    assert!(group.contains("D321989 Group request patch"), "{s}");
    assert!(s.find(direct).unwrap() < s.find(group).unwrap(), "{s}");
    filter_to(&mut a, "D321988");
    assert!(screen(&a).contains("Direct request patch"));
}

fn landing_app(w: u16, h: u16) -> App {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../store/fixtures/raw.json");
    let mut raw: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    for bug in raw["bugs"].as_array_mut().unwrap() {
        if bug["id"] == 1995008 {
            bug["flags"] = serde_json::json!([]);
        }
    }
    for rev in raw["revisions"].as_array_mut().unwrap() {
        if rev["id"] == 321987 {
            rev["status"] = "accepted".into();
            rev["reviewers"][0]["status"] = "accepted".into();
        }
    }
    raw["tryPushes"]["321987"]["builds"] = "pass".into();
    raw["tryPushes"]["321987"]["lint"] = "pass".into();
    raw["tryPushes"]["321987"]["tests"] = "pass".into();
    raw["tryPushes"]["321987"]["failed"] = 0.into();
    raw["tryPushes"]["321987"]["running"] = 0.into();
    raw["tryPushes"]["321987"]["pushedAt"] = "2026-11-03T19:00:00Z".into();
    let raw: Raw = serde_json::from_value(raw).unwrap();
    let opts = Options {
        cache_minutes: None,
        agent: None,
        dir: PathBuf::from("/tmp"),
        keys: Vec::new(),
    };
    let mut app = App::new(CoreConfig::default(), opts, Some(raw), Marks::default(), now());
    update(&mut app, Msg::Resize(w, h), now());
    app
}

fn paged(a: &mut App) -> std::collections::BTreeSet<String> {
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..10 {
        seen.extend(screen(a).lines().map(str::to_owned));
        press(a, KeyCode::PageDown);
    }
    seen
}

#[test]
fn a_needinfo_shows_no_unknown_approval_evidence() {
    for (w, h) in [(80, 24), (140, 30)] {
        let seen = paged(&mut app(w, h));
        assert!(!seen.iter().any(|l| l.contains("Approvals and fix presence")), "{seen:#?}");
        assert!(!seen.iter().any(|l| l.contains("fix presence unknown")), "{seen:#?}");
        assert!(!seen.iter().any(|l| l.contains("not fetched")), "{seen:#?}");
        assert!(!seen.iter().any(|l| l.contains("Release channels")), "{seen:#?}");
        assert!(seen.iter().any(|l| l.contains("waiting on quillfox")), "{seen:#?}");
    }
}

#[test]
fn evidence_labels_keep_a_gap_and_repeated_unknowns_collapse() {
    for (w, h) in [(80, 24), (140, 30)] {
        let mut a = landing_app(w, h);
        press(&mut a, KeyCode::Char('2'));
        assert_eq!(a.section(), Section::Land, "the item is ready to land");
        let seen = paged(&mut a);
        assert!(seen.iter().any(|l| l.contains("Approvals and fix presence")), "{seen:#?}");
        let label = seen.iter().find(|l| l.contains("D321987 data")).unwrap();
        assert!(!label.contains("…Project") && label.contains(" Project"), "{label}");
        assert!(seen.iter().any(|l| l.contains("Release channels")), "{seen:#?}");
        assert!(!seen.iter().any(|l| l.contains("fix presence unknown")), "{seen:#?}");
    }
}

#[test]
fn tabs_hide_empty_sections_and_underline_the_current_one() {
    let mut a = app(80, 24);
    a.tone = worklens_tui::Tone::Dark;
    let s = screen(&a);
    let tabs = s.lines().nth(1).unwrap().to_owned();
    assert!(tabs.contains("All 1   On you 1   Sprint 1"), "spaced apart: {tabs}");
    assert!(
        !tabs.contains("Land") && !tabs.contains("Team") && !tabs.contains("empty"),
        "{tabs}"
    );
    let border = s.lines().nth(2).unwrap();
    let start = tabs.find("All").unwrap();
    let width = "All 1".len();
    assert_eq!(
        border.chars().skip(start).take(width).collect::<String>(),
        "━".repeat(width),
        "\n{tabs}\n{border}"
    );
    assert_eq!(border.matches('━').count(), width, "{border}");
    press(&mut a, KeyCode::Char('9'));
    let tabs = screen(&a).lines().nth(1).unwrap().to_owned();
    assert!(tabs.contains("Team 0"), "{tabs}");
}

fn menu_rows(s: &str, label: &str) -> String {
    let line = line_with(s, label);
    let cells: Vec<char> = line.chars().collect();
    let at = line[..line.find(label).unwrap()].chars().count();
    let left = cells[..at].iter().rposition(|c| *c == '│').unwrap();
    let right = at + cells[at..].iter().position(|c| *c == '│').unwrap();
    cells[left..=right].iter().collect()
}

#[test]
fn the_menu_shows_actions_with_their_keys() {
    let mut a = app(140, 30);
    press(&mut a, KeyCode::Char(' '));
    let s = screen(&a);
    assert!(s.contains("> g b  Open bug 1995008 in Bugzilla"), "{s}");
    let snooze = menu_rows(&s, "Snooze locally until");
    assert!(snooze.starts_with("│   z    Snooze"), "the key comes first: {snooze}");
    let bugzilla = menu_rows(&s, "Open bug 1995008 in Bugzilla");
    assert_eq!(bugzilla.chars().count(), snooze.chars().count(), "{s}");
    let copy = menu_rows(&s, "Copy \"1995008\"");
    assert!(copy.starts_with("│   y y  Copy"), "{s}");
    let label_at = |row: &str, label: &str| row[..row.find(label).unwrap()].chars().count();
    assert_eq!(label_at(&snooze, "Snooze"), label_at(&bugzilla, "Open bug"), "labels line up: {s}");
    let headings: Vec<usize> = ["│   Go ", "│   Copy ", "│   Item "]
        .iter()
        .map(|h| s.lines().position(|l| l.contains(h)).unwrap_or_else(|| panic!("{h}:\n{s}")))
        .collect();
    assert!(headings.windows(2).all(|w| w[0] < w[1]), "Go, Copy, Item in order:\n{s}");
    assert!(headings[0] < s.lines().position(|l| l.contains("g b  Open bug")).unwrap(), "{s}");
    assert!(!s.contains("Action 1"), "a menu that fits doesn't repeat the footer: {s}");
    assert!(
        s.contains("Next: Answer the needinfo"),
        "the detail stays readable behind the menu:\n{s}"
    );
    press(&mut a, KeyCode::Char('z'));
    assert!(screen(&a).contains("Snooze locally"), "a key runs its action");
}

fn popup_rows(s: &str) -> Vec<String> {
    let top = s
        .lines()
        .position(|l| l.contains("╭ ") && l.contains(" · 2010001 "))
        .unwrap_or_else(|| panic!("no popup:\n{s}"));
    let left = s.lines().nth(top).unwrap().chars().position(|c| c == '╭').unwrap();
    s.lines()
        .skip(top + 1)
        .map(|l| l.chars().skip(left).collect::<String>())
        .take_while(|l| !l.starts_with('╰'))
        .map(|l| l.trim_start_matches('│').split('│').next().unwrap_or("").to_owned())
        .collect()
}

#[test]
fn the_popups_show_the_key_first_under_group_headings_at_80x24_and_wide() {
    for (w, h) in [(80, 24), (140, 40)] {
        let mut a = overloaded(w, h);
        press(&mut a, KeyCode::Char(' '));
        let s = screen(&a);
        assert!(s.lines().all(|l| l.chars().count() <= w as usize), "{s}");
        let rows = popup_rows(&s);
        assert_eq!(
            rows.iter().map(|r| r.trim_end()).collect::<Vec<_>>(),
            [
                "> ⏎    Open next step: Open the backout of bug 2010001 in Treeherder",
                "  Go",
                "  g b  Open bug 2010001 in Bugzilla",
                "  g p  Open D360001 in Phabricator",
                "  g a  Open D360001's autoland push in Treeherder",
                "  Copy",
                "  y y  Copy \"2010001\"",
                "  y b  Copy a brief for a coding agent",
                "  Item",
                "  d    Done locally: hide until new activity",
                "  z    Snooze locally until a date or new activity…",
                "  C    Check out D360001 locally (moz-phab patch)",
            ]
            .map(|r| format!(" {r}")),
            "{w}x{h}:\n{s}"
        );
        assert!(s.lines().last().unwrap().contains("Enter or key run"), "{s}");

        press(&mut a, KeyCode::Esc);
        press(&mut a, KeyCode::Char('g'));
        let s = screen(&a);
        let border = line_with(&s, "╭ Go · 2010001 ");
        let corners = (
            border.chars().position(|c| c == '╭').unwrap(),
            border.chars().position(|c| c == '╮').unwrap(),
        );
        assert_eq!(
            corners.1 + 1 - corners.0,
            "Open D360001's autoland push in Treeherder".len() + "> b  ".len() + 4,
            "sized to its longest row:\n{s}"
        );
        assert_eq!(
            popup_rows(&s).iter().map(|r| r.trim_end()).collect::<Vec<_>>(),
            [
                "> b  Open bug 2010001 in Bugzilla",
                "  w  Go to On you",
                "  p  Open D360001 in Phabricator",
                "  a  Open D360001's autoland push in Treeherder",
                "  g  Top of the list",
            ]
            .map(|r| format!(" {r}")),
            "{w}x{h}:\n{s}"
        );

        press(&mut a, KeyCode::Esc);
        press(&mut a, KeyCode::Char('y'));
        let s = screen(&a);
        assert!(s.contains("╭ Copy · 2010001 "), "{s}");
        assert_eq!(
            popup_rows(&s).iter().map(|r| r.trim_end()).collect::<Vec<_>>(),
            ["> y  Copy \"2010001\"", "  b  Copy a brief for a coding agent"].map(|r| format!(" {r}")),
            "{w}x{h}:\n{s}"
        );
    }
}

#[test]
fn the_selected_popup_row_is_the_raised_band_and_others_are_not() {
    let mut a = overloaded(80, 24);
    a.tone = worklens_tui::Tone::Dark;
    press(&mut a, KeyCode::Char(' '));
    let s = screen(&a);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| view(&a, f)).unwrap();
    let buf = terminal.backend().buffer();
    let bg = |label: &str| {
        let y = s.lines().position(|l| l.contains(label)).unwrap() as u16;
        let x = line_with(&s, label)[..line_with(&s, label).find(label).unwrap()].chars().count() as u16;
        buf[(x, y)].bg
    };
    assert_ne!(bg("Open next step"), bg("Open bug 2010001"), "{s}");
    assert_eq!(bg("Open bug 2010001"), bg("Copy a brief"), "{s}");
    assert_eq!(
        bg("Copy a brief"),
        ratatui::style::Color::Reset,
        "only the selected row is raised:\n{s}"
    );
}

#[test]
fn numbered_links_count_up_and_name_their_source() {
    let mut a = overloaded(80, 24);
    filter_to(&mut a, "1996607");
    press(&mut a, KeyCode::Char('g'));
    let s = screen(&a);
    for row in [
        "1  Open dependency bug 1996929 in Bugzilla",
        "2  Open dependency bug 9999999 in Bugzilla",
        "3  Open dependency D338703 in Phabricator",
    ] {
        assert!(s.contains(row), "{row}:\n{s}");
    }
}

#[test]
fn comments_that_are_not_cached_name_the_chord_that_opens_the_bug() {
    let mut a = overloaded(80, 24);
    for _ in 0..6 {
        if screen(&a).contains("Comments unavailable") {
            break;
        }
        press(&mut a, KeyCode::Tab);
    }
    assert!(screen(&a).contains("gb opens the bug in Bugzilla"), "{}", screen(&a));
}

#[test]
fn long_menu_labels_wrap_under_themselves_within_80_columns() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../store/fixtures/raw.json");
    let mut data: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    data["issues"]["AIPLAT-1416"]["key"] = "FIREFOX-PLATFORM-123456789".into();
    let mut a = app(80, 24);
    update(&mut a, Msg::Fetched(Ok(Box::new(serde_json::from_value(data).unwrap()))), now());
    a.opts.keys.push(worklens_tui::CustomKey {
        key: 'x',
        label: "Run the long custom command that explains itself in many more words than fit".into(),
        run: "echo example".into(),
        terminal: false,
    });
    press(&mut a, KeyCode::Char(' '));
    let s = screen(&a);
    assert!(
        menu_rows(&s, "Open bug 1995008 and copy the See Also URL").starts_with("│   y f  Open bug"),
        "{s}"
    );
    let first = menu_rows(&s, "Run the long custom");
    assert!(first.starts_with("│   x    Run"), "the key is on the first line:\n{s}");
    let at = s.lines().position(|l| l.contains("Run the long custom")).unwrap();
    let line: Vec<char> = s.lines().nth(at).unwrap().chars().collect();
    let next: Vec<char> = s.lines().nth(at + 1).unwrap().chars().collect();
    let text = line.windows(3).position(|w| w == ['R', 'u', 'n']).unwrap();
    assert!(next[text - 1] == ' ' && next[text] != ' ', "a hanging indent under the label:\n{s}");
    assert!(s.lines().all(|l| l.chars().count() <= 80), "{s}");
}

#[test]
fn before_the_first_fetch_nothing_claims_zero_work() {
    let mut a = app(80, 24);
    a.snapshot = None;
    a.rows.clear();
    a.busy = Some("Refreshing".into());
    let s = screen(&a);
    let tabs = s.lines().nth(1).unwrap();
    assert_eq!(
        tabs.trim(),
        "All",
        "only the first tab, until counts say which others have work: {s}"
    );
    assert!(s.lines().nth(2).unwrap().starts_with("╭━━━─"), "it is underlined: {s}");
    assert_eq!(s.matches("Fetching").count(), 1, "one line says it's fetching:\n{s}");
    assert!(!s.contains("Select an item"), "nothing to select yet:\n{s}");
    a.busy = Some("Identifying you".into());
    let s = screen(&a);
    assert!(s.contains("Identifying you"), "the current step shows: {s}");
}

#[test]
fn an_empty_section_leaves_the_detail_blank() {
    let mut a = app(80, 24);
    press(&mut a, KeyCode::Right);
    let s = screen(&a);
    assert!(!s.contains("Select an item"), "{s}");
}

#[test]
fn the_merge_countdown_is_quiet_not_a_warning() {
    use ratatui::style::Color;
    let mut a = app(140, 30);
    a.tone = worklens_tui::Tone::Dark;
    let mut terminal = Terminal::new(TestBackend::new(140, 30)).unwrap();
    terminal.draw(|f| view(&a, f)).unwrap();
    let buf = terminal.backend().buffer();
    let header: String = (0..140).map(|x| buf[(x, 0)].symbol()).collect();
    let at = header.find("Beta merge").unwrap();
    let x = header[..at].chars().count() as u16;
    assert_eq!(buf[(x, 0)].fg, Color::Indexed(246), "quiet, like the cache age");
}

#[test]
fn help_lists_custom_keys_and_still_fits_80x24() {
    let mut a = app(80, 24);
    for (key, label) in [('S', "Searchfox"), ('x', "Run tests")] {
        a.opts.keys.push(worklens_tui::CustomKey {
            key,
            label: label.into(),
            run: "echo {{bug}}".into(),
            terminal: false,
        });
    }
    press(&mut a, KeyCode::Char('?'));
    let s = screen(&a);
    assert!(s.lines().any(|l| l.contains("S  Searchfox")), "{s}");
    assert!(s.lines().any(|l| l.contains("x  Run tests")), "{s}");
    assert!(s.contains("*   important"), "two custom keys still fit:\n{s}");
    for (key, label) in [('X', "One more"), ('Y', "Another"), ('W', "And a fifth one")] {
        a.opts.keys.push(worklens_tui::CustomKey {
            key,
            label: label.into(),
            run: "echo {{bug}}".into(),
            terminal: false,
        });
    }
    let s = screen(&a);
    assert!(!at_the_end(&s, "lines · ↑↓ scroll"), "{s}");
    for _ in 0..5 {
        press(&mut a, KeyCode::Down);
    }
    let s = screen(&a);
    assert!(
        s.contains("*   important") && at_the_end(&s, "lines · ↑↓ scroll"),
        "the last help line is reachable:\n{s}"
    );
    a.opts.keys.push(worklens_tui::CustomKey {
        key: 'V',
        label: "Open the searchfox results for this bug in a new browser tab END-OF-LABEL".into(),
        run: "echo {{bug}}".into(),
        terminal: false,
    });
    for _ in 0..10 {
        press(&mut a, KeyCode::Down);
    }
    let s = screen(&a);
    assert!(s.contains("END-OF-LABEL"), "a long custom label wraps inside its column:\n{s}");
    let mut wide = app(140, 30);
    wide.opts.keys = a.opts.keys.clone();
    press(&mut wide, KeyCode::Char('?'));
    assert!(screen(&wide).contains("x  Run tests"), "{}", screen(&wide));
}

#[test]
fn an_empty_section_points_at_the_next_one() {
    let mut a = app(80, 24);
    press(&mut a, KeyCode::Char('2'));
    let s = screen(&a);
    assert!(s.contains("None of your revisions are accepted"), "{s}");
}

#[test]
fn the_header_counts_down_to_the_merge() {
    let s = screen(&app(140, 30));
    assert!(s.lines().next().unwrap().contains("Beta merge in 2 days"), "{s}");
}

#[test]
fn decision_precedes_evidence_and_overview_reaches_the_end() {
    for (w, h) in [(80, 24), (140, 30)] {
        let mut a = app(w, h);
        let s = screen(&a);
        let title = s.find("Support view-source:").unwrap();
        let reason = s.find("needinfo from").unwrap();
        let next = s.find("Next: Answer the needinfo").unwrap();
        let evidence = s.find("1995008 · ASSIGNED").unwrap();
        assert!(title < reason && reason < next && next < evidence, "{s}");
        for _ in 0..20 {
            press(&mut a, KeyCode::PageDown);
        }
        let end = screen(&a);
        assert!(end.contains("Can you look at this?"), "{end}");
        let stopped = a.pane_scroll;
        press(&mut a, KeyCode::PageDown);
        assert_eq!(a.pane_scroll, stopped);
        for _ in 0..20 {
            press(&mut a, KeyCode::PageUp);
        }
        assert_eq!(a.pane_scroll, 0);
        assert_eq!(a.cursor(), 0, "paging reads details without changing selection");
    }
}

#[test]
fn empty_states_distinguish_filter_hidden_failure_and_first_load() {
    let mut a = app(80, 24);
    press(&mut a, KeyCode::Char('/'));
    for c in "absent".chars() {
        press(&mut a, KeyCode::Char(c));
    }
    press(&mut a, KeyCode::Enter);
    let filtered = screen(&a);
    assert!(filtered.contains("No matches for “absent”"), "{filtered}");
    assert!(filtered.contains("0 of 1 match"), "{filtered}");
    press(&mut a, KeyCode::Esc);
    press(&mut a, KeyCode::Char('d'));
    a.toast = None;
    let hidden = screen(&a);
    assert!(hidden.contains("1 items hidden locally"), "{hidden}");
    assert!(hidden.contains("Z shows"), "{hidden}");
    a.error = Some("Offline".into());
    press(&mut a, KeyCode::Right);
    let failed = screen(&a);
    assert!(failed.contains("Refresh failed"), "{failed}");
    assert!(!failed.contains("None of your revisions are accepted"), "{failed}");
    a.snapshot = None;
    a.rows.clear();
    a.busy = Some("Fetching Bugzilla".into());
    let loading = screen(&a);
    assert!(loading.contains("Fetching Bugzilla"), "the current step shows:\n{loading}");
    assert!(loading.contains("The last try failed: Offline"), "{loading}");
}

#[test]
fn source_health_and_cache_age_survive_refresh_and_errors_are_readable() {
    let mut a = app(80, 24);
    let mut raw = a.snapshot.take().unwrap().raw;
    raw.errors.push(worklens_core::raw::SourceError {
        source: "Bugzilla".into(),
        message: format!("{} END-OF-ERROR", "Connection failed; check credentials. ".repeat(35)),
        unset: false,
        retry_at: None,
    });
    update(&mut a, Msg::Fetched(Ok(Box::new(raw))), now());
    press(&mut a, KeyCode::Char('r'));
    let s = screen(&a);
    let header = s.lines().next().unwrap();
    assert!(
        header.contains("Bugzilla") && header.contains("Updated") && header.contains("Refreshing"),
        "{s}"
    );
    press(&mut a, KeyCode::Char('s'));
    for _ in 0..30 {
        press(&mut a, KeyCode::PageDown);
    }
    let s = screen(&a);
    assert!(s.contains("END-OF-ERROR"), "{s}");
    let stopped = a.pane_scroll;
    press(&mut a, KeyCode::PageDown);
    assert_eq!(a.pane_scroll, stopped);
}

#[test]
fn menu_wraps_long_actions_and_reaches_the_last_action_without_bleed() {
    let mut a = app(80, 24);
    a.opts.keys.push(worklens_tui::CustomKey {
        key: 'x',
        label: format!("{} END-OF-ACTION", "A descriptive custom command ".repeat(60)),
        run: "echo example".into(),
        terminal: false,
    });
    press(&mut a, KeyCode::Char(' '));
    for _ in 0..30 {
        press(&mut a, KeyCode::Down);
    }
    for _ in 0..30 {
        press(&mut a, KeyCode::PageDown);
    }
    let s = screen(&a);
    assert!(s.contains("END-OF-ACTION"), "{s}");
    assert!(
        s.contains("Action 10 of 10 · PgUp PgDn read"),
        "a scrolling menu says where you are: {s}"
    );
    assert!(!s.contains("Support view-source:"), "the full-body overlay clears the list: {s}");
    assert!(s.contains("Esc back"), "{s}");
    press(&mut a, KeyCode::Esc);
    assert!(screen(&a).contains("Next: Answer the needinfo"));
}

#[test]
fn selection_has_a_marker_and_reverse_video_without_relying_on_hue() {
    use ratatui::style::Modifier;
    let a = app(80, 24);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| view(&a, f)).unwrap();
    let buf = terminal.backend().buffer();
    assert_eq!(buf[(1, 4)].symbol(), ">");
    assert!(buf[(25, 4)].modifier.contains(Modifier::REVERSED));
}

#[test]
fn on_a_known_dark_background_selection_is_a_raised_band_and_structure_recedes() {
    use ratatui::style::{Color, Modifier};
    let mut a = app(80, 24);
    a.tone = worklens_tui::Tone::Dark;
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| view(&a, f)).unwrap();
    let buf = terminal.backend().buffer();
    assert_eq!(buf[(1, 4)].symbol(), "▌");
    let title = &buf[(25, 4)];
    assert_eq!(title.bg, Color::Indexed(237));
    assert!(!title.modifier.contains(Modifier::REVERSED));
    assert!(title.modifier.contains(Modifier::BOLD));
    assert_eq!(buf[(3, 4)].fg, Color::Reset, "age on the selected row");
    assert_eq!(buf[(0, 2)].fg, Color::Indexed(240));
    assert_eq!(buf[(1, 1)].symbol(), "A");
    assert!(!buf[(1, 1)].modifier.contains(Modifier::REVERSED));
    assert!(buf[(1, 1)].modifier.contains(Modifier::BOLD));
    assert_eq!(buf[(1, 1)].fg, Color::Cyan);
    let tabs: Vec<_> = (0..80).map(|x| &buf[(x, 1)]).collect();
    assert!(
        tabs.iter()
            .all(|c| c.bg == Color::Reset && !c.modifier.contains(Modifier::REVERSED)),
        "no tab shares the selected row's band"
    );
    assert_eq!(buf[(1, 23)].symbol(), "↑");
    assert_eq!(buf[(1, 23)].fg, Color::Reset);
    assert_eq!(buf[(4, 23)].symbol(), "m");
    assert_eq!(buf[(4, 23)].fg, Color::Indexed(246));
}

#[test]
fn without_color_status_and_selection_still_read() {
    use ratatui::style::{Color, Modifier};
    let mut a = app(80, 24);
    a.tone = worklens_tui::Tone::NoColor;
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| view(&a, f)).unwrap();
    let buf = terminal.backend().buffer();
    assert_eq!(buf[(1, 4)].symbol(), ">");
    assert!(buf[(25, 4)].modifier.contains(Modifier::REVERSED));
    let hues = (0..24)
        .flat_map(|y| (0..80).map(move |x| (x, y)))
        .filter(|p| !matches!(buf[*p].fg, Color::Reset) || !matches!(buf[*p].bg, Color::Reset))
        .count();
    assert_eq!(hues, 0, "NO_COLOR draws no colors at all");
}

#[test]
fn small_terminals_degrade_without_panicking() {
    for (w, h) in [(1, 1), (20, 8), (79, 23)] {
        let mut a = app(w, h);
        for key in [KeyCode::PageDown, KeyCode::Enter, KeyCode::Down, KeyCode::Esc, KeyCode::Char('s')] {
            press(&mut a, key);
            let _ = screen(&a);
        }
    }
}

#[test]
fn concurrent_failures_do_not_push_freshness_or_busy_state_out_of_the_header() {
    let mut a = app(80, 24);
    let mut raw = a.snapshot.take().unwrap().raw;
    for source in ["Bugzilla", "Jira", "Phabricator", "Treeherder"] {
        raw.errors.push(worklens_core::raw::SourceError {
            source: source.into(),
            message: "Offline".into(),
            unset: false,
            retry_at: None,
        });
    }
    update(&mut a, Msg::Fetched(Ok(Box::new(raw))), now());
    a.error = Some("Refresh failed".into());
    a.action_error = Some("Open failed".into());
    a.busy = Some("Retrying".into());
    let s = screen(&a);
    let header = s.lines().next().unwrap();
    for fact in ["worklens", "Updated", "Refreshing", "s Sources", "failed"] {
        assert!(header.contains(fact), "{s}");
    }
}

#[test]
fn snooze_keeps_its_prompt_recovery_and_cancel_visible() {
    let mut a = app(80, 24);
    press(&mut a, KeyCode::Char('z'));
    assert!(screen(&a).contains("Enter alone: until new activity"));
    for c in "not-a-date".chars() {
        press(&mut a, KeyCode::Char(c));
    }
    press(&mut a, KeyCode::Enter);
    let s = screen(&a);
    assert!(s.contains("Date not understood"), "{s}");
    assert!(s.contains("> not-a-date"), "{s}");
    assert!(s.contains("Esc cancel"), "{s}");
    press(&mut a, KeyCode::Esc);
    assert!(screen(&a).contains("Next: Answer the needinfo"));
}

#[test]
fn what_changed_shows_in_overview_and_stays_while_reading() {
    let mut a = app(140, 30);
    let mut raw = a.snapshot.take().unwrap().raw;
    raw.revisions[0].reviewers[0].status = worklens_core::raw::ReviewerStatus::Accepted;
    update(&mut a, Msg::Fetched(Ok(Box::new(raw))), now());
    let s = screen(&a);
    assert!(
        s.contains("Since you looked:") && s.contains("D321987: quillfox blocking → accepted"),
        "{s}"
    );

    update(&mut a, Msg::Tick, now());
    let later = now() + jiff::SignedDuration::from_secs(1);
    update(&mut a, Msg::Tick, later);
    assert!(!a.selected().unwrap().marks.is_new, "looking at it marked it seen");
    assert!(screen(&a).contains("D321987: quillfox blocking → accepted"), "{}", screen(&a));

    let raw = a.snapshot.take().unwrap().raw;
    update(&mut a, Msg::Fetched(Ok(Box::new(raw))), later);
    assert!(!screen(&a).contains("Since you looked:"), "{}", screen(&a));
}

#[test]
fn the_drift_title_shows_the_trend_and_a_fetch_records_today() {
    let mut a = app(80, 24);
    let today = now().to_zoned(jiff::tz::TimeZone::system()).date();
    let five_days_ago = today.checked_sub(jiff::Span::new().days(5)).unwrap();
    a.drift_log.record(five_days_ago, 3, 0);
    press(&mut a, KeyCode::Char('7'));
    let s = screen(&a);
    let on = five_days_ago.strftime("%b %d").to_string();
    let title = s.lines().find(|l| l.contains("down from")).unwrap_or_default();
    assert!(title.starts_with('╰') && title.contains(&format!("down from 3 on {on}")), "{s}");

    let raw = a.snapshot.take().unwrap().raw;
    let effects = update(&mut a, Msg::Fetched(Ok(Box::new(raw))), now());
    let [worklens_tui::app::Effect::RecordDrift(day)] = effects.as_slice() else {
        panic!("{effects:?}")
    };
    assert_eq!((day.date, day.mine), (today, 0));
    assert!(screen(&a).contains("down from 3"), "{}", screen(&a));
}

fn landed_app(w: u16, h: u16) -> App {
    let mut a = landing_app(w, h);
    let mut raw = a.snapshot.take().unwrap().raw;
    let rev = raw.revisions.iter_mut().find(|r| r.id.0 == 321987).unwrap();
    rev.reviewers[0].status = worklens_core::raw::ReviewerStatus::Accepted;
    let bug = raw.bugs.iter_mut().find(|b| b.id.0 == 1995008).unwrap();
    bug.release_flags.insert("cf_status_firefox161".into(), "fixed".into());
    bug.release_flags.insert("cf_status_firefox160".into(), "affected".into());
    bug.release_flags.insert("cf_status_firefox159".into(), "---".into());
    bug.release_flags.insert("cf_status_firefox_esr153".into(), "unaffected".into());
    let id = bug.id;
    raw.uplift.insert(
        id,
        worklens_core::raw::Uplift {
            patch: true,
            approvals: vec![("beta".into(), "?".into())],
            flags: Vec::new(),
        },
    );
    raw.landings = Some(
        serde_json::from_value(serde_json::json!({
            "revisions":[321987],"repositories":[{
                "repository":"autoland","checkedAt":"2026-11-03T19:00:00Z",
                "pushLimit":100,"scannedPushes":1,"oldestPush":"2026-11-03T10:00:00Z","error":null,
                "matches":[{"revision":321987,"commit":"1".repeat(40),"pushRevision":"2".repeat(40),
                    "url":"https://treeherder.mozilla.org/jobs?repo=autoland","pushedAt":"2026-11-03T10:00:00Z",
                    "health":null,"healthError":"No jobs available"}]
            }]
        }))
        .unwrap(),
    );
    update(&mut a, Msg::Fetched(Ok(Box::new(raw))), now());
    press(&mut a, KeyCode::Char('2'));
    a
}

fn detail(screen: &str, wide: bool) -> Vec<String> {
    screen
        .lines()
        .filter_map(|l| {
            let l = if wide { l.split("││").nth(1)? } else { l };
            Some(l.trim_matches(|c: char| c == '│' || c == ' ').to_owned())
        })
        .collect()
}

#[test]
fn review_and_try_strips_sit_under_their_revision() {
    for (w, h) in [(80, 40), (140, 30)] {
        let lines = detail(&screen(&app(w, h)), w >= 110);
        let at = |prefix: &str| {
            lines
                .iter()
                .position(|l| l.starts_with(prefix))
                .unwrap_or_else(|| panic!("{prefix} at {w}x{h}: {lines:#?}"))
        };
        let (rev, reviewers, tries) = (at("Phabricator  D321987"), at("Reviewers"), at("Try"));
        assert!(rev < reviewers && reviewers < tries, "{lines:#?}");
        assert!(lines[reviewers].contains("waiting on quillfox (blocking)"), "{lines:#?}");
        assert!(lines[tries].contains("builds passed · lint passed · tests failed"), "{lines:#?}");
    }
}

#[test]
fn the_release_matrix_follows_the_decision_and_keeps_every_field_at_any_width() {
    for (w, h) in [(80, 24), (110, 30), (140, 30)] {
        let mut a = landed_app(w, h);
        let first = detail(&screen(&a), w >= 110);
        let next = first.iter().position(|l| l.starts_with("Next: Land D321987"));
        assert!(next.is_some(), "the decision is on the first screen at {w}x{h}: {first:#?}");
        let seen = paged(&mut a);
        let lines: Vec<String> = seen.iter().flat_map(|l| detail(l, w >= 110)).collect();
        assert!(lines.iter().any(|l| l.contains("Release channels")), "{lines:#?}");
        for word in [
            "Nightly 161",
            "Beta 160",
            "Release 159",
            "ESR 153",
            "ESR 115",
            "Reported",
            "Uplift",
            "Landing",
        ] {
            assert!(lines.iter().any(|l| l.contains(word)), "{word} at {w}x{h}: {lines:#?}");
        }
        for word in ["fixed", "affected", "not set", "unaffected", "requested", "autoland", "not checked"] {
            assert!(lines.iter().any(|l| l.contains(word)), "{word} at {w}x{h}: {lines:#?}");
        }
        assert!(!lines.iter().any(|l| l.contains("Bugzilla reports")), "{lines:#?}");
        assert!(!lines.iter().any(|l| l.contains("beta uplift")), "{lines:#?}");
        assert!(lines.iter().any(|l| l.contains(&"1".repeat(20))), "{lines:#?}");
    }
}

#[test]
fn the_release_matrix_has_channels_as_columns_when_they_fit() {
    let lines = detail(&screen(&landed_app(80, 50)), false);
    let header = lines
        .iter()
        .position(|l| l.starts_with("Nightly 161  Beta 160"))
        .expect("a header of channels");
    assert!(lines[header + 1].starts_with("Reported     fixed        affected"), "{lines:#?}");
    assert!(lines[header + 2].starts_with("Uplift       —            requested"), "{lines:#?}");
    assert!(lines[header + 3].starts_with("Landing      autoland     not checked"), "{lines:#?}");
}

#[test]
fn a_narrow_detail_pivots_the_matrix_to_a_row_per_channel() {
    let lines = detail(&screen(&landed_app(110, 50)), true);
    let header = lines.iter().position(|l| l.starts_with("Reported")).expect("a header of fields");
    assert!(lines[header].contains("Uplift") && lines[header].contains("Landing"), "{lines:#?}");
    assert!(lines[header + 1].starts_with("Nightly 161  fixed"), "{lines:#?}");
    assert!(lines[header + 5].starts_with("ESR 115"), "{lines:#?}");
}

fn line_with<'a>(screen: &'a str, text: &str) -> &'a str {
    screen
        .lines()
        .find(|l| l.contains(text))
        .unwrap_or_else(|| panic!("no {text:?} in\n{screen}"))
}

#[test]
fn settings_is_a_tab_beside_sources_and_fits_80x24() {
    let mut a = app(80, 24);
    press(&mut a, KeyCode::Char('s'));
    assert!(line_with(&screen(&a), "Sources   Settings").contains("Tab ⇥"));
    press(&mut a, KeyCode::Tab);
    let s = screen(&a);
    assert!(
        line_with(&s, "Whiteboard").contains(">Whiteboard"),
        "the cursor starts on the first row:\n{s}"
    );
    assert!(line_with(&s, "Sprint budget").contains("10 pts"), "{s}");
    assert!(line_with(&s, "Drift window").contains("30 days"), "{s}");
    assert!(line_with(&s, "Refresh after").contains("0 refreshes on open"), "{s}");
    assert!(!s.contains("changed"), "defaults are not marked:\n{s}");
    assert!(
        s.contains(&format!("1–18 of {} lines · PgUp PgDn scroll", 28 + Section::COUNT)),
        "the rest is below the fold and says so:\n{s}"
    );
    assert!(
        s.lines().last().unwrap().contains("Enter edit"),
        "the footer says what Enter does here:\n{s}"
    );
    assert!(s.lines().all(|l| l.chars().count() <= 80), "{s}");

    for _ in 0..3 {
        press(&mut a, KeyCode::Down);
    }
    let s = screen(&a);
    assert!(
        line_with(&s, ">Landing checks").contains("‹ on ›"),
        "the choice looks pickable:\n{s}"
    );
    assert!(s.lines().last().unwrap().contains("Enter → off · ←→ choose"), "{s}");
    press(&mut a, KeyCode::Right);
    let row = line_with(&screen(&a), "Landing checks").to_owned();
    assert!(row.contains("‹ off ›") && row.ends_with("changed │"), "{row}");
    update(&mut a, Msg::Done(Ok("Landing checks off; refreshing".into())), now());
    let s = screen(&a);
    assert!(line_with(&s, "Landing checks off; refreshing").contains("PgUp PgDn scroll"), "{s}");
    assert!(
        s.lines().last().unwrap().contains("Esc back"),
        "the save message leaves the keys:\n{s}"
    );

    press(&mut a, KeyCode::End);
    let s = screen(&a);
    assert!(line_with(&s, ">Telemetry").contains("shown when a metric names the bug"), "{s}");
    assert!(s.contains("custom keys: ~/.config/worklens.json"), "the end is reachable:\n{s}");
}

#[test]
fn a_typed_setting_shows_a_caret_and_bad_input_keeps_the_prompt() {
    let mut a = app(80, 24);
    press(&mut a, KeyCode::Char('s'));
    press(&mut a, KeyCode::Tab);
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Enter);
    assert!(line_with(&screen(&a), "Sprint budget").contains("10▏"), "{}", screen(&a));
    assert!(screen(&a).lines().last().unwrap().contains("Esc cancel"));
    press(&mut a, KeyCode::Backspace);
    press(&mut a, KeyCode::Backspace);
    press(&mut a, KeyCode::Char('x'));
    press(&mut a, KeyCode::Enter);
    let s = screen(&a);
    assert!(line_with(&s, "Sprint budget").contains("x▏"), "still editing:\n{s}");
    assert!(s.contains("number of points"), "the reason shows in the page:\n{s}");
    assert!(s.lines().last().unwrap().contains("Esc cancel"), "and the keys stay:\n{s}");
    press(&mut a, KeyCode::Esc);
    assert!(line_with(&screen(&a), "Sprint budget").contains("10 pts"));
}

#[test]
fn a_hidden_section_leaves_the_tabs_but_keeps_its_count_in_sight() {
    let mut a = app(80, 24);
    assert!(screen(&a).contains("Sprint 1"), "{}", screen(&a));
    let mut prefs = a.prefs.clone();
    prefs.sections[Section::Sprint.index()] = worklens_tui::Show::Hidden;
    a.set_prefs(prefs);
    let s = screen(&a);
    let tabs = s.lines().nth(1).unwrap();
    assert!(tabs.starts_with(" All 1   On you 1") && !tabs.contains("   Sprint 1"), "{s}");
    assert!(tabs.ends_with("hidden: Sprint 1"), "{s}");
    for _ in 0..Section::COUNT {
        press(&mut a, KeyCode::Right);
        assert!(a.all_tab() || a.section() == Section::Waiting, "arrows skip the hidden section");
    }
}

#[test]
fn the_selected_setting_reads_without_a_known_background() {
    let mut a = app(80, 24);
    press(&mut a, KeyCode::Char('s'));
    press(&mut a, KeyCode::Tab);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| view(&a, f)).unwrap();
    let buf = terminal.backend().buffer();
    let y = (0..24)
        .find(|y| (0..80).map(|x| buf[(x, *y)].symbol()).collect::<String>().contains(">Whiteboard"))
        .unwrap();
    assert!(
        buf[(5, y)].modifier.contains(ratatui::style::Modifier::REVERSED),
        "reverse video like the list"
    );
}

fn app_with_idea(w: u16, h: u16) -> App {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../store/fixtures/raw.json");
    let mut raw: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    raw["issues"]["AIPLAT-1416"]["parent"] = "AIPLAT-1040".into();
    raw["roadmap"] = serde_json::json!({
        "parents": { "AIPLAT-1040": {
            "key": "AIPLAT-1040", "summary": "Example epic: text extraction", "status": "In Progress",
            "statusCategory": "indeterminate", "assignee": null, "type": "Epic",
            "updated": "2026-11-01T12:00:00Z", "points": null, "sprint": null, "ideas": ["AIDI-79"],
        }},
        "ideas": { "AIDI-79": {
            "key": "AIDI-79", "summary": "Example idea: page extraction", "status": "Developing",
            "statusCategory": "indeterminate", "assignee": "pm@mozilla.com", "updated": "2026-11-03T09:00:00Z",
            "weeklyStatus": "Dev on track", "target": "Fx158.0.1 (Oct 20)", "quarter": "Q4 | 2026",
        }},
    });
    let raw: Raw = serde_json::from_value(raw).unwrap();
    let opts = Options {
        cache_minutes: None,
        agent: None,
        dir: PathBuf::from("/tmp"),
        keys: Vec::new(),
    };
    let mut app = App::new(CoreConfig::default(), opts, Some(raw), Marks::default(), now());
    update(&mut app, Msg::Resize(w, h), now());
    app
}

#[test]
fn the_ideas_tab_shows_the_idea_and_the_work_under_it_at_80x24() {
    let mut a = app_with_idea(80, 24);
    assert!(!line_with(&screen(&a), "Waiting on you").contains("AIDI"), "the idea is not a turn");
    press(&mut a, KeyCode::Char('6'));
    let s = screen(&a);
    assert!(line_with(&s, "On you 1").contains("Ideas 1"), "{s}");
    assert!(line_with(&s, "AIDI-79").contains("Example idea: page extraction"), "{s}");
    assert!(
        s.contains("Developing, Dev on track, target Fx158.0.1 (Oct 20)"),
        "management's view is the reason:\n{s}"
    );
    assert!(s.contains("Next: Tell the idea's owner where your work stands"), "{s}");
    assert!(s.lines().all(|l| l.chars().count() <= 80), "{s}");
}

#[test]
fn work_names_its_epic_and_idea_and_the_idea_names_its_work() {
    let mut a = app_with_idea(140, 44);
    let s = screen(&a);
    assert!(line_with(&s, "Epic ").contains("AIPLAT-1040 Example epic: text extraction"), "{s}");
    assert!(line_with(&s, "Idea ").contains("AIDI-79 Example idea: page extraction"), "{s}");
    press(&mut a, KeyCode::Char('6'));
    let s = screen(&a);
    assert!(s.contains("Your work under it"), "{s}");
    assert!(line_with(&s, "1995008").contains("Support view-source"), "{s}");
    assert!(
        s.contains("needinfo from a@mozilla.com"),
        "each item's own reason sits under it:\n{s}"
    );
    assert!(line_with(&s, "~ AIDI-79 targets").contains("14 days ago"), "{s}");
    assert!(s.contains("The idea and your work disagree"), "{s}");
}

#[test]
fn an_idea_offers_an_engineering_update_instead_of_an_agent_brief() {
    let mut a = app_with_idea(140, 44);
    press(&mut a, KeyCode::Char('7'));
    press(&mut a, KeyCode::Char(' '));
    let s = screen(&a);
    assert!(s.contains("Copy an engineering update for AIDI-79"), "{s}");
    assert!(!s.contains("Copy a brief for a coding agent"), "{s}");
    assert!(s.contains("Open AIDI-79 in Jira"), "{s}");
}

#[test]
fn the_timeline_tab_lists_dated_events_and_where_the_fix_ships() {
    for (w, h) in [(80, 24), (140, 30)] {
        let mut a = app(w, h);
        let mut raw = a.snapshot.take().unwrap().raw;
        raw.bugs[0].creation_time = Some("2026-10-01T09:00:00Z".parse().unwrap());
        raw.bugs[0].release_flags.insert("cf_status_firefox161".into(), "fixed".into());
        update(&mut a, Msg::Fetched(Ok(Box::new(raw))), now());
        assert!(screen(&a).contains("Timeline"), "{}", screen(&a));
        assert!(
            screen(&a).contains("Bugzilla marks Firefox 161 fixed"),
            "Overview says where it ships:\n{}",
            screen(&a)
        );
        press(&mut a, KeyCode::Tab);
        let s = screen(&a);
        assert!(s.contains("Oct 1") && s.contains("Bug 1995008 filed"), "{s}");
        assert!(s.contains("D321987 pushed to try"), "{s}");
        assert!(
            s.contains("Release") && s.contains("scheduled Beta") && s.contains("merge Nov 5"),
            "{s}"
        );
        assert!(s.contains("build inclusion") && s.contains("unverified"), "{s}");
        assert!(s.lines().all(|l| l.chars().count() <= w as usize), "{s}");
    }
}

#[test]
fn opening_says_what_changed_since_the_last_look_until_a_key_is_pressed() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../store/fixtures/raw.json");
    let raw = || -> Raw { serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap() };
    let mut marks = app(80, 24).marks;
    marks.last_look = Some("2026-11-03T12:00:00Z".parse().unwrap());
    let mut changed = raw();
    changed.revisions[0].reviewers[0].status = worklens_core::raw::ReviewerStatus::Accepted;
    let opts = || Options {
        cache_minutes: None,
        agent: None,
        dir: PathBuf::from("/tmp"),
        keys: Vec::new(),
    };
    let mut a = App::new(CoreConfig::default(), opts(), Some(changed), marks.clone(), now());
    update(&mut a, Msg::Resize(80, 24), now());
    let last = screen(&a).lines().last().unwrap().to_owned();
    assert!(last.contains("Since you looked, 8h ago: 1 changed"), "{last}");
    assert!(
        last.contains("· Bug 1995008 D321987: quillfox"),
        "the first change fits, cut short:\n{last}"
    );
    press(&mut a, KeyCode::Down);
    assert!(
        screen(&a).lines().last().unwrap().contains("↑↓ move"),
        "a key brings the hints back"
    );

    let mut quiet = App::new(CoreConfig::default(), opts(), Some(raw()), marks, now());
    update(&mut quiet, Msg::Resize(80, 24), now());
    assert!(
        screen(&quiet)
            .lines()
            .last()
            .unwrap()
            .contains("Nothing new since you looked, 8h ago")
    );
}

#[test]
fn the_needinfo_comment_is_shown_once_as_the_question() {
    let s = screen(&app(160, 40));
    assert_eq!(s.matches("Can you look at this?").count(), 1, "{s}");
    assert!(s.contains("a asked, 4d ago"), "{s}");
}

#[test]
fn the_legend_gives_each_glyph_one_meaning() {
    let mut a = app(80, 24);
    press(&mut a, KeyCode::Char('?'));
    let s = screen(&a);
    assert_eq!(s.matches("~   ").count(), 1, "{s}");
    assert!(s.contains("~   old try pass") && s.contains("*   important"), "{s}");
}

#[test]
fn the_header_groups_identity_with_the_sprint_and_release_with_freshness() {
    let s = screen(&app(160, 24));
    let header = s.lines().next().unwrap();
    assert!(header.starts_with(" worklens   Sprint  "), "{header}");
    assert!(header.ends_with("Beta merge in 2 days   Updated 19m ago"), "{header}");
    let s = screen(&app(80, 24));
    let header = s.lines().next().unwrap();
    assert!(header.starts_with(" worklens   Sprint 3 of 10 pts"), "{header}");
    assert!(header.ends_with("Updated 19m ago"), "{header}");
}

#[test]
fn the_sprint_bar_tells_committed_from_empty_cells_in_every_theme() {
    use ratatui::style::Color;
    for tone in [worklens_tui::Tone::Dark, worklens_tui::Tone::Light, worklens_tui::Tone::NoColor] {
        let mut a = app(160, 24);
        a.tone = tone;
        let mut terminal = Terminal::new(TestBackend::new(160, 24)).unwrap();
        terminal.draw(|f| view(&a, f)).unwrap();
        let buf = terminal.backend().buffer();
        let cells: Vec<(String, Color)> = (0..160)
            .map(|x| (buf[(x, 0)].symbol().to_owned(), buf[(x, 0)].fg))
            .filter(|(sym, _)| matches!(sym.as_str(), "█" | "▓" | "░"))
            .collect();
        assert_eq!(cells.len(), 10, "{tone:?}");
        let (committed, empty) = (&cells[0], &cells[9]);
        assert_ne!(committed.0, empty.0, "{tone:?}: shape alone tells them apart");
        assert_eq!(empty.0, "░", "{tone:?}");
    }
}

#[test]
fn every_footer_and_hint_separates_keys_the_same_way() {
    use ratatui::style::Color;
    let mut a = app(80, 24);
    a.tone = worklens_tui::Tone::Dark;
    let s = screen(&a);
    assert_eq!(
        s.lines().last().unwrap(),
        " ↑↓ move · ←→ section · Enter open · g go · y copy · Space actions · ? help"
    );
    let hint = line_with(&s, "lines · PgUp PgDn scroll");
    assert!(
        hint.contains("│ 1–10 of 13 lines · PgUp PgDn scroll "),
        "no more ↓ beside the range: {s}"
    );
    assert!(!s.contains("more ↓"), "{s}");
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| view(&a, f)).unwrap();
    let buf = terminal.backend().buffer();
    let y = s.lines().position(|l| l.contains("PgUp PgDn scroll")).unwrap() as u16;
    let x = line_with(&s, "PgUp PgDn scroll").find("PgUp").unwrap();
    let x = line_with(&s, "PgUp PgDn scroll")[..x].chars().count() as u16;
    assert_eq!(buf[(x, y)].fg, Color::Reset, "keys in the default colour");
    assert_eq!(buf[(x + 10, y)].fg, Color::Indexed(246), "labels quiet");
    assert_eq!(buf[(1, 23)].fg, Color::Reset);
    for (keys, footer) in [
        (vec![KeyCode::Char(' ')], "↑↓ choose · Enter or key run · Esc back"),
        (
            vec![KeyCode::Char('s')],
            "PgUp PgDn scroll · Tab settings · r retry · Esc back · q quit",
        ),
        (vec![KeyCode::Char('?')], "Esc close · q quit"),
    ] {
        let mut a = app(80, 24);
        for k in keys {
            press(&mut a, k);
        }
        let s = screen(&a);
        assert!(s.lines().last().unwrap().ends_with(footer), "{s}");
    }
}

fn underlined(s: &str, name: &str) -> bool {
    let lines: Vec<&str> = s.lines().collect();
    lines.iter().enumerate().any(|(y, l)| {
        let Some(at) = l.find(&format!(" {name} ")) else { return false };
        let x = l[..at].chars().count() + 1;
        let w = name.chars().count();
        lines.get(y + 1).is_some_and(|below| {
            let cells: Vec<char> = below.chars().collect();
            cells.get(x..x + w).is_some_and(|u| u.iter().all(|c| *c == '━'))
                && cells.get(x + w) != Some(&'━')
                && matches!(cells.first(), Some('╭'))
        })
    })
}

#[test]
fn detail_and_settings_tabs_are_underlined_in_their_box_border_like_sections() {
    for (w, h) in [(80, 24), (160, 30)] {
        let mut a = app(w, h);
        let s = screen(&a);
        assert!(underlined(&s, "All 1"), "{s}");
        assert!(underlined(&s, "Overview"), "{w}x{h}:\n{s}");
        assert!(!s.lines().any(|l| l.starts_with("│ ━")), "no rule row inside the box:\n{s}");
        press(&mut a, KeyCode::Tab);
        assert!(underlined(&screen(&a), "Timeline"), "{w}x{h}");
        press(&mut a, KeyCode::Char('s'));
        let s = screen(&a);
        assert!(underlined(&s, "Sources"), "{s}");
        press(&mut a, KeyCode::Tab);
        assert!(underlined(&screen(&a), "Settings"), "{w}x{h}");
    }
}

#[test]
fn sources_show_their_rows_at_once_and_spin_only_the_pending_ones() {
    let mut a = app(80, 24);
    press(&mut a, KeyCode::Char('s'));
    let s = screen(&a);
    assert!(line_with(&s, "Reading your sources and tokens").starts_with("│ ⠋ "), "{s}");
    let check = |name: &str, ok: bool, pending: bool, detail: &str| worklens_tui::Check {
        name: name.into(),
        ok,
        required: name == "bugzilla",
        detail: detail.into(),
        fix: Some("a fix".into()),
        pending,
    };
    update(
        &mut a,
        Msg::Checks(vec![
            check("bugzilla", true, true, "checking Bugzilla answers"),
            check("jira", false, false, "no token; sprint and Jira drift are skipped"),
        ]),
        now(),
    );
    let s = screen(&a);
    assert!(line_with(&s, "bugzilla").contains("⠋ bugzilla checking Bugzilla answers"), "{s}");
    assert!(line_with(&s, "jira").contains("~ jira"), "{s}");
    assert_eq!(s.matches("fix: a fix").count(), 1, "a pending row has no fix yet:\n{s}");
    update(&mut a, Msg::Tick, now());
    assert!(line_with(&screen(&a), "bugzilla").contains("⠙ bugzilla"), "the pending mark spins");
    update(&mut a, Msg::Checks(vec![check("bugzilla", true, false, "signed in as me")]), now());
    let frame = a.frame;
    update(&mut a, Msg::Tick, now());
    assert_eq!(a.frame, frame, "nothing animates once every check is in");
    assert!(line_with(&screen(&a), "bugzilla").contains("✓ bugzilla"));
}

fn says_off_never_failed(screen: &str) {
    let problems = worklens_testkit::screen_problems(screen, &["jira", "phabricator"], false);
    assert!(problems.is_empty(), "{problems:#?}\n{screen}");
}

#[test]
fn a_bugzilla_only_user_sees_what_is_off_and_never_that_it_failed() {
    for (w, h) in [(80, 24), (160, 48)] {
        let mut a = app_from("bugzilla_only.json", w, h);
        for _ in 0..Section::COUNT {
            says_off_never_failed(&screen(&a));
            press(&mut a, KeyCode::Tab);
            says_off_never_failed(&screen(&a));
            press(&mut a, KeyCode::Right);
        }
        a.snapshot = None;
        a.rows.clear();
        a.busy = Some("Fetching bugs".into());
        let s = screen(&a);
        assert!(s.contains("Fetching your work…"), "{s}");
        says_off_never_failed(&s);
    }
}

#[test]
fn source_rows_wrap_under_their_detail_and_keep_long_names_whole() {
    let mut a = app(60, 24);
    press(&mut a, KeyCode::Char('s'));
    let check = |name: &str, detail: &str| worklens_tui::Check {
        name: name.into(),
        ok: false,
        required: false,
        detail: detail.into(),
        fix: Some("`worklens auth set jira` (an API token from https://id.atlassian.com/manage-profile/security/api-tokens)".into()),
        pending: false,
    };
    update(
        &mut a,
        Msg::Checks(vec![
            check("jira", "no token; sprint and Jira drift are skipped · last fetch: not set up"),
            check("release trains", "last fetch: 1 request, slowest 114 ms"),
        ]),
        now(),
    );
    let s = screen(&a);
    assert!(s.contains("~ release trains last fetch"), "{s}");
    let column = line_with(&s, "~ jira").find("no token").unwrap();
    let body: Vec<&str> = s
        .lines()
        .skip_while(|l| !l.contains("~ jira"))
        .take_while(|l| !l.contains("needed"))
        .collect();
    for line in &body[1..] {
        let inner = line.trim_start_matches('│').trim_end_matches('│').trim_end();
        if inner.is_empty() || inner.contains("~ release trains") {
            continue;
        }
        let at = line.find(inner.trim_start()).unwrap();
        assert_eq!(at, column, "wrapped text starts under the detail:\n{s}");
    }
}

#[test]
fn a_long_sources_page_scrolls_to_its_last_line() {
    let mut a = app(80, 24);
    press(&mut a, KeyCode::Char('s'));
    let checks = (0..30)
        .map(|i| worklens_tui::Check {
            name: format!("source {i}"),
            ok: true,
            required: false,
            detail: "reachable · last fetch: 3 requests, slowest 120 ms".into(),
            fix: None,
            pending: false,
        })
        .collect();
    update(&mut a, Msg::Checks(checks), now());
    assert!(!screen(&a).contains("✗ needed"), "the legend starts below the fold");
    for _ in 0..20 {
        press(&mut a, KeyCode::PageDown);
    }
    let s = screen(&a);
    assert!(s.contains("✗ needed"), "paging down reaches the legend:\n{s}");
    assert!(s.contains("source 29"), "{s}");
}

fn overloaded(w: u16, h: u16) -> App {
    overloaded_with(w, h, |_| {})
}

fn overloaded_with(w: u16, h: u16, edit: impl FnOnce(&mut serde_json::Value)) -> App {
    let path = format!("{}/../store/fixtures/busy.json", env!("CARGO_MANIFEST_DIR"));
    let mut value: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    edit(&mut value);
    let raw: Raw = serde_json::from_value(value).unwrap();
    let opts = Options {
        cache_minutes: None,
        agent: None,
        dir: PathBuf::from("/tmp"),
        keys: Vec::new(),
    };
    let cfg = CoreConfig {
        whiteboard: Some("[aiplatform]".into()),
        ..CoreConfig::default()
    };
    let mut app = App::new(cfg, opts, Some(raw), Marks::default(), now());
    update(&mut app, Msg::Resize(w, h), now());
    app
}

fn filter_to(app: &mut App, text: &str) {
    press(app, KeyCode::Char('/'));
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
    press(app, KeyCode::Enter);
}

fn open_section(app: &mut App, tab: &str) {
    for _ in 0..Section::COUNT {
        let s = screen(app);
        let tabs: Vec<char> = s.lines().nth(1).unwrap_or_default().chars().collect();
        let border: Vec<char> = s.lines().nth(2).unwrap_or_default().chars().collect();
        let name: Vec<char> = tab.chars().collect();
        let at = tabs
            .windows(name.len())
            .enumerate()
            .find_map(|(at, w)| (w == name.as_slice() && tabs.get(at + name.len()).is_none_or(|c| c.is_whitespace())).then_some(at));
        if at.is_some_and(|c| border.get(c) == Some(&'━')) {
            return;
        }
        press(app, KeyCode::Right);
    }
    panic!("no {tab} section in\n{}", screen(app));
}

#[test]
fn an_approved_uplift_does_not_promise_a_nightly_it_already_shipped_in() {
    for (w, h) in [(80, 24), (200, 50)] {
        let mut a = overloaded(w, h);
        open_section(&mut a, "Land 4");
        filter_to(&mut a, "2000469");
        let s = screen(&a);
        assert!(s.contains("uplift to Beta 146 approved"), "{s}");
        assert!(s.contains("Bugzilla marks Firefox 147 fixed"), "{s}");
        assert!(
            !s.contains("Expected Firefox 147"),
            "the fix is already in Nightly 147 and the step is a Beta uplift:\n{s}"
        );
        let mut a = overloaded(w, h);
        open_section(&mut a, "Land 4");
        filter_to(&mut a, "1998253");
        let s = screen(&a);
        assert!(
            s.contains("Expected Firefox 147 if landed by Nov 8 "),
            "an accepted revision still gets the countdown:\n{s}"
        );
    }
}

#[test]
fn jira_keys_in_the_list_are_never_cut() {
    for (w, h) in [(80, 24), (200, 50)] {
        let mut a = overloaded(w, h);
        open_section(&mut a, "Sprint 15");
        let s = screen(&a);
        assert!(!s.contains("AIPLAT-15…"), "rows can't share a cut key:\n{s}");
        assert!(s.contains("AIPLAT-1528"), "{s}");
    }
}

#[test]
fn the_sprint_gauge_counts_work_in_review_outside_it_when_there_is_room() {
    let header = |a: &App| screen(a).lines().next().unwrap().to_owned();
    let wide = header(&overloaded(260, 50));
    assert!(wide.contains(" · 27 in review outside"), "{wide}");
    let narrow = header(&overloaded(80, 24));
    assert!(narrow.contains("of 10 pts") && !narrow.contains("outside"), "{narrow}");
    let none = header(&app(200, 50));
    assert!(none.contains("Sprint") && !none.contains("outside"), "{none}");
}

#[test]
fn sprint_done_carries_its_unit() {
    let s = screen(&overloaded(200, 50));
    let header = line_with(&s, "of 10 pts");
    assert!(header.contains(" · 13 pts done"), "13 is points, not tickets:\n{header}");
}

#[test]
fn an_idea_names_its_target_quarter_once() {
    for (w, h) in [(80, 24), (200, 50)] {
        let mut a = overloaded(w, h);
        open_section(&mut a, "Ideas 4");
        filter_to(&mut a, "AIDI-81");
        let s = screen(&a);
        let target = line_with(&s, "Target ");
        assert_eq!(target.matches("Q3").count(), 1, "{target}");
        assert!(target.contains("Q3 (Sep 30, 2026)"), "the dated target stays:\n{target}");
        let mut a = overloaded_with(w, h, |v| v["roadmap"]["ideas"]["AIDI-81"]["target"] = serde_json::Value::Null);
        open_section(&mut a, "Ideas 4");
        filter_to(&mut a, "AIDI-81");
        let s = screen(&a);
        assert!(
            line_with(&s, "Target ").contains("Q3"),
            "with no target, the quarter is the target:\n{s}"
        );
    }
}

#[test]
fn a_sprint_with_nothing_done_says_nothing_about_done() {
    let s = screen(&app(160, 40));
    let header = line_with(&s, "of 10 pts");
    assert!(header.contains("3 of 10 pts"), "{header}");
    assert!(!header.contains("done"), "{header}");
}

#[test]
fn a_rate_limited_source_says_so_instead_of_unavailable() {
    let mut a = app(100, 24);
    let mut raw = a.snapshot.take().unwrap().raw;
    for (source, retry_at) in [("bugzilla", Some("2026-11-03T20:30:00Z".parse().unwrap())), ("jira", None)] {
        raw.errors.push(worklens_core::raw::SourceError {
            source: source.into(),
            message: "rate limited, try again after 20:30".into(),
            unset: false,
            retry_at,
        });
    }
    update(&mut a, Msg::Fetched(Ok(Box::new(raw))), now());
    let s = screen(&a);
    let header = s.lines().next().unwrap();
    assert!(header.contains("bugzilla rate limited"), "{header}");
    assert!(header.contains("jira unavailable"), "{header}");
    assert!(!header.contains("bugzilla, jira"), "{header}");
}

#[test]
fn a_long_backout_cause_wraps_in_the_detail_and_stays_inside_80_columns() {
    let cause = "causing bc failures in browser_ml_prefetch.js and browser_ml_idle.js on Windows 11 x64 asan opt and Linux 18.04 x64 tsan opt. CLOSED TREE";
    for (w, h) in [(80, 24), (160, 40)] {
        let mut a = overloaded_with(w, h, |raw| {
            let auto = &mut raw["landings"]["repositories"][0];
            let backout = auto["backouts"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|b| b["bugs"][0] == 2010001)
                .unwrap();
            backout["cause"] = serde_json::json!(cause);
        });
        filter_to(&mut a, "2010001");
        let s = screen(&a);
        assert!(s.contains(" bo "), "the tag is in the list:\n{s}");
        assert!(s.contains("backed out of autoland 3h after"), "{s}");
        assert!(s.contains("CLOSED TREE"), "the whole cause is readable:\n{s}");
        assert!(s.lines().all(|l| unicode_width::UnicodeWidthStr::width(l) <= w as usize), "{s}");
        assert!(s.contains("Open the backout of bug 2010001"), "{s}");
    }
}

#[test]
fn the_landed_tab_says_where_each_fix_is_and_shows_its_release_table() {
    for (w, h) in [(80, 40), (160, 40)] {
        let mut a = overloaded(w, h);
        open_section(&mut a, "Landed");
        filter_to(&mut a, "2010102");
        let s = screen(&a);
        assert!(s.contains(" ld "), "{s}");
        assert!(s.contains("Bugzilla marks Firefox 146 fixed;"), "{s}");
        assert!(s.contains("Release 145"), "the release table is shown:\n{s}");
        assert!(s.contains("Open bug 2010102 in Bugzilla"), "{s}");
        assert!(s.lines().all(|l| unicode_width::UnicodeWidthStr::width(l) <= w as usize), "{s}");
    }
}

#[test]
fn backlog_items_remain_reachable_in_other_without_a_separate_destination() {
    let mut a = overloaded(80, 24);
    assert!(!a.tab_shown(Section::Backlog.index()));
    open_section(&mut a, "Backlog");
    let ids: Vec<String> = a
        .rows
        .iter()
        .map(|i| a.snapshot.as_ref().unwrap().id(a.snapshot.as_ref().unwrap().entry(*i)).to_string())
        .collect();
    let expected: Vec<String> = a
        .snapshot
        .as_ref()
        .unwrap()
        .section(Section::Backlog, false)
        .map(|i| a.snapshot.as_ref().unwrap().id(a.snapshot.as_ref().unwrap().entry(i)).to_string())
        .collect();
    assert!(!expected.is_empty());
    assert!(expected.iter().all(|id| ids.contains(id)));
    filter_to(&mut a, &expected[0]);
    let s = screen(&a);
    assert!(s.contains("not started"), "{s}");
    update(&mut a, Msg::Key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE)), now());
    let s = screen(&a);
    assert!(s.contains("Open"), "{s}");
}

#[test]
fn completed_work_keeps_its_facts_without_attention_colors() {
    use ratatui::style::Color;
    for tone in [worklens_tui::Tone::Dark, worklens_tui::Tone::Light, worklens_tui::Tone::NoColor] {
        let mut a = overloaded_with(80, 40, |raw| {
            let bug = raw["bugs"].as_array_mut().unwrap().iter_mut().find(|b| b["id"] == 2010102).unwrap();
            bug["severity"] = serde_json::json!("S1");
            bug["release_flags"]["cf_tracking_firefox146"] = serde_json::json!("+");
        });
        a.tone = tone;
        open_section(&mut a, "Landed");
        filter_to(&mut a, "2010102");
        let text = screen(&a);
        assert!(text.contains("Bugzilla marks Firefox 146 fixed"), "{text}");
        assert!(text.contains("S1") && text.contains("Tracked"), "the facts remain visible:\n{text}");
        assert!(!text.contains("!ld") && !text.contains("*ld"), "{text}");
        let mut terminal = Terminal::new(TestBackend::new(80, 40)).unwrap();
        terminal.draw(|f| view(&a, f)).unwrap();
        for y in 1..39 {
            for x in 0..80 {
                let cell = &terminal.backend().buffer()[(x, y)];
                assert!(
                    !matches!(cell.fg, Color::Red | Color::Yellow),
                    "completed work is reference material: {tone:?} at {x},{y}"
                );
            }
        }
    }
}

#[test]
fn only_hidden_destinations_with_items_are_signposted() {
    let mut empty = app(80, 24);
    let mut prefs = empty.prefs.clone();
    prefs.sections[Section::Landed.index()] = worklens_tui::Show::Hidden;
    empty.set_prefs(prefs);
    assert_eq!(empty.counts[Section::Landed.index()], 0);
    assert!(!empty.hidden_with_work().contains(&Section::Landed.index()));
    let mut busy = overloaded(80, 24);
    let mut prefs = busy.prefs.clone();
    prefs.sections[Section::Other.index()] = worklens_tui::Show::Hidden;
    prefs.sections[Section::Backlog.index()] = worklens_tui::Show::Hidden;
    busy.set_prefs(prefs);
    assert!(busy.hidden_with_work().contains(&Section::Other.index()));
    assert!(!busy.hidden_with_work().contains(&Section::Backlog.index()));
}

#[test]
fn the_release_estimate_keeps_the_existing_two_day_color_boundary() {
    use ratatui::style::Color;
    for (merge, release, expected) in [
        ("2026-11-06", "2026-11-07", Color::Yellow),
        ("2026-11-07", "2026-11-08", Color::Indexed(246)),
    ] {
        let mut a = overloaded_with(80, 40, |raw| {
            raw["trains"]["nextMerge"] = serde_json::json!(merge);
            raw["trains"]["nextRelease"] = serde_json::json!(release);
        });
        a.tone = worklens_tui::Tone::Dark;
        open_section(&mut a, "Land 4");
        filter_to(&mut a, "1998253");
        let mut terminal = Terminal::new(TestBackend::new(80, 40)).unwrap();
        terminal.draw(|f| view(&a, f)).unwrap();
        let buf = terminal.backend().buffer();
        let y = (0..40)
            .find(|y| {
                (0..80)
                    .map(|x| buf[(x, *y)].symbol())
                    .collect::<String>()
                    .contains("Expected Firefox")
            })
            .unwrap();
        assert_eq!(buf[(2, y)].fg, expected, "{merge}\n{}", screen(&a));
    }
}

fn app_with_stack(w: u16, h: u16) -> App {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../store/fixtures/raw.json");
    let mut raw: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let rev = |id: u32| {
        serde_json::json!({
            "id": id, "phid": format!("PHID-DREV-{id}"), "title": format!("Captcha patch {id}"), "status": "needs-review",
            "author": "PHID-USER-me", "bug": null, "modified": "2026-11-02T12:00:00Z", "reviewers": [],
        })
    };
    let revisions = raw["revisions"].as_array_mut().unwrap();
    revisions.extend([rev(338973), rev(338971), rev(338972)]);
    raw["dependencies"] = serde_json::json!({ "parents": {
        "338972": ["PHID-DREV-338971"], "338973": ["PHID-DREV-338972"],
    }});
    let raw: Raw = serde_json::from_value(raw).unwrap();
    let opts = Options {
        cache_minutes: None,
        agent: None,
        dir: PathBuf::from("/tmp"),
        keys: Vec::new(),
    };
    let mut app = App::new(CoreConfig::default(), opts, Some(raw), Marks::default(), now());
    update(&mut app, Msg::Resize(w, h), now());
    app
}

#[test]
fn a_stack_is_a_tree_under_one_header_in_landing_order() {
    let mut a = app_with_stack(120, 30);
    press(&mut a, KeyCode::Char('4'));
    let s = screen(&a);
    let lines: Vec<&str> = s.lines().collect();
    let head = lines
        .iter()
        .position(|l| l.contains("┌ Stack of 3 · bottom D338971 needs-review"))
        .unwrap_or_else(|| panic!("{s}"));
    assert!(lines[head + 1].contains("├ D338971"), "{s}");
    assert!(lines[head + 2].contains("├ D338972"), "{s}");
    assert!(lines[head + 3].contains("└ D338973"), "{s}");
    assert!(
        lines[head + 1].starts_with("│>"),
        "the cursor starts on the bottom patch, not the header: {s}"
    );

    press(&mut a, KeyCode::Down);
    let s = screen(&a);
    assert!(line_with(&s, "├ D338972").starts_with("│>"), "one Down moves past no header: {s}");
    assert!(s.contains("Stack: 2 of 3"), "{s}");
}

#[test]
fn the_stack_header_fits_80x24_and_the_count_ignores_it() {
    let mut a = app_with_stack(80, 24);
    press(&mut a, KeyCode::Char('4'));
    let s = screen(&a);
    assert!(s.lines().all(|l| l.chars().count() <= 80), "{s}");
    assert!(line_with(&s, "On others").contains("On others 3"), "the header is not counted: {s}");
}

#[test]
fn the_header_says_which_sources_are_read_and_which_are_not_set_up() {
    let s = screen(&app(140, 30));
    assert!(line_with(&s, "worklens").contains("Bugzilla ✓  Jira ✓  Phabricator ✓"), "{s}");
    let s = screen(&app(80, 24));
    assert!(line_with(&s, "worklens").contains("Sources ✓"), "{s}");
    for (w, h) in [(80, 24), (160, 48)] {
        let s = screen(&app_from("bugzilla_only.json", w, h));
        let header = s.lines().next().unwrap();
        assert!(header.contains("Jira") && header.contains("not set up"), "{s}");
        assert!(header.contains("Phabricator"), "{s}");
        assert!(!header.contains('✗'), "unset is not a failure: {s}");
    }
}

#[test]
fn the_header_says_when_bugzilla_shows_only_public_bugs() {
    let s = screen(&app_from("bugzilla_only.json", 160, 48));
    assert!(s.lines().next().unwrap().contains("Bugzilla: public bugs only"), "{s}");
    let s = screen(&app_with_raw(80, 24, |raw| raw["publicBugsOnly"] = true.into()));
    assert!(s.lines().next().unwrap().contains("Public bugs only"), "{s}");
    let s = screen(&app(140, 30));
    assert!(!s.to_lowercase().contains("public bugs only"), "{s}");
}

#[test]
fn a_wide_list_spells_out_tags_and_labels_its_columns() {
    let s = screen(&overloaded(200, 50));
    let head = line_with(&s, "Age  Why");
    assert!(head.contains("ID") && head.contains("Title"), "{s}");
    assert!(s.contains("asked of you"), "{s}");
    assert!(s.contains("backed out"), "{s}");
    assert!(s.contains("! asked of you"), "priority is its own column:\n{s}");
    let s = screen(&overloaded(80, 24));
    assert!(s.contains("! ni?"), "80 columns keep the short tags:\n{s}");
}

#[test]
fn a_stack_split_across_sections_says_how_much_of_it_is_here() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../store/fixtures/raw.json");
    let mut raw: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let rev = |id: u32, status: &str| {
        serde_json::json!({
            "id": id, "phid": format!("PHID-DREV-{id}"), "title": format!("Captcha patch {id}"), "status": status,
            "author": "PHID-USER-me", "bug": null, "modified": "2026-11-02T12:00:00Z", "reviewers": [],
        })
    };
    let revisions = raw["revisions"].as_array_mut().unwrap();
    revisions.extend([rev(338973, "accepted"), rev(338971, "needs-revision"), rev(338972, "needs-review")]);
    raw["dependencies"] = serde_json::json!({ "parents": {
        "338972": ["PHID-DREV-338971"], "338973": ["PHID-DREV-338972"],
    }});
    let raw: Raw = serde_json::from_value(raw).unwrap();
    let opts = Options {
        cache_minutes: None,
        agent: None,
        dir: PathBuf::from("/tmp"),
        keys: Vec::new(),
    };
    let mut a = App::new(CoreConfig::default(), opts, Some(raw), Marks::default(), now());
    update(&mut a, Msg::Resize(120, 30), now());
    press(&mut a, KeyCode::Char('4'));
    let s = screen(&a);
    assert!(s.contains("┌ 1 of a 3-revision stack · bottom D338971"), "{s}");
    let details = paged(&mut a).into_iter().collect::<Vec<_>>().join("\n");
    for member in ["D338971 · needs-revision", "D338972 · needs-review", "D338973 · accepted"] {
        assert!(details.contains(member), "{member}: {details}");
    }
    assert!(a.actions().iter().any(|a| a.label == "Open D338973 in Phabricator · accepted"));
    press(&mut a, KeyCode::Char('3'));
    let s = screen(&a);
    assert!(s.contains("┌ 1 of a 3-revision stack · bottom D338971"), "{s}");
}

#[test]
fn channels_with_nothing_known_fold_into_one_line() {
    let seen = paged(&mut overloaded(200, 50));
    let folded = seen
        .iter()
        .find(|l| l.contains("Unknown") && l.contains("nothing reported or checked yet"))
        .unwrap_or_else(|| panic!("{seen:#?}"));
    assert!(folded.contains("Beta 146") && folded.contains("ESR 115"), "{folded}");
    assert!(seen.iter().any(|l| l.contains("Nightly 147")), "a channel with facts keeps its row");
}

#[test]
fn a_tall_screen_shows_the_timeline_inside_the_overview() {
    let mut a = overloaded(200, 50);
    let s = screen(&a);
    assert!(s.contains("── Timeline"), "{s}");
    assert!(!line_with(&s, "Overview").contains("Timeline"), "no separate tab for it:\n{s}");
    press(&mut a, KeyCode::Char('1'));
    let s = screen(&overloaded(200, 30));
    assert!(line_with(&s, "Overview").contains("Timeline"), "a short screen keeps the tab:\n{s}");
}

#[test]
fn a_wide_footer_shows_more_keys() {
    let s = screen(&overloaded(200, 50));
    let footer = s.lines().last().unwrap();
    for key in [
        "Enter open",
        "g go",
        "y copy",
        "Space actions",
        "/ filter",
        "d done",
        "z snooze",
        "r refresh",
        "s sources",
        "? help",
    ] {
        assert!(footer.contains(key), "{key}: {footer}");
    }
    let s = screen(&overloaded(80, 24));
    assert!(!s.lines().last().unwrap().contains("d done"), "{s}");
}

#[test]
fn filtering_keeps_every_tab_and_points_to_matches_elsewhere() {
    let mut a = overloaded(80, 24);
    let tabs = |a: &App| screen(a).lines().nth(1).unwrap().to_owned();
    let before = tabs(&a);
    press(&mut a, KeyCode::Char('1'));
    filter_to(&mut a, "AIPLAT-");
    let after = tabs(&a);
    for name in ["On you", "Land", "Returned"] {
        assert_eq!(before.contains(name), after.contains(name), "{name}: {before} / {after}");
    }
    let s = screen(&a);
    assert!(
        s.contains("No matches for “aiplat-” here") || s.contains("No matches for “AIPLAT-” here"),
        "{s}"
    );
    assert!(
        s.contains(" match →") || s.contains(" match ←"),
        "points to a section with matches:\n{s}"
    );
    assert!(
        Section::ALL.iter().any(|x| s.contains(&format!("{} has ", x.title()))),
        "names the section:\n{s}"
    );
}

fn selected_line(s: &str) -> usize {
    s.lines()
        .position(|l| l.starts_with("│>"))
        .unwrap_or_else(|| panic!("no selection:\n{s}"))
}

#[test]
fn the_menu_opens_just_below_the_selected_row_or_above_it_at_the_bottom() {
    let mut a = overloaded(200, 50);
    for _ in 0..3 {
        press(&mut a, KeyCode::Down);
    }
    press(&mut a, KeyCode::Char(' '));
    let s = screen(&a);
    let lines: Vec<&str> = s.lines().collect();
    let row = selected_line(&s);
    let below: Vec<char> = lines[row + 1].chars().collect();
    let x = 1 + 27;
    assert_eq!(below[x], '╭', "the menu starts after the row's marks, under the row:\n{s}");
    assert!(lines[row + 1].contains("╭ Actions ·"), "{s}");
    press(&mut a, KeyCode::Esc);
    press(&mut a, KeyCode::End);
    press(&mut a, KeyCode::Char(' '));
    let s = screen(&a);
    let lines: Vec<&str> = s.lines().collect();
    let row = selected_line(&s);
    assert!(lines[row - 1].contains('╰'), "near the bottom the menu sits above the row:\n{s}");
    assert!(!lines[row + 1].contains("Actions"), "{s}");
}

#[test]
fn all_heads_each_group_with_its_count_and_spaces_the_groups() {
    let s = screen(&app_with_idea(140, 44));
    let list: Vec<String> = s
        .lines()
        .skip(3)
        .map_while(|l| {
            l.strip_prefix('│')
                .and_then(|l| l.split('│').next())
                .map(|l| l.trim_end().to_owned())
        })
        .collect();
    let at = list.iter().position(|l| l == " Waiting on you 1").unwrap_or_else(|| panic!("{s}"));
    assert!(list[at + 1].contains("1995008"), "{s}");
    assert_eq!(list[at + 2], "", "a blank line between groups:\n{s}");
    assert_eq!(list[at + 3], " Drift 1", "the idea sits under Drift, its most urgent section:\n{s}");
    assert!(list[at + 4].contains("AIDI-79"), "{s}");
    let s = screen(&app_with_stack(120, 30));
    let lines: Vec<&str> = s.lines().collect();
    let head = lines
        .iter()
        .position(|l| l.contains("Waiting on others 3"))
        .unwrap_or_else(|| panic!("{s}"));
    assert!(
        lines[head + 1].contains("┌ Stack of 3"),
        "the stack header follows the group heading:\n{s}"
    );
    assert!(lines[head + 2].contains("├ D338971"), "{s}");
    assert!(lines[head + 4].contains("└ D338973"), "{s}");
}

#[test]
fn the_all_border_counts_what_lives_elsewhere_hidden_and_new() {
    let mut a = overloaded(80, 24);
    let s = a.snapshot.as_ref().unwrap();
    let backlog = s.section(Section::Other, false).count() + s.section(Section::Backlog, false).count();
    let landed = s.section(Section::Landed, false).count();
    let screen_text = screen(&a);
    assert!(
        screen_text.contains(&format!("Backlog {backlog}, Landed {landed} in their tabs →")),
        "{screen_text}"
    );
    press(&mut a, KeyCode::Char('d'));
    a.toast = None;
    assert!(screen(&a).contains("1 hidden Z shows"), "{}", screen(&a));
    open_section(&mut a, "Backlog");
    press(&mut a, KeyCode::Char('d'));
    a.toast = None;
    assert!(
        screen(&a).contains("1 hidden Z shows"),
        "a done backlog item counts in Backlog:\n{}",
        screen(&a)
    );

    let path = format!("{}/../store/fixtures/raw.json", env!("CARGO_MANIFEST_DIR"));
    let raw: Raw = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let marks: Marks = serde_json::from_value(serde_json::json!({"version": 1, "lastLook": "2026-01-01T00:00:00Z", "items": {}})).unwrap();
    let opts = Options {
        cache_minutes: None,
        agent: None,
        dir: PathBuf::from("/tmp"),
        keys: Vec::new(),
    };
    let mut a = App::new(CoreConfig::default(), opts, Some(raw), marks, now());
    update(&mut a, Msg::Resize(80, 24), now());
    let fresh = a
        .rows
        .iter()
        .filter(|i| a.snapshot.as_ref().unwrap().entry(**i).marks.is_new)
        .count();
    assert!(fresh > 0, "unseen since the last look");
    assert!(screen(&a).contains(&format!("• {fresh} new")), "{}", screen(&a));
}

#[test]
fn tabs_that_overflow_say_how_many_are_out_of_sight() {
    let mut a = overloaded(80, 24);
    let shown = App::tab_order().filter(|i| a.tab_shown(*i)).count();
    let tabs = screen(&a).lines().nth(1).unwrap().to_owned();
    let visible = App::tab_order()
        .filter(|i| a.tab_shown(*i))
        .filter(|i| tabs.contains(&format!("{} {}", a.tab_short(*i), a.counts[*i])))
        .count();
    assert!(tabs.ends_with(&format!("{} more ›", shown - visible)), "{tabs}");
    press(&mut a, KeyCode::Left);
    let tabs = screen(&a).lines().nth(1).unwrap().to_owned();
    assert!(tabs.starts_with(" ‹ ") && tabs.contains(" more  "), "{tabs}");
    let wide = screen(&overloaded(140, 30));
    let tabs = wide.lines().nth(1).unwrap();
    assert!(
        !tabs.contains(" mo ") && !tabs.ends_with(" mo"),
        "the overflow count is never cut: {tabs}"
    );
}

#[test]
fn without_a_cache_the_footer_offers_r_and_the_detail_says_what_to_set_up() {
    let mut a = app(80, 24);
    a.snapshot = None;
    a.rows.clear();
    let s = screen(&a);
    assert_eq!(s.lines().last().unwrap(), " r fetch · s sources · ? help · q quit", "{s}");
    assert!(s.contains("No work cached yet. r fetches it now"), "{s}");
    assert!(s.contains("worklens auth set jira"), "{s}");
    a.error = Some("Offline".into());
    let s = screen(&a);
    assert!(s.contains("Couldn't fetch your work.") && s.contains("Offline"), "{s}");
    assert!(!s.contains("auth set jira"), "a failure is not a setup problem:\n{s}");
}

#[test]
fn sprint_points_and_snoozes_read_in_words_on_a_wide_list() {
    let mut a = overloaded(200, 50);
    open_section(&mut a, "Sprint");
    let s = screen(&a);
    assert!(s.contains(" pts ") && s.contains("no estimate"), "{s}");
    let mut a = overloaded(80, 24);
    open_section(&mut a, "Sprint");
    let s = screen(&a);
    assert!(line_with(&s, "2006319").contains("13p "), "{s}");

    for (w, h, word) in [(200, 50, "snoozed"), (80, 24, "zz")] {
        let mut a = overloaded(w, h);
        press(&mut a, KeyCode::Char('z'));
        press(&mut a, KeyCode::Enter);
        press(&mut a, KeyCode::Char('Z'));
        let s = screen(&a);
        assert!(line_with(&s, "2010001").contains(word), "{w}x{h}:\n{s}");
    }
}

#[test]
fn the_drift_pane_names_the_key_that_fixes_it() {
    let mut a = overloaded(140, 30);
    open_section(&mut a, "Drift");
    while !a.actions().iter().any(|x| x.chord().as_deref() == Some("yf")) {
        let at = a.cursor();
        press(&mut a, KeyCode::Down);
        assert_ne!(a.cursor(), at, "busy.json needs drift with a fix");
    }
    for _ in 0..6 {
        if screen(&a).contains("Fix:") {
            break;
        }
        press(&mut a, KeyCode::Tab);
    }
    assert!(screen(&a).contains("(yf opens it"), "{}", screen(&a));
}

#[test]
fn a_filtered_all_heads_only_groups_with_matches() {
    let mut a = overloaded(200, 50);
    filter_to(&mut a, "crash");
    let s = screen(&a);
    for line in s.lines() {
        let cell = line.strip_prefix('│').and_then(|l| l.split('│').next()).unwrap_or("").trim_end();
        assert!(
            !(cell.starts_with(' ') && cell.ends_with(" 0") && !cell.contains("  ")),
            "empty heading {cell:?}:\n{s}"
        );
    }
    assert!(s.contains("Waiting on you 4"), "{s}");
}
