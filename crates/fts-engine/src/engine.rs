// SPDX-License-Identifier: GPL-3.0-only
//! The engine's own thread: one loop that takes commands, audio, decodes and network messages in
//! the order they come, and the one place the station's state changes.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::io::{self, Write};
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use fts_core::adif::{self, Qso, Worked};
use fts_core::alerts;
use fts_core::cty::Cty;
use fts_core::filter::CountryFilter;
use fts_core::ignore::IgnoreList;
use fts_core::marks::{Doubts, Marker};
use fts_core::message::{
    Exchange, Message, UNRESOLVED, base_call, on_air, report_text, same_station,
};
use fts_core::qso::{self, Action, Command, Contact, Event, Heard, QsoStateMachine};
use fts_core::slots;
use mfsk_core::encoder::{EncodeError, EncodeOptions, Encoded, TxAudio, encode_with};
use serde::{Deserialize, Serialize};

use crate::all_txt;
use crate::api::*;
use crate::browse;
use crate::call3;
use crate::decoder::{self, Decoder, Job};
use crate::hamlib::{self, Hamlib};
use crate::hamlib_update;
use crate::heard_by;
use crate::pskreporter;
use crate::qrz::Qrz;
use crate::rig::RigThread;
use crate::rx::{Assembler, Look, Spectrum, Timing};
use crate::save::{self, Recording, Saver};
use crate::settings::{self, LogWindow, PttMethod, RigKind, SavePeriods, Settings, Sound, Split};
use crate::site::{self, SiteServer};
use crate::sntp;
use crate::time::{now_ms, now_s};
use crate::wsjtx_udp;
use fts_decode::QsoProgress;

/// The program, as it names itself to other programs.
const PROGRAM: &str = "ft-station";
/// Lines of the waterfall waiting for an interface that is slow to take them: more are dropped.
const MAX_SPECTRUM_PENDING: usize = 32;
/// Decodes kept for a double-click and for a server's replay.
const RECENT: usize = 2000;
/// A transmission starts only in the first three quarters of its period, as in WSJT-X
/// (`MainWindow::guiUpdate`, `fTR < 0.75`); what is late of it is left out.
const LATE_START: f64 = 0.75;
/// PTT stays on this long, ms, past the end of the time to transmit, as WSJT-X's does: its
/// end-of-transmission sequencer delay (`stopTx`, `ptt0Timer`, `stopTx2`).
const PTT_TAIL_MS: f64 = 200.0;
/// WSJT-X's "Halt Tx when SWR > 2.5".
const SWR_LIMIT: f32 = 2.5;
/// A Hound decodes up to here unless "Rx All Freqs": the Fox sends below it, the Hounds call
/// above it (WSJT-X's `nfb=1000`).
const HOUND_TOP_HZ: u32 = 1000;
/// For how long after "Enable Tx" was on the decoder still takes the QSO as known, ms: WSJT-X's
/// 300 s (`isecs_since_tx > 300`, `MainWindow::decode`).
const LISTENING_AFTER_MS: f64 = 300_000.0;
/// The QSOs logged while no page of the site was connected, in the configuration folder.
const SITE_UNSENT: &str = "site_unsent.json";
/// How much more power than the quietest place the current Tx frequency may have and stay, dB:
/// when "Auto" is asked for, and when "Keep Tx on a quiet frequency" moves it. On the bench
/// 3 dB loses nothing against always moving, and 10 dB halves the
/// moves for a few points.
const ASKED_HOLD_DB: f32 = 3.0;
const FOLLOW_HOLD_DB: f32 = 10.0;
/// The spectra older than this many periods are not used: ten minutes of FT8.
const QUIET_STALE: i64 = 40;

/// How the engine is started.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Where the settings, the log and `cty.dat` are; `None` is the system's configuration folder
    /// ([`settings::default_config_dir`]).
    pub config_dir: Option<PathBuf>,
    /// Where else `cty.dat` is looked for when the configuration folder has none and the settings
    /// name none: beside the program and WSJT-X's ([`settings::cty_files`]) for the programs,
    /// nowhere for tests.
    pub cty_fallbacks: Vec<PathBuf>,
    /// Whether the audio alerts are played on the computer's default output: by the programs,
    /// not by tests.
    pub speaker: bool,
}

/// The engine, running on its own thread until dropped.
pub struct Engine {
    inputs: mpsc::Sender<Input>,
    thread: Option<JoinHandle<()>>,
}

/// A handle that sends commands from any thread.
#[derive(Clone)]
pub struct CommandSender(mpsc::Sender<Input>);

impl CommandSender {
    /// `false` when the engine has ended.
    pub fn send(&self, command: EngineCommand) -> bool {
        self.0.send(Input::Command(command)).is_ok()
    }
}

/// The events of the engine, in the order they happened.
pub struct EngineEvents {
    rx: mpsc::Receiver<EngineEvent>,
    spectrum: Arc<AtomicUsize>,
}

impl EngineEvents {
    /// The next event, waiting for it; `None` when the engine has ended.
    pub fn recv(&self) -> Option<EngineEvent> {
        self.rx.recv().ok().map(|e| self.took(e))
    }

    /// The next event if there is one.
    pub fn try_recv(&self) -> Option<EngineEvent> {
        self.rx.try_recv().ok().map(|e| self.took(e))
    }

    /// The next event, waiting at most `timeout`.
    pub fn recv_timeout(&self, timeout: Duration) -> Option<EngineEvent> {
        self.rx.recv_timeout(timeout).ok().map(|e| self.took(e))
    }

    /// The events for a second interface on the same engine as well: each is shown to `also`
    /// first, on a thread of its own, then comes out of what this returns, in the same order. The
    /// window's build serves its web page with it. A waterfall line still counts as waiting
    /// until it comes out of what this returns, so that a window that stops taking them (one
    /// that is minimised) has the engine leave them out rather than heap them up.
    pub fn tee(self, mut also: impl FnMut(&EngineEvent) + Send + 'static) -> io::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let spectrum = self.spectrum.clone();
        std::thread::Builder::new()
            .name("events-tee".into())
            .spawn(move || {
                while let Ok(e) = self.rx.recv() {
                    also(&e);
                    if tx.send(e).is_err() {
                        break;
                    }
                }
            })?;
        Ok(EngineEvents { rx, spectrum })
    }

    fn took(&self, e: EngineEvent) -> EngineEvent {
        if matches!(e, EngineEvent::Spectrum(_)) {
            self.spectrum.fetch_sub(1, Ordering::Relaxed);
        }
        e
    }
}

impl Engine {
    /// Start the engine: settings, log and country list from the configuration folder, the
    /// network endpoints the settings ask for. It does not listen until told to
    /// ([`EngineCommand::Monitor`]) and never transmits until the operator allows it.
    pub fn start(options: Options) -> io::Result<(Engine, EngineEvents)> {
        let dir = match options.config_dir {
            Some(d) => d,
            None => settings::default_config_dir().ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "no configuration folder")
            })?,
        };
        fs::create_dir_all(&dir)?;
        let (in_tx, in_rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        let pending = Arc::new(AtomicUsize::new(0));
        let events = Events {
            tx: ev_tx,
            spectrum: pending.clone(),
        };
        let inputs = in_tx.clone();
        let fallbacks = options.cty_fallbacks;
        let speaker = options.speaker;
        let thread = std::thread::Builder::new()
            .name("engine".into())
            .spawn(move || {
                let mut state = State::new(dir, inputs, events, fallbacks);
                state.speaker = speaker;
                state.run(in_rx);
            })?;
        Ok((
            Engine {
                inputs: in_tx,
                thread: Some(thread),
            },
            EngineEvents {
                rx: ev_rx,
                spectrum: pending,
            },
        ))
    }

    pub fn send(&self, command: EngineCommand) {
        let _ = self.inputs.send(Input::Command(command));
    }

    pub fn sender(&self) -> CommandSender {
        CommandSender(self.inputs.clone())
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.inputs.send(Input::Command(EngineCommand::Shutdown));
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

enum Input {
    Command(EngineCommand),
    Audio {
        source: u64,
        t0_ms: f64,
        samples: Vec<i16>,
    },
    Level {
        source: u64,
        level: AudioLevel,
    },
    AudioError(String),
    /// A sound card found to run at another rate than it says: which, the rate it says and the
    /// one found.
    AudioRate(&'static str, u32, f64),
    Decoder(decoder::Output),
    /// A transceiver thread's state, with the number of the thread (one that has been replaced
    /// may still have told something) and how many of the requests sent to it were carried out
    /// before it ([`RigThread::sent`]).
    Rig(u64, RigStatus, u64),
    Udp(wsjtx_udp::Incoming),
    Site(usize),
    Qrz(QrzAnswer),
    /// PSK Reporter's answer to the panel "Heard by".
    HeardBy(heard_by::Answer),
    TxDone(u64),
    PlaybackEnd(u64),
    SaveFailed(String),
    /// Why the thread of an audio alert could not play it.
    #[cfg(feature = "audio")]
    AlertFailed(String),
    /// What the time servers said, with the number of the thread that asked: one that has been
    /// replaced may still have told something.
    Clock(u64, Result<sntp::Measured, String>),
    /// How "Update Hamlib" went.
    HamlibUpdated(Result<(), String>),
}

struct Events {
    tx: mpsc::Sender<EngineEvent>,
    spectrum: Arc<AtomicUsize>,
}

impl Events {
    fn send(&self, e: EngineEvent) {
        let _ = self.tx.send(e);
    }

    fn spectrum(&self, row: SpectrumRow) {
        if self.spectrum.load(Ordering::Relaxed) < MAX_SPECTRUM_PENDING {
            self.spectrum.fetch_add(1, Ordering::Relaxed);
            self.send(EngineEvent::Spectrum(row));
        }
    }
}

enum Source {
    None,
    #[cfg(feature = "audio")]
    Live {
        _capture: crate::audio::Capture,
    },
    Realtime {
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    },
    Files {
        files: VecDeque<PathBuf>,
        last: Option<i64>,
        busy: bool,
    },
}

/// Whether the sound card gives sound. A card can stop without an error: on 2026-12-17 an RDP
/// session that connected without sound took the transceiver's input from every program at the
/// lab, and this one listened to nothing for minutes without a word. Nothing at all, or nothing
/// but zeros, for [`SoundWatch::QUIET_MS`] is told; and so is sound when it comes again.
struct SoundWatch {
    /// When the last sound that was not silence came, by the clock ([`now_ms`]).
    since: f64,
    told: bool,
    /// When this station was last seen transmitting, by the clock. Many transceivers send
    /// nothing but zeros while they transmit, and the lab's Malamute sends nothing at all
    /// (2026-12-21): what a receiver does not send then is neither quiet nor lost.
    keyed: Option<f64>,
}

impl SoundWatch {
    /// A third of a period: what a stop costs a decode is already lost, and a pause of the card
    /// while it starts or changes rate is over.
    const QUIET_MS: f64 = 5000.0;

    // Only a sound card is watched, and a build without one has none.
    #[cfg_attr(not(feature = "audio"), allow(dead_code))]
    fn new(now: f64) -> Self {
        Self {
            since: now,
            told: false,
            keyed: None,
        }
    }

    /// The station transmits at `now`: the watch starts again once it is over.
    fn keyed(&mut self, now: f64) {
        self.since = now;
        self.keyed = Some(now);
    }

    /// Whether the sound missing from `from` on, by the clock, began while the station was
    /// transmitting.
    fn keyed_from(&self, from: f64) -> bool {
        self.keyed.is_some_and(|at| from <= at)
    }

    /// `samples` came at `now`: whether to tell that sound comes again.
    fn came(&mut self, now: f64, samples: &[i16]) -> bool {
        if samples.iter().all(|&s| s == 0) {
            return false;
        }
        self.since = now;
        std::mem::take(&mut self.told)
    }

    /// Whether to tell, at `now`, that no sound comes.
    fn quiet(&mut self, now: f64) -> bool {
        if self.told || now - self.since < Self::QUIET_MS {
            return false;
        }
        self.told = true;
        true
    }
}

/// A transmission decided on.
struct TxRun {
    id: u64,
    period: i64,
    text: String,
    freq: u32,
    /// PTT goes on at the start of the period.
    ptt_at: f64,
    /// The audio ends.
    end_ms: f64,
    on: bool,
    /// Nothing goes to the transceiver: playback, or no sound output.
    simulated: bool,
    /// The XIT with split, Hz: it holds while PTT is on.
    xit: i64,
}

/// PTT held past a transmission that is over.
struct PttTail {
    /// When PTT goes off, milliseconds since 1970.
    until: f64,
    /// The transmission's XIT, which holds while PTT is on.
    xit: i64,
}

/// "Tune" under way.
struct TuneRun {
    /// When the Tune watchdog ends it, milliseconds since 1970; none while the watchdog is off.
    until: Option<f64>,
    /// The watchdog's whole seconds last told.
    left_s: Option<u32>,
    /// Nothing goes to the transceiver: no sound output.
    simulated: bool,
    /// The XIT with split, Hz.
    xit: i64,
}

struct Recent {
    event: DecodeEvent,
    heard: Option<Heard>,
    udp: wsjtx_udp::Decode,
}

struct Udp {
    client: wsjtx_udp::Client,
    stop: Arc<AtomicBool>,
}

/// Gone with a Close to the server, as WSJT-X says goodbye, and the receiving thread stopped.
impl Drop for Udp {
    fn drop(&mut self) {
        self.client.close();
        self.stop.store(true, Ordering::SeqCst);
    }
}

enum PskMessage {
    Spot(pskreporter::Spot),
}

struct Psk {
    tx: Option<mpsc::Sender<PskMessage>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Psk {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct State {
    inputs: mpsc::Sender<Input>,
    events: Events,
    dir: PathBuf,
    /// Where else `cty.dat` is looked for ([`Options::cty_fallbacks`]).
    cty_fallbacks: Vec<PathBuf>,
    /// The period "Band Activity" last had a separator line for (WSJT-X's `m_tBlankLine`).
    separated: Option<i64>,
    /// The period of the last line "Band Activity" was given, and that line's number.
    numbered: Option<(i64, u32)>,
    settings: Settings,
    qrz_password: String,
    notices: Vec<Notice>,
    cty: Cty,
    worked: Worked,
    filter: CountryFilter,
    qso: QsoStateMachine,
    timing: Timing,
    decoder: Decoder,
    generation: u64,
    /// The fast phase of a period is under way.
    decoding: bool,
    /// A decode again ([`EngineCommand::DecodeAgain`]) is under way.
    again: bool,
    /// Whether the interfaces were last told the decoder is busy.
    busy_said: bool,
    assembler: Assembler,
    spectrum: Spectrum,
    source: Source,
    source_id: u64,
    /// What is heard is a recording: nothing goes out, no QSO goes into the log.
    simulating: bool,
    /// The period the spectrum's means are of.
    spectrum_period: Option<i64>,
    /// The panel "Heard by": the reports of the last half hour, when to ask PSK Reporter, the
    /// thread that asks, when it last did and what went wrong then.
    heard: Vec<HeardStation>,
    /// How this station heard each station, by its callsign without what a slash adds, on a
    /// band: the SNR of its last decode, dB, and the period's start, seconds since 1970. The
    /// panel weighs their reports against it.
    heard_them: BTreeMap<(String, String), (i32, i64)>,
    asking: heard_by::Asking,
    fetcher: Option<heard_by::Fetcher>,
    heard_asked: Option<i64>,
    heard_error: Option<String>,
    /// This station's transmissions of the last hour: when each began, ms, the dial and the
    /// audio frequency, for what a report of it heard.
    our_tx: VecDeque<(i64, u64, u32)>,
    /// The audio alerts are played on the computer's default output ([`Options::speaker`]).
    speaker: bool,
    /// What the audio alerts of the latest period have played.
    alerting: Alerting,
    /// The operator was told why the alerts cannot be played on this computer.
    alert_refused: bool,
    /// `ALL.TXT` could not be written to: the operator was told once.
    all_txt_failed: bool,
    /// `CALL3.TXT` as last read, and the partner last looked up in it.
    call3: String,
    call3_looked: Option<String>,
    #[cfg(feature = "audio")]
    output: Option<crate::audio::Output>,
    tx: Option<TxRun>,
    tx_periods: VecDeque<i64>,
    /// The frequencies of the decodes of the last three periods, by period: where WSJT-Z's "Auto"
    /// finds a Tx frequency nobody is near (`busySlots`).
    busy: VecDeque<(i64, Vec<u32>)>,
    /// The spectra of the last periods heard whole without transmitting, by half-minute (even
    /// periods first): where "Auto" finds the quietest Tx frequency.
    listened: [VecDeque<(i64, Vec<f32>)>; 2],
    /// "Tune" was on in the period the waterfall is in: its spectrum is not one heard.
    tuned: bool,
    next_tx_id: u64,
    tune: Option<TuneRun>,
    /// The program's clock (`Settings::clock`): what it is ahead of the computer's by, ms.
    clock_offset_ms: f64,
    clock_status: ClockStatus,
    /// The thread that asks the time servers: a message asks it again now, and it ends when this
    /// is dropped.
    clock: Option<mpsc::Sender<()>>,
    clock_id: u64,
    /// A time taken while transmitting: put in use when the transmission is over.
    clock_pending: Option<sntp::Measured>,
    /// The computer's clock and a steady one at the last tick: when the two part, the computer's
    /// clock was set or the computer slept, and the servers are asked again.
    clock_seen: (f64, Instant),
    /// PTT is still on for a transmission that is over.
    ptt_tail: Option<PttTail>,
    /// The dial moved while PTT was on and the transceiver was to hear of no frequency: the Tx
    /// dial of split waits for PTT to go off, as the dial itself does in the transceiver's thread.
    dial_held: bool,
    /// The frequency on the air the operator was last told is in the WSPR guard band (WSJT-X's
    /// `m_onAirFreq0`).
    wspr_warned: u64,
    rig: Option<RigThread>,
    rig_status: RigStatus,
    /// The transceiver thread now running, counted from the program's start.
    rig_number: u64,
    /// WSJT-X's "Test CAT": settings not kept yet, the transceiver runs with in place of the
    /// settings' own.
    rig_test: Option<settings::Rig>,
    /// The Hamlib library, once loaded, and where from.
    hamlib: Option<(String, Arc<Hamlib>)>,
    /// "Update Hamlib": the update in use since the program started, which is loaded
    /// while "Hamlib library" is empty; whether one is being downloaded, and why the last failed.
    hamlib_update: Option<hamlib_update::Installed>,
    hamlib_downloading: bool,
    hamlib_update_error: Option<String>,
    udp: Option<Udp>,
    next_heartbeat: f64,
    psk: Option<Psk>,
    site: Option<SiteServer>,
    site_status: SiteStatus,
    /// The QSOs logged while no page of the site was connected, the first logged first.
    site_unsent: Vec<Unsent>,
    qrz: Qrz,
    recent: VecDeque<Recent>,
    next_decode_id: u64,
    hidden: u64,
    /// Who has been heard with a square outside the country of the callsign, and how often, and
    /// whom other stations call.
    doubts: Doubts,
    /// Whether the sound card gives sound, while it is the source.
    sound: Option<SoundWatch>,
    /// WSJT-Z's ignore list: the permanent one of the settings, and what the session added.
    ignored: IgnoreList,
    /// When the ignore list was last the permanent one again: WSJT-Z's "List reset interval"
    /// counts from then.
    ignored_since: f64,
    /// When "Enable Tx" was last on, or the station transmitted or tuned, ms: WSJT-X's
    /// `m_dateTimeLastTX`. `None` until the first time.
    went: Option<f64>,
    last_qso: Option<QsoStatus>,
    last_listening: Listening,
    /// WSJT-X's "Save": the period that waits for a decode to be written.
    saver: Saver,
    /// The UTC day old saved files were last looked for.
    save_cleaned: Option<i64>,
    /// A Hound's Fox, once it gave us our report.
    fox: Option<Fox>,
    /// The callsign in DX Call the decoder was last told.
    learned: Option<String>,
    /// The Tx dial with split the transceiver was last told of.
    split_sent: Option<u64>,
    /// WSJT-X's `m_bWarnedSplit`: a Hound with no split is warned once.
    warned_split: bool,
}

/// Where the Fox gave a Hound its report, and how many R-reports went out since (WSJT-X's
/// `m_nFoxFreq`, `m_nSentFoxRrpt`).
struct Fox {
    hz: u32,
    sent: u32,
}

fn qso_settings(s: &Settings) -> qso::Settings {
    let mut q = qso::Settings::new(&s.call(), s.grid());
    q.automation = s.automation;
    q.rr73 = s.rr73;
    q.skip_tx1 = s.skip_tx1;
    q.limits = s.limits;
    q.watchdog = watchdog_periods(s);
    q.priority = s.priority;
    q.mode_switch = s.mode_switch;
    q.auto_ignore = s.ignore.auto;
    q.treat_73 = s.treat_73;
    q.hound = s.hound;
    q
}

/// The Tx watchdog's minutes in the periods of the mode the automaton counts: 6 minutes are 24
/// periods of FT8 and 48 of FT4.
fn watchdog_periods(s: &Settings) -> u32 {
    let ms = i64::from(s.tx_watchdog) * 60_000;
    (ms / Timing::of(s.mode).period_ms) as u32
}

/// Whole seconds left until `until`, as WSJT-X writes them on its "Tune" button: 0 once it is
/// past.
fn seconds_left(until: Option<f64>, now: f64) -> Option<u32> {
    until.map(|u| ((u - now) / 1000.0).ceil().max(0.0) as u32)
}

/// A second of a steady tone at `hz`, peaking at `level`. A whole number of hertz goes into a
/// second a whole number of times, so the second repeats without a seam; the phase is reduced in
/// integers, so the seam is exact.
#[cfg_attr(not(feature = "audio"), allow(dead_code))]
fn tone(rate: u32, hz: u32, level: f32) -> Vec<f32> {
    let rate = u64::from(rate.max(1));
    (0..rate)
        .map(|i| {
            let cycle = (u64::from(hz) * i % rate) as f64 / rate as f64;
            level * (std::f64::consts::TAU * cycle).sin() as f32
        })
        .collect()
}

/// The automaton's periods left on the watchdog as WSJT-X's whole minutes: 6 until a minute has
/// gone, 1 in the last minute, 0 when it has run out.
fn watchdog_minutes(periods: u64, t: Timing) -> u32 {
    (periods * t.period_ms as u64).div_ceil(60_000) as u32
}

fn decoder_config(s: &Settings) -> decoder::Config {
    let mut high = s.decoding.high_hz;
    if s.hound && !s.rx_all_freqs && s.decoding.low_hz < HOUND_TOP_HZ {
        high = high.min(HOUND_TOP_HZ);
    }
    decoder::Config {
        mode: s.mode,
        band: (s.decoding.low_hz as f32, high as f32),
        depth: s.decoding.depth.into(),
        preset: s.decoding.preset.into(),
    }
}

/// The country filter the settings ask for now.
fn country_filter(filter: &settings::Filter) -> CountryFilter {
    CountryFilter::default()
        .excluding(filter.excluding().iter().cloned())
        .hunting(filter.hunting().iter().cloned())
        .on_continents(filter.continents.iter().copied())
}

/// WSJT-X's Hound is FT8's: "H" goes to FT8 (`on_houndButton_clicked`), and FT4 turns it off
/// (`on_actionFT4_triggered`), as it does when WSJT-X starts in FT4. Auto CQ and auto-call are
/// not a Hound's.
fn hound_rules(s: &mut Settings, was_hound: bool) {
    if s.hound && s.mode != Mode::Ft8 {
        if was_hound {
            s.hound = false;
        } else {
            s.mode = Mode::Ft8;
        }
    }
    if s.hound {
        s.automation = Automation::Manual;
    }
}

/// Where a Hound calls when Tx is below 1000 Hz: at random in 1000–2998 Hz, as WSJT-X's
/// `QRandomGenerator::bounded (1000, 2999)`.
fn random_hound_hz() -> u32 {
    use std::hash::BuildHasher;
    let r = std::collections::hash_map::RandomState::new().hash_one(now_ms().to_bits());
    1000 + (r % 1999) as u32
}

/// WSJT-X's XIT with split for a Tx frequency (`MainWindow::setXIT`): the transceiver transmits
/// this far off the dial, so that the audio goes out in 1500–1999 Hz.
fn xit_of(tx_hz: u32) -> i64 {
    i64::from(tx_hz / 500 * 500) - 1500
}

/// The audio frequency of a transmission at `tx_hz` with the XIT `xit`.
fn audio_hz(tx_hz: u32, xit: i64) -> u32 {
    (i64::from(tx_hz) - xit).max(0) as u32
}

fn mfsk_mode(mode: Mode) -> mfsk_core::Mode {
    match mode {
        Mode::Ft8 => mfsk_core::Mode::Ft8,
        Mode::Ft4 => mfsk_core::Mode::Ft4,
    }
}

/// `text` as it goes out in `mode`. The RR73 that ends a standard message is sent as the square
/// RR73: so WSJT-X up to 3.2, JTDX and the programs on their code send it (`pack77_1`,
/// `lib/77bit/packjt77.f90`), of 120 RR73 in 91 periods of 20 m 118, and that is the one their
/// decoders take as known when they wait for it (`mrr73`, `lib/ft8/ft8b.f90`) and have in their
/// lists (`lib/ft8/ft8_a7.f90`). WSJT-X 3.3 sends an acknowledgment in its place, as the library
/// does unless told (`grid_rr73`, a change of the fork). Every decoder reads both as RR73.
fn encoded(mode: Mode, text: &str) -> Result<Encoded, EncodeError> {
    encode_with(mfsk_mode(mode), text, &EncodeOptions::new().grid_rr73(true))
}

/// WSJT-X's "Blank line between decoding periods" (`MainWindow::readFromStdout`): the band
/// right-aligned in 40 dashes, or with "Show blank line with time stamp" the period's start, the
/// band and the mode. WSJT-X closes the line with dashes when it shows the country, as here.
fn separator(display: &settings::Display, start_ms: i64, band: &str, mode: Mode) -> Option<String> {
    if !display.blank_line {
        return None;
    }
    if display.blank_line_time {
        let t = UtcTime::from_unix(start_ms.div_euclid(1000));
        return Some(format!(
            "------ {:04}-{:02}-{:02} - {:02}:{:02}:{:02} UTC - {band} - {} ------",
            t.year,
            t.month,
            t.day,
            t.hour,
            t.minute,
            t.second,
            mode.name()
        ));
    }
    let band = if band.is_empty() {
        String::new()
    } else {
        format!(" {band}")
    };
    Some(format!("{band:->40}"))
}

fn hhmmss(ms: i64) -> String {
    let t = UtcTime::from_unix(ms.div_euclid(1000));
    format!("{:02}{:02}{:02}", t.hour, t.minute, t.second)
}

/// Write a record at the end of the log, the header first in a new one.
pub(crate) fn append_log(path: &Path, record: &str) -> io::Result<()> {
    let new = fs::metadata(path).map(|m| m.len() == 0).unwrap_or(true);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    if new {
        f.write_all(adif::header().as_bytes())?;
    }
    writeln!(f, "{record}")
}

/// What the audio alerts of a period have played: each sound once a period, WSJT-Z's beep and
/// the head of its lines in "Alerts log" once (`m_beeped`).
#[derive(Default)]
struct Alerting {
    period: Option<i64>,
    played: BTreeSet<Sound>,
    beeped: bool,
}

/// A QSO no page of the site has had yet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Unsent {
    call: String,
    /// The ADIF record, as [`site::qso_payload`] takes it.
    adif: String,
}

/// The QSOs that were waiting for a page of the site when the program last stopped.
fn load_site_unsent(dir: &Path) -> Vec<Unsent> {
    fs::read_to_string(dir.join(SITE_UNSENT))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

impl State {
    fn new(
        dir: PathBuf,
        inputs: mpsc::Sender<Input>,
        events: Events,
        cty_fallbacks: Vec<PathBuf>,
    ) -> State {
        let loaded = settings::load(&dir);
        let site_unsent = load_site_unsent(&dir);
        let mut notices = Vec::new();
        if let Some(p) = loaded.problem {
            notices.push(Notice {
                level: Level::Warning,
                text: format!("settings: {p}; the defaults are used"),
            });
        }
        let mut settings = loaded.settings;
        hound_rules(&mut settings, true);
        settings.waterfall.clamp();
        settings.highlighting.tidy();
        let timing = Timing::of(settings.mode);
        let tx = inputs.clone();
        let decoder = Decoder::start(decoder_config(&settings), move |out| {
            let _ = tx.send(Input::Decoder(out));
        });
        let tx = inputs.clone();
        let qrz = Qrz::start(
            settings.qrz_user.clone(),
            loaded.qrz_password.clone(),
            move |a| {
                let _ = tx.send(Input::Qrz(a));
            },
        );
        let hamlib_update = hamlib_update::OFFERED
            .then(|| hamlib_update::installed(&dir.join(hamlib_update::FOLDER)))
            .flatten();
        let mut state = State {
            inputs,
            events,
            dir,
            qrz_password: loaded.qrz_password,
            notices,
            cty: Cty::default(),
            worked: Worked::default(),
            filter: country_filter(&settings.filter),
            qso: QsoStateMachine::new(qso_settings(&settings)),
            timing,
            decoder,
            generation: 0,
            decoding: false,
            again: false,
            busy_said: false,
            assembler: Assembler::new(timing),
            spectrum: Spectrum::new(Look::of(&settings)),
            source: Source::None,
            source_id: 0,
            simulating: false,
            spectrum_period: None,
            heard: Vec::new(),
            heard_them: BTreeMap::new(),
            asking: heard_by::Asking::default(),
            fetcher: None,
            heard_asked: None,
            heard_error: None,
            our_tx: VecDeque::new(),
            speaker: false,
            alerting: Alerting::default(),
            alert_refused: false,
            all_txt_failed: false,
            call3: String::new(),
            call3_looked: None,
            #[cfg(feature = "audio")]
            output: None,
            tx: None,
            tx_periods: VecDeque::new(),
            busy: VecDeque::new(),
            listened: Default::default(),
            tuned: false,
            next_tx_id: 0,
            tune: None,
            clock_offset_ms: 0.0,
            clock_status: ClockStatus::default(),
            clock: None,
            clock_id: 0,
            clock_pending: None,
            clock_seen: (now_ms(), Instant::now()),
            ptt_tail: None,
            dial_held: false,
            wspr_warned: 0,
            rig: None,
            rig_status: RigStatus::default(),
            rig_number: 0,
            rig_test: None,
            hamlib: None,
            hamlib_update,
            hamlib_downloading: false,
            hamlib_update_error: None,
            udp: None,
            next_heartbeat: 0.0,
            psk: None,
            site: None,
            site_status: SiteStatus::default(),
            site_unsent,
            qrz,
            recent: VecDeque::new(),
            next_decode_id: 0,
            hidden: 0,
            doubts: Doubts::default(),
            sound: None,
            ignored: settings.ignore.permanent.clone(),
            ignored_since: now_ms(),
            went: None,
            last_qso: None,
            last_listening: Listening::Off,
            saver: Saver::default(),
            save_cleaned: None,
            fox: None,
            learned: None,
            split_sent: None,
            warned_split: false,
            settings,
            cty_fallbacks,
            separated: None,
            numbered: None,
        };
        state.load_cty();
        state.load_worked();
        state.call3 = call3::read(&state.dir).unwrap_or_default();
        state
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "a thread's body: what it is given is its own, and goes when it ends"
    )]
    fn run(&mut self, inputs: mpsc::Receiver<Input>) {
        self.startup();
        loop {
            let now = self.now_ms();
            let wait = (self.next_wake(now) - now).clamp(1.0, 1000.0);
            match inputs.recv_timeout(Duration::from_secs_f64(wait / 1000.0)) {
                Ok(Input::Command(EngineCommand::Shutdown)) => break,
                Ok(input) => {
                    self.input(input);
                    self.listening_status();
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            self.tick(self.now_ms());
        }
        self.shutdown();
    }

    fn startup(&mut self) {
        self.events.send(EngineEvent::Started {
            version: crate::VERSION.to_string(),
            settings: self.settings.clone(),
            config_dir: self.dir.clone(),
        });
        for n in std::mem::take(&mut self.notices) {
            self.events.send(EngineEvent::Notice(n));
        }
        self.countries();
        self.warn_filter();
        self.ignored_changed();
        if self.settings.clock.sync {
            self.start_clock();
        }
        self.warn_split();
        self.start_rig();
        self.start_udp();
        self.start_site();
        self.qso_status();
    }

    fn shutdown(&mut self) {
        self.halt();
        self.stop_source();
        #[cfg(feature = "audio")]
        {
            self.output = None;
        }
        self.udp = None;
        self.rig = None;
        self.site = None;
        self.psk = None;
        self.clock = None;
        self.events.send(EngineEvent::Stopped);
    }

    /// Tell the interfaces when the source of the sound changed.
    fn listening_status(&mut self) {
        let now = match self.source {
            Source::None => Listening::Off,
            #[cfg(feature = "audio")]
            Source::Live { .. } => Listening::SoundCard,
            Source::Realtime { .. } | Source::Files { .. } => Listening::Recordings,
        };
        if now != self.last_listening {
            self.last_listening = now;
            self.events.send(EngineEvent::Listening(now));
        }
    }

    fn notice(&self, level: Level, text: impl Into<String>) {
        self.events.send(EngineEvent::Notice(Notice {
            level,
            text: text.into(),
        }));
    }

    fn save(&self) {
        if let Err(e) = settings::save(&self.dir, &self.settings, &self.qrz_password) {
            self.notice(Level::Error, format!("settings could not be saved: {e}"));
        }
    }

    fn log_path(&self) -> PathBuf {
        self.settings
            .log_file
            .clone()
            .unwrap_or_else(|| self.dir.join(settings::LOG_FILE))
    }

    /// `cty.dat`: the one the settings name, else the configuration folder's, else the first of
    /// [`Options::cty_fallbacks`] there is.
    fn load_cty(&mut self) {
        let own = self
            .settings
            .cty_file
            .clone()
            .unwrap_or_else(|| self.dir.join(settings::CTY_FILE));
        let elsewhere = (self.settings.cty_file.is_none() && !own.exists())
            .then(|| self.cty_fallbacks.iter().find(|f| f.is_file()).cloned())
            .flatten();
        if let Some(file) = &elsewhere {
            self.notices.push(Notice {
                level: Level::Info,
                text: format!("countries from {}", file.display()),
            });
        }
        let path = elsewhere.unwrap_or(own);
        self.cty = if let Ok(text) = fs::read_to_string(&path) {
            match Cty::parse(&text) {
                Ok(cty) => cty,
                Err(e) => {
                    self.notice(Level::Error, format!("{}: {e:?}", path.display()));
                    Cty::default()
                }
            }
        } else {
            self.notices.push(Notice {
                level: Level::Info,
                text: format!(
                    "no {}: countries are not marked until a cty.dat is put there",
                    path.display()
                ),
            });
            Cty::default()
        };
    }

    fn load_worked(&mut self) {
        let text = fs::read_to_string(self.log_path()).unwrap_or_default();
        self.worked = Worked::from_log(&text, &self.cty);
    }

    fn next_wake(&self, now: f64) -> f64 {
        let mut t = now + 1000.0;
        if self.udp.is_some() {
            t = t.min(self.next_heartbeat);
        }
        if let Some(run) = &self.tx {
            t = t.min(if run.on { run.end_ms } else { run.ptt_at });
        }
        if let Some(tail) = &self.ptt_tail {
            t = t.min(tail.until);
        }
        if let Some(TuneRun {
            until: Some(until),
            left_s: Some(left),
            ..
        }) = &self.tune
        {
            // When the seconds shown change next, or the watchdog ends it.
            t = t.min(until - f64::from(left.saturating_sub(1)) * 1000.0);
        }
        t
    }

    fn tick(&mut self, now: f64) {
        self.wspr_guard();
        self.watch_clock();
        if self.ptt_on()
            && let Some(sound) = &mut self.sound
        {
            sound.keyed(now);
        }
        if let Some(sound) = &mut self.sound
            && sound.quiet(now)
        {
            self.notice(
                Level::Warning,
                format!(
                    "sound: nothing has come from the sound card for {:.0} s",
                    SoundWatch::QUIET_MS / 1000.0
                ),
            );
        }
        if now >= self.next_heartbeat
            && let Some(u) = &mut self.udp
        {
            u.client.heartbeat(crate::VERSION, "");
            self.next_heartbeat = now + wsjtx_udp::PULSE_SECONDS as f64 * 1000.0;
        }
        self.remove_old_saves(now);
        if self.going() {
            self.went = Some(now);
        }
        let reset = self.settings.ignore.reset_minutes;
        if reset > 0 && now - self.ignored_since >= f64::from(reset) * 60_000.0 {
            self.clear_ignored(now);
        }
        let mut started = None;
        let mut ended = false;
        if let Some(run) = &mut self.tx {
            if !run.on && now >= run.ptt_at {
                run.on = true;
                started = Some((run.period, run.text.clone(), run.freq, run.simulated));
            }
            // The audio says when it has ended; this is for when there is none, or it is lost.
            let grace = if run.simulated { 0.0 } else { 2000.0 };
            if run.on && now >= run.end_ms + grace {
                ended = true;
            }
        }
        if let Some((period, _, freq, false)) = &started {
            self.transmitted(*period, *freq);
        }
        self.ask_heard_by();
        if let Some((period, text, freq, simulated)) = started {
            if !simulated && let Some(rig) = &self.rig {
                // PTT held past the last transmission is this one's now.
                self.ptt_tail = None;
                rig.ptt(true);
            }
            self.all_txt_tx(now, &text, freq);
            self.events.send(EngineEvent::Transmit(Transmission {
                period,
                time: hhmmss(self.timing.start_ms(period)),
                text,
                freq,
                on: true,
                simulated,
                colours: self.settings.highlighting.transmitted(),
            }));
            self.udp_status();
        }
        if ended {
            self.end_tx();
        }
        if self.ptt_tail.as_ref().is_some_and(|tail| now >= tail.until) {
            self.ptt_tail = None;
            if let Some(rig) = &self.rig {
                rig.ptt(false);
            }
            self.update_split();
        }
        if self.dial_held && !self.ptt_on() {
            self.dial_held = false;
            self.update_split();
        }
        let mut tuned = false;
        if let Some(run) = &mut self.tune {
            let left = seconds_left(run.until, now);
            if left == Some(0) {
                // WSJT-X's `stopTuneATU`.
                tuned = true;
            } else if left != run.left_s {
                run.left_s = left;
                let simulated = run.simulated;
                self.events.send(EngineEvent::Tuning(Some(Tuning {
                    left_s: left,
                    simulated,
                })));
            }
        }
        if tuned {
            self.end_tune();
        }
    }

    fn input(&mut self, input: Input) {
        match input {
            Input::Command(c) => self.command(c),
            Input::Audio {
                source,
                t0_ms,
                samples,
            } if source == self.source_id => self.audio(t0_ms, &samples),
            Input::Audio { .. } => {}
            Input::Level { source, level } if source == self.source_id => {
                self.events.send(EngineEvent::Level(level));
            }
            Input::Level { .. } => {}
            Input::AudioError(e) => self.notice(Level::Error, format!("sound: {e}")),
            Input::AudioRate(which, nominal, found) => self.notice(
                Level::Info,
                format!(
                    "the sound {which} runs at {found:.0} Hz, not {nominal} ({:+.2} %): corrected for",
                    (found / f64::from(nominal) - 1.0) * 100.0
                ),
            ),
            Input::Decoder(out) => self.decoded(out),
            Input::Rig(n, status, done) if n == self.rig_number => self.rig_changed(status, done),
            Input::Rig(..) => {}
            Input::Udp(m) => self.udp_request(m),
            Input::Site(clients) => {
                self.site_status.clients = clients;
                if clients > 0 {
                    self.send_unsent();
                }
                self.events
                    .send(EngineEvent::Site(self.site_status.clone()));
            }
            Input::Qrz(a) => self.events.send(EngineEvent::Qrz(a)),
            Input::HeardBy(answer) => self.psk_heard(answer),
            Input::TxDone(id) => {
                if self.tx.as_ref().is_some_and(|r| r.id == id) {
                    self.end_tx();
                }
            }
            Input::SaveFailed(e) => self.notice(Level::Error, format!("Save: {e}")),
            #[cfg(feature = "audio")]
            Input::AlertFailed(why) => self.alert_failed(&why),
            Input::Clock(id, found) if id == self.clock_id => self.clock_found(found),
            Input::Clock(..) => {}
            Input::HamlibUpdated(done) => {
                self.hamlib_downloading = false;
                self.hamlib_update_error = done.err();
                self.list_rigs();
            }
            Input::PlaybackEnd(source) => {
                if source == self.source_id {
                    self.stop_source();
                    self.events.send(EngineEvent::PlaybackDone);
                }
            }
        }
    }

    fn command(&mut self, c: EngineCommand) {
        match c {
            EngineCommand::Settings(s) => {
                // The operator's settings end WSJT-X's "Test CAT": the transceiver is theirs
                // again, started afresh if they did not change it.
                let tested = self.rig_test.take().is_some();
                let same_rig = s.rig == self.settings.rig;
                let mut s = *s;
                // WSJT-X's "Tx" field and "Hold Tx Freq" are disabled then (`transmitDisplay`).
                if !self.qsy_allowed() {
                    s.tx_hz = self.settings.tx_hz;
                    s.hold_tx = self.settings.hold_tx;
                }
                self.apply_settings(s);
                if tested && same_rig {
                    self.start_rig();
                }
            }
            EngineCommand::QrzPassword(p) => {
                self.qrz_password = p;
                self.save();
                self.qrz
                    .credentials(&self.settings.qrz_user, &self.qrz_password);
            }
            EngineCommand::ListRigs => self.list_rigs(),
            EngineCommand::UpdateHamlib => self.update_hamlib(),
            EngineCommand::RevertHamlibUpdate => self.revert_hamlib_update(),
            EngineCommand::TestCat(rig) => {
                // `None` with no test running changes nothing.
                if rig.is_some() || self.rig_test.is_some() {
                    self.rig_test = rig.map(|r| *r);
                    self.start_rig();
                }
            }
            // Not over the PTT of a transmission or of Tune: those end by their own way.
            EngineCommand::TestPtt(on) => {
                if !self.keyed()
                    && let Some(rig) = &self.rig
                {
                    rig.ptt(on);
                }
            }
            EngineCommand::ListDevices => {
                #[cfg(feature = "audio")]
                let devices = crate::audio::devices();
                #[cfg(not(feature = "audio"))]
                let devices = Devices::default();
                self.events.send(EngineEvent::Devices(devices));
            }
            EngineCommand::Monitor(true) => self.start_live(),
            EngineCommand::Monitor(false) => self.stop_source(),
            EngineCommand::Playback { files, realtime } => {
                // Offered again by the window and the page alike, as WSJT-X keeps its `MRUdir`.
                if let Some(path) = files.first().cloned() {
                    self.change(|s| s.recordings = settings::Recordings { path, realtime });
                }
                self.start_playback(files, realtime);
            }
            EngineCommand::Mode(mode) => self.change(|s| s.mode = mode),
            EngineCommand::Dial(hz) => self.dial(hz),
            EngineCommand::RxFrequency(hz) => self.change(|s| s.rx_hz = hz),
            EngineCommand::TxFrequency(hz) => self.tx_frequency(hz, false),
            EngineCommand::TxFrequencyNow(hz) => self.tx_frequency(hz, true),
            EngineCommand::TxLevel(db) => {
                self.change(|s| s.audio.tx_level_db = db.clamp(-60.0, 0.0));
            }
            EngineCommand::Automation(a) => self.change(|s| s.automation = a),
            EngineCommand::Waterfall(w) => self.change(|s| s.waterfall = w),
            // WSJT-X's words for it (`MainWindow`, `LogBook::finished_loading`).
            EngineCommand::RescanLog => {
                self.load_worked();
                let mut said = format!(
                    "Scanned ADIF log, {} worked-before records created.",
                    self.worked.qsos()
                );
                if let Some(version) = self.cty.version() {
                    said += &format!(" CTY: {version}");
                }
                self.notice(Level::Info, said);
            }
            // WSJT-X refuses "Enable Tx" while tuning (`on_autoButton_clicked`).
            EngineCommand::EnableTx if self.tune.is_some() => {}
            EngineCommand::EnableTx => {
                self.operator(Command::EnableTx);
                self.keep_quiet();
            }
            EngineCommand::HaltTx => {
                self.operator(Command::Stop);
                self.halt();
            }
            EngineCommand::Tune(true) => self.tune(),
            EngineCommand::Tune(false) => self.end_tune(),
            EngineCommand::Call(id) => {
                if self.call(id) {
                    self.quick_call();
                }
            }
            EngineCommand::Caller(call) => {
                if self.excludes(&call) {
                    self.refuse(&call);
                } else {
                    self.operator(Command::Caller(call.clone()));
                    let partner = self.qso.partner();
                    if partner.is_some_and(|p| same_station(&p.call, &call)) {
                        self.quick_call();
                    }
                }
            }
            EngineCommand::Select(tx) => self.operator(Command::Select(tx)),
            EngineCommand::Now(tx) => self.now(tx),
            EngineCommand::Message { tx, text } => self.message(tx, &text),
            EngineCommand::AddMacro(text) => {
                let mut s = self.settings.clone();
                s.macros.push(text);
                self.apply_settings(s);
            }
            EngineCommand::GenerateMessages => self.operator(Command::Generate),
            EngineCommand::KeepTx5(on) => self.operator(Command::KeepTx5(on)),
            EngineCommand::LookupCall3 => self.lookup_call3(),
            EngineCommand::AddToCall3 { replace } => self.add_to_call3(replace),
            EngineCommand::ModeNow => {
                let next = match self.settings.automation {
                    Automation::AutoCq => Automation::AutoCall,
                    _ => Automation::AutoCq,
                };
                self.command(EngineCommand::Automation(next));
            }
            EngineCommand::TestAlert => {
                self.alert_refused = false;
                self.play(&BTreeSet::from([Sound::Test]), true);
            }
            EngineCommand::FreeFrequency => {
                let s = &self.settings;
                let (by, to) = self.free_frequency(s, ASKED_HOLD_DB);
                let choice = self.free_choice(FreeCause::Auto, by, to);
                // The interfaces do not offer it then.
                if self.qsy_allowed() {
                    if let Some(hz) = to {
                        self.tx_frequency(hz, false);
                    }
                    self.events.send(EngineEvent::FreeChoice(choice));
                }
            }
            EngineCommand::Browse { dir, wav } => {
                let dir = dir.unwrap_or_else(|| {
                    Some(self.save_dir())
                        .filter(|d| d.is_dir())
                        .unwrap_or_else(|| self.dir.clone())
                });
                match browse::list(&dir, wav) {
                    Ok(folder) => self.events.send(EngineEvent::Folder(folder)),
                    Err(e) => self.notice(Level::Error, format!("{}: {e}", dir.display())),
                }
            }
            EngineCommand::DeleteSaved => {
                let dir = self.save_dir();
                let n = save::remove_all(&dir);
                self.notice(
                    Level::Info,
                    format!("Saved files deleted in {}: {n}", dir.display()),
                );
            }
            EngineCommand::DxCall(call) => {
                let call = call.trim().to_ascii_uppercase();
                if !call.is_empty() && !is_callsign(&call) {
                    self.notice(Level::Warning, format!("{call}: not a callsign"));
                } else if self.excludes(&call) {
                    self.refuse(&call);
                    // The partner is who it was: the box shows it again, not what was typed.
                    if let Some(status) = &self.last_qso {
                        self.events.send(EngineEvent::Qso(status.clone()));
                    }
                } else {
                    self.operator(Command::DxCall(call));
                }
            }
            EngineCommand::DxGrid(grid) => self.operator(Command::DxGrid(grid)),
            EngineCommand::Report(report) => self.operator(Command::Report(report)),
            EngineCommand::Pounce(on) => {
                // WSJT-Z: Pounce turns Auto CQ and Auto Call off (`on_cb_autoCallNext_toggled`).
                if on {
                    self.change(|s| s.automation = Automation::Manual);
                }
                self.operator(Command::Pounce(on));
            }
            EngineCommand::TxFirst(first) => self.operator(Command::TxFirst(first)),
            EngineCommand::Erase(window) => {
                if window != 1 {
                    self.recent.clear();
                    if let Some(u) = &mut self.udp {
                        u.client.clear();
                    }
                }
                self.events.send(EngineEvent::Cleared(window));
            }
            // WSJT-X's button cannot be pressed while the decoder is busy (`decodeBusy`).
            EngineCommand::DecodeAgain if self.busy() => {}
            EngineCommand::DecodeAgain => {
                self.again = true;
                self.tell_busy();
                self.decoder.send(Job::Again {
                    generation: self.generation,
                    context: self.context(),
                });
                self.udp_status();
            }
            EngineCommand::ResetCounters => {
                self.hidden = 0;
                self.site_status.sent = 0;
                self.events.send(EngineEvent::Hidden(0));
                self.events
                    .send(EngineEvent::Site(self.site_status.clone()));
            }
            EngineCommand::Lookup(call) => self.qrz.lookup(&call),
            EngineCommand::LogQso(entry) => self.log_by_hand(&entry),
            EngineCommand::IgnoreDxCall => {
                if let Some(call) = self.qso.partner().map(|p| p.call.clone()) {
                    self.ignore(&call);
                }
            }
            EngineCommand::IgnoreDecode(id) => {
                let sender = self
                    .recent
                    .iter()
                    .find(|r| r.event.id == id)
                    .and_then(|r| r.heard.as_ref())
                    .map(|h| h.message.from().to_string());
                if let Some(call) = sender {
                    self.ignore(&call);
                }
            }
            EngineCommand::IgnoreList(calls) => {
                let mine = self.settings.call();
                let list = IgnoreList::new(calls.iter().filter(|c| !same_station(c, &mine)));
                if list != self.ignored {
                    self.ignored = list;
                    self.ignored_changed();
                }
            }
            EngineCommand::ClearIgnored => self.clear_ignored(self.now_ms()),
            EngineCommand::KeepIgnored => {
                let mut s = self.settings.clone();
                if s.ignore.permanent.merge(&self.ignored) {
                    self.apply_settings(s);
                }
                // WSJT-Z's words for it.
                let said = "Added current ignore list to permanent ignore list";
                self.notice(Level::Info, said);
            }
            // Not as the operator's other words: it starts no transmission late in the period.
            EngineCommand::Activity => self.qso_event(Event::Operator(Command::Activity)),
            EngineCommand::Shutdown => {}
            EngineCommand::Notice(n) => self.notice(n.level, n.text),
        }
        // "Monitor" and playback start and stop the sound card, and split with it.
        self.update_split();
    }

    fn change(&mut self, f: impl FnOnce(&mut Settings)) {
        let mut s = self.settings.clone();
        f(&mut s);
        self.apply_settings(s);
    }

    fn apply_settings(&mut self, mut new: Settings) {
        hound_rules(&mut new, self.settings.hound);
        new.filter.tidy();
        // WSJT-Z's `on_cbCQonlyIncl73_toggled`: calling who has just signed off, not on the
        // frequency of the QSO that ends.
        if new.treat_73 && !self.settings.treat_73 {
            new.hold_tx = true;
        }
        // WSJT-Z's "Smart Mode Switching" turns mode switching on, which holds the Tx frequency
        // but for auto-call under it (`on_cb_autoModeSwitch_customContextMenuRequested`,
        // `on_cb_autoModeSwitch_toggled`); under it Auto CQ picked holds the Tx frequency and
        // auto-call lets it go (`on_cbAutoCQ_toggled`, `on_cbAutoCall_toggled`).
        let (was, ms) = (self.settings.mode_switch, &mut new.mode_switch);
        if ms.smart && !was.smart {
            ms.enabled = true;
        }
        let smart_call = ms.smart && new.automation == Automation::AutoCall;
        if ms.enabled && !was.enabled && !smart_call {
            new.hold_tx = true;
        }
        let picked = new.automation != self.settings.automation || (ms.smart && !was.smart);
        if ms.enabled && ms.smart && picked {
            match new.automation {
                Automation::AutoCq => new.hold_tx = true,
                Automation::AutoCall => new.hold_tx = false,
                Automation::Manual | Automation::AutoQueue => {}
            }
        }
        if new.dial_hz != self.settings.dial_hz || new.mode != self.settings.mode {
            self.busy.clear();
            self.listened.iter_mut().for_each(VecDeque::clear);
        }
        new.waterfall.clamp();
        new.highlighting.tidy();
        // Macros as they go out, each once (WSJT-X's Tx5 box takes no duplicate).
        let mut macros: Vec<String> = Vec::new();
        for text in new.macros.iter().map(|m| on_air(m)) {
            if !text.is_empty() && !macros.contains(&text) {
                macros.push(text);
            }
        }
        new.macros = macros;
        if new == self.settings {
            return;
        }
        let old = std::mem::replace(&mut self.settings, new);
        let s = self.settings.clone();
        self.save();
        self.spectrum.set(Look::of(&s));
        let station = old.call() != s.call()
            || old.my_grid != s.my_grid
            || old.limits != s.limits
            || old.hound != s.hound;
        if old.hound != s.hound {
            self.fox = None;
        }
        if old.mode != s.mode {
            self.halt();
            self.timing = Timing::of(s.mode);
            self.assembler = Assembler::new(self.timing);
            self.tx_periods.clear();
            self.qso = QsoStateMachine::new(qso_settings(&s));
            self.reconfigure();
        } else if station {
            self.halt();
            self.qso = QsoStateMachine::new(qso_settings(&s));
        } else if old.automation != s.automation {
            self.qso_event(Event::Operator(Command::Automation(s.automation)));
        }
        if old.mode == s.mode && !station && old.tx_watchdog != s.tx_watchdog {
            self.qso.set_watchdog(watchdog_periods(&s));
        }
        let options = |s: &Settings| (s.priority, s.mode_switch, s.ignore.auto, s.treat_73);
        if old.mode == s.mode && !station && options(&old) != options(&s) {
            self.qso
                .set_options(s.priority, s.mode_switch, s.ignore.auto, s.treat_73);
        }
        // WSJT-X's double-clicks on Tx4 and Tx1 change the messages of the QSO under way.
        let messages = |s: &Settings| (s.rr73, s.skip_tx1);
        if old.mode == s.mode && !station && messages(&old) != messages(&s) {
            self.qso.set_messages(s.rr73, s.skip_tx1);
            self.qso_status();
        }
        // A station made permanent is ignored at once; WSJT-Z takes the permanent list only when
        // it starts and on "Clear".
        let made_permanent = s
            .ignore
            .permanent
            .calls()
            .iter()
            .filter(|c| !old.ignore.permanent.contains(c));
        if self.ignored.merge(&IgnoreList::new(made_permanent)) {
            self.ignored_changed();
        }
        if old.mode == s.mode && decoder_config(&old) != decoder_config(&s) {
            self.reconfigure();
        } else if old.mode == s.mode && old.dial_hz != s.dial_hz {
            // The fast phase under way answers for the old generation, which is not listened to.
            self.generation += 1;
            self.decoding = false;
            self.tell_busy();
            self.decoder.send(Job::Discard);
        }
        if old.dial_hz != s.dial_hz
            && self.rig_status.dial_hz != s.dial_hz
            && let Some(rig) = &self.rig
        {
            // WSJT-X's `setRig`: while PTT is on the transceiver hears of no frequency, unless
            // the settings allow it, and with split of the Tx dial alone then. Here it hears of
            // the dial when PTT is off; WSJT-X leaves it where it was until the next
            // transmission.
            let ptt = self.ptt_on();
            let held = ptt && !s.tx_qsy_allowed;
            if held || (ptt && self.split()) {
                rig.set_frequency_after_ptt(s.dial_hz);
            } else {
                rig.set_frequency(s.dial_hz);
            }
            self.dial_held |= held;
        }
        // The level needs no new sound: the next transmission takes it, and Tune at once.
        #[cfg(feature = "audio")]
        {
            let devices = |a: &settings::Audio| (a.input.clone(), a.output.clone(), a.channel);
            let live = matches!(self.source, Source::Live { .. });
            if live && devices(&old.audio) != devices(&s.audio) {
                self.end_tune();
                self.output = None;
                self.start_live();
            }
        }
        // WSJT-X's `setXIT` where it may retune while transmitting: Tune's tone stays in
        // 1500–2000 Hz, and the transceiver hears of the new Tx dial below.
        if old.tx_hz != s.tx_hz && s.tx_qsy_allowed {
            let xit = self.fresh_xit();
            if let Some(run) = &mut self.tune {
                run.xit = xit;
            }
        }
        if old.tx_hz != s.tx_hz || old.audio.tx_level_db != s.audio.tx_level_db {
            self.retune();
        }
        if old.rig != s.rig {
            self.start_rig();
        }
        if old.rig.hamlib != s.rig.hamlib {
            self.list_rigs();
        }
        if old.udp != s.udp {
            self.start_udp();
        }
        if old.psk_reporter != s.psk_reporter || station {
            self.psk = None;
        }
        if old.site != s.site {
            self.start_site();
        }
        if old.clock != s.clock {
            self.start_clock();
        }
        if old.qrz_user != s.qrz_user {
            self.qrz.credentials(&s.qrz_user, &self.qrz_password);
        }
        if old.filter != s.filter {
            self.filter = country_filter(&s.filter);
        }
        if old.cty_file != s.cty_file {
            self.load_cty();
            for n in std::mem::take(&mut self.notices) {
                self.events.send(EngineEvent::Notice(n));
            }
            self.countries();
        }
        if old.filter != s.filter || old.cty_file != s.cty_file {
            self.warn_filter();
            self.leave_excluded();
            self.forget_listed();
        }
        if old.cty_file != s.cty_file || old.log_file != s.log_file {
            self.load_worked();
        }
        self.update_split();
        self.warn_split();
        self.events.send(EngineEvent::Settings(s));
        self.qso_status();
        self.udp_status();
        // "Keep Tx on a quiet frequency" just ticked: as on "Enable Tx".
        if self.settings.free_freq.follow && !old.free_freq.follow {
            self.keep_quiet();
        }
    }

    /// A new decoder session: what the old one heard belongs to another mode, band or recording.
    fn reconfigure(&mut self) {
        self.generation += 1;
        self.decoding = false;
        self.tell_busy();
        self.decoder
            .send(Job::Configure(decoder_config(&self.settings)));
        self.learned = None;
        self.learn_partner();
    }

    /// The decoder knows the station in DX Call in full, as WSJT-X's does (`ft8apset`,
    /// `save_hash_call`): a Fox sends its own callsign hashed, `<KH7Z>`, and a Hound that never
    /// heard its CQ still tells it.
    fn learn_partner(&mut self) {
        let call = self.qso.partner().map(|p| p.call.clone());
        if call != self.learned {
            if let Some(c) = &call {
                self.decoder.send(Job::Learn(c.clone()));
            }
            self.learned = call;
        }
    }

    // ---- sources ----

    #[cfg(feature = "audio")]
    fn start_live(&mut self) {
        self.stop_source();
        if self.simulating {
            self.simulating = false;
            self.fresh_qso();
        }
        self.source_id += 1;
        let id = self.source_id;
        let (a, l, r, e) = (
            self.inputs.clone(),
            self.inputs.clone(),
            self.inputs.clone(),
            self.inputs.clone(),
        );
        match crate::audio::Capture::start(
            self.settings.audio.input.clone(),
            self.settings.audio.channel,
            move |t0_ms, samples| {
                let _ = a.send(Input::Audio {
                    source: id,
                    t0_ms,
                    samples,
                });
            },
            move |level| {
                let _ = l.send(Input::Level { source: id, level });
            },
            move |nominal, found| {
                let _ = r.send(Input::AudioRate("input", nominal, found));
            },
            move |err| {
                let _ = e.send(Input::AudioError(err));
            },
        ) {
            Ok(capture) => {
                self.source = Source::Live { _capture: capture };
                self.sound = Some(SoundWatch::new(self.now_ms()));
            }
            Err(err) => {
                self.notice(Level::Error, format!("sound input: {err}"));
                return;
            }
        }
        if self.output.is_none() {
            let (d, r, e) = (
                self.inputs.clone(),
                self.inputs.clone(),
                self.inputs.clone(),
            );
            match crate::audio::Output::start(
                self.settings.audio.output.clone(),
                move |id| {
                    let _ = d.send(Input::TxDone(id));
                },
                move |nominal, found| {
                    let _ = r.send(Input::AudioRate("output", nominal, found));
                },
                move |err| {
                    let _ = e.send(Input::AudioError(err));
                },
            ) {
                Ok(out) => self.output = Some(out),
                Err(err) => self.notice(
                    Level::Warning,
                    format!("sound output: {err}; nothing can be transmitted"),
                ),
            }
        }
    }

    #[cfg(not(feature = "audio"))]
    fn start_live(&mut self) {
        self.notice(
            Level::Error,
            "this build has no sound card: recordings only",
        );
    }

    fn stop_source(&mut self) {
        self.sound = None;
        let source = std::mem::replace(&mut self.source, Source::None);
        if let Source::Realtime { stop, thread } = source {
            stop.store(true, Ordering::SeqCst);
            if let Some(t) = thread {
                let _ = t.join();
            }
        }
        self.source_id += 1;
        self.assembler = Assembler::new(self.timing);
        if self.tx.as_ref().is_some_and(|r| r.simulated) {
            self.end_tx();
        }
        if self.tune.as_ref().is_some_and(|r| r.simulated) {
            self.end_tune();
        }
    }

    fn fresh_qso(&mut self) {
        self.halt();
        self.tx_periods.clear();
        self.qso = QsoStateMachine::new(qso_settings(&self.settings));
        self.reconfigure();
        self.qso_status();
    }

    /// Play recordings. The QSO under way and the permission to transmit stay: nothing goes out
    /// from a recording, and going back to the sound card starts afresh with transmitting off.
    fn start_playback(&mut self, files: Vec<PathBuf>, realtime: bool) {
        let files = crate::playback::expand(files);
        if files.is_empty() {
            self.notice(Level::Warning, "no .wav recordings there");
        }
        self.stop_source();
        self.halt();
        self.simulating = true;
        self.tx_periods.clear();
        self.reconfigure();
        self.source_id += 1;
        if realtime {
            let id = self.source_id;
            let stop = Arc::new(AtomicBool::new(false));
            let (a, e, d) = (
                self.inputs.clone(),
                self.inputs.clone(),
                self.inputs.clone(),
            );
            let thread = crate::playback::spawn_realtime(
                files,
                self.timing,
                self.clock_offset_ms,
                stop.clone(),
                move |t0_ms, samples| {
                    let _ = a.send(Input::Audio {
                        source: id,
                        t0_ms,
                        samples,
                    });
                },
                move |err| {
                    let _ = e.send(Input::AudioError(err));
                },
                move || {
                    let _ = d.send(Input::PlaybackEnd(id));
                },
            );
            self.source = Source::Realtime {
                stop,
                thread: Some(thread),
            };
        } else {
            self.source = Source::Files {
                files: files.into(),
                last: None,
                busy: false,
            };
            // Before the first period is told of.
            self.listening_status();
            self.next_file();
        }
    }

    /// The next recording, when the decoder is done with the one before: each to the end of its
    /// background phase, so that playing a set of files gives the same decodes every time.
    fn next_file(&mut self) {
        loop {
            let now = self.now_ms();
            let Source::Files { files, last, busy } = &mut self.source else {
                return;
            };
            if *busy {
                return;
            }
            let Some(path) = files.pop_front() else {
                self.source = Source::None;
                self.listening_status();
                self.events.send(EngineEvent::PlaybackDone);
                return;
            };
            let named = crate::playback::period_from_name(&path, self.timing);
            let period = named
                .or(last.map(|p| p + 1))
                .unwrap_or_else(|| self.timing.period_at(now as i64));
            *last = Some(period);
            let mut samples = match crate::playback::read_wav(&path) {
                Ok(s) => s,
                Err(e) => {
                    self.notice(Level::Error, e);
                    continue;
                }
            };
            samples.resize(self.timing.period_samples(), 0);
            let transmitted = self.tx_periods.contains(&period);
            self.events.send(EngineEvent::Period(PeriodEvent {
                mode: self.settings.mode,
                period,
                start_ms: self.timing.start_ms(period),
                transmitted,
            }));
            if transmitted {
                self.slot(period + 1);
                continue;
            }
            if let Source::Files { busy, .. } = &mut self.source {
                *busy = true;
            }
            self.decoding = true;
            self.tell_busy();
            self.decoder.send(Job::Decode {
                generation: self.generation,
                period,
                samples,
                fast_until: None,
                background_until: None,
                context: self.context(),
            });
            return;
        }
    }

    /// What the decoder is told each time it decodes, as WSJT-X's `decode()` fills the params
    /// block from the window. Where the QSO stands follows the message that goes out next, as
    /// WSJT-X's `m_QSOProgress` follows `m_ntx` (`guiUpdate`): Tx1, the call, waits for a
    /// report; Tx3, the R-report, for the rogers; Tx6, the CQ, for a reply.
    fn context(&self) -> decoder::Context {
        let s = &self.settings;
        let q = self.qso.settings();
        let partner = self.qso.partner();
        decoder::Context {
            rx_hz: s.rx_hz,
            tx_hz: s.tx_hz,
            my_call: q.my_call.clone(),
            my_grid: q.my_grid.map(|g| g.to_string()).unwrap_or_default(),
            dx_call: partner.map(|p| p.call.clone()).unwrap_or_default(),
            dx_grid: partner
                .and_then(|p| p.grid)
                .map(|g| g.to_string())
                .unwrap_or_default(),
            progress: match self.qso.next() {
                Tx::Tx1 => QsoProgress::Replying,
                Tx::Tx2 => QsoProgress::Report,
                Tx::Tx3 => QsoProgress::RogerReport,
                Tx::Tx4 => QsoProgress::Rogers,
                Tx::Tx5 => QsoProgress::Signoff,
                Tx::Tx6 => QsoProgress::Calling,
            },
            ap: s.decoding.ap,
            cq_only: self.only_listens(),
            // JTDX's search for the DX call (`lenabledxcsearch`, `MainWindow::decode`): DX Call
            // holds a station not logged yet, and the operator is not in a QSO with it:
            // "Enable Tx" is off, or WSJT-Z's Pounce waits for the station with nothing going
            // out, for its CQ or the end of its QSO with another.
            dx_search: partner.is_some_and(|p| !p.logged)
                && (!self.qso.tx_enabled() || self.qso.pounce()),
            agcc: s.decoding.agcc,
        }
    }

    /// WSJT-X's `m_transmitting or m_auto or m_tune`: "Enable Tx" is on, or the station transmits
    /// or tunes.
    fn going(&self) -> bool {
        self.qso.tx_enabled() || self.tx.is_some() || self.tune.is_some()
    }

    /// WSJT-X's `lapcqonly` (`MainWindow::decode`): the station has not been going for
    /// [`LISTENING_AFTER_MS`], or not at all since the program started, so nobody is calling it
    /// and the decoder takes nothing of the QSO as known. Never for a recording played back
    /// (`m_diskData`).
    fn only_listens(&self) -> bool {
        let recording = matches!(self.source, Source::Realtime { .. } | Source::Files { .. });
        !recording
            && !self.going()
            && self
                .went
                .is_none_or(|at| self.now_ms() - at > LISTENING_AFTER_MS)
    }

    /// The sound card is heard, not a recording.
    fn on_the_air(&self) -> bool {
        match self.source {
            #[cfg(feature = "audio")]
            Source::Live { .. } => true,
            _ => false,
        }
    }

    /// The folder WSJT-X's "Save" writes to.
    fn save_dir(&self) -> PathBuf {
        let s = &self.settings.save;
        s.dir
            .clone()
            .unwrap_or_else(|| self.dir.join(settings::SAVE_DIR))
    }

    /// WSJT-X's "Save": a period heard on the air goes to a file now ("Save all"), or once
    /// anything is decoded in it ("Save decoded").
    fn heard_for_save(&mut self, period: i64, samples: &[i16]) {
        let periods = self.settings.save.periods;
        if periods == SavePeriods::None {
            self.saver = Saver::default();
            return;
        }
        let r = self.recording(period, samples);
        if let Some(r) = self.saver.heard(periods, r) {
            self.write_saved(r);
        }
    }

    fn decoded_for_save(&mut self, period: i64) {
        if let Some(r) = self.saver.decoded(period) {
            self.write_saved(r);
        }
    }

    /// The file of a period, said of itself as WSJT-X says it: the station, the mode, the dial,
    /// the partner.
    fn recording(&self, period: i64, samples: &[i16]) -> Recording {
        let s = &self.settings;
        let partner = self.qso.partner();
        let grid = partner.and_then(|p| p.grid).map(|g| g.to_string());
        let info = save::Info {
            source: format!("{}; {}", s.call(), s.my_grid.trim()),
            comment: format!(
                "Mode={}; Freq={:.6}; DXCall={}; DXGrid={}",
                s.mode.name(),
                s.dial_hz as f64 / 1e6,
                partner.map_or("", |p| p.call.as_str()),
                grid.unwrap_or_default()
            ),
            software: format!("ft-station v{}", crate::VERSION),
            created: save::created(self.now_ms() as i64),
        };
        let n = save::samples_written(s.mode).min(samples.len());
        Recording {
            period,
            path: self
                .save_dir()
                .join(save::file_name(self.timing.start_ms(period))),
            bytes: save::wav(&samples[..n], &info),
        }
    }

    /// Written in a thread of its own: a slow disk does not hold up the reply.
    fn write_saved(&self, r: Recording) {
        let inputs = self.inputs.clone();
        std::thread::spawn(move || {
            if let Err(e) = save::write(&r) {
                let _ = inputs.send(Input::SaveFailed(e));
            }
        });
    }

    /// WSJT-X's "Remove saved files after 30 days": when the program starts, as in WSJT-X, and
    /// then each day it runs on.
    fn remove_old_saves(&mut self, now: f64) {
        let day = (now / 86_400_000.0).floor() as i64;
        if !self.settings.save.remove_after_30_days || self.save_cleaned == Some(day) {
            return;
        }
        self.save_cleaned = Some(day);
        let dir = self.save_dir();
        if let Some(before) = SystemTime::now().checked_sub(save::KEEP) {
            std::thread::spawn(move || save::remove_old(&dir, before));
        }
    }

    fn audio(&mut self, t0_ms: f64, samples: &[i16]) {
        // The sound card's audio comes timed by the computer's clock.
        #[cfg(feature = "audio")]
        let t0_ms = if matches!(self.source, Source::Live { .. }) {
            t0_ms + self.clock_offset_ms
        } else {
            t0_ms
        };
        let now = self.now_ms();
        if let Some(sound) = &mut self.sound
            && sound.came(now, samples)
        {
            self.notice(Level::Info, "sound: coming in again");
        }
        // A period begun: the spectrum's means start afresh, and its first line is stamped with
        // its start and band, as WSJT-X writes them in the waterfall.
        let period = self.timing.period_at(t0_ms as i64);
        if self.spectrum_period != Some(period) {
            let (power, spectra) = self.spectrum.take_heard();
            let tuned = std::mem::replace(&mut self.tuned, self.tune.is_some());
            if let Some(done) = self.spectrum_period
                && !tuned
            {
                self.listened(done, power, spectra);
            }
            self.spectrum_period = Some(period);
            let t = UtcTime::from_unix(self.timing.start_ms(period).div_euclid(1000));
            let band = band_of(self.settings.dial_hz).unwrap_or("");
            let stamp = format!("{:02}:{:02}:{:02}    {band}", t.hour, t.minute, t.second);
            self.spectrum.new_period(stamp);
        }
        let mut rows = Vec::new();
        self.spectrum.push(samples, &mut rows);
        // "Wide Graph" off: no interface shows the waterfall, and its lines go nowhere.
        if !self.settings.waterfall.hidden {
            for row in rows {
                self.events.spectrum(row);
            }
        }
        let mut ready = Vec::new();
        let lost = self.assembler.push(t0_ms, samples, &mut ready);
        let lost_s = lost as f64 / f64::from(crate::rx::RATE);
        // What the receiver did not send while the station transmitted is no audio lost.
        let keyed = self
            .sound
            .as_ref()
            .is_some_and(|s| s.keyed_from(now - lost_s * 1000.0));
        if lost > 0 && !keyed {
            self.notice(
                Level::Error,
                format!("sound: {lost_s:.1} s of received audio was lost"),
            );
        }
        for r in ready {
            self.period_ready(r.period, r.samples);
        }
    }

    /// A period heard to its decoding moment: decode it, unless the station transmitted in it.
    fn period_ready(&mut self, period: i64, samples: Vec<i16>) {
        let t = self.timing;
        let transmitted = self.tx_periods.contains(&period);
        self.events.send(EngineEvent::Period(PeriodEvent {
            mode: self.settings.mode,
            period,
            start_ms: t.start_ms(period),
            transmitted,
        }));
        // As WSJT-X, "Save all" keeps the periods of a transmission too: what the receiver hears
        // then, RF in the sound path among it.
        if self.on_the_air() {
            self.heard_for_save(period, &samples);
        }
        if transmitted {
            self.slot(period + 1);
            return;
        }
        let now = self.now_ms();
        let start = t.start_ms(period) as f64;
        let at = |ms: f64| {
            Some(Instant::now() + Duration::from_secs_f64(((ms - now) / 1000.0).max(0.0)))
        };
        self.decoding = true;
        self.tell_busy();
        self.decoder.send(Job::Decode {
            generation: self.generation,
            period,
            samples,
            fast_until: at(start + t.reply_deadline_ms() as f64),
            background_until: at(start + (t.period_ms + t.decode_ms) as f64),
            context: self.context(),
        });
        self.udp_status();
    }

    // ---- decodes ----

    fn decoded(&mut self, out: decoder::Output) {
        match out {
            decoder::Output::Fast {
                generation,
                period,
                decodes,
            } if generation == self.generation => {
                self.decoding = false;
                self.tell_busy();
                if !decodes.is_empty() {
                    self.decoded_for_save(period);
                }
                let fox = self.fox_report(&decodes);
                let heard = self.take(period, decodes, Wave::Fast);
                self.qso_event(Event::Decodes {
                    period: period as u64,
                    heard,
                    under_way: self.tx.as_ref().map(|r| r.period as u64),
                });
                self.hound_reply(fox);
                self.pounce(period);
                self.slot(period + 1);
                self.udp_status();
            }
            decoder::Output::Background {
                generation,
                period,
                decode,
            } if generation == self.generation => {
                self.decoded_for_save(period);
                let decodes = vec![decode];
                let fox = self.fox_report(&decodes);
                let heard = self.take(period, decodes, Wave::Background);
                if !heard.is_empty() {
                    // The Fox's frequency first: a late reply changes the transmission under way,
                    // and the new message goes out where the Fox wants it.
                    self.hound_reply(fox);
                    self.qso_event(Event::Decodes {
                        period: period as u64,
                        heard,
                        under_way: self.tx.as_ref().map(|r| r.period as u64),
                    });
                    self.pounce(period);
                }
            }
            // Only the end of a recording's own decode: a background phase that a new session
            // cut short says so too.
            decoder::Output::Idle { generation } if generation == self.generation => {
                if let Source::Files { busy, .. } = &mut self.source {
                    *busy = false;
                    self.next_file();
                }
            }
            // Of any generation, so that the button does not stay lit; what it found was shown
            // as it came. WSJT-X says nothing, but shows what it decodes again a second time,
            // so its button never seems to do nothing.
            decoder::Output::Again {
                generation,
                rx_hz,
                period,
                found,
                finished,
            } => {
                self.again = false;
                self.tell_busy();
                self.udp_status();
                if generation != self.generation {
                    return;
                }
                let Some(period) = period else {
                    self.notice(Level::Info, "Nothing to decode yet");
                    return;
                };
                let t = UtcTime::from_unix(self.timing.start_ms(period).div_euclid(1000));
                let what = match found {
                    0 => "nothing new".to_string(),
                    1 => "1 new message".to_string(),
                    n => format!("{n} new messages"),
                };
                let how = if finished { "" } else { ", stopped" };
                self.notice(
                    Level::Info,
                    format!(
                        "{:02}:{:02}:{:02} decoded again at {rx_hz} Hz{how}: {what}",
                        t.hour, t.minute, t.second
                    ),
                );
            }
            _ => {}
        }
    }

    /// The decoder is busy with the fast phase of a period or a decode again: WSJT-X's
    /// `m_decoderBusy`. The background phase does not count: WSJT-X has none, and a decode again
    /// steps in before it.
    fn busy(&self) -> bool {
        self.decoding || self.again
    }

    /// Tell the interfaces when the decoder became busy or no longer is.
    fn tell_busy(&mut self) {
        let busy = self.busy();
        if busy != self.busy_said {
            self.busy_said = busy;
            self.events.send(EngineEvent::Decoding(busy));
        }
    }

    /// Mark the decodes, show those the country filter lets through, and hand them all to the
    /// QSO automaton, which knows to start nothing with a hidden station.
    fn take(&mut self, period: i64, decodes: Vec<fts_decode::Decode>, wave: Wave) -> Vec<Heard> {
        let s = &self.settings;
        let my_call = s.call();
        let partner = self.qso.partner().map(|p| p.call.clone());
        let band = band_of(s.dial_hz).unwrap_or("");
        let marker = Marker {
            cty: &self.cty,
            worked: &self.worked,
            filter: &self.filter,
            ignored: &self.ignored,
            my_call: &my_call,
            my_grid: s.grid(),
            band,
            mode: s.mode,
            highlighting: &s.highlighting,
            principal_prefix: s.display.principal_prefix,
        };
        let also_73 = s.highlighting.also_73 || s.treat_73;
        let marked: Vec<_> = decodes
            .into_iter()
            .map(|d| {
                let message = d.fields.as_ref().and_then(Message::from_fields);
                // What is new about the sender of what WSJT-X colours as a CQ: what the audio
                // alerts sound for.
                let cq_like = message
                    .as_ref()
                    .is_some_and(|m| matches!(m, Message::Cq { .. }) || (also_73 && m.signs_off()));
                let news = match &message {
                    Some(m) if cq_like => marker.news_of(m),
                    _ => Vec::new(),
                };
                let mut marks = d
                    .fields
                    .as_ref()
                    .map(|f| marker.marks_of(f))
                    .unwrap_or_default();
                if let Some(f) = &d.fields {
                    let snr = d.snr_db.round() as i32;
                    let verdict = marker.filtered(&s.filtering, f, snr);
                    (marks.filtered, marks.preferred) = (verdict.filtered, verdict.preferred);
                }
                (d, message, marks, news)
            })
            .collect();
        let start = self.timing.start_ms(period);
        let mode = self.settings.mode;
        let separator = separator(&self.settings.display, start, band, mode);
        let cq_only = self.settings.cq_only && !self.settings.hound;
        let dial = self.settings.dial_hz;
        let rx_hz = self.settings.rx_hz;
        let hound = self.settings.hound;
        let filter_callers = self.settings.filtering.callers;
        let live = !self.simulating && !matches!(self.source, Source::None);
        let spot = self.settings.psk_reporter.enabled && live;
        let mut heard = Vec::new();
        let mut all_txt = Vec::new();
        let hidden_before = self.hidden;
        self.heard_them
            .retain(|_, (_, at)| start / 1000 - *at < heard_by::KEEP_S);
        let mut sounds = BTreeSet::new();
        let mut alert_lines = Vec::new();
        for (d, message, mut marks, news) in marked {
            let (excluded, km) = (marks.excluded, marks.km);
            // A decode that was given its sender's callsign is no hearing of the station: a7, a9,
            // the hypotheses of a QSO past its first call (a3 to a6, a8) and the search for DX
            // Call (a10).
            let found_itself = matches!(d.apriori, None | Some(1 | 2));
            if let Some(m) = &message {
                marks.held = self.doubts.holds(m, marks.doubt, period, found_itself);
            } else if let Some(f) = &d.fields {
                marks.held = self.doubts.holds_unread(f, marks.doubt, found_itself);
            }
            // A doubt that holds keeps the station from PSK Reporter and goes to the programs on
            // UDP as WSJT-X's `?` does (`Verdict::lowConfidence` of JTDX_CONTEST's
            // `phantomdecodes.h`).
            // WSJT-Z's filtering leaves the partner of the QSO under way be (`callsignFiltered`),
            // and one who calls me unless "Apply filtering to stations calling us".
            let from_partner = partner.as_deref().is_some_and(|partner| {
                let from = message.as_ref().map(Message::from);
                from.is_some_and(|from| same_station(from, partner))
            });
            let calls_me = message.as_ref().is_some_and(|m| m.is_to(&my_call));
            if from_partner || (calls_me && !filter_callers) {
                marks.filtered = false;
            }
            marks.heard_us = message
                .as_ref()
                .is_some_and(|m| self.heard_us(m.from(), band, start / 1000));
            let held = marks.held;
            let snr = d.snr_db.round() as i32;
            let freq = d.freq_hz.round().max(0.0) as u32;
            // How this station hears the sender: what "Heard by" weighs its reports against,
            // hidden or not.
            if live
                && !d.low_confidence
                && !held
                && !excluded
                && let Some(m) = &message
            {
                let key = (base_call(m.from()).to_string(), band.to_string());
                self.heard_them.insert(key, (snr, start / 1000));
            }
            if !self.simulating {
                all_txt.push(all_txt::rx(
                    start,
                    dial,
                    mode,
                    snr,
                    d.dt_sec,
                    freq,
                    &d.text,
                    d.low_confidence || held,
                    d.apriori,
                ));
            }
            let h = message.clone().map(|message| Heard {
                message,
                snr,
                marks: marks.clone(),
            });
            // What a hunt or the continents hide is shown all the same when the partner sends
            // it: the operator took that station, and has to see its QSO. An excluded station
            // is nobody's partner.
            let partners = !marks.excluded && from_partner;
            if marks.hidden && !partners {
                self.hidden += 1;
            } else {
                // WSJT-X's `?`: kept from PSK Reporter (`MainWindow::pskPost`) and told to
                // the programs on UDP (`MainWindow::postDecode`).
                let low_confidence = d.low_confidence;
                let to_me = message.as_ref().is_some_and(|m| m.is_to(&my_call));
                let cq = matches!(message, Some(Message::Cq { .. }));
                // What WSJT-X colours as a CQ, which is what its "CQ only" keeps, and WSJT-Z's
                // "Treat 73's as CQ".
                let cq_like = cq || (also_73 && message.as_ref().is_some_and(Message::signs_off));
                // WSJT-Z leaves an ignored station and one its filtering leaves out of Band
                // Activity unless it calls me, and keeps what calls me with "CQ only".
                let band_activity =
                    to_me || (!marks.ignored && !marks.filtered && (!cq_only || cq_like));
                let separator = separator
                    .clone()
                    .filter(|_| band_activity && self.separated != Some(period));
                if separator.is_some() {
                    self.separated = Some(period);
                }
                // The audio alerts: not for an ignored station, nor for a decode most likely
                // nobody sent.
                if let Some(m) = message.as_ref().filter(|_| !marks.ignored && !held) {
                    let partner = self.qso.partner();
                    let dx_grid = partner.and_then(|p| p.grid).map(|g| g.to_string());
                    sounds.extend(self.settings.alerts.sounds(&alerts::Heard {
                        message: m,
                        marks: &marks,
                        news: &news,
                        to_me,
                        dx_call: partner.map(|p| p.call.as_str()),
                        dx_grid: dx_grid.as_deref(),
                    }));
                    // WSJT-Z's: a CQ, or with "Treat 73's as CQ" a message that signs off, from a
                    // station its filtering leaves in (`callsignFiltered`).
                    let z_cq = cq || (self.settings.treat_73 && m.signs_off());
                    if z_cq && !marks.filtered && self.settings.alerts.wsjtz(m.from(), &news) {
                        let country = marks.country.as_deref().unwrap_or("");
                        alert_lines.push(format!("{:<12}{country}", m.from()));
                    }
                }
                let number = band_activity.then(|| {
                    let n = match self.numbered {
                        Some((p, n)) if p == period => n + 1,
                        _ => 1,
                    };
                    self.numbered = Some((period, n));
                    n
                });
                let id = self.next_decode_id;
                self.next_decode_id += 1;
                let event = DecodeEvent {
                    id,
                    mode,
                    period,
                    time: hhmmss(start),
                    snr,
                    dt: d.dt_sec,
                    freq,
                    text: d.text.clone(),
                    wave,
                    apriori: d.apriori,
                    low_confidence,
                    marks,
                    to_me,
                    caller: message
                        .as_ref()
                        .filter(|_| to_me)
                        .map(|m| m.from().to_string()),
                    cq,
                    // A Hound's Rx Frequency shows only what is for it (`readFromStdout`).
                    rx_window: to_me || (!hound && freq.abs_diff(rx_hz) <= 10),
                    band_activity,
                    number,
                    separator,
                };
                let udp = wsjtx_udp::Decode {
                    new: true,
                    time_ms: start.rem_euclid(86_400_000) as u32,
                    snr,
                    dt: f64::from(d.dt_sec),
                    df: freq,
                    mode: match mode {
                        Mode::Ft8 => "~",
                        Mode::Ft4 => "+",
                    }
                    .into(),
                    message: d.text,
                    low_confidence: low_confidence || held,
                    off_air: false,
                };
                self.events.send(EngineEvent::Decode(event.clone()));
                self.heard_at(period, freq);
                if let Some(u) = &mut self.udp {
                    u.client.decode(&udp);
                }
                if spot
                    && !low_confidence
                    && !held
                    && let Some(m) = &message
                {
                    self.spot(m, snr, dial + u64::from(freq), mode, &my_call);
                }
                if live
                    && !low_confidence
                    && !held
                    && !excluded
                    && let Some(m) = &message
                {
                    self.heard_on_air(m, start, km, &my_call);
                }
                self.recent.push_back(Recent {
                    event,
                    heard: h.clone(),
                    udp,
                });
                if self.recent.len() > RECENT {
                    self.recent.pop_front();
                }
            }
            heard.extend(h);
        }
        if self.hidden != hidden_before {
            self.events.send(EngineEvent::Hidden(self.hidden));
        }
        self.all_txt(start, &all_txt);
        self.alert(period, start, band, &sounds, alert_lines);
        heard
    }

    /// The audio alerts of what a period's decodes brought: each sound once a period, and
    /// WSJT-Z's beep with the head of its "Alerts log" before the first of its lines.
    fn alert(
        &mut self,
        period: i64,
        start: i64,
        band: &str,
        sounds: &BTreeSet<Sound>,
        lines: Vec<String>,
    ) {
        if self.alerting.period != Some(period) {
            self.alerting = Alerting {
                period: Some(period),
                ..Alerting::default()
            };
        }
        let mut new: BTreeSet<Sound> = sounds.difference(&self.alerting.played).copied().collect();
        if !lines.is_empty() {
            let mut log = Vec::new();
            if !self.alerting.beeped {
                self.alerting.beeped = true;
                new.insert(Sound::Beep);
                let t = UtcTime::from_unix(start.div_euclid(1000));
                log.push(format!(
                    "[{band}] {:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                    t.year, t.month, t.day, t.hour, t.minute, t.second
                ));
            }
            log.extend(lines);
            self.events.send(EngineEvent::AlertLog(log));
        }
        if new.is_empty() {
            return;
        }
        self.alerting.played.extend(&new);
        // A recording's go to the pages alone, which play them as they would on the air.
        let here = !self.simulating;
        self.play(&new, here);
    }

    /// Play `sounds` on the pages open on other machines and, when `here`, on the computer's
    /// default output, unless it is the transceiver's. Why they cannot be played here is told
    /// once.
    fn play(&mut self, sounds: &BTreeSet<Sound>, here: bool) {
        let tones = alerts::tones(sounds);
        self.events.send(EngineEvent::Alert(Alert {
            sounds: sounds.iter().copied().collect(),
            tones: tones.clone(),
        }));
        if !here || !self.speaker {
            return;
        }
        #[cfg(feature = "audio")]
        {
            let output = self.settings.audio.output.as_deref();
            let inputs = self.inputs.clone();
            let failed = move |why| {
                let _ = inputs.send(Input::AlertFailed(why));
            };
            if let Err(why) = crate::audio::alert(tones, output, failed) {
                self.alert_failed(&why);
            }
        }
    }

    /// Why an alert was not played on this computer: told once, until "Test" asks again.
    #[cfg(feature = "audio")]
    fn alert_failed(&mut self, why: &str) {
        if !self.alert_refused {
            self.alert_refused = true;
            self.notice(
                Level::Warning,
                format!("Audio alerts are not played on this computer: {why}"),
            );
        }
    }

    /// Lines at `ms` at the end of `ALL.TXT`, or of the year's or the month's, unless writing it
    /// is off. A file that cannot be written to is told of once, until it can be again.
    fn all_txt(&mut self, ms: i64, lines: &[String]) {
        let Some(file) = all_txt::file(self.settings.save.all_txt, ms) else {
            return;
        };
        match all_txt::append(&self.dir, &file, lines) {
            Ok(()) => self.all_txt_failed = false,
            Err(e) => {
                if !self.all_txt_failed {
                    self.all_txt_failed = true;
                    let path = self.dir.join(file);
                    self.notice(Level::Error, format!("{}: {e}", path.display()));
                }
            }
        }
    }

    /// A transmission begins, at `at_ms`: `ALL.TXT` has it, unless it is made to a recording.
    fn all_txt_tx(&mut self, at_ms: f64, text: &str, freq: u32) {
        if !self.simulating {
            let s = &self.settings;
            let line = all_txt::tx(at_ms as i64, s.dial_hz, s.mode, freq, text);
            self.all_txt(at_ms as i64, &[line]);
        }
    }

    /// A station heard, to PSK Reporter: `MainWindow::pskPost` and the fork's rule of the
    /// stations that give a locator or call CQ.
    fn spot(&mut self, m: &Message, snr: i32, freq: u64, mode: Mode, my_call: &str) {
        let (from, grid) = match m {
            Message::Cq { from, grid, .. } => (from, *grid),
            Message::To {
                from,
                exchange: Exchange::Call(grid),
                ..
            } if grid.is_some() => (from, *grid),
            _ => return,
        };
        if same_station(from, my_call) || from.starts_with('<') {
            return;
        }
        if self.psk.is_none() {
            self.psk = Some(self.start_psk());
        }
        if let Some(Psk { tx: Some(tx), .. }) = &self.psk {
            let _ = tx.send(PskMessage::Spot(pskreporter::Spot {
                callsign: from.clone(),
                locator: grid.map(|g| g.to_string()).unwrap_or_default(),
                snr,
                frequency: freq,
                mode: mode.name().to_string(),
                time: self.now_s() as u32,
            }));
        }
    }

    fn start_psk(&self) -> Psk {
        let s = &self.settings;
        let receiver = pskreporter::Receiver {
            callsign: s.call(),
            locator: s.grid().map(|g| g.to_string()).unwrap_or_default(),
            program_info: site::VERSION.to_string(),
            antenna: s.psk_reporter.antenna.clone(),
            rig_information: match s.rig.kind {
                RigKind::None => "No CAT control".into(),
                RigKind::Rigctld => "Hamlib rigctld".into(),
                RigKind::Hamlib => s.rig.model_name.clone(),
                RigKind::OmniRig1 => "OmniRig Rig 1".into(),
                RigKind::OmniRig2 => "OmniRig Rig 2".into(),
            },
        };
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("pskreporter".into())
            .spawn(move || psk_thread(receiver, rx))
            .ok();
        Psk {
            tx: Some(tx),
            thread,
        }
    }

    // ---- "Heard by" ----

    /// A transmission of this station begun: what reports of it heard, and the panel asks
    /// PSK Reporter five minutes on.
    fn transmitted(&mut self, period: i64, freq: u32) {
        let start = self.timing.start_ms(period);
        self.our_tx.push_back((start, self.settings.dial_hz, freq));
        while self
            .our_tx
            .front()
            .is_some_and(|(t, ..)| start - t > 2 * heard_by::KEEP_S * 1000)
        {
            self.our_tx.pop_front();
        }
        self.asking.transmitted(self.now_s() as i64);
    }

    /// The transmission of this station a report at `time_ms` heard: the last that began before
    /// it, no more than two periods before.
    fn our_tx_at(&self, time_ms: i64) -> Option<(u64, u32)> {
        let span = 2 * self.timing.period_ms;
        self.our_tx
            .iter()
            .rev()
            .find(|(t, ..)| *t <= time_ms && time_ms - t <= span)
            .map(|&(_, dial, freq)| (dial, freq))
    }

    /// Ask PSK Reporter who hears this station, when the panel asks and it is time.
    fn ask_heard_by(&mut self) {
        let now = self.now_s() as i64;
        let call = self.settings.call();
        if !self.settings.psk_reporter.heard_by || call.is_empty() || !self.asking.due(now) {
            return;
        }
        self.asking.asked(now);
        self.heard_asked = Some(now);
        let inputs = self.inputs.clone();
        let fetcher = self.fetcher.get_or_insert_with(|| {
            heard_by::Fetcher::start(move |a| {
                let _ = inputs.send(Input::HeardBy(a));
            })
        });
        fetcher.ask(&call, self.asking.seq);
    }

    /// PSK Reporter's answer: its reports join the panel, an excluded country's left out.
    fn psk_heard(&mut self, answer: heard_by::Answer) {
        match answer {
            Err(e) => self.heard_error = Some(e),
            Ok((seq, reports)) => {
                self.heard_error = None;
                self.asking.seq = seq.or(self.asking.seq);
                for r in reports {
                    let Some(band) = band_of(r.frequency) else {
                        continue;
                    };
                    let time_ms = r.time_s * 1000;
                    let tx_hz = self
                        .our_tx_at(time_ms)
                        .filter(|(dial, freq)| r.frequency.abs_diff(dial + u64::from(*freq)) <= 100)
                        .map(|(_, freq)| freq);
                    let grid = r.locator.get(..6).or(r.locator.get(..4)).unwrap_or("");
                    let mut line =
                        heard_by::station(&r.receiver, band, r.time_s, HeardVia::PskReporter);
                    line.snr = r.snr;
                    line.tx_hz = tx_hz;
                    if !self.place(&mut line, grid) {
                        continue;
                    }
                    if !self.heard.iter().any(|h| {
                        h.via == HeardVia::PskReporter
                            && h.call == line.call
                            && h.time_s == line.time_s
                    }) {
                        self.heard.push(line);
                    }
                }
            }
        }
        self.tell_heard_by();
    }

    /// A station answered this station on the air: it heard it, and with a report it said how
    /// well.
    fn heard_on_air(&mut self, m: &Message, start_ms: i64, km: Option<f64>, my_call: &str) {
        let Message::To { to, from, exchange } = m else {
            return;
        };
        if !same_station(to, my_call) || same_station(from, my_call) || from == UNRESOLVED {
            return;
        }
        let Some(band) = band_of(self.settings.dial_hz) else {
            return;
        };
        let mut line = heard_by::station(from, band, start_ms.div_euclid(1000), HeardVia::Air);
        line.snr = match exchange {
            Exchange::Report(r) | Exchange::RogerReport(r) => Some(i32::from(*r)),
            _ => None,
        };
        line.tx_hz = self.our_tx_at(start_ms).map(|(_, freq)| freq);
        let grid = match exchange {
            Exchange::Call(Some(g)) => g.to_string(),
            _ => String::new(),
        };
        if !self.place(&mut line, &grid) {
            return;
        }
        if line.km.is_none() {
            line.km = km.map(|km| km.round() as u32);
        }
        self.heard.push(line);
        self.tell_heard_by();
    }

    /// Where a station of the panel is: its country, flag and distance. `false` for a station of
    /// an excluded country.
    fn place(&self, line: &mut HeardStation, grid: &str) -> bool {
        if self.filter.excluded_entity(&self.cty, &line.call).is_some() {
            return false;
        }
        if let Some(p) = self.cty.lookup(&line.call) {
            line.country = Some(fts_core::marks::country_name(&p.entity.name));
            line.flag = fts_core::flags::flag(&p.entity.primary_prefix).map(str::to_string);
        }
        if let Some(theirs) = Grid::parse(grid) {
            line.grid = grid.to_string();
            line.km = self
                .settings
                .grid()
                .map(|mine| fts_core::grid::path(mine, theirs).km.round() as u32);
        }
        true
    }

    fn tell_heard_by(&mut self) {
        let now = self.now_s() as i64;
        self.heard.retain(|h| now - h.time_s < heard_by::KEEP_S);
        let mut h = heard_by::sum_up(&self.heard, now);
        h.balance = heard_by::balance(&h.stations, |s| {
            let key = (base_call(&s.call).to_string(), s.band.clone());
            let (snr, at) = self.heard_them.get(&key)?;
            (now - at < heard_by::KEEP_S).then_some(*snr)
        });
        h.asked_s = self.heard_asked;
        h.error = self.heard_error.clone();
        self.events.send(EngineEvent::HeardBy(h));
    }

    // ---- the QSO ----

    fn qso_event(&mut self, event: Event) {
        // Before the machine decides on a transmission: one it counts as gone out has to go out.
        self.wspr_guard();
        let actions = self.qso.handle(event);
        self.apply(actions);
        // WSJT-X presses "Halt Tx" as soon as the message picked to go next is empty, with
        // "Enable Tx" on or a transmission under way (`guiUpdate`: `msgLength==0`). Here a
        // message with no text cannot be picked, which leaves a Hound's Tx1 with no Fox in DX
        // Call. Tune, which WSJT-X leaves alone, holds neither the permission nor a transmission.
        if (self.qso.tx_enabled() || self.tx.is_some())
            && self.qso.messages()[self.qso.next() as usize].is_empty()
        {
            self.stop();
        }
        self.learn_partner();
        self.follow_automation();
        self.qso_status();
    }

    /// "Halt Tx" that the program presses itself: the permission goes and a transmission stops.
    fn stop(&mut self) {
        let actions = self.qso.handle(Event::Operator(Command::Stop));
        self.apply(actions);
    }

    /// Whether `call` is of a country the filter excludes, by where it works or by its home
    /// callsign (`CountryFilter::excluded_entity`). That is the operator's word on whom the
    /// station works, and not only on whom it shows: an excluded station is not the partner,
    /// whoever names it (a callsign typed into DX Call, a decode picked, a server's Reply,
    /// Pounce), and no message goes out to one. The automaton, for its part, lets no decode of
    /// such a station move anything (`fts_core::qso`). What a hunt or the continents hide is not
    /// forbidden so: the automaton starts nothing with it, and the operator may.
    fn excludes(&self, call: &str) -> bool {
        self.filter.excluded_entity(&self.cty, call).is_some()
    }

    /// The first excluded station `text` is to.
    fn excluded_addressee(&self, text: &str) -> Option<String> {
        if !self.filter.active() {
            return None;
        }
        let to = Message::addressees(text);
        to.into_iter().find(|call| self.excludes(call))
    }

    /// The operator is told why `call`, an excluded station, is not worked.
    fn refuse(&self, call: &str) {
        let excluded = self.filter.excluded_entity(&self.cty, call);
        let country = excluded.map(|e| e.name.as_str()).unwrap_or_default();
        self.notice(
            Level::Warning,
            format!(
                "{call}: the country filter excludes {country}, and its stations are not worked"
            ),
        );
    }

    /// The country filter changed, or the `cty.dat` it goes by: a partner now excluded is the
    /// partner no more, and the permission to transmit goes with the QSO. A QSO with a station
    /// that a hunt or the continents have come to hide goes on.
    fn leave_excluded(&mut self) {
        let Some(call) = self.qso.partner().map(|p| p.call.clone()) else {
            return;
        };
        if self.excludes(&call) {
            self.refuse(&call);
            self.stop();
            self.operator(Command::DxCall(String::new()));
        }
    }

    /// The country filter, `cty.dat` or the ignore list changed: the stations they now take out
    /// leave the automaton's queue of callers and its decodes of the latest period, which keep
    /// the marks they came with. None of these stations would have joined the queue, and the
    /// automaton would answer a call it heard a moment before the change: with the country
    /// excluded since, it made the station its partner (rule 13), and only the refusal of
    /// `State::transmit` kept the answer off the air.
    fn forget_listed(&mut self) {
        let (filter, cty, ignored) = (&self.filter, &self.cty, &self.ignored);
        self.qso.forget(|call| {
            let place = cty.lookup(call);
            let station = place.map(|p| (p.entity.primary_prefix.as_str(), p.continent));
            filter.excluded_entity(cty, call).is_some()
                || filter.hides(station)
                || ignored.contains(call)
        });
        self.qso_status();
    }

    /// A country filter that is on with no `cty.dat` to go by tells no country from another:
    /// nothing is excluded then, a hunt and the continents hide everything, and the operator has
    /// to know it.
    fn warn_filter(&self) {
        if self.filter.active() && self.cty.entities().next().is_none() {
            let does = if self.filter.hides(None) {
                "every station is hidden, and none is excluded"
            } else {
                "no station is excluded"
            };
            self.notice(
                Level::Warning,
                format!(
                    "the country filter is on, but there is no cty.dat to tell the countries by: \
                     {does}"
                ),
            );
        }
    }

    /// The countries of `cty.dat`, by name, for the country filter's list.
    fn countries(&self) {
        let mut countries: Vec<Country> = self
            .cty
            .entities()
            .map(|e| Country {
                name: e.name.clone(),
                prefix: e.primary_prefix.clone(),
            })
            .collect();
        countries.sort_by_cached_key(|c| (c.name.to_lowercase(), c.prefix.clone()));
        self.events.send(EngineEvent::Countries(countries));
    }

    /// Whether the dial and the Tx frequency put a transmission in the WSPR part of 30 m:
    /// between 10 139 900 and 10 140 320 Hz on the air (`guiUpdate`, `onAirFreq`).
    fn wspr_band(&self) -> Option<u64> {
        let on_air = self.settings.dial_hz + u64::from(self.settings.tx_hz);
        (10_139_900 < on_air && on_air < 10_140_320).then_some(on_air)
    }

    /// WSJT-X's "WSPR Guard Band" (`guiUpdate`): nothing but WSPR is sent in the WSPR part of
    /// 30 m. "Enable Tx" goes off there and a transmission stops; Tune goes on, as WSJT-X leaves
    /// it. The operator is told once for a frequency (`m_onAirFreq0`).
    fn wspr_guard(&mut self) {
        let Some(on_air) = self.wspr_band() else {
            return;
        };
        let busy = self.qso.tx_enabled() || self.tx.is_some();
        if busy {
            self.stop();
            self.qso_status();
        }
        if (busy || self.tune.is_some()) && on_air != self.wspr_warned {
            self.wspr_warned = on_air;
            self.notice(
                Level::Warning,
                "WSPR Guard Band: please choose another Tx frequency. FT Station will not \
                 knowingly transmit another mode in the WSPR sub-band on 30m.",
            );
        }
    }

    /// WSJT-Z's mode switching turned auto-call into Auto CQ, or back: the settings follow, and
    /// the interfaces see it there.
    fn follow_automation(&mut self) {
        let automation = self.qso.settings().automation;
        if automation != self.settings.automation {
            self.settings.automation = automation;
            self.save();
            self.events
                .send(EngineEvent::Settings(self.settings.clone()));
        }
    }

    fn slot(&mut self, period: i64) {
        // A transmission already decided on for the period stands.
        if self.tx_periods.contains(&period) {
            return;
        }
        self.qso_event(Event::Slot {
            period: period as u64,
        });
    }

    fn operator(&mut self, command: Command) {
        let stop = matches!(command, Command::Stop);
        self.qso_event(Event::Operator(command));
        if !stop {
            self.late_start();
        }
    }

    /// After the operator's word, the period under way may still be the station's to transmit
    /// in, as in WSJT-X, where "Enable Tx" or a double-click early in the period starts the
    /// transmission at once.
    fn late_start(&mut self) {
        if !self.qso.tx_enabled() || self.tx.is_some() {
            return;
        }
        if matches!(self.source, Source::None | Source::Files { .. }) {
            return;
        }
        let now = self.now_ms();
        let t = self.timing;
        let period = t.period_at(now as i64);
        if now - (t.start_ms(period) as f64) < LATE_START * t.period_ms as f64 {
            self.slot(period);
        }
    }

    /// WSJT-X's "Now": the message goes in place of the transmission under way or decided on.
    fn now(&mut self, tx: Tx) {
        let under_way = self.tx.as_ref().map(|r| r.period as u64);
        self.operator(Command::Now { tx, under_way });
    }

    /// The operator wrote one of Tx1–Tx6. What is not a message goes as free text, cut as WSJT-X
    /// cuts it, and the operator is told.
    fn message(&mut self, tx: Tx, text: &str) {
        let written = text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_uppercase();
        let sent = on_air(&written);
        if sent != written {
            self.notice(
                Level::Warning,
                format!("free text is 13 characters of A–Z, 0–9, + - . / ?: \"{sent}\" goes out"),
            );
        }
        self.operator(Command::Message { tx, text: sent });
    }

    /// WSJT-Z's "Pounce": the station in DX Call called CQ or signed off in `period`, and is
    /// called as a double-click on that decode calls it.
    fn pounce(&mut self, period: i64) {
        let found = self
            .recent
            .iter()
            .rev()
            .take_while(|r| r.event.period == period)
            .find(|r| {
                r.heard
                    .as_ref()
                    .is_some_and(|h| self.qso.pounces_on(&h.message))
            })
            .map(|r| r.event.id);
        if let Some(id) = found {
            self.call(id);
        }
    }

    /// WSJT-X's "Tx" frequency from the operator: typed in, or with `now` picked on the waterfall
    /// (`setFreq4`), when the transmission of the period moves there at once, its waveform made
    /// anew (`m_restart`). Nothing while the frequency is not the operator's to change.
    fn tx_frequency(&mut self, hz: u32, now: bool) {
        if !self.qsy_allowed() {
            return;
        }
        self.change(|s| s.tx_hz = hz);
        if now && let Some(run) = &self.tx {
            let (period, text) = (run.period, run.text.clone());
            self.transmit(period, text);
        }
    }

    /// The operator's dial: a band picked or a frequency typed. As WSJT-X's `band_changed` for a
    /// band edited (`m_bandEdited`): when the Tx frequency on the air leaves the band at the new
    /// dial, "Halt Tx" is pressed, and the transceiver does not carry the transmission, or the
    /// QSO, to another band. WSJT-X asks whether it is still on the waterfall, whose width only an
    /// interface knows; here the band is the one the decoder searches.
    fn dial(&mut self, hz: u64) {
        let s = &self.settings;
        let on_air = s.dial_hz + u64::from(s.tx_hz);
        let band = hz + u64::from(s.decoding.low_hz)..hz + u64::from(s.decoding.high_hz);
        // PTT still on past a transmission goes off as well: the transceiver does not leave the
        // band with it.
        let going = self.going() || self.ptt_tail.is_some();
        if hz != s.dial_hz && !band.contains(&on_air) && going {
            self.command(EngineCommand::HaltTx);
        }
        self.change(|s| s.dial_hz = hz);
    }

    /// WSJT-X's "Double-click on call sets Tx enable": the operator's double-click that picked a
    /// station allows transmitting, as "Enable Tx" does (`MainWindow::processMessage`), unless
    /// Tune is on, which refuses "Enable Tx".
    fn quick_call(&mut self) {
        if self.settings.quick_call && self.tune.is_none() {
            self.operator(Command::EnableTx);
        }
    }

    /// A double-click on a decode, or a server's Reply to one. True if the station is picked.
    fn call(&mut self, id: u64) -> bool {
        let Some(r) = self.recent.iter().find(|r| r.event.id == id) else {
            return false;
        };
        let (Some(heard), period) = (r.heard.clone(), r.event.period) else {
            return false;
        };
        // A decode shown before its sender's country was excluded.
        if self.excludes(heard.message.from()) {
            self.refuse(heard.message.from());
            return false;
        }
        // A Hound picks nothing the other Hounds send (`MainWindow::doubleClickOnCall`: "ignore
        // stations calling in the wrong time slot").
        if self.settings.hound && period.rem_euclid(2) == 1 {
            return false;
        }
        // As WSJT-X does (`MainWindow::processMessage`): Rx goes to the station, and Tx with it,
        // unless "Hold Tx Freq" holds it or the station is calling us, which is answered where
        // we are. A Hound's Tx is held as WSJT-X holds it, and goes where the Fox wants it.
        let hold = self.settings.hold_tx || self.settings.hound || r.event.to_me;
        let freq = r.event.freq;
        self.change(|s| {
            s.rx_hz = freq;
            if !hold {
                s.tx_hz = freq;
            }
        });
        let from = heard.message.from().to_string();
        self.operator(Command::Call {
            heard: Box::new(heard),
            period: period as u64,
        });
        let partner = self.qso.partner();
        partner.is_some_and(|p| same_station(&p.call, &from))
    }

    fn apply(&mut self, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::Transmit { period, text } => self.transmit(period as i64, text),
                Action::Halt => self.halt(),
                Action::Log(contact) => self.log(contact),
                Action::Turn(automation) => self.turn(automation),
                Action::Ignore(call) => {
                    self.notice(
                        Level::Info,
                        format!(
                            "Auto ignore: {call} goes on the ignore list, the Tx watchdog ran out \
                             while auto-call called it"
                        ),
                    );
                    self.ignore(&call);
                }
            }
        }
    }

    /// WSJT-Z's mode switching gave the other mode its turn (`ZProcess`), and nothing of the
    /// turn has gone out yet: the settings follow. Under "Smart Mode Switching" Auto CQ holds
    /// the Tx frequency and auto-call lets it go; with "Find free freq after auto band/mode
    /// change" Auto CQ's turn starts on a free frequency, or where it was when none is free.
    fn turn(&mut self, automation: Automation) {
        let mut s = self.settings.clone();
        s.automation = automation;
        if s.mode_switch.smart {
            s.hold_tx = automation == Automation::AutoCq;
        }
        let mut chose = None;
        if automation == Automation::AutoCq && s.free_freq.after_switch && self.qsy_allowed() {
            let (by, to) = self.free_frequency(&s, ASKED_HOLD_DB);
            s.tx_hz = to.unwrap_or(s.tx_hz);
            chose = Some(self.free_choice(FreeCause::Turn, by, to));
        }
        // The automaton's own word: it is not told it again, which would start its turn afresh.
        self.settings.automation = automation;
        if s == self.settings {
            self.save();
            self.events
                .send(EngineEvent::Settings(self.settings.clone()));
        } else {
            self.apply_settings(s);
        }
        if let Some(choice) = chose {
            self.events.send(EngineEvent::FreeChoice(choice));
        }
    }

    /// What chose the Tx frequency, by what, and what it chose, for the status bar.
    fn free_choice(&self, cause: FreeCause, by: FreeBy, to: Option<u32>) -> FreeChoice {
        let s = &self.settings;
        FreeChoice {
            cause,
            by,
            from: s.tx_hz,
            to,
            range: slots::range(s.free_freq.wide),
        }
    }

    /// A free Tx frequency for these settings: the quietest place in the spectra of the
    /// half-minute the station transmits in, while it heard one of them in the last ten
    /// minutes, the current one kept while its place has no more than `hold_db` more power
    /// (`slots::quietest`); else WSJT-Z's, from the decodes of the last three periods.
    fn free_frequency(&self, s: &Settings, hold_db: f32) -> (FreeBy, Option<u32>) {
        let spectra = self.quiet_spectra();
        if !spectra.is_empty() {
            let hz = slots::quietest(
                &spectra,
                Spectrum::HZ_PER_BIN,
                s.tx_hz,
                s.mode,
                s.free_freq.wide,
                hold_db,
            );
            return (FreeBy::Waterfall, hz);
        }
        let busy: Vec<u32> = self
            .busy
            .iter()
            .flat_map(|(_, f)| f.iter().copied())
            .collect();
        (
            FreeBy::Decodes,
            slots::free(&busy, s.tx_hz, s.mode, s.free_freq.wide),
        )
    }

    /// Whether `call` heard this station on `band` in the half hour before `now_s`: PSK
    /// Reporter's reports and the answers on the air of the tab "Heard by".
    fn heard_us(&self, call: &str, band: &str, now_s: i64) -> bool {
        self.heard.iter().any(|h| {
            h.band == band && now_s - h.time_s < heard_by::KEEP_S && same_station(&h.call, call)
        })
    }

    /// The half-minute the station transmits in: 0 for the even periods ("Tx even/1st"), 1 for
    /// the odd.
    fn tx_half(&self) -> usize {
        usize::from(!self.qso.tx_first())
    }

    /// The spectra of the half-minute the station transmits in, heard in the last
    /// [`QUIET_STALE`] periods.
    fn quiet_spectra(&self) -> Vec<&[f32]> {
        let latest = self.spectrum_period.unwrap_or(i64::MIN);
        self.listened[self.tx_half()]
            .iter()
            .filter(|(p, _)| *p >= latest.saturating_sub(QUIET_STALE))
            .map(|(_, power)| power.as_slice())
            .collect()
    }

    /// A period heard to its end: its spectrum, for the quietest Tx frequency, unless the station
    /// transmitted in it or heard less than three quarters of it. The last two of each
    /// half-minute are kept. One of the half-minute the station transmits in may move the Tx
    /// frequency ([`State::keep_quiet`]).
    fn listened(&mut self, period: i64, power: Vec<f32>, spectra: u32) {
        let whole = Spectrum::spectra_in(self.timing.period_ms);
        if spectra < whole * 3 / 4 || self.tx_periods.contains(&period) {
            return;
        }
        let half = period.rem_euclid(2) as usize;
        let kept = &mut self.listened[half];
        kept.push_back((period, power));
        while kept.len() > 2 {
            kept.pop_front();
        }
        if half == self.tx_half() {
            self.keep_quiet();
        }
    }

    /// "Keep Tx on a quiet frequency": with Tx enabled and no QSO under way, the Tx frequency
    /// moves to the quietest place of its half-minute when its own has [`FOLLOW_HOLD_DB`] more
    /// power, and the status bar says so. Not with "Hold Tx Freq", nor as a Hound, nor from the
    /// decodes alone: only the spectra say where it is quiet. With Tx off the frequency stays, as
    /// FT8UA learnt from its testers (`TxFreq.java`: seven moves in nine minutes with nothing
    /// sent).
    fn keep_quiet(&mut self) {
        let s = &self.settings;
        if !s.free_freq.follow
            || s.hold_tx
            || s.hound
            || !self.qso.tx_enabled()
            || self.qso.partner().is_some()
            || !self.qsy_allowed()
        {
            return;
        }
        let spectra = self.quiet_spectra();
        let (from, mode, wide) = (s.tx_hz, s.mode, s.free_freq.wide);
        let to = slots::quietest(
            &spectra,
            Spectrum::HZ_PER_BIN,
            from,
            mode,
            wide,
            FOLLOW_HOLD_DB,
        );
        if let Some(hz) = to
            && hz != from
        {
            let choice = self.free_choice(FreeCause::Keep, FreeBy::Waterfall, to);
            self.tx_frequency(hz, false);
            self.events.send(EngineEvent::FreeChoice(choice));
        }
    }

    /// A decode of `period` heard at `hz`, for WSJT-Z's "Auto"; the periods before the last three
    /// are forgotten.
    fn heard_at(&mut self, period: i64, hz: u32) {
        match self.busy.iter_mut().find(|(p, _)| *p == period) {
            Some((_, f)) => f.push(hz),
            None => self.busy.push_back((period, vec![hz])),
        }
        let newest = self.busy.iter().map(|(p, _)| *p).max().unwrap_or(period);
        self.busy.retain(|(p, _)| *p > newest - 3);
    }

    /// WSJT-Z's ignore list takes a station, unless it is there already or it is this one.
    fn ignore(&mut self, call: &str) {
        if !same_station(call, &self.settings.call()) && self.ignored.add(call) {
            self.ignored_changed();
        }
    }

    /// WSJT-Z's "Clear": the ignore list is the permanent one again.
    fn clear_ignored(&mut self, now: f64) {
        self.ignored_since = now;
        if self.ignored != self.settings.ignore.permanent {
            self.ignored = self.settings.ignore.permanent.clone();
            self.ignored_changed();
        }
    }

    fn ignored_changed(&mut self) {
        let calls = self.ignored.calls().to_vec();
        self.events.send(EngineEvent::Ignored(calls));
        self.forget_listed();
    }

    /// A Hound's Tx frequency, as WSJT-X's `guiUpdate` sets it when a transmission starts: the
    /// calls go above 1000 Hz, where the Fox listens for them, at random unless the operator put
    /// Tx there; the first R-report goes where the Fox gave the report (`hound_reply`), the next
    /// ones 300 Hz off it, below 900 Hz.
    fn hound_tx(&mut self) {
        if !self.settings.hound {
            return;
        }
        let hz = match self.qso.next() {
            Tx::Tx1 => {
                self.fox = None;
                (self.settings.tx_hz < 999).then(random_hound_hz)
            }
            Tx::Tx3 => self.fox.as_mut().and_then(|f| {
                f.sent += 1;
                let off = if f.hz > 600 { f.hz - 300 } else { f.hz + 300 };
                (f.sent > 1).then_some(off)
            }),
            _ => None,
        };
        if let Some(hz) = hz {
            self.change(|s| s.tx_hz = hz);
        }
    }

    /// Where the Fox gave this Hound its report in these decodes, if it did.
    fn fox_report(&self, decodes: &[fts_decode::Decode]) -> Option<u32> {
        if !self.settings.hound {
            return None;
        }
        let fox = &self.qso.partner()?.call;
        let me = self.settings.call();
        decodes.iter().find_map(|d| {
            let message = Message::from_fields(d.fields.as_ref()?)?;
            let report = message.exchanges().into_iter().any(|(to, from, e)| {
                same_station(to, &me) && same_station(from, fox) && matches!(e, Exchange::Report(_))
            });
            report.then(|| d.freq_hz.round().max(0.0) as u32)
        })
    }

    /// WSJT-X's `hound_reply`: the R-report goes where the Fox gave the report.
    fn hound_reply(&mut self, hz: Option<u32>) {
        if let Some(hz) = hz {
            self.fox = Some(Fox { hz, sent: 0 });
            self.change(|s| s.tx_hz = hz);
        }
    }

    fn transmit(&mut self, period: i64, text: String) {
        // The automaton has no partner of an excluded country; a text of the operator's own can
        // still name one, and it does not go out. "Enable Tx" goes off, as at the WSPR guard
        // band.
        if let Some(to) = self.excluded_addressee(&text) {
            self.refuse(&to);
            self.stop();
            self.qso_status();
            return;
        }
        // WSJT-X sets a Hound's Tx frequency when a transmission starts, not when one under way
        // takes another message or frequency (`m_restart`).
        if self.tx.as_ref().is_none_or(|r| r.period != period) {
            self.hound_tx();
        }
        // A Hound's frequency is picked only now: nothing goes out in the WSPR guard band.
        if self.wspr_band().is_some() {
            self.wspr_guard();
            return;
        }
        let encoded = match encoded(self.settings.mode, &text) {
            Ok(e) => e,
            Err(e) => {
                self.notice(Level::Error, format!("{text}: {e}"));
                return;
            }
        };
        for call in encoded.hashed_calls() {
            self.decoder.send(Job::Learn(call.clone()));
        }
        let t = self.timing;
        let freq = self.settings.tx_hz;
        let start = t.start_ms(period) as f64;
        let audio_start = start + t.tx_delay_ms as f64;
        let end_ms = audio_start
            + encoded.synth_len(crate::rx::RATE) as f64 * 1000.0 / f64::from(crate::rx::RATE);
        if matches!(self.source, Source::Files { .. }) {
            // A recording has no clock to keep: the transmission is over as soon as it is made.
            self.tx_periods.push_back(period);
            for on in [true, false] {
                self.events.send(EngineEvent::Transmit(Transmission {
                    period,
                    time: hhmmss(self.timing.start_ms(period)),
                    text: text.clone(),
                    freq,
                    on,
                    simulated: true,
                    colours: self.settings.highlighting.transmitted(),
                }));
            }
            return;
        }
        // "Now" for the period's own transmission (WSJT-X's `m_restart`): the new message takes the
        // old one's place, at any moment of it, PTT held; the rest of it goes out where it falls
        // in the period, as WSJT-X's modulator carries on with the new tones.
        let replaced = self.tx.take_if(|r| r.period == period);
        if replaced.is_none() {
            if self.now_ms() > start + LATE_START * t.period_ms as f64 {
                self.notice(
                    Level::Warning,
                    format!("too late in the period to send {text}"),
                );
                return;
            }
            if self.tx.is_some() {
                self.halt();
            }
            self.tx_periods.push_back(period);
            while self.tx_periods.len() > 16 {
                self.tx_periods.pop_front();
            }
        }
        let id = self.next_tx_id;
        self.next_tx_id += 1;
        // The transmission that goes on with PTT held keeps its Tx dial, unless the transceiver
        // may be retuned then (WSJT-X's `setXIT`).
        let xit = match &replaced {
            Some(r) if r.on && !self.settings.tx_qsy_allowed => r.xit,
            _ => self.fresh_xit(),
        };
        let audio_hz = audio_hz(freq, xit);
        let mut simulated = true;
        #[cfg(feature = "audio")]
        if !self.simulating
            && let Some(out) = &self.output
        {
            let level = 10f32.powf(self.settings.audio.tx_level_db / 20.0);
            let samples =
                encoded.synthesize(&TxAudio::new(out.rate(), audio_hz as f32).amplitude(level));
            // The output keeps the computer's clock.
            out.play(id, samples, audio_start - self.clock_offset_ms);
            simulated = false;
        }
        #[cfg(not(feature = "audio"))]
        let _ = (TxAudio::new(12_000, 0.0), audio_start, audio_hz);
        let on = replaced.as_ref().is_some_and(|r| r.on);
        // The PTT a transmission keyed is released at the end of the one in its place.
        if replaced.as_ref().is_some_and(|r| !r.simulated) {
            simulated = false;
        }
        if on {
            // On the air already: the interfaces see the new message go out, as WSJT-X shows it,
            // and `ALL.TXT` has it, as WSJT-X writes a restarted message (`m_restart`).
            self.all_txt_tx(self.now_ms(), &text, freq);
            self.events.send(EngineEvent::Transmit(Transmission {
                period,
                time: hhmmss(t.start_ms(period)),
                text: text.clone(),
                freq,
                on: true,
                simulated,
                colours: self.settings.highlighting.transmitted(),
            }));
        }
        self.tx = Some(TxRun {
            id,
            period,
            text,
            freq,
            ptt_at: start,
            end_ms,
            on,
            simulated,
            xit,
        });
        if on {
            self.udp_status();
        }
        // The transceiver has the Tx dial before PTT.
        self.update_split();
        self.tick(self.now_ms());
    }

    /// The transmission is over: its audio has gone to the sound card. PTT stays on until 200 ms
    /// past the end of the time to transmit, as WSJT-X releases it (`stopTx` when `m_bTxTime`
    /// ends, `stopTx2` from `ptt0Timer`): the sound card and the transceiver still have the last
    /// of the audio to send.
    fn end_tx(&mut self) {
        let Some(run) = self.tx.take() else { return };
        if !run.simulated && self.rig.is_some() {
            // WSJT-X's time to transmit is the audio and a second (`tx_duration`), of which the
            // audio waits out `tx_delay_ms`.
            let over = run.end_ms + (1000 - self.timing.tx_delay_ms) as f64;
            self.ptt_tail = Some(PttTail {
                until: self.now_ms().max(over) + PTT_TAIL_MS,
                xit: run.xit,
            });
        }
        if run.on {
            self.events.send(EngineEvent::Transmit(Transmission {
                period: run.period,
                time: hhmmss(self.timing.start_ms(run.period)),
                text: run.text,
                freq: run.freq,
                on: false,
                simulated: run.simulated,
                colours: self.settings.highlighting.transmitted(),
            }));
        }
        self.update_split();
        self.udp_status();
    }

    /// Silence and PTT off, at once: the transmission ends, and Tune with it.
    fn halt(&mut self) {
        #[cfg(feature = "audio")]
        if let Some(out) = &self.output {
            out.silence();
        }
        if let Some(rig) = &self.rig {
            rig.ptt(false);
        }
        self.end_tx();
        self.end_tune();
        // PTT went off above: nothing is held past a halt.
        if self.ptt_tail.take().is_some() {
            self.update_split();
        }
    }

    /// "Tune", as WSJT-X's `on_tuneButton_clicked (true)`: the permission to transmit goes, and
    /// any transmission with it; "Monitor" goes on, so the sound card is open and recordings
    /// stop; PTT goes on, and the tone follows as a transmission's audio follows its PTT.
    fn tune(&mut self) {
        if self.tune.is_some() {
            return;
        }
        self.operator(Command::Stop);
        #[cfg(all(feature = "audio", not(test)))]
        #[expect(
            clippy::cfg_not_test,
            reason = "the engine's own tests would sound the machine's speakers"
        )]
        if !matches!(self.source, Source::Live { .. }) {
            self.start_live();
        }
        let now = self.now_ms();
        let mut simulated = true;
        #[cfg(feature = "audio")]
        if !self.simulating
            && let Some(out) = &self.output
        {
            let start = now + self.timing.tx_delay_ms as f64 - self.clock_offset_ms;
            out.repeat(self.tone(out.rate()), start);
            simulated = false;
        }
        self.tuned = true;
        let watchdog = self.settings.tune_watchdog;
        let until = (watchdog > 0).then(|| now + f64::from(watchdog) * 1000.0);
        let left_s = seconds_left(until, now);
        self.tune = Some(TuneRun {
            until,
            left_s,
            simulated,
            xit: self.xit(),
        });
        // The transceiver has the Tx dial before PTT.
        self.update_split();
        if !simulated && let Some(rig) = &self.rig {
            self.ptt_tail = None;
            rig.ptt(true);
        }
        self.events
            .send(EngineEvent::Tuning(Some(Tuning { left_s, simulated })));
        self.udp_status();
    }

    /// The Tx frequency or level changed while tuning: the tone follows at once, as WSJT-X's
    /// does.
    fn retune(&self) {
        #[cfg(feature = "audio")]
        if self.tune.as_ref().is_some_and(|r| !r.simulated)
            && let Some(out) = &self.output
        {
            out.repeat(self.tone(out.rate()), now_ms());
        }
    }

    /// A second of Tune's tone at `rate`: at the Tx frequency, less the XIT with split.
    #[cfg(feature = "audio")]
    fn tone(&self, rate: u32) -> Vec<f32> {
        let level = 10f32.powf(self.settings.audio.tx_level_db / 20.0);
        tone(rate, audio_hz(self.settings.tx_hz, self.xit()), level)
    }

    /// Tune ends: silence and PTT off, at once.
    fn end_tune(&mut self) {
        let Some(run) = self.tune.take() else { return };
        if !run.simulated {
            #[cfg(feature = "audio")]
            if let Some(out) = &self.output {
                out.silence();
            }
            if let Some(rig) = &self.rig {
                rig.ptt(false);
            }
        }
        self.events.send(EngineEvent::Tuning(None));
        self.update_split();
        self.udp_status();
    }

    fn qso_status(&mut self) {
        self.call3_for_partner();
        let q = &self.qso;
        let t = self.timing;
        let unsent = &self.site_unsent;
        let mine = self.settings.grid();
        let partner = |p: &qso::Partner| Partner {
            call: p.call.clone(),
            grid: p.grid,
            rst_sent: p.rst_sent.map(report_text),
            rst_rcvd: p.rst_rcvd.map(report_text),
            started_ms: p.started.map(|n| t.start_ms(n as i64)),
            acked: p.acked,
            rogered: p.rogered,
            logged: p.logged,
            site_waiting: p.logged && unsent.iter().any(|u| same_station(&u.call, &p.call)),
            bearing: mine.zip(p.grid).map(|(a, b)| Bearing::between(a, b)),
        };
        let status = QsoStatus {
            tx_enabled: q.tx_enabled(),
            tx_first: q.tx_first(),
            automation: q.settings().automation,
            next: q.next(),
            messages: q.messages(),
            partner: q.partner().map(partner),
            log: q.to_log().into_iter().map(partner).collect(),
            callers: q
                .callers()
                .into_iter()
                .map(|c| Caller {
                    roger: c.roger(),
                    flag: c.heard.marks.flag.clone(),
                    country: c.heard.marks.country.clone(),
                    snr: c.heard.snr,
                    held: c.heard.marks.held,
                    standing: c.standing,
                    repeats: c.repeats,
                    periods: c.waited,
                    tried: c.tried,
                    call: c.call,
                })
                .collect(),
            report: q.report(),
            pounce: q.pounce(),
            keep_tx5: q.keep_tx5(),
            tx1_skipped: q.tx1_skipped(),
            watchdog_minutes: q.watchdog_left().map(|n| watchdog_minutes(n, self.timing)),
            watchdog_tripped: q.watchdog_tripped(),
            mode_switch: q.mode_switch(),
            hound_minutes: q.hound_left().map(|n| watchdog_minutes(n, self.timing)),
        };
        // The station worked is looked up on QRZ.com as soon as it is the partner, as the fork
        // does for whatever lands in the DX Call box (`MainWindow::uahamLookupDxCall`).
        let partner = status.partner.as_ref().map(|p| p.call.as_str());
        let before = self.last_qso.as_ref().and_then(|q| q.partner.as_ref());
        if let Some(call) = partner
            && before.map(|p| p.call.as_str()) != Some(call)
            && !self.settings.qrz_user.is_empty()
            && call.len() >= 3
            && !call.starts_with('<')
        {
            self.qrz.lookup(call);
        }
        if self.last_qso.as_ref() != Some(&status) {
            self.events.send(EngineEvent::Qso(status.clone()));
            self.last_qso = Some(status);
            self.udp_status();
        }
    }

    /// Another partner: its locator from `CALL3.TXT`, as WSJT-X's `lookup` after a double-click,
    /// once for each partner.
    fn call3_for_partner(&mut self) {
        let call = self.qso.partner().map(|p| p.call.clone());
        if call == self.call3_looked {
            return;
        }
        self.call3_looked = call;
        self.fill_grid_from_call3();
    }

    /// WSJT-X's `lookup`: the locator `CALL3.TXT` has for the partner, into DX Grid when that is
    /// empty or names the same square; whether the callsign was there.
    fn fill_grid_from_call3(&mut self) -> bool {
        let Some(p) = self.qso.partner() else {
            return false;
        };
        let Some(grid) = call3::find(&self.call3, &p.call) else {
            return false;
        };
        let same_square = |g: Grid| g.square() == grid.square();
        if p.grid.is_none_or(same_square) && p.grid != Some(grid) {
            self.qso.set_partner_grid(grid);
        }
        true
    }

    /// "Lookup", as WSJT-X's button: the file read again, so one just copied in counts.
    fn lookup_call3(&mut self) {
        let Some(call) = self.qso.partner().map(|p| p.call.clone()) else {
            return;
        };
        match call3::read(&self.dir) {
            Ok(text) => self.call3 = text,
            Err(e) => {
                let path = self.dir.join(call3::FILE);
                self.notice(Level::Error, format!("{}: {e}", path.display()));
                return;
            }
        }
        if !self.fill_grid_from_call3() {
            let path = self.dir.join(call3::FILE);
            self.notice(Level::Info, format!("{call}: not in {}", path.display()));
        }
        self.qso_status();
    }

    /// "Add", as WSJT-X's button: the partner and DX Grid into `CALL3.TXT`, the file before kept
    /// as `CALL3.OLD`.
    fn add_to_call3(&mut self, replace: bool) {
        let Some(p) = self.qso.partner() else {
            return;
        };
        let Some(grid) = p.grid else {
            self.notice(Level::Warning, "Please enter a valid grid locator");
            return;
        };
        let call = p.call.clone();
        let text = match call3::read(&self.dir) {
            Ok(text) => text,
            Err(e) => {
                let path = self.dir.join(call3::FILE);
                self.notice(Level::Error, format!("{}: {e}", path.display()));
                return;
            }
        };
        match call3::add(&text, &call, &grid.to_string(), replace) {
            call3::Added::There(line) => self.events.send(EngineEvent::Call3Has(line)),
            call3::Added::Text(text) => match call3::write(&self.dir, &text) {
                Ok(()) => {
                    self.call3 = text;
                    let path = self.dir.join(call3::FILE);
                    self.notice(
                        Level::Info,
                        format!("{call} {grid}: added to {}", path.display()),
                    );
                }
                Err(e) => {
                    let path = self.dir.join(call3::FILE);
                    self.notice(Level::Error, format!("{}: {e}", path.display()));
                }
            },
        }
    }

    fn log(&mut self, c: Contact) {
        let s = &self.settings;
        let t = self.timing;
        let start_ms = t.start_ms(c.first as i64);
        let end_ms = t.start_ms(c.last as i64 + 1);
        let qso = Qso {
            call: c.call.clone(),
            grid: c.grid,
            mode: s.mode,
            rst_sent: c.rst_sent.clone(),
            rst_rcvd: c.rst_rcvd,
            start: UtcTime::from_unix(start_ms.div_euclid(1000)),
            end: UtcTime::from_unix(end_ms.div_euclid(1000)),
            freq_hz: s.dial_hz + u64::from(s.tx_hz),
            my_call: s.call(),
            my_grid: s.grid(),
            tx_power: String::new(),
            comment: String::new(),
            name: String::new(),
        };
        self.enter(&qso, start_ms, end_ms);
    }

    /// "Log QSO": the QSO the operator confirmed, as the automaton's own goes.
    fn log_by_hand(&mut self, e: &QsoEntry) {
        let call = e.call.trim().to_ascii_uppercase();
        if !is_callsign(&call) {
            let said = format!("Log QSO: \"{}\" is not a callsign", e.call.trim());
            self.notice(Level::Warning, said);
            return;
        }
        if self.excludes(&call) {
            self.refuse(&call);
            return;
        }
        // WSJT-X: "if (dateTimeQSOOff < m_dateTimeQSOOn) dateTimeQSOOff = m_dateTimeQSOOn".
        let end_ms = e.end_ms.max(e.start_ms);
        let s = &self.settings;
        let qso = Qso {
            call: call.clone(),
            grid: e.grid,
            mode: e.mode,
            rst_sent: e.rst_sent.trim().to_string(),
            rst_rcvd: e.rst_rcvd.trim().to_string(),
            start: UtcTime::from_unix(e.start_ms.div_euclid(1000)),
            end: UtcTime::from_unix(end_ms.div_euclid(1000)),
            freq_hz: e.freq_hz,
            my_call: s.call(),
            my_grid: s.grid(),
            tx_power: e.tx_power.trim().to_string(),
            comment: e.comment.trim().to_string(),
            name: e.name.trim().to_string(),
        };
        self.enter(&qso, e.start_ms, end_ms);
        // What the window keeps for next time.
        let kept = LogWindow {
            keep_tx_power: e.keep_tx_power,
            tx_power: if e.keep_tx_power {
                e.tx_power.trim().into()
            } else {
                String::new()
            },
            keep_comment: e.keep_comment,
            comment: if e.keep_comment {
                e.comment.trim().into()
            } else {
                String::new()
            },
        };
        self.change(|s| s.log_window = kept);
        self.qso_event(Event::Operator(Command::Logged(call)));
    }

    /// A QSO for the log, the programs on UDP, N1MM, the site and the interfaces.
    fn enter(&mut self, qso: &Qso, start_ms: i64, end_ms: i64) {
        let adif = qso.to_adif();
        // A QSO made with a recording was never made: it goes nowhere.
        if !self.simulating {
            self.record(qso, &adif, start_ms, end_ms);
        }
        self.events.send(EngineEvent::Logged(Logged {
            call: qso.call.clone(),
            grid: qso.grid,
            mode: qso.mode,
            band: qso.band().unwrap_or("").to_string(),
            freq_hz: qso.freq_hz,
            rst_sent: qso.rst_sent.clone(),
            rst_rcvd: qso.rst_rcvd.clone(),
            start_ms,
            end_ms,
            adif,
            simulated: self.simulating,
        }));
    }

    /// The log, the programs on UDP, N1MM and the site: `MainWindow::acceptQSO`.
    fn record(&mut self, qso: &Qso, adif: &str, start_ms: i64, end_ms: i64) {
        if let Err(e) = append_log(&self.log_path(), adif) {
            self.notice(Level::Error, format!("{}: {e}", self.log_path().display()));
        }
        self.worked.add_qso(qso, &self.cty);
        let record = adif.strip_suffix(" <eor>").unwrap_or(adif);
        if let Some(u) = &mut self.udp {
            u.client.qso_logged(&wsjtx_udp::QsoLogged {
                time_off_ms: end_ms,
                dx_call: qso.call.clone(),
                dx_grid: qso.grid.map(|g| g.to_string()).unwrap_or_default(),
                freq_hz: qso.freq_hz,
                mode: qso.mode.name().into(),
                report_sent: qso.rst_sent.clone(),
                report_rcvd: qso.rst_rcvd.clone(),
                time_on_ms: start_ms,
                my_call: qso.my_call.clone(),
                my_grid: qso.my_grid.map(|g| g.to_string()).unwrap_or_default(),
                tx_power: qso.tx_power.clone(),
                comments: qso.comment.clone(),
                name: qso.name.clone(),
                ..Default::default()
            });
            u.client.logged_adif(PROGRAM, record);
        }
        let n = &self.settings.n1mm;
        if n.enabled {
            let sent = UdpSocket::bind("0.0.0.0:0")
                .and_then(|s| s.send_to(adif.as_bytes(), (n.server.as_str(), n.port)));
            if let Err(e) = sent {
                self.notice(Level::Warning, format!("N1MM {}:{}: {e}", n.server, n.port));
            }
        }
        if self.settings.site.enabled {
            let now = site::now_iso();
            let sent = self
                .site
                .as_ref()
                .is_some_and(|site| site.publish_qso(&site::qso_payload(record, &now), &now) > 0);
            if sent {
                self.site_status.sent += 1;
            } else {
                // No page is connected: the QSO waits for the first that is, over a restart too.
                // The operator may open the site only after the QSOs (the owner, 2026-12-18);
                // WSJT-X's fork sends it to no page and forgets it.
                self.site_unsent.push(Unsent {
                    call: qso.call.clone(),
                    adif: record.to_string(),
                });
                self.save_site_unsent();
            }
            self.site_status.unsent = self.site_unsent.len();
            self.events
                .send(EngineEvent::Site(self.site_status.clone()));
        }
    }

    // ---- the network and the transceiver ----

    /// The transceiver of the settings, or of WSJT-X's "Test CAT", started afresh: the old one
    /// has its PTT released and is gone first.
    fn start_rig(&mut self) {
        self.rig = None;
        self.rig_number += 1;
        self.rig_status = RigStatus::default();
        self.events.send(EngineEvent::Rig(RigStatus::default()));
        self.split_sent = None;
        let settings = self
            .rig_test
            .clone()
            .unwrap_or_else(|| self.settings.rig.clone());
        let hamlib = if settings.kind == RigKind::Hamlib
            || matches!(settings.ptt, PttMethod::Dtr | PttMethod::Rts)
        {
            self.hamlib(&settings.hamlib)
        } else {
            Err(String::new())
        };
        let tx = self.inputs.clone();
        let number = self.rig_number;
        // The transceiver's frequency becomes the dial's, not the other way round: it may have
        // been tuned while the program was off.
        self.rig = RigThread::start(&settings, hamlib, move |s, done| {
            let _ = tx.send(Input::Rig(number, s, done));
        });
        self.update_split();
    }

    /// The library "Hamlib library" names: `path`, or while it is empty the update in use since
    /// the program started, if there is one.
    fn hamlib_path(&self, path: &str) -> String {
        match &self.hamlib_update {
            Some(update) if path.trim().is_empty() => {
                let dir = self.dir.join(hamlib_update::FOLDER);
                hamlib_update::library(&dir, update).display().to_string()
            }
            _ => path.to_string(),
        }
    }

    /// The Hamlib library "Hamlib library" names as `path` ([`State::hamlib_path`]), loaded
    /// once; one that could not be is tried again the next time.
    fn hamlib(&mut self, path: &str) -> Result<Arc<Hamlib>, String> {
        let path = self.hamlib_path(path);
        if let Some((loaded, h)) = &self.hamlib
            && *loaded == path
        {
            return Ok(h.clone());
        }
        let h = Hamlib::load(&path)?;
        self.hamlib = Some((path, h.clone()));
        Ok(h)
    }

    /// What WSJT-X's "Radio" settings list: Hamlib's transceivers, OmniRig's rigs on Windows and
    /// the serial ports.
    fn list_rigs(&mut self) {
        let mut rigs = Rigs {
            serial_ports: hamlib::serial_ports(),
            omnirig: cfg!(windows),
            update: hamlib_update::OFFERED.then(|| self.hamlib_update_state()),
            ..Rigs::default()
        };
        let path = self.settings.rig.hamlib.clone();
        match self.hamlib(&path) {
            Ok(h) => {
                rigs.hamlib = h.version().to_string();
                rigs.library = h.path().display().to_string();
                rigs.models = h.models();
            }
            Err(e) => {
                rigs.hamlib_error = Some(e);
                rigs.library = match self.hamlib_path(&path).trim() {
                    "" => hamlib::default_library(),
                    given => given.to_string(),
                };
            }
        }
        self.events.send(EngineEvent::Rigs(rigs));
    }

    /// "Update Hamlib" as it stands.
    fn hamlib_update_state(&self) -> HamlibUpdate {
        let installed = hamlib_update::installed(&self.dir.join(hamlib_update::FOLDER));
        HamlibUpdate {
            version: hamlib_update::HAMLIB.version.into(),
            restart: installed != self.hamlib_update,
            backed_up: installed.map(|i| i.replaced),
            downloading: self.hamlib_downloading,
            error: self.hamlib_update_error.clone(),
        }
    }

    /// "Update Hamlib". The download goes on in a thread of its own, and how it went
    /// comes back as [`Input::HamlibUpdated`].
    fn update_hamlib(&mut self) {
        if !hamlib_update::OFFERED {
            self.notice(Level::Warning, hamlib_update::NOT_OFFERED);
            return;
        }
        let dir = self.dir.join(hamlib_update::FOLDER);
        // One at a time, and not over an update in use: "Backed up:" would name it.
        if self.hamlib_downloading || hamlib_update::installed(&dir).is_some() {
            return;
        }
        // What "Backed up:" names: the library in use now, or the one an update in use since the
        // start, reverted since, replaced.
        let path = self.settings.rig.hamlib.clone();
        let replaced = match &self.hamlib_update {
            Some(update) if path.trim().is_empty() => update.replaced.clone(),
            _ => self
                .hamlib(&path)
                .map(|h| h.version().to_string())
                .unwrap_or_default(),
        };
        let tx = self.inputs.clone();
        let thread = std::thread::Builder::new()
            .name("hamlib-update".into())
            .spawn(move || {
                let release = &hamlib_update::HAMLIB;
                let done =
                    hamlib_update::install(&dir, release, &replaced, hamlib_update::download);
                let _ = tx.send(Input::HamlibUpdated(done));
            });
        match thread {
            Ok(_) => {
                self.hamlib_downloading = true;
                self.hamlib_update_error = None;
            }
            Err(e) => self.hamlib_update_error = Some(e.to_string()),
        }
        self.list_rigs();
    }

    /// "Revert Update": the library the update replaced, from the next start.
    fn revert_hamlib_update(&mut self) {
        if !hamlib_update::OFFERED {
            self.notice(Level::Warning, hamlib_update::NOT_OFFERED);
            return;
        }
        // Not under a download, which would put its update in use after it.
        if self.hamlib_downloading {
            return;
        }
        match hamlib_update::revert(&self.dir.join(hamlib_update::FOLDER)) {
            Ok(true) => self.hamlib_update_error = None,
            Ok(false) => {
                let text = "No Hamlib update is in use: there is nothing to revert.";
                self.notice(Level::Warning, text);
            }
            Err(e) => self.hamlib_update_error = Some(e),
        }
        self.list_rigs();
    }

    /// The transceiver's state, told after `done` of the requests sent to it were carried out.
    fn rig_changed(&mut self, status: RigStatus, done: u64) {
        let dial = status.dial_hz;
        // The dial follows a transceiver that has carried out all it was asked, as WSJT-X passes
        // the transceiver's state on only then (`Configuration::impl::handle_transceiver_update`):
        // before, it may still be where it was asked to leave. Not one that is gone either: its
        // dial is the last it had.
        let follow = status.connected && self.rig.as_ref().is_some_and(|r| r.sent() == done);
        // WSJT-X halts the transmission when CAT fails (`handle_transceiver_failure`): a
        // transceiver that did not take the Tx dial for split would transmit off the frequency.
        let failed = status.error.is_some() && status.error != self.rig_status.error;
        // WSJT-X's "Halt Tx when SWR > 2.5" (`MainWindow::handle_transceiver_update`), as the SWR
        // goes over it: PTT goes off, Test PTT's too.
        let swr = |s: &RigStatus| {
            let swr = s.meters.iter().find(|m| m.kind == MeterKind::Swr);
            swr.and_then(|m| m.value).filter(|v| *v > SWR_LIMIT)
        };
        let halt_swr = self
            .rig_test
            .as_ref()
            .unwrap_or(&self.settings.rig)
            .halt_swr;
        let high = swr(&status).filter(|_| halt_swr && swr(&self.rig_status).is_none());
        self.rig_status = status.clone();
        if failed && self.keyed() {
            self.operator(Command::Stop);
            self.halt();
            let error = status.error.as_deref().unwrap_or_default();
            self.notice(Level::Error, format!("{error}: transmission stopped"));
        } else if let Some(swr) = high {
            self.operator(Command::Stop);
            self.halt();
            let text =
                format!("SWR {swr:.1} > {SWR_LIMIT}: transmission stopped, check the antenna");
            self.notice(Level::Error, text);
        }
        self.events.send(EngineEvent::Rig(status));
        // Turned on the transceiver: the dial follows it.
        if follow && dial != 0 && dial != self.settings.dial_hz {
            self.change(|s| s.dial_hz = dial);
        }
    }

    /// Split is on: the settings ask for it, and there is CAT to do it with
    /// (`Configuration::split_mode`).
    fn split(&self) -> bool {
        self.settings.rig.kind != RigKind::None && self.settings.rig.split != Split::None
    }

    /// The XIT a transmission starting now would have.
    fn fresh_xit(&self) -> i64 {
        if self.split() {
            xit_of(self.settings.tx_hz)
        } else {
            0
        }
    }

    /// The XIT now: a transmission's or Tune's holds while PTT is on, and a Tx frequency moved
    /// meanwhile moves only the audio, as in WSJT-X (`on_TxFreqSpinBox_valueChanged`).
    fn xit(&self) -> i64 {
        match (&self.tx, &self.tune, &self.ptt_tail) {
            (Some(r), ..) => r.xit,
            (_, Some(r), _) => r.xit,
            (.., Some(tail)) => tail.xit,
            _ => self.fresh_xit(),
        }
    }

    /// A transmission or Tune goes to the transceiver, or PTT is still on past one.
    fn keyed(&self) -> bool {
        self.tx.as_ref().is_some_and(|r| !r.simulated)
            || self.tune.as_ref().is_some_and(|r| !r.simulated)
            || self.ptt_tail.is_some()
    }

    /// A transmission or Tune is on the air through the transceiver.
    fn on_air(&self) -> bool {
        self.tx.as_ref().is_some_and(|r| r.on && !r.simulated)
            || self.tune.as_ref().is_some_and(|r| !r.simulated)
    }

    /// PTT is on: for a transmission or Tune on the air, or still on past one.
    fn ptt_on(&self) -> bool {
        self.on_air() || self.ptt_tail.is_some()
    }

    /// WSJT-X's `QSY_allowed` (`MainWindow::transmitDisplay`): the Tx frequency is the operator's
    /// to change. Not while a transmission or Tune is on the air with split, unless the settings
    /// allow frequency changes then: the transceiver would have to hear of a new Tx dial.
    fn qsy_allowed(&self) -> bool {
        !self.on_air() || self.settings.tx_qsy_allowed || !self.split()
    }

    /// The transceiver hears of the Tx dial with split: the dial plus the XIT, while the sound
    /// card listens or a transmission is keyed, as WSJT-X sets it (`setXIT`); none otherwise, as
    /// WSJT-X takes the transceiver out of split when "Monitor" goes off (`sync_transceiver`).
    fn update_split(&mut self) {
        #[cfg(feature = "audio")]
        let listening = matches!(self.source, Source::Live { .. });
        #[cfg(not(feature = "audio"))]
        let listening = false;
        let on = self.split() && (listening || self.keyed());
        let tx = on.then(|| self.settings.dial_hz.saturating_add_signed(self.xit()));
        // The Tx dial waits with the dial for PTT to go off.
        if tx != self.split_sent && !self.dial_held {
            self.split_sent = tx;
            if let Some(rig) = &self.rig {
                rig.split(tx);
            }
        }
    }

    /// WSJT-X's warning, once, to a Hound with CAT and no split (`on_actionFT8_triggered`).
    fn warn_split(&mut self) {
        let r = &self.settings.rig;
        if self.settings.hound && r.kind != RigKind::None && r.split == Split::None {
            if !self.warned_split {
                self.notice(
                    Level::Warning,
                    "Operation in FT8 DXpedition mode normally requires Split rig control (either \
                     Rig or Fake It on the Settings | Radio tab)",
                );
            }
            self.warned_split = true;
        }
    }

    fn start_udp(&mut self) {
        self.udp = None;
        let u = &self.settings.udp;
        if !u.enabled {
            return;
        }
        let client = match wsjtx_udp::Client::new(&u.server, u.port, &u.id) {
            Ok(c) => c,
            Err(e) => {
                self.notice(Level::Warning, format!("UDP {}:{}: {e}", u.server, u.port));
                return;
            }
        };
        let stop = Arc::new(AtomicBool::new(false));
        if let Ok(socket) = client.receiver() {
            let _ = socket.set_read_timeout(Some(Duration::from_millis(500)));
            let (s, tx) = (stop.clone(), self.inputs.clone());
            let _ = std::thread::Builder::new()
                .name("udp".into())
                .spawn(move || {
                    let mut buf = [0u8; 4096];
                    while !s.load(Ordering::SeqCst) {
                        if let Ok(n) = socket.recv(&mut buf)
                            && let Some(m) = wsjtx_udp::parse(&buf[..n])
                            && tx.send(Input::Udp(m)).is_err()
                        {
                            break;
                        }
                    }
                });
        }
        self.udp = Some(Udp { client, stop });
        self.next_heartbeat = 0.0;
        self.tick(self.now_ms());
        self.udp_status();
    }

    fn udp_request(&mut self, m: wsjtx_udp::Incoming) {
        use wsjtx_udp::Incoming;
        let accept = self.settings.udp.accept_requests;
        match m {
            Incoming::Heartbeat { max_schema } => {
                if let Some(u) = &mut self.udp {
                    u.client.server_schema(max_schema);
                }
            }
            Incoming::Replay => {
                if let Some(u) = &mut self.udp {
                    for r in &self.recent {
                        u.client.decode(&wsjtx_udp::Decode {
                            new: false,
                            ..r.udp.clone()
                        });
                    }
                }
            }
            Incoming::Clear { window } => {
                if window != 1 {
                    self.recent.clear();
                }
                self.events.send(EngineEvent::Cleared(window));
            }
            Incoming::Highlight {
                call,
                background,
                foreground,
                last_only,
            } => {
                // "Last period only": the period of the last decode, or the one before this one
                // when none has come.
                let period = last_only.then(|| {
                    self.recent.back().map_or_else(
                        || self.timing.period_at(self.now_ms() as i64) - 1,
                        |r| r.event.period,
                    )
                });
                self.events.send(EngineEvent::Highlight(Highlight {
                    call,
                    background,
                    foreground,
                    period,
                }));
            }
            // Only a CQ, as a double-click on it: it never allows transmitting.
            Incoming::Reply {
                time_ms,
                df,
                message,
                ..
            } if accept => {
                let found = self.recent.iter().rev().find(|r| {
                    r.event.cq
                        && r.udp.message == message
                        && r.udp.time_ms == time_ms
                        && r.udp.df == df
                });
                if let Some(id) = found.map(|r| r.event.id) {
                    self.call(id);
                }
            }
            Incoming::HaltTx { .. } if accept => {
                self.operator(Command::Stop);
                self.halt();
            }
            // WSJT-X (`MessageClient::free_text`): a text for Tx5, and with `send` Tx5's "Now"; an
            // empty text without `send` gives the standard message back. Like the operator's
            // word, it restarts the Tx watchdog; it allows nothing.
            Incoming::FreeText { text, send } if accept => {
                if !text.is_empty() || !send {
                    self.message(Tx::Tx5, &text);
                }
                if send {
                    self.now(Tx::Tx5);
                }
            }
            // WSJT-X's `remote_configure`: as if the operator had typed it, so a DX Call meets
            // the same refusal (rule 13). A mode this program does not have is ignored, and a
            // frequency held to the Rx box's 0-5000 Hz, as `QSpinBox::setValue` holds it. It
            // allows nothing.
            Incoming::Configure {
                mode,
                rx_df,
                dx_call,
                dx_grid,
                generate_messages,
            } if accept => {
                let mode = match mode.to_ascii_uppercase().as_str() {
                    "FT8" => Some(Mode::Ft8),
                    "FT4" => Some(Mode::Ft4),
                    _ => None,
                };
                if let Some(mode) = mode.filter(|&m| m != self.settings.mode) {
                    self.command(EngineCommand::Mode(mode));
                }
                if let Some(hz) = rx_df {
                    self.command(EngineCommand::RxFrequency(hz.min(5000)));
                }
                if !dx_call.is_empty() {
                    self.command(EngineCommand::DxCall(dx_call));
                }
                if let Some(grid) = Grid::parse(&dx_grid) {
                    self.command(EngineCommand::DxGrid(Some(grid)));
                }
                if generate_messages {
                    self.command(EngineCommand::GenerateMessages);
                }
            }
            _ => {}
        }
    }

    fn udp_status(&mut self) {
        let busy = self.busy();
        let Some(u) = &mut self.udp else { return };
        let s = &self.settings;
        let q = &self.qso;
        let partner = q.partner();
        let status = wsjtx_udp::Status {
            dial_hz: s.dial_hz,
            mode: s.mode.name().into(),
            dx_call: partner.map(|p| p.call.clone()).unwrap_or_default(),
            // WSJT-X's `m_rpt`, the "Report" box.
            report: q.report().to_string(),
            tx_mode: s.mode.name().into(),
            tx_enabled: q.tx_enabled(),
            transmitting: self.tx.as_ref().is_some_and(|r| r.on) || self.tune.is_some(),
            decoding: busy,
            rx_df: s.rx_hz,
            tx_df: s.tx_hz,
            de_call: s.call(),
            de_grid: s.grid().map(|g| g.to_string()).unwrap_or_default(),
            dx_grid: partner
                .and_then(|p| p.grid)
                .map(|g| g.to_string())
                .unwrap_or_default(),
            tx_watchdog: q.watchdog_tripped(),
            sub_mode: String::new(),
            fast_mode: false,
            // WSJT-X's `SpecialOperatingActivity`: 7 is HOUND.
            special_op: if self.settings.hound { 7 } else { 0 },
            freq_tolerance: u32::MAX,
            tr_period: u32::MAX,
            config_name: "Default".into(),
            // WSJT-X's `m_currentMessage`, "TUNE" while tuning.
            tx_message: match &self.tune {
                Some(_) => "TUNE".into(),
                None => q.messages()[q.next() as usize].clone(),
            },
        };
        u.client.status(&status);
    }

    /// The QSOs logged while no page of the site was connected go to the page that now is, in
    /// the order they were logged.
    fn send_unsent(&mut self) {
        let Some(site) = &self.site else {
            return;
        };
        if self.site_unsent.is_empty() {
            return;
        }
        let now = site::now_iso();
        let before = self.site_unsent.len();
        // One no page took, the page gone meanwhile, waits on with those after it.
        let mut gone = false;
        self.site_unsent.retain(|u| {
            gone = gone || site.publish_qso(&site::qso_payload(&u.adif, &now), &now) == 0;
            gone
        });
        let sent = before - self.site_unsent.len();
        self.site_status.sent += sent as u64;
        self.site_status.unsent = self.site_unsent.len();
        self.save_site_unsent();
        if sent > 0 {
            let said =
                format!("UaHam: {sent} QSO logged while no page was connected sent to the site");
            self.notice(Level::Info, said);
        }
    }

    /// [`SITE_UNSENT`] as the queue is: with none waiting, no file.
    fn save_site_unsent(&self) {
        let path = self.dir.join(SITE_UNSENT);
        let saved = if self.site_unsent.is_empty() {
            match fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        } else {
            serde_json::to_string_pretty(&self.site_unsent)
                .map_err(io::Error::other)
                .and_then(|text| fs::write(&path, text))
        };
        if let Err(e) = saved {
            self.notice(Level::Error, format!("{}: {e}", path.display()));
        }
    }

    /// The program's time, ms since 1970 UTC: the computer's clock, or the time servers' when
    /// they keep it (`Settings::clock`). Everything the engine times goes by it: the periods, the
    /// moment of decoding and of transmitting, the log, `ALL.TXT`.
    fn now_ms(&self) -> f64 {
        now_ms() + self.clock_offset_ms
    }

    fn now_s(&self) -> u64 {
        (self.now_ms() / 1000.0).max(0.0) as u64
    }

    /// Start keeping time by the time servers, or stop: a new thread asks them, the old one ends
    /// after its question and what it finds then is not taken. The time taken before stays in
    /// use until the new thread has one.
    fn start_clock(&mut self) {
        self.clock = None;
        self.clock_id += 1;
        self.clock_pending = None;
        let c = self.settings.clock.clone();
        if !c.sync {
            self.set_clock_offset(0.0);
            self.clock_status = ClockStatus::default();
        } else {
            let (again, asked) = mpsc::channel();
            let inputs = self.inputs.clone();
            let id = self.clock_id;
            let _ = std::thread::Builder::new()
                .name("clock".into())
                .spawn(move || clock_thread(id, c.servers, inputs, asked));
            self.clock = Some(again);
            self.clock_status.sync = true;
            self.clock_status.error = None;
        }
        self.events
            .send(EngineEvent::Clock(self.clock_status.clone()));
    }

    fn clock_found(&mut self, found: Result<sntp::Measured, String>) {
        match found {
            // A transmission under way, or one waiting for its moment, was timed by the clock as
            // it was: it is not moved under it.
            Ok(m) if self.tx.is_some() || self.tune.is_some() => self.clock_pending = Some(m),
            Ok(m) => self.take_time(m),
            Err(e) => {
                if self.clock_status.error.is_none() {
                    self.notice(
                        Level::Warning,
                        format!("clock: no time server answered: {e}"),
                    );
                }
                self.clock_status.error = Some(e);
                self.events
                    .send(EngineEvent::Clock(self.clock_status.clone()));
            }
        }
    }

    fn take_time(&mut self, m: sntp::Measured) {
        self.set_clock_offset(m.sample.offset_ms);
        self.clock_status = ClockStatus {
            sync: true,
            offset_ms: m.sample.offset_ms,
            server: Some(m.server),
            error: None,
        };
        self.events
            .send(EngineEvent::Clock(self.clock_status.clone()));
    }

    /// A new offset of the program's clock. A step the period being heard cannot take (more than
    /// [`crate::rx::Assembler`] puts up with) starts it afresh, rather than tell of audio lost.
    fn set_clock_offset(&mut self, offset_ms: f64) {
        if (offset_ms - self.clock_offset_ms).abs() >= 100.0 {
            self.assembler = Assembler::new(self.timing);
        }
        self.clock_offset_ms = offset_ms;
    }

    /// Each tick: a time that waited for a transmission to end is taken, and when the
    /// computer's clock has jumped against a steady one the servers are asked again.
    fn watch_clock(&mut self) {
        if self.tx.is_none()
            && self.tune.is_none()
            && let Some(m) = self.clock_pending.take()
        {
            self.take_time(m);
        }
        let seen = (now_ms(), Instant::now());
        let (was, at) = self.clock_seen;
        let jump = (seen.0 - was) - seen.1.duration_since(at).as_secs_f64() * 1000.0;
        self.clock_seen = seen;
        if jump.abs() > CLOCK_JUMP_MS
            && let Some(again) = &self.clock
        {
            let _ = again.send(());
        }
    }

    fn start_site(&mut self) {
        self.site = None;
        self.site_status = SiteStatus {
            enabled: self.settings.site.enabled,
            unsent: self.site_unsent.len(),
            ..SiteStatus::default()
        };
        if self.settings.site.enabled {
            let tx = self.inputs.clone();
            match SiteServer::start(self.settings.site.port, move |n| {
                let _ = tx.send(Input::Site(n));
            }) {
                Ok(server) => {
                    self.site_status.port = Some(server.port());
                    self.site = Some(server);
                }
                Err(e) => self.site_status.error = Some(e.to_string()),
            }
        }
        self.events
            .send(EngineEvent::Site(self.site_status.clone()));
    }
}

/// How often the time servers are asked while they answer, and while none does.
const CLOCK_EVERY: Duration = Duration::from_mins(15);
const CLOCK_RETRY: Duration = Duration::from_secs(60);
/// A jump of the computer's clock against a steady one past this, ms, is the clock set, or the
/// computer back from sleep: no clock drifts so fast.
const CLOCK_JUMP_MS: f64 = 500.0;

/// Ask the time servers until `again` is dropped: every [`CLOCK_EVERY`], after [`CLOCK_RETRY`]
/// when none answered, and when asked to.
#[expect(
    clippy::needless_pass_by_value,
    reason = "a thread's body: what it is given is its own, and goes when it ends"
)]
fn clock_thread(
    id: u64,
    servers: Vec<String>,
    inputs: mpsc::Sender<Input>,
    again: mpsc::Receiver<()>,
) {
    loop {
        let found = sntp::measure(&servers);
        let wait = if found.is_ok() {
            CLOCK_EVERY
        } else {
            CLOCK_RETRY
        };
        if inputs.send(Input::Clock(id, found)).is_err() {
            return;
        }
        match again.recv_timeout(wait) {
            Ok(()) => while again.try_recv().is_ok() {},
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "a thread's body: what it is given is its own, and goes when it ends"
)]
fn psk_thread(receiver: pskreporter::Receiver, rx: mpsc::Receiver<PskMessage>) {
    let mut reporter = pskreporter::Reporter::new(now_s());
    let mut socket: Option<UdpSocket> = None;
    loop {
        let wait = reporter.next_due().saturating_sub(now_s()).max(1);
        match rx.recv_timeout(Duration::from_secs(wait)) {
            Ok(PskMessage::Spot(s)) => {
                reporter.add(s, now_s());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
        let packets = reporter.poll(&receiver, now_s());
        if packets.is_empty() {
            continue;
        }
        if socket.is_none() {
            socket = UdpSocket::bind("0.0.0.0:0")
                .and_then(|s| {
                    s.connect((pskreporter::HOST, pskreporter::PORT))?;
                    Ok(s)
                })
                .ok();
        }
        if let Some(s) = &socket {
            for p in packets {
                let _ = s.send(&p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::FreeFreq;
    use crate::tests::temp_dir;
    use fts_core::qso::ModeSwitch;

    /// A sound card that stops, or gives nothing but zeros, is told of once, five seconds on; and
    /// sound that comes again is told of too.
    #[test]
    fn a_sound_card_that_gives_nothing_is_told_of() {
        let (noise, zeros) = ([3i16, -7, 12, 0], [0i16; 4]);
        let mut sound = SoundWatch::new(1000.0);
        assert!(!sound.came(1500.0, &noise));
        assert!(!sound.quiet(6400.0));
        // Silence from 1.5 s, the card still sending: zeros are no sound.
        assert!(!sound.came(3000.0, &zeros));
        assert!(sound.quiet(6500.0));
        assert!(!sound.quiet(9000.0), "told once");
        assert!(!sound.came(9500.0, &zeros));
        assert!(sound.came(10_000.0, &noise), "sound again");
        assert!(!sound.came(10_100.0, &noise));
        assert!(!sound.quiet(14_900.0));
        // Nothing comes at all.
        assert!(sound.quiet(15_100.0));
    }

    /// "Update Hamlib". While "Hamlib library" is empty, the update in use since the
    /// start is the library; "Backed up:" names what it replaced, and a change of the update in use
    /// since the start asks for a restart. Where the update is not offered, the commands change
    /// nothing and say so.
    #[test]
    fn the_hamlib_update_in_use_is_the_library() {
        let dir = temp_dir("engine-hamlib-update");
        let (tx, _rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        let events = Events {
            tx: ev_tx,
            spectrum: Arc::default(),
        };
        let mut state = State::new(dir.clone(), tx, events, Vec::new());
        let folder = dir.join(hamlib_update::FOLDER);
        let update = hamlib_update::Installed {
            version: "4.7.2".into(),
            replaced: "Hamlib 4.6.5 2025-09-05".into(),
        };
        let offered = HamlibUpdate {
            version: hamlib_update::HAMLIB.version.into(),
            ..HamlibUpdate::default()
        };
        assert_eq!(state.hamlib_path(""), "");
        assert_eq!(state.hamlib_update_state(), offered);

        fs::create_dir_all(&folder).unwrap();
        hamlib_update::put_in_use(&folder, &update).unwrap();
        let installed = HamlibUpdate {
            backed_up: Some("Hamlib 4.6.5 2025-09-05".into()),
            restart: true,
            ..offered
        };
        assert_eq!(
            state.hamlib_update_state(),
            installed,
            "from the next start"
        );

        state.hamlib_update = Some(update);
        let library = folder.join("4.7.2").join(hamlib_update::LIBRARY);
        assert_eq!(state.hamlib_path(" "), library.display().to_string());
        let own = "D:\\Radio\\libhamlib-4.dll";
        assert_eq!(state.hamlib_path(own), own, "the operator's library first");
        let in_use = HamlibUpdate {
            restart: false,
            ..installed
        };
        assert_eq!(state.hamlib_update_state(), in_use);

        if !hamlib_update::OFFERED {
            let _ = ev_rx.try_iter().count();
            state.command(EngineCommand::UpdateHamlib);
            state.command(EngineCommand::RevertHamlibUpdate);
            let told: Vec<_> = ev_rx
                .try_iter()
                .filter_map(|e| match e {
                    EngineEvent::Notice(n) => Some(n.text),
                    _ => None,
                })
                .collect();
            assert_eq!(told, [hamlib_update::NOT_OFFERED; 2]);
            assert_eq!(hamlib_update::installed(&folder), state.hamlib_update);
            assert!(!state.hamlib_downloading);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_tune_tone_repeats_without_a_seam() {
        let t = tone(48_000, 1234, 0.5);
        assert_eq!(t.len(), 48_000);
        let peak = t.iter().fold(0f32, |m, x| m.max(x.abs()));
        assert!((peak - 0.5).abs() < 1e-3, "{peak}");
        // From the end of the second to its start is a step like any other.
        let (step, seam) = (t[1] - t[0], t[0] - t[47_999]);
        assert!((seam - step).abs() < 1e-6, "{seam} {step}");
    }

    /// Tune, as WSJT-X's: the permission to transmit goes and is refused while it lasts, and it
    /// ends with Tune again, "Halt Tx" or its watchdog, whose seconds are told as they change.
    #[test]
    fn tune_lasts_until_stopped_or_its_watchdog_runs_out() {
        let dir = temp_dir("engine-tune");
        let s = Settings {
            my_call: "UR3PKI".into(),
            my_grid: "KN29".into(),
            ..Settings::default()
        };
        settings::save(&dir, &s, "").unwrap();
        let (tx, _rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        let events = Events {
            tx: ev_tx,
            spectrum: Arc::default(),
        };
        let mut state = State::new(dir.clone(), tx, events, Vec::new());
        let tuning = |rx: &mpsc::Receiver<EngineEvent>| {
            let told = rx.try_iter().filter_map(|e| match e {
                EngineEvent::Tuning(t) => Some(t.map(|t| t.left_s)),
                _ => None,
            });
            told.collect::<Vec<_>>()
        };
        state.command(EngineCommand::EnableTx);
        let now = now_ms();
        state.command(EngineCommand::Tune(true));
        assert_eq!(tuning(&ev_rx), [Some(Some(90))], "WSJT-X's 90 s");
        assert!(!state.qso.tx_enabled(), "Tune takes the permission");
        state.command(EngineCommand::EnableTx);
        assert!(!state.qso.tx_enabled(), "and refuses it while it lasts");
        state.tick(now + 1500.0);
        state.tick(now + 1600.0);
        assert_eq!(tuning(&ev_rx), [Some(Some(89))], "once a second");
        state.tick(now + 90_500.0);
        assert_eq!(tuning(&ev_rx), [None], "the watchdog");
        assert!(state.tune.is_none());

        state.command(EngineCommand::Tune(true));
        state.command(EngineCommand::HaltTx);
        state.command(EngineCommand::Tune(true));
        state.command(EngineCommand::Tune(false));
        let told = tuning(&ev_rx);
        assert_eq!(told, [Some(Some(90)), None, Some(Some(90)), None]);

        state.command(EngineCommand::Settings(Box::new(Settings {
            tune_watchdog: 0,
            ..state.settings.clone()
        })));
        state.command(EngineCommand::Tune(true));
        state.tick(now + 1_000_000.0);
        assert_eq!(tuning(&ev_rx), [Some(None)], "no watchdog, no end");
        state.command(EngineCommand::EnableTx);
        state.command(EngineCommand::Tune(false));
        state.command(EngineCommand::EnableTx);
        assert!(state.qso.tx_enabled(), "allowed again after Tune");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Rule 3: what the decoder heard on one band says nothing of another. A dial moved tells
    /// the decoder to drop the period in hand, and what it still gives of that period, the fast
    /// wave under way and the background after it, is not shown.
    #[test]
    fn decodes_of_a_band_left_are_not_shown() {
        let (mut state, ev_rx, dir) = ur3pki("engine-band-left", Settings::default());
        let (decoder, jobs) = Decoder::watched();
        state.decoder = decoder;
        let period = state.timing.period_at(now_ms() as i64);
        let left = state.generation;
        state.command(EngineCommand::Dial(7_074_000));
        assert!(
            jobs.try_iter().any(|job| matches!(job, Job::Discard)),
            "the decoder is told"
        );
        let _ = ev_rx.try_iter().count();
        state.decoded(decoder::Output::Fast {
            generation: left,
            period,
            decodes: vec![decode("CQ K1ABC FN42", 1200.0, -5.0)],
        });
        state.decoded(decoder::Output::Background {
            generation: left,
            period,
            decode: decode("CQ W9XYZ EN52", 1300.0, -5.0),
        });
        assert_eq!(shown(&ev_rx), [], "heard on the band left");
        // The same of the band the station is on now is shown.
        state.decoded(decoder::Output::Fast {
            generation: state.generation,
            period,
            decodes: vec![decode("CQ K1ABC FN42", 1200.0, -5.0)],
        });
        state.decoded(decoder::Output::Background {
            generation: state.generation,
            period,
            decode: decode("CQ W9XYZ EN52", 1300.0, -5.0),
        });
        assert_eq!(shown(&ev_rx).len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's "Decode" cannot be pressed while the decoder is busy (`decodeBusy`), and is free
    /// again when a new dial leaves the fast phase under way to an old generation.
    #[test]
    fn decode_waits_for_the_decoder() {
        let (mut state, ev_rx, dir) = ur3pki("engine-decode-busy", Settings::default());
        let busy = |rx: &mpsc::Receiver<EngineEvent>| {
            let told = rx.try_iter().filter_map(|e| match e {
                EngineEvent::Decoding(b) => Some(b),
                _ => None,
            });
            told.collect::<Vec<_>>()
        };
        state.decoding = true;
        state.tell_busy();
        state.command(EngineCommand::DecodeAgain);
        assert!(!state.again, "not while the fast phase is under way");
        assert_eq!(busy(&ev_rx), [true]);
        state.command(EngineCommand::Dial(14_080_000));
        assert_eq!(busy(&ev_rx), [false], "the old generation's fast phase");
        state.command(EngineCommand::DecodeAgain);
        assert!(state.again);
        state.command(EngineCommand::DecodeAgain);
        assert_eq!(busy(&ev_rx), [true], "once");
        state.decoded(decoder::Output::Again {
            generation: state.generation + 1,
            rx_hz: 1500,
            period: None,
            found: 0,
            finished: true,
        });
        assert!(!state.again, "an answer of any generation frees it");
        assert_eq!(busy(&ev_rx), [false]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's "Pwr": the level goes into the settings, within what the settings allow.
    #[test]
    fn the_pwr_slider_sets_the_transmit_level() {
        let dir = temp_dir("engine-pwr");
        let (tx, _rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        let events = Events {
            tx: ev_tx,
            spectrum: Arc::default(),
        };
        let mut state = State::new(dir.clone(), tx, events, Vec::new());
        state.command(EngineCommand::TxLevel(-12.5));
        assert_eq!(state.settings.audio.tx_level_db, -12.5);
        let told = ev_rx
            .try_iter()
            .any(|e| matches!(e, EngineEvent::Settings(s) if s.audio.tx_level_db == -12.5));
        assert!(told);
        assert_eq!(
            settings::load(&dir).settings.audio.tx_level_db,
            -12.5,
            "kept"
        );
        state.command(EngineCommand::TxLevel(3.0));
        assert_eq!(state.settings.audio.tx_level_db, 0.0);
        state.command(EngineCommand::TxLevel(-99.0));
        assert_eq!(state.settings.audio.tx_level_db, -60.0);
        let _ = fs::remove_dir_all(&dir);
    }

    /// `cty.dat` from the configuration folder, else WSJT-X's, as WSJT-X finds its own. The
    /// country after the message by its name, or by its prefix with "Show principal prefix
    /// instead of country name".
    #[test]
    fn wsjtxs_cty_dat_names_the_countries_when_the_folder_has_none() {
        let germany = "\
Fed. Rep. of Germany:     14:  28:  EU:   51.00:   -10.00:    -1.0:  DL:
    DA,DB,DC,DD,DE,DF,DG,DH,DI,DJ,DK,DL,DM,DN,DO,DP,DQ,DR,Y2,Y3,Y4,Y5,Y6,Y7,Y8,Y9;
";
        let usa = "\
United States:            05:  08:  NA:   37.60:    91.87:     5.0:  K:
    AA,AB,AC,AD,AE,AF,AG,AI,AJ,AK,K,N,W;
";
        let installed = temp_dir("engine-cty-wsjtx");
        let wsjtx = installed.join("cty.dat");
        fs::write(&wsjtx, germany).unwrap();
        let (mut state, ev_rx, dir) = ur3pki("engine-cty", Settings::default());
        assert!(
            state.cty.lookup("DL1ABC").is_none(),
            "no cty.dat, no fallbacks"
        );
        state.cty_fallbacks = vec![installed.join("downloaded.dat"), wsjtx.clone()];
        state.load_cty();
        let from = format!("countries from {}", wsjtx.display());
        assert!(state.notices.iter().any(|n| n.text == from), "said where");
        let country = |state: &mut State, text: &str| {
            let _ = ev_rx.try_iter().count();
            let period = state.timing.period_at(now_ms() as i64);
            state.decoded(decoder::Output::Fast {
                generation: state.generation,
                period,
                decodes: vec![decode(text, 1500.0, -5.0)],
            });
            ev_rx
                .try_iter()
                .find_map(|e| match e {
                    EngineEvent::Decode(d) => Some(d.marks.country),
                    _ => None,
                })
                .flatten()
        };
        assert_eq!(
            country(&mut state, "CQ DL1ABC JO62").as_deref(),
            Some("Germany")
        );
        let mut s = state.settings.clone();
        s.display.principal_prefix = true;
        state.command(EngineCommand::Settings(Box::new(s)));
        assert_eq!(country(&mut state, "CQ DL2ABC JO62").as_deref(), Some("DL"));
        // The folder's own comes first.
        fs::write(dir.join(settings::CTY_FILE), usa).unwrap();
        state.load_cty();
        assert_eq!(country(&mut state, "CQ DL3ABC JO62"), None);
        assert_eq!(country(&mut state, "CQ K1ABC FN42").as_deref(), Some("K"));
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&installed);
    }

    /// WSJT-X's "Colors" tab: the decodes coloured as the settings say, by what the log and
    /// `cty.dat` know; the log read again by "Rescan ADIF Log"; this station's own transmission in
    /// its colours.
    #[test]
    fn the_decodes_take_the_colours_of_wsjtxs_colors_tab() {
        use fts_core::highlight::{Colours, Kind};
        // Two entities of AD1C's cty.dat (`VER20250115`), and a log with the US on 20 m.
        let cty = "\
Fed. Rep. of Germany:     14:  28:  EU:   51.00:   -10.00:    -1.0:  DL:
    DA,DB,DC,DD,DE,DF,DG,DH,DI,DJ,DK,DL,DM,DN,DO,DP,DQ,DR,Y2,Y3,Y4,Y5,Y6,Y7,Y8,Y9;
United States:            05:  08:  NA:   37.60:    91.87:     5.0:  K:
    AA,AB,AC,AD,AE,AF,AG,AI,AJ,AK,K,N,W;
";
        let files = temp_dir("engine-colours-files");
        let (cty_file, log_file) = (files.join("cty.dat"), files.join("log.adi"));
        fs::write(&cty_file, cty).unwrap();
        let us = "<call:5>K1ABC <gridsquare:4>FN42 <mode:3>FT8 <band:3>20m <eor>\n";
        fs::write(&log_file, us).unwrap();
        let s = Settings {
            cty_file: Some(cty_file),
            log_file: Some(log_file.clone()),
            ..Settings::default()
        };
        let (mut state, ev_rx, dir) = ur3pki("engine-colours", s);
        let heard = |state: &mut State, texts: &[&str]| {
            let _ = ev_rx.try_iter().count();
            let period = state.timing.period_at(now_ms() as i64);
            let decodes = texts.iter().map(|t| decode(t, 1500.0, -5.0)).collect();
            state.decoded(decoder::Output::Fast {
                generation: state.generation,
                period,
                decodes,
            });
            ev_rx
                .try_iter()
                .filter_map(|e| match e {
                    EngineEvent::Decode(d) => Some((d.marks.colours.background, d.marks.note)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let texts = ["CQ K1ABC FN42", "CQ DL1ABC JO62", "UR3PKI K1ABC -10"];
        let green = Some([0x66, 0xff, 0x66]);
        assert_eq!(
            heard(&mut state, &texts),
            [
                (green, None),
                (Some([0xff, 0x00, 0x63]), Some("EU".into())),
                (Some([0xff, 0x66, 0x66]), None),
            ],
            "worked before, a new continent, to me"
        );
        // The colours as the settings change them.
        let mut s = state.settings.clone();
        s.highlighting.items.retain(|i| i.kind != Kind::Cq);
        s.highlighting.items[1].enabled = false;
        state.command(EngineCommand::Settings(Box::new(s)));
        assert_eq!(state.settings.highlighting.items.len(), 15, "tidied");
        let cq = state.settings.highlighting.items.last().unwrap();
        assert_eq!(cq.kind, Kind::Cq, "a kind lost comes back at the end");
        assert_eq!(
            heard(&mut state, &texts[..2]),
            [(green, None), (Some([0xff, 0x99, 0xc2]), Some("EU".into()))],
            "a new continent on the band once the new continent is off"
        );
        // Germany in the log, and the log read again.
        let de = "<call:6>DL1ABC <gridsquare:4>JO62 <mode:3>FT8 <band:3>20m <eor>\n";
        fs::write(&log_file, format!("{us}{de}")).unwrap();
        state.command(EngineCommand::RescanLog);
        let notices: Vec<_> = ev_rx
            .try_iter()
            .filter_map(|e| match e {
                EngineEvent::Notice(n) => Some(n.text),
                _ => None,
            })
            .collect();
        assert_eq!(
            notices,
            ["Scanned ADIF log, 2 worked-before records created."]
        );
        assert_eq!(heard(&mut state, &texts[1..2]), [(green, None)]);
        // This station's own transmission.
        let period = state.timing.period_at(now_ms() as i64) + 1;
        state.command(EngineCommand::DxCall("K1ABC".into()));
        state.command(EngineCommand::TxFirst(period.rem_euclid(2) == 0));
        state.command(EngineCommand::EnableTx);
        state.slot(period);
        let _ = ev_rx.try_iter().count();
        state.tick(state.timing.start_ms(period) as f64 + 100.0);
        let colours: Vec<_> = ev_rx
            .try_iter()
            .filter_map(|e| match e {
                EngineEvent::Transmit(t) => Some(t.colours),
                _ => None,
            })
            .collect();
        let yellow = Colours {
            foreground: None,
            background: Some([0xff, 0xff, 0x00]),
        };
        assert_eq!(colours, [yellow]);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&files);
    }

    /// WSJT-X's "Wide Graph" controls: kept in the settings within WSJT-X's limits, and the lines
    /// made as they say.
    #[test]
    fn the_wide_graph_controls_set_the_waterfall() {
        use crate::settings::Waterfall;
        let dir = temp_dir("engine-waterfall");
        let (tx, _rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        let events = Events {
            tx: ev_tx,
            spectrum: Arc::default(),
        };
        let mut state = State::new(dir.clone(), tx, events, Vec::new());
        assert_eq!(state.settings.waterfall, Waterfall::default());
        state.command(EngineCommand::Waterfall(Waterfall {
            start_hz: 9999,
            bins_per_pixel: 0,
            average: 900,
            palette: "No such".into(),
            flatten: false,
            gain: 70,
            zero: -70,
            controls: false,
            hidden: false,
            spec_percent: 300,
            spec_gain: 99,
            spec_zero: -99,
            smooth: 0,
            ..Waterfall::default()
        }));
        let want = Waterfall {
            start_hz: 4900,
            bins_per_pixel: 1,
            average: 500,
            palette: "Default".into(),
            flatten: false,
            gain: 50,
            zero: -50,
            controls: false,
            hidden: false,
            spec_percent: 100,
            spec_gain: 50,
            spec_zero: -50,
            smooth: 1,
            ..Waterfall::default()
        };
        assert_eq!(state.settings.waterfall, want);
        assert_eq!(settings::load(&dir).settings.waterfall, want, "kept");
        // "N Avg" 2: eight spectra once the ring is full make four lines.
        state.command(EngineCommand::Waterfall(Waterfall {
            average: 2,
            ..Waterfall::default()
        }));
        let _ = ev_rx.try_iter().count();
        state.audio(0.0, &vec![0; 4500 + 750 * 7]);
        let lines = ev_rx
            .try_iter()
            .filter(|e| matches!(e, EngineEvent::Spectrum(_)))
            .count();
        assert_eq!(lines, 4);
        // A period begun: its first line carries its start and band, as WSJT-X stamps it.
        state.audio(15_000.0, &vec![0; 4500 + 750 * 3]);
        state.audio(16_000.0, &vec![0; 750 * 2]);
        let stamps: Vec<_> = ev_rx
            .try_iter()
            .filter_map(|e| match e {
                EngineEvent::Spectrum(row) => Some(row.stamp),
                _ => None,
            })
            .collect();
        let band = band_of(state.settings.dial_hz).unwrap();
        assert!(stamps.len() > 2, "{stamps:?}");
        assert_eq!(stamps[0], Some(format!("00:00:15    {band}")));
        assert!(stamps[1..].iter().all(Option::is_none), "{stamps:?}");
        // "Wide Graph" off: no lines go out.
        state.command(EngineCommand::Waterfall(Waterfall {
            hidden: true,
            ..Waterfall::default()
        }));
        let _ = ev_rx.try_iter().count();
        state.audio(0.0, &vec![0; 4500 + 750 * 7]);
        assert!(
            !ev_rx
                .try_iter()
                .any(|e| matches!(e, EngineEvent::Spectrum(_)))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// "File → Open", in the window or on the page: what was opened is kept, as WSJT-X's
    /// `MRUdir`, and both offer it again.
    #[test]
    fn the_recordings_opened_last_are_kept_for_both_interfaces() {
        use crate::settings::Recordings;
        let dir = temp_dir("engine-recordings");
        let (tx, _rx) = mpsc::channel();
        let (ev_tx, _ev_rx) = mpsc::channel();
        let events = Events {
            tx: ev_tx,
            spectrum: Arc::default(),
        };
        let mut state = State::new(dir.clone(), tx, events, Vec::new());
        assert_eq!(state.settings.recordings, Recordings::default());
        let path = dir.join("20m");
        state.command(EngineCommand::Playback {
            files: vec![path.clone()],
            realtime: true,
        });
        let want = Recordings {
            path,
            realtime: true,
        };
        assert_eq!(state.settings.recordings, want);
        assert_eq!(settings::load(&dir).settings.recordings, want, "kept");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_watchdog_minutes_are_periods_of_the_mode() {
        let mut s = Settings::default();
        assert_eq!(watchdog_periods(&s), 24, "WSJT-X's 6 minutes of FT8");
        s.mode = Mode::Ft4;
        assert_eq!(watchdog_periods(&s), 48);
        s.tx_watchdog = 0;
        assert_eq!(watchdog_periods(&s), 0);
        let ft8 = Timing::of(Mode::Ft8);
        assert_eq!(watchdog_minutes(24, ft8), 6);
        assert_eq!(
            watchdog_minutes(21, ft8),
            6,
            "6 until a whole minute has gone"
        );
        assert_eq!(watchdog_minutes(20, ft8), 5);
        assert_eq!(watchdog_minutes(1, ft8), 1);
        assert_eq!(watchdog_minutes(0, ft8), 0);
    }

    /// The watchdog, from the settings to what an interface sees: the minutes run down while
    /// transmitting is allowed, the permission goes when they are out, and the operator's
    /// activity clears the alarm without allowing anything.
    #[test]
    fn the_tx_watchdog_takes_the_permission_and_says_so() {
        let dir = temp_dir("engine-watchdog");
        let s = Settings {
            my_call: "UR3PKI".into(),
            my_grid: "KN29".into(),
            automation: Automation::AutoCq,
            tx_watchdog: 1,
            ..Settings::default()
        };
        settings::save(&dir, &s, "").unwrap();
        let (tx, _rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        let events = Events {
            tx: ev_tx,
            spectrum: Arc::default(),
        };
        let mut state = State::new(dir.clone(), tx, events, Vec::new());
        let status = |rx: &mpsc::Receiver<EngineEvent>| {
            rx.try_iter()
                .filter_map(|e| match e {
                    EngineEvent::Qso(q) => Some(q),
                    _ => None,
                })
                .last()
        };
        state.command(EngineCommand::EnableTx);
        let q = status(&ev_rx).unwrap();
        assert!(q.tx_enabled && !q.watchdog_tripped);
        assert_eq!(q.watchdog_minutes, Some(1));
        // A minute of FT8 is four periods, two of them with a CQ; the fifth is the watchdog's.
        for period in 100..104 {
            state.slot(period);
        }
        // Still a minute in WSJT-X's whole minutes, so no change to tell.
        assert!(state.qso.tx_enabled() && status(&ev_rx).is_none());
        state.slot(104);
        let q = status(&ev_rx).unwrap();
        assert!(!q.tx_enabled && q.watchdog_tripped);
        assert_eq!(q.watchdog_minutes, Some(0));

        state.command(EngineCommand::Activity);
        let q = status(&ev_rx).unwrap();
        assert!(!q.tx_enabled && !q.watchdog_tripped);
        assert_eq!(q.watchdog_minutes, Some(1));

        state.command(EngineCommand::Settings(Box::new(Settings {
            tx_watchdog: 0,
            ..state.settings.clone()
        })));
        assert_eq!(status(&ev_rx).unwrap().watchdog_minutes, None);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A QSO made on the air goes into the log, to the programs on UDP and to the site, as WSJT-X
    /// sends it.
    #[test]
    fn a_qso_goes_to_the_log_udp_and_the_site() {
        let dir = temp_dir("engine-record");
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut s = Settings {
            my_call: "UR3PKI".into(),
            my_grid: "KN29".into(),
            ..Settings::default()
        };
        s.udp.port = server.local_addr().unwrap().port();
        // A port that was free a moment ago, far from the one of the settings a station starts
        // with: the endpoint is where the settings say, or just past it if the port went since.
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let free = free.local_addr().unwrap().port();
        s.site.port = free;
        settings::save(&dir, &s, "").unwrap();
        let (tx, _rx) = mpsc::channel();
        let (ev_tx, _ev_rx) = mpsc::channel();
        let events = Events {
            tx: ev_tx,
            spectrum: Arc::default(),
        };
        let mut state = State::new(dir.clone(), tx, events, Vec::new());
        state.start_udp();
        state.start_site();
        let port = state.site.as_ref().unwrap().port();
        assert!((free..free.saturating_add(site::PORT_SCAN_SPAN)).contains(&port));
        let (mut ws, _) = tungstenite::connect(format!("ws://127.0.0.1:{port}/ws")).unwrap();
        let _hello = ws.read().unwrap();
        for _ in 0..100 {
            if state.site.as_ref().unwrap().clients() == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        state.log(Contact {
            call: "K1ABC".into(),
            grid: Grid::parse("FN42"),
            rst_sent: "-12".into(),
            rst_rcvd: "+05".into(),
            first: 1_796_379_300 / 15,
            last: 1_796_379_300 / 15 + 3,
        });
        let log = fs::read_to_string(dir.join(settings::LOG_FILE)).unwrap();
        assert!(log.starts_with(&adif::header()), "{log}");
        assert!(log.contains("<call:5>K1ABC <gridsquare:4>FN42 <mode:3>FT8 <rst_sent:3>-12 <rst_rcvd:3>+05 <qso_date:8>20261204 <time_on:6>101500"), "{log}");
        assert!(log.ends_with(" <eor>\n"));
        assert!(
            state
                .worked
                .call("K1ABC", adif::On::band_mode("20m", "FT8"))
        );
        // UDP: heartbeat and status first, then QSO Logged and Logged ADIF.
        let mut kinds = Vec::new();
        let mut buf = [0u8; 4096];
        while kinds.len() < 10 {
            let Ok(n) = server.recv(&mut buf) else { break };
            let kind = u32::from_be_bytes(buf[8..12].try_into().unwrap());
            kinds.push(kind);
            if kind == 12 {
                let text = String::from_utf8_lossy(&buf[..n]);
                assert!(text.contains("<programid:10>ft-station"), "{text}");
                assert!(text.ends_with("<my_gridsquare:4>KN29 <EOR>"), "{text}");
                break;
            }
        }
        assert!(kinds.ends_with(&[5, 12]), "{kinds:?}");
        let qso: serde_json::Value =
            serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(qso["type"], "qso_logged");
        let p = &qso["payload"];
        assert_eq!(p["workedCallsign"], "K1ABC");
        assert_eq!(p["band"], "20m");
        assert_eq!(p["frequency"], "14075.5");
        assert_eq!(p["mode"], "FT8");
        assert_eq!(p["workedAt"], "2026-12-04T10:15:00Z");
        assert_eq!(p["activatorCallsign"], "UR3PKI");
        assert!(!p["rawAdif"].as_str().unwrap().contains("<eor>"));
        assert_eq!(state.site_status.sent, 1);
    }

    /// A QSO logged with no page of the site connected waits for one, over a restart too, and
    /// goes to the first that connects: the owner may open the site only after the QSOs
    /// (2026-12-18).
    #[test]
    fn a_qso_logged_with_no_page_goes_to_the_first_that_connects() {
        let mut s = Settings::default();
        s.site.port = 0;
        let (mut state, _ev_rx, dir) = ur3pki("engine-site-unsent", s);
        state.start_site();
        state.log(Contact {
            call: "K1ABC".into(),
            grid: Grid::parse("FN42"),
            rst_sent: "-12".into(),
            rst_rcvd: "+05".into(),
            first: 1_796_379_300 / 15,
            last: 1_796_379_300 / 15 + 3,
        });
        assert_eq!((state.site_status.sent, state.site_status.unsent), (0, 1));
        drop(state);

        // The program started again, and the site's page opened.
        let (tx, _rx) = mpsc::channel();
        let (ev_tx, _ev_rx) = mpsc::channel();
        let events = Events {
            tx: ev_tx,
            spectrum: Arc::default(),
        };
        let mut state = State::new(dir.clone(), tx, events, Vec::new());
        state.start_site();
        assert_eq!(state.site_status.unsent, 1);
        let port = state.site.as_ref().unwrap().port();
        let (mut ws, _) = tungstenite::connect(format!("ws://127.0.0.1:{port}/ws")).unwrap();
        let _hello = ws.read().unwrap();
        for _ in 0..100 {
            if state.site.as_ref().unwrap().clients() == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        state.input(Input::Site(1));
        let qso: serde_json::Value =
            serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(qso["type"], "qso_logged");
        assert_eq!(qso["payload"]["workedCallsign"], "K1ABC");
        assert_eq!((state.site_status.sent, state.site_status.unsent), (1, 0));
        assert!(!dir.join(SITE_UNSENT).exists());
    }

    /// A QSO the operator logs by hand ("Log QSO") goes where a completed one goes, with what the
    /// operator wrote into the window. A callsign that is none logs nothing.
    #[test]
    fn a_qso_logged_by_hand_goes_where_a_completed_one_goes() {
        let mut s = Settings::default();
        s.site.port = 0;
        let (mut state, ev_rx, dir) = ur3pki("engine-log-by-hand", s);
        state.start_site();
        let port = state.site.as_ref().unwrap().port();
        let (mut ws, _) = tungstenite::connect(format!("ws://127.0.0.1:{port}/ws")).unwrap();
        let _hello = ws.read().unwrap();
        for _ in 0..100 {
            if state.site.as_ref().unwrap().clients() == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        // The lab's QSO with F4BYA, 2026-12-16, 20:22:30 to 20:23:15 UTC.
        let entry = |call: &str| QsoEntry {
            call: call.into(),
            grid: Grid::parse("JN19"),
            mode: Mode::Ft8,
            start_ms: 1_797_452_550_000,
            end_ms: 1_797_452_595_000,
            freq_hz: 7_074_417,
            rst_sent: "+03".into(),
            rst_rcvd: " +00".into(),
            tx_power: " 50".into(),
            comment: "Δοκιμή ".into(),
            name: String::new(),
            keep_tx_power: true,
            keep_comment: false,
        };
        state.command(EngineCommand::LogQso(Box::new(entry(" f4bya "))));
        let log = fs::read_to_string(dir.join(settings::LOG_FILE)).unwrap();
        assert!(
            log.ends_with(
                "<call:5>F4BYA <gridsquare:4>JN19 <mode:3>FT8 <rst_sent:3>+03 <rst_rcvd:3>+00 \
                 <qso_date:8>20261216 <time_on:6>202230 <qso_date_off:8>20261216 \
                 <time_off:6>202315 <band:3>40m <freq:8>7.074417 <station_callsign:6>UR3PKI \
                 <my_gridsquare:4>KN29 <tx_pwr:2>50 <comment:6>Δοκιμή <eor>\n"
            ),
            "{log}"
        );
        // "Retain": the power is kept for the next QSO, the comment is not.
        assert_eq!(
            state.settings.log_window,
            LogWindow {
                keep_tx_power: true,
                tx_power: "50".into(),
                keep_comment: false,
                comment: String::new(),
            }
        );
        let qso: serde_json::Value =
            serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(qso["type"], "qso_logged");
        assert_eq!(qso["payload"]["workedCallsign"], "F4BYA");
        assert_eq!(qso["payload"]["workedAt"], "2026-12-16T20:22:30Z");
        assert_eq!(state.site_status.sent, 1);
        let logged = |rx: &mpsc::Receiver<EngineEvent>| {
            rx.try_iter()
                .filter_map(|e| match e {
                    EngineEvent::Logged(l) => Some(l.call),
                    EngineEvent::Notice(n) => Some(n.text),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(logged(&ev_rx), ["F4BYA"]);

        state.command(EngineCommand::LogQso(Box::new(entry(" "))));
        assert_eq!(logged(&ev_rx), [r#"Log QSO: "" is not a callsign"#]);
        assert_eq!(
            fs::read_to_string(dir.join(settings::LOG_FILE)).unwrap(),
            log
        );
        let _ = fs::remove_dir_all(&dir);

        // A station of an excluded country is not worked, and not logged either (rule 13).
        let (mut state, ev_rx, dir) = filtering(
            "engine-log-by-hand-excluded",
            excluding(true, &["UA"]),
            Settings::default(),
        );
        state.command(EngineCommand::LogQso(Box::new(entry("RA3XYZ"))));
        assert_eq!(warnings(&ev_rx), [format!("RA3XYZ: {RUSSIA_EXCLUDED}")]);
        assert!(!dir.join(settings::LOG_FILE).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    /// "Log QSO" is offered the partner's QSO, and the one logged by hand is marked logged. A
    /// station picked and left with nothing on the air is no QSO to log.
    #[test]
    fn log_qso_is_offered_the_partners_qso() {
        let (mut state, ev_rx, dir) = ur3pki("engine-log-offered", Settings::default());
        let offered = |rx: &mpsc::Receiver<EngineEvent>| {
            let last = rx.try_iter().filter_map(|e| match e {
                EngineEvent::Qso(q) => Some(q.log),
                _ => None,
            });
            last.last().map(|log| {
                log.into_iter()
                    .map(|p| (p.call, p.logged))
                    .collect::<Vec<_>>()
            })
        };
        state.command(EngineCommand::DxCall("9A5ZD".into()));
        state.command(EngineCommand::DxCall("IZ1HJU".into()));
        assert_eq!(offered(&ev_rx), Some(vec![("IZ1HJU".into(), false)]));
        let entry = QsoEntry {
            call: "IZ1HJU".into(),
            grid: Grid::parse("JN44"),
            mode: Mode::Ft8,
            start_ms: 1_797_452_670_000,
            end_ms: 1_797_452_835_000,
            freq_hz: 7_074_417,
            rst_sent: "-11".into(),
            rst_rcvd: "-06".into(),
            tx_power: String::new(),
            comment: String::new(),
            name: String::new(),
            keep_tx_power: false,
            keep_comment: false,
        };
        state.command(EngineCommand::LogQso(Box::new(entry)));
        assert_eq!(offered(&ev_rx), Some(vec![("IZ1HJU".into(), true)]));
        let _ = fs::remove_dir_all(&dir);
    }

    /// An engine of UR3PKI with these settings, its events, and its folder.
    fn ur3pki(name: &str, s: Settings) -> (State, mpsc::Receiver<EngineEvent>, PathBuf) {
        let dir = temp_dir(name);
        let s = Settings {
            my_call: "UR3PKI".into(),
            my_grid: "KN29".into(),
            ..s
        };
        settings::save(&dir, &s, "").unwrap();
        let (tx, _rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        let events = Events {
            tx: ev_tx,
            spectrum: Arc::default(),
        };
        (State::new(dir.clone(), tx, events, Vec::new()), ev_rx, dir)
    }

    /// WSJT-X's double-clicks on Tx4 and Tx1 are settings here, and they leave the QSO under way
    /// as it was: the partner stays, transmitting stays allowed, the messages change.
    #[test]
    fn rr73_and_tx1_skipped_leave_the_qso_going() {
        let (mut state, ev_rx, dir) = ur3pki("engine-rr73-skip", Settings::default());
        state.command(EngineCommand::DxCall("K1ABC".into()));
        state.command(EngineCommand::EnableTx);
        let _ = ev_rx.try_iter().count();
        let mut s = state.settings.clone();
        s.rr73 = false;
        s.skip_tx1 = true;
        state.command(EngineCommand::Settings(Box::new(s)));
        assert_eq!(state.qso.partner().map(|p| p.call.as_str()), Some("K1ABC"));
        assert!(state.qso.tx_enabled());
        assert_eq!(state.qso.next(), Tx::Tx2);
        let told = ev_rx.try_iter().find_map(|e| match e {
            EngineEvent::Qso(q) => Some(q),
            _ => None,
        });
        let told = told.expect("the interfaces told");
        assert_eq!(told.messages[3], "K1ABC UR3PKI RRR");
        assert_eq!((told.next, told.tx1_skipped), (Tx::Tx2, Some(true)));
        // My callsign compound, WSJT-X does not let Tx1 be skipped.
        let mut s = state.settings.clone();
        s.my_call = "UR3PKI/P".into();
        state.command(EngineCommand::Settings(Box::new(s)));
        state.command(EngineCommand::DxCall("W9XYZ".into()));
        assert_eq!(state.qso.next(), Tx::Tx1);
        let last = ev_rx.try_iter().filter_map(|e| match e {
            EngineEvent::Qso(q) => Some(q),
            _ => None,
        });
        assert_eq!(last.last().unwrap().tx1_skipped, None);
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's right-click on Tx5: the interfaces are told, and the text stays with the next
    /// station.
    #[test]
    fn a_kept_tx5_is_told_and_stays() {
        let (mut state, ev_rx, dir) = ur3pki("engine-keep-tx5", Settings::default());
        state.command(EngineCommand::DxCall("K1ABC".into()));
        state.command(EngineCommand::Message {
            tx: Tx::Tx5,
            text: "TNX 73 GL".into(),
        });
        state.command(EngineCommand::KeepTx5(true));
        state.command(EngineCommand::DxCall("W9XYZ".into()));
        let told = ev_rx.try_iter().filter_map(|e| match e {
            EngineEvent::Qso(q) => Some(q),
            _ => None,
        });
        let told = told.last().expect("the interfaces told");
        assert!(told.keep_tx5);
        assert_eq!(told.messages[4], "TNX 73 GL");
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's "Az: … km" under DX Grid: the partner's square known, the interfaces have the way
    /// to it; with none, nothing.
    #[test]
    fn the_partner_comes_with_the_way_to_it() {
        let (mut state, ev_rx, dir) = ur3pki("engine-bearing", Settings::default());
        let last = |rx: &mpsc::Receiver<EngineEvent>| {
            rx.try_iter()
                .filter_map(|e| match e {
                    EngineEvent::Qso(q) => q.partner,
                    _ => None,
                })
                .last()
        };
        state.command(EngineCommand::DxCall("K1ABC".into()));
        assert_eq!(last(&ev_rx).unwrap().bearing, None);
        let fn42 = Grid::parse("FN42").unwrap();
        state.command(EngineCommand::DxGrid(Some(fn42)));
        let way = last(&ev_rx).unwrap().bearing.unwrap();
        assert_eq!(way, Bearing::between(state.settings.grid().unwrap(), fn42));
        assert!(
            (280..320).contains(&way.azimuth) && (6500..7500).contains(&way.km),
            "{way:?}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's "Tx Macros": "TNX 73 GL" at first; Enter in Tx5 adds what is in it as it goes
    /// out, once; the list kept as it goes out.
    #[test]
    fn enter_in_tx5_adds_a_macro() {
        let (mut state, ev_rx, dir) = ur3pki("engine-macros", Settings::default());
        assert_eq!(state.settings.macros, ["TNX 73 GL"]);
        state.command(EngineCommand::AddMacro(" tnx  fb qso ".into()));
        state.command(EngineCommand::AddMacro("TNX FB QSO".into()));
        state.command(EngineCommand::AddMacro("  ".into()));
        assert_eq!(state.settings.macros, ["TNX 73 GL", "TNX FB QSO"]);
        let told = ev_rx.try_iter().filter_map(|e| match e {
            EngineEvent::Settings(s) => Some(s.macros),
            _ => None,
        });
        assert_eq!(told.last().unwrap(), ["TNX 73 GL", "TNX FB QSO"]);
        let mut s = state.settings.clone();
        s.macros = vec!["gl es 73".into(), "TNX 73 GL".into(), "GL ES 73".into()];
        state.command(EngineCommand::Settings(Box::new(s)));
        assert_eq!(state.settings.macros, ["GL ES 73", "TNX 73 GL"]);
        assert_eq!(
            settings::load(&dir).settings.macros,
            ["GL ES 73", "TNX 73 GL"]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's "Highlight Callsign" for the last period only names the period: the one of the
    /// last decode, or the one before this when none has come; otherwise every period.
    #[test]
    fn a_highlight_for_the_last_period_names_it() {
        let (mut state, ev_rx, dir) = ur3pki("engine-highlight", Settings::default());
        let ask = |state: &mut State, last_only| {
            state.udp_request(wsjtx_udp::Incoming::Highlight {
                call: "K1ABC".into(),
                background: Some([1, 2, 3]),
                foreground: None,
                last_only,
            });
        };
        let before = state.timing.period_at(state.now_ms() as i64);
        ask(&mut state, false);
        ask(&mut state, true);
        let after = state.timing.period_at(state.now_ms() as i64);
        let periods: Vec<_> = ev_rx
            .try_iter()
            .filter_map(|e| match e {
                EngineEvent::Highlight(h) => Some(h.period),
                _ => None,
            })
            .collect();
        assert_eq!(periods[0], None);
        assert!(
            (before - 1..after).contains(&periods[1].unwrap()),
            "{periods:?}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// The program keeps its own time by a time server when the operator asks it to, and leaves
    /// the computer's clock alone: what the server says goes into use at once, but for a
    /// transmission, which goes out by the clock it was timed by and has the new time after.
    #[test]
    fn the_clock_is_kept_by_a_time_server() {
        let dir = temp_dir("engine-clock");
        settings::save(&dir, &Settings::default(), "").unwrap();
        let (tx, inputs) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        let events = Events {
            tx: ev_tx,
            spectrum: Arc::default(),
        };
        let mut state = State::new(dir.clone(), tx, events, Vec::new());
        let clocks = |rx: &mpsc::Receiver<EngineEvent>| {
            rx.try_iter()
                .filter_map(|e| match e {
                    EngineEvent::Clock(c) => Some(c),
                    EngineEvent::Notice(n) => Some(ClockStatus {
                        error: Some(n.text),
                        ..ClockStatus::default()
                    }),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let ahead = |state: &State| state.now_ms() - now_ms();
        assert!(ahead(&state).abs() < 1.0);

        // A server 2.5 s ahead of this computer.
        let server = sntp::tests::server(2500.0, 4);
        let mut s = state.settings.clone();
        s.clock.sync = true;
        s.clock.servers = vec![server.clone()];
        state.command(EngineCommand::Settings(Box::new(s.clone())));
        let sync = ClockStatus {
            sync: true,
            ..ClockStatus::default()
        };
        assert_eq!(clocks(&ev_rx), [sync]);
        let first = loop {
            if let i @ Input::Clock(..) = inputs.recv_timeout(Duration::from_secs(10)).unwrap() {
                break i;
            }
        };
        state.input(first);
        let told = clocks(&ev_rx);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].server.as_deref(), Some(server.as_str()));
        assert!((told[0].offset_ms - 2500.0).abs() < 100.0, "{told:?}");
        assert!((ahead(&state) - 2500.0).abs() < 100.0);

        // While Tune is on, a new time waits for it to end.
        state.tune = Some(TuneRun {
            until: None,
            left_s: None,
            simulated: true,
            xit: 0,
        });
        let id = state.clock_id;
        let later = |offset_ms| {
            Ok(sntp::Measured {
                server: server.clone(),
                sample: sntp::Sample {
                    offset_ms,
                    delay_ms: 1.0,
                },
            })
        };
        state.input(Input::Clock(id, later(2600.0)));
        assert!((ahead(&state) - 2500.0).abs() < 100.0);
        assert!(clocks(&ev_rx).is_empty());
        state.tune = None;
        state.tick(state.now_ms());
        assert!((ahead(&state) - 2600.0).abs() < 1.0);
        assert_eq!(clocks(&ev_rx)[0].offset_ms, 2600.0);

        // No server: the operator is told once, and the time taken before is kept.
        state.input(Input::Clock(id, Err("no answer".into())));
        state.input(Input::Clock(id, Err("no answer".into())));
        let told = clocks(&ev_rx);
        assert_eq!(
            told.iter()
                .map(|c| c.error.as_deref().unwrap())
                .collect::<Vec<_>>(),
            [
                "clock: no time server answered: no answer",
                "no answer",
                "no answer"
            ]
        );
        assert!((ahead(&state) - 2600.0).abs() < 1.0);
        // What a thread that was replaced says is not taken.
        state.input(Input::Clock(id - 1, later(9000.0)));
        assert!((ahead(&state) - 2600.0).abs() < 1.0);

        // Off: the computer's clock again.
        s.clock.sync = false;
        state.command(EngineCommand::Settings(Box::new(s)));
        assert_eq!(clocks(&ev_rx), [ClockStatus::default()]);
        assert!(ahead(&state).abs() < 1.0);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A transceiver that sends no sound while this station transmits, as the lab's Malamute
    /// does (2026-12-21), is no sound card gone quiet and loses no audio worth telling. Once the
    /// transmission is over, the watch starts again.
    #[test]
    fn a_receiver_silent_while_this_station_transmits_is_not_told() {
        let (mut state, ev_rx, dir) = ur3pki("engine-sound-keyed", Settings::default());
        let told = |rx: &mpsc::Receiver<EngineEvent>| {
            let notices = rx.try_iter().filter_map(|e| match e {
                EngineEvent::Notice(n) => Some(n.text),
                _ => None,
            });
            notices.collect::<Vec<_>>()
        };
        told(&ev_rx);
        let start = 1000.0 * 15_000.0;
        let sound = |state: &mut State, blocks: std::ops::Range<i32>| {
            for i in blocks {
                state.audio(start + f64::from(i) * 10.0, &vec![1; 120]);
            }
        };
        let later = |state: &mut State, ms: f64| {
            state.clock_offset_ms += ms;
            state.tick(state.now_ms());
        };
        state.sound = Some(SoundWatch::new(state.now_ms()));
        // A second of sound, a transmission of 12.6 s with none, and none for a second more.
        sound(&mut state, 0..100);
        state.tx = Some(keyed_run(0, 1500, 0));
        later(&mut state, 12_600.0);
        state.tx = None;
        later(&mut state, 1000.0);
        sound(&mut state, 1460..1600);
        assert_eq!(told(&ev_rx), Vec::<String>::new());
        // Ten seconds of none with nothing on the air.
        later(&mut state, 10_000.0);
        sound(&mut state, 2600..2610);
        assert_eq!(
            told(&ev_rx),
            [
                "sound: nothing has come from the sound card for 5 s",
                "sound: coming in again",
                "sound: 10.0 s of received audio was lost"
            ]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// The operator is told of audio that is missing, and of a sound card that runs at another
    /// rate than it says, which WSJT-X neither finds nor allows for.
    #[test]
    fn lost_audio_and_a_sound_card_off_its_rate_are_told() {
        let (mut state, ev_rx, dir) = ur3pki("engine-sound-told", Settings::default());
        let told = |rx: &mpsc::Receiver<EngineEvent>| {
            let notices = rx.try_iter().filter_map(|e| match e {
                EngineEvent::Notice(n) => Some((n.level, n.text)),
                _ => None,
            });
            notices.collect::<Vec<_>>()
        };
        let start = 1000.0 * 15_000.0;
        // A second of audio in blocks of 10 ms, then a quarter of a second of it gone.
        for i in (0..100).chain(125..200) {
            state.audio(start + f64::from(i) * 10.0, &vec![0; 120]);
        }
        assert_eq!(
            told(&ev_rx),
            [(
                Level::Error,
                "sound: 0.2 s of received audio was lost".to_string()
            )]
        );
        state.input(Input::AudioRate("input", 48_000, 48_177.3));
        state.input(Input::AudioRate("output", 48_000, 47_990.0));
        assert_eq!(
            told(&ev_rx),
            [
                (
                    Level::Info,
                    "the sound input runs at 48177 Hz, not 48000 (+0.37 %): corrected for"
                        .to_string()
                ),
                (
                    Level::Info,
                    "the sound output runs at 47990 Hz, not 48000 (-0.02 %): corrected for"
                        .to_string()
                ),
            ]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// A transmission is made for the rate the sound output is found to run at. On a card that
    /// takes 48 177 samples a second, as many as an SDR Malamute's input gives, it then lasts
    /// FT8's 79 symbols of 0.16 s; made for the 48 000 Hz the card says, it would be 46 ms
    /// short, and its tones 0.37 % too high.
    #[test]
    fn a_transmission_made_for_the_rate_of_the_card_keeps_its_length() {
        let encoded = encoded(Mode::Ft8, "CQ UR3PKI KN29").unwrap();
        let seconds = |made_for: u32| encoded.synth_len(made_for) as f64 / 48_177.0;
        assert!(
            (seconds(48_177) - 12.64).abs() < 0.001,
            "{}",
            seconds(48_177)
        );
        assert!(12.64 - seconds(48_000) > 0.046, "{}", seconds(48_000));
    }

    /// RR73 goes out as nearly every station sends it and waits for it, the square RR73 (32373
    /// of the fifteen bits a square takes), not as the acknowledgment the library packs unless
    /// told (32403).
    #[test]
    fn rr73_goes_out_as_the_square() {
        use mfsk_core::engine::tx::message_to_tones;
        use mfsk_core::msg::wsjt77::{Pack77Options, pack77_message};
        let text = "K1ABC UR3PKI RR73";
        let mut bits = pack77_message(text, &Pack77Options::new()).unwrap().bits;
        let field = |bits: &[u8; 77]| {
            bits[59..74]
                .iter()
                .fold(0u32, |v, &b| (v << 1) | u32::from(b))
        };
        assert_eq!(field(&bits), 32_403);
        for (i, bit) in bits[59..74].iter_mut().enumerate() {
            *bit = ((32_373 >> (14 - i)) & 1) as u8;
        }
        let ft8 = encoded(Mode::Ft8, text).unwrap();
        assert_eq!(ft8.tones(), message_to_tones::<mfsk_core::ft8::Ft8>(&bits));
        assert_eq!(ft8.text(), text);
        let ft4 = encoded(Mode::Ft4, text).unwrap();
        assert_eq!(ft4.tones(), message_to_tones::<mfsk_core::ft4::Ft4>(&bits));
        // Nothing else changes: a message with no RR73 is the library's own.
        let cq = "CQ UR3PKI KN29";
        let plain = mfsk_core::encoder::encode(mfsk_mode(Mode::Ft8), cq).unwrap();
        assert_eq!(encoded(Mode::Ft8, cq).unwrap().tones(), plain.tones());
    }

    /// A decode of `text`, as the decoder gives it.
    fn decode(text: &str, freq_hz: f32, snr_db: f32) -> fts_decode::Decode {
        use mfsk_core::msg::CallsignHashTable;
        use mfsk_core::msg::wsjt77::{Pack77Options, pack77_message, unpack77_fields};
        let packed = pack77_message(text, &Pack77Options::new()).unwrap();
        let mut table = CallsignHashTable::new();
        table.learn(text);
        fts_decode::Decode {
            freq_hz,
            dt_sec: 0.1,
            snr_db,
            text: text.into(),
            fields: unpack77_fields(&packed.bits, &table),
            wave: fts_decode::Wave::Fast,
            apriori: None,
            low_confidence: false,
        }
    }

    /// WSJT-X's "Now": the transmission decided on for a period takes the new message, and one on
    /// the air carries on with it, PTT held and the interfaces told (`m_restart`).
    #[test]
    fn now_puts_the_new_message_in_place_of_the_transmission() {
        let (mut state, ev_rx, dir) = ur3pki("engine-now", Settings::default());
        let transmissions = |rx: &mpsc::Receiver<EngineEvent>| {
            let told = rx.try_iter().filter_map(|e| match e {
                EngineEvent::Transmit(t) => Some((t.on, t.text)),
                _ => None,
            });
            told.collect::<Vec<_>>()
        };
        let period = state.timing.period_at(now_ms() as i64) + 1;
        state.command(EngineCommand::DxCall("K1ABC".into()));
        state.command(EngineCommand::TxFirst(period.rem_euclid(2) == 0));
        state.command(EngineCommand::EnableTx);
        state.slot(period);
        assert_eq!(state.tx.as_ref().unwrap().text, "K1ABC UR3PKI KN29");
        state.command(EngineCommand::Now(Tx::Tx2));
        let run = state.tx.as_ref().unwrap();
        assert_eq!(
            (run.period, run.text.as_str(), run.on),
            (period, "K1ABC UR3PKI -15", false)
        );
        assert_eq!(state.tx_periods.iter().filter(|&&p| p == period).count(), 1);
        state.tick(state.timing.start_ms(period) as f64 + 100.0);
        state.command(EngineCommand::Now(Tx::Tx3));
        assert_eq!(
            transmissions(&ev_rx),
            [
                (true, "K1ABC UR3PKI -15".to_string()),
                (true, "K1ABC UR3PKI R-15".to_string())
            ],
            "on the air all along"
        );
        assert!(state.tx.as_ref().is_some_and(|r| r.on));
        let _ = fs::remove_dir_all(&dir);
    }

    /// A reply the background wave finds while the transmission of the period after is on the air:
    /// the QSO moves on, and the new message takes the old one's place at once, PTT held and the
    /// interfaces told, as WSJT-X restarts it from `processMessage` (`m_restart`).
    #[test]
    fn a_late_reply_changes_the_transmission_on_the_air() {
        let (mut state, ev_rx, dir) = ur3pki("engine-late-reply", Settings::default());
        let period = state.timing.period_at(now_ms() as i64) + 1;
        state.command(EngineCommand::DxCall("K1ABC".into()));
        state.command(EngineCommand::TxFirst(period.rem_euclid(2) == 0));
        state.command(EngineCommand::EnableTx);
        state.slot(period);
        state.tick(state.timing.start_ms(period) as f64 + 100.0);
        state.decoded(decoder::Output::Background {
            generation: state.generation,
            period: period - 1,
            decode: decode("UR3PKI K1ABC -12", 1500.0, -10.0),
        });
        let told = ev_rx.try_iter().filter_map(|e| match e {
            EngineEvent::Transmit(t) => Some((t.on, t.text)),
            _ => None,
        });
        assert_eq!(
            told.collect::<Vec<_>>(),
            [
                (true, "K1ABC UR3PKI KN29".to_string()),
                (true, "K1ABC UR3PKI R-10".to_string())
            ],
            "on the air all along"
        );
        let run = state.tx.as_ref().unwrap();
        assert_eq!((run.period, run.on), (period, true));
        assert_eq!(state.tx_periods.iter().filter(|&&p| p == period).count(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's `decode()`: the decoder is told the QSO each time, where it stands following
    /// the message that goes out next, and "Enable AP", which is on from the start; and JTDX's
    /// "AGCc", which is off.
    #[test]
    fn the_decoder_is_told_the_qso() {
        let (mut state, _ev_rx, dir) = ur3pki("engine-context", Settings::default());
        let c = state.context();
        assert_eq!((c.my_call.as_str(), c.my_grid.as_str()), ("UR3PKI", "KN29"));
        assert_eq!(
            (c.rx_hz, c.tx_hz),
            (state.settings.rx_hz, state.settings.tx_hz)
        );
        assert_eq!((c.dx_call.as_str(), c.progress), ("", QsoProgress::Calling));
        assert!(c.ap && !c.agcc);
        state.command(EngineCommand::DxCall("K1ABC".into()));
        state.command(EngineCommand::DxGrid(Grid::parse("FN42")));
        let c = state.context();
        assert_eq!(
            (c.dx_call.as_str(), c.dx_grid.as_str(), c.progress),
            ("K1ABC", "FN42", QsoProgress::Replying)
        );
        for (tx, progress) in [
            (Tx::Tx2, QsoProgress::Report),
            (Tx::Tx3, QsoProgress::RogerReport),
            (Tx::Tx4, QsoProgress::Rogers),
            (Tx::Tx5, QsoProgress::Signoff),
        ] {
            state.command(EngineCommand::Select(tx));
            assert_eq!(state.context().progress, progress, "{tx:?}");
        }
        let decoding = settings::Decoding {
            ap: false,
            agcc: true,
            ..state.settings.decoding.clone()
        };
        state.command(EngineCommand::Settings(Box::new(Settings {
            decoding,
            ..state.settings.clone()
        })));
        let c = state.context();
        assert!(!c.ap && c.agcc);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Rule 3: a period goes to the decoder with the reply deadline for its fast wave, 150 ms
    /// before the next period's transmission starts, and with the moment the next period is
    /// decoded for its background.
    #[test]
    fn a_period_goes_to_the_decoder_with_its_deadlines() {
        let (mut state, _ev_rx, dir) = ur3pki("engine-deadlines", Settings::default());
        let (decoder, jobs) = Decoder::watched();
        state.decoder = decoder;
        let t = state.timing;
        let period = t.period_at(now_ms() as i64);
        // The instant of a moment of the program's clock.
        let (instant, ms) = (Instant::now(), now_ms());
        let at = |unix_ms: i64| instant + Duration::from_secs_f64((unix_ms as f64 - ms) / 1000.0);
        state.period_ready(period, vec![0; t.decode_samples()]);
        let until = jobs.try_iter().find_map(|job| match job {
            Job::Decode {
                fast_until,
                background_until,
                ..
            } => Some((fast_until, background_until)),
            _ => None,
        });
        let (fast, background) = until.expect("the period went to the decoder");
        let near = |a: Option<Instant>, b: Instant| {
            let a = a.expect("a deadline");
            a.max(b).duration_since(a.min(b)) < Duration::from_millis(100)
        };
        let start = t.start_ms(period);
        assert!(near(fast, at(start + 15_350)), "FT8: 15.35 s");
        assert!(near(background, at(start + 15_000 + 14_400)));
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's `lapcqonly`: the decoder takes the QSO as known while "Enable Tx" is on and for
    /// 300 s after, and a recording played back is decoded with it known whenever.
    #[test]
    fn an_operator_who_only_listens_is_called_by_nobody() {
        let (mut state, _ev_rx, dir) = ur3pki("engine-only-listens", Settings::default());
        // Nothing has gone out since the program started.
        assert!(state.context().cq_only);
        state.command(EngineCommand::DxCall("K1ABC".into()));
        state.command(EngineCommand::EnableTx);
        assert!(state.qso.tx_enabled() && !state.context().cq_only);
        let now = now_ms();
        state.tick(now);
        state.command(EngineCommand::HaltTx);
        assert!(!state.qso.tx_enabled());
        // The answer may still come.
        assert!(!state.context().cq_only);
        state.went = Some(now - LISTENING_AFTER_MS + 2000.0);
        assert!(!state.context().cq_only);
        state.went = Some(now - LISTENING_AFTER_MS - 1.0);
        assert!(state.context().cq_only);
        // "Tune" counts as going, as `m_tune` does.
        state.command(EngineCommand::Tune(true));
        assert!(!state.context().cq_only);
        state.tick(now_ms());
        state.command(EngineCommand::Tune(false));
        assert!(state.tune.is_none() && !state.context().cq_only);
        state.went = None;
        assert!(state.context().cq_only);
        state.source = Source::Files {
            files: VecDeque::new(),
            last: None,
            busy: false,
        };
        assert!(!state.context().cq_only);
        let _ = fs::remove_dir_all(&dir);
    }

    /// JTDX's search for the DX call (`lenabledxcsearch`): the decoder looks for the station in
    /// DX Call while "Enable Tx" is off or Pounce waits for it, and not once it is logged.
    #[test]
    fn the_decoder_looks_for_dx_call_while_the_operator_waits() {
        let (mut state, _ev_rx, dir) = ur3pki("engine-dx-search", Settings::default());
        assert!(!state.context().dx_search);
        state.command(EngineCommand::DxCall("K1ABC".into()));
        assert!(state.context().dx_search);
        state.command(EngineCommand::EnableTx);
        assert!(!state.context().dx_search);
        state.command(EngineCommand::Pounce(true));
        assert!(state.context().dx_search);
        state.command(EngineCommand::Pounce(false));
        assert!(!state.context().dx_search);
        state.command(EngineCommand::HaltTx);
        assert!(state.context().dx_search);
        state.qso_event(Event::Operator(Command::Logged("K1ABC".into())));
        assert!(!state.context().dx_search);
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's `band_changed`: another band halts the transmission and takes "Enable Tx" away
    /// before the transceiver goes there; a dial that keeps the Tx frequency in the band leaves
    /// both be.
    #[test]
    fn another_band_halts_the_transmission() {
        let (mut state, ev_rx, dir) = ur3pki("engine-band-halt", Settings::default());
        let (port, log) = crate::rig::tests::fake_rigctld(false);
        let rig = settings::Rig {
            kind: RigKind::Rigctld,
            port,
            ptt: PttMethod::Cat,
            ..state.settings.rig.clone()
        };
        state.command(EngineCommand::Settings(Box::new(Settings {
            rig,
            ..state.settings.clone()
        })));
        let period = state.timing.period_at(now_ms() as i64) + 1;
        state.command(EngineCommand::DxCall("K1ABC".into()));
        state.command(EngineCommand::TxFirst(period.rem_euclid(2) == 0));
        state.command(EngineCommand::EnableTx);
        state.slot(period);
        state.tick(state.timing.start_ms(period) as f64 + 100.0);
        assert!(state.tx.as_ref().is_some_and(|r| r.on));
        // A kilohertz up: 1500 Hz is still in the band.
        state.command(EngineCommand::Dial(14_075_000));
        assert!(state.tx.as_ref().is_some_and(|r| r.on));
        assert!(state.qso.tx_enabled());
        state.command(EngineCommand::Dial(7_074_000));
        assert!(state.tx.is_none());
        assert!(!state.qso.tx_enabled());
        assert_eq!(state.settings.dial_hz, 7_074_000);
        let told: Vec<_> = ev_rx
            .try_iter()
            .filter_map(|e| match e {
                EngineEvent::Transmit(t) => Some(t.on),
                _ => None,
            })
            .collect();
        assert_eq!(told, [true, false]);
        // Without "Enable Tx" the QSO waits.
        state.slot(period + 2);
        assert!(state.tx.is_none());
        drop(state);
        // PTT is off before the transceiver leaves the band.
        let told = crate::rig::tests::commands(&log);
        assert_eq!(
            told[..4],
            ["F 14075000", "T 0", "T 0", "F 7074000"],
            "{told:?}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// A report the transceiver made before it carried out the engine's latest request is no turn
    /// of its knob: the dial picked does not go back, even for a moment. WSJT-X passes the
    /// transceiver's state on only once its latest command is carried out
    /// (`Configuration::impl::handle_transceiver_update`). On the air another band picked in the
    /// middle of a transmission had the dial back on the old one while PTT went off.
    #[test]
    fn a_report_from_before_the_dial_was_asked_for_does_not_move_it_back() {
        let dir = temp_dir("engine-rig-before");
        settings::save(&dir, &Settings::default(), "").unwrap();
        let (tx, inputs) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        let events = Events {
            tx: ev_tx,
            spectrum: Arc::default(),
        };
        let mut state = State::new(dir.clone(), tx, events, Vec::new());
        // What the engine hears, taken in until the transceiver's state is as `until` wants: how
        // many requests it had carried out then.
        let take = |state: &mut State, until: &dyn Fn(&RigStatus) -> bool| loop {
            let input = inputs.recv_timeout(Duration::from_secs(10)).unwrap();
            let done = match &input {
                Input::Rig(_, _, done) => Some(*done),
                _ => None,
            };
            state.input(input);
            if let Some(done) = done
                && until(&state.rig_status)
            {
                break done;
            }
        };
        let (port, _log) = crate::rig::tests::fake_rigctld(false);
        let rig = settings::Rig {
            kind: RigKind::Rigctld,
            port,
            ptt: PttMethod::Cat,
            ..state.settings.rig.clone()
        };
        state.command(EngineCommand::Settings(Box::new(Settings {
            rig,
            ..state.settings.clone()
        })));
        take(&mut state, &|s| s.connected && s.dial_hz == 14_074_000);
        // On the air: PTT on, a transmission under way.
        state.command(EngineCommand::TestPtt(true));
        take(&mut state, &|s| s.ptt);
        let period = state.timing.period_at(now_ms() as i64);
        state.tx = Some(keyed_run(period, 1500, 0));
        let _ = ev_rx.try_iter().count();
        // Another band: PTT off, and then the transceiver goes there.
        state.command(EngineCommand::Dial(7_074_000));
        let done = take(&mut state, &|s| s.dial_hz == 7_074_000);
        let sent = state.rig.as_ref().map_or(0, RigThread::sent);
        assert_eq!(done, sent, "all carried out");
        let dials: Vec<_> = ev_rx
            .try_iter()
            .filter_map(|e| match e {
                EngineEvent::Settings(s) => Some(s.dial_hz),
                _ => None,
            })
            .collect();
        assert!(
            !dials.is_empty() && dials.iter().all(|&hz| hz == 7_074_000),
            "{dials:?}"
        );
        // A turn of its knob moves the dial again, but not told before the latest request was
        // carried out, nor by a transceiver that is gone: its dial is the last it had.
        let base = state.rig_status.clone();
        let at = |hz, connected| RigStatus {
            dial_hz: hz,
            connected,
            ..base.clone()
        };
        let n = state.rig_number;
        state.input(Input::Rig(n, at(7_076_000, true), sent - 1));
        assert_eq!(state.settings.dial_hz, 7_074_000, "told before");
        state.input(Input::Rig(n, at(7_076_000, false), sent));
        assert_eq!(state.settings.dial_hz, 7_074_000, "gone");
        state.input(Input::Rig(n, at(7_075_000, true), sent));
        assert_eq!(state.settings.dial_hz, 7_075_000, "the knob turned");
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-Z's "Pounce": with "Enable Tx" on, nothing goes out until the station in DX Call calls
    /// CQ; then it is called as a double-click calls it, Rx and Tx on its frequency, in the next
    /// period.
    #[test]
    fn pounce_calls_the_station_once_it_calls_cq() {
        let s = Settings {
            automation: Automation::AutoCq,
            ..Settings::default()
        };
        let (mut state, _ev_rx, dir) = ur3pki("engine-pounce", s);
        state.command(EngineCommand::DxCall("K1ABC".into()));
        state.command(EngineCommand::Pounce(true));
        assert_eq!(state.settings.automation, Automation::Manual, "WSJT-Z's");
        state.command(EngineCommand::EnableTx);
        let period = state.timing.period_at(now_ms() as i64);
        let fast = |state: &mut State, decodes| {
            state.decoded(decoder::Output::Fast {
                generation: state.generation,
                period,
                decodes,
            });
        };
        let others = vec![
            decode("CQ W9XYZ EN37", 900.0, -5.0),
            decode("W9XYZ K1ABC -10", 1200.0, -8.0),
        ];
        fast(&mut state, others);
        assert!(state.qso.pounce() && state.tx.is_none(), "nothing yet");
        fast(&mut state, vec![decode("CQ K1ABC FN42", 1234.0, -7.0)]);
        assert!(!state.qso.pounce());
        assert_eq!((state.settings.rx_hz, state.settings.tx_hz), (1234, 1234));
        let run = state.tx.as_ref().expect("a call decided on");
        assert_eq!(
            (run.period, run.text.as_str()),
            (period + 1, "K1ABC UR3PKI KN29")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's `?` is the decoder's: the interfaces and the programs on UDP are told of the
    /// message it marks, and one that took a callsign as known is not marked for that alone.
    #[test]
    fn the_question_mark_is_the_decoders() {
        let (mut state, ev_rx, dir) = ur3pki("engine-question-mark", Settings::default());
        let period = state.timing.period_at(now_ms() as i64);
        let poor = fts_decode::Decode {
            apriori: Some(1),
            low_confidence: true,
            ..decode("CQ K1ABC FN42", 900.0, -22.0)
        };
        let fair = fts_decode::Decode {
            apriori: Some(2),
            ..decode("UR3PKI W9XYZ EN37", 1200.0, -20.0)
        };
        state.decoded(decoder::Output::Fast {
            generation: state.generation,
            period,
            decodes: vec![poor, fair],
        });
        let shown: Vec<(String, Option<u8>, bool)> = ev_rx
            .try_iter()
            .filter_map(|e| match e {
                EngineEvent::Decode(d) => Some((d.text, d.apriori, d.low_confidence)),
                _ => None,
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("CQ K1ABC FN42".to_string(), Some(1), true),
                ("UR3PKI W9XYZ EN37".to_string(), Some(2), false)
            ]
        );
        let on_udp: Vec<bool> = state.recent.iter().map(|r| r.udp.low_confidence).collect();
        assert_eq!(on_udp, [true, false]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A message most likely nobody sent (`fts_core::marks::Doubt`): the interfaces are told why,
    /// the programs on UDP get it as they get WSJT-X's `?`, and auto-call passes its sender by
    /// until the same callsign has sent the same square in another period. A decode that was
    /// given the callsign is no hearing of it.
    #[test]
    fn a_message_nobody_sent_is_doubted_until_it_comes_again() {
        use fts_core::marks::Doubt;
        let cty = "\
Fed. Rep. of Germany:     14:  28:  EU:   51.00:   -10.00:    -1.0:  DL:
    DA,DB,DC,DD,DE,DF,DG,DH,DI,DJ,DK,DL,DM,DN,DO,DP,DQ,DR,Y2,Y3,Y4,Y5,Y6,Y7,Y8,Y9;
United States:            05:  08:  NA:   37.60:    91.87:     5.0:  K:
    AA,AB,AC,AD,AE,AF,AG,AI,AJ,AK,K,N,W;
";
        let s = Settings {
            automation: Automation::AutoCall,
            ..Settings::default()
        };
        let (mut state, ev_rx, dir) = ur3pki("engine-doubt", s);
        fs::write(dir.join(settings::CTY_FILE), cty).unwrap();
        state.load_cty();
        state.command(EngineCommand::EnableTx);
        let told = |state: &State, rx: &mpsc::Receiver<EngineEvent>| {
            let shown: Vec<_> = rx
                .try_iter()
                .filter_map(|e| match e {
                    EngineEvent::Decode(d) => Some((d.text, d.marks.doubt, d.marks.held)),
                    _ => None,
                })
                .collect();
            let on_udp: Vec<bool> = state
                .recent
                .iter()
                .rev()
                .take(shown.len())
                .rev()
                .map(|r| r.udp.low_confidence)
                .collect();
            (shown, on_udp)
        };
        let fast = |state: &mut State, period: i64, decodes: Vec<fts_decode::Decode>| {
            state.decoded(decoder::Output::Fast {
                generation: state.generation,
                period,
                decodes,
            });
        };
        let away = || decode("CQ DL1ABC EN80", 900.0, 3.0);
        let period = state.timing.period_at(now_ms() as i64);

        // Germany is not in Ohio, and the file has no country for ZS6.
        fast(
            &mut state,
            period,
            vec![away(), decode("CQ ZS6ABC KG33", 1200.0, 5.0)],
        );
        assert_eq!(
            told(&state, &ev_rx),
            (
                vec![
                    ("CQ DL1ABC EN80".to_string(), Some(Doubt::Square), true),
                    ("CQ ZS6ABC KG33".to_string(), Some(Doubt::NoCountry), true),
                ],
                vec![true, true]
            )
        );
        assert!(state.qso.partner().is_none(), "neither is called");

        // The background wave of the same period is the same hearing, and a7 two periods later
        // was given the callsign.
        state.decoded(decoder::Output::Background {
            generation: state.generation,
            period,
            decode: away(),
        });
        let listed = fts_decode::Decode {
            apriori: Some(7),
            ..away()
        };
        fast(&mut state, period + 2, vec![listed]);
        let (shown, on_udp) = told(&state, &ev_rx);
        assert!(shown.iter().all(|(_, _, held)| *held), "{shown:?}");
        assert_eq!(on_udp, [true, true]);
        assert!(state.qso.partner().is_none());

        // Heard again: a station away from home. The mark stays, and auto-call calls it.
        fast(&mut state, period + 4, vec![away()]);
        assert_eq!(
            told(&state, &ev_rx),
            (
                vec![("CQ DL1ABC EN80".to_string(), Some(Doubt::Square), false)],
                vec![false]
            )
        );
        let partner = state.qso.partner().map(|p| p.call.clone());
        assert_eq!(partner.as_deref(), Some("DL1ABC"));
        let _ = fs::remove_dir_all(&dir);
    }

    /// A `cty.dat` of three countries.
    const THREE_COUNTRIES: &str = "\
Fed. Rep. of Germany:     14:  28:  EU:   51.00:   -10.00:    -1.0:  DL:
    DA,DB,DC,DD,DE,DF,DG,DH,DI,DJ,DK,DL,DM,DN,DO,DP,DQ,DR,Y2,Y3,Y4,Y5,Y6,Y7,Y8,Y9;
European Russia:          16:  29:  EU:   53.65:   -41.37:    -4.0:  UA:
    R,UA,UB,UC,UD,UE,UF,UG,UH,UI;
United States:            05:  08:  NA:   37.60:    91.87:     5.0:  K:
    AA,AB,AC,AD,AE,AF,AG,AI,AJ,AK,K,N,W;
";

    fn prefixes(countries: &[&str]) -> Vec<String> {
        countries.iter().map(|c| c.to_string()).collect()
    }

    /// The settings of a filter with these countries excluded, the exclusions switched so.
    fn excluding(on: bool, countries: &[&str]) -> settings::Filter {
        settings::Filter {
            exclude: on,
            excluded: prefixes(countries),
            ..settings::Filter::default()
        }
    }

    /// The settings of a hunt for these countries.
    fn hunting(countries: &[&str]) -> settings::Filter {
        settings::Filter {
            hunt: true,
            wanted: prefixes(countries),
            ..settings::Filter::default()
        }
    }

    /// UR3PKI with that `cty.dat` and the country filter set so.
    fn filtering(
        name: &str,
        filter: settings::Filter,
        s: Settings,
    ) -> (State, mpsc::Receiver<EngineEvent>, PathBuf) {
        let (mut state, ev_rx, dir) = ur3pki(name, Settings { filter, ..s });
        fs::write(dir.join(settings::CTY_FILE), THREE_COUNTRIES).unwrap();
        state.load_cty();
        (state, ev_rx, dir)
    }

    fn warnings(rx: &mpsc::Receiver<EngineEvent>) -> Vec<String> {
        let told = rx.try_iter().filter_map(|e| match e {
            EngineEvent::Notice(n) if n.level == Level::Warning => Some(n.text),
            _ => None,
        });
        told.collect()
    }

    /// The ids of the decodes shown since the events were last read.
    fn shown(rx: &mpsc::Receiver<EngineEvent>) -> Vec<(u64, String)> {
        let decodes = rx.try_iter().filter_map(|e| match e {
            EngineEvent::Decode(d) => Some((d.id, d.text)),
            _ => None,
        });
        decodes.collect()
    }

    const RUSSIA_EXCLUDED: &str =
        "the country filter excludes European Russia, and its stations are not worked";

    /// `ALL.TXT` is what the decoder heard, the stations the window hides too: the country filter
    /// is the operator's wish not to work a country, the file the record of the air, which the
    /// recording of the period answers to line by line and is named as its lines begin (the
    /// owner, 2026-12-17). A transmission goes in when it begins; a recording played back adds
    /// nothing.
    #[test]
    fn all_txt_is_what_was_heard_and_sent() {
        let (mut state, ev_rx, dir) = filtering(
            "engine-all-txt",
            excluding(true, &["UA"]),
            Settings::default(),
        );
        let lines = |dir: &Path| {
            let text = fs::read_to_string(dir.join(all_txt::FILE)).unwrap();
            text.lines().map(String::from).collect::<Vec<_>>()
        };
        let period = state.timing.period_at(now_ms() as i64);
        let start = state.timing.start_ms(period);
        let mut poor = decode("CQ K1ABC FN42", 1234.0, -21.0);
        poor.apriori = Some(1);
        poor.low_confidence = true;
        state.decoded(decoder::Output::Fast {
            generation: state.generation,
            period,
            decodes: vec![decode("CQ RA3XYZ KO85", 1500.0, -5.0), poor],
        });
        let shown: Vec<_> = shown(&ev_rx).into_iter().map(|(_, text)| text).collect();
        assert_eq!(shown, ["CQ K1ABC FN42"], "Russia is not shown");
        let dial = 14_074_000;
        let heard = [
            all_txt::rx(
                start,
                dial,
                Mode::Ft8,
                -5,
                0.1,
                1500,
                "CQ RA3XYZ KO85",
                false,
                None,
            ),
            all_txt::rx(
                start,
                dial,
                Mode::Ft8,
                -21,
                0.1,
                1234,
                "CQ K1ABC FN42",
                true,
                Some(1),
            ),
        ];
        assert_eq!(lines(&dir), heard);
        assert_eq!(save::file_name(start), format!("{}.wav", &heard[0][..13]));
        let next = period + 1;
        state.command(EngineCommand::DxCall("K1ABC".into()));
        state.command(EngineCommand::TxFirst(next.rem_euclid(2) == 0));
        state.command(EngineCommand::EnableTx);
        state.slot(next);
        let at = state.timing.start_ms(next) as f64 + 100.0;
        state.tick(at);
        let sent = all_txt::tx(at as i64, dial, Mode::Ft8, 1500, "K1ABC UR3PKI KN29");
        assert_eq!(lines(&dir), [&heard[..], &[sent]].concat());
        state.simulating = true;
        state.decoded(decoder::Output::Fast {
            generation: state.generation,
            period,
            decodes: vec![decode("CQ DL1ABC JO62", 900.0, -3.0)],
        });
        assert_eq!(lines(&dir).len(), 3, "a recording adds nothing");
        state.simulating = false;
        // WSJT-X's "Split ALL.TXT monthly", then "Disable writing of ALL.TXT".
        let mut s = state.settings.clone();
        s.save.all_txt = settings::AllTxt::Monthly;
        state.command(EngineCommand::Settings(Box::new(s.clone())));
        let later = |generation, period| decoder::Output::Fast {
            generation,
            period,
            decodes: vec![decode("CQ DL1ABC JO62", 900.0, -3.0)],
        };
        state.decoded(later(state.generation, period + 2));
        let month = all_txt::file(s.save.all_txt, start).unwrap();
        assert!(month.ends_with("-ALL.TXT") && month.len() == 15, "{month}");
        let text = fs::read_to_string(dir.join(&month)).unwrap();
        assert!(text.ends_with("CQ DL1ABC JO62\n"), "{text}");
        assert_eq!(lines(&dir).len(), 3, "ALL.TXT itself is left");
        s.save.all_txt = settings::AllTxt::Off;
        state.command(EngineCommand::Settings(Box::new(s)));
        state.decoded(later(state.generation, period + 3));
        let after = fs::read_to_string(dir.join(&month)).unwrap();
        assert_eq!(after, text, "nothing is written");
        let _ = fs::remove_dir_all(&dir);
    }

    /// A message the automaton does not read is marked by the station that sent it, when the
    /// message names one: a contest's exchange from an excluded country is not shown (rule 13),
    /// one from another country is shown with it. A form nobody sends is told as a doubt, to the
    /// programs on UDP as WSJT-X's `?` and to `ALL.TXT` with the `?`.
    #[test]
    fn a_message_the_automaton_does_not_read_is_marked_by_its_sender() {
        use fts_core::marks::Doubt;
        let (mut state, ev_rx, dir) = filtering(
            "engine-unread",
            excluding(true, &["UA"]),
            Settings::default(),
        );
        let period = state.timing.period_at(now_ms() as i64);
        let start = state.timing.start_ms(period);
        state.decoded(decoder::Output::Fast {
            generation: state.generation,
            period,
            decodes: vec![
                decode("K1ABC RA3XYZ R KO85", 1500.0, -5.0),
                decode("K1ABC RA3XYZ 579 0013", 1600.0, -5.0),
                decode("K1ABC DL1ABC R JO62", 900.0, -3.0),
                decode("123456789ABCDEF012", 1200.0, -20.0),
            ],
        });
        let told: Vec<_> = ev_rx
            .try_iter()
            .filter_map(|e| match e {
                EngineEvent::Decode(d) => Some((d.text, d.marks.country, d.marks.doubt)),
                _ => None,
            })
            .collect();
        assert_eq!(
            told,
            [
                (
                    "K1ABC DL1ABC R JO62".to_string(),
                    Some("Germany".to_string()),
                    None
                ),
                (
                    "123456789ABCDEF012".to_string(),
                    None,
                    Some(Doubt::Telemetry)
                ),
            ]
        );
        let on_udp: Vec<bool> = state.recent.iter().map(|r| r.udp.low_confidence).collect();
        assert_eq!(on_udp, [false, true]);
        let all_txt = fs::read_to_string(dir.join(all_txt::FILE)).unwrap();
        let telemetry = all_txt::rx(
            start,
            14_074_000,
            Mode::Ft8,
            -20,
            0.1,
            1200,
            "123456789ABCDEF012",
            true,
            None,
        );
        assert_eq!(all_txt.lines().count(), 4, "{all_txt}");
        assert_eq!(all_txt.lines().last(), Some(telemetry.as_str()));
        let _ = fs::remove_dir_all(&dir);
    }

    /// An exclusion is the operator's word on whom the station works as well as on whom it
    /// shows: a callsign of an excluded country is not taken into DX Call, typed or picked, and
    /// the operator is told why.
    #[test]
    fn an_excluded_station_is_not_made_the_partner() {
        let partner = |state: &State| state.qso.partner().map(|p| p.call.clone());
        let (mut state, ev_rx, dir) = filtering(
            "engine-filter-typed",
            excluding(true, &["UA"]),
            Settings::default(),
        );
        state.command(EngineCommand::DxCall(" ra3xyz ".into()));
        assert_eq!(partner(&state), None);
        assert_eq!(warnings(&ev_rx), [format!("RA3XYZ: {RUSSIA_EXCLUDED}")]);
        // Another country's is taken. The excluded one typed over it leaves it there, and the
        // box is told who the partner still is.
        state.command(EngineCommand::DxCall("K1ABC".into()));
        let _ = ev_rx.try_iter().count();
        state.command(EngineCommand::DxCall("UA3/K1ABC".into()));
        assert_eq!(partner(&state).as_deref(), Some("K1ABC"));
        let told: Vec<_> = ev_rx.try_iter().collect();
        let still = |e: &EngineEvent| matches!(e, EngineEvent::Qso(q) if q.partner.as_ref().is_some_and(|p| p.call == "K1ABC"));
        assert!(told.iter().any(still), "{told:?}");
        // Nor is a station of the excluded country that works away from it: by its home
        // callsign it is that country's, in Germany and at sea.
        for call in ["DL/RA3XYZ", "RA3XYZ/MM"] {
            state.command(EngineCommand::DxCall(call.into()));
            assert_eq!(partner(&state).as_deref(), Some("K1ABC"), "{call}");
            assert_eq!(warnings(&ev_rx), [format!("{call}: {RUSSIA_EXCLUDED}")]);
        }
        // An American in Germany is neither.
        state.command(EngineCommand::DxCall("DL/K1ABC".into()));
        assert_eq!(partner(&state).as_deref(), Some("DL/K1ABC"));
        assert!(warnings(&ev_rx).is_empty());
        // A station `cty.dat` cannot place is of no excluded country, and an empty box ends the
        // QSO as ever.
        state.command(EngineCommand::DxCall("ZS6ABC".into()));
        assert_eq!(partner(&state).as_deref(), Some("ZS6ABC"));
        state.command(EngineCommand::DxCall(String::new()));
        assert_eq!(partner(&state), None);
        assert!(warnings(&ev_rx).is_empty());
        let _ = fs::remove_dir_all(&dir);

        // A decode shown while the exclusions were off is not picked once they are on: by a
        // double-click, or by a server's Reply, which comes the same way.
        let (mut state, ev_rx, dir) = filtering(
            "engine-filter-picked",
            excluding(false, &["UA"]),
            Settings::default(),
        );
        let period = state.timing.period_at(now_ms() as i64);
        let decodes = ["CQ RA3XYZ KO85", "CQ K1ABC FN42"].map(|t| decode(t, 1200.0, -5.0));
        state.decoded(decoder::Output::Fast {
            generation: state.generation,
            period,
            decodes: decodes.into(),
        });
        let shown = shown(&ev_rx);
        assert_eq!(shown.len(), 2);
        let mut s = state.settings.clone();
        s.filter.exclude = true;
        state.command(EngineCommand::Settings(Box::new(s)));
        state.command(EngineCommand::Call(shown[0].0));
        assert_eq!(partner(&state), None);
        assert_eq!(warnings(&ev_rx), [format!("RA3XYZ: {RUSSIA_EXCLUDED}")]);
        state.command(EngineCommand::Call(shown[1].0));
        assert_eq!(partner(&state).as_deref(), Some("K1ABC"));
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's "Double-click on call sets Tx enable", on by default: the operator's double-click
    /// on a decode, or on a station of the queue, allows transmitting, as "Enable Tx" does; with
    /// it off neither does, and a server's Reply never does (rule 5).
    #[test]
    fn a_double_click_on_a_call_allows_transmitting() {
        let mut s = Settings::default();
        s.udp.accept_requests = true;
        let (mut state, ev_rx, dir) =
            filtering("engine-quick-call", excluding(false, &[]), s.clone());
        assert!(state.settings.quick_call);
        let partner = |state: &State| state.qso.partner().map(|p| p.call.clone());
        let period = state.timing.period_at(now_ms() as i64);
        let decodes = ["CQ K1ABC FN42", "UR3PKI DL2XYZ JO62"].map(|t| decode(t, 1200.0, -5.0));
        state.decoded(decoder::Output::Fast {
            generation: state.generation,
            period,
            decodes: decodes.into(),
        });
        let shown = shown(&ev_rx);
        // A server's Reply to the CQ picks the station as a double-click does, and no more.
        let udp = state.recent.iter().find(|r| r.event.id == shown[0].0);
        let udp = udp.unwrap().udp.clone();
        state.udp_request(wsjtx_udp::Incoming::Reply {
            time_ms: udp.time_ms,
            snr: udp.snr,
            dt: udp.dt,
            df: udp.df,
            mode: udp.mode.clone(),
            message: udp.message,
            low_confidence: false,
            modifiers: 0,
        });
        assert_eq!(partner(&state).as_deref(), Some("K1ABC"));
        assert!(!state.qso.tx_enabled());
        // The operator's double-click on the decode.
        state.command(EngineCommand::Call(shown[0].0));
        assert!(state.qso.tx_enabled());
        state.command(EngineCommand::HaltTx);
        // A double-click on the station calling us in the queue.
        state.command(EngineCommand::Caller("DL2XYZ".into()));
        assert_eq!(partner(&state).as_deref(), Some("DL2XYZ"));
        assert!(state.qso.tx_enabled());
        state.command(EngineCommand::HaltTx);
        // With the box off, the double-click picks the station only.
        s.quick_call = false;
        state.command(EngineCommand::Settings(Box::new(Settings {
            filter: state.settings.filter.clone(),
            ..s
        })));
        state.command(EngineCommand::Call(shown[0].0));
        assert_eq!(partner(&state).as_deref(), Some("K1ABC"));
        assert!(!state.qso.tx_enabled());
        let _ = fs::remove_dir_all(&dir);
    }

    /// The exclusions switched on while a QSO with a station of an excluded country is under
    /// way end that QSO: the transmission stops, the partner goes, and so does the permission to
    /// transmit.
    #[test]
    fn an_exclusion_set_in_the_middle_of_a_qso_ends_it() {
        let (mut state, ev_rx, dir) = filtering(
            "engine-filter-qso",
            excluding(false, &["UA"]),
            Settings::default(),
        );
        let period = state.timing.period_at(now_ms() as i64) + 1;
        state.command(EngineCommand::DxCall("RA3XYZ".into()));
        state.command(EngineCommand::TxFirst(period.rem_euclid(2) == 0));
        state.command(EngineCommand::EnableTx);
        state.slot(period);
        assert_eq!(state.tx.as_ref().unwrap().text, "RA3XYZ UR3PKI KN29");
        let _ = ev_rx.try_iter().count();
        let mut s = state.settings.clone();
        s.filter.exclude = true;
        state.command(EngineCommand::Settings(Box::new(s)));
        assert!(state.tx.is_none(), "the transmission is off");
        assert!(state.qso.partner().is_none() && !state.qso.tx_enabled());
        assert_eq!(warnings(&ev_rx), [format!("RA3XYZ: {RUSSIA_EXCLUDED}")]);
        // With the permission given again it is the CQ that goes.
        state.command(EngineCommand::EnableTx);
        state.slot(period + 2);
        assert_eq!(state.tx.as_ref().unwrap().text, "CQ UR3PKI KN29");
        let _ = fs::remove_dir_all(&dir);
    }

    /// The exclusions switched on while stations of an excluded country wait to be answered, one
    /// at home and one in Germany, excluded by its home callsign: both are gone from the queue
    /// of callers, the automaton does not answer the calls it heard while the country was let
    /// through, and "Next" takes neither (rule 13).
    #[test]
    fn an_exclusion_takes_its_stations_out_of_the_queue() {
        let s = Settings {
            automation: Automation::AutoCq,
            ..Settings::default()
        };
        let (mut state, ev_rx, dir) =
            filtering("engine-filter-queue", excluding(false, &["UA"]), s);
        let period = state.timing.period_at(now_ms() as i64);
        state.command(EngineCommand::TxFirst((period + 1).rem_euclid(2) == 0));
        let calls = ["UR3PKI RA3XYZ KO85", "<UR3PKI> DL/UA1ABC"];
        state.decoded(decoder::Output::Fast {
            generation: state.generation,
            period,
            decodes: calls.map(|text| decode(text, 1500.0, -5.0)).into(),
        });
        assert_eq!(state.qso.callers().len(), 2);
        let mut s = state.settings.clone();
        s.filter.exclude = true;
        state.command(EngineCommand::Settings(Box::new(s)));
        assert!(state.qso.callers().is_empty(), "gone from the queue");
        let _ = ev_rx.try_iter().count();
        // The calls came in the latest period: the automaton would answer one now.
        state.command(EngineCommand::EnableTx);
        state.slot(period + 1);
        assert_eq!(state.tx.as_ref().unwrap().text, "CQ UR3PKI KN29");
        assert!(state.qso.partner().is_none() && state.qso.tx_enabled());
        assert!(warnings(&ev_rx).is_empty());
        // "Next" on a row of the queue that an interface still shows.
        for call in ["RA3XYZ", "DL/UA1ABC"] {
            state.command(EngineCommand::Caller(call.into()));
            assert!(state.qso.partner().is_none(), "{call}");
            assert_eq!(warnings(&ev_rx), [format!("{call}: {RUSSIA_EXCLUDED}")]);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// A hunt switched on while a station it hides waits to be answered: the station is gone
    /// from the queue and the automaton does not answer it, as it starts nothing with a station
    /// a hunt hides. Nothing forbids it: the operator still takes it by DX Call.
    #[test]
    fn a_hunt_takes_the_stations_it_hides_out_of_the_queue() {
        let s = Settings {
            automation: Automation::AutoCq,
            ..Settings::default()
        };
        let off = settings::Filter::default();
        let (mut state, ev_rx, dir) = filtering("engine-hunt-queue", off, s);
        let period = state.timing.period_at(now_ms() as i64);
        state.command(EngineCommand::TxFirst((period + 1).rem_euclid(2) == 0));
        state.decoded(decoder::Output::Fast {
            generation: state.generation,
            period,
            decodes: vec![decode("UR3PKI K1ABC FN42", 1500.0, -5.0)],
        });
        assert_eq!(state.qso.callers().len(), 1);
        let mut s = state.settings.clone();
        s.filter = hunting(&["UA"]);
        state.command(EngineCommand::Settings(Box::new(s)));
        assert!(state.qso.callers().is_empty(), "gone from the queue");
        state.command(EngineCommand::EnableTx);
        state.slot(period + 1);
        assert_eq!(state.tx.as_ref().unwrap().text, "CQ UR3PKI KN29");
        state.command(EngineCommand::DxCall("K1ABC".into()));
        let partner = state.qso.partner().map(|p| p.call.as_str());
        assert_eq!(partner, Some("K1ABC"));
        assert!(warnings(&ev_rx).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    /// A hunt and the continents only hide. Switched on in the middle of a QSO with a station
    /// they hide, they leave it: the transmission goes on, what the partner sends is shown and
    /// moves the QSO on, and the operator may take such a station by hand. Every other station
    /// they hide is not shown.
    #[test]
    fn a_hunt_and_the_continents_end_no_qso_and_forbid_no_station() {
        let asia = settings::Filter {
            continents: vec![settings::Continent::Asia],
            ..settings::Filter::default()
        };
        for (name, filter) in [("hunt", hunting(&["UA"])), ("continents", asia)] {
            let name = format!("engine-filter-soft-{name}");
            let off = settings::Filter::default();
            let (mut state, ev_rx, dir) = filtering(&name, off, Settings::default());
            let period = state.timing.period_at(now_ms() as i64) + 1;
            state.command(EngineCommand::DxCall("K1ABC".into()));
            state.command(EngineCommand::TxFirst(period.rem_euclid(2) == 0));
            state.command(EngineCommand::EnableTx);
            state.slot(period);
            let mut s = state.settings.clone();
            s.filter = filter;
            state.command(EngineCommand::Settings(Box::new(s)));
            assert_eq!(state.tx.as_ref().unwrap().text, "K1ABC UR3PKI KN29");
            assert!(state.qso.tx_enabled(), "{name}");
            let _ = ev_rx.try_iter().count();
            // The partner's report, and a CQ of its countryman.
            let texts = ["UR3PKI K1ABC -12", "CQ W1AW FN31"];
            state.decoded(decoder::Output::Fast {
                generation: state.generation,
                period: period + 1,
                decodes: texts.map(|t| decode(t, 1200.0, -10.0)).into(),
            });
            let texts: Vec<String> = shown(&ev_rx).into_iter().map(|(_, text)| text).collect();
            assert_eq!(texts, ["UR3PKI K1ABC -12"], "{name}");
            assert_eq!(state.hidden, 1, "{name}");
            state.slot(period + 2);
            assert_eq!(state.tx.as_ref().unwrap().text, "K1ABC UR3PKI R-10");
            // Another station they hide, by the operator's hand.
            state.command(EngineCommand::DxCall("DL1ABC".into()));
            let partner = state.qso.partner().map(|p| p.call.as_str());
            assert_eq!(partner, Some("DL1ABC"), "{name}");
            assert!(warnings(&ev_rx).is_empty(), "{name}");
            let _ = fs::remove_dir_all(&dir);
        }
    }

    /// WSJT-Z's "Pounce" waits for the station the operator named. One that a hunt hides is
    /// called once it calls CQ, as any station the operator takes by hand. One of an excluded
    /// country cannot be named, so nothing waits for it and its CQ calls nobody.
    #[test]
    fn pounce_calls_a_station_a_hunt_hides_and_none_that_is_excluded() {
        for (name, filter, called) in [
            ("hunt", hunting(&["UA"]), true),
            ("excluded", excluding(true, &["K"]), false),
        ] {
            let name = format!("engine-filter-pounce-{name}");
            let (mut state, ev_rx, dir) = filtering(&name, filter, Settings::default());
            state.command(EngineCommand::DxCall("K1ABC".into()));
            state.command(EngineCommand::Pounce(true));
            state.command(EngineCommand::EnableTx);
            let _ = ev_rx.try_iter().count();
            let period = state.timing.period_at(now_ms() as i64);
            state.decoded(decoder::Output::Fast {
                generation: state.generation,
                period,
                decodes: vec![decode("CQ K1ABC FN42", 1234.0, -7.0)],
            });
            let texts: Vec<String> = shown(&ev_rx).into_iter().map(|(_, text)| text).collect();
            let sent = state.tx.as_ref().map(|run| run.text.as_str());
            if called {
                assert_eq!(texts, ["CQ K1ABC FN42"], "{name}");
                assert_eq!(sent, Some("K1ABC UR3PKI KN29"), "{name}");
            } else {
                assert!(state.qso.partner().is_none(), "{name}");
                assert!(texts.is_empty(), "{name}");
                assert_eq!(sent, None, "{name}");
            }
            let _ = fs::remove_dir_all(&dir);
        }
    }

    /// No message goes out to a station of an excluded country, whoever wrote it: a text of the
    /// operator's own, in whichever form it names the station, is stopped where it would become
    /// sound, and "Enable Tx" goes off.
    #[test]
    fn no_message_goes_out_to_an_excluded_station() {
        let (mut state, ev_rx, dir) = filtering(
            "engine-filter-gate",
            excluding(true, &["UA"]),
            Settings::default(),
        );
        let mut period = state.timing.period_at(now_ms() as i64) + 1;
        state.command(EngineCommand::TxFirst(period.rem_euclid(2) == 0));
        for (text, goes) in [
            ("RA3XYZ UR3PKI KN29", false),
            ("RA3XYZ UR3PKI R-10", false),
            ("RA3XYZ UR3PKI RR73", false),
            ("<UA3/K1ABC> UR3PKI KN29", false),
            // By its home callsign: a station of the excluded country in Germany, and at sea.
            ("<DL/RA3XYZ> UR3PKI KN29", false),
            ("DL/RA3XYZ <UR3PKI> RR73", false),
            ("RA3XYZ/MM <UR3PKI> 73", false),
            ("<DL/K1ABC> UR3PKI KN29", true),
            ("K1ABC RR73; RA3XYZ <UR3PKI> -08", false),
            ("RA3XYZ UR3PKI 1D EMA", false),
            ("K1ABC UR3PKI KN29", true),
            // Free text is to nobody, whatever it says.
            ("TNX RA3XYZ 73", true),
        ] {
            state.command(EngineCommand::Message {
                tx: Tx::Tx5,
                text: text.into(),
            });
            state.command(EngineCommand::Select(Tx::Tx5));
            state.command(EngineCommand::EnableTx);
            let _ = ev_rx.try_iter().count();
            state.slot(period);
            let sent = state.tx.as_ref().map(|r| r.text.as_str());
            assert_eq!(sent, goes.then_some(text), "{text}");
            assert_eq!(state.qso.tx_enabled(), goes, "{text}");
            assert_eq!(warnings(&ev_rx).len(), usize::from(!goes), "{text}");
            state.command(EngineCommand::HaltTx);
            period += 2;
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// The whole way from the decoder to the transmitter. A station the filter hides sends what
    /// it likes, wherever in an exchange it belongs: a call, a report with no call before it, a
    /// roger, an RR73 or a 73 out of nowhere, a sign-off to another, a Fox's message. It is not
    /// shown, and in no mode does anything go out to it: whether its country is excluded, or a
    /// hunt or the continents hide it.
    #[test]
    fn whatever_a_hidden_station_sends_nothing_goes_out_to_it() {
        let america = settings::Filter {
            continents: vec![settings::Continent::NorthAmerica],
            ..settings::Filter::default()
        };
        let filters = [excluding(true, &["UA"]), hunting(&["K"]), america];
        let modes = [Automation::Manual, Automation::AutoCq, Automation::AutoCall];
        for (filter, automation) in filters.iter().flat_map(|f| modes.map(|m| (f, m))) {
            let s = Settings {
                automation,
                treat_73: true,
                ..Settings::default()
            };
            let case = format!("{automation:?}, {filter:?}");
            let name = format!("engine-filter-turn-{automation:?}-{}", filter.hunt);
            let name = format!("{name}-{}", filter.continents.len());
            let (mut state, ev_rx, dir) = filtering(&name, filter.clone(), s);
            let mut period = state.timing.period_at(now_ms() as i64);
            let mut hear = |state: &mut State, text: &str| {
                state.command(EngineCommand::HaltTx);
                period += 2;
                state.command(EngineCommand::TxFirst((period + 1).rem_euclid(2) == 0));
                state.command(EngineCommand::EnableTx);
                let _ = ev_rx.try_iter().count();
                state.decoded(decoder::Output::Fast {
                    generation: state.generation,
                    period,
                    decodes: vec![decode(text, 1200.0, -10.0)],
                });
                let shown = !shown(&ev_rx).is_empty();
                (shown, state.tx.as_ref().map(|r| r.text.clone()))
            };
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
                let (shown, sent) = hear(&mut state, text);
                assert!(!shown, "{case}, {text}");
                assert!(
                    sent.as_deref().is_none_or(|t| t == "CQ UR3PKI KN29"),
                    "{case}, {text}: {sent:?}"
                );
                assert!(state.qso.partner().is_none(), "{case}, {text}");
            }
            // The same from a station it lets through is shown and answered.
            let (shown, sent) = hear(&mut state, "UR3PKI K1ABC -12");
            assert!(shown, "{case}");
            assert_eq!(sent.as_deref(), Some("K1ABC UR3PKI R-10"), "{case}");
            let _ = fs::remove_dir_all(&dir);
        }
    }

    /// An excluded country takes its stations with it wherever they work from. `DL/RA3XYZ`, a
    /// station of European Russia in Germany, and `RA3XYZ/MM`, one at sea, are not shown and
    /// call in vain, whatever they send; a German station, and an American in Germany, are
    /// worked as ever.
    #[test]
    fn an_excluded_country_takes_its_stations_away_from_home() {
        for automation in [Automation::Manual, Automation::AutoCq, Automation::AutoCall] {
            let s = Settings {
                automation,
                treat_73: true,
                ..Settings::default()
            };
            let name = format!("engine-filter-home-{automation:?}");
            let (mut state, ev_rx, dir) = filtering(&name, excluding(true, &["UA"]), s);
            let mut period = state.timing.period_at(now_ms() as i64);
            let mut hear = |state: &mut State, text: &str| {
                state.command(EngineCommand::HaltTx);
                period += 2;
                state.command(EngineCommand::TxFirst((period + 1).rem_euclid(2) == 0));
                state.command(EngineCommand::EnableTx);
                let _ = ev_rx.try_iter().count();
                state.decoded(decoder::Output::Fast {
                    generation: state.generation,
                    period,
                    decodes: vec![decode(text, 1200.0, -10.0)],
                });
                let shown = !shown(&ev_rx).is_empty();
                (shown, state.tx.as_ref().map(|r| r.text.clone()))
            };
            for text in [
                "CQ DL/RA3XYZ",
                "<UR3PKI> DL/RA3XYZ",
                "UR3PKI <DL/RA3XYZ> -12",
                "UR3PKI <DL/RA3XYZ> R-12",
                "<UR3PKI> DL/RA3XYZ RR73",
                "<UR3PKI> DL/RA3XYZ 73",
                "<K1ABC> DL/RA3XYZ RR73",
                "CQ RA3XYZ/MM",
                "<UR3PKI> RA3XYZ/MM",
            ] {
                let (shown, sent) = hear(&mut state, text);
                assert!(!shown, "{automation:?}, {text}");
                assert!(
                    sent.as_deref().is_none_or(|t| t == "CQ UR3PKI KN29"),
                    "{automation:?}, {text}: {sent:?}"
                );
                assert!(state.qso.partner().is_none(), "{automation:?}, {text}");
            }
            // An American in Germany that calls is shown and answered.
            let (shown, sent) = hear(&mut state, "<UR3PKI> DL/K1ABC");
            assert!(shown, "{automation:?}");
            let partner = state.qso.partner().map(|p| p.call.as_str());
            assert_eq!(partner, Some("DL/K1ABC"), "{automation:?}: {sent:?}");
            let _ = fs::remove_dir_all(&dir);
        }
    }

    /// The interfaces are told the countries of `cty.dat`, by name, for the filter's lists; and
    /// a filter that is on with no `cty.dat` to go by is a warning, as it then excludes nothing.
    /// A country the settings bring on both lists is left on one.
    #[test]
    fn the_countries_of_cty_dat_are_told_for_the_filters_lists() {
        let (mut state, ev_rx, dir) = filtering(
            "engine-countries",
            excluding(true, &["UA"]),
            Settings::default(),
        );
        let _ = ev_rx.try_iter().count();
        state.countries();
        state.warn_filter();
        let told: Vec<_> = ev_rx.try_iter().collect();
        let country = |name: &str, prefix: &str| Country {
            name: name.into(),
            prefix: prefix.into(),
        };
        assert_eq!(
            told,
            [EngineEvent::Countries(vec![
                country("European Russia", "UA"),
                country("Fed. Rep. of Germany", "DL"),
                country("United States", "K"),
            ])],
            "by name, and nothing to warn of"
        );
        let mut s = state.settings.clone();
        s.filter.wanted = prefixes(&["K", "UA"]);
        state.command(EngineCommand::Settings(Box::new(s)));
        assert_eq!(state.settings.filter.excluded, ["UA"]);
        assert_eq!(state.settings.filter.wanted, ["K"]);
        let _ = ev_rx.try_iter().count();
        // A `cty.dat` the settings name, which is not there: no countries, and the exclusions
        // that are on exclude nothing. A hunt hides everything then.
        let mut s = state.settings.clone();
        s.cty_file = Some(dir.join("none.dat"));
        state.command(EngineCommand::Settings(Box::new(s)));
        let told: Vec<_> = ev_rx.try_iter().collect();
        assert!(
            told.contains(&EngineEvent::Countries(Vec::new())),
            "{told:?}"
        );
        let warned = |told: &[EngineEvent], end: &str| {
            let ends = |e: &EngineEvent| matches!(e, EngineEvent::Notice(n) if n.level == Level::Warning && n.text.ends_with(end));
            told.iter().any(ends)
        };
        assert!(warned(&told, ": no station is excluded"), "{told:?}");
        let mut s = state.settings.clone();
        s.filter.hunt = true;
        state.command(EngineCommand::Settings(Box::new(s)));
        let told: Vec<_> = ev_rx.try_iter().collect();
        let all = ": every station is hidden, and none is excluded";
        assert!(warned(&told, all), "{told:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's "Blank line between decoding periods", and its line "with time stamp".
    #[test]
    fn the_line_between_periods_is_wsjtxs() {
        // The first QSO's period: 2026-12-04 19:41:00 UTC.
        let start = 1_796_413_260_000;
        let stamped = settings::Display::default();
        assert_eq!(
            separator(&stamped, start, "40m", Mode::Ft8).as_deref(),
            Some("------ 2026-12-04 - 19:41:00 UTC - 40m - FT8 ------")
        );
        let plain = settings::Display {
            blank_line_time: false,
            ..stamped
        };
        assert_eq!(
            separator(&plain, start, "40m", Mode::Ft4).as_deref(),
            Some("------------------------------------ 40m")
        );
        // Out of the bands.
        assert_eq!(
            separator(&plain, start, "", Mode::Ft8),
            Some("-".repeat(40))
        );
        let off = settings::Display {
            blank_line: false,
            ..stamped
        };
        assert_eq!(separator(&off, start, "40m", Mode::Ft8), None);
    }

    /// The line goes before the first decode Band Activity shows of a period: not before a station
    /// it leaves out, not again for the period's late decodes; none once the box is off.
    #[test]
    fn band_activity_has_a_line_before_each_period() {
        let mut s = Settings {
            dial_hz: 7_074_000,
            ..Settings::default()
        };
        s.ignore.permanent = IgnoreList::new(["W1AW"]);
        let (mut state, ev_rx, dir) = ur3pki("engine-separator", s);
        let lines = |rx: &mpsc::Receiver<EngineEvent>| {
            rx.try_iter()
                .filter_map(|e| match e {
                    EngineEvent::Decode(d) => Some(d.separator),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let heard = |state: &mut State, period: i64, texts: &[&str]| {
            state.decoded(decoder::Output::Fast {
                generation: state.generation,
                period,
                decodes: texts.iter().map(|t| decode(t, 1500.0, -5.0)).collect(),
            });
        };
        let period = state.timing.period_at(now_ms() as i64);
        let start = state.timing.start_ms(period);
        let line = separator(&state.settings.display, start, "40m", Mode::Ft8);
        assert!(
            line.as_ref()
                .is_some_and(|l| l.ends_with(" UTC - 40m - FT8 ------"))
        );
        let _ = lines(&ev_rx);
        heard(
            &mut state,
            period,
            &["CQ W1AW FN31", "CQ K1ABC FN42", "CQ DL1ABC JO62"],
        );
        assert_eq!(lines(&ev_rx), [None, line, None], "W1AW is not shown");
        state.decoded(decoder::Output::Background {
            generation: state.generation,
            period,
            decode: decode("CQ JA1XYZ PM95", 900.0, -15.0),
        });
        assert_eq!(lines(&ev_rx), [None], "a late decode of the same period");
        heard(&mut state, period + 1, &["CQ K1ABC FN42", "CQ DL1ABC JO62"]);
        let next = lines(&ev_rx);
        assert!(next[0].is_some() && next[1].is_none(), "{next:?}");
        let mut s = state.settings.clone();
        s.display.blank_line = false;
        state.command(EngineCommand::Settings(Box::new(s)));
        let _ = lines(&ev_rx);
        heard(&mut state, period + 2, &["CQ K1ABC FN42"]);
        assert_eq!(lines(&ev_rx), [None]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A second interface on the same engine, the window's web page: it has every event first,
    /// in order, and the window has them after it. A waterfall line counts as waiting until the
    /// window takes it, so that the engine still leaves lines out for a window that takes none.
    #[test]
    fn a_second_interface_has_the_events_too() {
        let (tx, rx) = mpsc::channel();
        let spectrum = Arc::new(AtomicUsize::new(0));
        let events = Events {
            tx,
            spectrum: spectrum.clone(),
        };
        let (seen_tx, seen) = mpsc::channel();
        let window = EngineEvents {
            rx,
            spectrum: spectrum.clone(),
        }
        .tee(move |e| {
            let _ = seen_tx.send(e.clone());
        })
        .unwrap();
        events.send(EngineEvent::Hidden(1));
        events.spectrum(SpectrumRow {
            hz_per_bin: 1.0,
            bins: vec![1, 2],
            ..SpectrumRow::default()
        });
        events.send(EngineEvent::Hidden(2));
        let wait = Duration::from_secs(10);
        let first: Vec<_> = (0..3).map(|_| seen.recv_timeout(wait).unwrap()).collect();
        assert_eq!(first[0], EngineEvent::Hidden(1));
        assert!(matches!(first[1], EngineEvent::Spectrum(_)));
        assert_eq!(first[2], EngineEvent::Hidden(2));
        assert_eq!(
            spectrum.load(Ordering::Relaxed),
            1,
            "until the window takes it"
        );
        assert_eq!(window.recv_timeout(wait), Some(EngineEvent::Hidden(1)));
        assert!(matches!(
            window.recv_timeout(wait),
            Some(EngineEvent::Spectrum(_))
        ));
        assert_eq!(spectrum.load(Ordering::Relaxed), 0);
        assert_eq!(window.recv_timeout(wait), Some(EngineEvent::Hidden(2)));
        drop(events);
        assert_eq!(window.recv_timeout(wait), None, "the engine ended");
    }

    /// What the program outside the engine tells the operator goes to every interface as the
    /// engine's own notice; a page cannot send it.
    #[test]
    fn a_notice_from_outside_the_engine_goes_to_every_interface() {
        let (mut state, ev_rx, dir) = ur3pki("engine-notice", Settings::default());
        let _ = ev_rx.try_iter().count();
        let notice = Notice {
            level: Level::Info,
            text: "The page is open to the local network".into(),
        };
        state.command(EngineCommand::Notice(notice.clone()));
        let said: Vec<_> = ev_rx.try_iter().collect();
        assert_eq!(said, [EngineEvent::Notice(notice)]);
        let from_a_page = r#"{"notice":{"level":"info","text":"x"}}"#;
        assert!(serde_json::from_str::<EngineCommand>(from_a_page).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    /// The number of a line in Band Activity, the owner's: from 1 in each period, the late
    /// decodes of a period going on from its fast ones, and for the lines Band Activity shows
    /// alone.
    #[test]
    fn band_activity_numbers_the_lines_of_each_period() {
        let mut s = Settings {
            dial_hz: 7_074_000,
            ..Settings::default()
        };
        s.ignore.permanent = IgnoreList::new(["W1AW"]);
        let (mut state, ev_rx, dir) = ur3pki("engine-numbers", s);
        let numbers = |rx: &mpsc::Receiver<EngineEvent>| {
            rx.try_iter()
                .filter_map(|e| match e {
                    EngineEvent::Decode(d) => Some(d.number),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let heard = |state: &mut State, period: i64, texts: &[&str]| {
            state.decoded(decoder::Output::Fast {
                generation: state.generation,
                period,
                decodes: texts.iter().map(|t| decode(t, 1500.0, -5.0)).collect(),
            });
        };
        let period = state.timing.period_at(now_ms() as i64);
        let _ = numbers(&ev_rx);
        heard(
            &mut state,
            period,
            &["CQ K1ABC FN42", "CQ W1AW FN31", "CQ DL1ABC JO62"],
        );
        let first = numbers(&ev_rx);
        assert_eq!(first, [Some(1), None, Some(2)], "W1AW is not shown");
        state.decoded(decoder::Output::Background {
            generation: state.generation,
            period,
            decode: decode("CQ JA1XYZ PM95", 900.0, -15.0),
        });
        assert_eq!(
            numbers(&ev_rx),
            [Some(3)],
            "a late decode of the same period"
        );
        heard(&mut state, period + 1, &["CQ K1ABC FN42", "CQ DL1ABC JO62"]);
        assert_eq!(numbers(&ev_rx), [Some(1), Some(2)], "the next period");
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's "CQ only": Band Activity keeps CQ and QRZ, the messages that sign off while
    /// "Highlight also messages with 73 or RR73" is on ("CQ/73"), and with WSJT-Z what calls me.
    /// Rx Frequency keeps its own; a Hound has no such box. The line between periods goes before
    /// the first decode left.
    #[test]
    fn cq_only_leaves_cqs_and_what_calls_me() {
        let s = Settings {
            cq_only: true,
            dial_hz: 7_074_000,
            ..Settings::default()
        };
        let (mut state, ev_rx, dir) = ur3pki("engine-cq-only", s);
        let texts = [
            "K1ABC DL1ABC -10",
            "CQ K1ABC FN42",
            "QRZ W1AW",
            "K1ABC DL1ABC RR73",
            "W9XYZ OH3NIV 73",
            "UR3PKI K1ABC -12",
            "TNX 73 GL",
        ];
        let mut period = state.timing.period_at(now_ms() as i64);
        let mut heard = |state: &mut State| {
            let _ = ev_rx.try_iter().count();
            let decodes = (texts.iter().enumerate())
                .map(|(i, t)| decode(t, 1500.0 + 100.0 * i as f32, -5.0))
                .collect();
            state.decoded(decoder::Output::Fast {
                generation: state.generation,
                period,
                decodes,
            });
            period += 1;
            ev_rx
                .try_iter()
                .filter_map(|e| match e {
                    EngineEvent::Decode(d) => Some(d),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let decodes = heard(&mut state);
        let shown: Vec<_> = decodes.iter().map(|d| d.band_activity).collect();
        assert_eq!(shown, [false, true, true, true, true, true, false]);
        assert!(
            decodes[0].rx_window,
            "Rx Frequency shows what is at its frequency"
        );
        let lines: Vec<_> = decodes.iter().map(|d| d.separator.is_some()).collect();
        assert_eq!(lines, [false, true, false, false, false, false, false]);

        let mut s = state.settings.clone();
        s.highlighting.also_73 = false;
        state.command(EngineCommand::Settings(Box::new(s)));
        let shown: Vec<_> = heard(&mut state).iter().map(|d| d.band_activity).collect();
        assert_eq!(
            shown,
            [false, true, true, false, false, true, false],
            "CQ only"
        );

        // WSJT-Z's "Treat 73's as CQ": the 73s are back, the Tx frequency held, auto-call told.
        assert!(!state.settings.hold_tx);
        let mut s = state.settings.clone();
        s.treat_73 = true;
        state.command(EngineCommand::Settings(Box::new(s)));
        assert!(state.settings.hold_tx && state.qso.settings().treat_73);
        let shown: Vec<_> = heard(&mut state).iter().map(|d| d.band_activity).collect();
        assert_eq!(shown, [false, true, true, true, true, true, false], "CQ/73");

        let mut s = state.settings.clone();
        s.hound = true;
        state.command(EngineCommand::Settings(Box::new(s)));
        assert!(heard(&mut state).iter().all(|d| d.band_activity), "a Hound");
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-Z's filtering: Band Activity leaves a station filtered out, and Auto Call does not
    /// call it. The partner and one who calls me are let be, the latter unless "Apply filtering
    /// to stations calling us".
    #[test]
    fn wsjt_z_filtering_leaves_stations_out() {
        let mut s = Settings {
            automation: Automation::AutoCall,
            ..Settings::default()
        };
        s.filtering.min_db = -10;
        let (mut state, ev_rx, _dir) = ur3pki("engine-filtering", s);
        let told = |rx: &mpsc::Receiver<EngineEvent>| {
            let decodes = rx.try_iter().filter_map(|e| match e {
                EngineEvent::Decode(d) => Some((d.marks.filtered, d.band_activity)),
                _ => None,
            });
            decodes.collect::<Vec<_>>()
        };
        state.command(EngineCommand::EnableTx);
        let period = state.timing.period_at(now_ms() as i64);
        state.decoded(decoder::Output::Fast {
            generation: state.generation,
            period,
            decodes: vec![
                decode("CQ W9XYZ EN52", 900.0, -15.0),
                decode("CQ DL1ABC JO62", 1200.0, -5.0),
            ],
        });
        assert_eq!(told(&ev_rx), [(true, false), (false, true)]);
        let partner = state.qso.partner().map(|p| p.call.clone());
        assert_eq!(partner.as_deref(), Some("DL1ABC"), "W9XYZ is filtered");
        let heard = |state: &mut State, p: i64| {
            state.decoded(decoder::Output::Fast {
                generation: state.generation,
                period: p,
                decodes: vec![
                    decode("UR3PKI DL1ABC -12", 1200.0, -15.0),
                    decode("UR3PKI W1AW FN31", 900.0, -15.0),
                    decode("K1ABC W9XYZ -10", 600.0, -15.0),
                ],
            });
        };
        heard(&mut state, period + 2);
        assert_eq!(told(&ev_rx), [(false, true), (false, true), (true, false)]);
        let mut s = state.settings.clone();
        s.filtering.callers = true;
        state.command(EngineCommand::Settings(Box::new(s)));
        heard(&mut state, period + 4);
        assert_eq!(told(&ev_rx), [(false, true), (true, true), (true, false)]);
    }

    /// The audio alerts: the fork's sounds once each a period, none for an ignored station;
    /// WSJT-Z's beep and the head of its log once a period, its lines for each CQ it takes; the
    /// fork's "Test" at once. Nothing is played on the speaker of the computer the tests run on.
    /// The panel "Heard by": PSK Reporter's reports of this station, with the transmission each
    /// heard, and the stations that answered it on the air; an excluded country's in neither.
    /// PSK Reporter is asked only with the box ticked, and not before five
    /// minutes after a transmission.
    #[test]
    fn the_panel_heard_by_shows_who_hears_this_station() {
        let (mut state, ev_rx, dir) = filtering(
            "engine-heard-by",
            excluding(true, &["UA"]),
            Settings {
                dial_hz: 14_074_000,
                ..Settings::default()
            },
        );
        let period = state.timing.period_at(now_ms() as i64);
        let start = state.timing.start_ms(period);
        state.transmitted(period, 1500);
        state.ask_heard_by();
        assert!(state.fetcher.is_none(), "the box is not ticked");
        state.settings.psk_reporter.heard_by = true;
        state.ask_heard_by();
        assert!(state.fetcher.is_none(), "not before five minutes on");

        let report = |call: &str, grid: &str, hz: u64, snr: i32| {
            format!(
                r#"<receptionReport receiverCallsign="{call}" receiverLocator="{grid}" frequency="{hz}" flowStartSeconds="{}" mode="FT8" sNR="{snr}" />"#,
                start / 1000 + 14
            )
        };
        let xml = format!(
            "<receptionReports>\n<lastSequenceNumber value=\"9\"/>\n{}\n{}\n{}\n</receptionReports>",
            report("DL1ABC", "JO62qm", 14_075_503, -12),
            report("UA3XYZ", "KO85", 14_075_501, -3),
            report("K1ABC", "FN42", 7_075_500, -20),
        );
        state.psk_heard(heard_by::read(&xml));
        assert_eq!(state.asking.seq, Some(9));
        let air = |text: &str| Message::parse(text).unwrap();
        state.heard_on_air(&air("UR3PKI W1XYZ R-07"), start + 15_000, None, "UR3PKI");
        state.heard_on_air(&air("UR3PKI UA3XYZ -05"), start + 15_000, None, "UR3PKI");
        let last = ev_rx
            .try_iter()
            .filter_map(|e| match e {
                EngineEvent::HeardBy(h) => Some(h),
                _ => None,
            })
            .last()
            .unwrap();
        let mut lines: Vec<_> = last
            .stations
            .iter()
            .map(|s| {
                (
                    s.call.as_str(),
                    s.band.as_str(),
                    s.snr,
                    s.tx_hz,
                    s.via,
                    s.country.as_deref(),
                )
            })
            .collect();
        lines.sort_by_key(|l| l.0);
        assert_eq!(
            lines,
            [
                (
                    "DL1ABC",
                    "20m",
                    Some(-12),
                    Some(1500),
                    HeardVia::PskReporter,
                    Some("Germany")
                ),
                (
                    "K1ABC",
                    "40m",
                    Some(-20),
                    None,
                    HeardVia::PskReporter,
                    Some("U.S.A.")
                ),
                (
                    "W1XYZ",
                    "20m",
                    Some(-7),
                    Some(1500),
                    HeardVia::Air,
                    Some("U.S.A.")
                ),
            ]
        );
        let dl = &last.stations.iter().find(|s| s.call == "DL1ABC").unwrap();
        assert_eq!(
            (dl.grid.as_str(), dl.flag.as_deref()),
            ("JO62qm", Some("de"))
        );
        assert!(
            dl.km.is_some_and(|km| (850..900).contains(&km)),
            "{:?}",
            dl.km
        );
        assert_eq!(last.countries, 2);
        assert_eq!(last.farthest.as_ref().map(|f| f.0.as_str()), Some("K1ABC"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn audio_alerts_sound_once_a_period() {
        let mut s = Settings::default();
        s.alerts.enabled = true;
        s.alerts.sounds = [Sound::MyCall, Sound::Cq, Sound::Dxcc].into();
        s.alerts.custom = vec!["DL".into()];
        s.ignore.permanent = IgnoreList::new(["W1AW"]);
        let filter = settings::Filter::default();
        let (mut state, ev_rx, _dir) = filtering("engine-alerts", filter, s);
        let _ = ev_rx.try_iter().count();
        let told = |rx: &mpsc::Receiver<EngineEvent>| {
            let (mut sounds, mut log) = (Vec::new(), Vec::new());
            for e in rx.try_iter() {
                match e {
                    EngineEvent::Alert(a) => sounds.push(a.sounds),
                    EngineEvent::AlertLog(lines) => log.extend(lines),
                    _ => {}
                }
            }
            (sounds, log)
        };
        let period = state.timing.period_at(now_ms() as i64);
        state.decoded(decoder::Output::Fast {
            generation: state.generation,
            period,
            decodes: vec![
                decode("CQ DL1ABC JO62", 1200.0, -5.0),
                decode("CQ W1AW FN31", 900.0, -5.0),
                decode("UR3PKI K1ABC -10", 600.0, -5.0),
            ],
        });
        let (sounds, log) = told(&ev_rx);
        let want = [Sound::MyCall, Sound::Dxcc, Sound::Cq, Sound::Beep];
        assert_eq!(sounds, [want.to_vec()]);
        assert_eq!(log.len(), 2, "{log:?}");
        assert!(log[0].starts_with("[20m] "), "{log:?}");
        assert_eq!(log[1], "DL1ABC      Germany");
        // Later in the period: what played is not played again, and the log has no new head.
        state.decoded(decoder::Output::Background {
            generation: state.generation,
            period,
            decode: decode("CQ DL2XYZ JO62", 1500.0, -5.0),
        });
        assert_eq!(
            told(&ev_rx),
            (vec![], vec!["DL2XYZ      Germany".to_string()])
        );
        // An ignored station is heard in silence.
        state.decoded(decoder::Output::Fast {
            generation: state.generation,
            period: period + 1,
            decodes: vec![decode("CQ W1AW FN31", 900.0, -5.0)],
        });
        assert_eq!(told(&ev_rx), (vec![], vec![]));
        state.command(EngineCommand::TestAlert);
        assert_eq!(told(&ev_rx).0, [vec![Sound::Test]]);
        // What the alert's thread could not play is told once, until "Test" asks again.
        #[cfg(feature = "audio")]
        {
            let failed = |state: &mut State| state.input(Input::AlertFailed("no sound".into()));
            failed(&mut state);
            failed(&mut state);
            assert_eq!(
                warnings(&ev_rx),
                ["Audio alerts are not played on this computer: no sound"]
            );
            state.command(EngineCommand::TestAlert);
            failed(&mut state);
            assert_eq!(warnings(&ev_rx).len(), 1);
        }
    }

    /// A station put on the ignore list while it waits to be answered is gone from the queue,
    /// and the automaton does not answer the call it heard before: an ignored station is
    /// neither called nor answered.
    #[test]
    fn a_station_ignored_while_it_waits_is_not_answered() {
        let s = Settings {
            automation: Automation::AutoCq,
            ..Settings::default()
        };
        let (mut state, ev_rx, dir) = ur3pki("engine-ignore-queue", s);
        let period = state.timing.period_at(now_ms() as i64);
        state.command(EngineCommand::TxFirst((period + 1).rem_euclid(2) == 0));
        state.decoded(decoder::Output::Fast {
            generation: state.generation,
            period,
            decodes: vec![decode("UR3PKI K1ABC FN42", 1500.0, -5.0)],
        });
        assert_eq!(state.qso.callers().len(), 1);
        let id = shown(&ev_rx)[0].0;
        state.command(EngineCommand::IgnoreDecode(id));
        assert_eq!(state.ignored.calls(), ["K1ABC"]);
        assert!(state.qso.callers().is_empty(), "gone from the queue");
        // The queue an interface shows is the queue there is.
        let told = ev_rx.try_iter().filter_map(|e| match e {
            EngineEvent::Qso(q) => Some(q.callers.len()),
            _ => None,
        });
        assert_eq!(told.last(), Some(0), "the interfaces are told");
        state.command(EngineCommand::EnableTx);
        state.slot(period + 1);
        assert_eq!(state.tx.as_ref().unwrap().text, "CQ UR3PKI KN29");
        assert!(state.qso.partner().is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-Z's ignore list: the permanent one to start with; a station put on it from a decode,
    /// from DX Call, as written, or by "Auto ignore" with a notice; "Add to permaIgnore", "Clear"
    /// and the reset interval. Never this station itself.
    #[test]
    fn the_ignore_list_works_as_wsjtzs() {
        let mut s = Settings {
            automation: Automation::AutoCall,
            tx_watchdog: 1,
            ..Settings::default()
        };
        s.ignore.permanent = IgnoreList::new(["W1AW"]);
        let (mut state, ev_rx, dir) = ur3pki("engine-ignore", s);
        let told = |rx: &mpsc::Receiver<EngineEvent>| {
            let mut decodes = Vec::new();
            let mut lists = Vec::new();
            let mut notices = Vec::new();
            for e in rx.try_iter() {
                match e {
                    EngineEvent::Decode(d) => decodes.push(d),
                    EngineEvent::Ignored(calls) => lists.push(calls),
                    EngineEvent::Notice(n) => notices.push(n.text),
                    _ => {}
                }
            }
            (decodes, lists, notices)
        };
        state.command(EngineCommand::EnableTx);
        let period = state.timing.period_at(now_ms() as i64);
        state.decoded(decoder::Output::Fast {
            generation: state.generation,
            period,
            decodes: vec![
                decode("UR3PKI W1AW FN31", 900.0, 5.0),
                decode("CQ W1AW FN31", 1200.0, 5.0),
                decode("CQ K1ABC FN42", 1500.0, -8.0),
            ],
        });
        let (decodes, ..) = told(&ev_rx);
        let ignored = decodes.iter().map(|d| d.marks.ignored);
        assert_eq!(ignored.collect::<Vec<_>>(), [true, true, false]);
        // Band Activity shows W1AW only when it calls me.
        let shown = decodes.iter().map(|d| d.band_activity);
        assert_eq!(shown.collect::<Vec<_>>(), [true, false, true]);
        let partner = state.qso.partner().map(|p| p.call.clone());
        assert_eq!(partner.as_deref(), Some("K1ABC"), "W1AW is ignored");

        // The watchdog runs out on auto-call: "Auto ignore".
        for p in period + 2..=period + 5 {
            state.slot(p);
        }
        let (_, lists, notices) = told(&ev_rx);
        assert_eq!(lists, [["W1AW", "K1ABC"]]);
        assert!(
            notices.iter().any(|n| n.starts_with("Auto ignore: K1ABC")),
            "{notices:?}"
        );
        assert!(state.qso.partner().is_none());

        let id = decodes[1].id;
        state.command(EngineCommand::IgnoreDxCall);
        assert_eq!(state.ignored.calls(), ["W1AW", "K1ABC"], "no DX Call");
        state.command(EngineCommand::DxCall("dl1abc".into()));
        state.command(EngineCommand::IgnoreDxCall);
        state.command(EngineCommand::IgnoreDecode(id));
        assert_eq!(state.ignored.calls(), ["W1AW", "K1ABC", "DL1ABC"]);
        state.command(EngineCommand::KeepIgnored);
        let kept = settings::load(&dir).settings.ignore.permanent;
        assert_eq!(kept.calls(), ["W1AW", "K1ABC", "DL1ABC"]);
        let written = ["ja1xyz", "UR3PKI", "nonsense!", "W1AW"].map(String::from);
        state.command(EngineCommand::IgnoreList(written.to_vec()));
        assert_eq!(state.ignored.calls(), ["JA1XYZ", "W1AW"]);
        state.command(EngineCommand::ClearIgnored);
        assert_eq!(state.ignored.calls(), ["W1AW", "K1ABC", "DL1ABC"]);

        // The reset interval counts from "Clear".
        let mut s = state.settings.clone();
        s.ignore.reset_minutes = 2;
        state.command(EngineCommand::Settings(Box::new(s)));
        state.command(EngineCommand::DxCall("JA1XYZ".into()));
        state.command(EngineCommand::IgnoreDxCall);
        let since = state.ignored_since;
        state.tick(since + 119_000.0);
        assert_eq!(state.ignored.calls().len(), 4);
        state.tick(since + 120_000.0);
        assert_eq!(state.ignored.calls(), ["W1AW", "K1ABC", "DL1ABC"]);
        // A station made permanent in the settings is ignored at once.
        let mut s = state.settings.clone();
        s.ignore.permanent = IgnoreList::new(["W1AW", "K1ABC", "DL1ABC", "VK2ABC"]);
        state.command(EngineCommand::Settings(Box::new(s)));
        assert!(state.ignored.contains("VK2ABC"));
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-Z's mode switching turns auto-call into Auto CQ by itself: the settings follow, and
    /// the QSO status says "MS n/N".
    #[test]
    fn mode_switching_shows_in_the_settings_and_the_status() {
        let mut s = Settings {
            automation: Automation::AutoCall,
            ..Settings::default()
        };
        s.mode_switch = ModeSwitch {
            enabled: true,
            auto_call: 1,
            auto_cq: 3,
            alternate: false,
            smart: false,
        };
        let (mut state, ev_rx, dir) = ur3pki("engine-mode-switch", s);
        state.command(EngineCommand::EnableTx);
        let period = state.timing.period_at(now_ms() as i64) + 1;
        state.slot(period);
        assert_eq!(
            state.tx.as_ref().map(|r| r.text.as_str()),
            Some("CQ UR3PKI KN29")
        );
        let (mut automation, mut ms) = (None, None);
        for e in ev_rx.try_iter() {
            match e {
                EngineEvent::Settings(s) => automation = Some(s.automation),
                EngineEvent::Qso(q) => ms = Some(q.mode_switch),
                _ => {}
            }
        }
        assert_eq!(automation, Some(Automation::AutoCq));
        assert_eq!(ms, Some(Some((3, 3))));
        let saved = settings::load(&dir).settings.automation;
        assert_eq!(saved, Automation::AutoCq);
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-Z's "Mode Now": Auto CQ gives its turn to auto-call, anything else to Auto CQ.
    #[test]
    fn mode_now_gives_the_other_mode_its_turn() {
        let (mut state, _ev_rx, dir) = ur3pki("engine-mode-now", Settings::default());
        for (from, to) in [
            (Automation::Manual, Automation::AutoCq),
            (Automation::AutoCq, Automation::AutoCall),
            (Automation::AutoCall, Automation::AutoCq),
        ] {
            state.command(EngineCommand::Automation(from));
            state.command(EngineCommand::ModeNow);
            assert_eq!(state.settings.automation, to, "from {from:?}");
            assert_eq!(state.qso.settings().automation, to);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// What the status bar is told of the free Tx frequencies chosen.
    fn choices(ev_rx: &mpsc::Receiver<EngineEvent>) -> Vec<FreeChoice> {
        ev_rx
            .try_iter()
            .filter_map(|e| match e {
                EngineEvent::FreeChoice(c) => Some(c),
                _ => None,
            })
            .collect()
    }

    /// WSJT-Z's "Auto" by "Tx": the nearest frequency no decode of the last three periods is
    /// near, within 200-3000 Hz or 500-2000 Hz; what it chose, or none free, is told.
    #[test]
    fn auto_finds_a_free_tx_frequency() {
        let (mut state, ev_rx, dir) = ur3pki("engine-free-freq", Settings::default());
        state.command(EngineCommand::TxFrequency(1500));
        state.heard_at(10, 1500);
        state.heard_at(11, 1460);
        let _ = ev_rx.try_iter().count();
        state.command(EngineCommand::FreeFrequency);
        assert_eq!(state.settings.tx_hz, 1560);
        let choice = |from, to, range| FreeChoice {
            cause: FreeCause::Auto,
            by: FreeBy::Decodes,
            from,
            to,
            range,
        };
        assert_eq!(choices(&ev_rx), [choice(1500, Some(1560), (200, 3000))]);
        // Three periods on, the first is forgotten.
        state.heard_at(13, 1700);
        state.command(EngineCommand::TxFrequency(1500));
        state.command(EngineCommand::FreeFrequency);
        assert_eq!(state.settings.tx_hz, 1520);
        let _ = ev_rx.try_iter().count();
        for (p, hz) in (500..=2000).step_by(50).enumerate() {
            state.heard_at(13, hz + p as u32 % 2);
        }
        state.command(EngineCommand::Settings(Box::new(Settings {
            free_freq: FreeFreq {
                after_switch: false,
                wide: false,
                follow: false,
            },
            ..state.settings.clone()
        })));
        let _ = ev_rx.try_iter().count();
        state.command(EngineCommand::FreeFrequency);
        assert_eq!(choices(&ev_rx), [choice(1520, None, (500, 2000))]);
        assert_eq!(state.settings.tx_hz, 1520);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A spectrum as `Spectrum::take_heard` gives it, noise 1, with a signal of power 100 over
    /// each of `signals`, Hz.
    fn heard_spectrum(signals: &[(u32, u32)]) -> Vec<f32> {
        (0..1100)
            .map(|b| {
                let hz = b as f32 * Spectrum::HZ_PER_BIN;
                let on = signals
                    .iter()
                    .any(|&(lo, hi)| (lo as f32..hi as f32).contains(&hz));
                if on { 100.0 } else { 1.0 }
            })
            .collect()
    }

    /// "Auto" by "Tx" with the waterfall's spectra: the quietest place of the half-minute the
    /// station transmits in, the other half-minute and periods transmitted in or heard in part
    /// left out; with none heard in ten minutes, WSJT-Z's from the decodes.
    #[test]
    fn auto_takes_the_quietest_place_of_its_half_minute() {
        let (mut state, ev_rx, dir) = ur3pki("engine-quiet-freq", Settings::default());
        state.command(EngineCommand::TxFrequency(1500));
        state.command(EngineCommand::TxFirst(true));
        let whole = Spectrum::spectra_in(state.timing.period_ms);
        state.spectrum_period = Some(21);
        // Even: a station on 1500 Hz. Odd, not ours: stations either side of it.
        state.listened(20, heard_spectrum(&[(1500, 1550)]), whole);
        state.listened(19, heard_spectrum(&[(1400, 1450), (1550, 1600)]), whole);
        let _ = ev_rx.try_iter().count();
        state.command(EngineCommand::FreeFrequency);
        let moved = state.settings.tx_hz;
        assert!([1430, 1570].contains(&moved), "{moved}");
        // A quiet place is kept; the status bar is told either way.
        state.command(EngineCommand::FreeFrequency);
        assert_eq!(state.settings.tx_hz, moved);
        let by_waterfall = |from, to| FreeChoice {
            cause: FreeCause::Auto,
            by: FreeBy::Waterfall,
            from,
            to: Some(to),
            range: (200, 3000),
        };
        assert_eq!(
            choices(&ev_rx),
            [by_waterfall(1500, moved), by_waterfall(moved, moved)]
        );
        // A period transmitted in, or heard in part, is no evidence.
        state.command(EngineCommand::TxFrequency(1000));
        state.tx_periods.push_back(22);
        state.listened(22, heard_spectrum(&[(1000, 1050)]), whole);
        state.listened(24, heard_spectrum(&[(1000, 1050)]), whole / 2);
        state.command(EngineCommand::FreeFrequency);
        assert_eq!(state.settings.tx_hz, 1000);
        // Ten minutes on, WSJT-Z's from the decodes: free where it is.
        state.command(EngineCommand::TxFrequency(1500));
        state.spectrum_period = Some(20 + QUIET_STALE + 1);
        state.command(EngineCommand::FreeFrequency);
        assert_eq!(state.settings.tx_hz, 1500);
        // Another band forgets them.
        state.spectrum_period = Some(21);
        state.command(EngineCommand::Settings(Box::new(Settings {
            dial_hz: 7_074_000,
            ..state.settings.clone()
        })));
        state.command(EngineCommand::FreeFrequency);
        assert_eq!(state.settings.tx_hz, 1500);
        let _ = fs::remove_dir_all(&dir);
    }

    /// The sound's spectra: a period heard whole is kept for "Auto" by its half-minute; one with
    /// "Tune" on, or heard in part, is not.
    #[test]
    fn a_period_heard_whole_is_kept_for_auto() {
        let (mut state, _ev_rx, dir) = ur3pki("engine-heard-spectra", Settings::default());
        let period = crate::rx::RATE as usize * 15;
        let kept = |state: &State| state.listened.each_ref().map(VecDeque::len);
        state.audio(0.0, &vec![0; period]);
        state.audio(15_000.0, &vec![0; 750]);
        assert_eq!(kept(&state), [1, 0]);
        state.command(EngineCommand::Tune(true));
        state.audio(15_062.5, &vec![0; period - 750]);
        state.command(EngineCommand::Tune(false));
        state.audio(30_000.0, &vec![0; period / 2]);
        assert_eq!(kept(&state), [1, 0], "tuned");
        state.audio(45_000.0, &vec![0; 750]);
        assert_eq!(kept(&state), [1, 0], "heard in part");
        let _ = fs::remove_dir_all(&dir);
    }

    /// "Keep Tx on a quiet frequency": with Tx enabled and no QSO, a period of its half-minute
    /// heard, "Enable Tx" and the box ticked move the Tx frequency off a busy place, and the
    /// status bar is told; not with the box off, Tx off, or "Hold Tx Freq"; a place a little
    /// louder than the quietest stays.
    #[test]
    fn the_tx_frequency_is_kept_on_a_quiet_place() {
        let (mut state, ev_rx, dir) = ur3pki("engine-keep-quiet", Settings::default());
        state.command(EngineCommand::TxFrequency(1500));
        state.command(EngineCommand::TxFirst(true));
        let whole = Spectrum::spectra_in(state.timing.period_ms);
        let busy = heard_spectrum(&[(1500, 1550)]);
        state.spectrum_period = Some(31);
        let follow = |state: &mut State, on: bool, hold: bool| {
            let mut s = state.settings.clone();
            s.free_freq.follow = on;
            s.hold_tx = hold;
            state.command(EngineCommand::Settings(Box::new(s)));
        };
        let moved = |state: &State| [1430, 1570].contains(&state.settings.tx_hz);
        // The box off: it stays.
        state.command(EngineCommand::EnableTx);
        state.listened(30, busy.clone(), whole);
        assert_eq!(state.settings.tx_hz, 1500);
        // Tx off, then "Hold Tx Freq": it stays.
        state.command(EngineCommand::HaltTx);
        follow(&mut state, true, false);
        state.listened(32, busy.clone(), whole);
        assert_eq!(state.settings.tx_hz, 1500);
        follow(&mut state, true, true);
        state.command(EngineCommand::EnableTx);
        state.listened(34, busy.clone(), whole);
        assert_eq!(state.settings.tx_hz, 1500);
        // A period of its half-minute heard moves it, and tells; the other one moves nothing.
        follow(&mut state, true, false);
        let _ = ev_rx.try_iter().count();
        state.listened(35, busy.clone(), whole);
        assert_eq!(state.settings.tx_hz, 1500);
        state.listened(36, busy, whole);
        assert!(moved(&state), "{}", state.settings.tx_hz);
        assert_eq!(
            choices(&ev_rx),
            [FreeChoice {
                cause: FreeCause::Keep,
                by: FreeBy::Waterfall,
                from: 1500,
                to: Some(state.settings.tx_hz),
                range: (200, 3000),
            }]
        );
        // So do "Enable Tx" and the box ticked.
        state.command(EngineCommand::HaltTx);
        state.command(EngineCommand::TxFrequency(1500));
        state.command(EngineCommand::EnableTx);
        assert!(moved(&state), "{}", state.settings.tx_hz);
        state.command(EngineCommand::TxFrequency(1500));
        follow(&mut state, false, false);
        assert_eq!(state.settings.tx_hz, 1500);
        follow(&mut state, true, false);
        assert!(moved(&state), "{}", state.settings.tx_hz);
        // A little louder than the quietest: it stays.
        let at = state.settings.tx_hz;
        let mut little = heard_spectrum(&[]);
        for p in &mut little[(at as f32 / Spectrum::HZ_PER_BIN) as usize..][..4] {
            *p = 4.0;
        }
        state.listened(38, little.clone(), whole);
        state.listened(40, little, whole);
        assert_eq!(state.settings.tx_hz, at);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A station that heard this one on this band in the last half hour carries the mark Auto
    /// Call calls it first by; one heard on another band, or long ago, does not.
    #[test]
    fn a_station_that_heard_us_is_marked() {
        let (mut state, _ev_rx, dir) = ur3pki(
            "engine-heard-us",
            Settings {
                dial_hz: 14_074_000,
                ..Settings::default()
            },
        );
        let period = state.timing.period_at(now_ms() as i64);
        let now_s = state.timing.start_ms(period) / 1000;
        state.heard = vec![
            heard_by::station("K1ABC", "20m", now_s - 600, HeardVia::PskReporter),
            heard_by::station("JA1XYZ", "40m", now_s - 600, HeardVia::PskReporter),
            heard_by::station("DL1ABC", "20m", now_s - 4000, HeardVia::PskReporter),
        ];
        let heard = state.take(
            period,
            vec![
                decode("CQ K1ABC FN42", 1000.0, -10.0),
                decode("CQ JA1XYZ PM95", 1200.0, -10.0),
                decode("CQ DL1ABC JO62", 1400.0, -10.0),
                decode("CQ W1AW FN31", 1600.0, -10.0),
            ],
            Wave::Fast,
        );
        let marked: Vec<(&str, bool)> = heard
            .iter()
            .map(|h| (h.message.from(), h.marks.heard_us))
            .collect();
        assert_eq!(
            marked,
            [
                ("K1ABC", true),
                ("JA1XYZ", false),
                ("DL1ABC", false),
                ("W1AW", false)
            ]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// "Heard by" weighs how each station heard this one against how this one heard it, live
    /// and on the same band: FT8UA's "you are heard weakly", from six stations on.
    #[test]
    fn heard_by_weighs_how_they_hear_against_how_they_are_heard() {
        let (mut state, ev_rx, dir) = ur3pki(
            "engine-heard-balance",
            Settings {
                dial_hz: 14_074_000,
                ..Settings::default()
            },
        );
        state.source = Source::Files {
            files: VecDeque::new(),
            last: None,
            busy: false,
        };
        let period = state.timing.period_at(now_ms() as i64);
        let now_s = state.timing.start_ms(period) / 1000;
        let cqs = |calls: &[(&str, f32)]| -> Vec<fts_decode::Decode> {
            let cq = |&(call, snr): &(&str, f32)| decode(&format!("CQ {call}"), 1000.0, snr);
            calls.iter().map(cq).collect()
        };
        let them = [
            ("K1ABC", -2.0),
            ("DL1ABC", -5.0),
            ("G4XYZ", 0.0),
            ("F5XYZ", -10.0),
            ("EA3XYZ", 3.0),
            ("OK1XYZ", -7.0),
        ];
        state.take(period, cqs(&them), Wave::Fast);
        let psk = |call: &str, band: &str, snr: i32| HeardStation {
            snr: Some(snr),
            ..heard_by::station(call, band, now_s - 60, HeardVia::PskReporter)
        };
        state.heard = vec![
            psk("K1ABC", "20m", -12),
            psk("DL1ABC", "20m", -14),
            psk("G4XYZ", "20m", -8),
            psk("F5XYZ", "20m", -20),
            psk("EA3XYZ", "20m", 0),
            psk("OK1XYZ", "40m", -16),
            psk("JA1XYZ", "20m", -15),
        ];
        let balance = |state: &mut State| {
            state.tell_heard_by();
            let told = ev_rx.try_iter().filter_map(|e| match e {
                EngineEvent::HeardBy(h) => Some(h.balance),
                _ => None,
            });
            told.last().flatten()
        };
        assert_eq!(
            balance(&mut state),
            None,
            "OK1XYZ heard on 40 m, JA1XYZ not heard"
        );
        state.heard.push(psk("OK1XYZ", "20m", -16));
        // -10, -9, -8, -10, -3, -9.
        assert_eq!(
            balance(&mut state),
            Some(Balance {
                db: -9,
                stations: 6,
                weak: true
            })
        );
        // A recording played is no hearing of them.
        state.simulating = true;
        state.take(
            period + 1,
            cqs(&[("K1ABC", -30.0), ("F5XYZ", -30.0)]),
            Wave::Fast,
        );
        assert_eq!(balance(&mut state).map(|b| b.db), Some(-9));
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-Z's "Smart Mode Switching": it turns mode switching on; auto-call lets the Tx
    /// frequency go and Auto CQ holds it, picked by the operator or by the turn; and with "Find
    /// free freq after auto band/mode change" Auto CQ's turn starts on a free frequency.
    #[test]
    fn smart_mode_switching_holds_the_tx_frequency_for_auto_cq() {
        let s = Settings {
            automation: Automation::AutoCall,
            tx_hz: 1500,
            free_freq: FreeFreq {
                after_switch: true,
                wide: true,
                follow: false,
            },
            ..Settings::default()
        };
        let (mut state, ev_rx, dir) = ur3pki("engine-smart", s);
        let smart = |state: &State, on: bool| Settings {
            mode_switch: ModeSwitch {
                smart: on,
                auto_call: 1,
                ..state.settings.mode_switch
            },
            hold_tx: true,
            ..state.settings.clone()
        };
        state.command(EngineCommand::Settings(Box::new(smart(&state, true))));
        assert!(state.settings.mode_switch.enabled, "turned on with it");
        assert!(!state.settings.hold_tx, "auto-call lets it go");
        state.command(EngineCommand::Automation(Automation::AutoCq));
        assert!(state.settings.hold_tx);
        state.command(EngineCommand::Automation(Automation::AutoCall));
        assert!(!state.settings.hold_tx);
        // Auto-call's turn of one period runs out with nobody to call: Auto CQ off 1500 Hz,
        // where a station is.
        let period = state.timing.period_at(now_ms() as i64) + 1;
        state.heard_at(period - 1, 1510);
        state.command(EngineCommand::EnableTx);
        let _ = ev_rx.try_iter().count();
        state.slot(period);
        assert_eq!(state.settings.automation, Automation::AutoCq);
        assert!(state.settings.hold_tx);
        assert_eq!(state.settings.tx_hz, 1450);
        assert_eq!(
            choices(&ev_rx),
            [FreeChoice {
                cause: FreeCause::Turn,
                by: FreeBy::Decodes,
                from: 1500,
                to: Some(1450),
                range: (200, 3000),
            }]
        );
        assert_eq!(
            state.tx.as_ref().map(|r| r.text.as_str()),
            Some("CQ UR3PKI KN29")
        );
        let saved = settings::load(&dir).settings;
        assert_eq!((saved.automation, saved.tx_hz), (Automation::AutoCq, 1450));
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's Hound in the settings: "H" goes to FT8 and FT4 turns it off; no Auto CQ or
    /// auto-call; the decoder stops at 1000 Hz unless "Rx All Freqs".
    #[test]
    fn hound_keeps_to_ft8_and_the_foxs_part_of_the_band() {
        let s = Settings {
            mode: Mode::Ft4,
            automation: Automation::AutoCq,
            ..Settings::default()
        };
        let (mut state, _ev_rx, dir) = ur3pki("engine-hound-settings", s);
        state.command(EngineCommand::Settings(Box::new(Settings {
            hound: true,
            ..state.settings.clone()
        })));
        let s = &state.settings;
        assert!(s.hound && s.mode == Mode::Ft8, "H goes to FT8");
        assert_eq!(s.automation, Automation::Manual);
        assert!(state.qso.settings().hound);
        assert_eq!(decoder_config(s).band, (200.0, 1000.0));
        state.command(EngineCommand::Automation(Automation::AutoCall));
        assert_eq!(state.settings.automation, Automation::Manual);
        state.command(EngineCommand::Settings(Box::new(Settings {
            rx_all_freqs: true,
            ..state.settings.clone()
        })));
        assert_eq!(decoder_config(&state.settings).band, (200.0, 3000.0));
        state.command(EngineCommand::Mode(Mode::Ft4));
        assert!(!state.settings.hound, "FT4 turns it off");
        assert!(!state.qso.settings().hound);
        // A Hound in FT4 in the file starts as WSJT-X starts: in FT4, with no Hound.
        let mut s = state.settings.clone();
        s.hound = true;
        settings::save(&dir, &s, "").unwrap();
        let (tx, _rx) = mpsc::channel();
        let (ev_tx, _ev_rx) = mpsc::channel();
        let events = Events {
            tx: ev_tx,
            spectrum: Arc::default(),
        };
        let state = State::new(dir.clone(), tx, events, Vec::new());
        assert!(!state.settings.hound && state.settings.mode == Mode::Ft4);
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X presses "Halt Tx" when the message picked to go next is empty (`guiUpdate`,
    /// `msgLength==0`). A Hound's Tx1 is empty with no Fox in DX Call: "Enable Tx" does not hold
    /// then, and taking the Fox out of DX Call stops the call on the air.
    #[test]
    fn an_empty_message_halts_tx() {
        let s = Settings {
            hound: true,
            ..Settings::default()
        };
        let (mut state, _ev_rx, dir) = ur3pki("engine-empty-message", s);
        assert_eq!(state.qso.messages()[0], "");
        state.command(EngineCommand::EnableTx);
        assert!(!state.qso.tx_enabled(), "there is nothing to send");
        // With the Fox there is.
        state.command(EngineCommand::DxCall("KH7Z".into()));
        state.command(EngineCommand::EnableTx);
        assert!(state.qso.tx_enabled());
        let mut period = state.timing.period_at(now_ms() as i64) + 1;
        period += period.rem_euclid(2) ^ 1;
        state.slot(period);
        assert_eq!(state.tx.as_ref().unwrap().text, "KH7Z UR3PKI KN29");
        state.command(EngineCommand::DxCall(String::new()));
        assert!(state.tx.is_none(), "the call stops with the Fox gone");
        assert!(!state.qso.tx_enabled());
        let _ = fs::remove_dir_all(&dir);

        // Anyone else has the CQ to send.
        let (mut state, _ev_rx, dir) = ur3pki("engine-empty-message-cq", Settings::default());
        state.command(EngineCommand::EnableTx);
        assert!(state.qso.tx_enabled());
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's "WSPR Guard Band" (`guiUpdate`): between 10 139 900 and 10 140 320 Hz on the air
    /// "Enable Tx" goes off and a transmission stops, the operator is told once for a frequency,
    /// and Tune goes on.
    #[test]
    fn nothing_goes_out_in_the_wspr_part_of_30_m() {
        // FT4's 30 m dial: the guard band is Tx below 320 Hz.
        let s = Settings {
            mode: Mode::Ft4,
            dial_hz: 10_140_000,
            tx_hz: 319,
            ..Settings::default()
        };
        let (mut state, ev_rx, dir) = ur3pki("engine-wspr-guard", s);
        let warned = |rx: &mpsc::Receiver<EngineEvent>| {
            let told = rx.try_iter().filter(|e| {
                matches!(e, EngineEvent::Notice(n)
                    if n.level == Level::Warning && n.text.starts_with("WSPR Guard Band"))
            });
            told.count()
        };
        let tx = |state: &mut State, hz| {
            state.command(EngineCommand::TxFrequency(hz));
            state.tick(now_ms());
        };
        state.command(EngineCommand::EnableTx);
        state.tick(now_ms());
        assert!(!state.qso.tx_enabled());
        assert_eq!(warned(&ev_rx), 1);
        // Told once for a frequency, and stopped every time.
        state.command(EngineCommand::EnableTx);
        state.tick(now_ms());
        assert!(!state.qso.tx_enabled());
        assert_eq!(warned(&ev_rx), 0);

        // 10 140 320 Hz on the air is past it.
        tx(&mut state, 320);
        state.command(EngineCommand::EnableTx);
        state.tick(now_ms());
        assert!(state.qso.tx_enabled());
        // The station's own periods are the even ones.
        let mut period = state.timing.period_at(now_ms() as i64) + 1;
        period += period.rem_euclid(2);
        state.slot(period);
        assert_eq!(state.tx.as_ref().unwrap().text, "CQ UR3PKI KN29");
        // The Tx frequency moves into the guard band: the transmission stops.
        tx(&mut state, 250);
        assert!(state.tx.is_none() && !state.qso.tx_enabled());
        assert_eq!(warned(&ev_rx), 1);
        // A transmission the machine decides on there does not start, and nothing of it counts.
        state.command(EngineCommand::EnableTx);
        state.slot(period + 2);
        assert!(state.tx.is_none() && !state.qso.tx_enabled());
        assert_eq!(warned(&ev_rx), 0);

        // Tune goes on there, and the operator is told.
        tx(&mut state, 200);
        assert_eq!(warned(&ev_rx), 0, "nothing was to go out");
        state.command(EngineCommand::Tune(true));
        state.tick(now_ms());
        assert!(state.tune.is_some());
        assert_eq!(warned(&ev_rx), 1);
        state.command(EngineCommand::Tune(false));

        // FT8's 30 m dial: 10 139 900 Hz on the air is below the guard band.
        state.command(EngineCommand::Mode(Mode::Ft8));
        state.command(EngineCommand::Settings(Box::new(Settings {
            dial_hz: 10_136_000,
            tx_hz: 3900,
            ..state.settings.clone()
        })));
        state.command(EngineCommand::EnableTx);
        state.tick(now_ms());
        assert!(state.qso.tx_enabled());
        tx(&mut state, 3901);
        assert!(!state.qso.tx_enabled());
        assert_eq!(warned(&ev_rx), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A Hound's Tx frequency is picked as its transmission starts (`hound_tx`), after the look
    /// at the WSPR guard band that every transmission has had by then. Over this dial the band
    /// is 300–720 Hz: the Fox gives its report at 800 Hz, above it, the first R-report goes
    /// there, and the second, 300 Hz off, would go out in the band. It does not, and "Enable Tx"
    /// goes off.
    #[test]
    fn a_hounds_frequency_picked_in_the_wspr_part_of_30_m_does_not_go_out() {
        let s = Settings {
            hound: true,
            dial_hz: 10_139_600,
            tx_hz: 250,
            rx_hz: 800,
            ..Settings::default()
        };
        let (mut state, ev_rx, dir) = ur3pki("engine-hound-wspr", s);
        state.command(EngineCommand::DxCall("KH7Z".into()));
        state.command(EngineCommand::EnableTx);
        let mut period = state.timing.period_at(now_ms() as i64) + 1;
        period += period.rem_euclid(2) ^ 1;
        state.slot(period);
        let run = state.tx.as_ref().unwrap();
        assert_eq!(run.text, "KH7Z UR3PKI KN29");
        assert!(run.freq >= 1000, "above the band: {}", run.freq);
        let fast = |state: &mut State, period, decodes| {
            state.decoded(decoder::Output::Fast {
                generation: state.generation,
                period,
                decodes,
            });
        };
        let report = decode("W9XYZ RR73; UR3PKI <KH7Z> -12", 800.0, -9.0);
        fast(&mut state, period + 1, vec![report]);
        let run = state.tx.as_ref().unwrap();
        assert_eq!((run.text.as_str(), run.freq), ("KH7Z UR3PKI R-09", 800));
        let _ = ev_rx.try_iter().count();
        // The Fox answers another: the R-report again, at 500 Hz, 10 140 100 Hz on the air.
        let others = decode("K1ABC RR73; W9XYZ <KH7Z> -10", 800.0, -11.0);
        fast(&mut state, period + 3, vec![others]);
        assert!(state.tx.is_none() && !state.qso.tx_enabled());
        // Nothing was begun: the period is one the station hears, and it is decoded.
        assert_eq!(state.tx_periods, [period, period + 2]);
        let warned = ev_rx.try_iter().filter(|e| {
            matches!(e, EngineEvent::Notice(n)
                if n.level == Level::Warning && n.text.starts_with("WSPR Guard Band"))
        });
        assert_eq!(warned.count(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A Hound's QSO with the Fox, as WSJT-X makes it: calls above 1000 Hz, the R-report where the
    /// Fox gave the report and 300 Hz off it after, the Rx Frequency window for its own messages,
    /// the Fox's hashed callsign known to the decoder, the log on the Fox's RR73.
    #[test]
    fn a_hound_calls_the_fox_where_wsjtx_calls_it() {
        let s = Settings {
            hound: true,
            tx_hz: 500,
            rx_hz: 600,
            ..Settings::default()
        };
        let (mut state, ev_rx, dir) = ur3pki("engine-hound", s);
        state.command(EngineCommand::DxCall("KH7Z".into()));
        assert_eq!(state.learned.as_deref(), Some("KH7Z"));
        state.command(EngineCommand::EnableTx);
        let q = ev_rx.try_iter().filter_map(|e| match e {
            EngineEvent::Qso(q) => Some(q),
            _ => None,
        });
        assert_eq!(q.last().unwrap().hound_minutes, Some(5));
        let mut period = state.timing.period_at(now_ms() as i64) + 1;
        period += period.rem_euclid(2) ^ 1;
        state.slot(period - 1);
        assert!(state.tx.is_none(), "a Hound never transmits first");
        state.slot(period);
        let run = state.tx.as_ref().unwrap();
        assert_eq!(run.text, "KH7Z UR3PKI KN29");
        assert!((1000..2999).contains(&run.freq), "{}", run.freq);
        let called_at = run.freq;
        let fast = |state: &mut State, period, decodes| {
            state.decoded(decoder::Output::Fast {
                generation: state.generation,
                period,
                decodes,
            });
        };
        let others = decode("K1ABC RR73; W9XYZ <KH7Z> -10", 600.0, -11.0);
        fast(&mut state, period + 1, vec![others]);
        let run = state.tx.as_ref().unwrap();
        assert_eq!(
            (run.text.as_str(), run.freq),
            ("KH7Z UR3PKI KN29", called_at)
        );
        let report = decode("W9XYZ RR73; UR3PKI <KH7Z> -12", 660.0, -9.0);
        fast(&mut state, period + 3, vec![report]);
        let run = state.tx.as_ref().unwrap();
        assert_eq!((run.text.as_str(), run.freq), ("KH7Z UR3PKI R-09", 660));
        let others = decode("K1ABC RR73; W9XYZ <KH7Z> -10", 600.0, -11.0);
        fast(&mut state, period + 5, vec![others]);
        let run = state.tx.as_ref().unwrap();
        assert_eq!((run.text.as_str(), run.freq), ("KH7Z UR3PKI R-09", 360));
        let rr73 = decode("UR3PKI RR73; K1ABC <KH7Z> -16", 660.0, -9.0);
        fast(&mut state, period + 7, vec![rr73]);
        assert!(!state.qso.tx_enabled() && state.qso.partner().is_none());
        let log = fs::read_to_string(dir.join(settings::LOG_FILE)).unwrap();
        assert!(log.contains("<call:4>KH7Z"), "{log}");
        assert!(log.contains("<rst_sent:3>-09 <rst_rcvd:3>-12"), "{log}");
        // Only what is for this station is in Rx Frequency; what the other Hounds send is not
        // to be picked.
        let decodes: Vec<_> = ev_rx
            .try_iter()
            .filter_map(|e| match e {
                EngineEvent::Decode(d) => Some(d),
                _ => None,
            })
            .collect();
        let right = decodes.iter().map(|d| (d.to_me, d.rx_window));
        let right: Vec<_> = right.collect();
        assert_eq!(
            right,
            [(false, false), (true, true), (false, false), (true, true)]
        );
        fast(
            &mut state,
            period + 8,
            vec![decode("KH7Z W9XYZ EN37", 1500.0, -3.0)],
        );
        let hound = ev_rx.try_iter().find_map(|e| match e {
            EngineEvent::Decode(d) => Some(d.id),
            _ => None,
        });
        state.command(EngineCommand::Call(hound.unwrap()));
        assert!(state.qso.partner().is_none() && state.settings.rx_hz == 600);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Free text, from the operator or over UDP as WSJT-X takes it: cut to 13 characters with a
    /// notice, sent with Tx5's "Now", cleared by an empty text.
    #[test]
    fn free_text_comes_from_the_operator_and_over_udp() {
        let mut s = Settings::default();
        s.udp.accept_requests = true;
        let (mut state, ev_rx, dir) = ur3pki("engine-free-text", s);
        state.command(EngineCommand::Message {
            tx: Tx::Tx5,
            text: "tnx fb qso 73 gl".into(),
        });
        assert_eq!(state.qso.messages()[4], "TNX FB QSO 73");
        let told = ev_rx.try_iter().any(|e| {
            matches!(e, EngineEvent::Notice(n) if n.text.contains("\"TNX FB QSO 73\" goes out"))
        });
        assert!(told);
        use wsjtx_udp::Incoming;
        let free_text = |state: &mut State, text: &str, send| {
            state.udp_request(Incoming::FreeText {
                text: text.into(),
                send,
            });
        };
        free_text(&mut state, "QRT 73", false);
        assert_eq!(state.qso.messages()[4], "QRT 73");
        assert_eq!(state.qso.next(), Tx::Tx6);
        free_text(&mut state, "", true);
        assert_eq!(state.qso.next(), Tx::Tx5);
        free_text(&mut state, "", false);
        assert_eq!(state.qso.messages()[4], "");
        assert_eq!(state.qso.next(), Tx::Tx6);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A server's Halt Tx is "Halt Tx" from another program: the permission goes and the
    /// transmission stops at once. WSJT-X lets a transmission under way end when the server
    /// asks for `auto_only` (`MessageClient::halt_tx`); here it stops either way, which is the
    /// safer of the two. Only with requests accepted.
    #[test]
    fn a_servers_halt_tx_stops_the_transmission() {
        use wsjtx_udp::Incoming;
        let (mut state, _ev_rx, dir) = ur3pki("engine-udp-halt", Settings::default());
        let period = state.timing.period_at(now_ms() as i64);
        let on_air = |state: &mut State| {
            state.command(EngineCommand::EnableTx);
            state.tx = Some(keyed_run(period, 1500, 0));
        };
        on_air(&mut state);
        state.udp_request(Incoming::HaltTx { auto_only: false });
        assert!(state.qso.tx_enabled() && state.tx.is_some(), "not asked");
        let mut s = state.settings.clone();
        s.udp.accept_requests = true;
        state.command(EngineCommand::Settings(Box::new(s)));
        for auto_only in [false, true] {
            on_air(&mut state);
            state.udp_request(Incoming::HaltTx { auto_only });
            assert!(!state.qso.tx_enabled() && state.tx.is_none(), "{auto_only}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// Rule 5: no request of a server allows transmitting. A Reply to a CQ, free text with
    /// "send" and Configure with a DX Call each do what the operator's own word would, with
    /// "Double-click on call sets Tx enable" on as it is from the start, and "Enable Tx" stays
    /// off: nothing goes out.
    #[test]
    fn no_request_of_a_server_allows_transmitting() {
        use wsjtx_udp::Incoming;
        let mut s = Settings::default();
        s.udp.accept_requests = true;
        let (mut state, ev_rx, dir) = ur3pki("engine-udp-allows-nothing", s);
        assert!(state.settings.quick_call);
        let period = state.timing.period_at(now_ms() as i64);
        state.command(EngineCommand::TxFirst((period + 1).rem_euclid(2) == 0));
        state.decoded(decoder::Output::Fast {
            generation: state.generation,
            period,
            decodes: vec![decode("CQ K1ABC FN42", 1200.0, -5.0)],
        });
        let id = shown(&ev_rx)[0].0;
        let cq = state.recent.iter().find(|r| r.event.id == id).unwrap();
        let cq = cq.udp.clone();
        let requests = [
            Incoming::Reply {
                time_ms: cq.time_ms,
                snr: cq.snr,
                dt: cq.dt,
                df: cq.df,
                mode: cq.mode,
                message: cq.message,
                low_confidence: false,
                modifiers: 0,
            },
            Incoming::FreeText {
                text: "TNX 73 GL".into(),
                send: true,
            },
            Incoming::Configure {
                mode: String::new(),
                rx_df: Some(900),
                dx_call: "W9XYZ".into(),
                dx_grid: "EN52".into(),
                generate_messages: true,
            },
        ];
        let partners = ["K1ABC", "K1ABC", "W9XYZ"];
        for (request, partner) in requests.into_iter().zip(partners) {
            state.udp_request(request.clone());
            let now = state.qso.partner().map(|p| p.call.as_str());
            assert_eq!(now, Some(partner), "taken: {request:?}");
            assert!(!state.qso.tx_enabled(), "{request:?}");
            state.slot(period + 1);
            assert!(state.tx.is_none(), "{request:?}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// UDP Configure as WSJT-X takes it: the mode, Rx, DX Call and DX Grid as the operator types
    /// them, and "Generate Std Msgs"; only with requests accepted, and never a station the
    /// filter excludes.
    #[test]
    fn udp_configure_sets_what_the_operator_would() {
        use wsjtx_udp::Incoming;
        let configure = |mode: &str, rx_df, call: &str, grid: &str| Incoming::Configure {
            mode: mode.into(),
            rx_df,
            dx_call: call.into(),
            dx_grid: grid.into(),
            generate_messages: false,
        };
        let (mut state, _ev_rx, dir) = filtering(
            "engine-udp-configure",
            excluding(true, &["UA"]),
            Settings::default(),
        );
        state.udp_request(configure("FT4", Some(800), "K1ABC", "FN42"));
        assert_eq!(state.settings.mode, Mode::Ft8);
        assert!(state.qso.partner().is_none());
        let mut s = state.settings.clone();
        s.udp.accept_requests = true;
        state.command(EngineCommand::Settings(Box::new(s)));
        state.udp_request(configure("FT4", Some(800), "k1abc", "FN42"));
        assert_eq!(
            (state.settings.mode, state.settings.rx_hz),
            (Mode::Ft4, 800)
        );
        let partner = state.qso.partner().unwrap();
        assert_eq!(
            (partner.call.as_str(), partner.grid),
            ("K1ABC", Grid::parse("FN42"))
        );
        // Empty fields and "no change" leave everything; JT65 is not a mode here.
        state.udp_request(configure("JT65", None, "", ""));
        assert_eq!(
            (state.settings.mode, state.settings.rx_hz),
            (Mode::Ft4, 800)
        );
        assert_eq!(state.qso.partner().unwrap().call, "K1ABC");
        state.udp_request(configure("", Some(9000), "RA3XYZ", ""));
        assert_eq!(state.settings.rx_hz, 5000);
        assert_eq!(state.qso.partner().unwrap().call, "K1ABC");
        state.command(EngineCommand::Message {
            tx: Tx::Tx1,
            text: "K1ABC UR3PKI -10".into(),
        });
        state.udp_request(Incoming::Configure {
            mode: String::new(),
            rx_df: None,
            dx_call: String::new(),
            dx_grid: String::new(),
            generate_messages: true,
        });
        assert_eq!(state.qso.messages()[0], "K1ABC UR3PKI KN29");
        assert!(!state.qso.tx_enabled());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Waits for a file written in a thread of its own to be there, or to be gone.
    fn wait_until(what: impl Fn() -> bool) -> bool {
        for _ in 0..200 {
            if what() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    /// WSJT-X's "Save": "Save all" writes a period heard as WSJT-X writes it, the partner named
    /// in it; "Save decoded" only one anything was decoded in.
    #[test]
    fn save_writes_the_periods_heard_as_wsjtx_does() {
        let saving = |periods| settings::Save {
            periods,
            ..settings::Save::default()
        };
        let s = Settings {
            save: saving(SavePeriods::All),
            ..Settings::default()
        };
        let (mut state, _ev_rx, dir) = ur3pki("engine-save", s);
        // 2026-12-04 10:15:00 UTC.
        let period = state.timing.period_at(1_796_379_300_000);
        let samples = vec![7i16; state.timing.period_samples()];
        state.command(EngineCommand::DxCall("K1ABC".into()));
        state.heard_for_save(period, &samples);
        let saved = dir.join(settings::SAVE_DIR);
        let first = saved.join("261204_101500.wav");
        assert!(wait_until(|| first.exists()));
        assert!(wait_until(
            || crate::playback::read_wav(&first).is_ok_and(|s| s.len() == 180_000)
        ));
        let bytes = fs::read(&first).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(
            text.contains("Mode=FT8; Freq=14.074000; DXCall=K1ABC; DXGrid=\0"),
            "{text}"
        );
        assert!(text.contains("UR3PKI; KN29\0"));

        state.command(EngineCommand::Settings(Box::new(Settings {
            save: saving(SavePeriods::Decoded),
            ..state.settings.clone()
        })));
        let fast = |state: &mut State, period, decodes| {
            state.decoded(decoder::Output::Fast {
                generation: state.generation,
                period,
                decodes,
            });
        };
        state.heard_for_save(period + 1, &samples);
        fast(&mut state, period + 1, vec![]);
        state.heard_for_save(period + 2, &samples);
        fast(
            &mut state,
            period + 2,
            vec![decode("CQ K1ABC FN42", 1234.0, -7.0)],
        );
        assert!(wait_until(|| saved.join("261204_101530.wav").exists()));
        assert!(!saved.join("261204_101515.wav").exists(), "nothing decoded");
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's `CALL3.TXT`: a new partner's locator comes from it by itself, "Lookup" reads it
    /// again, "Add" puts the partner in its place and asks before it replaces a line.
    #[test]
    fn call3_gives_locators_and_takes_new_ones() {
        let (mut state, ev_rx, dir) = ur3pki("engine-call3", Settings::default());
        fs::write(dir.join(call3::FILE), "K1ABC,FN42MN,,,\nZZZZZZ\n").unwrap();
        state.call3 = call3::read(&dir).unwrap();
        let grid = |state: &State| state.qso.partner().and_then(|p| p.grid);
        state.command(EngineCommand::DxCall("K1ABC".into()));
        assert_eq!(grid(&state), Grid::parse("FN42MN"), "by itself");
        // Another square typed in stays; the file read again by "Lookup".
        state.command(EngineCommand::DxGrid(Grid::parse("FN31")));
        state.command(EngineCommand::LookupCall3);
        assert_eq!(grid(&state), Grid::parse("FN31"));
        // "Add": W9XYZ without a locator is refused, with one it goes in its place.
        state.command(EngineCommand::DxCall("W9XYZ".into()));
        let _ = ev_rx.try_iter().count();
        state.command(EngineCommand::AddToCall3 { replace: false });
        assert_eq!(warnings(&ev_rx), ["Please enter a valid grid locator"]);
        state.command(EngineCommand::DxGrid(Grid::parse("EN52")));
        state.command(EngineCommand::AddToCall3 { replace: false });
        let text = fs::read_to_string(dir.join(call3::FILE)).unwrap();
        assert_eq!(text, "K1ABC,FN42MN,,,\nW9XYZ,EN52,,,\nZZZZZZ\n");
        assert!(dir.join(call3::OLD).exists());
        // There already: the engine asks, and replaces only when told to.
        state.command(EngineCommand::DxCall("K1ABC".into()));
        state.command(EngineCommand::DxGrid(Grid::parse("FN31")));
        let _ = ev_rx.try_iter().count();
        state.command(EngineCommand::AddToCall3 { replace: false });
        let asked = ev_rx.try_iter().find_map(|e| match e {
            EngineEvent::Call3Has(line) => Some(line),
            _ => None,
        });
        assert_eq!(asked.as_deref(), Some("K1ABC,FN42MN,,,"));
        state.command(EngineCommand::AddToCall3 { replace: true });
        let text = fs::read_to_string(dir.join(call3::FILE)).unwrap();
        assert!(text.starts_with("K1ABC,FN31,,,\n"), "{text}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// A folder looked into: the save folder first, the configuration folder while there is
    /// none; one that is not there is told.
    #[test]
    fn browse_lists_a_folder() {
        let (mut state, ev_rx, dir) = ur3pki("engine-browse", Settings::default());
        let folder = |rx: &mpsc::Receiver<EngineEvent>| {
            rx.try_iter().find_map(|e| match e {
                EngineEvent::Folder(f) => Some(f),
                _ => None,
            })
        };
        let _ = ev_rx.try_iter().count();
        state.command(EngineCommand::Browse {
            dir: None,
            wav: true,
        });
        assert_eq!(folder(&ev_rx).map(|f| f.path), Some(dir.clone()));
        fs::create_dir_all(dir.join(settings::SAVE_DIR)).unwrap();
        fs::write(dir.join(settings::SAVE_DIR).join("261220_101500.wav"), b"").unwrap();
        state.command(EngineCommand::Browse {
            dir: None,
            wav: true,
        });
        let f = folder(&ev_rx).unwrap();
        assert_eq!(f.path, dir.join(settings::SAVE_DIR));
        assert_eq!(f.wavs, ["261220_101500.wav"]);
        state.command(EngineCommand::Browse {
            dir: Some(dir.join("none")),
            wav: false,
        });
        assert!(folder(&ev_rx).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's "Delete all *.wav && *.c2 files in SaveDir": the recordings "Save" made go, the
    /// rest of the folder stays, and the operator is told how many.
    #[test]
    fn delete_saved_takes_the_recordings_save_made() {
        let (mut state, ev_rx, dir) = ur3pki("engine-delete-saved", Settings::default());
        let save = dir.join(settings::SAVE_DIR);
        fs::create_dir_all(&save).unwrap();
        fs::write(save.join("261220_101500.wav"), b"RIFF").unwrap();
        fs::write(save.join("notes.wav"), b"kept").unwrap();
        let _ = ev_rx.try_iter().count();
        state.command(EngineCommand::DeleteSaved);
        assert!(!save.join("261220_101500.wav").exists());
        assert!(save.join("notes.wav").exists());
        let told = ev_rx.try_iter().any(|e| {
            matches!(e, EngineEvent::Notice(n) if n.text.starts_with("Saved files deleted in") && n.text.ends_with(": 1"))
        });
        assert!(told);
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's "Remove saved files after 30 days": the old files "Save" made go, the rest stay.
    #[test]
    fn saved_files_go_after_30_days() {
        let s = Settings {
            save: settings::Save {
                remove_after_30_days: true,
                ..settings::Save::default()
            },
            ..Settings::default()
        };
        let (mut state, _ev_rx, dir) = ur3pki("engine-save-old", s);
        let saved = dir.join(settings::SAVE_DIR);
        fs::create_dir_all(&saved).unwrap();
        let (old, new) = (
            saved.join("261020_101500.wav"),
            saved.join("261204_101500.wav"),
        );
        for path in [&old, &new] {
            fs::write(path, b"RIFF").unwrap();
        }
        let long_ago = SystemTime::now() - Duration::from_hours(40 * 24);
        let file = fs::File::options().write(true).open(&old).unwrap();
        file.set_modified(long_ago).unwrap();
        drop(file);
        state.tick(now_ms());
        assert!(wait_until(|| !old.exists()));
        assert!(new.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    /// A transmission as the sound card sends it, keyed at the start of `period`.
    fn keyed_run(period: i64, freq: u32, xit: i64) -> TxRun {
        TxRun {
            id: 0,
            period,
            text: "CQ UR3PKI KN29".into(),
            freq,
            ptt_at: 0.0,
            end_ms: f64::MAX,
            on: true,
            simulated: false,
            xit,
        }
    }

    /// WSJT-X's split (`setXIT`): the audio goes out in 1500–1999 Hz and the transceiver off the
    /// dial by the difference, which holds while PTT is on; nothing without CAT. The transceiver
    /// has the Tx dial before PTT and leaves split when the transmission is over and the sound
    /// card is off.
    #[test]
    fn split_keeps_the_audio_in_1500_to_2000_hz() {
        assert_eq!(
            [200, 1499, 1500, 2600, 3999].map(xit_of),
            [-1500, -500, 0, 1000, 2000]
        );
        assert_eq!(
            [200, 2600, 3999].map(|f| audio_hz(f, xit_of(f))),
            [1700, 1600, 1999]
        );
        let s = Settings {
            tx_hz: 2600,
            rig: settings::Rig {
                split: Split::Rig,
                ..settings::Rig::default()
            },
            ..Settings::default()
        };
        let (mut state, _ev_rx, dir) = ur3pki("engine-split", s);
        assert_eq!(state.fresh_xit(), 0, "no CAT, no split");
        let (port, log) = crate::rig::tests::fake_rigctld(true);
        let rig = settings::Rig {
            kind: RigKind::Rigctld,
            port,
            ptt: PttMethod::Cat,
            ..state.settings.rig.clone()
        };
        state.command(EngineCommand::Settings(Box::new(Settings {
            rig,
            ..state.settings.clone()
        })));
        let period = state.timing.period_at(now_ms() as i64) + 1;
        state.transmit(period, "CQ UR3PKI KN29".into());
        let run = state.tx.as_ref().unwrap();
        assert_eq!((run.freq, run.xit), (2600, 1000));
        state.halt();
        // Tune's XIT holds while it lasts: a new Tx frequency moves only the audio.
        state.command(EngineCommand::Tune(true));
        assert_eq!(state.tune.as_ref().unwrap().xit, 1000);
        state.command(EngineCommand::TxFrequency(2100));
        assert_eq!(audio_hz(state.settings.tx_hz, state.xit()), 1100);
        state.command(EngineCommand::Tune(false));
        assert_eq!(state.xit(), 500);
        // The sound card's transmission: the transceiver hears of the Tx dial before PTT, and of
        // no split once it is over and PTT is off, "Monitor" being off.
        assert_eq!(state.split_sent, None);
        state.tx = Some(TxRun {
            end_ms: 0.0,
            ..keyed_run(period, 2100, 500)
        });
        state.update_split();
        assert_eq!(state.split_sent, Some(14_074_500));
        state.end_tx();
        assert_eq!(state.split_sent, Some(14_074_500));
        state.tick(now_ms() + PTT_TAIL_MS);
        assert_eq!(state.split_sent, None);
        drop(state);
        // PTT off first from the halt and from Tune's Stop, which release it whatever the state.
        let told = crate::rig::tests::commands(&log);
        assert_eq!(
            told,
            [
                "T 0",
                "T 0",
                "I 14074500",
                "S 1 VFOB",
                "T 0",
                "S 0 VFOA",
                "T 0",
                "T 0"
            ]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's end of a transmission (`stopTx`, `stopTx2`): PTT stays on until 200 ms past the
    /// end of the time to transmit, which is the audio and a second; the next transmission takes
    /// it over, and a halt releases it at once.
    #[test]
    fn ptt_stays_on_past_the_audio_as_in_wsjtx() {
        let (mut state, _ev_rx, dir) = ur3pki("engine-ptt-tail", Settings::default());
        let (port, log) = crate::rig::tests::fake_rigctld(true);
        let rig = settings::Rig {
            kind: RigKind::Rigctld,
            port,
            ptt: PttMethod::Cat,
            ..state.settings.rig.clone()
        };
        state.command(EngineCommand::Settings(Box::new(Settings {
            rig,
            ..state.settings.clone()
        })));
        let period = state.timing.period_at(now_ms() as i64);
        let done = |state: &mut State, id: u64, end_ms: f64| {
            state.tx = Some(TxRun {
                id,
                end_ms,
                ..keyed_run(period, 1500, 0)
            });
            state.input(Input::TxDone(id));
            assert!(state.tx.is_none());
            state.ptt_tail.as_ref().unwrap().until
        };
        // The audio ends on time: FT8's starts half a second into its time to transmit, so that
        // goes on for half a second more, and PTT for 200 ms after it.
        let end_ms = now_ms() + 60_000.0;
        let until = done(&mut state, 1, end_ms);
        assert_eq!(until, end_ms + 500.0 + PTT_TAIL_MS);
        assert!(state.keyed());
        state.tick(until - 1.0);
        assert!(state.keyed());
        state.tick(until);
        assert!(!state.keyed());
        // The sound card was late with it: 200 ms from when it says the audio has gone.
        let before = now_ms();
        let until = done(&mut state, 2, 0.0);
        assert!((before + PTT_TAIL_MS..=now_ms() + PTT_TAIL_MS).contains(&until));
        // A halt releases PTT at once.
        state.halt();
        assert!(!state.keyed());
        // So does another band: the transceiver does not leave this one with PTT on.
        done(&mut state, 3, 0.0);
        state.command(EngineCommand::Dial(7_074_000));
        assert!(!state.keyed());
        // The next transmission takes the PTT over: it does not go off in between.
        done(&mut state, 4, 0.0);
        state.tx = Some(TxRun {
            on: false,
            ..keyed_run(period + 2, 1500, 0)
        });
        state.tick(now_ms());
        assert!(state.ptt_tail.is_none() && state.keyed());
        state.tick(now_ms() + 60_000.0);
        assert!(state.keyed());
        drop(state);
        assert_eq!(
            crate::rig::tests::commands(&log),
            ["T 0", "T 0", "T 0", "T 0", "F 7074000", "T 1", "T 0", "T 0"]
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's `setFreq4`: a Tx frequency picked on the waterfall moves the transmission of the
    /// period there at once, the interfaces told (`m_restart`); one typed in waits for the next
    /// transmission.
    #[test]
    fn a_click_on_the_waterfall_moves_the_transmission_at_once() {
        let (mut state, ev_rx, dir) = ur3pki("engine-tx-click", Settings::default());
        let period = state.timing.period_at(now_ms() as i64) + 1;
        state.command(EngineCommand::DxCall("K1ABC".into()));
        state.command(EngineCommand::TxFirst(period.rem_euclid(2) == 0));
        state.command(EngineCommand::EnableTx);
        state.slot(period);
        state.tick(state.timing.start_ms(period) as f64 + 100.0);
        let was = state.settings.tx_hz;
        state.command(EngineCommand::TxFrequency(was + 300));
        assert_eq!(state.settings.tx_hz, was + 300);
        assert_eq!(state.tx.as_ref().unwrap().freq, was, "typed in");
        state.command(EngineCommand::TxFrequencyNow(was + 700));
        let run = state.tx.as_ref().unwrap();
        assert_eq!((run.period, run.freq, run.on), (period, was + 700, true));
        assert_eq!(state.tx_periods.iter().filter(|&&p| p == period).count(), 1);
        let told = ev_rx.try_iter().filter_map(|e| match e {
            EngineEvent::Transmit(t) => Some((t.on, t.text, t.freq)),
            _ => None,
        });
        let text = "K1ABC UR3PKI KN29".to_string();
        assert_eq!(
            told.collect::<Vec<_>>(),
            [(true, text.clone(), was), (true, text, was + 700)],
            "on the air all along"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's "Allow Tx frequency changes while transmitting" (`transmitDisplay`, `setXIT`,
    /// `setRig`). Off: on the air with split the Tx frequency and "Hold Tx Freq" are not the
    /// operator's to change, and the transceiver hears of no frequency while PTT is on. On: it
    /// hears at once, and the transmission moved on the waterfall takes a new Tx dial.
    #[test]
    fn frequencies_wait_for_ptt_unless_the_settings_allow_them() {
        let s = Settings {
            tx_hz: 2100,
            rig: settings::Rig {
                split: Split::Rig,
                ..settings::Rig::default()
            },
            ..Settings::default()
        };
        let (mut state, _ev_rx, dir) = ur3pki("engine-qsy", s);
        let (port, log) = crate::rig::tests::fake_rigctld(true);
        let rig = settings::Rig {
            kind: RigKind::Rigctld,
            port,
            ptt: PttMethod::Cat,
            ..state.settings.rig.clone()
        };
        state.command(EngineCommand::Settings(Box::new(Settings {
            rig,
            ..state.settings.clone()
        })));
        let period = state.timing.period_at(now_ms() as i64);
        // Keyed as a transmission is: the Tx dial, then PTT.
        let on_air = |state: &mut State| {
            state.tx = Some(TxRun {
                on: false,
                end_ms: 0.0,
                ..keyed_run(period, 2100, 500)
            });
            state.update_split();
            state.tick(0.0);
            assert!(state.tx.as_ref().is_some_and(|r| r.on));
        };
        on_air(&mut state);
        assert_eq!(state.split_sent, Some(14_074_500));
        state.command(EngineCommand::TxFrequency(700));
        state.command(EngineCommand::TxFrequencyNow(700));
        state.command(EngineCommand::Settings(Box::new(Settings {
            tx_hz: 700,
            hold_tx: true,
            ..state.settings.clone()
        })));
        assert_eq!(
            (state.settings.tx_hz, state.settings.hold_tx),
            (2100, false)
        );
        // The dial moves in the band: the transmission goes on where it is.
        state.command(EngineCommand::Dial(14_075_000));
        assert_eq!(state.settings.dial_hz, 14_075_000);
        assert!(state.dial_held && state.tx.is_some());
        assert_eq!(state.split_sent, Some(14_074_500));
        state.end_tx();
        assert!(state.dial_held, "PTT is still on");
        state.tick(now_ms() + PTT_TAIL_MS);
        assert!(!state.dial_held);
        // Off the air the Tx frequency is the operator's again.
        state.command(EngineCommand::TxFrequency(2100));
        assert_eq!(state.settings.tx_hz, 2100);

        state.command(EngineCommand::Settings(Box::new(Settings {
            tx_qsy_allowed: true,
            ..state.settings.clone()
        })));
        on_air(&mut state);
        assert_eq!(state.split_sent, Some(14_075_500));
        state.command(EngineCommand::Dial(14_076_000));
        assert!(!state.dial_held);
        assert_eq!(state.split_sent, Some(14_076_500));
        // Typed in: the next transmission takes it, and the Tx dial stays for this one.
        state.command(EngineCommand::TxFrequency(1200));
        let run = state.tx.as_ref().unwrap();
        assert_eq!((state.settings.tx_hz, run.freq, run.xit), (1200, 2100, 500));
        assert_eq!(state.split_sent, Some(14_076_500));
        // Picked on the waterfall: the audio stays in 1500–2000 Hz at the new Tx dial.
        state.command(EngineCommand::TxFrequencyNow(700));
        let run = state.tx.as_ref().unwrap();
        assert_eq!((run.freq, run.xit, run.on), (700, -1000, true));
        assert_eq!(audio_hz(run.freq, run.xit), 1700);
        assert_eq!(state.split_sent, Some(14_075_000));
        // Tune's tone follows the Tx frequency with its Tx dial.
        state.halt();
        state.command(EngineCommand::Tune(true));
        state.command(EngineCommand::TxFrequency(2600));
        assert_eq!(state.tune.as_ref().unwrap().xit, 1000);
        state.command(EngineCommand::Tune(false));
        drop(state);
        let told = crate::rig::tests::commands(&log);
        // The Tx dial when the transmission is taken up, and again as PTT goes on.
        let keyed = |tx: &str| [tx, "S 1 VFOB", tx, "S 1 VFOB", "T 1"].map(String::from);
        assert_eq!(told[..5], keyed("I 14074500"));
        // Nothing while PTT is on; the dial when it is off, and no split with the sound card off.
        assert_eq!(told[5..8], ["T 0", "F 14075000", "S 0 VFOA"], "held");
        assert_eq!(told[8..13], keyed("I 14075500"));
        // Allowed: the Tx dial at once for the new dial and for the frequency picked on the
        // waterfall. The dial itself still waits for PTT to go off, with split.
        let at_once = ["I 14076500", "S 1 VFOB", "I 14075000", "S 1 VFOB"];
        assert_eq!(told[13..17], at_once, "PTT on all along");
        assert_eq!(told[17..20], ["T 0", "F 14076000", "S 0 VFOA"], "the halt");
        // Tune's start and the engine's end, twice over: they release PTT whatever the state.
        assert_eq!(told[20..], ["T 0", "T 0", "T 0"]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X sets a Hound's Tx frequency when a transmission starts (`guiUpdate`), not when one
    /// under way takes another message (`m_restart`): the R-report that takes the place of a call
    /// on the air goes where the Fox gave the report, and so does the first one after it.
    #[test]
    fn a_hounds_r_report_in_place_of_its_call_is_not_one_sent() {
        let s = Settings {
            hound: true,
            tx_hz: 500,
            rx_hz: 600,
            ..Settings::default()
        };
        let (mut state, _ev_rx, dir) = ur3pki("engine-hound-restart", s);
        state.command(EngineCommand::DxCall("KH7Z".into()));
        state.command(EngineCommand::EnableTx);
        let mut period = state.timing.period_at(now_ms() as i64) + 1;
        period += period.rem_euclid(2) ^ 1;
        state.slot(period);
        state.tick(state.timing.start_ms(period) as f64 + 100.0);
        assert_eq!(state.tx.as_ref().unwrap().text, "KH7Z UR3PKI KN29");
        // The Fox's report, found late: the call on the air gives way to the R-report.
        state.decoded(decoder::Output::Background {
            generation: state.generation,
            period: period - 1,
            decode: decode("W9XYZ RR73; UR3PKI <KH7Z> -12", 660.0, -9.0),
        });
        let run = state.tx.as_ref().unwrap();
        assert_eq!(
            (run.period, run.text.as_str(), run.freq),
            (period, "KH7Z UR3PKI R-09", 660)
        );
        let fast = |state: &mut State, period| {
            state.decoded(decoder::Output::Fast {
                generation: state.generation,
                period,
                decodes: vec![decode("K1ABC RR73; W9XYZ <KH7Z> -10", 600.0, -11.0)],
            });
        };
        fast(&mut state, period + 1);
        let run = state.tx.as_ref().unwrap();
        assert_eq!((run.period, run.freq), (period + 2, 660), "the first sent");
        fast(&mut state, period + 3);
        let run = state.tx.as_ref().unwrap();
        assert_eq!(
            (run.period, run.freq),
            (period + 4, 360),
            "300 Hz off after"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's "Rig:" and "Port:" lists: Hamlib's transceivers by name, or why there are
    /// none; the serial ports either way.
    #[test]
    fn the_transceivers_hamlib_knows_are_listed() {
        let rigs = |path: &str| {
            let s = Settings {
                rig: settings::Rig {
                    hamlib: path.into(),
                    ..settings::Rig::default()
                },
                ..Settings::default()
            };
            let (mut state, ev_rx, dir) = ur3pki("engine-rigs", s);
            state.command(EngineCommand::ListRigs);
            let _ = fs::remove_dir_all(&dir);
            ev_rx
                .try_iter()
                .find_map(|e| match e {
                    EngineEvent::Rigs(r) => Some(r),
                    _ => None,
                })
                .unwrap()
        };
        let none = rigs("/nowhere/libhamlib.so.4");
        assert!(none.models.is_empty() && none.hamlib.is_empty());
        // OmniRig's rigs with no Hamlib too, where there is OmniRig.
        assert_eq!(none.omnirig, cfg!(windows));
        assert_eq!(none.library, "/nowhere/libhamlib.so.4");
        let error = none.hamlib_error.unwrap();
        assert!(error.contains("/nowhere/libhamlib.so.4"), "{error}");
        let path = std::env::var("FTS_HAMLIB").unwrap_or_default();
        let Some(loaded) = hamlib::tests::hamlib() else {
            return;
        };
        let rigs = rigs(&path);
        assert!(rigs.hamlib.starts_with("Hamlib"), "{}", rigs.hamlib);
        assert_eq!(rigs.hamlib_error, None);
        // The file given, or the system's when none is.
        assert_eq!(rigs.library, loaded.path().display().to_string());
        let names: Vec<&str> = rigs.models.iter().map(|m| m.name.as_str()).collect();
        let mut sorted = names.clone();
        sorted.sort_by_key(|n| n.to_lowercase());
        assert_eq!(names, sorted, "by name, as WSJT-X lists them");
        assert!(!names.contains(&"Hamlib NET rigctl") && !names.contains(&"Hamlib Dummy"));
        let ts480 = rigs
            .models
            .iter()
            .find(|m| m.name == "Kenwood TS-480")
            .unwrap();
        assert_eq!(ts480.port, CatPort::Serial);
        assert!(ts480.cat_ptt);
    }

    /// WSJT-X halts the transmission when CAT fails (`handle_transceiver_failure`), and "Enable
    /// Tx" with it; a failure told before does not halt the next one.
    #[test]
    fn a_failing_cat_halts_the_transmission() {
        let (mut state, ev_rx, dir) = ur3pki("engine-cat-fails", Settings::default());
        let period = state.timing.period_at(now_ms() as i64) + 1;
        let refused = RigStatus {
            connected: true,
            error: Some("rigctld: I 14074500: RPRT -11".into()),
            ..RigStatus::default()
        };
        state.rig_changed(refused.clone(), 0);
        state.command(EngineCommand::EnableTx);
        state.tx = Some(keyed_run(period, 1500, 0));
        state.rig_changed(refused.clone(), 0);
        assert!(state.tx.is_some() && state.qso.tx_enabled(), "told before");
        let connected = RigStatus {
            connected: true,
            ..RigStatus::default()
        };
        state.rig_changed(connected, 0);
        state.rig_changed(refused, 0);
        assert!(state.tx.is_none() && !state.qso.tx_enabled());
        let stopped = ev_rx.try_iter().any(|e| {
            matches!(e, EngineEvent::Notice(n)
                if n.text == "rigctld: I 14074500: RPRT -11: transmission stopped")
        });
        assert!(stopped);
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X's "Halt Tx when SWR > 2.5": the transmission halts as the SWR goes over it, once
    /// while it stays over it; with the box off it goes on.
    #[test]
    fn a_high_swr_halts_the_transmission() {
        let rig = settings::Rig {
            meters: true,
            halt_swr: true,
            ..settings::Rig::default()
        };
        let s = Settings {
            rig,
            ..Settings::default()
        };
        let (mut state, ev_rx, dir) = ur3pki("engine-swr", s);
        let period = state.timing.period_at(now_ms() as i64) + 1;
        let swr = |value: Option<f32>| RigStatus {
            connected: true,
            ptt: value.is_some(),
            meters: vec![Meter {
                kind: MeterKind::Swr,
                value,
            }],
            ..RigStatus::default()
        };
        let transmit = |state: &mut State| {
            state.command(EngineCommand::EnableTx);
            state.tx = Some(keyed_run(period, 1500, 0));
        };
        let halted = |rx: &mpsc::Receiver<EngineEvent>| {
            let text = "SWR 3.1 > 2.5: transmission stopped, check the antenna";
            rx.try_iter()
                .filter(|e| matches!(e, EngineEvent::Notice(n) if n.text == text))
                .count()
        };
        transmit(&mut state);
        state.rig_changed(swr(Some(2.5)), 0);
        assert!(state.tx.is_some() && state.qso.tx_enabled());
        state.rig_changed(swr(Some(3.1)), 0);
        assert!(state.tx.is_none() && !state.qso.tx_enabled());
        assert_eq!(halted(&ev_rx), 1);
        state.rig_changed(swr(Some(3.1)), 0);
        assert_eq!(halted(&ev_rx), 0, "once");
        state.rig_changed(swr(None), 0);
        transmit(&mut state);
        state.rig_changed(swr(Some(3.1)), 0);
        assert_eq!(halted(&ev_rx), 1, "over it again");
        state.rig_changed(swr(None), 0);
        let off = Settings {
            rig: settings::Rig {
                halt_swr: false,
                ..state.settings.rig.clone()
            },
            ..state.settings.clone()
        };
        state.command(EngineCommand::Settings(Box::new(off)));
        transmit(&mut state);
        state.rig_changed(swr(Some(3.1)), 0);
        assert!(state.tx.is_some() && halted(&ev_rx) == 0);
        let _ = fs::remove_dir_all(&dir);
    }

    /// WSJT-X warns a Hound with CAT and no split, once a session (`on_actionFT8_triggered`).
    #[test]
    fn a_hound_with_no_split_is_warned_once() {
        let s = Settings {
            rig: settings::Rig {
                kind: RigKind::Rigctld,
                port: 1,
                ..settings::Rig::default()
            },
            ..Settings::default()
        };
        let (mut state, ev_rx, dir) = ur3pki("engine-hound-split", s);
        let hound = |state: &mut State, hound: bool| {
            let s = Settings {
                hound,
                ..state.settings.clone()
            };
            state.command(EngineCommand::Settings(Box::new(s)));
        };
        let warned = |rx: &mpsc::Receiver<EngineEvent>| {
            let split =
                |e: &EngineEvent| matches!(e, EngineEvent::Notice(n) if n.text.contains("Split"));
            rx.try_iter().filter(split).count()
        };
        hound(&mut state, true);
        assert_eq!(warned(&ev_rx), 1);
        hound(&mut state, false);
        hound(&mut state, true);
        assert_eq!(warned(&ev_rx), 0, "once");
        let _ = fs::remove_dir_all(&dir);
    }
}
