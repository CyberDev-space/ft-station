// SPDX-License-Identifier: GPL-3.0-only
//! The window driven as an operator drives it, through what a screen reader sees of it: every
//! command the web page gives, the window gives too, and what the engine says shows in the
//! window.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "what a test leans on fails the test, as in its body"
)]

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers, Role};
use egui_kittest::Harness;
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable, by};
use ft_station_desktop::{Lang, Station, Words};
use fts_engine::api::*;
use fts_engine::settings::{
    AllTxt, Continent, CqTargets, Depth, FreeFreq, Prefixes, Priority, PttMethod, RigKind,
    SavePeriods, Sound, Spec, Split, Stamp, Waterfall,
};
use fts_engine::{Engine, Options, Settings};

type Sent = Rc<RefCell<Vec<EngineCommand>>>;

/// Every command by name. The match has no catch-all: a new command does not compile here until
/// it is named, and then [`FROM_THE_WINDOW`] wants it reachable from the window.
fn kind(c: &EngineCommand) -> &'static str {
    match c {
        EngineCommand::Settings(_) => "settings",
        EngineCommand::QrzPassword(_) => "qrz_password",
        EngineCommand::ListDevices => "list_devices",
        EngineCommand::ListRigs => "list_rigs",
        EngineCommand::UpdateHamlib => "update_hamlib",
        EngineCommand::RevertHamlibUpdate => "revert_hamlib_update",
        EngineCommand::TestCat(_) => "test_cat",
        EngineCommand::TestPtt(_) => "test_ptt",
        EngineCommand::Monitor(_) => "monitor",
        EngineCommand::Playback { .. } => "playback",
        EngineCommand::Mode(_) => "mode",
        EngineCommand::Dial(_) => "dial",
        EngineCommand::RxFrequency(_) => "rx_frequency",
        EngineCommand::TxFrequency(_) => "tx_frequency",
        EngineCommand::TxFrequencyNow(_) => "tx_frequency_now",
        EngineCommand::TxLevel(_) => "tx_level",
        EngineCommand::Waterfall(_) => "waterfall",
        EngineCommand::RescanLog => "rescan_log",
        EngineCommand::EnableTx => "enable_tx",
        EngineCommand::HaltTx => "halt_tx",
        EngineCommand::Tune(_) => "tune",
        EngineCommand::Call(_) => "call",
        EngineCommand::Caller(_) => "caller",
        EngineCommand::Select(_) => "select",
        EngineCommand::Now(_) => "now",
        EngineCommand::Message { .. } => "message",
        EngineCommand::AddMacro(_) => "add_macro",
        EngineCommand::KeepTx5(_) => "keep_tx5",
        EngineCommand::DeleteSaved => "delete_saved",
        EngineCommand::LookupCall3 => "lookup_call3",
        EngineCommand::Browse { .. } => "browse",
        EngineCommand::ModeNow => "mode_now",
        EngineCommand::FreeFrequency => "free_frequency",
        EngineCommand::TestAlert => "test_alert",
        EngineCommand::AddToCall3 { .. } => "add_to_call3",
        EngineCommand::GenerateMessages => "generate_messages",
        EngineCommand::DxCall(_) => "dx_call",
        EngineCommand::DxGrid(_) => "dx_grid",
        EngineCommand::Report(_) => "report",
        EngineCommand::Pounce(_) => "pounce",
        EngineCommand::TxFirst(_) => "tx_first",
        EngineCommand::Automation(_) => "automation",
        EngineCommand::IgnoreDxCall => "ignore_dx_call",
        EngineCommand::IgnoreDecode(_) => "ignore_decode",
        EngineCommand::IgnoreList(_) => "ignore_list",
        EngineCommand::ClearIgnored => "clear_ignored",
        EngineCommand::KeepIgnored => "keep_ignored",
        EngineCommand::Erase(_) => "erase",
        EngineCommand::DecodeAgain => "decode_again",
        EngineCommand::ResetCounters => "reset_counters",
        EngineCommand::Lookup(_) => "lookup",
        EngineCommand::LogQso(_) => "log_qso",
        EngineCommand::Activity => "activity",
        EngineCommand::Shutdown => "shutdown",
        EngineCommand::Notice(_) => "notice",
    }
}

/// All but `shutdown`, the window closing, which the engine ends with; `activity`, which every
/// key and click sends ([`a_key_or_a_click_tells_the_engine_the_operator_is_there`]); and
/// `notice`, which the server of the web page sends beside the window (`main.rs`).
const FROM_THE_WINDOW: [&str; 52] = [
    "settings",
    "qrz_password",
    "list_devices",
    "list_rigs",
    "update_hamlib",
    "revert_hamlib_update",
    "test_cat",
    "test_ptt",
    "monitor",
    "playback",
    "mode",
    "dial",
    "rx_frequency",
    "tx_frequency",
    "tx_frequency_now",
    "tx_level",
    "waterfall",
    "rescan_log",
    "enable_tx",
    "halt_tx",
    "tune",
    "call",
    "caller",
    "select",
    "now",
    "message",
    "add_macro",
    "keep_tx5",
    "delete_saved",
    "lookup_call3",
    "add_to_call3",
    "browse",
    "mode_now",
    "free_frequency",
    "test_alert",
    "generate_messages",
    "dx_call",
    "dx_grid",
    "report",
    "pounce",
    "tx_first",
    "automation",
    "ignore_dx_call",
    "ignore_decode",
    "ignore_list",
    "clear_ignored",
    "keep_ignored",
    "erase",
    "decode_again",
    "reset_counters",
    "lookup",
    "log_qso",
];

fn settings() -> Settings {
    Settings {
        my_call: "UR3PKI".into(),
        my_grid: "KN29".into(),
        qrz_user: "ur3pki".into(),
        ..Settings::default()
    }
}

fn decode(id: u64, text: &str) -> DecodeEvent {
    DecodeEvent {
        id,
        mode: Mode::Ft8,
        period: 7,
        time: "101500".into(),
        snr: -10,
        dt: 0.1,
        freq: 1234,
        text: text.into(),
        wave: Wave::Fast,
        apriori: None,
        low_confidence: false,
        marks: Marks::default(),
        to_me: false,
        caller: None,
        cq: text.starts_with("CQ "),
        rx_window: false,
        band_activity: true,
        number: Some(id as u32),
        separator: None,
    }
}

fn qso() -> QsoStatus {
    let caller = |call: &str, prefix: &str, snr, standing, periods| Caller {
        call: call.into(),
        flag: fts_engine::flags::flag(prefix).map(Into::into),
        country: None,
        snr,
        standing,
        repeats: 1,
        roger: false,
        held: false,
        periods,
        tried: false,
    };
    QsoStatus {
        callers: vec![
            caller("K1ABC", "K", -10, Standing::Working, 2),
            caller("DL2XYZ", "DL", -8, Standing::Calling, 1),
        ],
        mode_switch: None,
        tx_enabled: false,
        tx_first: false,
        automation: Automation::Manual,
        next: Tx::Tx6,
        messages: [
            "K1ABC UR3PKI KN29",
            "K1ABC UR3PKI -10",
            "K1ABC UR3PKI R-10",
            "K1ABC UR3PKI RR73",
            "K1ABC UR3PKI 73",
            "CQ UR3PKI KN29",
        ]
        .map(String::from),
        partner: Some(k1abc()),
        log: vec![k1abc()],
        report: -10,
        pounce: false,
        keep_tx5: false,
        tx1_skipped: Some(false),
        watchdog_minutes: Some(6),
        watchdog_tripped: false,
        hound_minutes: None,
    }
}

/// The partner of [`qso`]: our report went out, theirs has not come.
fn k1abc() -> Partner {
    Partner {
        call: "K1ABC".into(),
        grid: Grid::parse("FN42"),
        rst_sent: Some("-10".into()),
        rst_rcvd: None,
        // 2026-12-16 20:22:30 UTC.
        started_ms: Some(1_797_452_550_000),
        acked: false,
        rogered: false,
        logged: false,
        site_waiting: false,
        bearing: Some(Bearing {
            azimuth: 293,
            km: 7171,
        }),
    }
}

/// The watchdog has taken the permission to transmit.
fn runaway() -> QsoStatus {
    QsoStatus {
        callers: Vec::new(),
        watchdog_minutes: Some(0),
        watchdog_tripped: true,
        ..qso()
    }
}

fn site(enabled: bool, clients: usize) -> SiteStatus {
    SiteStatus {
        enabled,
        port: Some(8080),
        clients,
        sent: 3,
        unsent: 0,
        error: None,
    }
}

fn harness(station: Station) -> Harness<'static, Station> {
    Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        // Frames a sixtieth of a second apart, so two clicks can make a double click.
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, station: &mut Station| station.show(ui), station)
}

/// A window with no engine behind it: what it sends is kept, and `events` are what it was told.
fn window(lang: Lang, events: &[EngineEvent]) -> (Harness<'static, Station>, Sent) {
    let sent: Sent = Rc::default();
    let log = sent.clone();
    let mut station = Station::detached(move |c| log.borrow_mut().push(c), lang);
    station.apply(&EngineEvent::Started {
        version: "test".into(),
        settings: settings(),
        config_dir: "/home/op/.config/ft-station".into(),
    });
    for e in events {
        station.apply(e);
    }
    (harness(station), sent)
}

/// What the window sent since the last look, but the operator's activity: every key and click
/// sends that too, once a second at most.
fn taken(sent: &Sent) -> Vec<EngineCommand> {
    let mut commands = std::mem::take(&mut *sent.borrow_mut());
    commands.retain(|c| *c != EngineCommand::Activity);
    commands
}

#[test]
fn every_command_the_web_page_gives_the_window_gives_too() {
    let (mut h, sent) = window(
        Lang::En,
        &[
            EngineEvent::Qso(qso()),
            EngineEvent::Decode(decode(42, "CQ K1ABC FN42")),
            EngineEvent::Site(site(true, 1)),
        ],
    );
    h.run();
    let mut all = Vec::new();

    // The row of buttons under the two windows, and "Pounce" after them.
    for name in [
        "Monitor",
        "Stop",
        "Decode",
        "Enable Tx",
        "Halt Tx",
        "Tune",
        "Pounce",
    ] {
        // The button, not the menu "Decode", which comes before it.
        h.get_all_by_label(name).last().unwrap().click();
    }
    h.run();
    assert_eq!(
        taken(&sent),
        [
            EngineCommand::Monitor(true),
            EngineCommand::Monitor(false),
            EngineCommand::DecodeAgain,
            EngineCommand::EnableTx,
            EngineCommand::HaltTx,
            EngineCommand::Tune(true),
            EngineCommand::Pounce(true),
        ]
    );

    // "Log QSO", before "Stop": the window with the partner's QSO, and "OK".
    h.get_by_label("Log QSO").click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let logged = taken(&sent);
    let [EngineCommand::LogQso(e)] = &logged[..] else {
        panic!("{logged:?}");
    };
    assert!(e.end_ms >= e.start_ms, "{e:?}");
    assert_eq!(
        **e,
        QsoEntry {
            call: "K1ABC".into(),
            grid: Grid::parse("FN42"),
            mode: Mode::Ft8,
            start_ms: 1_797_452_550_000,
            end_ms: e.end_ms,
            freq_hz: 14_075_500,
            rst_sent: "-10".into(),
            rst_rcvd: String::new(),
            tx_power: String::new(),
            comment: String::new(),
            name: String::new(),
            keep_tx_power: false,
            keep_comment: false,
        }
    );
    all.extend(logged);
    // The queue of a pile-up on tab "1": "Next caller" works the first station waiting.
    h.get_by_label("Next caller").click();
    h.run();
    let next = taken(&sent);
    assert_eq!(next, [EngineCommand::Caller("DL2XYZ".into())]);
    all.extend(next);

    // "Erase": a click the right window, a double click both.
    h.get_by_label("Erase").click();
    h.run_steps(40);
    h.get_by_label("Erase").click();
    h.get_by_label("Erase").click();
    h.run();
    let erased = taken(&sent);
    assert_eq!(
        erased,
        [
            EngineCommand::Erase(1),
            EngineCommand::Erase(1),
            EngineCommand::Erase(2)
        ]
    );
    all.extend(erased);

    // A double click on a decode answers it. A pause first: right after the double click on
    // "Erase", egui would count two more clicks as a triple one.
    h.run_steps(30);
    let line = h.get_by_label_contains("CQ K1ABC FN42");
    line.click();
    line.click();
    h.run();
    let called = taken(&sent);
    assert_eq!(called, [EngineCommand::Call(42)]);
    all.extend(called);

    // Its menu: "Ignore station".
    h.run_steps(30);
    h.get_by_label_contains("CQ K1ABC FN42").click_secondary();
    h.run();
    h.get_by_label("Ignore station").click();
    h.run();
    let ignored = taken(&sent);
    assert_eq!(ignored, [EngineCommand::IgnoreDecode(42)]);
    all.extend(ignored);

    // The waterfall: a click Rx, Shift Tx; apart, or they are a double click.
    h.get_by_label("Waterfall").click();
    h.run_steps(30);
    h.get_by_label("Waterfall")
        .click_modifiers(Modifiers::SHIFT);
    h.run();
    let picked = taken(&sent);
    assert_eq!(
        picked,
        [
            EngineCommand::RxFrequency(2027),
            EngineCommand::TxFrequencyNow(2027)
        ],
        "the middle of the waterfall from 0 Hz, four bins a column"
    );
    all.extend(picked);
    // A double click decodes the last period again there.
    h.run_steps(30);
    h.get_by_label("Waterfall").click();
    h.get_by_label("Waterfall").click();
    h.run();
    let decoded = taken(&sent);
    assert_eq!(
        decoded,
        [
            EngineCommand::RxFrequency(2027),
            EngineCommand::RxFrequency(2027),
            EngineCommand::DecodeAgain
        ]
    );
    all.extend(decoded);

    // A control of "Wide Graph" under it.
    h.get_by_label("Flatten").click();
    h.run();
    let flat = taken(&sent);
    assert_eq!(
        flat,
        [EngineCommand::Waterfall(Waterfall {
            flatten: false,
            ..Waterfall::default()
        })]
    );
    all.extend(flat);

    // The band list.
    h.get_by_label("Band").click();
    h.run();
    h.get_by_label_contains("40m").click();
    h.run();

    // The checkboxes beside the frequencies.
    // "Auto Queue", beside "Auto CQ" and "Auto Call": it sends its mode.
    h.get_by_label("Auto Queue").click();
    h.run();
    let queue = sent.borrow_mut().pop();
    assert_eq!(
        queue,
        Some(EngineCommand::Automation(Automation::AutoQueue))
    );
    for name in ["Tx even/1st", "Hold Tx Freq", "Auto CQ", "Auto Call"] {
        h.get_by_label(name).click();
    }
    h.run();

    // "Tx", as typed: the next transmission takes it.
    h.get_by_label("Tx").set_value_accesskit(1800.0);
    h.run();

    // "Pwr".
    h.get_by_label("Pwr").set_value_accesskit(-12.5);
    h.run();

    // "DX Call", "DX Grid" and "Report", as typed.
    h.get_by_label("DX Call").set_text_value_accesskit("w9xyz");
    h.run();
    h.get_by_label("DX Grid").set_text_value_accesskit("EN37");
    h.run();
    h.get_by_label("Report").set_value_accesskit(-5.0);
    h.run();

    // Tab "1": a box written in, "Next", "Now" and "Generate Std Msgs".
    h.get_by_label("Tx5").set_text_value_accesskit("TNX 73 GL");
    h.run();
    h.get_by_label("Next Tx3").click();
    h.get_by_label("Tx 2").click();
    h.get_by_label("Generate Std Msgs").click();
    h.run();

    // Tab "UaHam".
    h.get_by_label("UaHam").click();
    h.run();
    h.get_by_label("Reset counters").click();
    h.run();

    // Tab "Call info".
    h.get_by_label("Call info").click();
    h.run();
    h.get_by_label("Callsign:")
        .set_text_value_accesskit("k1abc");
    h.run();
    h.get_by_label("Look up on QRZ.com").click();
    h.run();

    // The tab "Ignore".
    h.get_by_label("Ignore").click();
    h.run();
    for name in ["Auto ignore", "Add station", "Add to permaIgnore", "Clear"] {
        h.get_by_label(name).click();
    }
    h.run();
    h.get_by_label("Ignored stations")
        .set_text_value_accesskit("K1ABC\nw1aw");
    h.run();

    // The tab "Others": mode switching, its turns, and the priority of Auto Call.
    h.get_by_label("Others").click();
    h.run();
    h.get_by_label("Mode switching").click();
    h.run();
    let mut switching = settings();
    switching.mode_switch.enabled = true;
    h.state_mut().apply(&EngineEvent::Settings(switching));
    h.run();
    h.get_by_label("AutoCall #").set_value_accesskit(3.0);
    h.run();
    h.get_by_label("AutoCQ alternate even/odd").click();
    h.run();
    h.get_by_label("Treat 73's as CQ").click();
    h.run();
    h.get_by_label("Priority:").click();
    h.run();
    h.get_by_label("Distance").click();
    h.run();

    // The menu "Mode".
    h.get_by_label("Mode").click();
    h.run();
    h.get_by_label("FT4").click();
    h.run();

    // The menu "Save".
    for item in [
        "Save all",
        "Remove saved files after 30 days",
        "Split ALL.TXT monthly",
    ] {
        h.get_by_label("Save").click();
        h.run();
        h.get_by_label(item).click();
        h.run();
    }

    // File → Open recordings…
    h.get_by_label("File").click();
    h.run();
    h.get_by_label_contains("Open recordings").click();
    h.run();
    h.get_by_label("Folder or file:")
        .set_text_value_accesskit("/data/20m");
    h.get_by_label("At the pace of the air, waterfall and all")
        .click();
    h.run();
    h.get_by_label("Play").click();
    h.run();

    // File → Settings…, a field on each of three tabs.
    h.get_by_label("File").click();
    h.run();
    h.get_by_label_contains("Settings…").click();
    h.run();
    h.get_by_label("Tx watchdog:").set_value_accesskit(0.0);
    h.get_by_label("Tune watchdog:").set_value_accesskit(120.0);
    h.run();
    h.get_by_label("Audio").click();
    h.run();
    h.get_by_label("Location:")
        .set_text_value_accesskit("/data/save");
    h.run();
    h.get_by_label("Colors").click();
    h.run();
    h.get_by_label("Rescan ADIF Log").click();
    h.run();
    h.get_by_label("Callbook").click();
    h.run();
    h.get_by_label("Password:")
        .set_text_value_accesskit("secret");
    h.run();
    h.get_by_label("OK").click();
    h.run();

    let rest = taken(&sent);
    for c in [
        EngineCommand::Dial(7_074_000),
        EngineCommand::TxFirst(true),
        EngineCommand::Automation(Automation::AutoCq),
        EngineCommand::Automation(Automation::AutoCall),
        EngineCommand::TxFrequency(1800),
        EngineCommand::TxLevel(-12.5),
        EngineCommand::DxCall("w9xyz".into()),
        EngineCommand::DxGrid(Grid::parse("EN37")),
        EngineCommand::Report(-5),
        EngineCommand::Message {
            tx: Tx::Tx5,
            text: "TNX 73 GL".into(),
        },
        EngineCommand::Select(Tx::Tx3),
        EngineCommand::Now(Tx::Tx2),
        EngineCommand::GenerateMessages,
        EngineCommand::ResetCounters,
        EngineCommand::Lookup("K1ABC".into()),
        EngineCommand::IgnoreDxCall,
        EngineCommand::KeepIgnored,
        EngineCommand::ClearIgnored,
        EngineCommand::IgnoreList(vec!["K1ABC".into(), "w1aw".into()]),
        EngineCommand::Mode(Mode::Ft4),
        EngineCommand::Playback {
            files: vec![PathBuf::from("/data/20m")],
            realtime: true,
        },
        EngineCommand::ListDevices,
        EngineCommand::RescanLog,
        EngineCommand::QrzPassword("secret".into()),
    ] {
        assert!(rest.contains(&c), "{c:?} not in {rest:?}");
    }
    let held = rest.iter().find_map(|c| match c {
        EngineCommand::Settings(s) if s.hold_tx => Some(s),
        _ => None,
    });
    assert!(held.is_some(), "Hold Tx Freq: {rest:?}");
    let set = |c: &EngineCommand| match c {
        EngineCommand::Settings(s) => Some((**s).clone()),
        _ => None,
    };
    let sets: Vec<Settings> = rest.iter().filter_map(set).collect();
    let ignore_and_others = [
        ("Auto ignore", sets.iter().any(|s| !s.ignore.auto)),
        ("Mode switching", sets.iter().any(|s| s.mode_switch.enabled)),
        (
            "AutoCall #",
            sets.iter().any(|s| s.mode_switch.auto_call == 3),
        ),
        ("alternate", sets.iter().any(|s| s.mode_switch.alternate)),
        ("Treat 73's as CQ", sets.iter().any(|s| s.treat_73)),
        (
            "Priority",
            sets.iter().any(|s| s.priority == Priority::Farthest),
        ),
    ];
    for (name, given) in ignore_and_others {
        assert!(given, "{name}: {sets:?}");
    }
    let watchdogs = rest.iter().rev().find_map(|c| match c {
        EngineCommand::Settings(s) => Some((s.tx_watchdog, s.tune_watchdog)),
        _ => None,
    });
    assert_eq!(watchdogs, Some((0, 120)), "the watchdogs: {rest:?}");
    let saving = |c: &EngineCommand| match c {
        EngineCommand::Settings(s) => Some(s.save.clone()),
        _ => None,
    };
    let menu: Vec<_> = rest.iter().filter_map(saving).collect();
    assert!(
        menu.iter().any(|s| s.periods == SavePeriods::All),
        "{menu:?}"
    );
    assert!(menu.iter().any(|s| s.remove_after_30_days), "{menu:?}");
    assert!(
        menu.iter().any(|s| s.all_txt == AllTxt::Monthly),
        "{menu:?}"
    );
    let dir = rest.iter().rev().find_map(saving).and_then(|s| s.dir);
    assert_eq!(dir, Some(PathBuf::from("/data/save")));
    let saved = rest.last();
    assert!(
        matches!(saved, Some(EngineCommand::QrzPassword(_))),
        "the password after the settings it goes with: {rest:?}"
    );
    all.extend(rest);
    all.extend(radio_tab_driven());
    all.extend(hamlib_update_driven());
    all.extend(tx_macros_driven());
    all.extend(keep_tx5_driven());
    all.extend(delete_saved_driven());
    all.extend(call3_driven());
    all.extend(browse_driven());
    all.extend(automation_driven());
    all.extend([
        EngineCommand::Monitor(true),
        EngineCommand::DecodeAgain,
        EngineCommand::EnableTx,
        EngineCommand::HaltTx,
        EngineCommand::Tune(true),
        EngineCommand::Pounce(true),
        // "Test" of the settings' "Alerts" ([`audio_alerts_are_set_from_the_window`]).
        EngineCommand::TestAlert,
    ]);

    let given: BTreeSet<&str> = all.iter().map(kind).collect();
    let missing: Vec<&str> = FROM_THE_WINDOW
        .into_iter()
        .filter(|k| !given.contains(k))
        .collect();
    assert!(missing.is_empty(), "not given from the window: {missing:?}");
    assert!(!given.contains("shutdown"));
    assert!(!given.contains("notice"));
}

/// "Help" > "About": the program and its version, who made it, their blog and the license. Esc
/// closes it and halts nothing; so does "OK".
#[test]
fn about_says_who_made_the_program() {
    let (mut h, sent) = window(Lang::En, &[]);
    h.run();
    let callsigns = h.query_all_by_label("UR3PKI").count();
    for close in [Key::Escape, Key::Enter] {
        h.get_by_label("Help").click();
        h.run();
        h.get_by_label("About FT Station").click();
        h.run();
        h.get_by_label(&format!("FT Station {}", fts_engine::VERSION));
        assert_eq!(h.query_all_by_label("UR3PKI").count(), callsigns + 1);
        h.get_by_label("Software engineer");
        h.get_by_label("cyberdev.space");
        h.get_by_label("GPL-3.0");
        h.get_by_label_contains("You use it at your own risk");
        if close == Key::Escape {
            h.key_press(close);
        } else {
            h.get_by_label("OK").click();
        }
        h.run();
        assert!(h.query_by_label("Software engineer").is_none());
        assert_eq!(taken(&sent), []);
    }
    let (mut h, _) = window(Lang::Uk, &[]);
    h.run();
    h.get_by_label("Довідка").click();
    h.run();
    h.get_by_label("Про FT Station").click();
    h.run();
    h.get_by_label("Розробник програмного забезпечення");
}

#[test]
fn the_dial_takes_what_is_typed_and_esc_halts_tx() {
    let (mut h, sent) = window(Lang::En, &[EngineEvent::Qso(qso())]);
    h.run();
    let dial = h.get_by_label("MHz");
    assert_eq!(dial.value().as_deref(), Some("14.074000"));
    dial.click();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.get_by_label("MHz").type_text("21074");
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(taken(&sent), [EngineCommand::Dial(21_074_000)]);

    // A screen reader sets the field without focusing it.
    h.get_by_label("MHz").set_text_value_accesskit("7.0475");
    h.run();
    assert_eq!(taken(&sent), [EngineCommand::Dial(7_047_500)]);

    // Esc is Halt Tx.
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(taken(&sent), [EngineCommand::HaltTx]);
}

/// The boxes of tab "1" and "DX Call" take what is typed: Enter or a click elsewhere sets it,
/// and Esc leaves the box as it was.
#[test]
fn the_boxes_take_what_is_typed() {
    let (mut h, sent) = window(Lang::En, &[EngineEvent::Qso(qso())]);
    h.run();
    let select_all = |h: &mut Harness<'static, Station>, name| {
        h.get_by_label(name).click();
        h.run();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.run();
    };
    select_all(&mut h, "Tx3");
    h.get_by_label("Tx3").type_text("tnx for call");
    h.key_press(Key::Enter);
    h.run();
    let written = EngineCommand::Message {
        tx: Tx::Tx3,
        text: "tnx for call".into(),
    };
    assert_eq!(taken(&sent), [written]);

    // Esc: nothing is set, and Tx halts.
    select_all(&mut h, "DX Call");
    h.get_by_label("DX Call").type_text("W9XYZ");
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(taken(&sent), [EngineCommand::HaltTx]);
    let call = h.get_by_label("DX Call").value();
    assert_eq!(call.as_deref(), Some("K1ABC"));

    // Emptied, DX Call ends the QSO.
    select_all(&mut h, "DX Call");
    h.key_press(Key::Backspace);
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(taken(&sent), [EngineCommand::DxCall(String::new())]);
}

#[test]
fn what_the_engine_says_shows_in_the_window() {
    let mut quiet = settings();
    quiet.site.enabled = false;
    let (mut h, _) = window(
        Lang::En,
        &[
            EngineEvent::Settings(quiet),
            EngineEvent::Site(site(false, 0)),
            EngineEvent::Qso(qso()),
        ],
    );
    h.run();
    // The indicators "Filter:" and "UaHam:" are not there while what they show is off.
    assert!(h.query_by_label_contains("Filter:").is_none());
    assert!(h.query_by_label_contains("UaHam:").is_none());
    h.get_by_label("Not listening");
    h.get_by_label("FT8  20m");
    let value = |h: &Harness<'_, Station>, name| h.get_by_label(name).value();
    assert_eq!(value(&h, "DX Call").as_deref(), Some("K1ABC"));
    assert_eq!(value(&h, "DX Grid").as_deref(), Some("FN42"));
    assert_eq!(value(&h, "Tx3").as_deref(), Some("K1ABC UR3PKI R-10"));
    h.get_by_label("sent -10, rcvd —");
    h.get_by_label("WD:6m");

    let mut filtering = settings();
    filtering.filter.exclude = true;
    filtering.filter.excluded = vec!["UA".into(), "UA9".into()];
    let mut new_country = decode(1, "CQ JA1XYZ PM95");
    new_country.marks.entity = Some("JA".into());
    new_country.marks.country = Some("Japan".into());
    new_country.marks.new_entity = true;
    new_country.marks.new_square = true;
    new_country.marks.km = Some(8123.4);
    let mut to_me = decode(2, "UR3PKI K1ABC -12");
    to_me.to_me = true;
    to_me.rx_window = true;
    to_me.separator = Some("------ 1970-01-01 - 10:15:00 UTC - 20m - FT8 ------".into());
    let mut found_late = decode(3, "W9XYZ K1ABC RR73");
    found_late.wave = Wave::Background;
    found_late.apriori = Some(7);
    // Germany is not in Ohio: most likely nobody sent it.
    let mut nobody = decode(4, "CQ DL1ABC EN80");
    nobody.marks.doubt = Some(Doubt::Square);
    nobody.marks.held = true;
    let mut guessed = decode(5, "CQ ZS6ABC KG33");
    guessed.apriori = Some(1);
    guessed.marks.doubt = Some(Doubt::NoCountry);
    guessed.marks.held = true;
    // Heard with that square in a second period: a station away from home.
    let mut away = decode(6, "CQ A45XC JN61");
    away.marks.doubt = Some(Doubt::Square);
    for e in [
        EngineEvent::Settings(filtering),
        EngineEvent::Hidden(5),
        EngineEvent::Site(site(true, 1)),
        EngineEvent::Listening(Listening::SoundCard),
        EngineEvent::Decode(new_country),
        EngineEvent::Decode(to_me),
        EngineEvent::Decode(found_late),
        EngineEvent::Decode(nobody),
        EngineEvent::Decode(guessed),
        EngineEvent::Decode(away),
        EngineEvent::Transmit(Transmission {
            period: 8,
            time: "101515".into(),
            text: "K1ABC UR3PKI R-12".into(),
            freq: 1500,
            on: true,
            simulated: true,
            colours: Colours::default(),
        }),
    ] {
        h.state_mut().apply(&e);
    }
    h.run();
    h.get_by_label("Filter: excluding 2 (5 hidden)");
    h.get_by_label("UaHam: connected, 3 sent");
    h.get_by_label("Tx: K1ABC UR3PKI R-12 (a recording: nothing goes out)");
    h.get_by_label("Last Tx: K1ABC UR3PKI R-12");
    let line = h.get_by_label_contains("CQ JA1XYZ PM95");
    let text = line.accesskit_node().label().unwrap_or_default();
    assert!(
        text.contains("Japan") && text.contains("■") && text.contains("8123 km"),
        "{text}"
    );
    h.get_by_label_contains(" a7");
    // `?` after a message most likely nobody sent, alone or before the number, for as long as
    // the doubt holds.
    for (message, mark) in [
        ("CQ DL1ABC EN80", Some(" ?")),
        ("CQ ZS6ABC KG33", Some(" ? a1")),
        ("CQ A45XC JN61", None),
    ] {
        let line = h.get_by_label_contains(message);
        let text = line.accesskit_node().label().unwrap_or_default();
        match mark {
            Some(mark) => assert!(text.ends_with(mark), "{text:?}"),
            None => assert!(!text.contains('?'), "{text:?}"),
        }
    }
    assert_eq!(
        h.get_all_by_label_contains("UR3PKI K1ABC -12").count(),
        2,
        "a message to this station is in both windows"
    );
    let separator = "------ 1970-01-01 - 10:15:00 UTC - 20m - FT8 ------";
    assert_eq!(
        h.get_all_by_label(separator).count(),
        1,
        "the line between periods is in Band Activity only"
    );
    h.get_by_label_contains("Tx      1500 ~  K1ABC UR3PKI R-12");

    h.get_by_label("UaHam").click();
    h.run();
    h.get_by_label("Exclude (2)");
    h.get_by_label("Hunt (0)");
    h.get_by_label("connected on port 8080");

    // The ignore list in its tab, and "MS n/N" while mode switching runs.
    let mut switching = qso();
    switching.mode_switch = Some((3, 5));
    let ignored = vec!["K1ABC".to_string(), "W1AW".to_string()];
    h.state_mut().apply(&EngineEvent::Ignored(ignored));
    h.state_mut().apply(&EngineEvent::Qso(switching));
    h.get_by_label("Ignore").click();
    h.run();
    let list = h.get_by_label("Ignored stations").value();
    assert_eq!(list.as_deref(), Some("K1ABC\nW1AW"));
    h.get_by_label("MS 3/5");

    h.state_mut().apply(&EngineEvent::Transmit(Transmission {
        period: 8,
        time: "101515".into(),
        text: "K1ABC UR3PKI R-12".into(),
        freq: 1500,
        on: false,
        simulated: true,
        colours: Colours::default(),
    }));
    h.run();
    h.get_by_label("Receiving");

    // The watchdog took the permission: the alarm instead of "Receiving", and the system asked
    // for attention once.
    let asked = |h: &Harness<'_, Station>| {
        let output = &h.output().viewport_output;
        let mut commands = output.values().flat_map(|v| &v.commands);
        commands.any(|c| matches!(c, egui::ViewportCommand::RequestUserAttention(_)))
    };
    h.state_mut().apply(&EngineEvent::Qso(runaway()));
    h.step();
    assert!(asked(&h));
    h.step();
    assert!(!asked(&h), "once");
    h.run();
    h.get_by_label("Runaway Tx watchdog");
    h.get_by_label("WD:0m");
    assert!(h.query_by_label("Receiving").is_none());
    let mut off = qso();
    off.watchdog_minutes = None;
    h.state_mut().apply(&EngineEvent::Qso(off));
    h.run();
    h.get_by_label("Receiving");
    assert!(
        h.query_by_label_contains("WD:").is_none(),
        "no watchdog, no label"
    );
}

/// The Hound: "H" by the dial turns it on; while it is on, "Rx All Freqs" and the red "Hound"
/// are by the frequencies, "Tx even/1st", "Auto CQ" and "Auto Call" are off, "Hold Tx Freq"
/// holds, only Tx1 and Tx3 can be picked, and "HWD:Nm" counts the last minutes of calling the
/// Fox. The settings have it in "Special operating activity".
#[test]
fn a_hound_has_its_controls() {
    let (mut h, sent) = window(Lang::En, &[EngineEvent::Qso(qso())]);
    h.run();
    assert!(h.query_by_label("Rx All Freqs").is_none());
    assert!(h.query_by_label("Hound").is_none());
    h.get_by_label("H").click();
    h.run();
    let hound = |sent: &Sent| {
        taken(sent).into_iter().find_map(|c| match c {
            EngineCommand::Settings(s) => Some((s.hound, s.rx_all_freqs)),
            _ => None,
        })
    };
    assert_eq!(hound(&sent), Some((true, false)));
    let mut on = settings();
    on.hound = true;
    let mut calling = qso();
    calling.next = Tx::Tx1;
    calling.tx_enabled = true;
    calling.hound_minutes = Some(1);
    h.state_mut().apply(&EngineEvent::Settings(on));
    h.state_mut().apply(&EngineEvent::Qso(calling.clone()));
    h.run();
    h.get_by_label("Hound");
    h.get_by_label("HWD:1m");
    assert!(h.query_by_label("WD:6m").is_none());
    let disabled =
        |h: &Harness<'_, Station>, name: &str| h.get_by_label(name).accesskit_node().is_disabled();
    let toggled =
        |h: &Harness<'_, Station>, name: &str| h.get_by_label(name).accesskit_node().toggled();
    for name in [
        "Tx even/1st",
        "Hold Tx Freq",
        "Auto CQ",
        "Auto Call",
        "Next Tx2",
        "Tx 4",
        "Next Tx6",
    ] {
        assert!(disabled(&h, name), "{name}");
    }
    for name in ["Next Tx1", "Tx 3", "Rx All Freqs", "H"] {
        assert!(!disabled(&h, name), "{name}");
    }
    let on = Some(egui::accesskit::Toggled::True);
    assert_eq!(toggled(&h, "Hold Tx Freq"), on);
    h.get_by_label("Rx All Freqs").click();
    h.run();
    assert_eq!(hound(&sent), Some((true, true)));
    // "WD:1m" stands over "HWD:2m"; "HWD:0m" once the Hound watchdog took the permission.
    for (hwd, wd, shown) in [
        (2, 6, "HWD:2m"),
        (2, 1, "WD:1m"),
        (3, 6, "WD:6m"),
        (0, 6, "HWD:0m"),
    ] {
        calling.hound_minutes = Some(hwd);
        calling.watchdog_minutes = Some(wd);
        h.state_mut().apply(&EngineEvent::Qso(calling.clone()));
        h.run();
        h.get_by_label(shown);
    }

    h.key_press(Key::F2);
    h.run();
    h.get_by_label("Advanced").click();
    h.run();
    assert_eq!(toggled(&h, "Special operating activity"), on);
    h.get_by_label("Special operating activity").click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    assert_eq!(hound(&sent), Some((false, false)));
}

/// "Split Operation" on "Radio", disabled with no CAT; the "S" of split in the CAT state, and
/// what the transceiver refused.
#[test]
fn split_is_set_on_the_radio_tab() {
    let disabled =
        |h: &Harness<'_, Station>, name: &str| h.get_by_label(name).accesskit_node().is_disabled();
    let (mut h, _) = window(Lang::En, &[]);
    h.run();
    h.key_press(Key::F2);
    h.run();
    h.get_by_label("Radio").click();
    h.run();
    for name in ["Rig", "Fake It"] {
        assert!(disabled(&h, name), "{name} with no CAT");
    }
    // Split's "None" and Handshake's, not "Rig:"'s.
    let nones: Vec<_> = h
        .get_all_by_label("None")
        .filter(|n| n.accesskit_node().role() == Role::RadioButton)
        .collect();
    assert_eq!(nones.len(), 2);
    assert!(nones.iter().all(|n| n.accesskit_node().is_disabled()));

    let mut cat = settings();
    cat.rig.kind = RigKind::Rigctld;
    let (mut h, sent) = window(Lang::En, &[EngineEvent::Settings(cat)]);
    h.run();
    h.key_press(Key::F2);
    h.run();
    h.get_by_label("Radio").click();
    h.run();
    assert!(!disabled(&h, "Rig"));
    h.get_by_label("Fake It").click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let split = taken(&sent).into_iter().find_map(|c| match c {
        EngineCommand::Settings(s) => Some(s.rig.split),
        _ => None,
    });
    assert_eq!(split, Some(Split::FakeIt));

    let mut status = RigStatus {
        connected: true,
        dial_hz: 14_074_000,
        split: true,
        ..RigStatus::default()
    };
    h.state_mut().apply(&EngineEvent::Rig(status.clone()));
    h.run();
    h.get_by_label("Rig: 14.074000 MHz  S");
    status.error = Some("rigctld: I 14074500: RPRT -11".into());
    status.split = false;
    h.state_mut().apply(&EngineEvent::Rig(status));
    h.run();
    h.get_by_label("Rig: 14.074000 MHz: rigctld: I 14074500: RPRT -11");
}

/// The transceiver's meters under the reports: a panel for each it reads, none for the others,
/// with the readings while it transmits.
#[test]
fn the_meters_the_transceiver_reads_have_panels() {
    let (mut h, _) = window(Lang::En, &[]);
    h.run();
    assert!(h.query_by_label_contains("SWR").is_none());
    let meter = |kind, value| Meter { kind, value };
    let mut status = RigStatus {
        connected: true,
        dial_hz: 14_074_000,
        meters: vec![meter(MeterKind::Power, None), meter(MeterKind::Swr, None)],
        ..RigStatus::default()
    };
    h.state_mut().apply(&EngineEvent::Rig(status.clone()));
    h.run();
    h.get_by_label("PWR —");
    h.get_by_label("SWR —");
    assert!(h.query_by_label_contains("ALC").is_none(), "not read");
    status.ptt = true;
    status.meters = vec![
        meter(MeterKind::Power, Some(0.42)),
        meter(MeterKind::Swr, Some(1.6)),
    ];
    h.state_mut().apply(&EngineEvent::Rig(status.clone()));
    h.run();
    h.get_by_label("PWR 42%");
    h.get_by_label("SWR 1.60");
    // An SWR under 1 is no reading.
    status.meters[1].value = Some(0.0);
    h.state_mut().apply(&EngineEvent::Rig(status.clone()));
    h.run();
    h.get_by_label("SWR —");
    status.meters.clear();
    h.state_mut().apply(&EngineEvent::Rig(status));
    h.run();
    assert!(h.query_by_label_contains("PWR").is_none());
}

/// "Rig Data" on "Radio": disabled with no CAT and with OmniRig's rigs; "Halt Tx when SWR > 2.5"
/// once the meters are read. The poll interval goes down to tenths of a second.
#[test]
fn rig_data_is_set_on_the_radio_tab() {
    let disabled =
        |h: &Harness<'_, Station>, name: &str| h.get_by_label(name).accesskit_node().is_disabled();
    let open = |s: Settings| {
        let (mut h, sent) = window(Lang::En, &[EngineEvent::Settings(s)]);
        h.run();
        h.key_press(Key::F2);
        h.run();
        h.get_by_label("Radio").click();
        h.run();
        (h, sent)
    };
    let (h, _) = open(settings());
    assert!(disabled(&h, "Read and display PWR and SWR"), "no CAT");
    let mut cat = settings();
    cat.rig.kind = RigKind::Rigctld;
    cat.rig.poll_ms = 300;
    let (mut h, sent) = open(cat);
    assert_eq!(
        h.get_by_label("Poll Interval:").value().as_deref(),
        Some("0.3 s")
    );
    assert!(disabled(&h, "Halt Tx when SWR > 2.5"));
    h.get_by_label("Read and display PWR and SWR").click();
    h.run();
    h.get_by_label("Halt Tx when SWR > 2.5").click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let rig = taken(&sent).into_iter().find_map(|c| match c {
        EngineCommand::Settings(s) => Some(s.rig),
        _ => None,
    });
    let rig = rig.expect("the settings");
    assert!(rig.meters && rig.halt_swr);
    assert_eq!(rig.poll_ms, 300);
}

/// Hamlib's transceivers as the engine lists them.
fn rigs() -> Rigs {
    let model = |model, name: &str, port, mic_data| RigModel {
        model,
        name: name.into(),
        port,
        cat_ptt: true,
        mic_data,
    };
    Rigs {
        hamlib: "Hamlib 4.6.5 2025-11-08".into(),
        hamlib_error: None,
        library: "libhamlib.so.4".into(),
        models: vec![
            model(4, "FLRig FLRig", CatPort::Network, false),
            model(3073, "Icom IC-7300", CatPort::Serial, true),
            model(2028, "Kenwood TS-480", CatPort::Serial, false),
        ],
        serial_ports: vec!["/dev/ttyUSB0".into(), "/dev/ttyUSB1".into()],
        omnirig: false,
        update: None,
    }
}

/// "Update Hamlib", where the engine offers it, driven: "Update Hamlib" while no update
/// is in use, nothing while one is downloading, then "Backed up:" and "Revert Update", and what
/// the next start will do. Where it is not offered, the group is not there.
fn hamlib_update_driven() -> Vec<EngineCommand> {
    let disabled =
        |h: &Harness<'_, Station>, name: &str| h.get_by_label(name).accesskit_node().is_disabled();
    let offered = HamlibUpdate {
        version: "4.7.2".into(),
        ..HamlibUpdate::default()
    };
    let rigs = |update: Option<HamlibUpdate>| EngineEvent::Rigs(Rigs { update, ..rigs() });
    let (mut h, sent) = window(Lang::En, &[rigs(None)]);
    h.run();
    h.key_press(Key::F2);
    h.run();
    h.get_by_label("Radio").click();
    h.run();
    h.get_by_label("In use:");
    assert!(h.query_by_label("Update Hamlib").is_none(), "not offered");

    h.state_mut().apply(&rigs(Some(offered.clone())));
    h.run();
    assert!(disabled(&h, "Revert Update"), "no update to revert");
    assert!(h.query_by_label("Backed up:").is_none());
    let opened = taken(&sent);
    // At the foot of the tab, under what the window shows of it.
    h.get_by_label("Update Hamlib").scroll_to_me();
    h.run();
    h.get_by_label("Update Hamlib").click();
    h.run();
    let mut given = taken(&sent);
    assert_eq!(given, [EngineCommand::UpdateHamlib], "after {opened:?}");

    let downloading = HamlibUpdate {
        downloading: true,
        ..offered.clone()
    };
    h.state_mut().apply(&rigs(Some(downloading)));
    h.run();
    h.get_by_label("Downloading…");
    assert!(disabled(&h, "Update Hamlib") && disabled(&h, "Revert Update"));

    let installed = HamlibUpdate {
        backed_up: Some(String::new()),
        restart: true,
        ..offered
    };
    h.state_mut().apply(&rigs(Some(installed.clone())));
    h.run();
    h.get_by_label("Backed up:");
    h.get_by_label("none");
    h.get_by_label("Used from the program's next start.");
    assert!(disabled(&h, "Update Hamlib"), "not over the update in use");
    h.get_by_label("Revert Update").click();
    h.run();
    let reverted = taken(&sent);
    assert_eq!(reverted, [EngineCommand::RevertHamlibUpdate]);
    given.extend(reverted);

    let failed = HamlibUpdate {
        backed_up: Some("Hamlib 4.6.5 2025-09-05".into()),
        error: Some("no answer".into()),
        ..installed
    };
    h.state_mut().apply(&rigs(Some(failed)));
    h.run();
    h.get_by_label("Hamlib 4.6.5 2025-09-05");
    h.get_by_label("no answer");
    assert!(
        h.query_by_label("Used from the program's next start.")
            .is_none()
    );
    given
}

/// The settings' "Radio" tab, driven, and what the window sent: a transceiver of Hamlib's list,
/// its serial port and baud rate, CAT PTT; "Test CAT", green once the transceiver answers; "Test
/// PTT" once it does, on and off; "Cancel", which ends the test.
fn radio_tab_driven() -> Vec<EngineCommand> {
    let disabled =
        |h: &Harness<'_, Station>, name: &str| h.get_by_label(name).accesskit_node().is_disabled();
    let (mut h, sent) = window(Lang::En, &[EngineEvent::Rigs(rigs())]);
    h.run();
    h.key_press(Key::F2);
    h.run();
    h.get_by_label("Radio").click();
    h.run();
    h.get_by_label("Rig:").click();
    h.run();
    // Hamlib's by name, "Hamlib NET rigctl" among them.
    for name in ["FLRig FLRig", "Hamlib NET rigctl", "Icom IC-7300"] {
        h.get_by_label(name);
    }
    h.get_by_label("Kenwood TS-480").click();
    h.run();
    // Picked from the serial ports there are: the first list is CAT's, the second PTT's.
    let lists = h.get_all_by_label("Serial ports").count();
    assert_eq!(lists, 2);
    h.get_all_by_label("Serial ports").next().unwrap().click();
    h.run();
    h.get_by_label("/dev/ttyUSB0").click();
    h.run();
    h.get_by_label("Baud Rate:").click();
    h.run();
    h.get_by_label("115200").click();
    h.run();
    h.get_by_label("CAT").click();
    h.run();
    // No data input to choose on a TS-480.
    assert!(disabled(&h, "Rear/Data"));
    assert!(disabled(&h, "Test PTT"), "not before CAT answers");
    h.get_by_label("Test CAT").click();
    h.run();
    let tested = taken(&sent);
    let rig = tested.iter().find_map(|c| match c {
        EngineCommand::TestCat(Some(r)) => Some(r.clone()),
        _ => None,
    });
    let rig = rig.expect("Test CAT");
    // Red, with what went wrong, until the transceiver answers.
    let refused = RigStatus {
        error: Some("Hamlib: IO error".into()),
        ..RigStatus::default()
    };
    h.state_mut().apply(&EngineEvent::Rig(refused));
    h.run();
    h.get_by_label("Hamlib: IO error");
    assert_eq!(
        (rig.kind, rig.model, rig.model_name.as_str()),
        (RigKind::Hamlib, 2028, "Kenwood TS-480")
    );
    assert_eq!(rig.serial_port, "/dev/ttyUSB0");
    assert_eq!((rig.serial.baud, rig.ptt), (115_200, PttMethod::Cat));
    let mut status = RigStatus {
        connected: true,
        dial_hz: 14_074_000,
        ..RigStatus::default()
    };
    h.state_mut().apply(&EngineEvent::Rig(status.clone()));
    h.run();
    h.get_by_label("Test PTT").click();
    h.run();
    status.ptt = true;
    h.state_mut().apply(&EngineEvent::Rig(status));
    h.run();
    h.get_by_label("Test PTT").click();
    h.run();
    h.get_by_label("Cancel").click();
    h.run();
    let rest = taken(&sent);
    assert_eq!(
        rest,
        [
            EngineCommand::TestPtt(true),
            EngineCommand::TestPtt(false),
            EngineCommand::TestCat(None)
        ]
    );
    let mut all = tested;
    all.extend(rest);
    all
}

#[test]
fn the_radio_tab_lists_hamlib_and_tests_cat_and_ptt() {
    let sent = radio_tab_driven();
    assert!(sent.contains(&EngineCommand::ListRigs), "{sent:?}");
}

/// "OmniRig Rig 1" and "OmniRig Rig 2" where the engine has OmniRig: no CAT port to give, CAT
/// PTT, no audio input to choose; not listed where it has none.
#[test]
fn omnirig_rigs_are_listed_where_the_engine_has_them() {
    let open = |omnirig: bool| {
        let rigs = Rigs { omnirig, ..rigs() };
        let (mut h, sent) = window(Lang::En, &[EngineEvent::Rigs(rigs)]);
        h.run();
        h.key_press(Key::F2);
        h.run();
        h.get_by_label("Radio").click();
        h.run();
        h.get_by_label("Rig:").click();
        h.run();
        (h, sent)
    };
    let (h, _) = open(false);
    h.get_by_label("Kenwood TS-480");
    assert!(h.query_by_label("OmniRig Rig 1").is_none());
    let (mut h, sent) = open(true);
    h.get_by_label("OmniRig Rig 1");
    h.get_by_label("OmniRig Rig 2").click();
    h.run();
    let disabled =
        |h: &Harness<'_, Station>, name: &str| h.get_by_label(name).accesskit_node().is_disabled();
    assert!(disabled(&h, "Serial Port:") && disabled(&h, "Baud Rate:"));
    h.get_by_label("CAT").click();
    h.run();
    assert!(disabled(&h, "Rear/Data"));
    h.get_by_label("Test CAT").click();
    h.run();
    let rig = taken(&sent).into_iter().find_map(|c| match c {
        EngineCommand::TestCat(Some(r)) => Some(r),
        _ => None,
    });
    let rig = rig.expect("Test CAT");
    assert_eq!((rig.kind, rig.ptt), (RigKind::OmniRig2, PttMethod::Cat));
}

/// The "Colors" tab: its list in its order and colours, checked with a click, coloured and reset
/// from its menu, ordered by dragging; the buttons and boxes under it, in English and in
/// Ukrainian. "Rescan ADIF Log" goes at once, the rest with "OK".
#[test]
fn the_colors_tab_sets_the_highlighting() {
    use fts_engine::highlight::{self, Kind};
    let on = Some(egui::accesskit::Toggled::True);
    let off = Some(egui::accesskit::Toggled::False);
    let toggled =
        |h: &Harness<'_, Station>, name: &str| h.get_by_label(name).accesskit_node().toggled();
    let top = |h: &Harness<'_, Station>, name: &str| h.get_by_label(name).rect().top();
    let (mut h, sent) = window(Lang::En, &[]);
    h.run();
    h.key_press(Key::F2);
    h.run();
    h.get_by_label("Colors").click();
    h.run();
    // Default 1: no foreground of its own anywhere, in its order.
    let order = [
        "My Call in message [f/g unset]",
        "New Continent [f/g unset]",
        "New DXCC on Band [f/g unset]",
        "CQ in message [f/g unset]",
        "Transmitted message [f/g unset]",
    ];
    for pair in order.windows(2) {
        assert!(top(&h, pair[0]) < top(&h, pair[1]), "{pair:?}");
    }
    assert_eq!(toggled(&h, "New Grid [f/g unset]"), off);
    h.get_by_label("New Grid [f/g unset]").click();
    h.run();
    assert_eq!(toggled(&h, "New Grid [f/g unset]"), on);
    // The menu of an item.
    h.get_by_label("CQ in message [f/g unset]")
        .click_secondary();
    h.run();
    h.get_by_label("Unset background color").click();
    h.run();
    h.get_by_label("CQ in message [f/g unset b/g unset]");
    h.get_by_label("New DXCC [f/g unset]").click();
    h.run();
    assert_eq!(toggled(&h, "New DXCC [f/g unset]"), off);
    h.get_by_label("New DXCC [f/g unset]").click_secondary();
    h.run();
    h.get_by_label("Reset this item to defaults").click();
    h.run();
    assert_eq!(toggled(&h, "New DXCC [f/g unset]"), on);
    // "Transmitted message" dragged above "My Call in message": first in priority.
    let from = h
        .get_by_label("Transmitted message [f/g unset]")
        .rect()
        .center();
    let to = h.get_by_label("My Call in message [f/g unset]").rect();
    // Steps, not runs: the list's tip keeps the frames coming while the pointer is over it.
    h.drag_at(from);
    h.run_steps(2);
    for y in [from.y - 20.0, to.center().y, to.top() + 3.0] {
        h.hover_at(egui::pos2(from.x, y));
        h.run_steps(2);
    }
    h.drop_at(egui::pos2(from.x, to.top() + 3.0));
    h.run_steps(2);
    assert!(top(&h, "Transmitted message [f/g unset]") < top(&h, "My Call in message [f/g unset]"));
    h.get_by_label("Highlight by Mode").click();
    h.run();
    // "Highlight orange:": its list, written once it is checked.
    h.get(by().label("Highlight orange:").role(Role::CheckBox))
        .click();
    h.run();
    h.get(by().label("Highlight orange:").role(Role::TextInput))
        .focus();
    h.run();
    h.get(by().label("Highlight orange:").role(Role::TextInput))
        .type_text("K1ABC,SP;");
    h.run();
    h.get_by_label("Rescan ADIF Log").click();
    h.run();
    let now = taken(&sent);
    assert!(now.contains(&EngineCommand::RescanLog), "at once: {now:?}");
    let settings = |c: &EngineCommand| matches!(c, EngineCommand::Settings(_));
    assert!(!now.iter().any(settings), "the rest waits for OK");
    h.get_by_label("OK").click();
    h.run();
    let saved = taken(&sent).into_iter().find_map(|c| match c {
        EngineCommand::Settings(s) => Some(s.highlighting),
        _ => None,
    });
    let saved = saved.expect("OK sends the settings");
    let kinds: Vec<Kind> = saved.items.iter().map(|i| i.kind).collect();
    assert_eq!(&kinds[..2], [Kind::Tx, Kind::MyCall]);
    let item = |kind| *saved.items.iter().find(|i| i.kind == kind).unwrap();
    assert!(item(Kind::Grid).enabled && item(Kind::Dxcc).enabled);
    assert_eq!(item(Kind::Cq).background, None);
    assert!(saved.by_mode && saved.also_73 && !saved.wae && !saved.only_fields);
    assert!(saved.orange && !saved.blue);
    assert_eq!(saved.orange_list, "K1ABC,SP;");

    // Default 2, and the tab in Ukrainian.
    let (mut h, sent) = window(Lang::Uk, &[]);
    h.run();
    h.key_press(Key::F2);
    h.run();
    h.get_by_label("Кольори").click();
    h.run();
    for name in [
        "Нова країна [колір тексту не задано]",
        "Типове виділення 1",
        "Перечитати журнал ADIF",
        "Виділяти за режимом",
        "Лише потрібні поля локатора",
        "Враховувати додаткові суб'єкти WAE",
        "Виділяти також повідомлення з 73 або RR73",
    ] {
        h.get_by_label(name);
    }
    h.get_by_label("Типове виділення 2").click();
    h.run();
    h.get_by_label("Нова країна");
    h.get_by_label("Гаразд").click();
    h.run();
    let saved = taken(&sent).into_iter().find_map(|c| match c {
        EngineCommand::Settings(s) => Some(s.highlighting.items),
        _ => None,
    });
    assert_eq!(saved, Some(highlight::default_2()));
}

/// "Tx Macros": a tab of settings after "Audio" with "Add", "Delete" and the list; beside Tx5
/// the list drops down, and Enter in Tx5 adds what is in it.
#[test]
fn tx_macros_are_kept_in_the_settings_and_offered_by_tx5() {
    tx_macros_driven();
}

/// [`tx_macros_are_kept_in_the_settings_and_offered_by_tx5`], and what the window sent.
fn tx_macros_driven() -> Vec<EngineCommand> {
    let mut all = Vec::new();
    let (mut h, sent) = window(Lang::En, &[EngineEvent::Qso(qso())]);
    h.run();
    // Beside Tx5: a macro picked goes into it.
    h.get_by_label("Tx5 macros").click();
    h.run();
    h.get_by_label("TNX 73 GL").click();
    h.run();
    let mut tx5 = |sent: &Sent| {
        let given = taken(sent);
        all.extend(given.clone());
        given
            .into_iter()
            .filter(|c| {
                matches!(
                    c,
                    EngineCommand::Message { .. } | EngineCommand::AddMacro(_)
                )
            })
            .collect::<Vec<_>>()
    };
    let message = |text: &str| EngineCommand::Message {
        tx: Tx::Tx5,
        text: text.into(),
    };
    assert_eq!(tx5(&sent), [message("TNX 73 GL")]);
    // Enter in Tx5 adds what is in it.
    h.get_by_label("Tx5").click();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_label("Tx5").type_text("GL ES 73");
    h.run();
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(
        tx5(&sent),
        [
            EngineCommand::AddMacro("GL ES 73".into()),
            message("GL ES 73")
        ]
    );

    // The tab: one added, the one there deleted.
    h.key_press(Key::F2);
    h.run();
    h.get_by_label("Tx Macros").click();
    h.run();
    h.get_by_label("New macro").click();
    h.run();
    h.get_by_label("New macro").type_text("cq dx");
    h.run();
    // The last "Add": the settings' window stands over DX Grid's.
    h.get_all_by_label("Add").last().unwrap().click();
    h.run();
    h.get_by_label("New macro").click();
    h.run();
    h.get_by_label("New macro").type_text("qrz?");
    h.run();
    h.get_all_by_label("Add").last().unwrap().click();
    h.run();
    assert!(h.get_by_label("Delete").accesskit_node().is_disabled());
    // "QRZ?" dragged above "TNX 73 GL".
    let from = h.get_by_label("QRZ?").rect().center();
    let to = h.get_all_by_label("TNX 73 GL").last().unwrap().rect();
    h.drag_at(from);
    h.run_steps(2);
    for y in [from.y - 10.0, to.center().y, to.top() + 2.0] {
        h.hover_at(egui::pos2(from.x, y));
        h.run_steps(2);
    }
    h.drop_at(egui::pos2(from.x, to.top() + 2.0));
    h.run_steps(2);
    h.get_all_by_label("TNX 73 GL").last().unwrap().click();
    h.run();
    h.get_by_label("Delete").click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let given = taken(&sent);
    let saved = given.iter().find_map(|c| match c {
        EngineCommand::Settings(s) => Some(s.macros.clone()),
        _ => None,
    });
    let saved = saved.unwrap();
    assert_eq!(saved, ["QRZ?", "CQ DX"]);
    all.extend(given);
    all
}

/// "Az: … km" under DX Grid.
#[test]
fn the_way_to_the_partner_stands_under_dx_grid() {
    let (mut h, _) = window(Lang::Uk, &[EngineEvent::Qso(qso())]);
    h.run();
    h.get_by_label("Az: 293   7171 km");
}

/// The double-clicks on tab "1": on Tx1 it is skipped or not, on Tx4 RR73 or RRR, both
/// settings of the engine; on Tx5 the standard 73 comes back. Tx1 skipped is greyed.
#[test]
fn double_clicks_on_tx1_tx4_and_tx5() {
    let (mut h, sent) = window(Lang::En, &[EngineEvent::Qso(qso())]);
    h.run();
    let double = |h: &mut Harness<'static, Station>, name: &str| {
        h.run_steps(30);
        let button = h.get_by_label(name);
        button.click();
        button.click();
        h.run();
    };
    let changed = |sent: &Sent| {
        taken(sent).into_iter().find_map(|c| match c {
            EngineCommand::Settings(s) => Some((s.skip_tx1, s.rr73)),
            EngineCommand::Message { tx, text } => {
                assert_eq!((tx, text.as_str()), (Tx::Tx5, ""));
                Some((false, false))
            }
            _ => None,
        })
    };
    double(&mut h, "Tx 1");
    assert_eq!(changed(&sent), Some((true, true)));
    double(&mut h, "Tx 4");
    assert_eq!(changed(&sent), Some((false, false)));
    double(&mut h, "Tx 5");
    assert_eq!(changed(&sent), Some((false, false)), "Tx5 back to 73");

    assert!(!h.get_by_label("Tx1").accesskit_node().is_disabled());
    let mut skipped = qso();
    skipped.tx1_skipped = Some(true);
    h.state_mut().apply(&EngineEvent::Qso(skipped));
    h.run();
    assert!(h.get_by_label("Tx1").accesskit_node().is_disabled());
    // Where Tx1 cannot be skipped, a double-click on it does nothing.
    let mut not_allowed = qso();
    not_allowed.tx1_skipped = None;
    h.state_mut().apply(&EngineEvent::Qso(not_allowed));
    double(&mut h, "Tx 1");
    assert_eq!(changed(&sent), None);
    assert!(!h.get_by_label("Tx1").accesskit_node().is_disabled());
}

/// "Auto" by "Tx", "Mode Now" while mode switching is on, and the right-click on "Mode
/// switching" for "Smart Mode Switching".
#[test]
fn auto_mode_now_and_smart_mode_switching() {
    automation_driven();
}

fn automation_driven() -> Vec<EngineCommand> {
    let (mut h, sent) = window(Lang::En, &[]);
    h.run();
    assert!(
        h.query_by_label("Mode Now").is_none(),
        "with mode switching off"
    );
    let mut s = settings();
    s.mode_switch.enabled = true;
    s.automation = Automation::AutoCq;
    h.state_mut().apply(&EngineEvent::Settings(s.clone()));
    h.run();
    h.get_by_label("Auto").click();
    h.run();
    // What it chose is said in the status bar, whether it moved or stayed.
    let choice = |to| {
        EngineEvent::FreeChoice(FreeChoice {
            cause: FreeCause::Auto,
            by: FreeBy::Waterfall,
            from: 1500,
            to,
            range: (200, 3000),
        })
    };
    h.state_mut().apply(&choice(Some(1230)));
    h.run();
    h.get_by_label(
        "Auto: Tx from 1500 to 1230 Hz, the quietest place in the waterfall of your half-minute",
    );
    h.state_mut().apply(&choice(Some(1500)));
    h.run();
    h.get_by_label(
        "Auto: Tx stays on 1500 Hz, nowhere in the waterfall of your half-minute is notably quieter",
    );
    h.state_mut().apply(&choice(None));
    h.run();
    h.get_by_label("Auto: no free Tx frequency between 200 and 3000 Hz");
    // A right-click keeps it chosen: "Keep Tx on a quiet frequency".
    h.get_by_label("Auto").click_secondary();
    h.run();
    let first = taken(&sent);
    assert_eq!(first[0], EngineCommand::FreeFrequency);
    let follow = first[1..]
        .iter()
        .any(|c| matches!(c, EngineCommand::Settings(s) if s.free_freq.follow));
    assert!(follow, "{first:?}");
    h.get_by_label("Mode Now").click();
    h.run();
    h.get_by_label("Others").click();
    h.run();
    h.get_by_label("Mode switching").click_secondary();
    h.run();
    let all = taken(&sent);
    assert_eq!(all[..1], [EngineCommand::ModeNow]);
    let smart = all[1..].iter().any(
        |c| matches!(c, EngineCommand::Settings(s) if s.mode_switch.smart && s.mode_switch.enabled),
    );
    assert!(smart, "{all:?}");
    s.mode_switch.smart = true;
    h.state_mut().apply(&EngineEvent::Settings(s));
    h.run();
    h.get_by_label("Smart Mode Switching");
    // The settings' tab "Automation": where "Auto" looks, and whether Auto CQ's turn starts there.
    h.key_press(Key::F2);
    h.run();
    h.get_by_label("Automation").click();
    h.run();
    h.get_by_label("Find free freq after auto band/mode change")
        .click();
    h.get_by_label("Narrow (500-2000)").click();
    h.get_by_label("Keep Tx on a quiet frequency").click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let mut all: Vec<_> = first.into_iter().chain(all).collect();
    let saved = taken(&sent);
    let free = saved.iter().find_map(|c| match c {
        EngineCommand::Settings(s) => Some(s.free_freq),
        _ => None,
    });
    assert_eq!(
        free,
        Some(FreeFreq {
            after_switch: true,
            wide: false,
            follow: true,
        })
    );
    all.extend(saved);
    all
}

/// Who hears this station, the last half hour (the program's own tab "Heard by").
fn heard_by() -> HeardBy {
    let line =
        |call: &str, country: &str, flag: &str, grid: &str, km: u32, snr: i32| HeardStation {
            call: call.into(),
            grid: grid.into(),
            country: Some(country.into()),
            flag: Some(flag.into()),
            km: Some(km),
            snr: Some(snr),
            band: "20m".into(),
            tx_hz: Some(1883),
            time_s: 1_797_772_140,
            reports: 2,
            via: HeardVia::PskReporter,
        };
    let mut air = line("K1ABC", "U.S.A.", "us", "FN42", 7_280, -17);
    air.via = HeardVia::Air;
    air.reports = 1;
    HeardBy {
        stations: vec![
            air,
            line("DL1XYZ", "Germany", "de", "JO62qm", 883, -12),
            line("EA8XYZ", "Canary Is.", "ic", "IL27HX", 4_320, -21),
        ],
        countries: 3,
        farthest: Some(("K1ABC".into(), 7_280)),
        balance: Some(Balance {
            db: -9,
            stations: 6,
            weak: true,
        }),
        asked_s: Some(1_797_772_200),
        error: None,
    }
}

/// The tab "Heard by": who heard this station, with how far and how well, and how they hear it
/// against how it hears them; its box asks PSK Reporter, in the engine's settings, and so does
/// the box of the settings' "Reporting".
#[test]
fn the_heard_by_tab_shows_who_hears_this_station() {
    let (mut h, sent) = window(Lang::En, &[EngineEvent::HeardBy(heard_by())]);
    h.run();
    h.get(by().label("Heard by").role(Role::Button)).click();
    h.run();
    for name in [
        "K1ABC",
        "DL1XYZ",
        "Germany",
        "JO62qm",
        "883",
        "-12",
        "on the air",
        "Stations: 3, countries: 3 in the last 30 minutes; the farthest K1ABC, 7280 km",
        "They hear you 9 dB worse than you hear them (median; stations: 6). If your power is like theirs, check the audio level and ALC, the antenna and SWR.",
        "asked at 13:10 UTC",
    ] {
        h.get_by_label(name);
    }
    assert_eq!(h.get_all_by_label("PSK Reporter ×2").count(), 2);
    h.get_by_label("Ask PSK Reporter").click();
    h.run();
    let set: Vec<bool> = taken(&sent)
        .into_iter()
        .filter_map(|c| match c {
            EngineCommand::Settings(s) => Some(s.psk_reporter.heard_by),
            _ => None,
        })
        .collect();
    assert_eq!(set, [true]);

    let (mut h, _) = window(Lang::Uk, &[EngineEvent::HeardBy(HeardBy::default())]);
    h.run();
    h.get(by().label("Мене чують").role(Role::Button)).click();
    h.run();
    h.get_by_label("Питати PSK Reporter");
    h.get_by_label(
        "За останні пів години нікого. Тут з'являються станції, що відповідають вам в ефірі, а з прапорцем — ще й звіти PSK Reporter про вас.",
    );

    let even = HeardBy {
        balance: Some(Balance {
            db: 3,
            stations: 7,
            weak: false,
        }),
        ..heard_by()
    };
    let (mut h, _) = window(Lang::Uk, &[EngineEvent::HeardBy(even)]);
    h.run();
    h.get(by().label("Мене чують").role(Role::Button)).click();
    h.run();
    h.get_by_label("Вас чують на +03 дБ відносно того, як ви чуєте їх (медіана; станцій: 7)");
}

/// The settings tab "Alerts": its toggle, its boxes, "Test" at once; the main window's tab
/// "Alerts": its boxes, "Custom Alerts" and its log.
#[test]
fn audio_alerts_are_set_from_the_window() {
    let log = EngineEvent::AlertLog(vec![
        "[20m] 2026-12-20 10:00:00".into(),
        "DL1ABC      Germany".into(),
    ]);
    let (mut h, sent) = window(Lang::En, &[log]);
    h.run();
    let last = |sent: &Sent| {
        let mut settings = taken(sent).into_iter().filter_map(|c| match c {
            EngineCommand::Settings(s) => Some(*s),
            _ => None,
        });
        settings.next_back().expect("settings sent")
    };
    h.get(by().label("Alerts").role(Role::Button)).click();
    h.run();
    let field = h.get(by().label("Alerts log").role(Role::MultilineTextInput));
    let text = field.accesskit_node().value().unwrap_or_default();
    assert!(text.contains("DL1ABC      Germany"), "{text:?}");
    h.get_all_by_label("DXCC").next().unwrap().click();
    h.run();
    assert!(last(&sent).alerts.new.dxcc);
    h.get_all_by_label("Grid").last().unwrap().click();
    h.run();
    assert!(last(&sent).alerts.new_on_band.grid);
    h.get_by_label("Custom Alerts").focus();
    h.run();
    h.get_by_label("Custom Alerts").type_text("sp, fve");
    h.run();
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(last(&sent).alerts.custom, ["SP", "FVE"]);

    h.key_press(Key::F2);
    h.run();
    h.get_all_by_label("Alerts").last().unwrap().click();
    h.run();
    h.get_by_label("Enable Audio Alerts").click();
    h.run();
    h.get_by_label("New DXCC").click();
    h.get_by_label("CQ in message").click();
    h.run();
    h.get_by_label("Test").click();
    h.run();
    let now = taken(&sent);
    assert!(now.contains(&EngineCommand::TestAlert), "at once: {now:?}");
    h.get_by_label("OK").click();
    h.run();
    let saved = last(&sent).alerts;
    assert!(saved.enabled);
    assert_eq!(saved.sounds, [Sound::Dxcc, Sound::Cq].into());
}

/// Filtering: "Filtering" by the frequencies, its tabs "Filtering" and "Prefixes", "Min Signal"
/// of "Others" and "Apply filtering to stations calling us" of the settings.
#[test]
fn filtering_is_set_from_the_window() {
    let (mut h, sent) = window(Lang::En, &[]);
    h.run();
    let last = |sent: &Sent| {
        let all = taken(sent);
        let mut settings = all.into_iter().filter_map(|c| match c {
            EngineCommand::Settings(s) => Some(*s),
            _ => None,
        });
        settings.next_back().expect("settings sent")
    };
    h.get(by().label("Filtering").role(Role::CheckBox)).click();
    h.run();
    assert!(!last(&sent).filtering.enabled);

    h.get(by().label("Filtering").role(Role::Button)).click();
    h.run();
    h.get_all_by_label("Call").next().unwrap().click();
    h.run();
    assert!(last(&sent).filtering.new_on_band.call);
    h.get_all_by_label("ITU zone").last().unwrap().click();
    h.run();
    assert!(last(&sent).filtering.new.itu_zone);

    h.get_by_label("Prefixes").click();
    h.run();
    h.get_by_label("Prefix filter:").click();
    h.run();
    h.get_by_label("Exclude").click();
    h.run();
    assert_eq!(last(&sent).filtering.prefixes, Prefixes::Exclude);
    h.get_by_label("Prefixes by band:").focus();
    h.run();
    h.get_by_label("Prefixes by band:")
        .type_text("20m:K1,+germany\n\n40m:EA");
    h.run();
    // Set when the field is left; the engine sends no settings back here.
    h.get_by_label("Ignore CQ DX from:").click();
    h.run();
    let lines = last(&sent).filtering.prefix_lines;
    assert_eq!(lines, ["20m:K1,+germany", "40m:EA"]);
    h.get_by_label("Europe").click();
    h.run();
    assert_eq!(last(&sent).filtering.cq_dx_from, Some(Continent::Europe));
    let targets = || h.get_all_by_label("CQ Targets");
    targets().next().unwrap().click();
    h.run();
    h.get_by_label("Prefer").click();
    h.run();
    assert_eq!(last(&sent).filtering.cq_targets, CqTargets::Prefer);
    let mut h = h;
    h.get_all_by_label("CQ Targets").last().unwrap().focus();
    h.run();
    h.get_all_by_label("CQ Targets")
        .last()
        .unwrap()
        .type_text("na, pota");
    h.run();
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(last(&sent).filtering.cq_target_list, ["NA", "POTA"]);

    h.get_by_label("Others").click();
    h.run();
    h.get_by_label("Min Signal").set_value_accesskit(-12.0);
    h.run();
    assert_eq!(last(&sent).filtering.min_db, -12);

    h.key_press(Key::F2);
    h.run();
    h.get_by_label("Automation").click();
    h.run();
    h.get_by_label("Apply filtering to stations calling us")
        .click();
    h.get_by_label("OK").click();
    h.run();
    assert!(last(&sent).filtering.callers);
}

/// "Select" by "Save Directory", and the same by "Open recordings": the folders the engine
/// lists, a double-click going into one or taking a file, "Select" taking the folder.
#[test]
fn select_picks_a_folder_or_a_recording() {
    browse_driven();
}

fn browse_driven() -> Vec<EngineCommand> {
    let (mut h, sent) = window(Lang::En, &[]);
    let folder = |path: &str, folders: &[&str], wavs: &[&str]| {
        let path = PathBuf::from(path);
        EngineEvent::Folder(Folder {
            parent: path.parent().map(PathBuf::from),
            path,
            folders: folders.iter().map(|s| s.to_string()).collect(),
            wavs: wavs.iter().map(|s| s.to_string()).collect(),
            places: vec!["/".into()],
        })
    };
    h.run();
    h.key_press(Key::F2);
    h.run();
    h.get_by_label("Audio").click();
    h.run();
    h.get_by_label("Select").click();
    h.run();
    // F2 asks for the devices and the transceivers too.
    let mut all = taken(&sent);
    assert_eq!(
        all.last(),
        Some(&EngineCommand::Browse {
            dir: None,
            wav: false
        })
    );
    h.state_mut()
        .apply(&folder("/data", &["logs", "save"], &[]));
    h.run();
    h.run_steps(30);
    // A folder ends in the system's separator: "save\" on Windows.
    let save = format!("save{}", std::path::MAIN_SEPARATOR);
    let row = h.get_by_label(&save);
    row.click();
    row.click();
    h.run();
    h.state_mut().apply(&folder("/data/save", &[], &[]));
    h.run();
    assert_eq!(
        h.get_by_label("Look in:").value().as_deref(),
        Some("/data/save")
    );
    // The dialog's "Select", over the settings.
    h.get_all_by_label("Select").last().unwrap().click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let saved = taken(&sent);
    let dir = saved.iter().find_map(|c| match c {
        EngineCommand::Settings(s) => Some(s.save.dir.clone()),
        _ => None,
    });
    assert_eq!(dir, Some(Some(PathBuf::from("/data/save"))));
    all.extend(saved);

    // "Open recordings": a file taken by a double-click, then played.
    h.key_press_modifiers(Modifiers::COMMAND, Key::O);
    h.run();
    h.get_by_label("Folder or file:")
        .set_text_value_accesskit("");
    h.run();
    h.get_by_label("Select").click();
    h.run();
    h.state_mut()
        .apply(&folder("/data/save", &[], &["261220_101500.wav"]));
    h.run();
    h.run_steps(30);
    let row = h.get_by_label("261220_101500.wav");
    row.click();
    row.click();
    h.run();
    h.get_by_label("Play").click();
    h.run();
    let rest = taken(&sent);
    assert_eq!(
        rest.last(),
        Some(&EngineCommand::Playback {
            files: vec![PathBuf::from("/data/save/261220_101500.wav")],
            realtime: false
        })
    );
    assert!(rest.contains(&EngineCommand::Browse {
        dir: None,
        wav: true
    }));
    all.extend(rest);
    all
}

/// "Lookup" and "Add" under DX Grid, for `CALL3.TXT`: "Add" of a callsign there asks whether to
/// replace it; Ctrl+L looks up and makes the messages again.
#[test]
fn lookup_and_add_go_to_call3() {
    call3_driven();
}

fn call3_driven() -> Vec<EngineCommand> {
    let (mut h, sent) = window(Lang::En, &[EngineEvent::Qso(qso())]);
    h.run();
    h.get_by_label("Lookup").click();
    h.run();
    h.get_by_label("Add").click();
    h.run();
    let mut all = taken(&sent);
    assert_eq!(
        all,
        [
            EngineCommand::LookupCall3,
            EngineCommand::AddToCall3 { replace: false }
        ]
    );
    h.state_mut()
        .apply(&EngineEvent::Call3Has("K1ABC,FN42,,,".into()));
    h.run();
    h.get_by_label_contains("is already in CALL3.TXT");
    h.get_by_label("Yes").click();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::L);
    h.run();
    let rest = taken(&sent);
    assert_eq!(
        rest,
        [
            EngineCommand::AddToCall3 { replace: true },
            EngineCommand::LookupCall3,
            EngineCommand::GenerateMessages
        ]
    );
    all.extend(rest);
    all
}

/// "Delete all *.wav && *.c2 files in SaveDir" asks first, naming the folder: "No" deletes
/// nothing, "Yes" tells the engine.
#[test]
fn delete_saved_asks_first() {
    delete_saved_driven();
}

fn delete_saved_driven() -> Vec<EngineCommand> {
    let (mut h, sent) = window(Lang::En, &[]);
    h.run();
    let ask = |h: &mut Harness<'static, Station>| {
        h.get_by_label("File").click();
        h.run();
        h.get_by_label("Delete all *.wav && *.c2 files in SaveDir")
            .click();
        h.run();
    };
    ask(&mut h);
    h.get_by_label_contains("delete all *.wav and *.c2 files in");
    h.get_by_label("No").click();
    h.run();
    assert!(h.query_by_label("Confirm Delete").is_none());
    assert!(!taken(&sent).contains(&EngineCommand::DeleteSaved));
    ask(&mut h);
    h.get_by_label("Yes").click();
    h.run();
    let all = taken(&sent);
    assert!(all.contains(&EngineCommand::DeleteSaved), "{all:?}");
    all
}

/// A right-click on Tx5 keeps its text, the box yellow; a double-click then leaves it.
#[test]
fn a_right_click_on_tx5_keeps_its_text() {
    keep_tx5_driven();
}

fn keep_tx5_driven() -> Vec<EngineCommand> {
    let (mut h, sent) = window(Lang::En, &[EngineEvent::Qso(qso())]);
    h.run();
    h.get_by_label("Tx 5").click_secondary();
    h.run();
    let all = taken(&sent);
    assert!(all.contains(&EngineCommand::KeepTx5(true)), "{all:?}");
    let mut kept = qso();
    kept.keep_tx5 = true;
    h.state_mut().apply(&EngineEvent::Qso(kept));
    h.run();
    h.run_steps(30);
    let button = h.get_by_label("Tx 5");
    button.click();
    button.click();
    h.run();
    let rest = taken(&sent);
    let reset = rest
        .iter()
        .any(|c| matches!(c, EngineCommand::Message { tx: Tx::Tx5, .. }));
    assert!(!reset, "a kept text stays: {rest:?}");
    h.get_by_label("Tx 5").click_secondary();
    h.run();
    let off = taken(&sent);
    assert!(off.contains(&EngineCommand::KeepTx5(false)), "{off:?}");
    all
}

/// Alt+1–6 ("Now") and Ctrl+1–6 ("Next") on tab "1"; a Hound's keys, as its buttons, only for
/// Tx1 and Tx3.
#[test]
fn alt_and_ctrl_with_a_digit_send_now_and_next() {
    let (mut h, sent) = window(Lang::En, &[EngineEvent::Qso(qso())]);
    h.run();
    h.key_press_modifiers(Modifiers::ALT, Key::Num3);
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::Num5);
    h.run();
    let tx = |sent: &Sent| {
        taken(sent)
            .into_iter()
            .filter(|c| matches!(c, EngineCommand::Now(_) | EngineCommand::Select(_)))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        tx(&sent),
        [EngineCommand::Now(Tx::Tx3), EngineCommand::Select(Tx::Tx5)]
    );
    let mut hound = settings();
    hound.hound = true;
    h.state_mut().apply(&EngineEvent::Settings(hound));
    h.run();
    h.key_press_modifiers(Modifiers::ALT, Key::Num2);
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::Num1);
    h.run();
    assert_eq!(tx(&sent), [EngineCommand::Select(Tx::Tx1)]);
}

/// A long queue scrolls in its place on tab "1", and "Next caller" stays under it in the
/// window: a pile-up of a dozen does not push it off the bottom.
#[test]
fn a_long_queue_scrolls_and_next_caller_stays_in_sight() {
    let mut q = qso();
    for i in 0..12 {
        let mut c = q.callers[1].clone();
        c.call = format!("DL{i}XYZ");
        q.callers.push(c);
    }
    let (mut h, _) = window(Lang::En, &[EngineEvent::Qso(q)]);
    h.run();
    let next = h.get_by_label("Next caller").rect();
    let status = h.get_by_label("WD:6m").rect();
    assert!(next.bottom() <= status.top(), "{next:?} {status:?}");
    let tx6 = h.get_by_label("Tx 6").rect();
    assert!(next.bottom() <= tx6.bottom() + 30.0, "{next:?} {tx6:?}");
}

/// What became of a station in the queue: the queue says it,
/// a station gone to another and called once "gone, no answer"; a line from a station in the
/// queue carries its mark after the message, and its tip says the same words.
#[test]
fn a_line_from_a_station_in_the_queue_carries_its_mark() {
    let mut q = qso();
    q.callers.push(Caller {
        call: "TA2ED".into(),
        flag: None,
        country: None,
        snr: -13,
        standing: Standing::Gone,
        repeats: 0,
        roger: false,
        held: false,
        periods: 3,
        tried: true,
    });
    let to_me = |id, text: &str, caller: &str| DecodeEvent {
        to_me: true,
        caller: Some(caller.into()),
        rx_window: true,
        ..decode(id, text)
    };
    let (mut h, _sent) = window(
        Lang::En,
        &[
            EngineEvent::Qso(q),
            EngineEvent::Decode(to_me(43, "UR3PKI TA2ED KM57", "TA2ED")),
            EngineEvent::Decode(to_me(44, "UR3PKI DL2XYZ JO62", "DL2XYZ")),
            EngineEvent::Decode(to_me(45, "UR3PKI SP9XYZ KO09", "SP9XYZ")),
        ],
    );
    h.run();
    assert!(h.query_by_label("gone, no answer").is_some());
    let line = |h: &Harness<'_, Station>, text: &str| {
        let lines = h.get_all_by_label_contains(text);
        lines
            .map(|n| n.accesskit_node().label().unwrap_or_default())
            .collect::<Vec<_>>()
    };
    for (text, mark) in [("UR3PKI TA2ED KM57", '↗'), ("UR3PKI DL2XYZ JO62", '•')] {
        let lines = line(&h, text);
        assert!(!lines.is_empty(), "{text}");
        assert!(lines.iter().all(|l| l.contains(mark)), "{lines:?}");
    }
    // One the queue no longer has carries none.
    let lines = line(&h, "UR3PKI SP9XYZ KO09");
    assert!(!lines.is_empty());
    assert!(
        lines
            .iter()
            .all(|l| !l.contains(['↗', '•', '▶', '⏸', '↩', '✔']))
    );
}

/// The program's clock kept by time servers: turned on, and the servers named, on "Advanced";
/// what it keeps in the status bar while it is on, and what went wrong.
#[test]
fn the_clock_is_kept_by_time_servers_on_advanced() {
    let kept = ClockStatus {
        sync: true,
        offset_ms: -1234.0,
        server: Some("pool.ntp.org".into()),
        error: None,
    };
    let (mut h, sent) = window(Lang::En, &[]);
    h.run();
    assert!(h.query_by_label_contains("Clock").is_none());
    h.key_press(Key::F2);
    h.run();
    h.get_by_label("Advanced").click();
    h.run();
    let disabled =
        |h: &Harness<'_, Station>, name: &str| h.get_by_label(name).accesskit_node().is_disabled();
    assert!(disabled(&h, "Time servers:"));
    h.get_by_label("Keep time by time servers (SNTP)").click();
    h.run();
    assert!(!disabled(&h, "Time servers:"));
    h.get_by_label("Time servers:").click();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run();
    h.get_by_label("Time servers:")
        .type_text("ntp.lan, time.nist.gov:123");
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let saved = taken(&sent).into_iter().find_map(|c| match c {
        EngineCommand::Settings(s) => Some(s.clock),
        _ => None,
    });
    assert_eq!(
        saved,
        Some(fts_engine::settings::Clock {
            sync: true,
            servers: vec!["ntp.lan".into(), "time.nist.gov:123".into()],
        })
    );

    h.state_mut().apply(&EngineEvent::Clock(kept.clone()));
    h.run();
    h.get_by_label("Clock -1.234 s");
    h.state_mut().apply(&EngineEvent::Clock(ClockStatus {
        server: None,
        offset_ms: 0.0,
        error: Some("pool.ntp.org: no answer".into()),
        ..kept
    }));
    h.run();
    h.get_by_label("Clock: no server");
}

/// "Double-click on call sets Tx enable" on the "General" tab, on from the start.
#[test]
fn the_settings_have_double_click_sets_tx_enable() {
    let (mut h, sent) = window(Lang::Uk, &[]);
    h.run();
    h.get_by_label("Файл").click();
    h.run();
    h.get_by_label_contains("Налаштування…").click();
    h.run();
    h.get_by_label("Подвійний клік на позивному вмикає передачу")
        .click();
    h.run();
    h.get_by_label("Гаразд").click();
    h.run();
    let saved = taken(&sent).into_iter().find_map(|c| match c {
        EngineCommand::Settings(s) => Some(*s),
        _ => None,
    });
    assert!(!saved.expect("the settings").quick_call);
}

/// The "Tx" field and "Hold Tx Freq" while a transmission goes out with split: disabled, unless
/// "Allow Tx frequency changes while transmitting" on the settings' "General" tab is on.
#[test]
fn the_tx_frequency_is_held_while_transmitting_with_split() {
    let (mut h, sent) = window(Lang::En, &[EngineEvent::Qso(qso())]);
    h.run();
    let disabled =
        |h: &Harness<'_, Station>, name: &str| h.get_by_label(name).accesskit_node().is_disabled();
    let mut split = settings();
    split.rig.kind = RigKind::Rigctld;
    split.rig.split = Split::Rig;
    h.state_mut().apply(&EngineEvent::Settings(split));
    h.run();
    assert!(!disabled(&h, "Tx") && !disabled(&h, "Hold Tx Freq"));
    h.state_mut().apply(&EngineEvent::Transmit(Transmission {
        period: 8,
        time: "101515".into(),
        text: "K1ABC UR3PKI R-12".into(),
        freq: 1500,
        on: true,
        simulated: false,
        colours: Colours::default(),
    }));
    h.run();
    assert!(disabled(&h, "Tx") && disabled(&h, "Hold Tx Freq"));
    assert!(!disabled(&h, "Rx"));

    // The settings allow it.
    taken(&sent);
    h.get_by_label("File").click();
    h.run();
    h.get_by_label_contains("Settings…").click();
    h.run();
    h.get_by_label("Allow Tx frequency changes while transmitting")
        .click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let allowed = taken(&sent).into_iter().find_map(|c| match c {
        EngineCommand::Settings(s) => Some(*s),
        _ => None,
    });
    let allowed = allowed.expect("the settings");
    assert!(allowed.tx_qsy_allowed);
    h.state_mut().apply(&EngineEvent::Settings(allowed));
    h.run();
    assert!(!disabled(&h, "Tx") && !disabled(&h, "Hold Tx Freq"));
}

/// The language, the recordings opened last and "at the pace of the air" are the engine's
/// settings, one for the window and the page (the owner, 2026-12-18): set on the page, the window
/// has them, and offers the recordings again.
#[test]
fn the_language_and_the_recordings_opened_are_the_engines() {
    let mut s = settings();
    s.lang = Some(Lang::Uk);
    s.recordings = fts_engine::settings::Recordings {
        path: "/data/20m".into(),
        realtime: true,
    };
    let started = EngineEvent::Started {
        version: "test".into(),
        settings: s,
        config_dir: "/home/op/.config/ft-station".into(),
    };
    // Ukrainian, though the system's is English.
    let (mut h, sent) = window(Lang::En, &[started]);
    h.run();
    h.get_by_label("Файл").click();
    h.run();
    h.get_by_label_contains("Відкрити записи").click();
    h.run();
    h.get_by_label("Відтворити").click();
    h.run();
    let played: Vec<EngineCommand> = taken(&sent)
        .into_iter()
        .filter(|c| matches!(c, EngineCommand::Playback { .. }))
        .collect();
    assert_eq!(
        played,
        [EngineCommand::Playback {
            files: vec![PathBuf::from("/data/20m")],
            realtime: true,
        }]
    );
}

/// "View" > "Wide Graph": a setting of the engine's, one for the window and the page, so the
/// waterfall hidden in one is hidden in the other (the owner, 2026-12-18).
#[test]
fn view_wide_graph_is_one_setting_for_the_window_and_the_page() {
    let (mut h, sent) = window(Lang::En, &[]);
    h.run();
    h.get_by_label("View").click();
    h.run();
    h.get_by_label("Wide Graph").click();
    h.run();
    let hidden = Waterfall {
        hidden: true,
        ..Waterfall::default()
    };
    assert_eq!(taken(&sent), [EngineCommand::Waterfall(hidden.clone())]);

    // Hidden on the page: the window has no waterfall either.
    let mut s = settings();
    s.waterfall = hidden;
    let started = EngineEvent::Started {
        version: "test".into(),
        settings: s,
        config_dir: "/home/op/.config/ft-station".into(),
    };
    let (mut h, _) = window(Lang::En, &[started]);
    h.run();
    assert!(h.query_by_label("Flatten").is_none());
}

/// "View" > "Use Dark Style", in Ukrainian: a setting of the engine's, so the window and the
/// page look alike, and the window is drawn in the look it says.
#[test]
fn view_use_dark_style_is_one_setting_for_the_window_and_the_page() {
    let (mut h, sent) = window(Lang::Uk, &[]);
    h.run();
    assert_eq!(
        h.ctx.theme(),
        egui::Theme::Dark,
        "dark until told otherwise"
    );
    h.get_by_label("Вигляд").click();
    h.run();
    h.get_by_label("Темне оформлення").click();
    h.run();
    let commands = taken(&sent);
    let [EngineCommand::Settings(s)] = commands.as_slice() else {
        panic!("{commands:?}");
    };
    let light = Settings {
        dark_style: false,
        ..settings()
    };
    assert_eq!(**s, light, "nothing else changes");

    // Light on the page: the window is light too.
    let started = EngineEvent::Started {
        version: "test".into(),
        settings: Settings {
            dark_style: false,
            ..settings()
        },
        config_dir: "/home/op/.config/ft-station".into(),
    };
    let (mut h, _) = window(Lang::En, &[started]);
    h.run();
    assert_eq!(h.ctx.theme(), egui::Theme::Light);
}

/// Under the waterfall, the "Wide Graph" controls, hidden and shown with its "Controls" box; a
/// number is sent once set, and the controls have their Ukrainian names.
#[test]
fn the_waterfall_has_the_wide_graph_controls() {
    let (mut h, sent) = window(Lang::En, &[]);
    h.run();
    for name in [
        "Start",
        "Bins/Pixel",
        "N Avg",
        "Palette",
        "Flatten",
        "Gain",
        "Zero",
        "Time stamp",
        "Bars",
        "Freq",
        "Smooth",
        "Spec",
        "Spectrum gain",
        "Spectrum zero",
    ] {
        h.get_by_label(name);
    }
    h.get_by_label("Bins/Pixel").set_value_accesskit(8.0);
    h.run();
    h.get_by_label("N Avg").set_value_accesskit(3.0);
    h.run();
    h.get_by_label("Palette").click();
    h.run();
    h.get_by_label("Fldigi").click();
    h.run();
    h.get_by_label("Zero").set_value_accesskit(-20.0);
    h.run();
    // The second row: the spectrum under the waterfall and what shows over it.
    h.get_by_label("Spec").set_value_accesskit(30.0);
    h.run();
    h.get(by().value("Cumulative").role(Role::ComboBox)).click();
    h.run();
    h.get_by_label("Linear Avg").click();
    h.run();
    h.get_by_label("Bars").click();
    h.run();
    h.get_by_label("Time stamp").click();
    h.run();
    h.get_by_label("Right").click();
    h.run();
    let wide = |c: EngineCommand| match c {
        EngineCommand::Waterfall(w) => Some(w),
        _ => None,
    };
    let set: Vec<Waterfall> = taken(&sent).into_iter().filter_map(wide).collect();
    let default = Waterfall::default();
    assert_eq!(
        set,
        [
            Waterfall {
                bins_per_pixel: 8,
                ..default.clone()
            },
            Waterfall {
                average: 3,
                ..default.clone()
            },
            Waterfall {
                palette: "Fldigi".into(),
                ..default.clone()
            },
            Waterfall {
                zero: -20,
                ..default.clone()
            },
            Waterfall {
                spec_percent: 30,
                ..default.clone()
            },
            Waterfall {
                spec: Spec::LinearAvg,
                ..default.clone()
            },
            Waterfall {
                bars: false,
                ..default.clone()
            },
            Waterfall {
                timestamp: Stamp::Right,
                ..default.clone()
            },
        ],
        "each from the settings the engine has: it has not answered yet"
    );

    // "Controls" hides the row; the engine says so, and it is gone.
    h.get_by_label("Controls").click();
    h.run();
    let hidden = Waterfall {
        controls: false,
        ..default
    };
    let set: Vec<Waterfall> = taken(&sent).into_iter().filter_map(wide).collect();
    assert_eq!(set, std::slice::from_ref(&hidden));
    let mut s = settings();
    s.waterfall = hidden;
    h.state_mut().apply(&EngineEvent::Settings(s));
    h.run();
    assert!(h.query_by_label("Bins/Pixel").is_none());
    h.get_by_label("Controls");

    let (mut h, _) = window(Lang::Uk, &[]);
    h.run();
    for name in [
        "Керування",
        "Початок",
        "Усер. N",
        "Палітра",
        "Вирівняти",
        "Нуль",
        "Позначка часу",
        "Смуги",
        "Частота",
        "Згладж.",
        "Спектр",
        "Підсилення спектра",
        "Нуль спектра",
    ] {
        h.get_by_label(name);
    }
}

/// While tuning, the "Tune" button is lit and counts the Tune watchdog's seconds, and the status
/// bar says "Tx: TUNE"; a click on the button ends it.
#[test]
fn tune_counts_its_seconds_on_its_button() {
    let (mut h, sent) = window(Lang::En, &[EngineEvent::Qso(qso())]);
    h.state_mut().apply(&EngineEvent::Tuning(Some(Tuning {
        left_s: Some(87),
        simulated: false,
    })));
    h.run();
    h.get_by_label("Tx: TUNE");
    h.get_by_label("87 s").click();
    h.run();
    assert_eq!(taken(&sent), [EngineCommand::Tune(false)]);
    h.state_mut().apply(&EngineEvent::Tuning(None));
    h.run();
    h.get_by_label("Tune");
    h.get_by_label("Not listening");
}

/// While the decoder is busy "Decode" is lit and cannot be pressed, and a double click on the
/// waterfall moves Rx but decodes nothing.
#[test]
fn decode_waits_while_the_decoder_is_busy() {
    let (mut h, sent) = window(Lang::En, &[EngineEvent::Decoding(true)]);
    h.run();
    // The button: the menu "Decode" comes before it.
    fn button<'a>(h: &'a Harness<'_, Station>) -> egui_kittest::Node<'a> {
        h.get_all_by_label("Decode").last().unwrap()
    }
    let disabled = |h: &Harness<'_, Station>| button(h).accesskit_node().is_disabled();
    assert!(disabled(&h));
    button(&h).click();
    h.get_by_label("Waterfall").click();
    h.get_by_label("Waterfall").click();
    h.run();
    assert_eq!(
        taken(&sent),
        [
            EngineCommand::RxFrequency(2027),
            EngineCommand::RxFrequency(2027)
        ]
    );
    h.state_mut().apply(&EngineEvent::Decoding(false));
    h.run();
    assert!(!disabled(&h));
    button(&h).click();
    h.run_steps(2);
    assert_eq!(taken(&sent), [EngineCommand::DecodeAgain]);

    let (mut h, _) = window(Lang::Uk, &[]);
    h.run();
    h.get_by_label("Декодувати");
}

/// Every key and click in the main window restarts the Tx watchdog: the window tells the engine,
/// once a second at most.
#[test]
fn a_key_or_a_click_tells_the_engine_the_operator_is_there() {
    let (mut h, sent) = window(Lang::En, &[EngineEvent::Qso(qso())]);
    h.run();
    let active = |sent: &Sent| {
        let all = sent.borrow();
        all.iter()
            .filter(|c| **c == EngineCommand::Activity)
            .count()
    };
    assert_eq!(active(&sent), 0);
    h.key_press(Key::A);
    h.run();
    assert_eq!(active(&sent), 1);
    h.key_press(Key::B);
    h.get_by_label("Band Activity").click();
    h.run();
    assert_eq!(active(&sent), 1, "once a second at most");
    h.run_steps(61);
    h.get_by_label("Band Activity").click();
    h.run();
    assert_eq!(active(&sent), 2, "a click a second later");
    assert!(taken(&sent).is_empty(), "nothing but the activity");
}

/// A shorter tab keeps the room the tallest took: the windows above do not jump when the tabs
/// change.
#[test]
fn changing_tabs_leaves_the_windows_where_they_are() {
    let (mut h, _) = window(Lang::En, &[EngineEvent::Qso(qso())]);
    h.run();
    let monitor = |h: &Harness<'_, Station>| h.get_by_label("Monitor").rect();
    let first = monitor(&h);
    for tab in ["UaHam", "Call info", "Ignore", "Others"] {
        h.get_by_label(tab).click();
        h.run();
        h.run_steps(5);
        assert_eq!(monitor(&h), first, "with the {tab} tab");
    }
}

/// "CQ only" in the row of buttons: "CQ/73" while 73s count too, with "Highlight also messages
/// with 73 or RR73" or "Treat 73's as CQ"; gone for a Hound.
#[test]
fn cq_only_is_first_in_the_row() {
    let (mut h, sent) = window(Lang::En, &[]);
    h.run();
    let box_ = h.get_by_label("CQ/73");
    assert_eq!(
        box_.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::False)
    );
    box_.click();
    h.run();
    let saved = taken(&sent).into_iter().find_map(|c| match c {
        EngineCommand::Settings(s) => Some(s),
        _ => None,
    });
    assert!(saved.expect("the box sends the settings").cq_only);
    let mut s = settings();
    s.cq_only = true;
    s.highlighting.also_73 = false;
    h.state_mut().apply(&EngineEvent::Settings(s.clone()));
    h.run();
    let box_ = h.get_by_label("CQ only");
    assert_eq!(
        box_.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    assert!(h.query_by_label("CQ/73").is_none());
    // "Treat 73's as CQ" counts the 73s in too.
    s.treat_73 = true;
    h.state_mut().apply(&EngineEvent::Settings(s.clone()));
    h.run();
    h.get_by_label("CQ/73");
    s.hound = true;
    h.state_mut().apply(&EngineEvent::Settings(s));
    h.run();
    assert!(h.query_by_label("CQ only").is_none(), "a Hound has none");
}

/// The settings window has its tabs in their order, each named in English and in Ukrainian; it
/// keeps what was changed from tab to tab, opens on the tab it was closed on, and "Cancel" sends
/// nothing.
#[test]
fn the_settings_are_in_their_tabs_in_order() {
    let tabs = [
        ("General", "Загальні", "My Call:"),
        ("Radio", "Трансивер", "Rig:"),
        ("Audio", "Звук", "Input:"),
        ("Tx Macros", "Макроси передачі", "New macro"),
        ("Reporting", "Звітування", "UDP Server port number:"),
        ("Colors", "Кольори", "Highlight by Mode"),
        ("Advanced", "Додатково", "Fast phase:"),
        ("Country Filter", "Фільтр країн", "Untick the shown"),
        ("Award Site", "Сайт дипломів", "WebSocket port:"),
        ("Language", "Мова", "Interface language:"),
        ("Callbook", "Довідник", "QRZ.com user:"),
        ("Automation", "Автоматизація", "Permanent Ignore list:"),
    ];
    let (mut h, sent) = window(Lang::En, &[]);
    h.run();
    h.key_press(Key::F2);
    h.run();
    let is_tab = |n: &AccessKitNode<'_>| {
        let name = n.label().unwrap_or_default();
        tabs.iter().any(|(en, _, _)| *en == name)
    };
    let shown: Vec<String> = h
        .query_all(by().predicate(is_tab))
        .filter_map(|n| n.accesskit_node().label())
        .collect();
    assert_eq!(shown, tabs.map(|(en, _, _)| en), "the order of the tabs");
    for (tab, _, field) in tabs {
        h.get_by_label(tab).click();
        h.run();
        h.get_by_label(field);
    }

    // What is changed on one tab stays when another is shown; "Cancel" forgets it all.
    h.get_by_label("General").click();
    h.run();
    h.get_by_label("My Call:").set_text_value_accesskit("K1ABC");
    h.run();
    h.get_by_label("Radio").click();
    h.run();
    h.get_by_label("Data/Pkt").click();
    h.run();
    h.get_by_label("Country Filter").click();
    h.run();
    h.get_by_label("Hunt: show only the wanted countries")
        .click();
    h.run();
    h.get_by_label("Reporting").click();
    h.run();
    h.get_by_label("Cancel").click();
    h.run();
    assert!(
        !taken(&sent)
            .iter()
            .any(|c| matches!(c, EngineCommand::Settings(_))),
        "Cancel sends nothing"
    );

    // Opened again: on "Reporting", as it was closed, and the changes are gone.
    h.key_press(Key::F2);
    h.run();
    h.get_by_label("UDP Server port number:");
    h.get_by_label("UDP Server").click();
    h.run();
    h.get_by_label("Radio").click();
    h.run();
    h.get_by_label("USB").click();
    h.run();
    h.get_by_label("General").click();
    h.run();
    h.get_by_label("Blank line between decoding periods");
    h.get_by_label("Show principal prefix instead of country name");
    h.get_by_label("Show blank line with time stamp").click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let saved = taken(&sent).into_iter().find_map(|c| match c {
        EngineCommand::Settings(s) => Some(s),
        _ => None,
    });
    let saved = saved.expect("OK sends the settings");
    assert_eq!(saved.my_call, "UR3PKI", "the call typed before Cancel");
    assert!(!saved.filter.hunt, "switched on before Cancel");
    assert_eq!(saved.rig.mode, fts_engine::settings::RigMode::Usb);
    let display = &saved.display;
    assert!(display.blank_line && !display.blank_line_time && !display.principal_prefix);
    assert!(
        !saved.udp.enabled,
        "the group's box turns the UDP server off"
    );

    // In Ukrainian, the tabs and the buttons.
    let (mut h, _) = window(Lang::Uk, &[]);
    h.run();
    h.key_press(Key::F2);
    h.run();
    for (_, uk, _) in tabs {
        h.get_by_label(uk);
    }
    h.get_by_label("Гаразд");
    h.get_by_label("Скасувати");
    h.get_by_label("Мова").click();
    h.run();
    h.get_by_label("Мова інтерфейсу:");
}

/// The flag, the country, a new square's mark and the distance stand in columns of their own
/// on every line, whatever is before them: the marks after the message, a new square or none
/// (the owner, 2026-12-16: the country stood in the distance's place). A name longer than
/// its column ends in "…", and the whole of it is where the pointer is on the line.
#[test]
fn a_line_keeps_its_columns() {
    let line = |id, text: &str, apriori, country: &str, square, km| {
        let mut d = decode(id, text);
        d.apriori = apriori;
        d.marks.country = Some(country.into());
        d.marks.flag = Some("de".into());
        d.marks.new_square = square;
        d.marks.km = km;
        EngineEvent::Decode(d)
    };
    let events = [
        line(1, "CQ DL1ABC JO62", None, "Germany", true, Some(1532.0)),
        line(
            2,
            "W9XYZ OH3NIV 73",
            Some(7),
            "Finland",
            false,
            Some(1890.0),
        ),
        line(3, "CQ A45XC JN61", None, "Oman", false, None),
        line(
            4,
            "CQ 3B6RF LG89",
            None,
            "Agalega & St. Brandon",
            false,
            None,
        ),
    ];
    let (mut h, _) = window(Lang::En, &events);
    h.run();
    let label = |text| {
        let line = h.get_by_label_contains(text);
        line.accesskit_node().label().unwrap_or_default()
    };
    // In characters: "■" is three bytes.
    let column = |line: &str, part| line[..line.find(part).unwrap()].chars().count();
    let (germany, finland, oman) = (label("DL1ABC"), label("OH3NIV"), label("A45XC"));
    assert_eq!(column(&germany, "Germany"), column(&finland, "Finland"));
    assert_eq!(column(&germany, "Germany"), column(&oman, "Oman"));
    assert_eq!(column(&germany, "1532 km"), column(&finland, "1890 km"));
    assert!(
        oman.ends_with("Oman"),
        "nothing after the country: {oman:?}"
    );
    let agalega = label("3B6RF");
    assert!(agalega.ends_with('…'), "{agalega:?}");
    // Steps, not a run: the tip shows when the pointer has stood still a while.
    h.get_by_label_contains("3B6RF").hover();
    h.run_steps(60);
    h.get_by_label("Agalega & St. Brandon");
}

/// "Band Activity" numbers its lines in each period, the owner's (2026-12-16): the number goes
/// before the other columns, under a heading of its own, and "Rx Frequency" has none. The
/// heading's sign is as wide as a digit, so the heading stays over its columns in Ukrainian.
#[test]
fn band_activity_numbers_its_lines() {
    let mut both = decode(12, "CQ K1ABC FN42");
    both.rx_window = true;
    let events = [EngineEvent::Decode(both)];
    for (lang, sign) in [(Lang::En, '#'), (Lang::Uk, '№')] {
        let (mut h, _) = window(lang, &events);
        h.run();
        let mut lines: Vec<String> = h
            .get_all_by_label_contains("CQ K1ABC FN42")
            .map(|n| n.accesskit_node().label().unwrap_or_default())
            .collect();
        lines.sort();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].starts_with(" 12 101500 "), "{lines:?}");
        assert!(lines[1].starts_with("101500 "), "{lines:?}");
        let number = format!("  {sign} ");
        let over = number.clone() + "UTC ";
        let heading = h.get_by_label_contains(&over);
        let heading = heading.accesskit_node().label().unwrap_or_default();
        let rx = heading.replacen(&number, "", 1);
        h.get_by_label(&rx);
        let font = egui::FontId::monospace(13.0);
        let width = |c| h.ctx.fonts_mut(|f| f.glyph_width(&font, c));
        assert_eq!(width(sign), width('0'), "{sign}");
    }
}

/// The window has the setting that serves the web page to the local network, in "Reporting" as
/// the page has it, with what it gives whoever opens the page: the window's program serves the
/// page beside it while it is on; and the names the page is opened by besides the address.
#[test]
fn the_web_page_is_opened_to_the_network_in_the_settings() {
    for (lang, tab, name, names, hint, ok) in [
        (
            Lang::En,
            "Reporting",
            "Open the web page to the local network",
            "Names in the network:",
            "Whoever opens the page controls the station",
            "OK",
        ),
        (
            Lang::Uk,
            "Звітування",
            "Відкрити веб-сторінку для локальної мережі",
            "Імена в мережі:",
            "Хто відкрив сторінку, той керує станцією",
            "Гаразд",
        ),
    ] {
        let (mut h, sent) = window(lang, &[]);
        h.run();
        h.key_press(Key::F2);
        h.run();
        h.get_by_label(tab).click();
        h.run();
        h.get_by_label_contains(hint);
        h.get_by_label(name).click();
        h.run();
        h.get_by_label(names)
            .set_text_value_accesskit("ft.lan, shack");
        h.run();
        h.get_by_label(ok).click();
        h.run();
        let saved = taken(&sent).into_iter().find_map(|c| match c {
            EngineCommand::Settings(s) => Some(s),
            _ => None,
        });
        let web = saved.expect("OK sends the settings").web;
        assert!(web.lan, "{name}");
        assert_eq!(web.names, ["ft.lan", "shack"], "{names}");
    }
}

/// The settings window stands still: its tabs in one row, and its size and place the same on
/// every tab, so that "OK" and "Cancel" are where they were. Its title has a cross, which
/// closes it as "Cancel" and Esc do; a click beside it does nothing, as it would lose what was
/// changed.
#[test]
fn the_settings_window_stands_still() {
    let english = [
        "General",
        "Radio",
        "Audio",
        "Tx Macros",
        "Reporting",
        "Colors",
        "Advanced",
        "Alerts",
        "Country Filter",
        "Award Site",
        "Language",
        "Callbook",
        "Automation",
    ];
    let ukrainian = [
        "Загальні",
        "Трансивер",
        "Звук",
        "Макроси передачі",
        "Звітування",
        "Кольори",
        "Додатково",
        "Сповіщення",
        "Фільтр країн",
        "Сайт дипломів",
        "Мова",
        "Довідник",
        "Автоматизація",
    ];
    let countries = (0..340).map(|i| Country {
        name: format!("Country {i}"),
        prefix: format!("P{i}"),
    });
    let events = [EngineEvent::Countries(countries.collect())];
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    let named = [
        (Lang::En, english, ["OK", "Cancel", "Close"]),
        (Lang::Uk, ukrainian, ["Гаразд", "Скасувати", "Закрити"]),
    ];
    // The other languages by the names the window has for them.
    let others = Lang::ALL
        .into_iter()
        .filter(|l| *l != Lang::En && *l != Lang::Uk);
    let others = others.map(|lang| {
        let t = lang.text();
        let tabs = [
            t.general,
            t.radio,
            t.audio,
            t.tx_macros,
            t.reporting,
            t.colors,
            t.advanced,
            t.alerts_tab,
            t.filter_tab,
            t.site_tab,
            t.language_tab,
            t.callbook_tab,
            t.automation_tab,
        ];
        (lang, tabs, [t.ok, t.cancel, t.close])
    });
    for (lang, tabs, [ok, cancel, close]) in named.into_iter().chain(others) {
        let (mut h, sent) = window(lang, &events);
        h.run();
        h.key_press(Key::F2);
        h.run();
        // Buttons all: "Трансивер" is a tab and, on it, a choice of "Split Operation" too. The
        // last of a name: "Alerts" is a tab of the main window as well, under the settings.
        let places = |h: &Harness<'_, Station>, labels: &[&str]| -> Vec<egui::Rect> {
            let button = |l| h.get_all(by().label(l).role(Role::Button)).last().unwrap();
            labels.iter().map(|l| button(l).rect()).collect()
        };
        let buttons = places(&h, &[ok, cancel, close]);
        for (button, name) in buttons.iter().zip([ok, cancel, close]) {
            assert!(screen.contains_rect(*button), "{name}: {button:?}");
        }
        for tab in tabs {
            h.get_all_by_label(tab).last().unwrap().click();
            h.run();
            assert_eq!(places(&h, &[ok, cancel, close]), buttons, "{tab}");
            let row = places(&h, &tabs);
            let tops = row.iter().map(|r| r.top());
            assert!(tops.clone().all(|t| t == row[0].top()), "{tab}: {row:?}");
        }

        // A click beside the window leaves it as it is.
        let beside = egui::pos2(5.0, 450.0);
        h.hover_at(beside);
        h.drag_at(beside);
        h.run();
        h.drop_at(beside);
        h.run();
        h.get_by_label(ok);

        // The cross is "Cancel", and so is Esc.
        h.get_by_label(close).click();
        h.run();
        assert!(
            h.query_by_label(ok).is_none(),
            "the cross closes the window"
        );
        h.key_press(Key::F2);
        h.run();
        h.get_by_label(ok);
        h.key_press(Key::Escape);
        h.run();
        assert!(h.query_by_label(ok).is_none(), "Esc closes the window");
        // Opened, the window asks for the sound cards and the transceivers; nothing else.
        let sent = taken(&sent);
        let other =
            |c: &&EngineCommand| !matches!(c, EngineCommand::ListDevices | EngineCommand::ListRigs);
        assert_eq!(
            sent.iter().find(other),
            None,
            "not saved, and Tx not halted"
        );
    }
}

/// The settings the window sent last.
fn settings_sent(sent: &Sent) -> Settings {
    let settings = taken(sent).into_iter().rev().find_map(|c| match c {
        EngineCommand::Settings(s) => Some(*s),
        _ => None,
    });
    settings.expect("the settings are sent")
}

/// "Country Filter", made of two lists: a country of `cty.dat` has a tick to exclude it and a
/// tick to hunt it, and one of the two at most; the list is found in by typing a part of a name
/// or a prefix, and narrowed to the countries of one list; a prefix kept from another `cty.dat`
/// is there to untick.
#[test]
fn the_countries_of_the_filter_are_ticked_on_two_lists() {
    let country = |name: &str, prefix: &str| Country {
        name: name.into(),
        prefix: prefix.into(),
    };
    let mut kept = settings();
    kept.filter.excluded = vec!["XX".into()];
    let countries = vec![
        country("Asiatic Russia", "UA9"),
        country("European Russia", "UA"),
        country("Japan", "JA"),
        country("Kaliningrad", "UA2"),
    ];
    let (mut h, sent) = window(
        Lang::En,
        &[
            EngineEvent::Settings(kept),
            EngineEvent::Countries(countries.clone()),
        ],
    );
    h.run();
    h.key_press(Key::F2);
    h.run();
    h.get_by_label("Country Filter").click();
    h.run();
    for head in ["Exclude", "Hunt", "Country"] {
        h.get_by_label(head);
    }
    h.get_by_label("Excluded: 1");
    h.get_by_label("Wanted: 0");
    h.get_by_label("Exclude: XX — not in cty.dat");
    h.get_by_label("Untick the shown").click();
    h.run();
    h.get_by_label("Excluded: 0");
    assert!(h.query_by_label("XX — not in cty.dat").is_none());

    // Found by a part of the name, in any case, or by the prefix.
    let typed = |h: &mut Harness<'_, Station>, was: &str, text: &str| {
        let was = was.to_string();
        h.get_by(|n| n.role() == Role::TextInput && n.value().as_deref() == Some(was.as_str()))
            .set_text_value_accesskit(text);
        h.run();
    };
    h.get_by(|n| n.placeholder() == Some("Type to find a country…"))
        .set_text_value_accesskit("RUSSIA");
    h.run();
    assert!(h.query_by_label("Japan  (JA)").is_none());
    assert!(h.query_by_label("Kaliningrad  (UA2)").is_none());
    h.get_by_label("Exclude: European Russia  (UA)").click();
    h.run();
    h.get_by_label("Exclude: Asiatic Russia  (UA9)").click();
    h.run();
    typed(&mut h, "RUSSIA", "ua2");
    assert!(h.query_by_label("European Russia  (UA)").is_none());
    h.get_by_label("Exclude: Kaliningrad  (UA2)").click();
    h.run();
    h.get_by_label("Excluded: 3");

    // A country is on one list: wanted, it is excluded no more.
    h.get_by_label("Hunt: Kaliningrad  (UA2)").click();
    h.run();
    h.get_by_label("Excluded: 2");
    h.get_by_label("Wanted: 1");
    typed(&mut h, "ua2", "");
    h.get_by_label("Hunt: Japan  (JA)").click();
    h.run();
    // The list narrowed to the wanted; a country excluded there leaves it.
    h.get_by_label("Wanted: 2").click();
    h.run();
    assert!(h.query_by_label("European Russia  (UA)").is_none());
    h.get_by_label("Japan  (JA)");
    h.get_by_label("Exclude: Kaliningrad  (UA2)").click();
    h.run();
    assert!(h.query_by_label("Kaliningrad  (UA2)").is_none());
    h.get_by_label("Excluded: 3").click();
    h.run();
    assert!(h.query_by_label("Japan  (JA)").is_none());
    h.get_by_label("Kaliningrad  (UA2)");
    h.get_by_label("Wanted: 1");

    // The switches of the two lists, and a continent.
    h.get_by_label("Exclude: hide the excluded countries and never work them")
        .click();
    h.run();
    h.get_by_label("Europe").click();
    h.run();
    h.get_by_label("Asia").click();
    h.run();
    h.get_by_label("Europe").click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let saved = settings_sent(&sent);
    assert!(saved.filter.exclude && !saved.filter.hunt);
    assert_eq!(saved.filter.excluded, ["UA", "UA9", "UA2"]);
    assert_eq!(saved.filter.wanted, ["JA"]);
    assert_eq!(saved.filter.continents, [Continent::Asia]);

    // Opened again: the ticks are there, and one clicked again goes.
    h.state_mut().apply(&EngineEvent::Settings(saved));
    h.key_press(Key::F2);
    h.run();
    h.get_by_label("Excluded: 3");
    h.get_by_label("Exclude: Kaliningrad  (UA2)").click();
    h.run();
    h.get_by_label("Excluded: 2");

    // With no `cty.dat` there is nothing to tick, and the tab says so; and a hunt for no country
    // yet does nothing, which it says too.
    let (mut h, _) = window(Lang::Uk, &[]);
    h.run();
    h.key_press(Key::F2);
    h.run();
    h.get_by_label("Фільтр країн").click();
    h.run();
    h.get_by_label_contains("Файлу cty.dat немає");
    h.get_by_label("Зняти позначки з показаних");
    h.get_by_label("Виключені: 0");
    assert!(h.query_by_label_contains("нічого не робить").is_none());
    h.get_by_label("Лише потрібні: показувати тільки потрібні країни")
        .click();
    h.run();
    h.get_by_label_contains("нічого не робить");
    h.state_mut().apply(&EngineEvent::Countries(countries));
    h.run();
    assert!(h.query_by_label_contains("Файлу cty.dat немає").is_none());
    h.get_by_label("Потрібна: Japan  (JA)").click();
    h.run();
    h.get_by_label("Потрібні: 1");
    assert!(h.query_by_label_contains("нічого не робить").is_none());
    h.get_by_label("Європа");
}

/// The country filter is switched on the "UaHam" tab too, a click each: the exclusions, the
/// hunt, a continent. The status bar says what it does.
#[test]
fn the_filter_is_switched_on_the_uaham_tab() {
    let mut filtering = settings();
    filtering.filter.exclude = true;
    filtering.filter.excluded = vec!["UA".into(), "UA9".into()];
    filtering.filter.wanted = vec!["JA".into()];
    let (mut h, sent) = window(
        Lang::En,
        &[EngineEvent::Settings(filtering), EngineEvent::Hidden(5)],
    );
    h.run();
    h.get_by_label("Filter: excluding 2 (5 hidden)");
    h.get_by_label("UaHam").click();
    h.run();
    let _ = taken(&sent);
    // What the engine answers a click with is the settings as they are now.
    let click = |h: &mut Harness<'_, Station>, label: &str| {
        h.get_by_label(label).click();
        h.run();
        let saved = settings_sent(&sent);
        h.state_mut().apply(&EngineEvent::Settings(saved.clone()));
        h.run();
        saved.filter
    };
    let filter = click(&mut h, "Hunt (1)");
    assert!(filter.hunt && filter.exclude);
    h.get_by_label("Filter: hunt 1, excluding 2 (5 hidden)");
    let filter = click(&mut h, "EU");
    assert_eq!(filter.continents, [Continent::Europe]);
    let filter = click(&mut h, "AS");
    assert_eq!(filter.continents, [Continent::Europe, Continent::Asia]);
    h.get_by_label("Filter: hunt 1, excluding 2, EU AS (5 hidden)");
    let filter = click(&mut h, "EU");
    assert_eq!(filter.continents, [Continent::Asia]);
    let filter = click(&mut h, "Exclude (2)");
    assert!(filter.hunt && !filter.exclude);
    h.get_by_label("Filter: hunt 1, AS (5 hidden)");
    let filter = click(&mut h, "Hunt (1)");
    let filter = (filter.hunt, filter.exclude, click(&mut h, "AS").continents);
    assert_eq!(filter, (false, false, Vec::new()));
    assert!(h.query_by_label_contains("Filter:").is_none());
}

#[test]
fn the_window_speaks_ukrainian() {
    let mut filtering = settings();
    filtering.filter.hunt = true;
    filtering.filter.wanted = vec![
        "UR".into(),
        "UT".into(),
        "UX".into(),
        "EM".into(),
        "EO".into(),
    ];
    let (mut h, _) = window(
        Lang::Uk,
        &[
            EngineEvent::Settings(filtering),
            EngineEvent::Hidden(12),
            EngineEvent::Qso(qso()),
        ],
    );
    h.run();
    for name in [
        "Прослуховування",
        "Записати QSO",
        "Стоп",
        "Очистити",
        "Дозволити передачу",
        "Припинити передачу",
        "Налаштування тоном",
        "Пот.",
        "Передача в парні/1-ші",
        "Утримувати частоту передачі",
        "Авто CQ",
        "Автовиклик",
        "Полювання",
        "Зберегти",
        "Позивний DX",
        "Локатор DX",
        "Рапорт",
        "Стандартні повідомлення",
        "Наступне Tx1",
        "Активність на діапазоні",
        "Частота прийому",
        "Фільтр: лише потрібні 5 (приховано 12)",
    ] {
        h.get_by_label(name);
    }
    // Over "Band Activity" with the number of a line first.
    h.get_by_label("  № UTC     dB   DT Freq    Повідомлення");
    h.get_by_label("UTC     dB   DT Freq    Повідомлення");
    h.get_by_label("UaHam").click();
    h.run();
    h.get_by_label("Фільтр країн:");
    h.get_by_label("Виключення (0)");
    h.get_by_label("Лише потрібні (5)");
    h.get_by_label("Континенти:");
    h.state_mut().apply(&EngineEvent::Qso(runaway()));
    h.run();
    h.get_by_label("Сторож передачі спрацював");
    // The tabs "Ignore" and "Others" in Ukrainian.
    h.get_by_label("Ігнорувати").click();
    h.run();
    for name in [
        "Ігноровані станції",
        "Ігнорувати автоматично",
        "Додати станцію",
        "Додати до постійного списку",
    ] {
        h.get_by_label(name);
    }
    h.get_by_label("Інше").click();
    h.run();
    for name in [
        "Перемикання режимів",
        "Автовиклик №",
        "Авто-CQ №",
        "Авто-CQ чергувати парні/непарні",
        "Пріоритет:",
    ] {
        h.get_by_label(name);
    }
}

/// The "Log QSO" window: filled with the QSO the engine offers first, another of the session's
/// picked from the list, "Retain" as the settings keep it, a line on how far the exchange went,
/// and no "OK" without a callsign.
#[test]
fn the_log_qso_window_is_filled_with_the_qso() {
    let left = Partner {
        call: "9A5ZD".into(),
        grid: Grid::parse("JN75"),
        rst_sent: Some("-21".into()),
        rst_rcvd: Some("-18".into()),
        // 2026-12-16 20:23:30 UTC.
        started_ms: Some(1_797_452_610_000),
        acked: true,
        rogered: false,
        logged: false,
        site_waiting: false,
        bearing: None,
    };
    let mut kept = settings();
    kept.log_window.keep_tx_power = true;
    kept.log_window.tx_power = "50".into();
    let status = QsoStatus {
        log: vec![k1abc(), left],
        ..qso()
    };
    let (mut h, sent) = window(
        Lang::En,
        &[EngineEvent::Settings(kept), EngineEvent::Qso(status)],
    );
    h.run();
    h.get_by_label("Log QSO").click();
    h.run();
    h.get_by_label("Click OK to confirm the following QSO:");
    let value = |h: &Harness<'static, Station>, name: &str| h.get_by_label(name).value();
    assert_eq!(value(&h, "Call").as_deref(), Some("K1ABC"));
    assert_eq!(value(&h, "Rpt Sent").as_deref(), Some("-10"));
    assert_eq!(value(&h, "Rpt Rcvd").as_deref(), Some(""));
    assert_eq!(value(&h, "Grid").as_deref(), Some("FN42"));
    assert_eq!(value(&h, "Tx power").as_deref(), Some("50"));
    h.get_by_label("The exchange is not complete: their report has not come.");

    // The QSO left before: its reports, its square and its start.
    h.get_by_label("QSOs").click();
    h.run();
    h.get_by_label("9A5ZD  -21 / -18  20:23:30").click();
    h.run();
    assert_eq!(value(&h, "Call").as_deref(), Some("9A5ZD"));
    assert_eq!(value(&h, "Rpt Sent").as_deref(), Some("-21"));
    assert_eq!(value(&h, "Rpt Rcvd").as_deref(), Some("-18"));
    assert_eq!(value(&h, "Grid").as_deref(), Some("JN75"));
    h.get_by_label("The exchange is not complete: we have not confirmed their report.");
    h.get_by_label("Name").click();
    h.run();
    h.get_by_label("Name").type_text("Zdravko");
    h.run();
    h.get_by_label("OK").click();
    h.run();
    let logged = taken(&sent);
    let [EngineCommand::LogQso(e)] = &logged[..] else {
        panic!("{logged:?}");
    };
    assert_eq!(
        (
            e.call.as_str(),
            e.start_ms,
            e.rst_rcvd.as_str(),
            e.name.as_str(),
            e.tx_power.as_str(),
            e.keep_tx_power
        ),
        ("9A5ZD", 1_797_452_610_000, "-18", "Zdravko", "50", true)
    );
    assert!(
        h.query_by_label("Click OK to confirm the following QSO:")
            .is_none()
    );

    // No callsign, no "OK": a warning says why. Esc closes the window, and nothing is logged.
    h.get_by_label("Log QSO").click();
    h.run();
    h.get_by_label("Call").focus();
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.key_press(Key::Backspace);
    h.run();
    h.get_by_label("Warning: DX Call field is empty.");
    assert!(h.get_by_label("OK").accesskit_node().is_disabled());
    h.key_press(Key::Escape);
    h.run();
    assert!(
        h.query_by_label("Click OK to confirm the following QSO:")
            .is_none()
    );
    assert_eq!(taken(&sent), []);
}

/// A recording through the engine itself, as the operator plays it with File → Open.
#[test]
fn a_recording_played_by_the_engine_fills_the_window() {
    let dir = std::env::temp_dir().join(format!("fts-desktop-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (engine, events) = Engine::start(Options {
        config_dir: Some(dir.clone()),
        ..Options::default()
    })
    .unwrap();
    let recording = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../testdata/ft8/ft8_lib/191111_110130.wav");
    engine.send(EngineCommand::Playback {
        files: vec![recording],
        realtime: false,
    });
    let mut h = harness(Station::new(engine, events, Lang::En));
    let heard = |h: &Harness<'_, Station>| {
        h.state()
            .view()
            .band_activity
            .iter()
            .any(|d| d.text == "CQ R7IW LN35")
    };
    let start = Instant::now();
    while !heard(&h) {
        assert!(
            start.elapsed() < Duration::from_secs(120),
            "no CQ R7IW LN35 in {:?}",
            h.state().view().band_activity
        );
        h.step();
        std::thread::sleep(Duration::from_millis(20));
    }
    h.step();
    h.get_by_label_contains("CQ R7IW LN35");
    drop(h);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The window drawn off screen, for a look at it: `FTS_PICTURES=/some/folder cargo test
/// -p ft-station-desktop --test window -- --ignored` leaves `window.png`, `settings.png` (and
/// a picture of each settings tab), `window-uk.png` and more there. It needs a graphics adapter,
/// which CI lacks.
#[test]
#[ignore = "draws pictures for a person to look at: asked for with FTS_PICTURES"]
fn pictures_of_the_window() {
    use fts_engine::highlight::Wanted;
    let Some(dir) = std::env::var_os("FTS_PICTURES").map(PathBuf::from) else {
        return;
    };
    // The colours Default 1 gives them.
    let lit = |rgb: [u8; 3]| Colours {
        foreground: None,
        background: Some(rgb),
    };
    let mut cq = decode(1, "CQ JA1XYZ PM95");
    cq.marks.entity = Some("JA".into());
    cq.marks.country = Some("Japan".into());
    cq.marks.flag = Some("jp".into());
    cq.marks.new_entity = true;
    cq.marks.new_square = true;
    cq.marks.km = Some(8123.0);
    cq.separator = Some("------ 2026-12-04 - 19:41:00 UTC - 40m - FT8 ------".into());
    cq.marks.colours = lit([0xff, 0x00, 0x63]);
    cq.marks.note = Some("AS".into());
    let mut to_me = decode(2, "UR3PKI K1ABC -12");
    to_me.to_me = true;
    to_me.caller = Some("K1ABC".into());
    to_me.rx_window = true;
    to_me.marks.colours = lit([0xff, 0x66, 0x66]);
    // A station waiting in the queue: its mark after the message.
    let mut waiting = decode(9, "UR3PKI DL2XYZ JO62");
    waiting.to_me = true;
    waiting.caller = Some("DL2XYZ".into());
    waiting.rx_window = true;
    waiting.marks.country = Some("Germany".into());
    waiting.marks.flag = Some("de".into());
    waiting.marks.colours = lit([0xff, 0x66, 0x66]);
    let mut worked = decode(3, "CQ DL1ABC JO62");
    worked.marks.worked = true;
    worked.marks.entity = Some("DL".into());
    worked.marks.country = Some("Germany".into());
    worked.marks.flag = Some("de".into());
    worked.marks.km = Some(1532.0);
    worked.marks.colours = lit([0x66, 0xff, 0x66]);
    let mut late = decode(4, "W9XYZ OH3NIV 73");
    late.wave = Wave::Background;
    late.apriori = Some(7);
    late.marks.entity = Some("OH".into());
    late.marks.country = Some("Finland".into());
    late.marks.flag = Some("fi".into());
    late.marks.colours = lit([0x66, 0xff, 0x66]);
    let mut elsewhere = decode(5, "CQ NA W1AW FN31");
    elsewhere.marks.cq_elsewhere = true;
    elsewhere.marks.colours = lit([0x66, 0xff, 0x66]);
    let mut dxcc = decode(6, "CQ EA1ABC IN53");
    dxcc.marks.entity = Some("EA".into());
    dxcc.marks.country = Some("Spain".into());
    dxcc.marks.flag = Some("es".into());
    dxcc.marks.new_entity = true;
    dxcc.marks.new_square = true;
    dxcc.marks.km = Some(2861.0);
    dxcc.marks.colours = lit([0xff, 0x00, 0xff]);
    // "Highlight orange:" and "Highlight blue:".
    dxcc.marks.wanted = vec![
        ("EA1ABC".into(), Wanted::Orange),
        ("IN53".into(), Wanted::Blue),
    ];
    let mut plain = decode(7, "DL2XYZ EA1ABC -08");
    // A name longer than its column, and a flag of a part of a country.
    plain.marks.country = Some("Agalega & St. Brandon".into());
    plain.marks.flag = Some("mu".into());
    plain.apriori = Some(3);
    // Most likely a message nobody sent: an Omani callsign in an Italian square.
    let mut nobody = decode(8, "CQ A45XC JN61");
    nobody.marks.entity = Some("A4".into());
    nobody.marks.country = Some("Oman".into());
    nobody.marks.flag = Some("om".into());
    nobody.marks.doubt = Some(Doubt::Square);
    nobody.marks.held = true;
    let mut filtering = settings();
    filtering.filter.exclude = true;
    filtering.filter.excluded = vec!["UA".into(), "UA9".into(), "UA2".into()];
    filtering.filter.wanted = vec!["KL".into(), "KH8".into()];
    filtering.filter.continents = vec![Continent::NorthAmerica, Continent::Oceania];
    // The head of `cty.dat`'s list by name, and the countries ticked.
    let countries = [
        ("Afghanistan", "YA"),
        ("Agalega & St. Brandon", "3B6"),
        ("Aland Islands", "OH0"),
        ("Alaska", "KL"),
        ("Albania", "ZA"),
        ("Algeria", "7X"),
        ("American Samoa", "KH8"),
        ("Amsterdam & St. Paul Is.", "FT5Z"),
        ("Andaman & Nicobar Is.", "VU4"),
        ("Andorra", "C3"),
        ("Angola", "D2"),
        ("Asiatic Russia", "UA9"),
        ("European Russia", "UA"),
        ("Kaliningrad", "UA2"),
    ]
    .map(|(name, prefix)| Country {
        name: name.into(),
        prefix: prefix.into(),
    });
    let mut events = vec![
        EngineEvent::Settings(filtering),
        EngineEvent::Countries(countries.into()),
        EngineEvent::Hidden(4),
        EngineEvent::Site(site(true, 1)),
        EngineEvent::Listening(Listening::SoundCard),
        EngineEvent::Qso(qso()),
        EngineEvent::Level(AudioLevel {
            rms_db: -32.0,
            peak_db: -14.0,
            clipped: 0.0,
        }),
        EngineEvent::Rig(RigStatus {
            connected: true,
            dial_hz: 14_074_000,
            ptt: true,
            meters: vec![
                Meter {
                    kind: MeterKind::Power,
                    value: Some(0.42),
                },
                Meter {
                    kind: MeterKind::Swr,
                    value: Some(1.7),
                },
                Meter {
                    kind: MeterKind::Alc,
                    value: Some(0.08),
                },
            ],
            ..RigStatus::default()
        }),
    ];
    for d in [
        cq, to_me, worked, late, elsewhere, dxcc, plain, nobody, waiting,
    ] {
        events.push(EngineEvent::Decode(d));
    }
    events.push(EngineEvent::Transmit(Transmission {
        period: 8,
        time: "101515".into(),
        text: "K1ABC UR3PKI R-12".into(),
        freq: 1500,
        on: true,
        simulated: false,
        colours: lit([0xff, 0xff, 0x00]),
    }));
    // A band of noise with three signals in it.
    for line in 0..150u32 {
        let bins = (0..1100u32)
            .map(|b| {
                let noise = 60 + ((b * 7919 + line * 104_729) % 37) as u8;
                let signal = [(420, 17), (520, 17), (700, 17)]
                    .iter()
                    .any(|&(at, w)| b >= at && b < at + w && line % 50 < 42);
                if signal { 215 } else { noise }
            })
            .collect();
        // The stamp of a period, and the spectrum under the waterfall.
        let stamp = (line % 50 == 0).then(|| format!("19:41:{:02}    20m", 15 * (line / 50)));
        let graph = (0..2048)
            .map(|b| {
                if b > 400 && b < 1000 {
                    60 + (b % 37) as u8
                } else {
                    26
                }
            })
            .collect();
        events.push(EngineEvent::Spectrum(SpectrumRow {
            hz_per_bin: 12_000.0 / 4096.0,
            bins,
            graph,
            stamp,
        }));
    }
    let picture = |h: &mut Harness<'_, Station>, name: &str| {
        let image = h.render().expect("a graphics adapter to draw with");
        image.save(dir.join(name)).unwrap();
    };
    events.push(EngineEvent::AlertLog(vec![
        "[20m] 2026-12-04 19:41:00".into(),
        "JA1XYZ      Japan".into(),
        "EA1ABC      Spain".into(),
    ]));
    let (mut h, _) = window(Lang::En, &events);
    h.run();
    picture(&mut h, "window.png");
    h.get_by_label("UaHam").click();
    h.run();
    picture(&mut h, "uaham.png");
    h.get(by().label("Filtering").role(Role::Button)).click();
    h.run();
    picture(&mut h, "filtering.png");
    h.get_by_label("Prefixes").click();
    h.run();
    picture(&mut h, "prefixes.png");
    h.get(by().label("Alerts").role(Role::Button)).click();
    h.run();
    picture(&mut h, "alerts.png");
    h.state_mut().apply(&EngineEvent::HeardBy(heard_by()));
    h.get(by().label("Heard by").role(Role::Button)).click();
    h.run();
    picture(&mut h, "heard-by.png");
    // The tab, not the number of the first line of "Band Activity".
    h.get(by().label("1").role(Role::Button)).click();
    h.run();
    h.get_by_label("Palette").click();
    h.run();
    picture(&mut h, "palette.png");
    h.key_press(Key::Escape);
    h.run();
    // The spectrum under the waterfall, its stamps on the right.
    let mut s = settings();
    s.waterfall.spec_percent = 30;
    s.waterfall.timestamp = Stamp::Right;
    h.state_mut().apply(&EngineEvent::Settings(s.clone()));
    h.run();
    picture(&mut h, "wide-graph.png");
    s.waterfall.spec_percent = 0;
    s.waterfall.timestamp = Stamp::Left;
    h.state_mut().apply(&EngineEvent::Settings(s));
    h.run();
    h.key_press(Key::F2);
    h.run();
    h.run_steps(10);
    picture(&mut h, "settings.png");
    for (tab, name) in [
        ("Radio", "settings-radio.png"),
        ("Audio", "settings-audio.png"),
        ("Tx Macros", "settings-macros.png"),
        ("Reporting", "settings-reporting.png"),
        ("Colors", "settings-colors.png"),
        ("Advanced", "settings-advanced.png"),
        ("Country Filter", "settings-filter.png"),
        ("Award Site", "settings-site.png"),
        ("Language", "settings-language.png"),
        ("Callbook", "settings-callbook.png"),
        ("Automation", "settings-automation.png"),
    ] {
        h.get_by_label(tab).click();
        h.run();
        h.run_steps(5);
        picture(&mut h, name);
    }
    // The settings' "Alerts", named as the main window's tab is.
    h.get_all_by_label("Alerts").last().unwrap().click();
    h.run();
    h.run_steps(5);
    picture(&mut h, "settings-alerts.png");
    // "Select" by "Save Directory": the folder dialog over the settings.
    h.get_by_label("Audio").click();
    h.run();
    h.get_by_label("Select").click();
    h.run();
    h.state_mut().apply(&EngineEvent::Folder(Folder {
        path: "/home/op/.config/ft-station".into(),
        parent: Some("/home/op/.config".into()),
        folders: vec!["save".into(), "logs".into()],
        wavs: vec![],
        places: vec!["/".into(), "/home/op".into()],
    }));
    h.run();
    h.run_steps(5);
    picture(&mut h, "select-folder.png");
    h.key_press(Key::Escape);
    h.run();
    h.key_press(Key::Escape);
    h.run();
    // "Log QSO", in both languages.
    for (lang, name) in [(Lang::En, "log-qso.png"), (Lang::Uk, "log-qso-uk.png")] {
        let (mut h, _) = window(lang, &[EngineEvent::Qso(qso())]);
        h.run();
        let button = if lang == Lang::En {
            "Log QSO"
        } else {
            "Записати QSO"
        };
        h.get_by_label(button).click();
        h.run();
        h.run_steps(5);
        picture(&mut h, name);
    }

    // "Help" > "About", in both languages.
    for (lang, help, about, name) in [
        (Lang::En, "Help", "About FT Station", "about.png"),
        (Lang::Uk, "Довідка", "Про FT Station", "about-uk.png"),
    ] {
        let (mut h, _) = window(lang, &[]);
        h.run();
        h.get_by_label(help).click();
        h.run();
        h.get_by_label(about).click();
        h.run();
        h.run_steps(5);
        picture(&mut h, name);
    }

    // "Radio" with a transceiver of Hamlib's on a serial port, which answers.
    let mut hamlib = settings();
    hamlib.rig.kind = RigKind::Hamlib;
    hamlib.rig.model = 2028;
    hamlib.rig.model_name = "Kenwood TS-480".into();
    hamlib.rig.serial_port = "/dev/ttyUSB0".into();
    hamlib.rig.serial.baud = 115_200;
    hamlib.rig.ptt = PttMethod::Cat;
    let rig = [
        EngineEvent::Settings(hamlib),
        EngineEvent::Rigs(rigs()),
        EngineEvent::Rig(RigStatus {
            connected: true,
            dial_hz: 14_074_000,
            ..RigStatus::default()
        }),
    ];
    for (lang, tab, name) in [
        (Lang::En, "Radio", "settings-radio-hamlib.png"),
        (Lang::Uk, "Трансивер", "settings-radio-hamlib-uk.png"),
    ] {
        let (mut h, _) = window(lang, &rig);
        h.run();
        h.key_press(Key::F2);
        h.run();
        h.get_by_label(tab).click();
        h.run();
        h.run_steps(5);
        picture(&mut h, name);
    }

    let (mut h, _) = window(Lang::Uk, &events);
    h.run();
    h.get_by_label("UaHam").click();
    h.run();
    picture(&mut h, "window-uk.png");
    h.key_press(Key::F2);
    h.run();
    h.get_by_label("Звітування").click();
    h.run();
    h.run_steps(5);
    picture(&mut h, "settings-uk.png");

    // The other languages: the window, and the settings.
    for lang in Lang::ALL {
        let (mut h, _) = window(lang, &events);
        h.run();
        picture(&mut h, &format!("window-{lang:?}.png"));
        h.key_press(Key::F2);
        h.run();
        h.run_steps(5);
        picture(&mut h, &format!("settings-{lang:?}.png"));
    }

    // "Use Dark Style" off: the light look.
    let mut light = events.clone();
    light.push(EngineEvent::Settings(Settings {
        dark_style: false,
        ..settings()
    }));
    let (mut h, _) = window(Lang::Uk, &light);
    h.run();
    picture(&mut h, "window-light.png");
    h.get_by_label("UaHam").click();
    h.run();
    picture(&mut h, "uaham-light.png");
    h.get(by().label("Мене чують").role(Role::Button)).click();
    h.state_mut().apply(&EngineEvent::HeardBy(heard_by()));
    h.run();
    picture(&mut h, "heard-by-light.png");
    h.key_press(Key::F2);
    h.run();
    h.run_steps(5);
    picture(&mut h, "settings-light.png");

    // The tabs "Ignore" and "Others", with mode switching under way.
    let mut switching = qso();
    switching.mode_switch = Some((3, 5));
    let mut others = settings();
    others.mode_switch.enabled = true;
    others.priority = Priority::Farthest;
    events.push(EngineEvent::Qso(switching));
    events.push(EngineEvent::Ignored(vec!["W1AW".into(), "JA1XYZ".into()]));
    events.push(EngineEvent::Settings(others));
    let (mut h, _) = window(Lang::En, &events);
    h.get_by_label("Ignore").click();
    h.run();
    picture(&mut h, "ignore.png");
    h.get_by_label("Others").click();
    h.run();
    picture(&mut h, "others.png");
    let (mut h, _) = window(Lang::Uk, &events);
    h.get_by_label("Ігнорувати").click();
    h.run();
    h.get_by_label_contains("CQ DL1ABC JO62").click_secondary();
    h.run();
    picture(&mut h, "ignore-uk.png");

    // A Hound calling the Fox, in the last minute of its watchdog.
    let mut hound = settings();
    hound.hound = true;
    let mut calling = qso();
    calling.next = Tx::Tx1;
    calling.tx_enabled = true;
    calling.hound_minutes = Some(1);
    events.push(EngineEvent::Settings(hound));
    events.push(EngineEvent::Qso(calling));
    for (lang, name) in [(Lang::En, "hound.png"), (Lang::Uk, "hound-uk.png")] {
        let (mut h, _) = window(lang, &events);
        h.run();
        picture(&mut h, name);
    }
}

/// The menu "Decode": the depth, and FT8's "Enable AP", on from the start, which FT4 has not.
/// After them "AGCc", off from the start, which both modes have.
#[test]
fn the_decode_menu() {
    // The menu's "Decode" is the first of the two: the menu bar comes before the button.
    fn open(h: &mut Harness<'static, Station>) {
        h.get_all_by_label("Decode").next().unwrap().click();
        h.run();
    }
    let (mut h, sent) = window(Lang::En, &[]);
    h.run();
    open(&mut h);
    h.get_by_label("Normal").click();
    h.run();
    open(&mut h);
    assert_eq!(
        h.get_by_label("Enable AP").accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    h.get_by_label("Enable AP").click();
    h.run();
    open(&mut h);
    assert_eq!(
        h.get_by_label("AGCc").accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::False)
    );
    h.get_by_label("AGCc").click();
    h.run();
    let sent = sent.borrow();
    let decoding: Vec<_> = sent
        .iter()
        .filter_map(|c| match c {
            EngineCommand::Settings(s) => Some((s.decoding.depth, s.decoding.ap, s.decoding.agcc)),
            _ => None,
        })
        .collect();
    assert_eq!(
        decoding,
        [
            (Depth::Normal, true, false),
            (Depth::Deep, false, false),
            (Depth::Deep, true, true)
        ]
    );

    let ft4 = Settings {
        mode: Mode::Ft4,
        ..settings()
    };
    let (mut h, _) = window(Lang::Uk, &[EngineEvent::Settings(ft4)]);
    h.run();
    h.get_all_by_label("Декодування").next().unwrap().click();
    h.run();
    assert!(h.query_by_label("Глибокий").is_some());
    assert!(h.query_by_label("Апріорне декодування").is_none());
    assert!(h.query_by_label("AGCc").is_some());
}

/// A recording played at the pace of the air by the engine itself, drawn off screen once its
/// period is decoded: the waterfall it made and the decodes, as the operator sees them. Like
/// [`pictures_of_the_window`], on demand: `playback.png` in `FTS_PICTURES`.
#[test]
#[ignore = "draws a picture for a person to look at: asked for with FTS_PICTURES"]
fn picture_of_a_recording_played() {
    let Some(dir) = std::env::var_os("FTS_PICTURES").map(PathBuf::from) else {
        return;
    };
    let config = dir.join("playback-config");
    std::fs::create_dir_all(&config).unwrap();
    let (engine, events) = Engine::start(Options {
        config_dir: Some(config.clone()),
        ..Options::default()
    })
    .unwrap();
    let recording = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../testdata/ft8/ft8_lib/191111_110130.wav");
    engine.send(EngineCommand::Playback {
        files: vec![recording],
        realtime: true,
    });
    let mut h = harness(Station::new(engine, events, Lang::En));
    let start = Instant::now();
    while !h
        .state()
        .view()
        .band_activity
        .iter()
        .any(|d| d.text == "CQ R7IW LN35")
    {
        assert!(start.elapsed() < Duration::from_secs(60), "nothing decoded");
        h.step();
        std::thread::sleep(Duration::from_millis(50));
    }
    h.run_steps(5);
    let image = h.render().expect("a graphics adapter to draw with");
    image.save(dir.join("playback.png")).unwrap();
    drop(h);
    let _ = std::fs::remove_dir_all(&config);
}
