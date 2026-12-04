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
//!   (the case `wsjt-z/.uaham/CHANGELOG.md` describes); only a QSO under way is carried on;
//! * what a message gives the partner for the log, a report or a roger, is read from its text as
//!   it went out, whichever box it was written in: free text in Tx3 acknowledges nothing. WSJT-X
//!   goes by the box;
//! * a callsign typed into DX Call is the partner at once, Tx1 its call; WSJT-X makes the messages
//!   only when "Generate Std Msgs" is clicked;
//! * WSJT-Z's "Pounce" waits with the permission the operator gave and calls only with it; WSJT-Z
//!   gives the permission itself (`auto_tx_mode (true)`).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::grid::Grid;
use crate::marks::Marks;
use crate::message::{
    Exchange, Message, base_call, cq_message, is_callsign, on_air, report_text, same_station,
    standard_messages,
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
    /// leaves the exchange. It does not allow transmitting. It ends [`Command::Pounce`].
    Call {
        heard: Heard,
        period: u64,
    },
    /// Send this message next: a click on Tx1–Tx6 under "Next". Tx6 leaves the partner to call
    /// CQ, and ends [`Command::Pounce`]. With no partner only a message the operator wrote can be
    /// picked, the others being empty. The message's attempts count afresh.
    Select(Tx),
    /// WSJT-X's "Now" buttons (`on_txb1_clicked`…): [`Command::Select`], and when `under_way`
    /// names the period of a transmission under way or decided on, the message goes out in it at
    /// once, in place of the one there (`m_restart`).
    Now {
        tx: Tx,
        under_way: Option<u64>,
    },
    /// The operator wrote one of Tx1–Tx6 (WSJT-X's `tx1`…`tx6` boxes): it goes out as
    /// [`on_air`] makes it, and an empty one gives the standard message back. Texts in Tx1–Tx4 go
    /// with the partner, the one in Tx5 when another callsign comes (`genStdMsgs`: "only update
    /// tx5 when forced or callsign changes"); one in Tx6, a directed CQ, stays.
    Message {
        tx: Tx,
        text: String,
    },
    /// "Generate Std Msgs": Tx1–Tx4 are the standard messages again, and with a partner Tx1 goes
    /// next (`on_genStdMsgsPushButton_clicked`).
    Generate,
    /// WSJT-X's "DX Call", typed in: another callsign is a new partner, to be called with Tx1, and
    /// the partner's own leaves the QSO as it is. An empty one ends the QSO as the end of one
    /// does: no partner, Tx6 next, and in manual mode no permission to transmit.
    DxCall(String),
    /// WSJT-X's "DX Grid", typed in: the partner's square, for the log.
    DxGrid(Option<Grid>),
    /// WSJT-X's "Report", dB: what our messages report to the partner, for the rest of the QSO;
    /// Tx1–Tx4 are made again with it.
    Report(i8),
    /// WSJT-Z's "Pounce": nothing goes out while it waits; once the partner calls CQ or signs off
    /// to another station ([`QsoStateMachine::pounces_on`]), the engine calls it with
    /// [`Command::Call`], as a double-click would. Auto CQ and auto-call end it.
    Pounce(bool),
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
    /// The signal our report is made of: the latest heard, until the report is fixed.
    pub snr: i32,
    /// The report in our latest message that carried one, as it went out.
    pub rst_sent: Option<i8>,
    pub rst_rcvd: Option<i8>,
    /// The report our messages give, fixed once one has gone out or the operator set it.
    report: Option<i8>,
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
            report: None,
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
    /// The operator's texts for Tx1–Tx6, in place of the standard ones ([`Command::Message`]).
    texts: [Option<String>; 6],
    /// The base callsign of the latest partner: Tx5's text goes when another comes.
    last_call: Option<String>,
    /// WSJT-X's "Report" with no partner: what a callsign typed into DX Call starts with. Like
    /// WSJT-X's box, it keeps the last partner's.
    report: i8,
    /// WSJT-Z's "Pounce" waits.
    pounce: bool,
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
            texts: Default::default(),
            last_call: None,
            // WSJT-X's `rptSpinBox` starts at -15.
            report: -15,
            pounce: false,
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

    /// Tx1–Tx6 as the "1" tab shows them: the standard messages, Tx1–Tx5 empty with no partner,
    /// and the operator's texts in their place.
    pub fn messages(&self) -> [String; 6] {
        let s = &self.settings;
        let mut m = match &self.partner {
            Some(p) => standard_messages(&s.my_call, s.my_grid, &p.call, report_of(p), s.rr73),
            None => {
                let mut m: [String; 6] = Default::default();
                m[5] = cq_message(&s.my_call, s.my_grid);
                m
            }
        };
        for (m, text) in m.iter_mut().zip(&self.texts) {
            if let Some(text) = text {
                m.clone_from(text);
            }
        }
        m
    }

    /// WSJT-X's "Report": what our messages report to the partner; with none, what a callsign
    /// typed into DX Call starts with.
    pub fn report(&self) -> i8 {
        self.partner.as_ref().map_or(self.report, report_of)
    }

    /// WSJT-Z's "Pounce" waits.
    pub fn pounce(&self) -> bool {
        self.pounce
    }

    /// Whether `heard` ends Pounce's wait: transmitting is allowed, and the partner calls CQ or
    /// signs off to another station (WSJT-Z's `callsignFiltered`: "CQ or 73"). The engine then
    /// calls it as a double-click on the decode would ([`Command::Call`]). Without the
    /// permission Pounce waits on: WSJT-Z gives it (`auto_tx_mode (true)`), and here only the
    /// operator does.
    pub fn pounces_on(&self, heard: &Message) -> bool {
        let Some(p) = &self.partner else {
            return false;
        };
        if !self.pounce || !self.tx_enabled {
            return false;
        }
        match heard {
            Message::Cq { from, .. } => same_station(from, &p.call),
            Message::To {
                to,
                from,
                exchange: Exchange::Rr73 | Exchange::SeventyThree,
            } => same_station(from, &p.call) && !self.is_me(to),
            Message::To { .. } => false,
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
            Command::Call { heard, period } => {
                self.pounce = false;
                self.call(&heard, period, out);
            }
            Command::Select(tx) => self.choose(tx),
            Command::Now { tx, under_way } => {
                self.choose(tx);
                if let Some(period) = under_way
                    && self.next == tx
                    && self.tx_enabled
                    && !self.pounce
                {
                    self.transmit(period, out);
                }
            }
            Command::Message { tx, text } => {
                let text = on_air(&text);
                self.texts[tx as usize] = (!text.is_empty()).then_some(text);
                // A text emptied that was to go out with no partner: the CQ instead.
                if self.partner.is_none() && self.messages()[self.next as usize].is_empty() {
                    self.next = Tx::Tx6;
                }
            }
            Command::Generate => {
                self.texts[..4].fill(None);
                if self.partner.is_some() {
                    self.choose(Tx::Tx1);
                }
            }
            Command::DxCall(call) => self.dx_call(&call),
            Command::DxGrid(grid) => {
                if let Some(p) = &mut self.partner {
                    p.grid = grid;
                }
            }
            Command::Report(report) => {
                // `on_rptSpinBox_valueChanged`: the messages are made again with the new report.
                let report = report.clamp(-50, 49);
                self.report = report;
                if let Some(p) = &mut self.partner {
                    p.report = Some(report);
                }
                self.texts[..4].fill(None);
            }
            Command::Pounce(on) => self.pounce = on,
            Command::TxFirst(first) => self.tx_first = first,
            Command::Automation(automation) => {
                self.settings.automation = automation;
                self.given_up.clear();
                // WSJT-Z: Pounce turns Auto CQ and Auto Call off, so they turn it off here.
                if automation != Automation::Manual {
                    self.pounce = false;
                }
            }
            Command::Activity => {}
        }
    }

    /// The operator's choice of the next message ("Next", "Now"). Tx6 leaves the partner to call
    /// CQ and ends Pounce; another is taken if it has a text, and its attempts count afresh.
    fn choose(&mut self, tx: Tx) {
        if tx == Tx::Tx6 {
            self.pounce = false;
            self.drop_partner();
            self.next = Tx::Tx6;
        } else if !self.messages()[tx as usize].is_empty() {
            self.next = tx;
            if let Some(p) = &mut self.partner {
                p.repeats = 0;
            }
        }
    }

    /// A callsign typed into DX Call.
    fn dx_call(&mut self, call: &str) {
        let call = call.trim().to_ascii_uppercase();
        if call.is_empty() {
            // Ending a QSO that is there; with none there is nothing to end.
            if self.partner.is_some() {
                self.pounce = false;
                self.drop_partner();
                self.next = Tx::Tx6;
                if self.settings.automation == Automation::Manual {
                    self.tx_enabled = false;
                }
            }
            return;
        }
        if !is_callsign(&call) || self.partner.as_ref().is_some_and(|p| p.call == call) {
            return;
        }
        self.given_up.remove(base_call(&call));
        // Not heard yet: the report is "Report"'s, and the QSO starts when the first call goes
        // out (`transmit`).
        let report = i32::from(self.report());
        self.set_partner(Partner::new(&call, None, report, u64::MAX));
        self.next = Tx::Tx1;
    }

    /// The partner goes: Tx1–Tx4 are the standard messages again, and "Report" keeps its report.
    fn drop_partner(&mut self) -> Option<Partner> {
        self.texts[..4].fill(None);
        let p = self.partner.take();
        if let Some(p) = &p {
            self.report = report_of(p);
        }
        p
    }

    /// A new partner. The text in Tx5 goes too if the callsign is another (`genStdMsgs`).
    fn set_partner(&mut self, p: Partner) {
        self.drop_partner();
        let call = base_call(&p.call).to_ascii_uppercase();
        if self.last_call.as_ref() != Some(&call) {
            self.texts[4] = None;
            self.last_call = Some(call);
        }
        self.partner = Some(p);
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
        // The partner called again, as Pounce calls it, keeps the square it had: one typed into
        // DX Grid goes to the log.
        let grid = grid.or_else(|| {
            let p = self.partner.as_ref()?;
            same_station(&p.call, &from).then_some(p.grid?)
        });
        self.given_up.remove(&base_call(&from).to_ascii_uppercase());
        self.tx_first = (period + 1).is_multiple_of(2);
        match to_me {
            Some(exchange) => {
                self.set_partner(Partner::new(&from, grid, heard.snr, period));
                self.answer(exchange, heard.snr, period, out);
            }
            None => {
                self.set_partner(Partner::new(&from, grid, heard.snr, period + 1));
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
                self.set_partner(Partner {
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
        if p.report.is_none() {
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
            first: p.first.min(period),
            last: period,
        }));
    }

    fn slot(&mut self, period: u64, out: &mut Vec<Action>) {
        self.now = Some(period);
        if !self.tx_enabled || self.pounce {
            // No countdown while transmitting is not allowed (`update_watchdog_label`), nor while
            // Pounce waits with nothing going out: WSJT-Z waits with "Enable Tx" off.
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
        } else if ours {
            // A message the operator wrote and picked goes out as it is, as WSJT-X sends whichever
            // box is picked; else the CQ, which auto-call never sends.
            if self.next == Tx::Tx6 || self.messages()[self.next as usize].is_empty() {
                if self.settings.automation == Automation::AutoCall {
                    return;
                }
                self.next = Tx::Tx6;
            }
            self.transmit(period, out);
        }
    }

    /// The QSO is over. In manual mode the permission goes with it.
    fn leave(&mut self, end: End) {
        let p = self.drop_partner();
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
                self.set_partner(Partner::new(&from, grid, h.snr, period + 1));
                self.next = Tx::Tx1;
            }
            Message::To { from, exchange, .. } => {
                self.set_partner(Partner::new(&from, None, h.snr, period));
                self.answer(exchange, h.snr, period, out);
            }
        }
    }

    fn transmit(&mut self, period: u64, out: &mut Vec<Action>) {
        let tx = self.next;
        let text = self.messages()[tx as usize].clone();
        // What the message tells the partner, read as the partner will read it: a report or a
        // roger counts for the log only if it went out (rule 6), whichever box it was written in.
        let told = match Message::parse(&text) {
            Some(Message::To { to, from, exchange }) if self.is_me(&from) => Some((to, exchange)),
            _ => None,
        };
        if let Some(p) = &mut self.partner {
            // A QSO with a callsign typed in starts with the first call.
            p.first = p.first.min(period);
            if let Some((to, exchange)) = &told
                && same_station(to, &p.call)
            {
                if let Exchange::Report(r) | Exchange::RogerReport(r) = *exchange {
                    p.rst_sent = Some(r);
                    p.report.get_or_insert(r);
                }
                if matches!(
                    exchange,
                    Exchange::RogerReport(_) | Exchange::Rrr | Exchange::Rr73
                ) {
                    p.rogered = true;
                }
            }
            if p.sent == Some(tx) {
                p.repeats = p.repeats.saturating_add(1);
            } else {
                p.sent = Some(tx);
                p.repeats = 1;
            }
        }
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

/// The report for the partner: the one fixed, or their signal as a report can carry it.
fn report_of(p: &Partner) -> i8 {
    p.report.unwrap_or(p.snr.clamp(-50, 49) as i8)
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
