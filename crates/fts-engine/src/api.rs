// SPDX-License-Identifier: GPL-3.0-only
//! What goes into the engine and what comes out of it: the one way an interface drives the program.
//! Both are plain data that `serde` turns into JSON, so the web build
//! passes them through as they are and the desktop build reads them as Rust values.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub use fts_core::Mode;
/// What the "Log QSO" window reads and writes its fields with.
pub use fts_core::adif::{UtcTime, band_of};
pub use fts_core::grid::Grid;
pub use fts_core::highlight::Colours;
pub use fts_core::marks::{Doubt, Marks};
pub use fts_core::message::is_callsign;
pub use fts_core::qso::{Automation, Tx};

use crate::settings::{Rig, Settings, Waterfall};

/// What an interface asks of the engine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineCommand {
    /// Replace the settings. They are kept in the configuration folder and take effect at once.
    Settings(Box<Settings>),
    /// The QRZ.com password. It is kept with the settings and never sent back in an event.
    QrzPassword(String),
    /// Which sound devices there are: answered with [`EngineEvent::Devices`].
    ListDevices,
    /// Which transceivers Hamlib knows and which serial ports there are, for WSJT-X's "Rig:" and
    /// "Port:" lists: answered with [`EngineEvent::Rigs`].
    ListRigs,
    /// "Update Hamlib", on 64-bit Windows: download the release of Hamlib the program
    /// was tried with, check it, and use it from the next start while "Hamlib library" is empty.
    /// How it goes comes as [`EngineEvent::Rigs`].
    UpdateHamlib,
    /// "Revert Update": the library the update replaced, from the next start.
    RevertHamlibUpdate,
    /// WSJT-X's "Test CAT": the transceiver run with these settings, not kept yet, in place of
    /// the settings' own; how it goes comes as [`EngineEvent::Rig`]. `None` puts the settings'
    /// own back, as closing WSJT-X's settings does; new settings end the test too.
    TestCat(Option<Box<Rig>>),
    /// WSJT-X's "Test PTT": PTT on or off, with nothing to transmit. "Halt Tx", Stop and the end
    /// of the test release it.
    TestPtt(bool),
    /// Listen to the sound card, or stop listening ("Monitor").
    Monitor(bool),
    /// Decode recordings instead of the sound card, one period a file, WSJT-X's "Save all" files.
    /// `realtime` plays them at the pace of the air, the waterfall and the reply deadline
    /// included; otherwise each file is decoded to the end before the next one, as fast as the
    /// machine goes.
    Playback { files: Vec<PathBuf>, realtime: bool },
    /// FT8 or FT4.
    Mode(Mode),
    /// The dial frequency, Hz.
    Dial(u64),
    /// Where in the passband to listen, Hz: WSJT-X's "Rx" frequency.
    RxFrequency(u32),
    /// Where in the passband to transmit, Hz: WSJT-X's "Tx" frequency, typed in. A transmission
    /// under way goes on where it is, and the next one takes it. Refused while the frequency is
    /// not the operator's to change ([`View::tx_frequency_held`](crate::View::tx_frequency_held)).
    TxFrequency(u32),
    /// The Tx frequency picked on the waterfall (WSJT-X's `setFreq4`): as
    /// [`TxFrequency`](Self::TxFrequency), and a transmission under way moves there at once, its
    /// waveform made anew (`m_restart`).
    TxFrequencyNow(u32),
    /// The transmit level, dB below full scale, from -60 to 0: WSJT-X's "Pwr" slider. The next
    /// transmission takes it, and Tune at once.
    TxLevel(f32),
    /// The controls of WSJT-X's "Wide Graph" under the waterfall.
    Waterfall(Waterfall),
    /// "Rescan ADIF Log" on WSJT-X's "Colors" tab: what was worked before, from the log again.
    RescanLog,
    /// "Enable Tx": the one way transmitting is allowed.
    EnableTx,
    /// "Halt Tx": stop transmitting at once, release PTT, take the permission away. Tune stops
    /// with it.
    HaltTx,
    /// WSJT-X's "Tune": a steady tone at the Tx frequency, at the level of a transmission, PTT on,
    /// until `Tune(false)`, "Halt Tx" or the Tune watchdog. It takes the permission to transmit
    /// away, and "Enable Tx" is refused while it lasts (`MainWindow::on_tuneButton_clicked`,
    /// `on_autoButton_clicked`). Only the operator tunes: UDP and the site have no word for it.
    Tune(bool),
    /// A double-click on the decode with this [`DecodeEvent::id`]: work its sender.
    Call(u64),
    /// "Next" or a double-click on a station in the queue ([`QsoStatus::callers`]).
    Caller(String),
    /// Send this message next: a click on Tx1–Tx6 under WSJT-X's "Next". Tx6 leaves the partner to
    /// call CQ. With no partner only a message the operator wrote can be picked.
    Select(Tx),
    /// WSJT-X's "Now" buttons (`on_txb1_clicked`…): send this message next, and if a transmission
    /// is under way or decided on, in its place at once, PTT held (`m_restart`).
    Now(Tx),
    /// The operator wrote one of Tx1–Tx6. A text that is no message goes as WSJT-X sends it, free
    /// text of its first 13 characters, and a notice says so; an empty one gives the standard
    /// message back. Tx1–Tx4 keep it for the partner, Tx5 until another callsign, Tx6 for good.
    Message { tx: Tx, text: String },
    /// Enter in Tx5: what is in it joins "Tx Macros" (WSJT-X's Tx5 box, `InsertAtBottom`).
    AddMacro(String),
    /// WSJT-X's "Lookup" (Ctrl+L): the partner's locator from `CALL3.TXT` in the configuration
    /// folder, into DX Grid when it is empty or names the same square. It is looked up there by
    /// itself too whenever another station becomes the partner, as WSJT-X looks it up when a
    /// decode is double-clicked.
    LookupCall3,
    /// WSJT-X's "Add": the partner and its locator into `CALL3.TXT`, in the order of the
    /// callsigns. A callsign there already is replaced only with `replace`; without it the engine
    /// answers [`EngineEvent::Call3Has`], for the operator to say.
    AddToCall3 { replace: bool },
    /// WSJT-Z's "Mode Now" (`on_pb_ModeChangeNow_clicked`): Auto CQ gives its turn to auto-call
    /// at once, and any other mode to Auto CQ.
    ModeNow,
    /// WSJT-Z's "Auto" by "Tx" (`on_pb_FreeFreq_clicked`): the Tx frequency nearest the one set
    /// that no station heard in the last three periods is near ([`fts_core::slots`]).
    FreeFrequency,
    /// The fork's "Test" of its tab "Alerts" (`on_pb_test_alerts_clicked`): the test sound, on the
    /// computer's default output and on the pages open on other machines.
    TestAlert,
    /// Look into a folder of the machine the engine runs on, for WSJT-X's "Select" by "Save
    /// Directory" and its "Open" file dialog; the engine answers [`EngineEvent::Folder`]. `None`
    /// is the folder "Save" writes to, or the configuration folder while there is none; `wav`
    /// lists its `.wav` files too.
    Browse { dir: Option<PathBuf>, wav: bool },
    /// WSJT-X's "Delete all *.wav && *.c2 files in SaveDir", once the operator has said yes: the
    /// recordings "Save" made in its folder go, and a notice says how many.
    DeleteSaved,
    /// WSJT-X's right-click on Tx5: its text stays when another station becomes the partner.
    /// Not kept over a restart, as WSJT-X's `keepTx5` is not.
    KeepTx5(bool),
    /// "Generate Std Msgs": Tx1–Tx4 are the standard messages again, and with a partner Tx1 goes
    /// next.
    GenerateMessages,
    /// WSJT-X's "DX Call", typed in: another callsign is a new partner, to be called with Tx1; an
    /// empty one ends the QSO, as its end does.
    DxCall(String),
    /// WSJT-X's "DX Grid", typed in: the partner's square, for the log.
    DxGrid(Option<Grid>),
    /// WSJT-X's "Report", dB: what our messages report to the partner, for the rest of the QSO.
    Report(i8),
    /// WSJT-Z's "Pounce": with "Enable Tx" on, nothing goes out until the station in DX Call calls
    /// CQ or signs off to another; then it is called as a double-click on that decode calls it.
    /// It turns Auto CQ and Auto Call off, and they turn it off.
    Pounce(bool),
    /// Transmit in the even periods (`true`, "Tx even/1st") or in the odd ones.
    TxFirst(bool),
    /// Manual, auto-CQ or auto-call. With WSJT-Z's mode switching on, the engine itself turns
    /// auto-call into Auto CQ and back, and says so with [`EngineEvent::Settings`].
    Automation(Automation),
    /// WSJT-Z's "Add station": the station in DX Call goes on the ignore list. The QSO with it
    /// goes on, as in WSJT-Z; the automaton starts no other.
    IgnoreDxCall,
    /// WSJT-Z's "Ignore station" on a decode: put the sender of the decode with this
    /// [`DecodeEvent::id`] on the ignore list.
    IgnoreDecode(u64),
    /// The ignore list as the operator wrote it, one callsign a line (WSJT-Z's list is a text
    /// box). What is no callsign is left out.
    IgnoreList(Vec<String>),
    /// WSJT-Z's "Clear": the ignore list is the permanent one again.
    ClearIgnored,
    /// WSJT-Z's "Add to permaIgnore": the stations of the ignore list join the permanent one,
    /// which keeps those it had.
    KeepIgnored,
    /// "Erase": 0 the band activity, 1 the Rx frequency, 2 both, as in [`EngineEvent::Cleared`].
    /// WSJT-X clears the Rx frequency on a click and both windows on a double click
    /// (`MainWindow::on_EraseButton_clicked`). With the band activity go its decodes: they can no
    /// longer be answered, here or by the programs listening over UDP.
    Erase(u8),
    /// WSJT-X's "Decode" (`on_DecodeButton_clicked`): the last period heard, decoded once more
    /// where the operator listens, around the Rx frequency. What it had not had comes as
    /// [`EngineEvent::Decode`], and a notice says how much. Nothing while the decoder is busy
    /// ([`EngineEvent::Decoding`]): WSJT-X's button cannot be pressed then.
    DecodeAgain,
    /// "Reset counters" of the UaHam tab: the decodes hidden and the QSOs sent count from now.
    ResetCounters,
    /// Look a callsign up on QRZ.com.
    Lookup(String),
    /// WSJT-X's "Log QSO" and its window (`on_logQSOButton_clicked`, `LogQSO::accept`,
    /// `acceptQSO`): the QSO as the operator confirmed it goes where a QSO the automaton completes
    /// goes, into the log, to the programs on UDP, N1MM and the site, and the automaton does not
    /// log it again. Not with a station of an excluded country (rule 13), nor without a callsign.
    LogQso(Box<QsoEntry>),
    /// The operator is at the station: a key or a click in the window or on the page. It
    /// restarts the Tx watchdog, as every key and click in WSJT-X's main window does, and allows
    /// nothing.
    Activity,
    /// Stop everything, PTT released, and end the engine.
    Shutdown,
    /// What a part of the program outside the engine has to tell the operator, to every
    /// interface as the engine's own [`EngineEvent::Notice`]: the window's build says so where
    /// it serves its web page. Not taken from a page.
    #[serde(skip)]
    Notice(Notice),
}

/// What the engine tells the interfaces.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineEvent {
    /// The engine is up: its version, its settings and where it keeps them.
    Started {
        version: String,
        settings: Settings,
        config_dir: PathBuf,
    },
    /// The settings changed.
    Settings(Settings),
    /// The sound devices there are.
    Devices(Devices),
    /// The transceivers Hamlib knows, and the serial ports there are.
    Rigs(Rigs),
    /// Where the sound now comes from: the "Monitor" button.
    Listening(Listening),
    /// A period was heard to its decoding moment, or transmitted in and so not decoded.
    Period(PeriodEvent),
    /// The decoder is busy, or no longer: with the fast phase of a period, or decoding one again.
    /// WSJT-X lights its "Decode" button then and lets no one press it (`decodeBusy`).
    Decoding(bool),
    /// One decoded message.
    Decode(DecodeEvent),
    /// One line of the waterfall.
    Spectrum(SpectrumRow),
    /// The level of the sound coming in.
    Level(AudioLevel),
    /// The transceiver.
    Rig(RigStatus),
    /// The QSO automaton: the permission to transmit, the partner, Tx1–Tx6.
    Qso(QsoStatus),
    /// A transmission started or ended.
    Transmit(Transmission),
    /// Tune started, its watchdog's seconds changed, or it ended (`None`).
    Tuning(Option<Tuning>),
    /// A QSO is complete and went into the log, or, with a recording, would have.
    Logged(Logged),
    /// How many decodes the country filter has hidden since the start.
    Hidden(u64),
    /// The countries the country filter can be told of: the DXCC entities of `cty.dat`, by name.
    /// It comes when the engine starts and whenever `cty.dat` is read again; without a `cty.dat`
    /// there are none.
    Countries(Vec<Country>),
    /// WSJT-Z's ignore list: the stations Band Activity shows only when they call me, and the
    /// automaton neither answers nor calls. It starts as the permanent list of the settings.
    Ignored(Vec<String>),
    /// The WebSocket endpoint uahamaward.com connects to.
    Site(SiteStatus),
    /// The program's clock against the computer's.
    Clock(ClockStatus),
    /// What QRZ.com said.
    Qrz(QrzAnswer),
    /// A program on UDP asks that this callsign be shown in these colours.
    Highlight(Highlight),
    /// The decodes shown so far are to go: 0 the band activity, 1 the Rx frequency, 2 both.
    Cleared(u8),
    /// "Add" found the partner in `CALL3.TXT` already, on this line: WSJT-X asks whether to
    /// replace it ([`EngineCommand::AddToCall3`]).
    Call3Has(String),
    /// A folder looked into ([`EngineCommand::Browse`]).
    Folder(Folder),
    /// Audio alerts to play now ([`crate::settings::Alerts`]): the engine plays them on its
    /// computer's default output, and a page open on another machine plays them there.
    Alert(Alert),
    /// Lines for WSJT-Z's "Alerts log": `[20m] 2026-12-20 10:15:30` before the first alert of a
    /// period, then a callsign in 12 characters and its country.
    AlertLog(Vec<String>),
    /// Who hears this station: the panel "Heard by" as it is now.
    HeardBy(HeardBy),
    /// What chose a free Tx frequency, by what, and what it chose: the interfaces say it in the
    /// status bar.
    FreeChoice(FreeChoice),
    /// The recordings given to [`EngineCommand::Playback`] have all been decoded.
    PlaybackDone,
    /// Something the operator should know.
    Notice(Notice),
    /// The engine has ended.
    Stopped,
}

/// A DXCC entity of `cty.dat`, as the list of the country filter shows it (the fork's
/// `AD1CCty::entities`, `UaHam/SettingsTabs.cpp`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Country {
    /// As `cty.dat` names it: `European Russia`.
    pub name: String,
    /// `cty.dat`'s key for it, which is what the settings keep: `UA`.
    pub prefix: String,
}

/// The sound devices, inputs and outputs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Devices {
    pub inputs: Vec<Device>,
    pub outputs: Vec<Device>,
}

/// What WSJT-X's "Radio" settings list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rigs {
    /// The Hamlib library, "Hamlib 4.6.5 …", or why it could not be loaded.
    pub hamlib: String,
    pub hamlib_error: Option<String>,
    /// The file loaded, or the one looked for: what an empty "Hamlib library" means.
    pub library: String,
    /// Hamlib's transceivers by name, but "Hamlib NET rigctl", which the program speaks to
    /// itself, and the "Dummy" models, the first of which is "None".
    pub models: Vec<RigModel>,
    pub serial_ports: Vec<String>,
    /// WSJT-X's "OmniRig Rig 1" and "OmniRig Rig 2" can be chosen: on Windows.
    pub omnirig: bool,
    /// "Update Hamlib", where the engine offers it: on 64-bit Windows
    /// ([`crate::hamlib_update::OFFERED`]).
    pub update: Option<HamlibUpdate>,
}

/// "Update Hamlib": the release the engine installs, the library it replaced, and how
/// the last update went ([`EngineCommand::UpdateHamlib`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HamlibUpdate {
    /// The release installed, "4.7.2".
    pub version: String,
    /// The update is in use: "Backed up:", the library in use before it, empty for none.
    /// "Revert Update" goes back to it.
    pub backed_up: Option<String>,
    /// It is being downloaded.
    pub downloading: bool,
    /// The library to use changed since the program started: the next start uses it.
    pub restart: bool,
    /// Why the last update failed.
    pub error: Option<String>,
}

/// A transceiver Hamlib knows, with what WSJT-X's settings need of it
/// (`TransceiverFactory::Capabilities`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RigModel {
    /// Hamlib's `rig_model_t`.
    pub model: u32,
    /// Maker and model, "Kenwood TS-480".
    pub name: String,
    /// How it is reached: what WSJT-X's CAT "Port:" asks for.
    pub port: CatPort,
    /// It keys PTT by CAT: WSJT-X's "CAT" PTT method.
    pub cat_ptt: bool,
    /// Its CAT PTT keys the data input or the microphone: WSJT-X's "Transmit Audio Source".
    pub mic_data: bool,
}

/// How a transceiver is reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatPort {
    None,
    Serial,
    /// `host:port`.
    Network,
    Usb,
}

/// Where the sound comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Listening {
    /// Nowhere: not monitoring.
    #[default]
    Off,
    /// The sound card.
    SoundCard,
    /// Recordings played back.
    Recordings,
}

/// A sound device: `id` goes into the settings, `name` is for the operator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub default: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PeriodEvent {
    pub mode: Mode,
    /// The period's number: the time it starts at divided by its length.
    pub period: i64,
    /// When it starts, milliseconds since 1970 UTC.
    pub start_ms: i64,
    /// The station transmitted in it.
    pub transmitted: bool,
}

/// Which decoding phase found a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wave {
    /// Before the reply deadline: what the automaton answers from.
    Fast,
    /// After it: the deeper search, which comes in while the next period is heard.
    Background,
}

impl From<fts_decode::Wave> for Wave {
    fn from(wave: fts_decode::Wave) -> Self {
        match wave {
            fts_decode::Wave::Fast => Wave::Fast,
            fts_decode::Wave::Background => Wave::Background,
        }
    }
}

/// One decoded message, as a line of "Band Activity" shows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecodeEvent {
    /// What [`EngineCommand::Call`] names it by.
    pub id: u64,
    pub mode: Mode,
    pub period: i64,
    /// The period's start, `HHMMSS` UTC, as WSJT-X prints it.
    pub time: String,
    /// dB in 2500 Hz.
    pub snr: i32,
    /// Seconds against the period's nominal start.
    pub dt: f32,
    /// Hz in the passband.
    pub freq: u32,
    pub text: String,
    pub wave: Wave,
    /// What was assumed to arrive at it, the number WSJT-X prints after the text: `1` a CQ, `2`
    /// to `6` and `8` the operator's own QSO, `7` a message from the list of what a station heard
    /// a cycle earlier could send, `9` the search for a station heard before; see
    /// `fts_decode::Decode::apriori`.
    pub apriori: Option<u8>,
    /// WSJT-X's `?` before that number: the message was arrived at with something assumed and
    /// fits the signal poorly (`fts_decode::Decode::low_confidence`). Not reported to PSK
    /// Reporter, flagged to the programs on UDP.
    pub low_confidence: bool,
    /// New country, new square, worked before, distance, a CQ for others.
    pub marks: Marks,
    /// The message is to the station's own callsign.
    pub to_me: bool,
    /// Its sender, when the message is to the station's own callsign: the queue of a pile-up
    /// ([`QsoStatus::callers`]) names it so, and its line shows what became of the station there.
    #[serde(default)]
    pub caller: Option<String>,
    /// The message is a CQ (or QRZ).
    pub cq: bool,
    /// It goes to the "Rx Frequency" window too: it is to the station's own callsign, or within
    /// 10 Hz of the Rx frequency (`MainWindow::readFromStdout`).
    pub rx_window: bool,
    /// It goes to "Band Activity": WSJT-Z leaves an ignored station out unless it calls me, and
    /// "CQ only" all but CQs and what calls me.
    pub band_activity: bool,
    /// Its line's number among those "Band Activity" shows of its period, from 1, the late
    /// decodes going on from the fast ones: the owner's (2026-12-16), which WSJT-X has not.
    /// `None` for a decode "Band Activity" does not show.
    pub number: Option<u32>,
    /// WSJT-X's "Blank line between decoding periods": the line "Band Activity" shows before this
    /// decode, the first of its period it shows.
    pub separator: Option<String>,
}

/// One line of the waterfall: brightness from 0 Hz up, `hz_per_bin` apart.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SpectrumRow {
    pub hz_per_bin: f32,
    pub bins: Vec<u8>,
    /// The spectrum under the waterfall, a height 0–255 a bin, when "Spec n %" gives it room.
    #[serde(default)]
    pub graph: Vec<u8>,
    /// On the first line of a period: its start and band, as WSJT-X writes them in the
    /// waterfall (`12:00:15    20m`).
    #[serde(default)]
    pub stamp: Option<String>,
}

/// The level of the incoming sound over the last quarter of a second.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioLevel {
    /// RMS, dB below full scale.
    pub rms_db: f32,
    /// The highest sample, dB below full scale.
    pub peak_db: f32,
    /// The share of samples that sit on a clipping level: full scale, or the flat top a clipped
    /// signal keeps after it has been turned down. Anything above zero means the level before the
    /// sound card is too high.
    pub clipped: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RigStatus {
    /// Whether the engine is talking to the transceiver.
    pub connected: bool,
    pub dial_hz: u64,
    pub ptt: bool,
    /// The transceiver transmits with split: WSJT-X's "S" by the dial.
    pub split: bool,
    /// Why it is not connected, or what it refused last.
    pub error: Option<String>,
    /// The meters the transceiver reads, in [`MeterKind`]'s order: none with the settings'
    /// "Read and display PWR and SWR" off, and none it could not read once (`crate::rig`).
    pub meters: Vec<Meter>,
}

/// A meter of the transceiver, as Hamlib reads it (`rig_get_level`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MeterKind {
    /// The output power, Hamlib's `RFPOWER_METER`: 0 to 1 of the transceiver's full power.
    Power,
    /// The standing wave ratio, Hamlib's `SWR`: 1 and up.
    Swr,
    /// Hamlib's `ALC`: 0 to 1 on most transceivers, 0 to 5 on Kenwood's TS-480.
    Alc,
}

impl MeterKind {
    pub const ALL: [MeterKind; 3] = [MeterKind::Power, MeterKind::Swr, MeterKind::Alc];

    /// Hamlib's name of the level, as `rigctl` takes it.
    pub fn hamlib(self) -> &'static str {
        match self {
            MeterKind::Power => "RFPOWER_METER",
            MeterKind::Swr => "SWR",
            MeterKind::Alc => "ALC",
        }
    }
}

/// A meter the transceiver reads.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Meter {
    pub kind: MeterKind,
    /// What it read last while PTT is on; none while the transceiver receives.
    pub value: Option<f32>,
}

pub use fts_core::qso::Standing;

/// A station in the queue of a pile-up ([`QsoStatus::callers`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Caller {
    pub call: String,
    pub flag: Option<String>,
    pub country: Option<String>,
    /// Its latest signal, dB.
    pub snr: i32,
    pub standing: Standing,
    /// The partner's: how many times in a row our latest message went to it.
    pub repeats: u8,
    /// It has our report, and lacks only our RR73.
    pub roger: bool,
    /// Its latest message is most likely one nobody sent: shown with "?".
    pub held: bool,
    /// Periods since it first called us.
    pub periods: u64,
    /// Gone to another station, it was called once and has not called us since: the automaton
    /// does not call it again by itself. Gone and not yet called, it is called once in its turn.
    #[serde(default)]
    pub tried: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QsoStatus {
    pub tx_enabled: bool,
    pub tx_first: bool,
    pub automation: Automation,
    /// The message that goes out next.
    pub next: Tx,
    /// Tx1–Tx6, the operator's texts among them.
    pub messages: [String; 6],
    pub partner: Option<Partner>,
    /// What "Log QSO" can log, the QSO its window opens with first: the partner's, or with no
    /// partner the one just over, as WSJT-X's DX Call keeps the station once the QSO is over;
    /// then the QSOs left before they were logged, the latest first.
    #[serde(default)]
    pub log: Vec<Partner>,
    /// The queue of a pile-up: the stations that called us lately, in the order the automaton
    /// takes them.
    #[serde(default)]
    pub callers: Vec<Caller>,
    /// WSJT-X's "Report": what our messages report to the partner, dB.
    pub report: i8,
    /// WSJT-Z's "Pounce" waits for the station in DX Call.
    pub pounce: bool,
    /// Tx5's text stays for the next station ([`EngineCommand::KeepTx5`]).
    #[serde(default)]
    pub keep_tx5: bool,
    /// Whether a QSO starts with the report, Tx1 skipped (the setting `skip_tx1`); `None` where
    /// WSJT-X does not let Tx1 be skipped: a Hound, and my callsign other than a plain standard
    /// one (`elide_tx1_not_allowed`). A double-click on Tx1 does nothing then.
    #[serde(default)]
    pub tx1_skipped: Option<bool>,
    /// WSJT-X's "WD:Nm": whole minutes left on the Tx watchdog; none while it is off. They run
    /// only while transmitting is allowed.
    pub watchdog_minutes: Option<u32>,
    /// The watchdog took the permission to transmit ("Runaway Tx watchdog"), and the operator
    /// has not been back since.
    pub watchdog_tripped: bool,
    /// WSJT-Z's "MS n/N": while mode switching runs, the periods left of the mode's turn, and the
    /// turn.
    pub mode_switch: Option<(u16, u16)>,
    /// WSJT-X's "HWD:Nm": while a Hound calls the Fox with transmitting allowed, the whole
    /// minutes left on the Hound watchdog, 5 at first; 0 once it has taken the permission, until
    /// the operator is back. WSJT-X shows it in the last two minutes.
    pub hound_minutes: Option<u32>,
}

/// The station of the QSO under way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Partner {
    pub call: String,
    pub grid: Option<Grid>,
    /// Our report as it went out to the station, and theirs as it came.
    pub rst_sent: Option<String>,
    pub rst_rcvd: Option<String>,
    /// When the QSO started, milliseconds since 1970 UTC: once Tx2 or Tx3 was picked.
    pub started_ms: Option<i64>,
    /// They acknowledged our report, and we theirs: with both reports through, the exchange is
    /// complete (rule 6).
    pub acked: bool,
    pub rogered: bool,
    /// The QSO is in the log.
    pub logged: bool,
    /// In the log, but not yet on the site: no page was connected when it was logged, and it goes
    /// to the first that connects.
    #[serde(default)]
    pub site_waiting: bool,
    /// WSJT-X's "Az: … km" under DX Grid: the way from our square to theirs, with both known.
    #[serde(default)]
    pub bearing: Option<Bearing>,
}

/// Which way to turn the antenna and how far it is (WSJT-X's `azdist`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bearing {
    /// Degrees from true north, clockwise.
    pub azimuth: u16,
    pub km: u32,
}

impl Bearing {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "grid::path gives an azimuth of 0 to 360 degrees and no more than 20 400 km"
    )]
    pub fn between(from: Grid, to: Grid) -> Self {
        let path = fts_core::grid::path(from, to);
        Bearing {
            azimuth: path.azimuth.round() as u16 % 360,
            km: path.km.round() as u32,
        }
    }
}

/// "Tune" under way: WSJT-X's "Tx: TUNE".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tuning {
    /// Whole seconds left on the Tune watchdog, which WSJT-X writes on its "Tune" button; none
    /// while the watchdog is off.
    pub left_s: Option<u32>,
    /// There is no sound output: nothing goes to the transceiver. (Tune stops recordings.)
    pub simulated: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transmission {
    pub period: i64,
    /// The period's start, `HHMMSS` UTC, as a decode's.
    pub time: String,
    pub text: String,
    /// Hz in the passband.
    pub freq: u32,
    /// `true` when it starts, `false` when it ends.
    pub on: bool,
    /// Played back, not transmitted: nothing went to the transceiver.
    pub simulated: bool,
    /// WSJT-X's colours of a "Transmitted message".
    pub colours: Colours,
}

/// A QSO the operator writes into the log: what WSJT-X's "Log QSO" window holds when OK is pressed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QsoEntry {
    pub call: String,
    #[serde(default)]
    pub grid: Option<Grid>,
    pub mode: Mode,
    /// When it started and ended, milliseconds since 1970 UTC. An end before the start is the
    /// start, as in WSJT-X.
    pub start_ms: i64,
    pub end_ms: i64,
    /// The frequency transmitted on: the dial and Tx.
    pub freq_hz: u64,
    #[serde(default)]
    pub rst_sent: String,
    #[serde(default)]
    pub rst_rcvd: String,
    #[serde(default)]
    pub tx_power: String,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub name: String,
    /// WSJT-X's "Retain" beside "Tx power" and "Comments": the window opens with them next time.
    #[serde(default)]
    pub keep_tx_power: bool,
    #[serde(default)]
    pub keep_comment: bool,
}

/// A QSO as it went into the log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Logged {
    pub call: String,
    pub grid: Option<Grid>,
    pub mode: Mode,
    pub band: String,
    pub freq_hz: u64,
    pub rst_sent: String,
    pub rst_rcvd: String,
    /// When it started and ended, milliseconds since 1970 UTC.
    pub start_ms: i64,
    pub end_ms: i64,
    /// The ADIF record.
    pub adif: String,
    /// Made with a recording, so never made: it went into no log and to no site.
    pub simulated: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SiteStatus {
    pub enabled: bool,
    /// The port it listens on, once it does.
    pub port: Option<u16>,
    /// Browsers connected.
    pub clients: usize,
    /// QSOs that reached at least one browser.
    pub sent: u64,
    /// QSOs logged while no browser was connected: they go to the first that connects, and wait
    /// for it over a restart too.
    #[serde(default)]
    pub unsent: usize,
    pub error: Option<String>,
}

/// The program's clock: the computer's, or kept by a time server (`Settings::clock`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ClockStatus {
    /// Kept by time servers.
    pub sync: bool,
    /// What the program's clock is ahead of the computer's by, ms: what an interface adds to the
    /// computer's clock to show the time the program keeps. 0 until a server has answered.
    pub offset_ms: f64,
    /// The server the time was last taken from.
    pub server: Option<String>,
    /// Why no server answered the last time they were asked; the time is still the one taken
    /// before, if any was.
    pub error: Option<String>,
}

/// What QRZ.com has on a callsign. Shown to the operator and nowhere else: QRZ's terms forbid
/// passing it on (`wsjtx/UaHam/QrzLookup.hpp`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrzRecord {
    pub call: String,
    pub name: String,
    pub address: String,
    pub town: String,
    pub state: String,
    pub postcode: String,
    pub country: String,
    pub grid: String,
    pub email: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QrzAnswer {
    Found(QrzRecord),
    Failed { call: String, reason: String },
}

/// Who hears this station, the last half hour: PSK Reporter's reports of its callsign and the
/// stations that answered it on the air, a line a station and band, the newest first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HeardBy {
    pub stations: Vec<HeardStation>,
    /// The countries among them.
    pub countries: u32,
    /// The one farthest away, and how far, km.
    pub farthest: Option<(String, u32)>,
    /// How they hear this station against how it hears them, when enough of them tell.
    pub balance: Option<Balance>,
    /// When PSK Reporter was last asked, seconds since 1970, and what went wrong then.
    pub asked_s: Option<i64>,
    pub error: Option<String>,
}

/// How the stations of "Heard by" hear this one against how it hears them: FT8UA's "you are
/// heard weakly" (`HeardWeak.java`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Balance {
    /// The median of their reports of this station less its own of them, dB.
    pub db: i32,
    /// The stations weighed.
    pub stations: u32,
    /// They hear this station much worse than it hears them: by [`crate::heard_by::WEAK_DB`]
    /// or more.
    pub weak: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HeardStation {
    pub call: String,
    /// Its locator, when PSK Reporter or its message gave one.
    pub grid: String,
    pub country: Option<String>,
    pub flag: Option<String>,
    pub km: Option<u32>,
    /// How it heard this station, dB: the last report that said.
    pub snr: Option<i32>,
    pub band: String,
    /// This station's audio frequency in the transmission heard, Hz.
    pub tx_hz: Option<u32>,
    /// The last report, seconds since 1970.
    pub time_s: i64,
    /// Its reports in the half hour.
    pub reports: u32,
    /// Where the last report came from.
    pub via: HeardVia,
}

/// A free Tx frequency chosen: by "Auto" by "Tx", Auto CQ's turn with "Find free freq after
/// auto band/mode change", or "Keep Tx on a quiet frequency".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreeChoice {
    pub cause: FreeCause,
    pub by: FreeBy,
    /// The Tx frequency before, Hz.
    pub from: u32,
    /// The Tx frequency chosen, Hz: `from` when it stays; none when none is free.
    pub to: Option<u32>,
    /// The range it looked in, Hz: "Wide (200-3000)" or "Narrow (500-2000)".
    pub range: (u32, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FreeCause {
    /// The button "Auto" by "Tx" ([`EngineCommand::FreeFrequency`]).
    Auto,
    /// Auto CQ's turn with "Find free freq after auto band/mode change".
    Turn,
    /// "Keep Tx on a quiet frequency": it moved on its own.
    Keep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FreeBy {
    /// The quietest place in the waterfall of the half-minute the station transmits in.
    Waterfall,
    /// WSJT-Z's, clear of the decodes of the last three periods: that half-minute was not heard
    /// in the last ten minutes.
    Decodes,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeardVia {
    /// A reception report of PSK Reporter.
    #[default]
    PskReporter,
    /// It answered on the air: called this station, or gave it a report.
    Air,
}

/// Audio alerts played.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Alert {
    /// In the order they play.
    pub sounds: Vec<crate::settings::Sound>,
    /// What they are made of, one after another: hertz and milliseconds, 0 Hz a pause.
    pub tones: Vec<(u32, u32)>,
}

/// A folder of the machine the engine runs on, as a file dialog shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub path: PathBuf,
    /// The folder it is in; none at the root of a drive.
    pub parent: Option<PathBuf>,
    /// Its folders by name, the hidden ones left out.
    pub folders: Vec<String>,
    /// Its `.wav` files by name, when they were asked for.
    pub wavs: Vec<String>,
    /// Where else to go: the drives on Windows; the root and the home folder elsewhere.
    pub places: Vec<PathBuf>,
}

/// The colours a program on UDP asks a callsign to be shown in (WSJT-X's "Highlight Callsign"
/// request). Neither colour given: the callsign is shown as it was before.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Highlight {
    pub call: String,
    pub background: Option<[u8; 3]>,
    pub foreground: Option<[u8; 3]>,
    /// The period whose decodes alone are coloured: WSJT-X's "last period only", the last one
    /// heard when the request came. `None`: every decode of the callsign, those to come too.
    pub period: Option<i64>,
}

/// A usual working frequency, for the band list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frequency {
    pub mode: Mode,
    pub band: String,
    /// The dial frequency, Hz.
    pub hz: u64,
}

/// The working frequencies WSJT-X offers for FT8 and FT4 in every IARU region
/// (`models/FrequencyList.cpp`, the entries it marks preferred), from the lowest band up.
pub fn working_frequencies() -> Vec<Frequency> {
    const LIST: [(Mode, u64); 25] = [
        (Mode::Ft8, 1_840_000),
        (Mode::Ft8, 3_573_000),
        (Mode::Ft4, 3_575_000),
        (Mode::Ft8, 5_357_000),
        (Mode::Ft4, 5_357_000),
        (Mode::Ft8, 7_074_000),
        (Mode::Ft4, 7_047_500),
        (Mode::Ft8, 10_136_000),
        (Mode::Ft4, 10_140_000),
        (Mode::Ft8, 14_074_000),
        (Mode::Ft4, 14_080_000),
        (Mode::Ft8, 18_100_000),
        (Mode::Ft4, 18_104_000),
        (Mode::Ft8, 21_074_000),
        (Mode::Ft4, 21_140_000),
        (Mode::Ft8, 24_915_000),
        (Mode::Ft4, 24_919_000),
        (Mode::Ft8, 28_074_000),
        (Mode::Ft4, 28_180_000),
        (Mode::Ft8, 50_313_000),
        (Mode::Ft4, 50_318_000),
        (Mode::Ft4, 144_170_000),
        (Mode::Ft8, 144_174_000),
        (Mode::Ft8, 432_174_000),
        (Mode::Ft8, 1_296_174_000),
    ];
    LIST.iter()
        .map(|&(mode, hz)| Frequency {
            mode,
            band: band_of(hz).unwrap_or("").to_string(),
            hz,
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub level: Level,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Info,
    Warning,
    Error,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_and_events_go_to_json_and_back() {
        let commands = [
            EngineCommand::EnableTx,
            EngineCommand::Dial(14_074_000),
            EngineCommand::Call(7),
            EngineCommand::Select(Tx::Tx3),
            EngineCommand::Automation(Automation::AutoCq),
            EngineCommand::Mode(Mode::Ft4),
            EngineCommand::Playback {
                files: vec!["a.wav".into()],
                realtime: false,
            },
            EngineCommand::Waterfall(Waterfall::default()),
            EngineCommand::RescanLog,
        ];
        for c in commands {
            let json = serde_json::to_string(&c).unwrap();
            assert_eq!(
                serde_json::from_str::<EngineCommand>(&json).unwrap(),
                c,
                "{json}"
            );
        }
        assert_eq!(
            serde_json::to_string(&EngineCommand::EnableTx).unwrap(),
            r#""enable_tx""#
        );
        assert_eq!(
            serde_json::to_string(&EngineCommand::Mode(Mode::Ft8)).unwrap(),
            r#"{"mode":"FT8"}"#
        );
        let event = EngineEvent::Spectrum(SpectrumRow {
            hz_per_bin: 2.9296875,
            bins: vec![0, 128, 255],
            graph: vec![26, 40],
            stamp: Some("12:00:15    20m".into()),
        });
        let json = serde_json::to_string(&event).unwrap();
        assert_eq!(serde_json::from_str::<EngineEvent>(&json).unwrap(), event);
        assert_eq!(
            serde_json::to_string(&EngineEvent::Listening(Listening::SoundCard)).unwrap(),
            r#"{"listening":"sound_card"}"#
        );
    }

    #[test]
    fn every_working_frequency_is_on_a_band() {
        let list = working_frequencies();
        assert!(list.iter().all(|f| !f.band.is_empty()), "{list:?}");
        let ft8_20m = list.iter().find(|f| f.mode == Mode::Ft8 && f.band == "20m");
        assert_eq!(ft8_20m.map(|f| f.hz), Some(14_074_000));
    }
}
