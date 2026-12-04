// SPDX-License-Identifier: GPL-3.0-only
//! The QSO automaton: what goes out in the next period, and when a QSO is complete enough to log.
//!
//! The exchange follows WSJT-X 3.0.2 (`widgets/mainwindow.cpp`: `processMessage` answers a
//! message, `auto_sequence` decides which messages are answered, `genStdMsgs` writes Tx1–Tx6).
//! Auto-CQ and auto-call are WSJT-Z's (`widgets/mainwindow.cpp`), with the order of the project's
//! plan: a new country first, then a new square, then distance, then signal.
//!
//! [`QsoStateMachine`] is a pure state machine: [`QsoStateMachine::handle`] takes an [`Event`],
//! changes the state and returns [`Action`]s. It reads no clock (the engine numbers the periods)
//! and touches no radio, file or socket, so every case can be played in a test.
//!
//! Only the operator allows transmitting ([`Command::EnableTx`]). The machine can take the
//! permission away (at the end of a QSO in manual mode, at an attempt limit, when the Tx watchdog
//! runs out) and never gives it.
//!
//! The Tx watchdog is WSJT-X's (`MainWindow::tx_watchdog`): with transmitting allowed and nothing
//! from the operator for [`Settings::watchdog`] periods, the permission goes. The operator's
//! every command restarts it, as WSJT-X restarts it on every key and click, and so does a message
//! that moves a QSO on, as WSJT-X restarts it on a new message (`m_msgSent0`). A call or a CQ does
//! not, however often it changes: WSJT-X has no auto-call, and an auto-call that called one new
//! station after another would never stop without the operator.
//!
//! Where it differs from WSJT-X, on purpose:
//! * a QSO is logged when the exchange is complete: both reports through and both acknowledged,
//!   at whichever message completes it. WSJT-X logs when its first 73 goes out, and it sends one
//!   to an RR73 that came instead of a report;
//! * a 73 in answer to our R-report completes the QSO as an RR73 would; WSJT-X keeps sending the
//!   R-report;
//! * a station is called at most [`Limits::calls`] times, and one message goes to a partner at
//!   most [`Limits::repeats`] times in a row; a station left at a limit is not started with again
//!   until the operator picks it or changes the mode. WSJT-X has only its watchdog, by time;
//! * a station the country filter hides is never answered when it starts a QSO, whatever it sends
//!   (the case `wsjt-z/.uaham/CHANGELOG.md` describes); only a QSO under way is carried on.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::grid::Grid;
use crate::marks::Marks;
use crate::message::{
    Exchange, Message, base_call, cq_message, report_text, same_station, standard_messages,
};

/// One of the six messages of WSJT-X's "1" tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tx {
    /// The call: `K1ABC UR3PKI KN29`.
    Tx1,
    /// The report: `K1ABC UR3PKI -10`.
    Tx2,
    /// The report with a roger: `K1ABC UR3PKI R-10`.
    Tx3,
    /// `K1ABC UR3PKI RR73`, or `RRR`.
    Tx4,
    /// `K1ABC UR3PKI 73`.
    Tx5,
    /// The CQ: `CQ UR3PKI KN29`.
    Tx6,
}

/// How the machine finds the station of the next QSO.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Automation {
    /// The operator starts each QSO, with a CQ or a double-click on a decode, and the machine
    /// carries it to its end, answering whoever calls the CQ. After the QSO the permission to
    /// transmit is gone.
    #[default]
    Manual,
    /// CQ, answer, log, CQ again.
    AutoCq,
    /// Call the station the priorities put first among those calling CQ, and the next one after
    /// each QSO. A station that calls us is answered first.
    AutoCall,
}

/// The attempt limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Limits {
    /// How many times a station is called before the machine leaves it.
    pub calls: u8,
    /// How many times in a row one message goes to a partner before the machine leaves the QSO.
    pub repeats: u8,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            calls: 4,
            repeats: 6,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub my_call: String,
    pub my_grid: Option<Grid>,
    pub automation: Automation,
    /// RR73 rather than RRR in Tx4.
    pub rr73: bool,
    pub limits: Limits,
    /// The Tx watchdog, in periods: this many with transmitting allowed and the operator away
    /// take the permission. 0 is off. The engine makes it of WSJT-X's minutes.
    pub watchdog: u32,
}

impl Settings {
    /// Manual mode, RR73, the default limits, no watchdog.
    pub fn new(my_call: &str, my_grid: Option<Grid>) -> Self {
        Settings {
            my_call: my_call.trim().to_ascii_uppercase(),
            my_grid,
            automation: Automation::Manual,
            rr73: true,
            limits: Limits::default(),
            watchdog: 0,
        }
    }
}

/// One decode as the machine sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    pub message: Message,
    /// The signal, dB: what a report to the sender says.
    pub snr: i32,
    pub marks: Marks,
}

/// What the operator does.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// "Enable Tx": the one way the permission to transmit is given.
    EnableTx,
    /// "Halt Tx": the permission is gone and a transmission under way stops at once. The QSO stays,
    /// to be taken up again with [`Command::EnableTx`].
    Stop,
    /// A double-click on a decode heard in `period`: work its sender, from where the message
    /// leaves the exchange. It does not allow transmitting.
    Call {
        heard: Heard,
        period: u64,
    },
    /// Leave the partner and call CQ.
    Cq,
    /// Send this message next: a click on Tx1–Tx6. Tx6 is [`Command::Cq`].
    Select(Tx),
    /// Transmit in the even periods (`true`, WSJT-X's "Tx even/1st") or in the odd ones.
    TxFirst(bool),
    Automation(Automation),
    /// The operator is at the station: a key or a click in the program (WSJT-X's
    /// `MainWindow::eventFilter`). It restarts the Tx watchdog and allows nothing.
    Activity,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// What the decoder found in `period`. More can come for the same period later, from the
    /// background wave: it moves a QSO on but starts none.
    Decodes {
        period: u64,
        heard: Vec<Heard>,
    },
    /// Time to decide what goes out in `period`: the engine sends it once the fast decodes of the
    /// period before are in.
    Slot {
        period: u64,
    },
    Operator(Command),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Send `text` in `period`.
    Transmit { period: u64, text: String },
    /// Stop transmitting now and release PTT.
    Halt,
    /// A complete QSO, for the log.
    Log(Contact),
}

/// A complete QSO.
#[derive(Clone, Debug, PartialEq)]
pub struct Contact {
    pub call: String,
    pub grid: Option<Grid>,
    /// The reports as they went over the air: `-10`, `+05`.
    pub rst_sent: String,
    pub rst_rcvd: String,
    /// The period the QSO started in, and the one that completed it.
    pub first: u64,
    pub last: u64,
}

/// The station of the QSO under way.
#[derive(Clone, Debug, PartialEq)]
pub struct Partner {
    pub call: String,
    pub grid: Option<Grid>,
    /// The signal our report is made of: the latest heard, until a report has gone out.
    pub snr: i32,
    pub rst_sent: Option<i8>,
    pub rst_rcvd: Option<i8>,
    /// They acknowledged our report: an R-report, RRR, RR73, or 73 to our R-report.
    pub acked: bool,
    /// We acknowledged theirs: our R-report, RRR or RR73 went out.
    pub rogered: bool,
    pub logged: bool,
    /// Nothing more is expected: their 73 came after our RR73 or RRR.
    done: bool,
    /// They answered another station and never us.
    busy: bool,
    /// The period they last sent us something in.
    heard: Option<u64>,
    /// The last message that went to them, and how many times in a row.
    sent: Option<Tx>,
    repeats: u8,
    first: u64,
}

impl Partner {
    fn new(call: &str, grid: Option<Grid>, snr: i32, first: u64) -> Self {
        Partner {
            call: call.to_string(),
            grid,
            snr,
            rst_sent: None,
            rst_rcvd: None,
            acked: false,
            rogered: false,
            logged: false,
            done: false,
            busy: false,
            heard: None,
            sent: None,
            repeats: 0,
            first,
        }
    }
}

/// The QSO automaton. Transmitting is off until the operator allows it.
#[derive(Clone, Debug)]
pub struct QsoStateMachine {
    settings: Settings,
    tx_enabled: bool,
    tx_first: bool,
    next: Tx,
    partner: Option<Partner>,
    /// The partner of the QSO just over, while it may still miss our RR73.
    last: Option<Partner>,
    /// The decodes of the latest period heard: the stations a new QSO can start with.
    heard: Vec<Heard>,
    heard_period: Option<u64>,
    /// The stations left at the attempt limit, by base callsign: none is started with again
    /// until the operator picks it or changes the mode.
    given_up: BTreeSet<String>,
    /// The latest period decided on: where "now" is for the watchdog.
    now: Option<u64>,
    /// The period the Tx watchdog counts from.
    watchdog_from: Option<u64>,
    /// The watchdog took the permission, and the operator has not been back since.
    watchdog_tripped: bool,
    /// The text that went out last: a QSO that moves on changes it.
    last_sent: Option<String>,
}

impl QsoStateMachine {
    pub fn new(settings: Settings) -> Self {
        QsoStateMachine {
            settings,
            tx_enabled: false,
            tx_first: true,
            next: Tx::Tx6,
            partner: None,
            last: None,
            heard: Vec::new(),
            heard_period: None,
            given_up: BTreeSet::new(),
            now: None,
            watchdog_from: None,
            watchdog_tripped: false,
            last_sent: None,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn tx_enabled(&self) -> bool {
        self.tx_enabled
    }

    /// Whether the station transmits in the even periods.
    pub fn tx_first(&self) -> bool {
        self.tx_first
    }

    /// The message that goes out next.
    pub fn next(&self) -> Tx {
        self.next
    }

    pub fn partner(&self) -> Option<&Partner> {
        self.partner.as_ref()
    }

    /// WSJT-X's "WD:Nm" in periods: how many are left on the Tx watchdog, none while it is off.
    /// It runs only while transmitting is allowed.
    pub fn watchdog_left(&self) -> Option<u64> {
        let limit = u64::from(self.settings.watchdog);
        if limit == 0 {
            return None;
        }
        if self.watchdog_tripped {
            return Some(0);
        }
        match (self.tx_enabled, self.watchdog_from, self.now) {
            (true, Some(from), Some(now)) => Some((from + limit).saturating_sub(now)),
            _ => Some(limit),
        }
    }

    /// The watchdog took the permission to transmit ("Runaway Tx watchdog"), and the operator has
    /// not been back since.
    pub fn watchdog_tripped(&self) -> bool {
        self.watchdog_tripped
    }

    /// A new limit for the Tx watchdog, in periods; the QSO is not touched.
    pub fn set_watchdog(&mut self, periods: u32) {
        self.settings.watchdog = periods;
    }

    /// Tx1–Tx6 as the "1" tab shows them: Tx1–Tx5 empty with no partner.
    pub fn messages(&self) -> [String; 6] {
        let s = &self.settings;
        match &self.partner {
            Some(p) => standard_messages(&s.my_call, s.my_grid, &p.call, report_of(p), s.rr73),
            None => {
                let mut m: [String; 6] = Default::default();
                m[5] = cq_message(&s.my_call, s.my_grid);
                m
            }
        }
    }

    /// The machine's one step: an event in, the actions out.
    pub fn handle(&mut self, event: Event) -> Vec<Action> {
        let mut out = Vec::new();
        match event {
            Event::Decodes { period, heard } => self.decodes(period, heard, &mut out),
            Event::Slot { period } => self.slot(period, &mut out),
            Event::Operator(command) => self.command(command, &mut out),
        }
        out
    }

    fn is_me(&self, call: &str) -> bool {
        same_station(call, &self.settings.my_call)
    }

    fn command(&mut self, command: Command, out: &mut Vec<Action>) {
        if command != Command::Stop {
            self.restart_watchdog();
        }
        match command {
            Command::EnableTx => self.tx_enabled = true,
            Command::Stop => {
                self.tx_enabled = false;
                out.push(Action::Halt);
            }
            Command::Call { heard, period } => self.call(&heard, period, out),
            Command::Cq | Command::Select(Tx::Tx6) => {
                self.partner = None;
                self.next = Tx::Tx6;
            }
            Command::Select(tx) => {
                if self.partner.is_some() {
                    self.next = tx;
                }
            }
            Command::TxFirst(first) => self.tx_first = first,
            Command::Automation(automation) => {
                self.settings.automation = automation;
                self.given_up.clear();
            }
            Command::Activity => {}
        }
    }

    /// The operator is back, or a partner moved the QSO on: the watchdog counts afresh.
    fn restart_watchdog(&mut self) {
        self.watchdog_from = self.now;
        self.watchdog_tripped = false;
    }

    /// The operator picked a decode: `processMessage` after a double-click.
    fn call(&mut self, heard: &Heard, period: u64, out: &mut Vec<Action>) {
        let from = heard.message.from().to_string();
        if self.is_me(&from) {
            return;
        }
        let to_me = match &heard.message {
            Message::To { to, exchange, .. } if self.is_me(to) => Some(*exchange),
            _ => None,
        };
        // Not the final 73 of a QSO: there is nothing left to answer.
        if to_me == Some(Exchange::SeventyThree) {
            return;
        }
        let grid = match &heard.message {
            Message::Cq { grid, .. }
            | Message::To {
                exchange: Exchange::Call(grid),
                ..
            } => *grid,
            Message::To { .. } => None,
        };
        self.given_up.remove(&base_call(&from).to_ascii_uppercase());
        self.tx_first = (period + 1).is_multiple_of(2);
        match to_me {
            Some(exchange) => {
                self.partner = Some(Partner::new(&from, grid, heard.snr, period));
                self.answer(exchange, heard.snr, period, out);
            }
            None => {
                self.partner = Some(Partner::new(&from, grid, heard.snr, period + 1));
                self.next = Tx::Tx1;
            }
        }
    }

    fn decodes(&mut self, period: u64, heard: Vec<Heard>, out: &mut Vec<Action>) {
        for h in &heard {
            let Message::To { to, from, exchange } = &h.message else {
                continue;
            };
            if self.is_me(from) {
                continue;
            }
            if !self.is_me(to) {
                // The station we call answers another one: it has not heard us.
                if let Some(p) = &mut self.partner
                    && same_station(&p.call, from)
                    && p.heard.is_none()
                {
                    p.busy = true;
                }
                continue;
            }
            // The partner of the QSO just over has not had our RR73: take it up again.
            if self.partner.is_none()
                && matches!(exchange, Exchange::RogerReport(_))
                && let Some(last) = self
                    .last
                    .take_if(|l| same_station(&l.call, from) && l.sent == Some(Tx::Tx4))
            {
                self.partner = Some(Partner {
                    done: false,
                    ..last
                });
            }
            if self
                .partner
                .as_ref()
                .is_some_and(|p| same_station(&p.call, from))
            {
                self.answer(*exchange, h.snr, period, out);
            }
        }
        match self.heard_period {
            Some(p) if p == period => self.heard.extend(heard),
            Some(p) if p > period => {}
            _ => {
                self.heard = heard;
                self.heard_period = Some(period);
            }
        }
    }

    /// A message from the partner to us moves the exchange on: `processMessage`.
    fn answer(&mut self, exchange: Exchange, snr: i32, period: u64, out: &mut Vec<Action>) {
        let Some(p) = &mut self.partner else {
            return;
        };
        if p.heard.is_some_and(|h| h > period) {
            return;
        }
        p.heard = Some(period);
        p.busy = false;
        if p.rst_sent.is_none() {
            p.snr = snr;
        }
        match exchange {
            Exchange::Call(grid) => {
                p.grid = grid.or(p.grid);
                self.next = Tx::Tx2;
            }
            Exchange::Report(report) => {
                p.rst_rcvd = Some(report);
                self.next = Tx::Tx3;
            }
            Exchange::RogerReport(report) => {
                p.rst_rcvd = Some(report);
                p.acked = true;
                self.next = Tx::Tx4;
            }
            // An RR73 that came instead of a report acknowledges nothing we can log.
            Exchange::Rrr | Exchange::Rr73 if p.rogered => {
                p.acked = true;
                self.next = Tx::Tx5;
            }
            Exchange::Rrr | Exchange::Rr73 => {}
            Exchange::SeventyThree => match p.sent {
                Some(Tx::Tx4 | Tx::Tx5) => p.done = true,
                Some(Tx::Tx3) => {
                    p.acked = true;
                    self.next = Tx::Tx5;
                }
                _ => {}
            },
        }
        self.complete(period, out);
    }

    /// Log the QSO once the exchange is complete: both reports through and both acknowledged.
    fn complete(&mut self, period: u64, out: &mut Vec<Action>) {
        let Some(p) = &mut self.partner else {
            return;
        };
        if p.logged || !p.acked || !p.rogered {
            return;
        }
        let (Some(sent), Some(rcvd)) = (p.rst_sent, p.rst_rcvd) else {
            return;
        };
        p.logged = true;
        out.push(Action::Log(Contact {
            call: p.call.clone(),
            grid: p.grid,
            rst_sent: report_text(sent),
            rst_rcvd: report_text(rcvd),
            first: p.first,
            last: period,
        }));
    }

    fn slot(&mut self, period: u64, out: &mut Vec<Action>) {
        self.now = Some(period);
        if !self.tx_enabled {
            // No countdown while transmitting is not allowed (`update_watchdog_label`).
            self.watchdog_from = Some(period);
            return;
        }
        let limit = u64::from(self.settings.watchdog);
        let from = *self.watchdog_from.get_or_insert(period);
        if limit > 0 && period >= from + limit {
            // `MainWindow::tx_watchdog (true)`: the permission goes, the QSO stays.
            self.tx_enabled = false;
            self.watchdog_tripped = true;
            return;
        }
        let ours = period.is_multiple_of(2) == self.tx_first;
        let before = period.checked_sub(1);
        if let Some(p) = &self.partner {
            let answered = p.heard.is_some() && p.heard == before;
            if !answered && !ours {
                return;
            }
            // Our RR73 or 73 went out and nothing asks for it again; or their 73 closed it.
            let over = p.done
                || p.sent == Some(Tx::Tx5)
                || (!answered && p.sent == Some(Tx::Tx4) && self.settings.rr73);
            let limit = match self.next {
                Tx::Tx1 => self.settings.limits.calls,
                _ => self.settings.limits.repeats,
            };
            let spent = p.sent == Some(self.next) && p.repeats >= limit;
            if over {
                self.leave(End::Done);
            } else if spent {
                self.leave(End::Spent);
            } else if p.busy {
                self.leave(End::Busy);
            } else {
                if answered {
                    self.tx_first = period.is_multiple_of(2);
                }
                self.transmit(period, out);
                return;
            }
            if !self.tx_enabled {
                return;
            }
        }
        // No QSO under way: start one with the best station heard in the period before.
        if before.is_some()
            && self.heard_period == before
            && let Some(h) = self.pick()
        {
            self.start(h, period - 1, out);
            self.tx_first = period.is_multiple_of(2);
            self.transmit(period, out);
        } else if ours && self.settings.automation != Automation::AutoCall {
            self.next = Tx::Tx6;
            self.transmit(period, out);
        }
    }

    /// The QSO is over. In manual mode the permission goes with it.
    fn leave(&mut self, end: End) {
        let p = self.partner.take();
        match (end, p) {
            (End::Done, p) => self.last = p,
            (End::Spent, Some(p)) if self.settings.automation != Automation::Manual => {
                self.given_up
                    .insert(base_call(&p.call).to_ascii_uppercase());
            }
            _ => {}
        }
        self.next = Tx::Tx6;
        if self.settings.automation == Automation::Manual {
            self.tx_enabled = false;
        }
    }

    /// The station to start a QSO with: one calling us, the best of them first; in auto-call
    /// mode, failing that, the best station calling CQ. None the filter hides, none left at the
    /// attempt limit.
    fn pick(&self) -> Option<Heard> {
        let callers = self.heard.iter().filter(|h| {
            matches!(&h.message, Message::To { to, from, exchange: Exchange::Call(_) | Exchange::Report(_) }
                if self.is_me(to) && !self.is_me(from) && !self.left(from))
                && !h.marks.hidden
        });
        if let Some(h) = best(callers) {
            return Some(h.clone());
        }
        if self.settings.automation != Automation::AutoCall {
            return None;
        }
        let cqs = self.heard.iter().filter(|h| {
            matches!(&h.message, Message::Cq { from, .. } if !self.is_me(from) && !self.left(from))
                && !h.marks.hidden
                && !h.marks.worked
                && !h.marks.cq_elsewhere
        });
        best(cqs).cloned()
    }

    fn left(&self, call: &str) -> bool {
        self.given_up
            .contains(&base_call(call).to_ascii_uppercase())
    }

    fn start(&mut self, h: Heard, period: u64, out: &mut Vec<Action>) {
        match h.message {
            Message::Cq { from, grid, .. } => {
                self.partner = Some(Partner::new(&from, grid, h.snr, period + 1));
                self.next = Tx::Tx1;
            }
            Message::To { from, exchange, .. } => {
                self.partner = Some(Partner::new(&from, None, h.snr, period));
                self.answer(exchange, h.snr, period, out);
            }
        }
    }

    fn transmit(&mut self, period: u64, out: &mut Vec<Action>) {
        let tx = self.next;
        if let Some(p) = &mut self.partner {
            if matches!(tx, Tx::Tx2 | Tx::Tx3) && p.rst_sent.is_none() {
                p.rst_sent = Some(report_of(p));
            }
            if matches!(tx, Tx::Tx3 | Tx::Tx4) {
                p.rogered = true;
            }
            if p.sent == Some(tx) {
                p.repeats = p.repeats.saturating_add(1);
            } else {
                p.sent = Some(tx);
                p.repeats = 1;
            }
        }
        let text = self.messages()[tx as usize].clone();
        if !matches!(tx, Tx::Tx1 | Tx::Tx6) && self.last_sent.as_ref() != Some(&text) {
            self.restart_watchdog();
        }
        self.last_sent = Some(text.clone());
        out.push(Action::Transmit { period, text });
        self.complete(period, out);
    }
}

/// How a QSO ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    /// Done: logged, or as far as it goes.
    Done,
    /// The attempt limit.
    Spent,
    /// The station we called answered another.
    Busy,
}

/// The report for the partner: the one sent, or their signal as a report can carry it.
fn report_of(p: &Partner) -> i8 {
    p.rst_sent.unwrap_or(p.snr.clamp(-50, 49) as i8)
}

/// The station the plan's order puts first: a new country, a new square, the farther, the
/// stronger. Of equals, the first decoded.
fn best<'a>(heard: impl Iterator<Item = &'a Heard>) -> Option<&'a Heard> {
    let rank = |h: &Heard| {
        let m = &h.marks;
        (
            m.new_entity,
            m.new_square,
            m.km.map_or(-1, |km| km.round() as i64),
            h.snr,
        )
    };
    heard.fold(None, |top, h| match top {
        Some(t) if rank(t) >= rank(h) => Some(t),
        _ => Some(h),
    })
}

#[cfg(test)]
mod tests;
