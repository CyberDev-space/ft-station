// SPDX-License-Identifier: GPL-3.0-only
//! What goes into the engine and what comes out of it: the one way an interface drives the program.
//! Both are plain data that `serde` turns into JSON, so the web build
//! passes them through as they are and the desktop build reads them as Rust values.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub use fts_core::Mode;
pub use fts_core::grid::Grid;
pub use fts_core::marks::Marks;
pub use fts_core::qso::{Automation, Tx};

use crate::settings::Settings;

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
    /// Where in the passband to transmit, Hz: WSJT-X's "Tx" frequency.
    TxFrequency(u32),
    /// "Enable Tx": the one way transmitting is allowed.
    EnableTx,
    /// "Halt Tx": stop transmitting at once, release PTT, take the permission away.
    HaltTx,
    /// A double-click on the decode with this [`DecodeEvent::id`]: work its sender.
    Call(u64),
    /// Leave the partner and call CQ.
    Cq,
    /// Send this message next: a click on Tx1–Tx6.
    Select(Tx),
    /// Transmit in the even periods (`true`, "Tx even/1st") or in the odd ones.
    TxFirst(bool),
    /// Manual, auto-CQ or auto-call.
    Automation(Automation),
    /// "Erase": the decodes so far are gone, here and in the programs listening over UDP.
    Erase,
    /// Look a callsign up on QRZ.com.
    Lookup(String),
    /// Stop everything, PTT released, and end the engine.
    Shutdown,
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
    /// A period was heard to its decoding moment, or transmitted in and so not decoded.
    Period(PeriodEvent),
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
    /// A QSO is complete and went into the log, or, with a recording, would have.
    Logged(Logged),
    /// How many decodes the country filter has hidden since the start.
    Hidden(u64),
    /// The WebSocket endpoint uahamaward.com connects to.
    Site(SiteStatus),
    /// What QRZ.com said.
    Qrz(QrzAnswer),
    /// A program on UDP asks that this callsign be shown in these colours (`None` clears them).
    Highlight {
        call: String,
        background: Option<[u8; 3]>,
        foreground: Option<[u8; 3]>,
        last_period_only: bool,
    },
    /// The decodes shown so far are to go: 0 the band activity, 1 the Rx frequency, 2 both.
    Cleared(u8),
    /// The recordings given to [`EngineCommand::Playback`] have all been decoded.
    PlaybackDone,
    /// Something the operator should know.
    Notice(Notice),
    /// The engine has ended.
    Stopped,
}

/// The sound devices, inputs and outputs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Devices {
    pub inputs: Vec<Device>,
    pub outputs: Vec<Device>,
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
    /// What was assumed to arrive at it: `7` for a message from the list of what a station heard
    /// a cycle earlier could send, `9` for the search for a station heard before; see
    /// `fts_decode::Decode::apriori`.
    pub apriori: Option<u8>,
    /// A guess from what was heard before, wrong more often than a decode: not reported to PSK
    /// Reporter, flagged to the programs on UDP.
    pub low_confidence: bool,
    /// New country, new square, worked before, distance, a CQ for others.
    pub marks: Marks,
    /// The message is to the station's own callsign.
    pub to_me: bool,
    /// The message is a CQ (or QRZ).
    pub cq: bool,
}

/// One line of the waterfall: brightness from 0 Hz up, `hz_per_bin` apart.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpectrumRow {
    pub hz_per_bin: f32,
    pub bins: Vec<u8>,
}

/// The level of the incoming sound over the last quarter of a second.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioLevel {
    /// RMS, dB below full scale.
    pub rms_db: f32,
    /// The highest sample, dB below full scale.
    pub peak_db: f32,
    /// The share of samples that sit on a clipping level: full scale, or the flat top a clipped
    /// signal keeps after it has been turned down (`docs/bench/own-recordings.md`, "The station's
    /// sound path"). Anything above zero means the level before the sound card is too high.
    pub clipped: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RigStatus {
    /// Whether the engine is talking to the transceiver.
    pub connected: bool,
    pub dial_hz: u64,
    pub ptt: bool,
    /// Why it is not connected.
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QsoStatus {
    pub tx_enabled: bool,
    pub tx_first: bool,
    pub automation: Automation,
    /// The message that goes out next.
    pub next: Tx,
    /// Tx1–Tx6.
    pub messages: [String; 6],
    pub partner: Option<Partner>,
}

/// The station of the QSO under way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Partner {
    pub call: String,
    pub grid: Option<Grid>,
    pub rst_sent: Option<String>,
    pub rst_rcvd: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transmission {
    pub period: i64,
    pub text: String,
    /// Hz in the passband.
    pub freq: u32,
    /// `true` when it starts, `false` when it ends.
    pub on: bool,
    /// Played back, not transmitted: nothing went to the transceiver.
    pub simulated: bool,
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
        });
        let json = serde_json::to_string(&event).unwrap();
        assert_eq!(serde_json::from_str::<EngineEvent>(&json).unwrap(), event);
    }
}
