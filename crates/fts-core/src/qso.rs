// SPDX-License-Identifier: GPL-3.0-only
//! The QSO automaton: what goes out in the next period, and when a QSO is complete enough to log.
//!
//! The exchange follows WSJT-X 3.0.2 (`widgets/mainwindow.cpp`: `processMessage` answers a
//! message, `auto_sequence` decides which messages are answered, `genStdMsgs` writes Tx1–Tx6).
//! Auto-CQ and auto-call are WSJT-Z's (`widgets/mainwindow.cpp`), with the order of the project's
//! plan: a new country first, then a new square, then distance, then signal. WSJT-Z's own orders
//! ("Priority"), its mode switching between the two and its "Auto ignore" are there to choose.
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
//! A Hound is WSJT-X's side of FT8's DXpedition mode ("Special operating activity: Hound",
//! `SpecOp::HOUND`): it calls the Fox with Tx1 in the odd periods, answers the Fox's report, in a
//! standard message or in its DXpedition message, with Tx3, and the Fox's RR73 ends the QSO with
//! no 73. Only Tx1 and Tx3 go out, never a CQ, and only to the Fox the operator picked; the calls
//! have no limit but the Hound watchdog's ([`HOUND_WATCHDOG`]), and the Fox's every report starts
//! the count of R-reports afresh, as WSJT-X starts its Tx3 timeout afresh (`hound_reply`).
//!
//! Where it differs from WSJT-X, on purpose:
//! * a QSO is logged when the exchange is complete: both reports through and both acknowledged,
//!   at whichever message completes it. WSJT-X logs when its first 73 goes out, and it sends one
//!   to an RR73 that came instead of a report;
//! * a 73 in answer to our R-report completes the QSO as an RR73 would; WSJT-X keeps sending the
//!   R-report;
//! * a QSO left before it was logged, for another station or for the CQ, goes on where it was when
//!   the operator picks the station's R-report, RRR or RR73, its double-click on the partner's own
//!   included: what went over the air in it comes back with the station, and it is logged as it
//!   went. WSJT-X logs the report of the last message that carried one, to whichever station it
//!   went (`m_rptSent`);
//! * a station is called at most [`Limits::calls`] times, and one message goes to a partner at
//!   most [`Limits::repeats`] times in a row; a station left at a limit is not started with again
//!   until the operator picks it or changes the mode. WSJT-X has only its watchdog, by time;
//! * a station the country filter hides is never answered when it starts a QSO, whatever it sends
//!   (the case `wsjt-z/.uaham/CHANGELOG.md` describes); a QSO under way with it is carried on, as
//!   a hunt and the continents only hide. A station of an excluded country is not answered at
//!   all, wherever in an exchange its message belongs: it starts no QSO, takes up again none that
//!   is over and moves none on. The engine sees to the rest: it takes no such station for the
//!   partner, whoever names it, and sends no message to one;
//! * what a message gives the partner for the log, a report or a roger, is read from its text as
//!   it went out, whichever box it was written in: free text in Tx3 acknowledges nothing. WSJT-X
//!   goes by the box;
//! * a callsign typed into DX Call is the partner at once, Tx1 its call; WSJT-X makes the messages
//!   only when "Generate Std Msgs" is clicked;
//! * WSJT-Z's "Pounce" waits with the permission the operator gave and calls only with it; WSJT-Z
//!   gives the permission itself (`auto_tx_mode (true)`);
//! * WSJT-Z's mode switching counts only while transmitting is allowed, and a switch leaves the Tx
//!   watchdog running. In WSJT-Z the switch to Auto CQ restarts the watchdog, and its auto-call
//!   turns transmitting on and off by itself;
//! * with "AutoCQ alternate even/odd" each Auto CQ turn that mode switching starts transmits in the
//!   other periods than the last one did. WSJT-Z turns "Tx even/1st" over whenever Auto CQ is
//!   checked, so its turns start one period late rather than alternate;
//! * the Tx watchdog takes the permission in Auto CQ too; WSJT-Z goes back to its CQ and transmits
//!   on;
//! * a QSO starts, for the log, as `set_dateTimeQSO` has it: in the period of the call that our
//!   report answers, or of our own call that their report answers, however long we called before.
//!   WSJT-X keeps to that only for a station we call. When it picks a caller itself ("CQ: First"
//!   and the like) it takes the period before, that of our CQ (`now - (m_ntx - 1)` periods); and
//!   a double-click on a new caller loses the time as DX Call changes, so that the log counts it
//!   back from the message picked then, to our report;
//! * a Hound answers the Fox's report only with the permission the operator gave; WSJT-X turns
//!   "Enable Tx" on itself (`hound_reply`). And the Fox's RR73 logs the QSO only once our R-report
//!   went out, as for any QSO; WSJT-X logs on the RR73 alone.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::grid::Grid;
use crate::marks::Marks;
use crate::message::{
    Exchange, Message, UNRESOLVED, base_call, cq_message, is_callsign, is_plain_callsign, on_air,
    report_text, same_station, standard_messages,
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
    /// "Auto Queue", our own: as manual, but after each QSO the next station calling us is
    /// answered with the permission kept, and with nobody calling it goes. No CQ of its own: the
    /// operator lets a pile-up be worked through while away.
    AutoQueue,
}

/// Which of the stations calling CQ auto-call calls: WSJT-Z's "Priority" (`cb_autoCallPriority`,
/// `callsignFiltered`), or the plan's order. Of equals, the first decoded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    /// A new country, a new square, the farther, the stronger.
    #[default]
    NewCountry,
    /// "Last decoded": the latest CQ decoded.
    LastDecoded,
    /// "Signal strength": the strongest.
    Strongest,
    /// "Distance": the farthest; one whose square is not known comes last.
    Farthest,
}

/// WSJT-Z's "Mode switching" (`cb_autoModeSwitch`, `ZProcess`): auto-call for a turn, then Auto CQ
/// for a turn, and over again. A turn is counted in the periods with no QSO under way and nothing
/// going out: for auto-call those it finds nobody to call in, for Auto CQ those after a CQ nobody
/// answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct ModeSwitch {
    pub enabled: bool,
    /// "AutoCall #": auto-call's turn, periods.
    pub auto_call: u16,
    /// "Auto CQ #": Auto CQ's turn, periods.
    pub auto_cq: u16,
    /// "AutoCQ alternate even/odd": each Auto CQ turn transmits in the other periods than the last.
    pub alternate: bool,
    /// WSJT-Z's "Smart Mode Switching", its right-click on the group: auto-call's turn lets the
    /// Tx frequency go where the station called is, Auto CQ's holds it, after a free one is found
    /// (`on_cb_autoModeSwitch_customContextMenuRequested`). The engine does that on
    /// [`Action::Turn`].
    pub smart: bool,
}

impl Default for ModeSwitch {
    /// WSJT-Z's: off, five periods each.
    fn default() -> Self {
        ModeSwitch {
            enabled: false,
            auto_call: 5,
            auto_cq: 5,
            alternate: false,
            smart: false,
        }
    }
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
    /// WSJT-X's Tx1 disabled by a double-click on it: a QSO starts with the report (Tx2), not
    /// with the call that gives the square. A Hound calls the Fox with Tx1 all the same.
    pub skip_tx1: bool,
    pub limits: Limits,
    /// The Tx watchdog, in periods: this many with transmitting allowed and the operator away
    /// take the permission. 0 is off. The engine makes it of WSJT-X's minutes.
    pub watchdog: u32,
    /// Whom auto-call calls first.
    pub priority: Priority,
    pub mode_switch: ModeSwitch,
    /// WSJT-Z's "Auto ignore": when the Tx watchdog runs out on auto-call, the station it called
    /// goes on the ignore list ([`Action::Ignore`]).
    pub auto_ignore: bool,
    /// WSJT-Z's "Treat 73's as CQ": auto-call calls a station that has just signed off with 73 or
    /// RR73 as it calls one calling CQ.
    pub treat_73: bool,
    /// WSJT-X's Hound, of FT8's DXpedition mode: see the module's notes. A Hound has no Auto CQ
    /// and no auto-call.
    pub hound: bool,
}

impl Settings {
    /// Manual mode, RR73, the default limits, no watchdog, no Hound; WSJT-Z's defaults for its
    /// options.
    pub fn new(my_call: &str, my_grid: Option<Grid>) -> Self {
        Settings {
            my_call: my_call.trim().to_ascii_uppercase(),
            my_grid,
            automation: Automation::Manual,
            rr73: true,
            skip_tx1: false,
            limits: Limits::default(),
            watchdog: 0,
            priority: Priority::default(),
            mode_switch: ModeSwitch::default(),
            auto_ignore: true,
            treat_73: false,
            hound: false,
        }
    }
}

/// WSJT-X's Hound watchdog, periods: a Hound still calling the Fox 300 s after the operator's
/// "Enable Tx" loses the permission (`tHound`). Twenty periods of FT8, Hound's one mode.
pub const HOUND_WATCHDOG: u64 = 20;

/// How many QSOs left before they were logged are remembered, the latest first, to be taken up
/// again ([`Partner::take_up`]).
const LEFT: usize = 8;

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
    /// leaves the exchange. It does not allow transmitting. It ends [`Command::Pounce`]. The
    /// decode is boxed: with its marks it is many times the size of any other command.
    Call {
        heard: Box<Heard>,
        period: u64,
    },
    /// "Next" or a double-click on a station in the queue ([`QsoStateMachine::callers`]): work
    /// it from its latest message to us, as [`Command::Call`] does.
    Caller(String),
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
    /// WSJT-X's right-click on Tx5 (`keepTx5`): the text in Tx5 stays when another station
    /// becomes the partner. Like WSJT-X's, it is not kept over a restart.
    KeepTx5(bool),
    /// Transmit in the even periods (`true`, WSJT-X's "Tx even/1st") or in the odd ones.
    TxFirst(bool),
    Automation(Automation),
    /// The operator is at the station: a key or a click in the program (WSJT-X's
    /// `MainWindow::eventFilter`). It restarts the Tx watchdog and allows nothing.
    Activity,
    /// The operator logged a QSO with the station by hand (WSJT-X's "Log QSO"): the QSO with it
    /// under way, just over or left is logged, and the automaton does not log it again.
    Logged(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// What the decoder found in `period`. More can come for the same period later, from the
    /// background wave: it moves a QSO on but starts none. `under_way` is the period of our
    /// transmission under way or decided on, as the engine has it: a decode that comes late and
    /// moves the QSO on puts the next message in its place, as WSJT-X restarts a transmission
    /// from `processMessage` (`m_restart`).
    Decodes {
        period: u64,
        heard: Vec<Heard>,
        under_way: Option<u64>,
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
    /// Put the station on the ignore list: WSJT-Z's "Auto ignore".
    Ignore(String),
    /// Mode switching gave the other mode its turn, before anything of the turn goes out.
    Turn(Automation),
}

/// A complete QSO.
#[derive(Clone, Debug, PartialEq)]
pub struct Contact {
    pub call: String,
    pub grid: Option<Grid>,
    /// The reports as they went over the air: `-10`, `+05`.
    pub rst_sent: String,
    pub rst_rcvd: String,
    /// The period the QSO started in (WSJT-X's `m_dateTimeQSOOn`), and the one that completed
    /// it.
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
    /// The period the QSO started in, once Tx2 or Tx3 was picked: WSJT-X's `m_dateTimeQSOOn`.
    pub started: Option<u64>,
}

impl Partner {
    fn new(call: &str, grid: Option<Grid>, snr: i32) -> Self {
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
            started: None,
        }
    }

    /// WSJT-X's `set_dateTimeQSO`: the QSO started when Tx2 was first picked, or a period before
    /// Tx3 was, in the period our call went out that their report answers: "might have sat on
    /// msg1 for a while". `now` is the period it is picked in; a message picked again changes
    /// nothing.
    fn start(&mut self, tx: Tx, now: u64) {
        let back = u64::from(tx == Tx::Tx3);
        self.started.get_or_insert(now.saturating_sub(back));
    }

    /// A QSO left before it was logged, taken up again: the reports that went over the air in
    /// it both ways, our roger, the report our messages give, the square and the period it
    /// started in come back. What the message picked now gives comes on top.
    fn take_up(&mut self, earlier: Partner) {
        self.grid = self.grid.or(earlier.grid);
        self.rst_sent = earlier.rst_sent;
        self.rst_rcvd = earlier.rst_rcvd;
        self.report = earlier.report;
        self.rogered = earlier.rogered;
        self.started = earlier.started;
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
    /// The partners of the QSOs left before they were logged, the latest first, at most
    /// [`LEFT`]: none of them the partner now.
    left: Vec<Partner>,
    /// The decodes of the latest period heard: the stations a new QSO can start with.
    heard: Vec<Heard>,
    heard_period: Option<u64>,
    /// The stations that called us lately: the queue of a pile-up ([`Self::callers`]).
    callers: Vec<Caller>,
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
    /// The base callsign of the latest partner: Tx5's text goes when another comes, unless it is
    /// kept.
    last_call: Option<String>,
    keep_tx5: bool,
    /// WSJT-X's "Report" with no partner: what a callsign typed into DX Call starts with. Like
    /// WSJT-X's box, it keeps the last partner's.
    report: i8,
    /// WSJT-Z's "Pounce" waits.
    pounce: bool,
    /// Mode switching: the periods left of the mode's turn.
    turn_left: u16,
    /// Whether the latest CQ of Auto CQ went out in the even periods: the next Auto CQ turn
    /// takes the other ones with "AutoCQ alternate even/odd".
    cq_first: Option<bool>,
    /// The period the Hound watchdog counts from: the operator's latest "Enable Tx" (WSJT-X's
    /// `m_tAutoOn`).
    hound_from: Option<u64>,
    /// The Hound watchdog took the permission, and the operator has not been back since.
    hound_tripped: bool,
}

impl QsoStateMachine {
    pub fn new(mut settings: Settings) -> Self {
        if settings.hound {
            settings.automation = Automation::Manual;
        }
        let mut machine = QsoStateMachine {
            // "Hound must not transmit first" (`processMessage`).
            tx_first: !settings.hound,
            settings,
            tx_enabled: false,
            next: Tx::Tx6,
            partner: None,
            last: None,
            left: Vec::new(),
            heard: Vec::new(),
            heard_period: None,
            callers: Vec::new(),
            given_up: BTreeSet::new(),
            now: None,
            watchdog_from: None,
            watchdog_tripped: false,
            last_sent: None,
            texts: Default::default(),
            last_call: None,
            keep_tx5: false,
            // WSJT-X's `rptSpinBox` starts at -15.
            report: -15,
            pounce: false,
            turn_left: 0,
            cq_first: None,
            hound_from: None,
            hound_tripped: false,
        };
        machine.turn_left = machine.turn();
        machine.next = machine.idle();
        machine
    }

    /// The message to go out with no partner: the CQ; a Hound, which never calls CQ, has Tx1
    /// (WSJT-X's `clearDX`).
    fn idle(&self) -> Tx {
        if self.settings.hound {
            Tx::Tx1
        } else {
            Tx::Tx6
        }
    }

    /// The message a QSO starts with: Tx1, or Tx2 with Tx1 skipped.
    fn first(&self) -> Tx {
        if self.tx1_skipped() == Some(true) {
            Tx::Tx2
        } else {
            Tx::Tx1
        }
    }

    /// Whether a QSO starts with the report, Tx1 skipped; `None` where WSJT-X does not let Tx1 be
    /// skipped (`elide_tx1_not_allowed`): a Hound, and my callsign other than a plain standard
    /// one, which only Tx1 carries in full.
    pub fn tx1_skipped(&self) -> Option<bool> {
        let s = &self.settings;
        (!s.hound && is_plain_callsign(&s.my_call)).then_some(s.skip_tx1)
    }

    /// The partner just set is called: with Tx1, or with Tx2 when Tx1 is skipped, and the QSO
    /// starts then, as with Tx2 picked (`on_txrb2_toggled`).
    fn call_partner(&mut self) {
        self.next = self.first();
        if self.next == Tx::Tx2
            && let (Some(p), Some(now)) = (&mut self.partner, self.now)
        {
            p.start(Tx::Tx2, now);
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

    /// The QSOs "Log QSO" can log, the one its window opens with first: the partner's, or with no
    /// partner the QSO just over, as WSJT-X's DX Call keeps the station once the QSO is over;
    /// then that one if it was not logged, and the QSOs left before they were logged, the latest
    /// first: those of them a report went or came in. A station comes once.
    pub fn to_log(&self) -> Vec<&Partner> {
        let partner = self.partner.as_ref();
        let aired = |p: &&Partner| p.rst_sent.is_some() || p.rst_rcvd.is_some();
        let last = self
            .last
            .as_ref()
            .filter(|p| partner.is_none() || (!p.logged && aired(p)));
        let left = self.left.iter().filter(aired);
        let mut out: Vec<&Partner> = Vec::new();
        for p in partner.into_iter().chain(last).chain(left) {
            if !out.iter().any(|o| same_station(&o.call, &p.call)) {
                out.push(p);
            }
        }
        out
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

    /// WSJT-X's "HWD:Nm" in periods: while a Hound calls the Fox with transmitting allowed, how
    /// many are left on the Hound watchdog; 0 once it has taken the permission, until the operator
    /// is back; none otherwise.
    pub fn hound_left(&self) -> Option<u64> {
        if !self.settings.hound {
            return None;
        }
        if self.hound_tripped {
            return Some(0);
        }
        if !self.tx_enabled || self.pounce || self.next != Tx::Tx1 {
            return None;
        }
        Some(match (self.hound_from, self.now) {
            (Some(from), Some(now)) => (from + HOUND_WATCHDOG).saturating_sub(now),
            _ => HOUND_WATCHDOG,
        })
    }

    /// A new limit for the Tx watchdog, in periods; the QSO is not touched.
    pub fn set_watchdog(&mut self, periods: u32) {
        self.settings.watchdog = periods;
    }

    /// WSJT-Z's options anew: "Priority", "Mode switching", "Auto ignore". The QSO is not touched;
    /// mode switching set anew starts the turn afresh.
    pub fn set_options(
        &mut self,
        priority: Priority,
        mode_switch: ModeSwitch,
        auto_ignore: bool,
        treat_73: bool,
    ) {
        self.settings.priority = priority;
        self.settings.auto_ignore = auto_ignore;
        self.settings.treat_73 = treat_73;
        if self.settings.mode_switch != mode_switch {
            self.settings.mode_switch = mode_switch;
            self.turn_left = self.turn();
        }
    }

    /// WSJT-X's double-clicks on Tx4 and on Tx1: RR73 or RRR, and whether a QSO starts with Tx1.
    /// The QSO goes on: the standard messages are made anew (`genStdMsgs`), and a partner still to
    /// be called with Tx1 is called with Tx2 (`on_txrb1_doubleClicked` clicks Tx2).
    pub fn set_messages(&mut self, rr73: bool, skip_tx1: bool) {
        if self.settings.rr73 != rr73 {
            self.settings.rr73 = rr73;
            self.texts[..4].fill(None);
        }
        self.settings.skip_tx1 = skip_tx1;
        if self.first() == Tx::Tx2 && self.next == Tx::Tx1 && self.partner.is_some() {
            self.choose(Tx::Tx2);
        }
    }

    /// WSJT-Z's "MS n/N": while mode switching runs, the periods left of the mode's turn, and the
    /// turn.
    pub fn mode_switch(&self) -> Option<(u16, u16)> {
        let turn = self.turn();
        (self.settings.mode_switch.enabled && turn > 0).then_some((self.turn_left, turn))
    }

    /// The length of the mode's turn under mode switching.
    fn turn(&self) -> u16 {
        let ms = self.settings.mode_switch;
        match self.settings.automation {
            Automation::AutoCall => ms.auto_call,
            Automation::AutoCq => ms.auto_cq,
            Automation::Manual | Automation::AutoQueue => 0,
        }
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

    /// The partner's locator from a list of them, as WSJT-X's `lookup` fills DX Grid from
    /// `CALL3.TXT`: the operator's word it is not, so the Tx watchdog runs on.
    pub fn set_partner_grid(&mut self, grid: Grid) {
        if let Some(p) = &mut self.partner {
            p.grid = Some(grid);
        }
    }

    /// Tx5's text stays when another station becomes the partner ([`Command::KeepTx5`]).
    pub fn keep_tx5(&self) -> bool {
        self.keep_tx5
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
            // A Hound's Pounce waits for the Fox to be heard at all.
            _ if self.settings.hound => same_station(heard.from(), &p.call),
            Message::Cq { from, .. } => same_station(from, &p.call),
            Message::To {
                to,
                from,
                exchange: Exchange::Rr73 | Exchange::SeventyThree,
            } => same_station(from, &p.call) && !self.is_me(to),
            Message::To { .. } | Message::DxPedition { .. } => false,
        }
    }

    /// The machine's one step: an event in, the actions out.
    pub fn handle(&mut self, event: Event) -> Vec<Action> {
        let mut out = Vec::new();
        match event {
            Event::Decodes {
                period,
                heard,
                under_way,
            } => self.decodes(period, heard, under_way, &mut out),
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
        let hound = self.settings.hound;
        match command {
            Command::EnableTx => {
                self.tx_enabled = true;
                self.hound_from = self.now;
            }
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
                let tx = if tx == Tx::Tx1 { self.first() } else { tx };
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
                    self.next = self.idle();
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
            Command::KeepTx5(on) => self.keep_tx5 = on,
            Command::TxFirst(first) => self.tx_first = first && !hound,
            Command::Automation(_) if hound => {}
            Command::Automation(automation) => {
                self.settings.automation = automation;
                self.given_up.clear();
                // The queue stays: it is who calls us, whatever the mode, and "Auto Queue" is
                // ticked in the middle of a pile-up.
                // WSJT-Z's `resetAutoSwitch`: the mode the operator picked starts its turn afresh.
                self.turn_left = self.turn();
                // WSJT-Z: Pounce turns Auto CQ and Auto Call off, so they turn it off here.
                if automation != Automation::Manual {
                    self.pounce = false;
                }
            }
            Command::Activity => {}
            Command::Caller(call) => self.call_caller(&call, out),
            Command::Logged(call) => {
                self.logged_caller(&call);
                for p in self.partner.iter_mut().chain(self.last.iter_mut()) {
                    if same_station(&p.call, &call) {
                        p.logged = true;
                    }
                }
                self.left.retain(|p| !same_station(&p.call, &call));
            }
        }
    }

    /// The operator's choice of the next message ("Next", "Now"). Tx6 leaves the partner to call
    /// CQ and ends Pounce; another is taken if it has a text, and its attempts count afresh. A
    /// Hound takes only Tx1 and Tx3: WSJT-X disables the others' buttons.
    fn choose(&mut self, tx: Tx) {
        // Tx1 skipped is not sent: Tx2 goes instead (`on_txb1_clicked`).
        let tx = if tx == Tx::Tx1 { self.first() } else { tx };
        if self.settings.hound && !matches!(tx, Tx::Tx1 | Tx::Tx3) {
            return;
        }
        if tx == Tx::Tx6 {
            self.pounce = false;
            self.drop_partner();
            self.next = Tx::Tx6;
        } else if !self.messages()[tx as usize].is_empty() {
            self.next = tx;
            let now = self.now;
            if let Some(p) = &mut self.partner {
                p.repeats = 0;
                // `on_txrb1_toggled`, `on_txrb2_toggled`, `on_txrb3_toggled`.
                match (tx, now) {
                    (Tx::Tx1, _) => p.started = None,
                    (Tx::Tx2 | Tx::Tx3, Some(now)) => p.start(tx, now),
                    _ => {}
                }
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
                self.next = self.idle();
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
        // Not heard yet: the report is "Report"'s.
        let report = i32::from(self.report());
        self.set_partner(Partner::new(&call, None, report), false);
        self.call_partner();
    }

    /// The partner goes: Tx1–Tx4 are the standard messages again, and "Report" keeps its report.
    fn drop_partner(&mut self) -> Option<Partner> {
        self.texts[..4].fill(None);
        let p = self.partner.take();
        if let Some(p) = &p {
            self.report = report_of(p);
            if !p.logged {
                self.postpone(&p.call);
                self.left.retain(|e| !same_station(&e.call, &p.call));
                self.left.insert(0, p.clone());
                self.left.truncate(LEFT);
            }
        }
        p
    }

    /// A new partner. The text in Tx5 goes too if the callsign is another (`genStdMsgs`). With
    /// `goes_on` its message continues a QSO: the one left with the station before it was
    /// logged, if there is one, is taken up again ([`Partner::take_up`]), the partner's own just
    /// dropped included.
    fn set_partner(&mut self, mut p: Partner, goes_on: bool) {
        self.drop_partner();
        if let Some(i) = self
            .left
            .iter()
            .position(|e| same_station(&e.call, &p.call))
        {
            let earlier = self.left.remove(i);
            if goes_on {
                p.take_up(earlier);
            }
        }
        self.try_gone(&p.call);
        let call = base_call(&p.call).to_ascii_uppercase();
        if self.last_call.as_ref() != Some(&call) {
            if !self.keep_tx5 {
                self.texts[4] = None;
            }
            self.last_call = Some(call);
        }
        self.partner = Some(p);
    }

    /// The operator is back, or a partner moved the QSO on: the watchdog counts afresh. The Hound
    /// watchdog counts from "Enable Tx" alone, as WSJT-X's does.
    fn restart_watchdog(&mut self) {
        self.watchdog_from = self.now;
        self.watchdog_tripped = false;
        self.hound_tripped = false;
    }

    /// The operator picked a decode: `processMessage` after a double-click.
    fn call(&mut self, heard: &Heard, period: u64, out: &mut Vec<Action>) {
        let from = heard.message.from().to_string();
        // A Fox whose callsign did not come through cannot be worked.
        if self.is_me(&from) || from == UNRESOLVED {
            return;
        }
        let to_me = self.to_me(&heard.message);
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
            _ => None,
        };
        // The partner called again, as Pounce calls it, keeps the square it had: one typed into
        // DX Grid goes to the log.
        let grid = grid.or_else(|| {
            let p = self.partner.as_ref()?;
            same_station(&p.call, &from).then_some(p.grid?)
        });
        self.given_up.remove(&base_call(&from).to_ascii_uppercase());
        self.tx_first = (period + 1).is_multiple_of(2) && !self.settings.hound;
        match to_me {
            Some(exchange) => {
                // An acknowledgment of our report or of our roger goes on with a QSO.
                let goes_on = matches!(
                    exchange,
                    Exchange::RogerReport(_) | Exchange::Rrr | Exchange::Rr73
                );
                self.set_partner(Partner::new(&from, grid, heard.snr), goes_on);
                self.answer(exchange, heard.snr, period, out);
            }
            None => {
                self.set_partner(Partner::new(&from, grid, heard.snr), false);
                self.call_partner();
            }
        }
    }

    /// What `message` carries to me, if anything.
    fn to_me(&self, message: &Message) -> Option<Exchange> {
        message
            .exchanges()
            .into_iter()
            .find(|(to, ..)| self.is_me(to))
            .map(|(.., exchange)| exchange)
    }

    fn decodes(
        &mut self,
        period: u64,
        heard: Vec<Heard>,
        under_way: Option<u64>,
        out: &mut Vec<Action>,
    ) {
        // The partner answered in this period's decodes.
        let mut answered = false;
        // A station of an excluded country moves nothing, whatever it sends: a report or a
        // roger out of turn no more than a call.
        for h in heard.iter().filter(|h| !h.marks.excluded) {
            for (to, from, exchange) in h.message.exchanges() {
                if self.is_me(from) {
                    continue;
                }
                if !self.is_me(to) {
                    // The station we call answers another one: it has not heard us. A Fox
                    // answers others all the time.
                    if let Some(p) = &mut self.partner
                        && same_station(&p.call, from)
                        && p.heard.is_none()
                        && !self.settings.hound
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
                    self.set_partner(
                        Partner {
                            done: false,
                            ..last
                        },
                        false,
                    );
                }
                if self
                    .partner
                    .as_ref()
                    .is_some_and(|p| same_station(&p.call, from))
                {
                    self.answer(exchange, h.snr, period, out);
                    answered = true;
                }
            }
        }
        self.note_callers(period, &heard);
        match self.heard_period {
            Some(p) if p == period => self.heard.extend(heard),
            Some(p) if p > period => {}
            _ => {
                self.heard = heard;
                self.heard_period = Some(period);
            }
        }
        // The reply came after the period after was decided on, and the transmission of it is
        // under way: the message the QSO moved on to goes in its place, at once. WSJT-X's
        // modulator carries on with the new tones (`m_restart`); a message to the same partner
        // starts as the old one did, with the two callsigns, so up to the report it is the new
        // one that goes out whole.
        let now = period + 1;
        if answered
            && under_way == Some(now)
            && self.now == Some(now)
            && self.tx_enabled
            && !self.pounce
            && self.last_sent.as_ref() != Some(&self.messages()[self.next as usize])
        {
            self.transmit(now, out);
        }
    }

    /// A message from the partner to us moves the exchange on: `processMessage`.
    fn answer(&mut self, exchange: Exchange, snr: i32, period: u64, out: &mut Vec<Action>) {
        let hound = self.settings.hound;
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
            Exchange::Report(report) => {
                p.rst_rcvd = Some(report);
                self.next = Tx::Tx3;
                p.start(Tx::Tx3, period);
                // The Fox's every report starts a Hound's R-reports afresh (`hound_reply`).
                if hound {
                    p.repeats = 0;
                }
            }
            // The Fox's RR73 ends a Hound's QSO, with no 73 (`stopTxButton`, `logQSOTimer`).
            Exchange::Rrr | Exchange::Rr73 if hound && p.rogered => {
                p.acked = true;
                p.done = true;
            }
            // A Hound answers the Fox's report and RR73, and a Fox sends nothing else.
            _ if hound => {}
            Exchange::Call(grid) => {
                p.grid = grid.or(p.grid);
                self.next = Tx::Tx2;
                p.start(Tx::Tx2, period);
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
        let next = self.next;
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
        // A start that neither Tx2 nor Tx3 set is counted back from the message picked now, as
        // `on_logQSOButton_clicked` counts it: none for Tx2, a period for Tx3, two for Tx4.
        let first = (p.started).unwrap_or((period + 1).saturating_sub(next as u64));
        out.push(Action::Log(Contact {
            call: p.call.clone(),
            grid: p.grid,
            rst_sent: report_text(sent),
            rst_rcvd: report_text(rcvd),
            first: first.min(period),
            last: period,
        }));
        if let Some(call) = self.partner.as_ref().map(|p| p.call.clone()) {
            self.logged_caller(&call);
        }
    }

    fn slot(&mut self, period: u64, out: &mut Vec<Action>) {
        self.now = Some(period);
        if !self.tx_enabled || self.pounce {
            // No countdown while transmitting is not allowed (`update_watchdog_label`), nor while
            // Pounce waits with nothing going out: WSJT-Z waits with "Enable Tx" off, and turns it
            // on when it calls, which starts the Hound watchdog too.
            self.watchdog_from = Some(period);
            self.hound_from = Some(period);
            return;
        }
        let limit = u64::from(self.settings.watchdog);
        let from = *self.watchdog_from.get_or_insert(period);
        if limit > 0 && period >= from + limit {
            // `MainWindow::tx_watchdog (true)`: the permission goes, the QSO stays.
            self.tx_enabled = false;
            self.watchdog_tripped = true;
            // WSJT-Z's "Auto ignore": the station auto-call went on calling goes on the ignore
            // list, and the QSO with it ends (`clearDX`).
            if self.settings.automation == Automation::AutoCall
                && self.settings.auto_ignore
                && let Some(p) = self.drop_partner()
            {
                self.next = Tx::Tx6;
                out.push(Action::Ignore(p.call));
            }
            return;
        }
        let hound = self.settings.hound;
        if hound && self.next == Tx::Tx1 {
            let from = *self.hound_from.get_or_insert(period);
            if period >= from + HOUND_WATCHDOG {
                // WSJT-X: `auto_tx_mode(false)` and "HWD:0m".
                self.tx_enabled = false;
                self.hound_tripped = true;
                return;
            }
        }
        let ours = period.is_multiple_of(2) == self.tx_first;
        let before = period.checked_sub(1);
        if let Some(p) = &self.partner {
            let answered = p.heard.is_some() && p.heard == before;
            // A Hound keeps to the odd periods, whenever the Fox sent.
            if (!answered || hound) && !ours {
                return;
            }
            // Our RR73 or 73 went out and nothing asks for it again; or their 73 closed it.
            let over = p.done
                || p.sent == Some(Tx::Tx5)
                || (!answered && p.sent == Some(Tx::Tx4) && self.settings.rr73);
            // While another station calls us, a partner that does not answer gets fewer repeats,
            // and then waits its turn in the queue rather than being given up: the one waiting
            // is not lost to it.
            let waiting = self.heard_period == before
                && self
                    .calling()
                    .any(|(h, _)| !same_station(h.message.from(), &p.call));
            let limit = match self.next {
                // A Hound calls the Fox until the Hound watchdog stops it.
                Tx::Tx1 if hound => None,
                Tx::Tx1 => Some(self.settings.limits.calls),
                // With Tx1 skipped, Tx2 is the call until the partner answers.
                Tx::Tx2 if self.tx1_skipped() == Some(true) && p.heard.is_none() => {
                    Some(self.settings.limits.calls)
                }
                // One gone to another has its one call while another station calls us.
                _ if waiting && self.partner_gone() => Some(1),
                _ if waiting => Some(
                    self.settings
                        .limits
                        .repeats
                        .min(callers::REPEATS_WHILE_CALLED),
                ),
                _ => Some(self.settings.limits.repeats),
            };
            let spent = p.sent == Some(self.next) && limit.is_some_and(|l| p.repeats >= l);
            if over {
                self.leave(End::Done);
            } else if spent && waiting {
                self.leave(End::Postponed);
            } else if spent {
                self.leave(End::Spent);
            } else if p.busy {
                self.leave(End::Busy);
            } else if !answered && !hound && self.rr73_between(period, out) {
                return;
            } else {
                if answered {
                    self.tx_first = period.is_multiple_of(2);
                }
                self.transmit(period, out);
                return;
            }
            if !self.tx_enabled {
                // Manual mode: the next station calling is made ready, as "Next" would, and the
                // operator allows it (the owner's decision, 2026-12-18; rule 5).
                if self.settings.automation == Automation::Manual
                    && !hound
                    && self.heard_period == before
                    && let Some((h, heard_in)) = self.pick()
                {
                    self.start(h, heard_in, out);
                    self.tx_first = period.is_multiple_of(2);
                }
                return;
            }
            // "Auto Queue": the next station calling us is answered, and with nobody calling the
            // permission goes, as at the end of a manual QSO; no CQ of its own.
            if self.settings.automation == Automation::AutoQueue {
                if !self.start_heard(period, out) {
                    self.tx_enabled = false;
                }
                return;
            }
        }
        // No QSO under way: start one with the best station heard in the period before, or send
        // our own. A period with nothing going out counts for mode switching, and the mode whose
        // turn it starts can start it at once.
        if self.start_heard(period, out) || self.send_own(period, out) {
            return;
        }
        if self.turn_over(period, out) && !self.start_heard(period, out) {
            self.send_own(period, out);
        }
    }

    /// A QSO with the best station heard in the period before, if there is one to start. A Hound
    /// works only the Fox the operator picked.
    fn start_heard(&mut self, period: u64, out: &mut Vec<Action>) -> bool {
        let before = period.checked_sub(1);
        if before.is_none() || self.heard_period != before || self.settings.hound {
            return false;
        }
        let Some((h, heard_in)) = self.pick() else {
            return false;
        };
        self.start(h, heard_in, out);
        self.tx_first = period.is_multiple_of(2);
        self.transmit(period, out);
        true
    }

    /// Our own message, in our period: one the operator wrote and picked goes out as it is, as
    /// WSJT-X sends whichever box is picked; else the CQ, which auto-call never sends, nor a Hound.
    fn send_own(&mut self, period: u64, out: &mut Vec<Action>) -> bool {
        if period.is_multiple_of(2) != self.tx_first {
            return false;
        }
        if self.next == Tx::Tx6 || self.messages()[self.next as usize].is_empty() {
            if self.settings.automation == Automation::AutoCall || self.settings.hound {
                return false;
            }
            self.next = Tx::Tx6;
        }
        self.transmit(period, out);
        true
    }

    /// WSJT-Z's mode switching (`ZProcess`): a period with no QSO under way and nothing going out
    /// counts against the mode's turn, and when the turn is over the other mode takes its turn,
    /// from this period on; then this is true. Auto CQ's turn transmits at once, or with "AutoCQ
    /// alternate even/odd" in the other periods than the last Auto CQ did.
    fn turn_over(&mut self, period: u64, out: &mut Vec<Action>) -> bool {
        let ms = self.settings.mode_switch;
        let other = match self.settings.automation {
            Automation::AutoCall => Automation::AutoCq,
            Automation::AutoCq => Automation::AutoCall,
            Automation::Manual | Automation::AutoQueue => return false,
        };
        if !ms.enabled {
            return false;
        }
        if self.turn_left > 1 {
            self.turn_left -= 1;
            return false;
        }
        self.settings.automation = other;
        self.turn_left = self.turn();
        out.push(Action::Turn(other));
        if other == Automation::AutoCq {
            self.tx_first = match self.cq_first {
                Some(last) if ms.alternate => !last,
                _ => period.is_multiple_of(2),
            };
            self.next = Tx::Tx6;
        }
        true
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
        self.next = self.idle();
        // A partner postponed for another caller leaves the permission: the other is answered.
        if self.settings.automation == Automation::Manual && end != End::Postponed {
            self.tx_enabled = false;
        }
    }

    /// The station to start a QSO with: one calling us, first in the queue's order; in auto-call
    /// mode, failing that, the station calling CQ that its priority puts first, and with "Treat
    /// 73's as CQ" one that has just signed off with another. None the filter hides or the ignore
    /// list names, none left at the attempt limit, and none whose message is most likely one
    /// nobody sent ([`Marks::held`]): the operator can still call such a station by hand. With
    /// the period its message was heard in.
    fn pick(&self) -> Option<(Heard, u64)> {
        let callers = self.calling().chain(self.gone_once());
        if let Some((h, heard_in)) = first_max(callers, |(h, _)| self.queue_key(h)) {
            return Some((h.clone(), heard_in));
        }
        if self.settings.automation != Automation::AutoCall {
            return None;
        }
        let latest = self.heard_period?;
        let cqs = self.heard.iter().filter(|h| {
            let from = match &h.message {
                Message::Cq { from, .. } => from,
                Message::To { to, from, .. }
                    if self.settings.treat_73 && h.message.signs_off() && !self.is_me(to) =>
                {
                    from
                }
                _ => return false,
            };
            !self.is_me(from)
                && !self.left(from)
                && !h.marks.hidden
                && !h.marks.ignored
                && !h.marks.filtered
                && !h.marks.held
                && !h.marks.worked
                && !h.marks.cq_elsewhere
        });
        // WSJT-Z's "Prefer": a CQ to a target listed before any other.
        let cqs: Vec<&Heard> = cqs.collect();
        let preferred = cqs.iter().any(|h| h.marks.preferred);
        let cqs: Vec<&Heard> = cqs
            .into_iter()
            .filter(|h| h.marks.preferred || !preferred)
            .collect();
        // Then one that heard us: it is the likeliest to answer.
        let heard_us = cqs.iter().any(|h| h.marks.heard_us);
        let cqs = cqs.into_iter().filter(|h| h.marks.heard_us || !heard_us);
        by_priority(self.settings.priority, cqs).map(|h| (h.clone(), latest))
    }

    /// The owner's decision of 2026-12-18: one back with its R-report has our RR73 at once, in
    /// the first period in which the partner of the QSO under way sent nothing new, and the QSO
    /// under way goes on. The returned QSO is logged; the partner's messages and their count stay
    /// as they were. True if the RR73 went out.
    fn rr73_between(&mut self, period: u64, out: &mut Vec<Action>) -> bool {
        let Some(partner) = &self.partner else {
            return false;
        };
        if self.heard_period != period.checked_sub(1) {
            return false;
        }
        let back = self.heard.iter().filter(|h| {
            matches!(
                h.message,
                Message::To {
                    exchange: Exchange::RogerReport(_),
                    ..
                }
            ) && self.answerable(h)
                && !same_station(h.message.from(), &partner.call)
        });
        let Some(h) = first_max(back, |h| self.queue_key(h)).cloned() else {
            return false;
        };
        let Some(i) = self
            .left
            .iter()
            .position(|p| same_station(&p.call, h.message.from()))
        else {
            return false;
        };
        let Some(Exchange::RogerReport(report)) = self.to_me(&h.message) else {
            return false;
        };
        let mut back = self.left.remove(i);
        back.heard = self.heard_period;
        back.rst_rcvd = Some(report);
        back.acked = true;
        back.done = false;
        // The QSO under way steps aside for one period, its Tx1–Tx4 texts with it.
        let current = self.partner.replace(back);
        let next = std::mem::replace(&mut self.next, Tx::Tx4);
        let texts: Vec<Option<String>> = self.texts[..4].iter_mut().map(Option::take).collect();
        self.transmit(period, out);
        self.last = self.partner.take();
        self.partner = current;
        self.next = next;
        for (t, text) in self.texts.iter_mut().zip(texts) {
            *t = text;
        }
        true
    }

    fn left(&self, call: &str) -> bool {
        self.given_up
            .contains(&base_call(call).to_ascii_uppercase())
    }

    fn start(&mut self, h: Heard, period: u64, out: &mut Vec<Action>) {
        let from = h.message.from();
        let Some(exchange) = self.to_me(&h.message) else {
            // A CQ, or one who has just signed off: called with Tx1.
            let grid = match &h.message {
                Message::Cq { grid, .. } => *grid,
                _ => None,
            };
            self.set_partner(Partner::new(from, grid, h.snr), false);
            self.call_partner();
            return;
        };
        // The automaton starts with a call or a report, or with the R-report of one whose QSO was
        // left after our report went out: that QSO goes on ([`Self::pick`]).
        let goes_on = matches!(exchange, Exchange::RogerReport(_));
        self.set_partner(Partner::new(from, None, h.snr), goes_on);
        self.answer(exchange, h.snr, period, out);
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
        if tx == Tx::Tx6 && self.settings.automation == Automation::AutoCq {
            self.cq_first = Some(self.tx_first);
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
    /// Its repeats ran out while another station called us: it waits its turn in the queue.
    Postponed,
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
    first_max(heard, |h| {
        (h.marks.new_entity, h.marks.new_square, km(h), h.snr)
    })
}

/// The station calling CQ that auto-call's priority puts first; of equals, the first decoded.
fn by_priority<'a>(
    priority: Priority,
    heard: impl Iterator<Item = &'a Heard>,
) -> Option<&'a Heard> {
    match priority {
        Priority::NewCountry => best(heard),
        Priority::LastDecoded => heard.last(),
        Priority::Strongest => first_max(heard, |h| h.snr),
        Priority::Farthest => first_max(heard, |h| km(h)),
    }
}

/// Whole kilometres to the station, -1 when its square is not known.
fn km(h: &Heard) -> i64 {
    h.marks.km.map_or(-1, |km| km.round() as i64)
}

/// The first of those `key` puts highest.
fn first_max<T, K: Ord>(items: impl Iterator<Item = T>, key: impl Fn(&T) -> K) -> Option<T> {
    items.fold(None, |top, item| match top {
        Some(t) if key(&t) >= key(&item) => Some(t),
        _ => Some(item),
    })
}

mod callers;
pub use callers::{Caller, Standing};

#[cfg(test)]
mod tests;
