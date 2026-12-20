// SPDX-License-Identifier: GPL-3.0-only
//! Scenarios: stations on a common band, each with its own automaton, log and filter. What one
//! transmits the others decode in the same period (unless they transmit too), packed and
//! unpacked by `mfsk-core` as on the air.

use std::ops::Range;

use super::*;
use crate::Mode;
use crate::adif::Worked;
use crate::cty::Cty;
use crate::cty::tests::EXCERPT;
use crate::filter::CountryFilter;
use crate::highlight::Highlighting;
use crate::ignore::IgnoreList;
use crate::marks::{Doubt, Marker};
use crate::message::tests::over_the_air;

struct Station {
    machine: QsoStateMachine,
    worked: Worked,
    filter: CountryFilter,
    /// What "Auto ignore" put on the ignore list.
    ignored: IgnoreList,
    log: Vec<Contact>,
    halts: usize,
    /// The turns mode switching gave.
    turns: Vec<Automation>,
    /// The signal of everyone else here, dB.
    hears_at: i32,
}

impl Station {
    fn new(call: &str, grid: &str, automation: Automation, hears_at: i32) -> Self {
        let mut settings = Settings::new(call, Grid::parse(grid));
        settings.automation = automation;
        Station {
            machine: QsoStateMachine::new(settings),
            worked: Worked::default(),
            filter: CountryFilter::default(),
            ignored: IgnoreList::default(),
            log: Vec::new(),
            halts: 0,
            turns: Vec::new(),
            hears_at,
        }
    }

    fn call(&self) -> &str {
        &self.machine.settings().my_call
    }

    fn operator(&mut self, command: Command) {
        let actions = self.machine.handle(Event::Operator(command));
        self.take(actions, None);
    }

    /// Carry out the actions; the text to transmit, if one is among them.
    fn take(&mut self, actions: Vec<Action>, cty: Option<&Cty>) -> Option<String> {
        let mut text = None;
        for action in actions {
            match action {
                Action::Transmit { text: t, .. } => text = Some(t),
                Action::Halt => self.halts += 1,
                Action::Log(contact) => {
                    if let Some(cty) = cty {
                        self.worked
                            .add(&contact.call, contact.grid, "20m", "FT8", cty);
                    }
                    self.log.push(contact);
                }
                Action::Ignore(call) => {
                    self.ignored.add(&call);
                }
                Action::Turn(automation) => self.turns.push(automation),
            }
        }
        text
    }
}

struct Air {
    cty: Cty,
    stations: Vec<Station>,
    /// What went out: period, sender, text.
    said: Vec<(u64, String, String)>,
}

impl Air {
    fn new(stations: Vec<Station>) -> Self {
        Air {
            cty: Cty::parse(EXCERPT).unwrap(),
            stations,
            said: Vec::new(),
        }
    }

    /// Play `periods`. `lost(period, sender, receiver)` keeps a transmission from a receiver.
    fn run(&mut self, periods: Range<u64>, lost: impl Fn(u64, &str, &str) -> bool) {
        for period in periods {
            let mut sent = Vec::new();
            for s in &mut self.stations {
                let actions = s.machine.handle(Event::Slot { period });
                sent.push(s.take(actions, Some(&self.cty)));
            }
            let calls: Vec<String> = self.stations.iter().map(|s| s.call().to_string()).collect();
            for (call, text) in calls.iter().zip(&sent) {
                if let Some(text) = text {
                    self.said.push((period, call.clone(), text.clone()));
                }
            }
            for (i, s) in self.stations.iter_mut().enumerate() {
                if sent[i].is_some() {
                    continue;
                }
                let highlighting = Highlighting::default();
                let marker = Marker {
                    cty: &self.cty,
                    worked: &s.worked,
                    filter: &s.filter,
                    ignored: &s.ignored,
                    my_call: &s.machine.settings().my_call,
                    my_grid: s.machine.settings().my_grid,
                    band: "20m",
                    mode: Mode::Ft8,
                    highlighting: &highlighting,
                    principal_prefix: false,
                };
                let mut heard = Vec::new();
                for (j, text) in sent.iter().enumerate() {
                    let Some(text) = text else { continue };
                    if j == i || lost(period, &calls[j], &calls[i]) {
                        continue;
                    }
                    // Free text is shown, and the automaton never sees it.
                    let Some(message) = over_the_air(text) else {
                        continue;
                    };
                    let marks = marker.marks(&message);
                    heard.push(Heard {
                        message,
                        snr: s.hears_at,
                        marks,
                    });
                }
                let actions = s.machine.handle(Event::Decodes {
                    period,
                    heard,
                    under_way: None,
                });
                s.take(actions, Some(&self.cty));
            }
        }
    }

    fn said_from(&self, from: u64) -> Vec<(u64, &str, &str)> {
        self.said
            .iter()
            .filter(|(p, _, _)| *p >= from)
            .map(|(p, c, t)| (*p, c.as_str(), t.as_str()))
            .collect()
    }
}

fn no_loss(_: u64, _: &str, _: &str) -> bool {
    false
}

fn contact(call: &str, grid: &str, sent: &str, rcvd: &str, first: u64, last: u64) -> Contact {
    Contact {
        call: call.into(),
        grid: Grid::parse(grid),
        rst_sent: sent.into(),
        rst_rcvd: rcvd.into(),
        first,
        last,
    }
}

/// UR3PKI calling CQ in the even periods and K1ABC calling whoever calls CQ; both allowed to
/// transmit.
fn cq_and_caller() -> Air {
    let mut a = Station::new("UR3PKI", "KN29", Automation::AutoCq, -12);
    let mut b = Station::new("K1ABC", "FN42", Automation::AutoCall, -15);
    a.operator(Command::EnableTx);
    b.operator(Command::EnableTx);
    Air::new(vec![a, b])
}

const QSO: [(u64, &str, &str); 7] = [
    (0, "UR3PKI", "CQ UR3PKI KN29"),
    (1, "K1ABC", "UR3PKI K1ABC FN42"),
    (2, "UR3PKI", "K1ABC UR3PKI -12"),
    (3, "K1ABC", "UR3PKI K1ABC R-15"),
    (4, "UR3PKI", "K1ABC UR3PKI RR73"),
    (5, "K1ABC", "UR3PKI K1ABC 73"),
    (6, "UR3PKI", "CQ UR3PKI KN29"),
];

#[test]
fn a_qso_runs_to_the_log_on_both_sides() {
    let mut air = cq_and_caller();
    air.run(0..10, no_loss);
    // K1ABC has worked UR3PKI and does not call it again; UR3PKI goes on calling CQ.
    let mut expected = QSO.to_vec();
    expected.extend([(8, "UR3PKI", "CQ UR3PKI KN29")]);
    assert_eq!(air.said_from(0), expected);
    assert_eq!(
        air.stations[0].log,
        [contact("K1ABC", "FN42", "-12", "-15", 1, 4)]
    );
    assert_eq!(
        air.stations[1].log,
        [contact("UR3PKI", "KN29", "-15", "-12", 1, 4)]
    );
}

#[test]
fn a_manual_qso_ends_with_the_permission_gone() {
    let a = {
        let mut a = Station::new("UR3PKI", "KN29", Automation::AutoCq, -12);
        a.operator(Command::EnableTx);
        a
    };
    let b = Station::new("K1ABC", "FN42", Automation::Manual, -15);
    let mut air = Air::new(vec![a, b]);
    air.run(0..1, no_loss);
    // The operator of K1ABC double-clicks the CQ and allows transmitting.
    let cq = Heard {
        message: over_the_air("CQ UR3PKI KN29").unwrap(),
        snr: -15,
        marks: Marks::default(),
    };
    air.stations[1].operator(Command::Call {
        heard: cq.into(),
        period: 0,
    });
    air.stations[1].operator(Command::EnableTx);
    air.run(1..12, no_loss);
    let expected: Vec<_> = QSO
        .into_iter()
        .chain([
            (8, "UR3PKI", "CQ UR3PKI KN29"),
            (10, "UR3PKI", "CQ UR3PKI KN29"),
        ])
        .collect();
    assert_eq!(air.said_from(0), expected);
    assert_eq!(
        air.stations[1].log,
        [contact("UR3PKI", "KN29", "-15", "-12", 1, 4)]
    );
    let b = &air.stations[1].machine;
    assert!(!b.tx_enabled());
    assert_eq!(b.next(), Tx::Tx6);
    assert!(b.partner().is_none());
}

/// WSJT-X's `set_dateTimeQSO`: the QSO starts with the call that was answered, however long the
/// station was called before ("might have sat on msg1 for a while"). Tx2 and Tx3 sent again leave
/// it where it was, and Tx1 picked again starts it afresh.
#[test]
fn a_qso_starts_with_the_call_that_was_answered() {
    let mut air = cq_and_caller();
    // K1ABC's first two calls are lost, and then UR3PKI's first report.
    air.run(0..16, |period, _, _| matches!(period, 1 | 3 | 6));
    assert_eq!(
        air.said_from(5),
        [
            (5, "K1ABC", "UR3PKI K1ABC FN42"),
            (6, "UR3PKI", "K1ABC UR3PKI -12"),
            (7, "K1ABC", "UR3PKI K1ABC FN42"),
            (8, "UR3PKI", "K1ABC UR3PKI -12"),
            (9, "K1ABC", "UR3PKI K1ABC R-15"),
            (10, "UR3PKI", "K1ABC UR3PKI RR73"),
            (11, "K1ABC", "UR3PKI K1ABC 73"),
            (12, "UR3PKI", "CQ UR3PKI KN29"),
            (14, "UR3PKI", "CQ UR3PKI KN29"),
        ]
    );
    // UR3PKI: the call of period 5 its first report answered. K1ABC: its call of period 7, the
    // one the report it heard answered.
    assert_eq!(
        air.stations[0].log,
        [contact("K1ABC", "FN42", "-12", "-15", 5, 10)]
    );
    assert_eq!(
        air.stations[1].log,
        [contact("UR3PKI", "KN29", "-15", "-12", 7, 10)]
    );

    // The operator goes back to Tx1 and the report comes again: the QSO starts afresh.
    let mut m = ur3pki();
    operator(
        &mut m,
        Command::Call {
            heard: heard("CQ K1ABC FN42", -15).into(),
            period: 0,
        },
    );
    operator(&mut m, Command::EnableTx);
    m.handle(Event::Slot { period: 1 });
    decodes(&mut m, 2, &[("UR3PKI K1ABC -12", -15)]);
    operator(&mut m, Command::Select(Tx::Tx1));
    for period in [3, 5] {
        assert_eq!(
            m.handle(Event::Slot { period }),
            [transmit(period, "K1ABC UR3PKI KN29")]
        );
    }
    decodes(&mut m, 6, &[("UR3PKI K1ABC -12", -15)]);
    m.handle(Event::Slot { period: 7 });
    let done = decodes(&mut m, 8, &[("UR3PKI K1ABC RR73", -15)]);
    assert_eq!(
        done,
        [Action::Log(contact("K1ABC", "FN42", "-15", "-12", 5, 8))]
    );
}

#[test]
fn a_lost_rr73_is_sent_again() {
    let mut air = cq_and_caller();
    air.run(0..9, |period, from, _| period == 4 && from == "UR3PKI");
    assert_eq!(
        air.said_from(0),
        [
            (0, "UR3PKI", "CQ UR3PKI KN29"),
            (1, "K1ABC", "UR3PKI K1ABC FN42"),
            (2, "UR3PKI", "K1ABC UR3PKI -12"),
            (3, "K1ABC", "UR3PKI K1ABC R-15"),
            (4, "UR3PKI", "K1ABC UR3PKI RR73"),
            (5, "K1ABC", "UR3PKI K1ABC R-15"),
            (6, "UR3PKI", "K1ABC UR3PKI RR73"),
            (7, "K1ABC", "UR3PKI K1ABC 73"),
            (8, "UR3PKI", "CQ UR3PKI KN29"),
        ]
    );
    // Each side logs once.
    assert_eq!(
        air.stations[0].log,
        [contact("K1ABC", "FN42", "-12", "-15", 1, 4)]
    );
    assert_eq!(
        air.stations[1].log,
        [contact("UR3PKI", "KN29", "-15", "-12", 1, 6)]
    );
}

#[test]
fn a_lost_report_is_sent_again() {
    let mut air = cq_and_caller();
    air.run(0..9, |period, from, _| period == 3 && from == "K1ABC");
    assert_eq!(
        air.said_from(3),
        [
            (3, "K1ABC", "UR3PKI K1ABC R-15"),
            (4, "UR3PKI", "K1ABC UR3PKI -12"),
            (5, "K1ABC", "UR3PKI K1ABC R-15"),
            (6, "UR3PKI", "K1ABC UR3PKI RR73"),
            (7, "K1ABC", "UR3PKI K1ABC 73"),
            (8, "UR3PKI", "CQ UR3PKI KN29"),
        ]
    );
    assert_eq!(
        air.stations[0].log,
        [contact("K1ABC", "FN42", "-12", "-15", 1, 6)]
    );
    assert_eq!(
        air.stations[1].log,
        [contact("UR3PKI", "KN29", "-15", "-12", 1, 6)]
    );
}

#[test]
fn the_rr73_goes_again_after_the_cq_has_resumed() {
    // UR3PKI hears nothing back for its RR73 and calls CQ; then K1ABC's R-report gets through.
    let mut air = cq_and_caller();
    air.run(0..11, |period, from, _| {
        (period == 4 && from == "UR3PKI") || (period == 5 && from == "K1ABC")
    });
    assert_eq!(
        air.said_from(4),
        [
            (4, "UR3PKI", "K1ABC UR3PKI RR73"),
            (5, "K1ABC", "UR3PKI K1ABC R-15"),
            (6, "UR3PKI", "CQ UR3PKI KN29"),
            (7, "K1ABC", "UR3PKI K1ABC R-15"),
            (8, "UR3PKI", "K1ABC UR3PKI RR73"),
            (9, "K1ABC", "UR3PKI K1ABC 73"),
            (10, "UR3PKI", "CQ UR3PKI KN29"),
        ]
    );
    assert_eq!(air.stations[0].log.len(), 1);
    assert_eq!(
        air.stations[1].log,
        [contact("UR3PKI", "KN29", "-15", "-12", 1, 8)]
    );
}

#[test]
fn a_station_that_never_hears_us_is_called_four_times() {
    let mut air = cq_and_caller();
    air.run(0..16, |_, from, _| from == "K1ABC");
    let calls: Vec<u64> = air
        .said_from(0)
        .into_iter()
        .filter(|(_, from, _)| *from == "K1ABC")
        .map(|(period, _, text)| {
            assert_eq!(text, "UR3PKI K1ABC FN42");
            period
        })
        .collect();
    assert_eq!(calls, [1, 3, 5, 7]);
    let cqs = air
        .said_from(0)
        .iter()
        .filter(|(_, from, _)| *from == "UR3PKI")
        .count();
    assert_eq!(cqs, 8);
    assert!(air.stations.iter().all(|s| s.log.is_empty()));
    // Auto-call left the station and goes on listening.
    let b = &air.stations[1].machine;
    assert!(b.tx_enabled() && b.partner().is_none());
}

/// K1ABC's country excluded, and a hunt for another that hides it.
fn filters_hiding_k1abc() -> [CountryFilter; 2] {
    let filter = CountryFilter::default;
    [filter().excluding(["K"]), filter().hunting(["JA"])]
}

#[test]
fn a_hidden_station_calling_the_cq_gets_no_answer() {
    for filter in filters_hiding_k1abc() {
        a_station_calling_the_cq_gets_no_answer(filter);
    }
}

fn a_station_calling_the_cq_gets_no_answer(filter: CountryFilter) {
    let mut air = cq_and_caller();
    air.stations[0].filter = filter;
    air.run(0..10, no_loss);
    // A call with a square, then, after a double-click on the CQ, a bare report.
    let cq = Heard {
        message: over_the_air("CQ UR3PKI KN29").unwrap(),
        snr: -15,
        marks: Marks::default(),
    };
    air.stations[1].operator(Command::Call {
        heard: cq.into(),
        period: 10,
    });
    air.stations[1].operator(Command::Select(Tx::Tx2));
    air.run(10..16, no_loss);
    let said = air.said_from(0);
    assert!(said.iter().any(|(_, _, text)| *text == "UR3PKI K1ABC FN42"));
    assert!(said.iter().any(|(_, _, text)| *text == "UR3PKI K1ABC -15"));
    for (_, from, text) in &said {
        if *from == "UR3PKI" {
            assert_eq!(*text, "CQ UR3PKI KN29");
        }
    }
    assert!(air.stations.iter().all(|s| s.log.is_empty()));
}

/// The station just worked asks for the RR73 again, which a station not hidden gets
/// (`the_rr73_goes_again_after_the_cq_has_resumed`), and then starts over with a bare report.
/// Since its QSO the country filter hides it. A hunt for another country lets that QSO be
/// finished and starts no new one; a station of a country excluded since is answered neither
/// time.
#[test]
fn a_station_hidden_since_its_qso_starts_no_new_one() {
    let [excluding, hunting] = filters_hiding_k1abc();
    assert!(the_rr73_goes_again(hunting));
    assert!(!the_rr73_goes_again(excluding));
}

/// Whether the station just worked gets its RR73 again with `filter` set since that QSO, which
/// took the first seven periods. Nothing else goes out to it either way.
fn the_rr73_goes_again(filter: CountryFilter) -> bool {
    // wsjt-z/.uaham/CHANGELOG.md: the partner shortcut answered a filtered station that came
    // back with a bare report while the CQ went on.
    let mut air = cq_and_caller();
    air.run(0..7, no_loss);
    air.stations[0].filter = filter;
    let cq = Heard {
        message: over_the_air("CQ UR3PKI KN29").unwrap(),
        snr: -15,
        marks: Marks::default(),
    };
    air.stations[1].operator(Command::Call {
        heard: cq.clone().into(),
        period: 6,
    });
    air.stations[1].operator(Command::Select(Tx::Tx3));
    air.stations[1].operator(Command::EnableTx);
    air.run(7..8, no_loss);
    air.stations[1].operator(Command::Stop);
    air.run(8..10, no_loss);
    air.stations[1].operator(Command::Call {
        heard: cq.into(),
        period: 10,
    });
    air.stations[1].operator(Command::Select(Tx::Tx2));
    air.stations[1].operator(Command::EnableTx);
    air.run(10..16, no_loss);
    let said = air.said_from(7);
    assert!(said.contains(&(7, "K1ABC", "UR3PKI K1ABC R-15")));
    assert!(said.contains(&(11, "K1ABC", "UR3PKI K1ABC -15")));
    for (period, from, text) in &said {
        if *from == "UR3PKI" && *period != 8 {
            assert_eq!(*text, "CQ UR3PKI KN29", "{period}");
        }
    }
    assert_eq!(air.stations[0].log.len(), 1, "the QSO made before");
    assert!(air.stations[0].machine.partner().is_none());
    said.contains(&(8, "UR3PKI", "K1ABC UR3PKI RR73"))
}

/// A decode a hunt or the continents hide, as the engine marks it.
fn hidden(text: &str) -> Heard {
    Heard {
        marks: Marks {
            hidden: true,
            ..Marks::default()
        },
        ..heard(text, -12)
    }
}

/// A decode of a station of an excluded country, as the engine marks it.
fn excluded(text: &str) -> Heard {
    Heard {
        marks: Marks {
            hidden: true,
            excluded: true,
            ..Marks::default()
        },
        ..heard(text, -12)
    }
}

/// What the station sends and logs in the six periods after `heard` came in three of them,
/// transmitting allowed and "Treat 73's as CQ" on; and the machine as that left it.
fn answers(automation: Automation, heard: &Heard) -> (Vec<String>, QsoStateMachine) {
    let mut s = Settings::new("UR3PKI", Grid::parse("KN29"));
    s.automation = automation;
    s.treat_73 = true;
    let mut m = QsoStateMachine::new(s);
    operator(&mut m, Command::EnableTx);
    let mut out = Vec::new();
    for period in 1..7 {
        let heard = match period % 2 {
            1 => vec![heard.clone()],
            _ => Vec::new(),
        };
        let mut actions = m.handle(Event::Decodes {
            period,
            heard,
            under_way: None,
        });
        actions.extend(m.handle(Event::Slot { period: period + 1 }));
        for action in actions {
            match action {
                Action::Transmit { text, .. } => out.push(text),
                Action::Log(contact) => out.push(format!("logged {}", contact.call)),
                Action::Halt | Action::Ignore(_) | Action::Turn(_) => {}
            }
        }
    }
    (out, m)
}

/// A station the country filter hides sends what it likes, wherever in an exchange it belongs: a
/// call, a report with no call before it, a roger, an RR73 or a 73 out of nowhere, a sign-off to
/// another, a Fox's message. In no mode does anything go out to it, and no QSO starts.
#[test]
fn whatever_a_hidden_station_sends_nothing_goes_to_it() {
    let modes = [Automation::Manual, Automation::AutoCq, Automation::AutoCall];
    for automation in modes {
        for text in [
            "CQ RA3XYZ KO85",
            "UR3PKI RA3XYZ KO85",
            "UR3PKI RA3XYZ -12",
            "UR3PKI RA3XYZ R-12",
            "UR3PKI RA3XYZ RRR",
            "UR3PKI RA3XYZ RR73",
            "UR3PKI RA3XYZ 73",
            "K1ABC RA3XYZ RR73",
            "K1ABC RA3XYZ 73",
            "UR3PKI RR73; K1ABC <RA3XYZ> -08",
            "K1ABC RR73; UR3PKI <RA3XYZ> -08",
        ] {
            for heard in [hidden(text), excluded(text)] {
                let (out, m) = answers(automation, &heard);
                assert!(
                    out.iter().all(|sent| sent == "CQ UR3PKI KN29"),
                    "{automation:?}, {text}: {out:?}"
                );
                assert!(m.partner().is_none(), "{automation:?}, {text}");
            }
        }
        // The same from a station the filter lets through: its call and its report are answered.
        for (text, answer) in [
            ("UR3PKI RA3XYZ KO85", "RA3XYZ UR3PKI -12"),
            ("UR3PKI RA3XYZ -12", "RA3XYZ UR3PKI R-12"),
        ] {
            let (out, _) = answers(automation, &heard(text, -12));
            assert!(out.iter().any(|sent| sent == answer), "{text}: {out:?}");
        }
    }
    // And auto-call calls who calls CQ or signs off with another.
    for text in ["CQ RA3XYZ KO85", "K1ABC RA3XYZ RR73", "K1ABC RA3XYZ 73"] {
        let (out, _) = answers(Automation::AutoCall, &heard(text, -12));
        let called = out.iter().any(|sent| sent == "RA3XYZ UR3PKI KN29");
        assert!(called, "{text}: {out:?}");
    }
}

/// No QSO moves on by a decode of an excluded station. The engine leaves no such station for the
/// partner; were one there, as the Fox a Hound calls or the station of a QSO the exclusion came
/// into, its report, roger and sign-off change nothing, and nothing is logged. A partner that
/// only a hunt or the continents hide is worked to the end.
#[test]
fn an_excluded_message_moves_no_qso_on() {
    let coming = |m: &mut QsoStateMachine, period: u64, heard: Heard| {
        m.handle(Event::Decodes {
            period,
            heard: vec![heard],
            under_way: None,
        })
    };
    for text in [
        "UR3PKI RA3XYZ KO85",
        "UR3PKI RA3XYZ -12",
        "UR3PKI RA3XYZ R-12",
        "UR3PKI RA3XYZ RR73",
        "UR3PKI RA3XYZ 73",
        "K1ABC RR73; UR3PKI <RA3XYZ> -08",
    ] {
        for mut m in [ur3pki(), hound()] {
            operator(&mut m, Command::DxCall("RA3XYZ".into()));
            operator(&mut m, Command::EnableTx);
            m.handle(Event::Slot { period: 1 });
            let before = (m.next(), m.partner().cloned());
            assert_eq!(coming(&mut m, 2, excluded(text)), [], "{text}");
            assert_eq!((m.next(), m.partner().cloned()), before, "{text}");
        }
    }
    // Where a roger completes the QSO: our report went out, theirs comes with the roger.
    let log = |roger: Heard| {
        let mut m = ur3pki();
        operator(&mut m, Command::DxCall("RA3XYZ".into()));
        operator(&mut m, Command::Select(Tx::Tx2));
        operator(&mut m, Command::EnableTx);
        m.handle(Event::Slot { period: 0 });
        let mut actions = coming(&mut m, 1, roger);
        actions.extend(m.handle(Event::Slot { period: 2 }));
        (actions, m.next())
    };
    for roger in [
        heard("UR3PKI RA3XYZ R-12", -9),
        hidden("UR3PKI RA3XYZ R-12"),
    ] {
        let (actions, next) = log(roger);
        assert!(matches!(
            actions[..],
            [Action::Transmit { .. }, Action::Log(_)]
        ));
        assert_eq!(next, Tx::Tx4);
    }
    let (actions, next) = log(excluded("UR3PKI RA3XYZ R-12"));
    assert_eq!(actions, [transmit(2, "RA3XYZ UR3PKI -15")]);
    assert_eq!(next, Tx::Tx2);
}

#[test]
fn the_operator_stops_in_the_middle_of_a_qso() {
    let mut air = cq_and_caller();
    air.run(0..3, no_loss);
    air.stations[0].operator(Command::Stop);
    assert_eq!(air.stations[0].halts, 1);
    air.run(3..9, no_loss);
    assert_eq!(
        air.said_from(3),
        [
            (3, "K1ABC", "UR3PKI K1ABC R-15"),
            (5, "K1ABC", "UR3PKI K1ABC R-15"),
            (7, "K1ABC", "UR3PKI K1ABC R-15"),
        ]
    );
    assert!(air.stations.iter().all(|s| s.log.is_empty()));
    // Nothing but the operator gives the permission back: not the station calling, not a mode.
    air.stations[0].operator(Command::Automation(Automation::AutoCq));
    air.stations[0].operator(Command::TxFirst(true));
    air.run(9..10, no_loss);
    assert!(!air.stations[0].machine.tx_enabled());
    // The QSO is still there to be taken up again.
    air.stations[0].operator(Command::EnableTx);
    air.run(10..13, no_loss);
    assert_eq!(
        air.said_from(9),
        [
            (9, "K1ABC", "UR3PKI K1ABC R-15"),
            (10, "UR3PKI", "K1ABC UR3PKI RR73"),
            (11, "K1ABC", "UR3PKI K1ABC 73"),
            (12, "UR3PKI", "CQ UR3PKI KN29"),
        ]
    );
    assert_eq!(
        air.stations[0].log,
        [contact("K1ABC", "FN42", "-12", "-15", 1, 10)]
    );
    assert_eq!(
        air.stations[1].log,
        [contact("UR3PKI", "KN29", "-15", "-12", 1, 10)]
    );
}

#[test]
fn nothing_goes_out_until_the_operator_allows_it() {
    let mut settings = Settings::new("UR3PKI", Grid::parse("KN29"));
    settings.automation = Automation::AutoCq;
    let mut m = QsoStateMachine::new(settings);
    let caller = Heard {
        message: over_the_air("UR3PKI K1ABC FN42").unwrap(),
        snr: -10,
        marks: Marks::default(),
    };
    assert!(m.handle(Event::Slot { period: 0 }).is_empty());
    m.handle(Event::Decodes {
        period: 1,
        heard: vec![caller],
        under_way: None,
    });
    m.handle(Event::Operator(Command::Automation(Automation::AutoCq)));
    assert!(m.handle(Event::Slot { period: 2 }).is_empty());
    assert!(!m.tx_enabled());
    m.handle(Event::Operator(Command::EnableTx));
    assert_eq!(
        m.handle(Event::Slot { period: 4 }),
        [Action::Transmit {
            period: 4,
            text: "CQ UR3PKI KN29".into()
        }]
    );
    assert_eq!(m.handle(Event::Operator(Command::Stop)), [Action::Halt]);
    assert!(m.handle(Event::Slot { period: 6 }).is_empty());
}

/// The station auto-call calls when these CQs are heard.
fn called(heard: Vec<Heard>) -> String {
    called_by(Priority::default(), heard)
}

fn called_by(priority: Priority, heard: Vec<Heard>) -> String {
    let mut settings = Settings::new("UR3PKI", Grid::parse("KN29"));
    settings.automation = Automation::AutoCall;
    settings.priority = priority;
    let mut m = QsoStateMachine::new(settings);
    m.handle(Event::Operator(Command::EnableTx));
    m.handle(Event::Decodes {
        period: 0,
        heard,
        under_way: None,
    });
    match &m.handle(Event::Slot { period: 1 })[..] {
        [Action::Transmit { text, .. }] => text.split(' ').next().unwrap().to_string(),
        other => format!("{other:?}"),
    }
}

fn cq(call: &str, snr: i32, marks: Marks) -> Heard {
    Heard {
        message: over_the_air(&format!("CQ {call}")).unwrap(),
        snr,
        marks,
    }
}

/// WSJT-Z's "Treat 73's as CQ": auto-call calls a station that has just signed off with another
/// as it calls a CQ, with Tx1 in the next period; not without the box, not one that signs off
/// with me, not one worked before.
#[test]
fn auto_call_calls_who_signed_off_with_treat_73s_as_cq() {
    let sent = |treat_73: bool, text: &str, marks: Marks| {
        let mut settings = Settings::new("UR3PKI", Grid::parse("KN29"));
        settings.automation = Automation::AutoCall;
        settings.treat_73 = treat_73;
        let mut m = QsoStateMachine::new(settings);
        m.handle(Event::Operator(Command::EnableTx));
        let message = over_the_air(text).unwrap();
        let heard = vec![Heard {
            message,
            snr: -10,
            marks,
        }];
        m.handle(Event::Decodes {
            period: 0,
            heard,
            under_way: None,
        });
        m.handle(Event::Slot { period: 1 })
    };
    let calls = [Action::Transmit {
        period: 1,
        text: "DL1ABC UR3PKI KN29".into(),
    }];
    assert_eq!(sent(true, "K1ABC DL1ABC RR73", Marks::default()), calls);
    assert_eq!(sent(true, "K1ABC DL1ABC 73", Marks::default()), calls);
    assert_eq!(sent(false, "K1ABC DL1ABC RR73", Marks::default()), []);
    assert_eq!(sent(true, "K1ABC DL1ABC -10", Marks::default()), []);
    assert_eq!(sent(true, "UR3PKI DL1ABC RR73", Marks::default()), []);
    let worked = Marks {
        worked: true,
        ..Marks::default()
    };
    assert_eq!(sent(true, "K1ABC DL1ABC RR73", worked), []);
}

#[test]
fn auto_call_goes_by_country_square_distance_signal() {
    let new_entity = Marks {
        new_entity: true,
        ..Marks::default()
    };
    let new_square = Marks {
        new_square: true,
        km: Some(15_000.0),
        ..Marks::default()
    };
    let far = Marks {
        km: Some(9_000.0),
        ..Marks::default()
    };
    let near = Marks {
        km: Some(500.0),
        ..Marks::default()
    };
    assert_eq!(
        called(vec![
            cq("K1ABC", 10, new_square.clone()),
            cq("JA1XYZ", -20, new_entity.clone())
        ]),
        "JA1XYZ"
    );
    assert_eq!(
        called(vec![
            cq("K1ABC", 10, far.clone()),
            cq("W1AW", -20, new_square)
        ]),
        "W1AW"
    );
    assert_eq!(
        called(vec![
            cq("K1ABC", 10, near.clone()),
            cq("W1AW", -20, far.clone())
        ]),
        "W1AW"
    );
    assert_eq!(
        called(vec![
            cq("K1ABC", -20, near.clone()),
            cq("W1AW", 10, near.clone())
        ]),
        "W1AW"
    );
    // Of equals, the first decoded.
    assert_eq!(
        called(vec![
            cq("K1ABC", 0, near.clone()),
            cq("W1AW", 0, near.clone())
        ]),
        "K1ABC"
    );
    // Hidden, worked, a CQ for others: never called, however good.
    for skip in [
        Marks {
            hidden: true,
            ..new_entity.clone()
        },
        Marks {
            worked: true,
            ..new_entity.clone()
        },
        Marks {
            cq_elsewhere: true,
            ..new_entity.clone()
        },
    ] {
        assert_eq!(
            called(vec![cq("JA1XYZ", 10, skip), cq("W1AW", -20, near.clone())]),
            "W1AW"
        );
    }
    // A station calling us comes before every CQ.
    let caller = Heard {
        message: over_the_air("UR3PKI W1AW FN31").unwrap(),
        snr: -20,
        marks: near,
    };
    assert_eq!(called(vec![cq("JA1XYZ", 10, new_entity), caller]), "W1AW");
}

/// WSJT-Z's "Priority": the latest CQ decoded, the strongest, the farthest; of equals the first.
/// Whatever the order, the filter, the ignore list and the log come first.
#[test]
fn auto_call_can_go_by_wsjtzs_priority() {
    let at = |km: f64| Marks {
        km: Some(km),
        ..Marks::default()
    };
    let heard = || {
        vec![
            cq(
                "K1ABC",
                -5,
                Marks {
                    new_entity: true,
                    ..at(7000.0)
                },
            ),
            cq("JA1XYZ", -15, at(8500.0)),
            cq("DL1ABC", 3, at(1500.0)),
            cq("W1AW", -20, Marks::default()),
        ]
    };
    assert_eq!(called_by(Priority::NewCountry, heard()), "K1ABC");
    assert_eq!(called_by(Priority::LastDecoded, heard()), "W1AW");
    assert_eq!(called_by(Priority::Strongest, heard()), "DL1ABC");
    assert_eq!(called_by(Priority::Farthest, heard()), "JA1XYZ");
    let even = || vec![cq("K1ABC", 0, at(900.0)), cq("W1AW", 0, at(900.0))];
    assert_eq!(called_by(Priority::Strongest, even()), "K1ABC");
    assert_eq!(called_by(Priority::Farthest, even()), "K1ABC");
    for priority in [
        Priority::LastDecoded,
        Priority::Strongest,
        Priority::Farthest,
    ] {
        let mut heard = heard();
        for h in &mut heard[1..] {
            h.marks.ignored = true;
        }
        assert_eq!(called_by(priority, heard), "K1ABC", "{priority:?}");
    }
}

/// WSJT-Z's filtering: Auto Call calls no station filtered, and answers none that calls us when
/// the engine leaves the mark on it ("Apply filtering to stations calling us"). With "Prefer" a CQ
/// to a target listed goes before any other, by the priority among such.
#[test]
fn auto_call_calls_no_station_filtered_and_one_preferred_first() {
    let filtered = Marks {
        filtered: true,
        new_entity: true,
        ..Marks::default()
    };
    let other = || cq("W1AW", -20, Marks::default());
    assert_eq!(
        called(vec![cq("K1ABC", 10, filtered.clone()), other()]),
        "W1AW"
    );
    let caller = Heard {
        message: over_the_air("UR3PKI K1ABC FN42").unwrap(),
        snr: 0,
        marks: filtered,
    };
    assert_eq!(called(vec![caller, other()]), "W1AW");
    let preferred = Marks {
        preferred: true,
        ..Marks::default()
    };
    let heard = || {
        vec![
            cq("K1ABC", 10, Marks::default()),
            cq("JA1XYZ", -15, preferred.clone()),
            cq("DL1ABC", -5, preferred.clone()),
            other(),
        ]
    };
    assert_eq!(called_by(Priority::Strongest, heard()), "DL1ABC");
    assert_eq!(called_by(Priority::LastDecoded, heard()), "DL1ABC");
    let none = vec![cq("K1ABC", 10, Marks::default()), other()];
    assert_eq!(called_by(Priority::Strongest, none), "K1ABC");
}

/// Auto Call calls one that heard us first (the tab "Heard by"; FT8UA's `heardBonus`), by the
/// priority among such, after "Prefer"; none that heard us leaves the priority as it was.
#[test]
fn auto_call_calls_a_station_that_heard_us_first() {
    let heard_us = Marks {
        heard_us: true,
        ..Marks::default()
    };
    let new_country = Marks {
        new_entity: true,
        ..Marks::default()
    };
    let heard = || {
        vec![
            cq("JA1XYZ", 10, new_country.clone()),
            cq("K1ABC", -15, heard_us.clone()),
            cq("DL1ABC", -5, heard_us.clone()),
            cq("W1AW", 0, Marks::default()),
        ]
    };
    assert_eq!(called_by(Priority::NewCountry, heard()), "DL1ABC");
    assert_eq!(called_by(Priority::Strongest, heard()), "DL1ABC");
    assert_eq!(called_by(Priority::LastDecoded, heard()), "DL1ABC");
    // "Prefer" goes first.
    let preferred = Marks {
        preferred: true,
        ..Marks::default()
    };
    let mut first = heard();
    first.push(cq("VK2XYZ", -20, preferred));
    assert_eq!(called_by(Priority::Strongest, first), "VK2XYZ");
    let none = vec![
        cq("JA1XYZ", -10, new_country.clone()),
        cq("W1AW", 0, Marks::default()),
    ];
    assert_eq!(called_by(Priority::NewCountry, none), "JA1XYZ");
}

/// WSJT-Z's ignore list: the automaton neither calls an ignored station nor answers it, but a
/// QSO under way goes on when its partner is ignored after it started.
#[test]
fn an_ignored_station_is_neither_called_nor_answered() {
    let ignored = Marks {
        ignored: true,
        km: Some(15_000.0),
        ..Marks::default()
    };
    let other = || cq("W1AW", -20, Marks::default());
    assert_eq!(
        called(vec![cq("K1ABC", 10, ignored.clone()), other()]),
        "W1AW"
    );
    let caller = Heard {
        message: over_the_air("UR3PKI K1ABC FN42").unwrap(),
        snr: 0,
        marks: ignored,
    };
    assert_eq!(called(vec![caller, other()]), "W1AW");

    let mut air = cq_and_caller();
    air.run(0..3, no_loss);
    air.stations[0].ignored.add("K1ABC");
    air.run(3..7, no_loss);
    assert_eq!(air.said_from(0), QSO.to_vec());
    assert_eq!(air.stations[0].log.len(), 1);
}

/// A station whose message is most likely one nobody sent (a square outside its country, a
/// callsign of no country) is neither called nor answered by the automaton itself, however new
/// and far it looks. Once the doubt no longer holds it is called as any other, and the operator's
/// double-click calls it at any time.
#[test]
fn a_station_in_doubt_is_called_by_the_operator_alone() {
    let held = Marks {
        doubt: Some(Doubt::Square),
        held: true,
        new_entity: true,
        new_square: true,
        km: Some(15_000.0),
        ..Marks::default()
    };
    let other = || cq("W1AW", -20, Marks::default());
    assert_eq!(called(vec![cq("K1ABC", 10, held.clone()), other()]), "W1AW");
    let caller = |marks: &Marks| Heard {
        message: over_the_air("UR3PKI K1ABC FN42").unwrap(),
        snr: 0,
        marks: marks.clone(),
    };
    assert_eq!(called(vec![caller(&held), other()]), "W1AW");
    let nowhere = Marks {
        doubt: Some(Doubt::NoCountry),
        ..held.clone()
    };
    assert_eq!(called(vec![caller(&nowhere), other()]), "W1AW");
    // Heard twice with the same square: the mark stays, the doubt holds no longer.
    let twice = Marks {
        held: false,
        ..held.clone()
    };
    assert_eq!(
        called(vec![cq("K1ABC", 10, twice.clone()), other()]),
        "K1ABC"
    );
    assert_eq!(called(vec![other(), caller(&twice)]), "K1ABC");

    // Auto CQ goes on calling CQ past such a caller, and the double-click answers it.
    let mut settings = Settings::new("UR3PKI", Grid::parse("KN29"));
    settings.automation = Automation::AutoCq;
    let mut m = QsoStateMachine::new(settings);
    operator(&mut m, Command::EnableTx);
    assert_eq!(
        m.handle(Event::Slot { period: 0 }),
        [transmit(0, "CQ UR3PKI KN29")]
    );
    m.handle(Event::Decodes {
        period: 1,
        heard: vec![caller(&held)],
        under_way: None,
    });
    assert_eq!(
        m.handle(Event::Slot { period: 2 }),
        [transmit(2, "CQ UR3PKI KN29")]
    );
    operator(
        &mut m,
        Command::Call {
            heard: caller(&held).into(),
            period: 1,
        },
    );
    assert_eq!(
        m.handle(Event::Slot { period: 4 }),
        [transmit(4, "K1ABC UR3PKI +00")]
    );
}

/// WSJT-Z's mode switching: auto-call's turn goes by in periods with nobody to call, Auto CQ's in
/// periods after a CQ nobody answered, and then the other mode takes over at once. "MS n/N" counts
/// down. Nothing counts while transmitting is off.
#[test]
fn mode_switching_takes_turns() {
    let turns = |alternate| ModeSwitch {
        enabled: true,
        auto_call: 3,
        auto_cq: 2,
        alternate,
        smart: false,
    };
    let mut a = Station::new("UR3PKI", "KN29", Automation::AutoCall, -12);
    a.machine
        .set_options(Priority::default(), turns(false), true, false);
    a.operator(Command::EnableTx);
    let mut air = Air::new(vec![a]);
    assert_eq!(air.stations[0].machine.mode_switch(), Some((3, 3)));
    air.run(0..2, no_loss);
    assert_eq!(air.stations[0].machine.mode_switch(), Some((1, 3)));
    air.run(2..12, no_loss);
    let cq = "CQ UR3PKI KN29";
    let cqs = [2, 4, 8, 10].map(|p| (p, "UR3PKI", cq));
    assert_eq!(air.said_from(0), cqs);
    let m = &air.stations[0].machine;
    assert_eq!(m.settings().automation, Automation::AutoCall);
    assert_eq!(m.mode_switch(), Some((3, 3)));
    // Each turn is told, for the engine to set the Tx frequency first.
    use Automation::{AutoCall, AutoCq};
    assert_eq!(air.stations[0].turns, [AutoCq, AutoCall, AutoCq, AutoCall]);

    // "AutoCQ alternate even/odd": the second Auto CQ turn takes the odd periods.
    let mut a = Station::new("UR3PKI", "KN29", Automation::AutoCall, -12);
    a.machine
        .set_options(Priority::default(), turns(true), true, false);
    a.operator(Command::EnableTx);
    let mut air = Air::new(vec![a]);
    air.run(0..13, no_loss);
    let cqs = [2, 4, 9, 11].map(|p| (p, "UR3PKI", cq));
    assert_eq!(air.said_from(0), cqs);

    // With transmitting off the turn stands; the operator's pick of a mode starts it afresh.
    air.stations[0].operator(Command::Stop);
    let left = air.stations[0].machine.mode_switch();
    air.run(13..20, no_loss);
    assert_eq!(air.stations[0].machine.mode_switch(), left);
    air.stations[0].operator(Command::Automation(Automation::AutoCq));
    assert_eq!(air.stations[0].machine.mode_switch(), Some((2, 2)));
    air.stations[0].operator(Command::Automation(Automation::Manual));
    assert_eq!(air.stations[0].machine.mode_switch(), None);
}

#[test]
fn a_called_station_that_answers_another_is_left() {
    let mut settings = Settings::new("UR3PKI", Grid::parse("KN29"));
    settings.automation = Automation::AutoCall;
    let mut m = QsoStateMachine::new(settings);
    m.handle(Event::Operator(Command::EnableTx));
    m.handle(Event::Decodes {
        period: 0,
        heard: vec![cq("K1ABC", -10, Marks::default())],
        under_way: None,
    });
    assert_eq!(
        m.handle(Event::Slot { period: 1 }),
        [Action::Transmit {
            period: 1,
            text: "K1ABC UR3PKI KN29".into()
        }]
    );
    m.handle(Event::Decodes {
        period: 2,
        heard: vec![Heard {
            message: over_the_air("DL1ABC K1ABC -05").unwrap(),
            snr: -10,
            marks: Marks::default(),
        }],
        under_way: None,
    });
    assert!(m.handle(Event::Slot { period: 3 }).is_empty());
    assert!(m.partner().is_none());
}

#[test]
fn a_caller_that_skips_tx1_gets_the_roger_at_once() {
    let mut a = Station::new("UR3PKI", "KN29", Automation::AutoCq, -12);
    a.operator(Command::EnableTx);
    let mut air = Air::new(vec![
        a,
        Station::new("K1ABC", "FN42", Automation::Manual, -15),
    ]);
    air.run(0..1, no_loss);
    let cq = Heard {
        message: over_the_air("CQ UR3PKI KN29").unwrap(),
        snr: -15,
        marks: Marks::default(),
    };
    air.stations[1].operator(Command::Call {
        heard: cq.into(),
        period: 0,
    });
    air.stations[1].operator(Command::Select(Tx::Tx2));
    air.stations[1].operator(Command::EnableTx);
    air.run(1..8, no_loss);
    assert_eq!(
        air.said_from(0),
        [
            (0, "UR3PKI", "CQ UR3PKI KN29"),
            (1, "K1ABC", "UR3PKI K1ABC -15"),
            (2, "UR3PKI", "K1ABC UR3PKI R-12"),
            (3, "K1ABC", "UR3PKI K1ABC RR73"),
            (4, "UR3PKI", "K1ABC UR3PKI 73"),
            (6, "UR3PKI", "CQ UR3PKI KN29"),
        ]
    );
    // The QSO starts a period before Tx3 was picked, with the CQ their report answers; and for
    // K1ABC in the period its operator picked Tx2 in (`set_dateTimeQSO`).
    assert_eq!(
        air.stations[0].log,
        [contact("K1ABC", "", "-12", "-15", 0, 3)]
    );
    assert_eq!(
        air.stations[1].log,
        [contact("UR3PKI", "KN29", "-15", "-12", 0, 3)]
    );
    assert!(!air.stations[1].machine.tx_enabled());
}

/// WSJT-X's Tx1 disabled by a double-click: auto-call answers a CQ with the report, and calls
/// with it as many times as with Tx1 before it leaves the station.
#[test]
fn with_tx1_skipped_a_qso_starts_with_the_report() {
    let mut air = cq_and_caller();
    air.stations[1].machine.set_messages(true, true);
    air.run(0..8, no_loss);
    assert_eq!(
        air.said_from(0),
        [
            (0, "UR3PKI", "CQ UR3PKI KN29"),
            (1, "K1ABC", "UR3PKI K1ABC -15"),
            (2, "UR3PKI", "K1ABC UR3PKI R-12"),
            (3, "K1ABC", "UR3PKI K1ABC RR73"),
            (4, "UR3PKI", "K1ABC UR3PKI 73"),
            (6, "UR3PKI", "CQ UR3PKI KN29"),
        ]
    );
    assert_eq!(
        air.stations[1].log,
        [contact("UR3PKI", "KN29", "-15", "-12", 1, 3)]
    );

    let mut air = cq_and_caller();
    air.stations[1].machine.set_messages(true, true);
    air.run(0..16, |_, from, _| from == "K1ABC");
    let calls: Vec<u64> = air
        .said_from(0)
        .into_iter()
        .filter(|(_, from, _)| *from == "K1ABC")
        .map(|(period, _, text)| {
            assert_eq!(text, "UR3PKI K1ABC -15");
            period
        })
        .collect();
    assert_eq!(calls, [1, 3, 5, 7]);
}

/// The double-clicks change the messages of the QSO under way and leave it going: Tx1 skipped
/// moves a partner still being called to Tx2, and RR73 or RRR makes Tx1–Tx4 anew. A Hound calls
/// the Fox with Tx1 whatever.
#[test]
fn the_double_clicks_on_tx1_and_tx4_leave_the_qso_going() {
    let mut b = Station::new("UR3PKI", "KN29", Automation::Manual, -9);
    b.operator(Command::DxCall("K1ABC".into()));
    b.operator(Command::Message {
        tx: Tx::Tx2,
        text: "K1ABC UR3PKI -01".into(),
    });
    let m = &mut b.machine;
    assert_eq!(m.next(), Tx::Tx1);
    m.set_messages(false, true);
    assert_eq!(m.next(), Tx::Tx2);
    assert_eq!(m.partner().map(|p| p.call.as_str()), Some("K1ABC"));
    assert_eq!(m.messages()[1], "K1ABC UR3PKI -15", "made anew");
    assert_eq!(m.messages()[3], "K1ABC UR3PKI RRR");
    m.set_messages(true, false);
    assert_eq!(m.next(), Tx::Tx2, "Tx1 allowed again picks nothing");
    assert_eq!(m.messages()[3], "K1ABC UR3PKI RR73");
    let now = |tx| Command::Now {
        tx,
        under_way: None,
    };
    b.operator(now(Tx::Tx1));
    assert_eq!(b.machine.next(), Tx::Tx1);
    b.machine.set_messages(true, true);
    b.operator(now(Tx::Tx1));
    assert_eq!(b.machine.next(), Tx::Tx2, "Tx1 skipped sends Tx2");

    let mut settings = Settings::new("UR3PKI", Grid::parse("KN29"));
    settings.hound = true;
    settings.skip_tx1 = true;
    let mut hound = Station {
        machine: QsoStateMachine::new(settings),
        ..Station::new("UR3PKI", "KN29", Automation::Manual, -9)
    };
    hound.operator(Command::DxCall("K1ABC".into()));
    assert_eq!(hound.machine.next(), Tx::Tx1);
    assert_eq!(hound.machine.tx1_skipped(), None);

    // WSJT-X's `elide_tx1_not_allowed`: my callsign other than a plain standard one goes in full
    // only in Tx1, which is not skipped then.
    for call in ["UR3PKI/P", "PJ4/UR3PKI"] {
        let mut settings = Settings::new(call, Grid::parse("KN29"));
        settings.skip_tx1 = true;
        let mut m = QsoStateMachine::new(settings);
        m.handle(Event::Operator(Command::DxCall("K1ABC".into())));
        assert_eq!((m.next(), m.tx1_skipped()), (Tx::Tx1, None), "{call}");
    }
}

#[test]
fn a_reply_the_background_wave_finds_moves_the_qso_on() {
    let mut settings = Settings::new("UR3PKI", Grid::parse("KN29"));
    settings.automation = Automation::AutoCq;
    let mut m = QsoStateMachine::new(settings);
    m.handle(Event::Operator(Command::EnableTx));
    let heard = |text: &str| Heard {
        message: over_the_air(text).unwrap(),
        snr: -12,
        marks: Marks::default(),
    };
    let sent = |actions: Vec<Action>| -> Vec<String> {
        actions
            .into_iter()
            .map(|a| match a {
                Action::Transmit { text, .. } => text,
                Action::Log(c) => format!("log {}", c.call),
                Action::Halt => "halt".into(),
                Action::Ignore(call) => format!("ignore {call}"),
                Action::Turn(a) => format!("turn {a:?}"),
            })
            .collect()
    };
    assert_eq!(
        sent(m.handle(Event::Slot { period: 0 })),
        ["CQ UR3PKI KN29"]
    );
    m.handle(Event::Decodes {
        period: 1,
        heard: vec![heard("UR3PKI K1ABC FN42")],
        under_way: None,
    });
    assert_eq!(
        sent(m.handle(Event::Slot { period: 2 })),
        ["K1ABC UR3PKI -12"]
    );
    // The fast wave misses the R-report: the report goes again.
    m.handle(Event::Decodes {
        period: 3,
        heard: vec![],
        under_way: None,
    });
    assert_eq!(
        sent(m.handle(Event::Slot { period: 4 })),
        ["K1ABC UR3PKI -12"]
    );
    // The background wave finds it while the report is on the air; the next period is silent.
    assert!(
        m.handle(Event::Decodes {
            period: 3,
            heard: vec![heard("UR3PKI K1ABC R-15")],
            under_way: None,
        })
        .is_empty()
    );
    m.handle(Event::Decodes {
        period: 5,
        heard: vec![],
        under_way: None,
    });
    assert_eq!(
        sent(m.handle(Event::Slot { period: 6 })),
        ["K1ABC UR3PKI RR73", "log K1ABC"]
    );
}

#[test]
fn a_station_left_at_the_limit_is_not_answered_again_by_itself() {
    let mut air = cq_and_caller();
    // K1ABC calls on and on; UR3PKI's reports never reach it.
    let b = &mut air.stations[1];
    let settings = Settings {
        limits: Limits {
            calls: 20,
            repeats: 6,
        },
        ..b.machine.settings().clone()
    };
    b.machine = QsoStateMachine::new(settings);
    b.operator(Command::EnableTx);
    air.run(0..18, |period, from, _| period >= 2 && from == "UR3PKI");
    let from_a: Vec<(u64, &str)> = air
        .said_from(0)
        .into_iter()
        .filter(|(_, from, _)| *from == "UR3PKI")
        .map(|(period, _, text)| (period, text))
        .collect();
    let report = "K1ABC UR3PKI -12";
    let cq = "CQ UR3PKI KN29";
    assert_eq!(
        from_a,
        [
            (0, cq),
            (2, report),
            (4, report),
            (6, report),
            (8, report),
            (10, report),
            (12, report),
            (14, cq),
            (16, cq),
        ]
    );
    // The operator can still pick it.
    let call = Heard {
        message: over_the_air("UR3PKI K1ABC FN42").unwrap(),
        snr: -12,
        marks: Marks::default(),
    };
    air.stations[0].operator(Command::Call {
        heard: call.into(),
        period: 17,
    });
    air.run(18..19, no_loss);
    assert_eq!(air.said_from(18), [(18, "UR3PKI", report)]);
}

#[test]
fn whatever_is_lost_the_two_logs_never_disagree() {
    let mut outcomes = [0; 3];
    for seed in 1..=200u64 {
        let mut air = cq_and_caller();
        let rate = seed % 5 + 1; // a tenth to a half of the transmissions lost
        let lost = |period: u64, from: &str, _: &str| {
            let mut x = seed ^ (period << 8) ^ from.len() as u64;
            x = x
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (x >> 33) % 10 < rate
        };
        air.run(0..40, lost);
        let (a, b) = (&air.stations[0].log, &air.stations[1].log);
        assert!(a.len() <= 1 && b.len() <= 1, "seed {seed}: {a:?} {b:?}");
        // K1ABC logs on UR3PKI's RR73, which UR3PKI logs as it sends.
        assert!(b.is_empty() || !a.is_empty(), "seed {seed}");
        if let ([a], [b]) = (&a[..], &b[..]) {
            assert_eq!(
                (&a.rst_sent, &a.rst_rcvd),
                (&b.rst_rcvd, &b.rst_sent),
                "seed {seed}"
            );
        }
        outcomes[a.len() + b.len()] += 1;
        // Nothing but the six messages and the CQ went out.
        for (_, from, text) in air.said_from(0) {
            let known = if from == "UR3PKI" {
                ["CQ UR3PKI KN29", "K1ABC UR3PKI -12", "K1ABC UR3PKI RR73"].contains(&text)
            } else {
                ["UR3PKI K1ABC FN42", "UR3PKI K1ABC R-15", "UR3PKI K1ABC 73"].contains(&text)
            };
            assert!(known, "seed {seed}: {from} {text}");
        }
    }
    // No QSO, a QSO only UR3PKI logged, a QSO both logged: each happens.
    assert!(outcomes.iter().all(|&n| n > 0), "{outcomes:?}");
}

/// WSJT-X's Tx watchdog: a CQ nobody answers goes out until the watchdog runs out, and then
/// transmitting is off until the operator allows it again; their being back alone allows nothing.
#[test]
fn the_watchdog_stops_a_cq_nobody_answers() {
    let mut a = Station::new("UR3PKI", "KN29", Automation::AutoCq, -12);
    a.machine.set_watchdog(4);
    a.operator(Command::EnableTx);
    let mut air = Air::new(vec![a]);
    air.run(0..3, no_loss);
    assert_eq!(air.stations[0].machine.watchdog_left(), Some(2));
    air.run(3..10, no_loss);
    let cq = "CQ UR3PKI KN29";
    assert_eq!(air.said_from(0), [(0, "UR3PKI", cq), (2, "UR3PKI", cq)]);
    let m = &air.stations[0].machine;
    assert!(!m.tx_enabled() && m.watchdog_tripped());
    assert_eq!(m.watchdog_left(), Some(0));

    air.stations[0].operator(Command::Activity);
    let m = &air.stations[0].machine;
    assert!(!m.tx_enabled() && !m.watchdog_tripped());
    assert_eq!(
        m.watchdog_left(),
        Some(4),
        "it does not run with transmitting off"
    );
    air.run(10..12, no_loss);
    assert_eq!(air.said_from(10), []);

    air.stations[0].operator(Command::EnableTx);
    air.run(12..20, no_loss);
    assert_eq!(air.said_from(12), [(12, "UR3PKI", cq), (14, "UR3PKI", cq)]);
}

/// A message that moves a QSO on restarts the watchdog, as a new message does in WSJT-X; the CQs
/// after the QSO do not.
#[test]
fn a_qso_that_moves_on_restarts_the_watchdog() {
    let mut air = cq_and_caller();
    air.stations[0].machine.set_watchdog(4);
    air.run(0..7, no_loss);
    // The RR73 went out in period 4.
    assert_eq!(air.stations[0].machine.watchdog_left(), Some(2));
    air.run(7..12, no_loss);
    assert_eq!(air.said_from(0), QSO.to_vec());
    assert_eq!(air.stations[0].log.len(), 1);
    assert!(air.stations[0].machine.watchdog_tripped());
}

/// A call does not restart the watchdog: an auto-call nobody answers stops with it.
#[test]
fn an_auto_call_nobody_answers_stops_with_the_watchdog() {
    let mut a = Station::new("UR3PKI", "KN29", Automation::AutoCq, -12);
    a.operator(Command::EnableTx);
    let mut b = Station::new("K1ABC", "FN42", Automation::AutoCall, -15);
    b.machine.set_watchdog(6);
    b.operator(Command::EnableTx);
    let mut air = Air::new(vec![a, b]);
    // UR3PKI never hears K1ABC.
    air.run(0..12, |_, from, to| from == "K1ABC" && to == "UR3PKI");
    let calls: Vec<u64> = air
        .said
        .iter()
        .filter(|(_, call, _)| call == "K1ABC")
        .map(|(period, _, _)| *period)
        .collect();
    assert_eq!(calls, [1, 3, 5], "the fourth call is the watchdog's");
    assert!(air.stations[1].machine.watchdog_tripped());
    // WSJT-Z's "Auto ignore": the station called goes on the ignore list, and the QSO ends. Back
    // on the air, auto-call does not call it again.
    let b = &air.stations[1];
    assert_eq!(b.ignored.calls(), ["UR3PKI"]);
    assert!(b.machine.partner().is_none());
    air.stations[1].operator(Command::EnableTx);
    air.run(12..20, no_loss);
    assert!(
        air.said_from(12)
            .iter()
            .all(|(_, call, _)| *call == "UR3PKI")
    );
}

/// Without "Auto ignore" the watchdog leaves the QSO as it is, as WSJT-X does.
#[test]
fn without_auto_ignore_the_watchdog_leaves_the_qso() {
    let mut b = Station::new("K1ABC", "FN42", Automation::AutoCall, -15);
    let s = b.machine.settings().clone();
    b.machine
        .set_options(s.priority, s.mode_switch, false, false);
    b.machine.set_watchdog(6);
    b.operator(Command::EnableTx);
    let mut a = Station::new("UR3PKI", "KN29", Automation::AutoCq, -12);
    a.operator(Command::EnableTx);
    let mut air = Air::new(vec![a, b]);
    air.run(0..12, |_, from, to| from == "K1ABC" && to == "UR3PKI");
    let b = &air.stations[1];
    assert!(b.machine.watchdog_tripped() && b.ignored.is_empty());
    assert_eq!(b.machine.partner().map(|p| p.call.as_str()), Some("UR3PKI"));
}

fn heard(text: &str, snr: i32) -> Heard {
    Heard {
        message: over_the_air(text).unwrap(),
        snr,
        marks: Marks::default(),
    }
}

fn operator(m: &mut QsoStateMachine, command: Command) -> Vec<Action> {
    m.handle(Event::Operator(command))
}

fn write(m: &mut QsoStateMachine, tx: Tx, text: &str) {
    operator(
        m,
        Command::Message {
            tx,
            text: text.into(),
        },
    );
}

fn transmit(period: u64, text: &str) -> Action {
    Action::Transmit {
        period,
        text: text.into(),
    }
}

fn ur3pki() -> QsoStateMachine {
    QsoStateMachine::new(Settings::new("UR3PKI", Grid::parse("KN29")))
}

/// WSJT-X's DX Call and DX Grid typed in: the station is called with Tx1 and worked. The log
/// has the square typed, and the QSO from the call that was answered.
#[test]
fn a_callsign_typed_into_dx_call_is_called_and_worked() {
    let mut a = Station::new("K1ABC", "FN42", Automation::AutoCq, -12);
    a.operator(Command::EnableTx);
    let mut b = Station::new("UR3PKI", "KN29", Automation::Manual, -9);
    b.operator(Command::DxCall(" k1abc ".into()));
    b.operator(Command::DxGrid(Grid::parse("FN42")));
    b.operator(Command::TxFirst(false));
    b.operator(Command::EnableTx);
    let m = &b.machine;
    assert_eq!(m.next(), Tx::Tx1);
    assert_eq!(m.messages()[0], "K1ABC UR3PKI KN29");
    assert_eq!(m.report(), -15, "WSJT-X's Report starts at -15");
    let mut air = Air::new(vec![a, b]);
    air.run(0..8, no_loss);
    assert_eq!(
        air.said_from(0),
        [
            (0, "K1ABC", "CQ K1ABC FN42"),
            (1, "UR3PKI", "K1ABC UR3PKI KN29"),
            (2, "K1ABC", "UR3PKI K1ABC -12"),
            (3, "UR3PKI", "K1ABC UR3PKI R-09"),
            (4, "K1ABC", "UR3PKI K1ABC RR73"),
            (5, "UR3PKI", "K1ABC UR3PKI 73"),
            (6, "K1ABC", "CQ K1ABC FN42"),
        ]
    );
    assert_eq!(
        air.stations[1].log,
        [contact("K1ABC", "FN42", "-09", "-12", 1, 4)]
    );
    assert!(!air.stations[1].machine.tx_enabled());
}

/// A message written into a box goes out as written, and a roger counts for the log only once
/// one has gone out (rule 6): free text in Tx3 acknowledges nothing.
#[test]
fn only_a_roger_that_went_out_lets_the_qso_into_the_log() {
    let mut m = ur3pki();
    operator(
        &mut m,
        Command::Call {
            heard: heard("CQ K1ABC FN42", -10).into(),
            period: 0,
        },
    );
    operator(&mut m, Command::EnableTx);
    write(&mut m, Tx::Tx3, "tnx for call");
    assert_eq!(m.messages()[2], "TNX FOR CALL");
    assert_eq!(
        m.handle(Event::Slot { period: 1 }),
        [transmit(1, "K1ABC UR3PKI KN29")]
    );
    m.handle(Event::Decodes {
        period: 2,
        heard: vec![heard("UR3PKI K1ABC -12", -10)],
        under_way: None,
    });
    assert_eq!(
        m.handle(Event::Slot { period: 3 }),
        [transmit(3, "TNX FOR CALL")]
    );
    let rr73 = m.handle(Event::Decodes {
        period: 4,
        heard: vec![heard("UR3PKI K1ABC RR73", -10)],
        under_way: None,
    });
    assert_eq!(rr73, []);
    // Tx3 has its standard text back: the roger goes out, and the RR73 to it completes the QSO.
    write(&mut m, Tx::Tx3, "");
    assert_eq!(
        m.handle(Event::Slot { period: 5 }),
        [transmit(5, "K1ABC UR3PKI R-10")]
    );
    let done = m.handle(Event::Decodes {
        period: 6,
        heard: vec![heard("UR3PKI K1ABC RR73", -10)],
        under_way: None,
    });
    assert_eq!(
        done,
        [Action::Log(contact("K1ABC", "FN42", "-10", "-12", 1, 6))]
    );
}

/// The operator's double-click on a decode heard in `period`.
fn double_click(m: &mut QsoStateMachine, text: &str, snr: i32, period: u64) -> Vec<Action> {
    operator(
        m,
        Command::Call {
            heard: heard(text, snr).into(),
            period,
        },
    )
}

/// The operator double-clicks the partner's R-report too, where the automaton would have moved
/// on by itself: the QSO goes on, and is logged with the report that went out. The lab's QSO
/// with F4BYA, 2026-12-16, went to no log for it.
#[test]
fn a_double_click_on_the_partners_roger_goes_on_with_the_qso() {
    let mut m = ur3pki();
    double_click(&mut m, "UR3PKI F4BYA JN19", 3, 1);
    operator(&mut m, Command::EnableTx);
    assert_eq!(
        m.handle(Event::Slot { period: 2 }),
        [transmit(2, "F4BYA UR3PKI +03")]
    );
    decodes(&mut m, 3, &[("UR3PKI F4BYA R+00", 2)]);
    double_click(&mut m, "UR3PKI F4BYA R+00", 2, 3);
    assert_eq!(
        m.handle(Event::Slot { period: 4 }),
        [
            transmit(4, "F4BYA UR3PKI RR73"),
            Action::Log(contact("F4BYA", "JN19", "+03", "+00", 1, 4))
        ]
    );
}

/// The lab's other two QSOs of 2026-12-16 that went to no log: the operator leaves 9A5ZD after
/// its report for IZ1HJU, and goes back to each with a double-click on its R-report. Each QSO
/// goes on where it was, and is logged with the report that went to that station, its square
/// and its start. A QSO logged is not taken up again.
#[test]
fn a_qso_left_for_another_station_goes_on_where_it_was() {
    let mut m = ur3pki();
    double_click(&mut m, "UR3PKI 9A5ZD JN75", -21, 1);
    operator(&mut m, Command::EnableTx);
    assert_eq!(
        m.handle(Event::Slot { period: 2 }),
        [transmit(2, "9A5ZD UR3PKI -21")]
    );
    double_click(&mut m, "UR3PKI IZ1HJU JN44", -11, 3);
    assert_eq!(
        m.handle(Event::Slot { period: 4 }),
        [transmit(4, "IZ1HJU UR3PKI -11")]
    );
    decodes(
        &mut m,
        5,
        &[("UR3PKI 9A5ZD R-18", -24), ("UR3PKI IZ1HJU R-06", 1)],
    );
    double_click(&mut m, "UR3PKI 9A5ZD R-18", -24, 5);
    assert_eq!(
        m.handle(Event::Slot { period: 6 }),
        [
            transmit(6, "9A5ZD UR3PKI RR73"),
            Action::Log(contact("9A5ZD", "JN75", "-21", "-18", 1, 6))
        ]
    );
    decodes(&mut m, 7, &[("UR3PKI IZ1HJU R-06", 0)]);
    double_click(&mut m, "UR3PKI IZ1HJU R-06", 0, 7);
    assert_eq!(
        m.handle(Event::Slot { period: 8 }),
        [
            transmit(8, "IZ1HJU UR3PKI RR73"),
            Action::Log(contact("IZ1HJU", "JN44", "-11", "-06", 3, 8))
        ]
    );
    // IZ1HJU has not had the RR73 and sends its R-report again: the RR73 goes again, and the QSO
    // is in the log once.
    decodes(&mut m, 9, &[("UR3PKI IZ1HJU R-06", 0)]);
    double_click(&mut m, "UR3PKI IZ1HJU R-06", 0, 9);
    assert_eq!(
        m.handle(Event::Slot { period: 10 }),
        [transmit(10, "IZ1HJU UR3PKI RR73")]
    );
}

/// What a QSO left behind does not come back with the station's call or CQ picked: the QSO starts
/// afresh, its report the signal heard now. And a roger of a report that never went out to the
/// station logs nothing (rule 6).
#[test]
fn a_station_called_again_starts_a_qso_afresh() {
    let mut m = ur3pki();
    double_click(&mut m, "UR3PKI SP5BB KO02", -15, 1);
    operator(&mut m, Command::EnableTx);
    assert_eq!(
        m.handle(Event::Slot { period: 2 }),
        [transmit(2, "SP5BB UR3PKI -15")]
    );
    // The operator turns to the CQ, and then picks SP5BB's.
    operator(&mut m, Command::Select(Tx::Tx6));
    double_click(&mut m, "CQ SP5BB KO02", -5, 3);
    assert_eq!(
        m.handle(Event::Slot { period: 4 }),
        [transmit(4, "SP5BB UR3PKI KN29")]
    );
    decodes(&mut m, 5, &[("UR3PKI SP5BB -07", -5)]);
    assert_eq!(
        m.handle(Event::Slot { period: 6 }),
        [transmit(6, "SP5BB UR3PKI R-05")]
    );
    assert_eq!(
        decodes(&mut m, 7, &[("UR3PKI SP5BB RR73", -5)]),
        [Action::Log(contact("SP5BB", "KO02", "-05", "-07", 4, 7))]
    );

    double_click(&mut m, "UR3PKI UT1AA R-12", -9, 9);
    assert_eq!(
        m.handle(Event::Slot { period: 10 }),
        [transmit(10, "UT1AA UR3PKI RR73")]
    );
}

/// A QSO the operator logged by hand ("Log QSO") is not logged again: not when the exchange
/// completes, nor when a QSO left with the station is taken up again.
#[test]
fn a_qso_logged_by_hand_is_not_logged_again() {
    let mut m = ur3pki();
    double_click(&mut m, "UR3PKI F4BYA JN19", 3, 1);
    operator(&mut m, Command::EnableTx);
    m.handle(Event::Slot { period: 2 });
    operator(&mut m, Command::Logged("F4BYA".into()));
    decodes(&mut m, 3, &[("UR3PKI F4BYA R+00", 2)]);
    assert_eq!(
        m.handle(Event::Slot { period: 4 }),
        [transmit(4, "F4BYA UR3PKI RR73")]
    );

    let mut m = ur3pki();
    double_click(&mut m, "UR3PKI 9A5ZD JN75", -21, 1);
    operator(&mut m, Command::EnableTx);
    m.handle(Event::Slot { period: 2 });
    double_click(&mut m, "UR3PKI IZ1HJU JN44", -11, 3);
    // "Log QSO" offers the partner first, then the QSO left, with what went over the air in it.
    let to_log: Vec<_> = m
        .to_log()
        .into_iter()
        .map(|p| (p.call.as_str(), p.rst_sent, p.logged))
        .collect();
    assert_eq!(
        to_log,
        [("IZ1HJU", None, false), ("9A5ZD", Some(-21), false)]
    );
    operator(&mut m, Command::Logged("9A5ZD".into()));
    let to_log: Vec<_> = m.to_log().into_iter().map(|p| p.call.as_str()).collect();
    assert_eq!(to_log, ["IZ1HJU"]);
    double_click(&mut m, "UR3PKI 9A5ZD R-18", -24, 3);
    assert_eq!(
        m.handle(Event::Slot { period: 4 }),
        [transmit(4, "9A5ZD UR3PKI RR73")]
    );
}

/// With no partner, "Log QSO" opens with the QSO just over, logged or not, as WSJT-X's DX Call
/// keeps the station; with a partner, the QSO just over comes after it only when not logged.
#[test]
fn log_qso_offers_the_qso_just_over() {
    let mut m = ur3pki();
    double_click(&mut m, "UR3PKI F4BYA JN19", 3, 1);
    operator(&mut m, Command::EnableTx);
    m.handle(Event::Slot { period: 2 });
    decodes(&mut m, 3, &[("UR3PKI F4BYA R+00", 2)]);
    m.handle(Event::Slot { period: 4 });
    decodes(&mut m, 5, &[("UR3PKI F4BYA 73", 2)]);
    m.handle(Event::Slot { period: 6 });
    assert_eq!(m.partner(), None);
    let to_log: Vec<_> = m
        .to_log()
        .into_iter()
        .map(|p| (p.call.as_str(), p.logged))
        .collect();
    assert_eq!(to_log, [("F4BYA", true)]);
    double_click(&mut m, "UR3PKI 9A5ZD JN75", -21, 5);
    let to_log: Vec<_> = m.to_log().into_iter().map(|p| p.call.as_str()).collect();
    assert_eq!(to_log, ["9A5ZD"]);
}

/// A reply that comes late, from the background wave, while the transmission of the period after
/// is under way: the QSO moves on, and the next message goes out in place of the one under way,
/// as WSJT-X restarts the transmission from `processMessage` (`m_restart`). Once the transmission
/// is over, the message waits for our next period.
#[test]
fn a_late_reply_changes_the_message_under_way() {
    let late = |m: &mut QsoStateMachine, text: &str, under_way: Option<u64>| {
        m.handle(Event::Decodes {
            period: 4,
            heard: vec![heard(text, -10)],
            under_way,
        })
    };
    let calling = || {
        let mut m = ur3pki();
        operator(
            &mut m,
            Command::Call {
                heard: heard("CQ K1ABC FN42", -10).into(),
                period: 0,
            },
        );
        operator(&mut m, Command::EnableTx);
        m.handle(Event::Slot { period: 1 });
        decodes(&mut m, 2, &[("UR3PKI K1ABC -12", -10)]);
        m.handle(Event::Slot { period: 3 });
        // K1ABC's RR73 is not among the fast decodes: the roger goes out again.
        decodes(&mut m, 4, &[]);
        assert_eq!(
            m.handle(Event::Slot { period: 5 }),
            [transmit(5, "K1ABC UR3PKI R-10")]
        );
        m
    };
    let log = Action::Log(contact("K1ABC", "FN42", "-10", "-12", 1, 4));
    let mut m = calling();
    // Another station's decode leaves the transmission be.
    assert_eq!(late(&mut m, "UR3PKI W9XYZ EN52", Some(5)), []);
    assert_eq!(
        late(&mut m, "UR3PKI K1ABC RR73", Some(5)),
        [log.clone(), transmit(5, "K1ABC UR3PKI 73")]
    );
    assert_eq!(m.handle(Event::Slot { period: 7 }), []);
    assert!(m.partner().is_none());
    let mut m = calling();
    assert_eq!(late(&mut m, "UR3PKI K1ABC RR73", None), [log]);
    assert_eq!(
        m.handle(Event::Slot { period: 7 }),
        [transmit(7, "K1ABC UR3PKI 73")]
    );
}

/// WSJT-X's "Now": the message goes out next, and in place of the one under way if there is one
/// (`m_restart`).
#[test]
fn now_puts_the_message_in_place_of_the_one_under_way() {
    let mut m = ur3pki();
    operator(&mut m, Command::DxCall("K1ABC".into()));
    let now = |m: &mut QsoStateMachine, tx, under_way| operator(m, Command::Now { tx, under_way });
    assert_eq!(now(&mut m, Tx::Tx2, Some(4)), [], "not allowed to transmit");
    assert_eq!(m.next(), Tx::Tx2);
    operator(&mut m, Command::EnableTx);
    assert_eq!(
        m.handle(Event::Slot { period: 4 }),
        [transmit(4, "K1ABC UR3PKI -15")]
    );
    assert_eq!(
        now(&mut m, Tx::Tx3, Some(4)),
        [transmit(4, "K1ABC UR3PKI R-15")]
    );
    assert_eq!(now(&mut m, Tx::Tx4, None), [], "nothing under way");
    assert_eq!(m.next(), Tx::Tx4);
    assert_eq!(
        now(&mut m, Tx::Tx6, Some(6)),
        [transmit(6, "CQ UR3PKI KN29")]
    );
    assert!(m.partner().is_none());
}

/// Free text in Tx5 with no partner goes out in the station's periods, as WSJT-X sends whichever
/// box is picked, cut to its 13 characters; emptied, the CQ comes back.
#[test]
fn free_text_with_no_partner_goes_out_in_the_cq_periods() {
    let mut m = ur3pki();
    operator(&mut m, Command::Select(Tx::Tx5));
    assert_eq!(m.next(), Tx::Tx6, "an empty box cannot be picked");
    write(&mut m, Tx::Tx5, "tnx fb qso 73 gl");
    assert_eq!(m.messages()[4], "TNX FB QSO 73");
    operator(&mut m, Command::Select(Tx::Tx5));
    operator(&mut m, Command::EnableTx);
    assert_eq!(
        m.handle(Event::Slot { period: 0 }),
        [transmit(0, "TNX FB QSO 73")]
    );
    assert_eq!(m.handle(Event::Slot { period: 1 }), []);
    assert_eq!(
        m.handle(Event::Slot { period: 2 }),
        [transmit(2, "TNX FB QSO 73")]
    );
    write(&mut m, Tx::Tx5, " ");
    assert_eq!(m.next(), Tx::Tx6);
    assert_eq!(
        m.handle(Event::Slot { period: 4 }),
        [transmit(4, "CQ UR3PKI KN29")]
    );
}

/// A written text stays as long as WSJT-X's box keeps it: Tx1–Tx4 until the messages are made
/// again (another partner, "Generate Std Msgs", "Report"), Tx5 until another callsign, and a
/// directed CQ in Tx6 until the operator writes another.
#[test]
fn written_texts_stay_as_long_as_wsjtx_keeps_them() {
    let mut m = ur3pki();
    operator(&mut m, Command::DxCall("K1ABC".into()));
    write(&mut m, Tx::Tx2, "K1ABC UR3PKI -01");
    write(&mut m, Tx::Tx5, "TNX 73 GL");
    write(&mut m, Tx::Tx6, "cq dx ur3pki kn29");
    operator(&mut m, Command::Select(Tx::Tx2));
    assert_eq!(
        m.messages(),
        [
            "K1ABC UR3PKI KN29",
            "K1ABC UR3PKI -01",
            "K1ABC UR3PKI R-15",
            "K1ABC UR3PKI RR73",
            "TNX 73 GL",
            "CQ DX UR3PKI KN29"
        ]
    );
    operator(&mut m, Command::Report(-5));
    assert_eq!(
        m.messages()[1..5],
        [
            "K1ABC UR3PKI -05",
            "K1ABC UR3PKI R-05",
            "K1ABC UR3PKI RR73",
            "TNX 73 GL"
        ]
    );
    assert_eq!(m.next(), Tx::Tx2, "the report changes no choice");
    write(&mut m, Tx::Tx1, "K1ABC UR3PKI");
    operator(&mut m, Command::Generate);
    assert_eq!(m.messages()[0], "K1ABC UR3PKI KN29");
    assert_eq!(m.next(), Tx::Tx1);
    // The same callsign keeps the QSO and Tx5; another does not.
    operator(&mut m, Command::DxCall("k1abc".into()));
    assert_eq!(m.messages()[4], "TNX 73 GL");
    operator(&mut m, Command::DxCall("W9XYZ".into()));
    assert_eq!(
        m.messages(),
        [
            "W9XYZ UR3PKI KN29",
            "W9XYZ UR3PKI -05",
            "W9XYZ UR3PKI R-05",
            "W9XYZ UR3PKI RR73",
            "W9XYZ UR3PKI 73",
            "CQ DX UR3PKI KN29"
        ]
    );
    assert_eq!(m.report(), -5, "the box keeps the report");
    operator(&mut m, Command::Select(Tx::Tx6));
    assert_eq!(m.messages(), ["", "", "", "", "", "CQ DX UR3PKI KN29"]);
    write(&mut m, Tx::Tx6, "");
    assert_eq!(m.messages()[5], "CQ UR3PKI KN29");
}

/// WSJT-X's right-click on Tx5 keeps its text for the next station too, until it is let go.
#[test]
fn a_kept_tx5_stays_with_another_station() {
    let mut m = ur3pki();
    operator(&mut m, Command::DxCall("K1ABC".into()));
    write(&mut m, Tx::Tx5, "TNX 73 GL");
    operator(&mut m, Command::KeepTx5(true));
    assert!(m.keep_tx5());
    operator(&mut m, Command::DxCall("W9XYZ".into()));
    assert_eq!(m.messages()[4], "TNX 73 GL");
    operator(&mut m, Command::KeepTx5(false));
    operator(&mut m, Command::DxCall("K1ABC".into()));
    assert_eq!(m.messages()[4], "K1ABC UR3PKI 73");
}

/// WSJT-Z's "Pounce": nothing goes out while it waits, and the watchdog rests. The partner's CQ,
/// or its sign-off to another station, is what the engine calls it on.
#[test]
fn pounce_waits_for_the_partner_to_call_cq() {
    let mut settings = Settings::new("UR3PKI", Grid::parse("KN29"));
    settings.watchdog = 4;
    let mut m = QsoStateMachine::new(settings);
    operator(&mut m, Command::DxCall("K1ABC".into()));
    operator(&mut m, Command::DxGrid(Grid::parse("FN42")));
    operator(&mut m, Command::Pounce(true));
    let rr73 = heard("W9XYZ K1ABC RR73", -7);
    assert!(
        !m.pounces_on(&rr73.message),
        "not without the permission to transmit"
    );
    operator(&mut m, Command::EnableTx);
    for period in 0..10 {
        assert_eq!(m.handle(Event::Slot { period }), []);
    }
    assert_eq!(m.watchdog_left(), Some(4));
    for (text, pounces) in [
        ("CQ K1ABC FN42", true),
        ("CQ DX K1ABC FN42", true),
        ("W9XYZ K1ABC RR73", true),
        ("W9XYZ K1ABC 73", true),
        ("W9XYZ K1ABC -10", false),
        ("UR3PKI K1ABC 73", false),
        ("CQ W9XYZ EN37", false),
    ] {
        let message = over_the_air(text).unwrap();
        assert_eq!(m.pounces_on(&message), pounces, "{text}");
    }
    // Its sign-off to another, heard as the engine hears it: the station is still the one to call.
    m.handle(Event::Decodes {
        period: 10,
        heard: vec![rr73.clone()],
        under_way: None,
    });
    assert!(m.pounces_on(&rr73.message));
    // The engine calls it as a double-click would, and that ends the pounce; the square typed
    // stays, for the log.
    operator(
        &mut m,
        Command::Call {
            heard: rr73.into(),
            period: 10,
        },
    );
    assert!(!m.pounce());
    assert_eq!(m.partner().and_then(|p| p.grid), Grid::parse("FN42"));
    assert_eq!(
        m.handle(Event::Slot { period: 11 }),
        [transmit(11, "K1ABC UR3PKI KN29")]
    );
    // Auto CQ and auto-call end it, and so does Tx6 under "Next" or "Now".
    for end in [
        Command::Automation(Automation::AutoCq),
        Command::Select(Tx::Tx6),
        Command::Now {
            tx: Tx::Tx6,
            under_way: None,
        },
    ] {
        operator(&mut m, Command::Pounce(true));
        operator(&mut m, end.clone());
        assert!(!m.pounce(), "{end:?}");
    }
}

/// An empty DX Call ends the QSO as its end does, the permission gone in manual mode; with no QSO
/// there is nothing to end.
#[test]
fn an_empty_dx_call_ends_the_qso() {
    let mut m = ur3pki();
    operator(&mut m, Command::EnableTx);
    operator(&mut m, Command::DxCall(String::new()));
    assert!(m.tx_enabled(), "no QSO to end");
    operator(&mut m, Command::DxCall("K1ABC".into()));
    operator(&mut m, Command::DxCall("not a call".into()));
    assert_eq!(m.partner().map(|p| p.call.as_str()), Some("K1ABC"));
    operator(&mut m, Command::DxCall(" ".into()));
    assert!(m.partner().is_none() && !m.tx_enabled());
    assert_eq!(m.next(), Tx::Tx6);
}

/// "Report" sets what our messages report for the rest of the QSO: a signal heard later does not
/// change it. With no partner the box keeps the last one.
#[test]
fn the_report_box_sets_the_report_for_the_qso() {
    let mut m = ur3pki();
    operator(
        &mut m,
        Command::Call {
            heard: heard("CQ K1ABC FN42", -7).into(),
            period: 0,
        },
    );
    assert_eq!(m.report(), -7);
    operator(&mut m, Command::Report(-3));
    m.handle(Event::Decodes {
        period: 2,
        heard: vec![heard("UR3PKI K1ABC -12", -20)],
        under_way: None,
    });
    assert_eq!(m.messages()[2], "K1ABC UR3PKI R-03");
    operator(&mut m, Command::Report(99));
    assert_eq!(m.report(), 49, "a report carries -50 to 49");
    operator(&mut m, Command::Select(Tx::Tx6));
    assert_eq!(m.report(), 49);
}

/// The operator's pick of a message counts its attempts afresh: a station called four times is
/// called four times more when the operator picks Tx1 again.
#[test]
fn the_operators_pick_counts_its_attempts_afresh() {
    let mut m = ur3pki();
    operator(&mut m, Command::DxCall("K1ABC".into()));
    operator(&mut m, Command::TxFirst(false));
    operator(&mut m, Command::EnableTx);
    let calls = |m: &mut QsoStateMachine, periods: Range<u64>| {
        periods
            .filter(|&period| !m.handle(Event::Slot { period }).is_empty())
            .count()
    };
    assert_eq!(calls(&mut m, 0..8), 4);
    operator(&mut m, Command::Select(Tx::Tx1));
    assert_eq!(calls(&mut m, 8..18), 4);
    assert!(m.partner().is_none() && !m.tx_enabled());
}

/// UR3PKI as WSJT-X's Hound.
fn hound() -> QsoStateMachine {
    let mut s = Settings::new("UR3PKI", Grid::parse("KN29"));
    s.hound = true;
    s.automation = Automation::AutoCq;
    QsoStateMachine::new(s)
}

fn decodes(m: &mut QsoStateMachine, period: u64, texts: &[(&str, i32)]) -> Vec<Action> {
    let heard = texts.iter().map(|&(t, snr)| heard(t, snr)).collect();
    m.handle(Event::Decodes {
        period,
        heard,
        under_way: None,
    })
}

/// The Hound's side of FT8's DXpedition mode, as WSJT-X's: Tx1 to the Fox in the odd periods
/// through the Fox's work with others, Tx3 to its report in the DXpedition message, the log on
/// its RR73 and no 73 after it.
#[test]
fn a_hound_works_the_fox_as_wsjtx_does() {
    let mut m = hound();
    assert_eq!(m.settings().automation, Automation::Manual, "no Auto CQ");
    assert!(!m.tx_first(), "Hound must not transmit first");
    assert_eq!(m.next(), Tx::Tx1);
    operator(
        &mut m,
        Command::Call {
            heard: heard("CQ KH7Z BL01", -12).into(),
            period: 0,
        },
    );
    operator(&mut m, Command::EnableTx);
    assert_eq!(
        m.handle(Event::Slot { period: 1 }),
        [transmit(1, "KH7Z UR3PKI KN29")]
    );
    // The Fox works others, which does not leave it for a busy station.
    decodes(&mut m, 2, &[("K1ABC RR73; W9XYZ <KH7Z> -10", -11)]);
    assert_eq!(
        m.handle(Event::Slot { period: 3 }),
        [transmit(3, "KH7Z UR3PKI KN29")]
    );
    decodes(&mut m, 4, &[("W9XYZ RR73; UR3PKI <KH7Z> -12", -9)]);
    assert_eq!(m.next(), Tx::Tx3);
    assert_eq!(
        m.handle(Event::Slot { period: 5 }),
        [transmit(5, "KH7Z UR3PKI R-09")]
    );
    // The QSO started with the call the Fox answered, the one of period 3.
    let done = decodes(&mut m, 6, &[("UR3PKI RR73; K1ABC <KH7Z> -16", -9)]);
    assert_eq!(
        done,
        [Action::Log(contact("KH7Z", "BL01", "-09", "-12", 3, 6))]
    );
    assert_eq!(m.handle(Event::Slot { period: 7 }), []);
    assert!(!m.tx_enabled() && m.partner().is_none());
    assert_eq!(m.next(), Tx::Tx1);
}

/// A Fox's report and RR73 in standard messages do as well.
#[test]
fn a_hound_takes_the_foxs_standard_messages_too() {
    let mut m = hound();
    operator(&mut m, Command::DxCall("KH7Z".into()));
    operator(&mut m, Command::EnableTx);
    m.handle(Event::Slot { period: 1 });
    decodes(&mut m, 2, &[("UR3PKI KH7Z -05", -14)]);
    assert_eq!(
        m.handle(Event::Slot { period: 3 }),
        [transmit(3, "KH7Z UR3PKI R-14")]
    );
    let done = decodes(&mut m, 4, &[("UR3PKI KH7Z RR73", -14)]);
    assert_eq!(done, [Action::Log(contact("KH7Z", "", "-14", "-05", 1, 4))]);
}

/// Only Tx1 and Tx3 go out, in the odd periods, and nothing at all with no Fox picked: a Hound
/// neither calls CQ nor answers anyone by itself.
#[test]
fn a_hound_sends_only_tx1_and_tx3() {
    let mut m = hound();
    operator(&mut m, Command::EnableTx);
    for period in 0..4 {
        assert_eq!(m.handle(Event::Slot { period }), [], "{period}");
    }
    decodes(&mut m, 4, &[("UR3PKI K1ABC FN42", -10)]);
    assert_eq!(m.handle(Event::Slot { period: 5 }), []);
    for refused in [
        Command::Select(Tx::Tx6),
        Command::Select(Tx::Tx2),
        Command::TxFirst(true),
        Command::Automation(Automation::AutoCall),
    ] {
        operator(&mut m, refused);
    }
    assert_eq!(m.next(), Tx::Tx1);
    assert!(!m.tx_first());
    assert_eq!(m.settings().automation, Automation::Manual);
    operator(&mut m, Command::DxCall("KH7Z".into()));
    operator(
        &mut m,
        Command::Now {
            tx: Tx::Tx4,
            under_way: Some(5),
        },
    );
    assert_eq!(m.next(), Tx::Tx1);
    assert_eq!(m.handle(Event::Slot { period: 6 }), []);
    assert_eq!(
        m.handle(Event::Slot { period: 7 }),
        [transmit(7, "KH7Z UR3PKI KN29")]
    );
}

/// WSJT-X's Hound watchdog: the calls go on past the four of an ordinary QSO, and 300 s after
/// "Enable Tx" the permission goes, with "HWD:0m" until the operator is back.
#[test]
fn the_hound_watchdog_stops_the_calls_after_300_s() {
    let mut m = hound();
    operator(&mut m, Command::DxCall("KH7Z".into()));
    m.handle(Event::Slot { period: 0 });
    assert_eq!(m.hound_left(), None, "nothing to count without Enable Tx");
    operator(&mut m, Command::EnableTx);
    assert_eq!(m.hound_left(), Some(HOUND_WATCHDOG));
    let calls = (1..=HOUND_WATCHDOG)
        .filter(|&period| !m.handle(Event::Slot { period }).is_empty())
        .count();
    assert_eq!(calls, 10);
    assert!(!m.tx_enabled());
    assert_eq!(m.hound_left(), Some(0));
    assert_eq!(m.partner().map(|p| p.call.as_str()), Some("KH7Z"));
    operator(&mut m, Command::EnableTx);
    assert_eq!(m.hound_left(), Some(HOUND_WATCHDOG));
    assert_eq!(
        m.handle(Event::Slot { period: 21 }),
        [transmit(21, "KH7Z UR3PKI KN29")]
    );
    assert_eq!(m.hound_left(), Some(HOUND_WATCHDOG - 1));
    // Answering the Fox's report is no calling: the Hound watchdog is not shown, and not counted.
    decodes(&mut m, 22, &[("W9XYZ RR73; UR3PKI <KH7Z> -12", -9)]);
    assert_eq!(m.hound_left(), None);
}

/// The Fox's report again, when it did not hear our R-report: the R-reports count afresh, as
/// WSJT-X starts its Tx3 timeout afresh. Without it the Hound stops after six.
#[test]
fn the_foxs_every_report_starts_the_r_reports_afresh() {
    let mut m = hound();
    operator(&mut m, Command::DxCall("KH7Z".into()));
    operator(&mut m, Command::EnableTx);
    m.handle(Event::Slot { period: 1 });
    decodes(&mut m, 2, &[("W9XYZ RR73; UR3PKI <KH7Z> -12", -9)]);
    let sent = |m: &mut QsoStateMachine, periods: Range<u64>| {
        periods
            .filter(|&period| !m.handle(Event::Slot { period }).is_empty())
            .count()
    };
    assert_eq!(sent(&mut m, 3..8), 3);
    decodes(&mut m, 8, &[("UR3PKI KH7Z -12", -9)]);
    assert_eq!(sent(&mut m, 9..30), 6);
    assert!(m.partner().is_none() && !m.tx_enabled());
}

/// WSJT-Z's Pounce for a Hound waits for anything from the Fox; a Fox whose callsign did not come
/// through is no one's.
#[test]
fn a_hound_pounces_on_whatever_the_fox_sends() {
    let mut m = hound();
    operator(&mut m, Command::DxCall("KH7Z".into()));
    operator(&mut m, Command::Pounce(true));
    operator(&mut m, Command::EnableTx);
    assert_eq!(m.handle(Event::Slot { period: 1 }), []);
    let fox = heard("K1ABC RR73; W9XYZ <KH7Z> -10", -11);
    assert!(m.pounces_on(&fox.message));
    assert!(!m.pounces_on(&heard("CQ W1AW FN31", -3).message));
    let unknown = Heard {
        message: Message::DxPedition {
            rr73: "UR3PKI".into(),
            to: "W9XYZ".into(),
            from: crate::message::UNRESOLVED.into(),
            report: -10,
        },
        snr: -11,
        marks: Marks::default(),
    };
    assert!(!m.pounces_on(&unknown.message));
    operator(
        &mut m,
        Command::Call {
            heard: unknown.into(),
            period: 2,
        },
    );
    assert_eq!(m.partner().map(|p| p.call.as_str()), Some("KH7Z"));
}
