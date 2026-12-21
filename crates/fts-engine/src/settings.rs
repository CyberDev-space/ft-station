// SPDX-License-Identifier: GPL-3.0-only
//! The settings: one JSON file in the operating system's configuration folder, shared by both
//! builds, so the operator can move from one to the other and lose nothing.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use fts_core::Mode;
/// WSJT-Z's filtering, for an interface that sets it.
pub use fts_core::alerts::{Alerts, Sound};
/// A continent, for an interface that sets the country filter's.
pub use fts_core::cty::Continent;
pub use fts_core::filtering::{CqTargets, Filtering, MIN_SIGNAL_OFF, News, Prefixes};
use fts_core::grid::Grid;
pub use fts_core::highlight::Highlighting;
pub use fts_core::ignore::IgnoreList;
use fts_core::qso::{Automation, Limits};
/// WSJT-Z's options of auto-call and Auto CQ, for an interface that sets them.
pub use fts_core::qso::{ModeSwitch, Priority};

/// The settings file in the configuration folder.
pub const SETTINGS_FILE: &str = "settings.json";
/// The log, unless the settings name another.
pub const LOG_FILE: &str = "ft-station_log.adi";
/// The country list, unless the settings name another. It is not shipped: WSJT-X's `cty.dat`, or
/// the newest from country-files.com, goes here.
pub const CTY_FILE: &str = "cty.dat";
/// Where WSJT-X's "Save" writes, in the configuration folder unless the settings name another
/// folder: WSJT-X's `save` in its data folder.
pub const SAVE_DIR: &str = "save";

/// Where `cty.dat` is looked for when the configuration folder has none: beside the program, then
/// where WSJT-X keeps its own ([`wsjtx_cty_files`]).
pub fn cty_files() -> Vec<PathBuf> {
    let exe = std::env::current_exe().ok();
    let beside = exe.and_then(|exe| Some(exe.parent()?.join(CTY_FILE)));
    beside.into_iter().chain(wsjtx_cty_files()).collect()
}

/// Where WSJT-X keeps the `cty.dat` it reads (`AD1CCty`), in its order: the one downloaded into
/// its data folder, then the one it was installed with.
pub fn wsjtx_cty_files() -> Vec<PathBuf> {
    // Qt's `DataLocation`: `%LOCALAPPDATA%\WSJT-X`, `~/.local/share/WSJT-X`,
    // `~/Library/Application Support/WSJT-X`.
    let mut files: Vec<PathBuf> = dirs::data_local_dir()
        .map(|d| d.join("WSJT-X").join(CTY_FILE))
        .into_iter()
        .collect();
    // Its `share/wsjtx` beside `bin`, where its installer puts it.
    #[cfg(windows)]
    files.push(PathBuf::from(r"C:\WSJT\wsjtx\share\wsjtx").join(CTY_FILE));
    #[cfg(target_os = "macos")]
    files.push(PathBuf::from("/Applications/wsjtx.app/Contents/share/wsjtx").join(CTY_FILE));
    #[cfg(all(unix, not(target_os = "macos")))]
    files.extend(
        ["/usr/share/wsjtx", "/usr/local/share/wsjtx"].map(|d| PathBuf::from(d).join(CTY_FILE)),
    );
    files
}

/// The folder the program keeps its settings, log and `cty.dat` in: `~/.config/ft-station` on
/// Linux, `%APPDATA%\ft-station` on Windows, `~/Library/Application Support/ft-station` on macOS.
pub fn default_config_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("ft-station"))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The station's callsign.
    pub my_call: String,
    /// Its locator, four or six characters; empty when not set.
    pub my_grid: String,
    pub mode: Mode,
    /// The dial frequency, Hz.
    pub dial_hz: u64,
    /// The Rx and Tx frequencies in the passband, Hz.
    pub rx_hz: u32,
    pub tx_hz: u32,
    /// "Hold Tx Freq": picking a decode moves the Rx frequency only.
    pub hold_tx: bool,
    /// WSJT-X's "CQ only": Band Activity shows CQ and QRZ, and with "Highlight also messages with
    /// 73 or RR73" or "Treat 73's as CQ" the messages that sign off ("CQ/73"); WSJT-Z keeps what
    /// calls me there too. A Hound has no such box.
    pub cq_only: bool,
    /// WSJT-Z's "Treat 73's as CQ" ("CQonlyIncl73"): "CQ only" keeps the messages that sign off,
    /// and auto-call calls the one who signed off as it calls a CQ. Turned on, it holds the Tx
    /// frequency, as in WSJT-Z.
    pub treat_73: bool,
    /// WSJT-X's Hound ("Special operating activity: Hound", the "H" button): FT8's DXpedition
    /// mode on the side of the stations that call the Fox. FT8 only, with no Auto CQ or auto-call.
    pub hound: bool,
    /// WSJT-X's "Rx All Freqs": a Hound decodes above 1000 Hz too, where the other Hounds call.
    pub rx_all_freqs: bool,
    pub automation: Automation,
    /// Whom auto-call calls first: the plan's order or one of WSJT-Z's "Priority".
    pub priority: Priority,
    /// WSJT-Z's "Mode switching" between auto-call and Auto CQ.
    pub mode_switch: ModeSwitch,
    /// WSJT-Z's free Tx frequency: its "Auto" by "Tx", and its "Find free freq after auto
    /// band/mode change".
    pub free_freq: FreeFreq,
    /// WSJT-Z's filtering of Band Activity: its "Filtering", "Min Signal", and its tabs
    /// "Filtering" and "Prefixes".
    pub filtering: Filtering,
    /// The audio alerts: the fork's settings tab "Alerts" and WSJT-Z's main tab ([`Alerts`]).
    pub alerts: Alerts,
    /// WSJT-Z's ignore list.
    pub ignore: Ignore,
    /// RR73 rather than RRR in Tx4: WSJT-X's double-click on Tx4.
    pub rr73: bool,
    /// WSJT-X's double-click on Tx1, which disables it: a QSO starts with the report (Tx2).
    pub skip_tx1: bool,
    /// WSJT-X's "Tx Macros": the free texts Tx5 offers, as they go out, each once.
    pub macros: Vec<String>,
    pub limits: Limits,
    /// WSJT-X's "Tx watchdog", minutes: this long with transmitting allowed and nothing from the
    /// operator or a partner, and the permission goes. 0 is off; WSJT-X's default is 6.
    pub tx_watchdog: u32,
    /// WSJT-X's "Tune watchdog", seconds: Tune stops after this long. 0 is off; WSJT-X's default
    /// is 90, and its field goes to 300.
    pub tune_watchdog: u32,
    /// WSJT-X's "Allow Tx frequency changes while transmitting". Off, as WSJT-X has it, the
    /// transceiver hears of no frequency while PTT is on, and with split the Tx frequency is not
    /// the operator's to change then: some transceivers take no CAT commands while transmitting.
    pub tx_qsy_allowed: bool,
    /// WSJT-X's "Double-click on call sets Tx enable" ("QuickCall", on by default): the
    /// operator's double-click on a decode, or on a station in the queue, allows transmitting as
    /// "Enable Tx" does. A server's Reply and Pounce never do (rule 5).
    pub quick_call: bool,
    /// The program's own clock, by time servers.
    pub clock: Clock,
    pub display: Display,
    pub decoding: Decoding,
    /// WSJT-X's "Wide Graph": what the waterfall shows and how.
    pub waterfall: Waterfall,
    /// WSJT-X's "Colors" tab: the colours of decodes.
    pub highlighting: Highlighting,
    /// The language of the window and the page, one for both; `None`: each takes its own, the
    /// system's or the browser's.
    pub lang: Option<Lang>,
    /// WSJT-X's "View → Use Dark Style" ("DarkStyle"), the window's and the page's alike. On by
    /// default, unlike WSJT-X's: the program was dark before it had the choice.
    pub dark_style: bool,
    /// WSJT-X's "File → Open": what was opened last, in the window or on the page.
    pub recordings: Recordings,
    pub audio: Audio,
    pub save: Save,
    pub rig: Rig,
    pub udp: Udp,
    pub n1mm: N1mm,
    pub psk_reporter: PskReporter,
    pub site: Site,
    /// The web build's page. The window build has none and keeps this as it finds it.
    pub web: Web,
    /// The QRZ.com account; its password is set with `EngineCommand::QrzPassword`.
    pub qrz_user: String,
    pub filter: Filter,
    /// `cty.dat`; `None` is [`CTY_FILE`] in the configuration folder.
    pub cty_file: Option<PathBuf>,
    /// The ADIF log; `None` is [`LOG_FILE`] in the configuration folder.
    pub log_file: Option<PathBuf>,
    pub log_window: LogWindow,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            my_call: String::new(),
            my_grid: String::new(),
            mode: Mode::Ft8,
            dial_hz: 14_074_000,
            rx_hz: 1500,
            tx_hz: 1500,
            hold_tx: false,
            cq_only: false,
            treat_73: false,
            hound: false,
            rx_all_freqs: false,
            automation: Automation::Manual,
            priority: Priority::default(),
            mode_switch: ModeSwitch::default(),
            free_freq: FreeFreq::default(),
            filtering: Filtering::default(),
            alerts: Alerts::default(),
            ignore: Ignore::default(),
            rr73: true,
            skip_tx1: false,
            // WSJT-X's.
            macros: vec!["TNX 73 GL".into()],
            limits: Limits::default(),
            tx_watchdog: 6,
            tune_watchdog: 90,
            tx_qsy_allowed: false,
            quick_call: true,
            clock: Clock::default(),
            display: Display::default(),
            decoding: Decoding::default(),
            waterfall: Waterfall::default(),
            highlighting: Highlighting::default(),
            lang: None,
            dark_style: true,
            recordings: Recordings::default(),
            audio: Audio::default(),
            save: Save::default(),
            rig: Rig::default(),
            udp: Udp::default(),
            n1mm: N1mm::default(),
            psk_reporter: PskReporter::default(),
            site: Site::default(),
            web: Web::default(),
            qrz_user: String::new(),
            filter: Filter::default(),
            cty_file: None,
            log_file: None,
            log_window: LogWindow::default(),
        }
    }
}

/// The program's clock: the computer's, or kept by time servers (SNTP) without changing the
/// computer's. Off by default: most computers keep their clocks right by themselves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clock {
    pub sync: bool,
    /// The servers asked, "name" or "name:port"; the answer that came back fastest is taken.
    pub servers: Vec<String>,
}

impl Default for Clock {
    fn default() -> Self {
        Clock {
            sync: false,
            servers: vec!["pool.ntp.org".into(), "time.cloudflare.com".into()],
        }
    }
}

/// WSJT-X's "Display" on its "General" tab: how "Band Activity" shows the decodes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Display {
    /// "Blank line between decoding periods": a line before a period's first decode.
    pub blank_line: bool,
    /// "Show blank line with time stamp": the line carries the period's date and time, the band
    /// and the mode.
    pub blank_line_time: bool,
    /// "Show principal prefix instead of country name".
    pub principal_prefix: bool,
}

/// WSJT-X 3.0's: both lines on (`Configuration.cpp`, "InsertBlank" and "DetailedBlank").
impl Default for Display {
    fn default() -> Self {
        Display {
            blank_line: true,
            blank_line_time: true,
            principal_prefix: false,
        }
    }
}

impl Settings {
    /// The locator, if the one set is one.
    pub fn grid(&self) -> Option<Grid> {
        Grid::parse(&self.my_grid)
    }

    /// The callsign as it is sent: upper case, no blanks.
    pub fn call(&self) -> String {
        self.my_call.trim().to_ascii_uppercase()
    }
}

/// WSJT-Z's free Tx frequency (`Configuration.cpp`: `autoTXFreq`, `autoFreqWide`): where its
/// "Auto" by "Tx" looks ([`fts_core::slots`]), and whether mode switching's Auto CQ starts there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FreeFreq {
    /// "Find free freq after auto band/mode change": Auto CQ's turn under mode switching starts
    /// on a free frequency.
    pub after_switch: bool,
    /// "Wide (200-3000)", else "Narrow (500-2000)".
    pub wide: bool,
    /// The program's own "Keep Tx on a quiet frequency": with Tx enabled and no QSO under way,
    /// the Tx frequency moves to the quietest place of its half-minute when its own has 10 dB
    /// more power, unless "Hold Tx Freq".
    pub follow: bool,
}

impl Default for FreeFreq {
    /// WSJT-Z's: not after a switch, wide.
    fn default() -> Self {
        FreeFreq {
            after_switch: false,
            wide: true,
            follow: false,
        }
    }
}

/// WSJT-Z's ignore list (`Configuration.cpp`: "Ignore List"; the main window's "Ignore" tab).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ignore {
    /// WSJT-Z's `permIgnoreList`: the stations put on the ignore list when the program starts and
    /// when the list is cleared.
    pub permanent: IgnoreList,
    /// WSJT-Z's "Auto ignore": when the Tx watchdog runs out on auto-call, the station it called
    /// goes on the ignore list.
    pub auto: bool,
    /// WSJT-Z's "List reset interval", minutes: the ignore list is cleared this often. 0 is never.
    pub reset_minutes: u32,
}

impl Default for Ignore {
    /// WSJT-Z's: "Auto ignore" on, no reset.
    fn default() -> Self {
        Ignore {
            permanent: IgnoreList::default(),
            auto: true,
            reset_minutes: 0,
        }
    }
}

/// How much the decoder does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Decoding {
    /// How much the fast phase does, the one the reply is made from.
    pub depth: Depth,
    /// How much the background phase does after it.
    pub preset: Preset,
    /// The audio band searched, Hz.
    pub low_hz: u32,
    pub high_hz: u32,
    /// WSJT-X's "Enable AP" of FT8, in its menu "Decode": a-priori decoding, which finds the
    /// partner's reply under the noise near Rx in time to answer it. On here, where WSJT-X starts
    /// with it off: the owner's decision of 2026-12-05. FT4 has no such switch in WSJT-X, its
    /// decoder trying what the QSO allows whenever it decodes.
    pub ap: bool,
    /// JTDX's "AGCc": a receiver with its AGC on holds its gain raised from the end of one
    /// period's transmissions until the next one's come up, and with this the start of each
    /// period is evened out before the period is decoded, FT4's as FT8's. Off unless switched
    /// on, as in JTDX.
    pub agcc: bool,
}

impl Default for Decoding {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "fts_decode::DEFAULT_BAND is 200 to 3000 Hz"
    )]
    fn default() -> Self {
        Decoding {
            depth: Depth::Deep,
            preset: Preset::Recommended,
            low_hz: fts_decode::DEFAULT_BAND.0 as u32,
            high_hz: fts_decode::DEFAULT_BAND.1 as u32,
            ap: true,
            agcc: false,
        }
    }
}

/// The width of a bin of WSJT-X's waterfall, Hz (`symspec.f90`: 12000 / 16384): "Bins/Pixel"
/// counts these, so a number gives the span it gives in WSJT-X. Four make a bin of the engine's
/// spectrum ([`crate::rx::FFT_LEN`]).
pub const WSJTX_BIN_HZ: f32 = 12_000.0 / 16_384.0;

/// The controls of WSJT-X's "Wide Graph" (`widegraph.ui`), with its defaults (`widegraph.cpp`)
/// but "N Avg": 1, the 16 lines a second of rule 8.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Waterfall {
    /// "Start": the frequency at the left edge, Hz, 0–4900.
    pub start_hz: u32,
    /// "Bins/Pixel": WSJT-X's bins, [`WSJTX_BIN_HZ`] wide, to a pixel, 1–1000.
    pub bins_per_pixel: u32,
    /// "N Avg": spectra averaged into a line, 1–500. The more, the slower the waterfall moves.
    pub average: u32,
    /// "Palette": one of [`crate::palette::names`].
    pub palette: String,
    /// "Flatten": the baseline is a curve fitted to the noise, not a level.
    pub flatten: bool,
    /// The waterfall's "Gain" and "Zero" sliders, −50–50.
    pub gain: i32,
    pub zero: i32,
    /// The "Controls" box: the row of these under the waterfall is shown.
    pub controls: bool,
    /// "Spec n %": the share of the picture's height the spectrum takes under the waterfall,
    /// 0–100. WSJT-X's is 30; here 0, the waterfall of the main window being low.
    pub spec_percent: u32,
    /// What the spectrum shows: WSJT-X's list under it.
    pub spec: Spec,
    /// "Spectrum gain" and "Spectrum zero", −50–50.
    pub spec_gain: i32,
    pub spec_zero: i32,
    /// "Smooth" of "Linear Avg", 1–7.
    pub smooth: u32,
    /// "Bars": the Rx and Tx frequencies as lines down the picture.
    pub bars: bool,
    /// "Freq": the frequency under the mouse.
    pub freq: bool,
    /// "Time stamp": where the start and band of each period stand in the waterfall.
    pub timestamp: Stamp,
    /// WSJT-X's "View" > "Wide Graph" unchecked: the waterfall is hidden in the window and on the
    /// page alike, and its lines go nowhere (the owner, 2026-12-18).
    pub hidden: bool,
}

impl Default for Waterfall {
    fn default() -> Self {
        Waterfall {
            start_hz: 0,
            bins_per_pixel: 4,
            average: 1,
            palette: crate::palette::DEFAULT.into(),
            flatten: true,
            gain: 0,
            zero: 0,
            controls: true,
            hidden: false,
            spec_percent: 0,
            spec: Spec::Cumulative,
            spec_gain: 0,
            spec_zero: 0,
            smooth: 1,
            bars: true,
            freq: true,
            timestamp: Stamp::Left,
        }
    }
}

/// What WSJT-X's spectrum under the waterfall shows (`spec2dComboBox`). Its "Reference" (with "Ref
/// Spec"), "Q65_Sync" and "Total power" are not here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spec {
    /// The latest line.
    Current,
    /// The mean of the period's lines, in decibels.
    #[default]
    Cumulative,
    /// The mean of the period's power, smoothed by "Smooth"; yellow.
    LinearAvg,
}

/// WSJT-X's "Time stamp": "Off", "Left", "Right".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stamp {
    Off,
    #[default]
    Left,
    Right,
}

/// The language of both interfaces. What the window or the page sets is the engine's, so both
/// show the same: settings are not kept by an interface (the owner, 2026-12-18).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    En,
    Uk,
}

/// What "File → Open" opened last and how, kept as WSJT-X keeps its `MRUdir`: the window and the
/// page offer it again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recordings {
    /// A folder of "Save all" files, or one of them.
    pub path: PathBuf,
    /// Played at the pace of the air.
    pub realtime: bool,
}

impl Waterfall {
    /// Within the limits of WSJT-X's controls; a palette it does not have is its "Default".
    pub fn clamp(&mut self) {
        self.start_hz = self.start_hz.min(4900);
        self.bins_per_pixel = self.bins_per_pixel.clamp(1, 1000);
        self.average = self.average.clamp(1, 500);
        self.gain = self.gain.clamp(-50, 50);
        self.zero = self.zero.clamp(-50, 50);
        self.spec_percent = self.spec_percent.min(100);
        self.spec_gain = self.spec_gain.clamp(-50, 50);
        self.spec_zero = self.spec_zero.clamp(-50, 50);
        self.smooth = self.smooth.clamp(1, 7);
        if !crate::palette::names().any(|n| n == self.palette) {
            self.palette = crate::palette::DEFAULT.into();
        }
    }

    /// Hz a pixel.
    pub fn hz_per_pixel(&self) -> f32 {
        self.bins_per_pixel as f32 * WSJTX_BIN_HZ
    }
}

/// `fts_decode::FastDepth`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Depth {
    Quick,
    Normal,
    Deep,
}

impl From<Depth> for fts_decode::FastDepth {
    fn from(d: Depth) -> Self {
        match d {
            Depth::Quick => fts_decode::FastDepth::Quick,
            Depth::Normal => fts_decode::FastDepth::Normal,
            Depth::Deep => fts_decode::FastDepth::Deep,
        }
    }
}

/// `fts_decode::Preset`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    Economy,
    Recommended,
    Maximum,
}

impl From<Preset> for fts_decode::Preset {
    fn from(p: Preset) -> Self {
        match p {
            Preset::Economy => fts_decode::Preset::ECONOMY,
            Preset::Recommended => fts_decode::Preset::RECOMMENDED,
            Preset::Maximum => fts_decode::Preset::MAXIMUM,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Audio {
    /// The input device's id; `None` is the system's default.
    pub input: Option<String>,
    /// The output device's id; `None` is the system's default.
    pub output: Option<String>,
    /// Which channel of the input carries the receiver.
    pub channel: Channel,
    /// The transmit level, dB below full scale.
    pub tx_level_db: f32,
}

impl Default for Audio {
    fn default() -> Self {
        Audio {
            input: None,
            output: None,
            channel: Channel::Mono,
            tx_level_db: -6.0,
        }
    }
}

/// WSJT-X's menu "Save": the periods heard on the air, as WAV files the way WSJT-X writes them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Save {
    pub periods: SavePeriods,
    /// WSJT-X's "Save Directory"; `None` is [`SAVE_DIR`] in the configuration folder.
    pub dir: Option<PathBuf>,
    /// WSJT-X's "Remove saved files after 30 days".
    pub remove_after_30_days: bool,
    /// The four items of the same menu after it: one `ALL.TXT`, one a year or a month, or none.
    pub all_txt: AllTxt,
}

/// WSJT-X's "Don't split ALL.TXT", "Split ALL.TXT yearly", "Split ALL.TXT monthly" and "Disable
/// writing of ALL.TXT" (`MainWindow::write_all`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllTxt {
    /// "Don't split ALL.TXT", WSJT-X's default.
    #[default]
    One,
    /// `2026-ALL.TXT`.
    Yearly,
    /// `2026-12-ALL.TXT`.
    Monthly,
    /// Nothing is written.
    Off,
}

/// Which periods "Save" writes. Those of recordings played are never written: they are files
/// already.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SavePeriods {
    /// WSJT-X's "None", its default.
    #[default]
    None,
    /// "Save decoded": the periods anything was decoded in.
    Decoded,
    /// "Save all".
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    /// All channels mixed; for a mono device, its one channel.
    Mono,
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rig {
    pub kind: RigKind,
    /// Where `rigctld` listens.
    pub host: String,
    pub port: u16,
    /// The Hamlib model with [`RigKind::Hamlib`], `rig_model_t`, and its name as WSJT-X shows
    /// it, "Kenwood TS-480": the settings name it while the library is not there.
    pub model: u32,
    pub model_name: String,
    /// WSJT-X's CAT "Port:", one for each kind the models take, as WSJT-X keeps them
    /// (`CATSerialPort`, `CATNetworkPort`, `CATUSBPort`): a serial port, `host:port`, a USB
    /// device. Empty leaves Hamlib's own.
    pub serial_port: String,
    pub network_port: String,
    pub usb_port: String,
    /// WSJT-X's "Serial Port Parameters".
    pub serial: SerialParams,
    /// WSJT-X's "PTT Method", and the serial port whose DTR or RTS keys the transmitter: the
    /// CAT port when empty.
    pub ptt: PttMethod,
    pub ptt_port: String,
    /// WSJT-X's "Transmit Audio Source": which input CAT PTT keys, where the transceiver can
    /// choose.
    pub audio_source: AudioSource,
    /// The Hamlib library, `libhamlib.so.4`, `libhamlib.4.dylib` or `libhamlib-4.dll`: where the
    /// system keeps it when empty.
    pub hamlib: String,
    /// WSJT-X's "Poll Interval": how often the frequency is read, milliseconds; the meters too,
    /// while PTT is on.
    pub poll_ms: u64,
    /// WSJT-X's "Read and display PWR and SWR", which reads ALC too: the transceiver's output
    /// power, SWR and ALC are read while it transmits, the ones it can read (`crate::rig`).
    pub meters: bool,
    /// WSJT-X's "Halt Tx when SWR > 2.5", with the meters read.
    pub halt_swr: bool,
    /// The mode the transceiver is put in.
    pub mode: RigMode,
    /// WSJT-X's "Split Operation"; nothing without CAT.
    pub split: Split,
}

impl Default for Rig {
    fn default() -> Self {
        Rig {
            kind: RigKind::None,
            host: "127.0.0.1".into(),
            port: 4532,
            model: 0,
            model_name: String::new(),
            serial_port: String::new(),
            network_port: String::new(),
            usb_port: String::new(),
            serial: SerialParams::default(),
            ptt: PttMethod::Vox,
            ptt_port: String::new(),
            audio_source: AudioSource::Front,
            hamlib: String::new(),
            poll_ms: 1000,
            meters: false,
            halt_swr: false,
            mode: RigMode::None,
            split: Split::None,
        }
    }
}

impl Rig {
    /// Whether PTT keys the transmitter through CAT or a serial line rather than its VOX. With
    /// no CAT, DTR or RTS still can, as WSJT-X's "None" does through Hamlib's "Dummy".
    pub fn keys_ptt(&self) -> bool {
        match self.kind {
            RigKind::None => matches!(self.ptt, PttMethod::Dtr | PttMethod::Rts),
            RigKind::Rigctld | RigKind::Hamlib | RigKind::OmniRig1 | RigKind::OmniRig2 => {
                self.ptt != PttMethod::Vox
            }
        }
    }
}

/// WSJT-X's "Serial Port Parameters" (`TransceiverFactory::ParameterPack`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SerialParams {
    /// "Baud Rate:", which must be the transceiver's.
    pub baud: u32,
    pub data_bits: DataBits,
    pub stop_bits: StopBits,
    pub handshake: Handshake,
    /// "Force Control Lines": DTR and RTS held high or low while the port is open.
    pub dtr: ControlLine,
    pub rts: ControlLine,
}

impl Default for SerialParams {
    fn default() -> Self {
        SerialParams {
            baud: 4800,
            data_bits: DataBits::Default,
            stop_bits: StopBits::Default,
            handshake: Handshake::Default,
            dtr: ControlLine::Unset,
            rts: ControlLine::Unset,
        }
    }
}

/// WSJT-X's "Data Bits": "Default" leaves the model's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataBits {
    Default,
    Seven,
    Eight,
}

/// WSJT-X's "Stop Bits".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopBits {
    Default,
    One,
    Two,
}

/// WSJT-X's "Handshake".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Handshake {
    Default,
    None,
    XonXoff,
    Hardware,
}

/// A line of WSJT-X's "Force Control Lines": left alone, or held high or low.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlLine {
    Unset,
    High,
    Low,
}

/// WSJT-X's "PTT Method".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PttMethod {
    /// The transceiver's VOX keys it on the audio.
    Vox,
    /// The DTR line of a serial port.
    Dtr,
    /// A CAT command.
    Cat,
    /// The RTS line of a serial port.
    Rts,
}

/// WSJT-X's "Transmit Audio Source".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioSource {
    /// "Rear/Data": CAT PTT keys the data input (`RIG_PTT_ON_DATA`).
    Rear,
    /// "Front/Mic": CAT PTT keys as it does by itself.
    Front,
}

/// WSJT-X's "Split Operation" (`TransceiverFactory::SplitMode`): with split, the transmission's
/// audio stays in 1500–2000 Hz, where the transceiver's filters pass it cleanest, and the
/// transceiver transmits off its dial by the difference (`MainWindow::setXIT`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Split {
    /// No split: the audio goes out at the Tx frequency itself.
    None,
    /// "Rig": the transceiver's second VFO transmits.
    Rig,
    /// "Fake It": the one VFO moves to the Tx dial for each transmission, and back.
    FakeIt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RigKind {
    /// No CAT: the dial frequency is what the operator says, PTT the transceiver's VOX or a
    /// serial line.
    None,
    /// WSJT-X's "Hamlib NET rigctl": Hamlib's `rigctld` over TCP, spoken to by the program
    /// itself, with no Hamlib library.
    Rigctld,
    /// A transceiver through the Hamlib library: [`Rig::model`].
    Hamlib,
    /// WSJT-X's "OmniRig Rig 1" and "OmniRig Rig 2", on Windows: the transceiver OmniRig keeps
    /// as its rig 1 or 2, through its COM object.
    OmniRig1,
    OmniRig2,
}

impl RigKind {
    /// OmniRig's rig: 1 for "OmniRig Rig 1", 2 for "OmniRig Rig 2".
    pub fn omnirig(self) -> Option<u8> {
        match self {
            RigKind::OmniRig1 => Some(1),
            RigKind::OmniRig2 => Some(2),
            _ => None,
        }
    }
}

/// WSJT-X's "Mode" in the radio settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RigMode {
    /// Leave the transceiver's mode alone.
    None,
    Usb,
    /// USB with the data input: Hamlib's `PKTUSB`.
    Data,
}

/// WSJT-X's UDP messages, to GridTracker, JTAlert, Log4OM, N1MM and the like.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Udp {
    pub enabled: bool,
    /// Where the server listens: an address, a host name or a multicast group.
    pub server: String,
    pub port: u16,
    /// How this program names itself in every message. WSJT-X names itself `WSJT-X`.
    pub id: String,
    /// Act on what the servers ask: answer a CQ (it never allows transmitting), halt, clear.
    pub accept_requests: bool,
}

impl Default for Udp {
    fn default() -> Self {
        Udp {
            enabled: true,
            server: "127.0.0.1".into(),
            port: 2237,
            id: "ft-station".into(),
            accept_requests: false,
        }
    }
}

/// N1MM Logger+'s own UDP port, which takes a logged QSO as an ADIF record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct N1mm {
    pub enabled: bool,
    pub server: String,
    pub port: u16,
}

impl Default for N1mm {
    fn default() -> Self {
        N1mm {
            enabled: false,
            server: "127.0.0.1".into(),
            port: 2333,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PskReporter {
    pub enabled: bool,
    /// What the antenna is, for pskreporter.info's map.
    pub antenna: String,
    /// The panel "Heard by" asks PSK Reporter who hears this station: its callsign goes to
    /// retrieve.pskreporter.info every five minutes while it transmits.
    pub heard_by: bool,
}

/// The WebSocket endpoint uahamaward.com's log pages connect to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Site {
    pub enabled: bool,
    /// The port asked for; a busy one is passed over for the next free one of the twenty after it.
    pub port: u16,
}

impl Default for Site {
    fn default() -> Self {
        Site {
            enabled: true,
            port: 8080,
        }
    }
}

/// What WSJT-X's "Log QSO" window keeps from one QSO to the next: "Tx power" and "Comments" with
/// "Retain" checked beside them (`LogQSO::m_txPower`, `m_comments`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LogWindow {
    pub keep_tx_power: bool,
    pub tx_power: String,
    pub keep_comment: bool,
    pub comment: String,
}

/// Who the web build serves its page to (`ft-station-web`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Web {
    /// The local network as well as this machine. Whoever opens the page controls the station,
    /// transmitting included, so this is off until the operator turns it on. `--listen` of the
    /// program names an address itself, and this then changes nothing.
    pub lan: bool,
    /// "Names in the network": names the page is opened by besides IP addresses and `localhost`,
    /// as the program's `--allow-host` ones are, such as the one a proxy of the network serves it
    /// under (`ft.lan` of the owner's, 2026-12-18). A name not here is refused, so that a site of
    /// the internet cannot reach the station by a name of its own (DNS rebinding).
    pub names: Vec<String>,
}

/// The country filter (`fts_core::filter`): two lists of DXCC entities, by primary prefix (`UR`,
/// `JA`, `K`), each with its switch, so that one is set once and the other turned on and off
/// beside it; and the continents. A country is on one list at most ([`Filter::tidy`]). The fork
/// has one list and what to do with it, "Block" or "Only" (`wsjtx/UaHam/CountryFilter.hpp`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filter {
    /// The excluded countries are hidden, and their stations are not worked.
    pub exclude: bool,
    pub excluded: Vec<String>,
    /// A hunt: only the wanted countries are shown. While it is on the wanted list alone says
    /// what is shown; turned off, it leaves the exclusions as they were.
    pub hunt: bool,
    pub wanted: Vec<String>,
    /// Only the stations of these continents are shown, whatever the lists do; with none of
    /// them, of every continent.
    pub continents: Vec<Continent>,
}

/// One of the country filter's two lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Excluded,
    Wanted,
}

impl Filter {
    /// The list the country is on.
    pub fn list_of(&self, prefix: &str) -> Option<List> {
        let has = |list: &[String]| list.iter().any(|p| p == prefix);
        match (has(&self.excluded), has(&self.wanted)) {
            (true, _) => Some(List::Excluded),
            (false, true) => Some(List::Wanted),
            (false, false) => None,
        }
    }

    /// Put the country on `list`, which takes it off the other; with no list, off both.
    pub fn put(&mut self, prefix: &str, list: Option<List>) {
        self.excluded.retain(|p| p != prefix);
        self.wanted.retain(|p| p != prefix);
        match list {
            Some(List::Excluded) => self.excluded.push(prefix.into()),
            Some(List::Wanted) => self.wanted.push(prefix.into()),
            None => {}
        }
    }

    /// The countries excluded now: none with the exclusions switched off.
    pub fn excluding(&self) -> &[String] {
        if self.exclude { &self.excluded } else { &[] }
    }

    /// The countries hunted now: none with the hunt switched off.
    pub fn hunting(&self) -> &[String] {
        if self.hunt { &self.wanted } else { &[] }
    }

    /// No country twice on a list, and none on both: one found on both stays excluded. No
    /// continent twice.
    pub fn tidy(&mut self) {
        self.continents.sort();
        self.continents.dedup();
        let mut seen = Vec::new();
        for list in [&mut self.excluded, &mut self.wanted] {
            list.retain(|prefix| {
                let new = !prefix.is_empty() && !seen.contains(prefix);
                if new {
                    seen.push(prefix.clone());
                }
                new
            });
        }
    }
}

/// What the file holds: the settings and, beside them, the QRZ password.
#[derive(Default, Serialize, Deserialize)]
struct Stored {
    #[serde(flatten)]
    settings: Settings,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    qrz_password: String,
}

/// What [`load`] found.
pub struct Loaded {
    pub settings: Settings,
    pub qrz_password: String,
    /// What was wrong with the file, if it could not be read: it is kept beside as
    /// `settings.json.bad` and the defaults are used.
    pub problem: Option<String>,
}

/// The settings in `dir`, or the defaults when there are none yet.
pub fn load(dir: &Path) -> Loaded {
    let path = dir.join(SETTINGS_FILE);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Loaded {
                settings: Settings::default(),
                qrz_password: String::new(),
                problem: None,
            };
        }
        Err(e) => {
            return Loaded {
                settings: Settings::default(),
                qrz_password: String::new(),
                problem: Some(format!("{}: {e}", path.display())),
            };
        }
    };
    match serde_json::from_str::<Stored>(&text) {
        Ok(mut stored) => {
            let file = serde_json::from_str::<serde_json::Value>(&text).unwrap_or_default();
            // `rigctld` keyed PTT by CAT before the PTT method was a setting.
            let rig = &mut stored.settings.rig;
            if rig.kind == RigKind::Rigctld && file.pointer("/rig/ptt").is_none() {
                rig.ptt = PttMethod::Cat;
            }
            // The country filter was one list, hidden ("hide") or the only one shown ("only").
            let filter = &mut stored.settings.filter;
            if let Some(mode) = file.pointer("/filter/mode").and_then(|m| m.as_str()) {
                let listed = file.pointer("/filter/entities").cloned();
                let listed: Vec<String> = listed
                    .and_then(|l| serde_json::from_value(l).ok())
                    .unwrap_or_default();
                match mode {
                    "only" => (filter.hunt, filter.wanted) = (true, listed),
                    mode => (filter.exclude, filter.excluded) = (mode == "hide", listed),
                }
            }
            filter.tidy();
            Loaded {
                settings: stored.settings,
                qrz_password: stored.qrz_password,
                problem: None,
            }
        }
        Err(e) => {
            let _ = fs::rename(&path, dir.join(format!("{SETTINGS_FILE}.bad")));
            Loaded {
                settings: Settings::default(),
                qrz_password: String::new(),
                problem: Some(format!("{}: {e}", path.display())),
            }
        }
    }
}

/// Keep the settings in `dir`. The file is written beside and moved into place, so a crash never
/// leaves half of it; on Unix only its owner can read it, as it holds the QRZ password.
pub fn save(dir: &Path, settings: &Settings, qrz_password: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let stored = Stored {
        settings: settings.clone(),
        qrz_password: qrz_password.to_string(),
    };
    let text = serde_json::to_string_pretty(&stored).map_err(io::Error::other)?;
    let tmp = dir.join(format!("{SETTINGS_FILE}.new"));
    write_private(&tmp, text.as_bytes())?;
    fs::rename(&tmp, dir.join(SETTINGS_FILE))
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(bytes)
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::write(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::temp_dir;

    /// OmniRig's rigs by the names the page gives them, 1 and 2 as WSJT-X numbers them.
    #[test]
    fn omnirigs_rigs_are_named_for_the_page() {
        let names =
            [RigKind::OmniRig1, RigKind::OmniRig2].map(|k| serde_json::to_value(k).unwrap());
        assert_eq!(
            names,
            [
                serde_json::json!("omni_rig1"),
                serde_json::json!("omni_rig2")
            ]
        );
        assert_eq!(RigKind::OmniRig2.omnirig(), Some(2));
        assert_eq!(RigKind::Hamlib.omnirig(), None);
    }

    /// `cty.dat` beside the program comes before WSJT-X's.
    #[test]
    fn cty_dat_is_looked_for_beside_the_program_first() {
        let exe = std::env::current_exe().unwrap();
        let files = cty_files();
        assert_eq!(files[0], exe.parent().unwrap().join(CTY_FILE));
        assert_eq!(files[1..], wsjtx_cty_files());
    }

    #[test]
    fn settings_survive_a_save_and_a_load() {
        let dir = temp_dir("settings");
        let mut s = Settings {
            my_call: "UR3PKI".into(),
            my_grid: "KN29".into(),
            mode: Mode::Ft4,
            ..Settings::default()
        };
        s.filter.exclude = true;
        s.filter.excluded = vec!["JA".into()];
        s.filter.wanted = vec!["ZL".into(), "VK".into()];
        s.save = Save {
            periods: SavePeriods::Decoded,
            dir: Some(PathBuf::from("/data/save")),
            remove_after_30_days: true,
            all_txt: AllTxt::Monthly,
        };
        s.priority = Priority::Farthest;
        s.mode_switch.enabled = true;
        s.web.lan = true;
        s.dark_style = false;
        s.ignore = Ignore {
            permanent: IgnoreList::new(["K1ABC", "W1AW"]),
            auto: false,
            reset_minutes: 30,
        };
        save(&dir, &s, "secret").unwrap();
        let loaded = load(&dir);
        assert_eq!(loaded.settings, s);
        assert_eq!(loaded.qrz_password, "secret");
        assert!(loaded.problem.is_none());
        // The password stays in the file and out of the settings.
        assert!(
            !serde_json::to_string(&loaded.settings)
                .unwrap()
                .contains("secret")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join(SETTINGS_FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn a_file_from_an_older_version_fills_in_what_it_lacks() {
        let dir = temp_dir("settings-old");
        fs::write(
            dir.join(SETTINGS_FILE),
            r#"{"my_call":"K1ABC","udp":{"port":2238}}"#,
        )
        .unwrap();
        let loaded = load(&dir);
        assert_eq!(loaded.settings.my_call, "K1ABC");
        assert_eq!(loaded.settings.udp.port, 2238);
        assert_eq!(loaded.settings.udp.server, "127.0.0.1");
        assert_eq!(loaded.settings.dial_hz, 14_074_000);
        assert_eq!(
            loaded.settings.save.periods,
            SavePeriods::None,
            "WSJT-X's default"
        );
        let s = &loaded.settings;
        assert!(s.ignore.auto && !s.mode_switch.enabled, "WSJT-Z's defaults");
        assert_eq!(s.rig.ptt, PttMethod::Vox, "WSJT-X's default");
        assert!(!s.web.lan, "the page stays on this machine");
        assert!(
            s.dark_style,
            "the look the program had before it had a choice"
        );
    }

    /// `rigctld` keyed PTT by CAT before the PTT method was a setting: an older file keeps it.
    #[test]
    fn rigctld_of_an_older_version_keeps_ptt_by_cat() {
        let ptt = |json: &str| {
            let dir = temp_dir("settings-ptt");
            fs::write(dir.join(SETTINGS_FILE), json).unwrap();
            load(&dir).settings.rig.ptt
        };
        assert_eq!(ptt(r#"{"rig":{"kind":"rigctld"}}"#), PttMethod::Cat);
        assert_eq!(
            ptt(r#"{"rig":{"kind":"rigctld","ptt":"vox"}}"#),
            PttMethod::Vox
        );
        assert_eq!(ptt(r#"{"rig":{"kind":"none"}}"#), PttMethod::Vox);
    }

    /// The country filter was one list and what to do with it: an older file keeps its list,
    /// as the excluded countries or as the wanted ones.
    #[test]
    fn the_filter_of_an_older_version_keeps_its_list() {
        let filter = |json: &str| {
            let dir = temp_dir("settings-filter");
            fs::write(dir.join(SETTINGS_FILE), json).unwrap();
            let loaded = load(&dir);
            assert!(loaded.problem.is_none(), "{json}");
            loaded.settings.filter
        };
        let list = || vec!["UA".to_string(), "UA9".to_string()];
        let old =
            |mode: &str| format!(r#"{{"filter":{{"mode":"{mode}","entities":["UA","UA9"]}}}}"#);
        let hidden = Filter {
            exclude: true,
            excluded: list(),
            ..Filter::default()
        };
        assert_eq!(filter(&old("hide")), hidden);
        let off = Filter {
            exclude: false,
            ..hidden
        };
        assert_eq!(filter(&old("off")), off);
        let only = Filter {
            hunt: true,
            wanted: list(),
            ..Filter::default()
        };
        assert_eq!(filter(&old("only")), only);
        // A file of this version is read as it is.
        let new = r#"{"filter":{"exclude":true,"excluded":["UA"],"wanted":["JA"],"continents":["AS","EU"]}}"#;
        let read = filter(new);
        assert_eq!(read.excluding(), ["UA"]);
        assert!(read.hunting().is_empty(), "the hunt is off");
        assert_eq!(read.continents, [Continent::Asia, Continent::Europe]);
    }

    /// A country is on one list at most: one that came on both, from a file written by hand or
    /// an interface gone wrong, stays excluded.
    #[test]
    fn a_country_is_on_one_list_of_the_filter() {
        let list = |countries: &[&str]| countries.iter().map(|c| c.to_string()).collect();
        let mut filter = Filter {
            excluded: list(&["UA", "UA9", "UA", ""]),
            wanted: list(&["JA", "UA9", "JA", "VK"]),
            continents: vec![Continent::Europe, Continent::Asia, Continent::Europe],
            ..Filter::default()
        };
        filter.tidy();
        assert_eq!(filter.excluded, ["UA", "UA9"]);
        assert_eq!(filter.wanted, ["JA", "VK"]);
        assert_eq!(filter.continents, [Continent::Asia, Continent::Europe]);
        // And a list with its switch off is nobody's.
        assert!(filter.excluding().is_empty() && filter.hunting().is_empty());
        filter.hunt = true;
        assert_eq!(filter.hunting(), ["JA", "VK"]);
        // A country put on a list leaves the other.
        assert_eq!(filter.list_of("UA9"), Some(List::Excluded));
        filter.put("UA9", Some(List::Wanted));
        filter.put("JA", Some(List::Excluded));
        filter.put("VK", None);
        assert_eq!(filter.excluded, ["UA", "JA"]);
        assert_eq!(filter.wanted, ["UA9"]);
        assert_eq!(filter.list_of("UA9"), Some(List::Wanted));
        assert_eq!(filter.list_of("VK"), None);
        let tidy = filter.clone();
        filter.tidy();
        assert_eq!(filter, tidy);
    }

    #[test]
    fn a_broken_file_is_kept_aside_and_the_defaults_used() {
        let dir = temp_dir("settings-bad");
        fs::write(dir.join(SETTINGS_FILE), "{not json").unwrap();
        let loaded = load(&dir);
        assert_eq!(loaded.settings, Settings::default());
        assert!(loaded.problem.is_some());
        assert!(dir.join("settings.json.bad").exists());
    }
}
