// SPDX-License-Identifier: GPL-3.0-only
//! FT Station in a desktop window laid out like WSJT-X's main window:
//! "Band Activity" on the left, "Rx Frequency" on the right, the controls under them, the tabs
//! "1", "UaHam" and "Call info" and WSJT-Z's "Ignore" and "Others", the indicators in the status
//! bar. The waterfall is in the window
//! itself rather than in WSJT-X's separate "Wide Graph".
//!
//! The window is a thin client of the engine, as the web page is: it shows what [`View`] folds
//! from the engine's events and turns each click into an [`EngineCommand`]. The engine runs in
//! the same process, so both are plain Rust values.

#![forbid(unsafe_code)]

pub mod text;
pub mod waterfall;

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use eframe::egui::{
    self, Color32, FontId, Key, KeyboardShortcut, Modifiers, Rect, RichText, Sense, Stroke,
    StrokeKind, TextEdit, TextFormat, pos2,
    text::{CCursor, LayoutJob},
    vec2,
};
use fts_engine::api::{
    AudioLevel, Automation, CatPort, ClockStatus, Country, DecodeEvent, Device, Doubt, FreeBy,
    FreeCause, FreeChoice, Grid, HamlibUpdate, HeardVia, Highlight, Level, Listening, Meter,
    MeterKind, Mode, Notice, Partner, QrzAnswer, QsoEntry, RigModel, RigStatus, Rigs, Transmission,
    Tx, UtcTime, Wave, band_of, is_callsign,
};
use fts_engine::flags;
use fts_engine::highlight::{self, Highlighting, Item, Kind, Rgb};
use fts_engine::settings::{
    self as settings, AllTxt, AudioSource, Channel, Continent, ControlLine, CqTargets, DataBits,
    Depth, Handshake, IgnoreList, List, MIN_SIGNAL_OFF, News, Prefixes, Preset, Priority,
    PttMethod, RigKind, RigMode, SAVE_DIR, SavePeriods, Sound, Split, StopBits,
    Waterfall as WideGraph,
};
use fts_engine::view::Line;
use fts_engine::{Engine, EngineCommand, EngineEvent, EngineEvents, Settings, View};

pub use text::{Lang, Words};
use text::{Text, fill};
use waterfall::Waterfall;

/// The colours of WSJT-X's "Use Dark Style" and of the light look, which differ; the web page has
/// the same (`apps/ft-station-web/web/style.css`), so both builds look alike.
struct Palette {
    bg: Color32,
    panel: Color32,
    panel2: Color32,
    line: Color32,
    text: Color32,
    /// What stands out of the text: white on the dark look, black on the light.
    strong: Color32,
    /// The quieter text: 7 to 1 at least against the panels (`the_quieter_text_reads`).
    dim: Color32,
    accent: Color32,
    rx: Color32,
    tx: Color32,
    /// "Receiving" in the status bar.
    cq: Color32,
    /// "Monitor" and the like while they are on.
    monitor_on: Color32,
    /// "Enable Tx" and "Tune" while they are on, and what is written on it.
    tx_on: Color32,
    tx_on_text: Color32,
    new_entity: Color32,
    new_square: Color32,
    separator: Color32,
    warning: Color32,
    error: Color32,
    /// How opaque what is turned off is, and a line of a CQ to others: as faint as still reads
    /// (the owner, 2026-12-16: "grey text on the dark background is not readable"); egui's own
    /// is half.
    disabled: f32,
    faded: f32,
    /// The frequency scale over the waterfall: WSJT-X's is black in its dark style and white
    /// with black ticks without it.
    scale_bg: Color32,
    tick: Color32,
    tick_text: Color32,
    /// A meter's face, and a segment of it not lit.
    meter_bg: Color32,
    unlit: Color32,
    /// How far a zone's colour of a meter goes towards black when it is written as text: the
    /// bright zones do not read on a light panel.
    zone_dark: f32,
}

const DARK: Palette = Palette {
    bg: Color32::from_rgb(0x0e, 0x13, 0x1b),
    panel: Color32::from_rgb(0x15, 0x1c, 0x27),
    panel2: Color32::from_rgb(0x1b, 0x24, 0x31),
    line: Color32::from_rgb(0x2a, 0x35, 0x46),
    text: Color32::from_rgb(0xd8, 0xe0, 0xea),
    strong: Color32::WHITE,
    dim: Color32::from_rgb(0xa9, 0xb6, 0xc6),
    accent: Color32::from_rgb(0x46, 0xd3, 0x9a),
    rx: Color32::from_rgb(0x3f, 0xd4, 0x6b),
    tx: Color32::from_rgb(0xff, 0x5a, 0x4f),
    cq: Color32::from_rgb(0x17, 0x39, 0x1f),
    monitor_on: Color32::from_rgb(0x1d, 0x5a, 0x33),
    tx_on: Color32::from_rgb(0x6a, 0x1f, 0x1b),
    tx_on_text: Color32::WHITE,
    new_entity: Color32::from_rgb(0xe2, 0x7b, 0xf0),
    new_square: Color32::from_rgb(0x5f, 0xd0, 0xe6),
    // WSJT-X's line between periods in its dark style.
    separator: Color32::from_rgb(0xa2, 0xa2, 0xa2),
    warning: Color32::from_rgb(0xff, 0xcf, 0x66),
    error: Color32::from_rgb(0xff, 0x8a, 0x80),
    disabled: 0.6,
    faded: 0.7,
    scale_bg: Color32::from_rgb(0x0b, 0x10, 0x18),
    tick: Color32::from_rgb(0x6d, 0x7b, 0x8f),
    tick_text: Color32::from_rgb(0xaa, 0xb6, 0xc6),
    meter_bg: Color32::from_rgb(0x0a, 0x0e, 0x14),
    unlit: Color32::from_rgb(0x1c, 0x24, 0x30),
    zone_dark: 0.0,
};

/// Dark text fades into a light background faster than light text into a dark one: what is
/// faint is less so.
const LIGHT: Palette = Palette {
    bg: Color32::from_rgb(0xff, 0xff, 0xff),
    panel: Color32::from_rgb(0xee, 0xf1, 0xf5),
    panel2: Color32::from_rgb(0xe1, 0xe6, 0xed),
    line: Color32::from_rgb(0xb4, 0xbf, 0xcd),
    text: Color32::from_rgb(0x14, 0x1c, 0x27),
    strong: Color32::BLACK,
    dim: Color32::from_rgb(0x3a, 0x45, 0x54),
    accent: Color32::from_rgb(0x0a, 0x73, 0x50),
    rx: Color32::from_rgb(0x16, 0x7a, 0x3b),
    tx: Color32::from_rgb(0xb8, 0x24, 0x1a),
    cq: Color32::from_rgb(0xcf, 0xec, 0xcf),
    monitor_on: Color32::from_rgb(0xa6, 0xe2, 0xb4),
    tx_on: Color32::from_rgb(0xf4, 0xaa, 0xa3),
    tx_on_text: Color32::from_rgb(0x14, 0x1c, 0x27),
    new_entity: Color32::from_rgb(0x9b, 0x1f, 0x99),
    new_square: Color32::from_rgb(0x09, 0x68, 0x7e),
    separator: Color32::from_rgb(0xc9, 0xc9, 0xc9),
    warning: Color32::from_rgb(0x84, 0x4e, 0x00),
    error: Color32::from_rgb(0xb3, 0x26, 0x1e),
    disabled: 0.7,
    faded: 0.8,
    scale_bg: Color32::from_rgb(0xff, 0xff, 0xff),
    tick: Color32::from_rgb(0x3a, 0x45, 0x54),
    tick_text: Color32::from_rgb(0x14, 0x1c, 0x27),
    meter_bg: Color32::from_rgb(0xff, 0xff, 0xff),
    unlit: Color32::from_rgb(0xd3, 0xda, 0xe3),
    zone_dark: 0.55,
};

/// The colours of the look `ui` is drawn in.
fn palette(ui: &egui::Ui) -> &'static Palette {
    if ui.visuals().dark_mode {
        &DARK
    } else {
        &LIGHT
    }
}

impl Palette {
    /// A zone's colour of a meter, written as text on the panel.
    fn zone_text(&self, colour: Color32) -> Color32 {
        colour.lerp_to_gamma(Color32::BLACK, self.zone_dark)
    }
}

/// The colours of the look the window is drawn in.
fn palette_of(ctx: &egui::Context) -> &'static Palette {
    match ctx.theme() {
        egui::Theme::Dark => &DARK,
        egui::Theme::Light => &LIGHT,
    }
}

/// WSJT-Z's green of "Filtering" while it is on.
const FILTERING_ON: Color32 = Color32::from_rgb(0x00, 0xaa, 0x00);
/// Tx5 kept by a right-click: WSJT-X's `background-color: #ffff00`.
const KEPT: Color32 = Color32::from_rgb(0xff, 0xff, 0x00);
const BACKGROUND_WAVE: Color32 = Color32::from_rgb(0x4a, 0x7f, 0xd0);
/// WSJT-X's "Decode" while the decoder is busy: cyan, the text black.
const DECODING: Color32 = Color32::from_rgb(0x00, 0xff, 0xff);
/// The Tx watchdog's alarm, the web page's.
const ALARM: Color32 = Color32::from_rgb(0xc6, 0x28, 0x28);

/// Who made the program: in the window's title and in "About", with the blog and its picture.
pub const AUTHOR: &str = "UR3PKI";
const AUTHOR_HOME: &str = "https://cyberdev.space";
const AUTHOR_PICTURE: &[u8] = include_bytes!("../../../assets/author.png");
const LICENSE: &str = "https://www.gnu.org/licenses/gpl-3.0.html";

/// WSJT-X's heading over the decodes, its last word translated as WSJT-X translates it.
const HEADING: &str = "UTC     dB   DT Freq    ";
/// From the edge of a decode window to the text of its lines.
const INDENT: f32 = 8.0;
/// The columns of a line after the message, in characters, as on the web page: the message
/// and WSJT-X's marks after it, the flag's place, and the country, which takes what the window
/// has left between its least and its most. A message longer than its column moves those after
/// it on its line alone.
const MESSAGE_CHARS: usize = 27;
const FLAG_CHARS: usize = 3;
const COUNTRY_CHARS: std::ops::RangeInclusive<usize> = 8..=20;
/// The characters of a line but the country's: `HEADING`, the message's column and the gap
/// after it, the flag's place, a new square's mark, and the distance, ` 1234 km`.
const LINE_CHARS: usize = HEADING.len() + MESSAGE_CHARS + 2 + FLAG_CHARS + 2 + 9;
/// In "Band Activity", the number of a line in its period before it, the owner's: `NNN `.
const NUMBER_CHARS: usize = 4;
/// A flag as a line shows it: half the size `flags::PICTURE` has it.
const FLAG_SIZE: egui::Vec2 = vec2(16.0, 12.0);
/// The column of the "Pwr" slider.
const PWR_WIDTH: f32 = 40.0;
/// WSJT-X's boxes of Tx1–Tx6: the longest standard message fits.
const MESSAGE_WIDTH: f32 = 210.0;
const TXS: [Tx; 6] = [Tx::Tx1, Tx::Tx2, Tx::Tx3, Tx::Tx4, Tx::Tx5, Tx::Tx6];
/// Events taken in one frame: a window long hidden catches up over a few frames.
const EVENTS_PER_FRAME: usize = 2000;
/// The settings window's page: its tabs fit across it in one row in either language, and its
/// tallest tab, "Radio" with Hamlib on a serial port, in it. The window keeps its size from tab
/// to tab, as WSJT-X's does, the screen allowing.
const SETTINGS_WIDTH: f32 = 940.0;
const SETTINGS_HEIGHT: f32 = 640.0;
/// The least the page is given on a low screen, where the window would not fit: it scrolls.
const SETTINGS_MIN_HEIGHT: f32 = 200.0;
/// What the settings window takes besides its page: the title, the tabs, the folder and the
/// buttons, the lines between them, its margins, and some of the screen around it.
const SETTINGS_CHROME: f32 = 170.0;
/// A field of the settings window.
const FIELD_WIDTH: f32 = 220.0;
/// Every spin box of the window and of the settings, so that those of a block line up: as wide as
/// "4000 Hz" in either language.
const SPIN_WIDTH: f32 = 72.0;
/// The least of the list of countries on "Country Filter", which takes what the page has left,
/// and a column of ticks in it.
const COUNTRIES_HEIGHT: f32 = 120.0;
const TICK_WIDTH: f32 = 76.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Tx,
    CallInfo,
    HeardBy,
    Filtering,
    Prefixes,
    Ignore,
    Alerts,
    Others,
    UaHam,
}

/// The tabs of the settings window: WSJT-X's settings dialog's (`Configuration.ui`) that the
/// program has something for, in its order, then the fork's (`wsjtx/Configuration.cpp`) and
/// WSJT-Z's, as on the main window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsTab {
    General,
    Radio,
    Audio,
    TxMacros,
    Reporting,
    Colors,
    Advanced,
    Alerts,
    Filter,
    Site,
    Language,
    Qrz,
    Wsjtz,
}

/// What a click on a decode asks.
enum Pick {
    /// A double click: answer it.
    Call(u64),
    /// WSJT-Z's "Ignore station" in its menu.
    Ignore(u64),
}

/// The last word of the status bar.
enum Said {
    Notice(Notice),
    /// What chose the Tx frequency, and why.
    Free(FreeChoice),
    Logged {
        call: String,
        simulated: bool,
    },
    PlaybackDone,
}

/// The settings window while it is open: the changes, kept apart until "Save".
struct Draft {
    settings: Settings,
    /// What is typed to find a country on "Country Filter", and the list shown there: every
    /// country when none.
    find: String,
    listed: Option<List>,
    /// "Save Directory"; empty is the folder in the configuration folder.
    save_dir: String,
    /// WSJT-Z's permanent ignore list, one callsign a line.
    permanent: String,
    /// "Names in the network", as typed: separated by spaces or commas.
    names: String,
    /// "Time servers", as typed, the same way.
    servers: String,
    /// "Tx Macros": the text to add, and the macro picked for "Delete".
    new_macro: String,
    picked_macro: Option<usize>,
    password: String,
    lang: Lang,
    /// WSJT-X's "Test CAT": the transceiver settings the engine runs with until the window
    /// closes.
    testing: Option<settings::Rig>,
}

/// WSJT-X's "Log QSO" window while it is open: its fields as typed.
struct LogDraft {
    call: String,
    start: String,
    end: String,
    mode: Mode,
    /// The frequency transmitted on, MHz: the band is of it.
    freq: String,
    rst_sent: String,
    rst_rcvd: String,
    grid: String,
    name: String,
    tx_power: String,
    keep_tx_power: bool,
    comment: String,
    keep_comment: bool,
}

impl LogDraft {
    /// The QSO with `p`, as `initLogQSO` takes DX Call, DX Grid, the reports and the start.
    fn take(&mut self, p: &Partner) {
        self.call.clone_from(&p.call);
        self.grid = p.grid.map(|g| g.to_string()).unwrap_or_default();
        self.rst_sent = p.rst_sent.clone().unwrap_or_default();
        self.rst_rcvd = p.rst_rcvd.clone().unwrap_or_default();
        if let Some(ms) = p.started_ms {
            self.start = time_text(ms);
        }
    }

    /// What "OK" sends, or what is wrong with the fields.
    fn entry(&self, t: &Text) -> Result<QsoEntry, String> {
        let call = self.call.trim().to_ascii_uppercase();
        if call.is_empty() {
            return Err(t.log_no_call.into());
        }
        if !is_callsign(&call) {
            return Err(fill(t.log_not_call, &[&call]));
        }
        let time = |text: &str, name: &str| {
            UtcTime::parse_text(text)
                .map(|u| u.to_unix() * 1000)
                .ok_or_else(|| fill(t.log_bad_time, &[&name]))
        };
        let start_ms = time(&self.start, t.log_start)?;
        let end_ms = time(&self.end, t.log_end)?;
        let freq_hz = dial_from_text(&self.freq)
            .filter(|hz| band_of(*hz).is_some())
            .ok_or_else(|| t.log_bad_freq.to_string())?;
        let grid = match self.grid.trim() {
            "" => None,
            g => Some(Grid::parse(g).ok_or_else(|| t.log_bad_grid.to_string())?),
        };
        Ok(QsoEntry {
            call,
            grid,
            mode: self.mode,
            start_ms,
            end_ms,
            freq_hz,
            rst_sent: self.rst_sent.trim().into(),
            rst_rcvd: self.rst_rcvd.trim().into(),
            tx_power: self.tx_power.trim().into(),
            comment: self.comment.trim().into(),
            name: self.name.trim().into(),
            keep_tx_power: self.keep_tx_power,
            keep_comment: self.keep_comment,
        })
    }
}

/// The station's window.
pub struct Station {
    commands: Box<dyn FnMut(EngineCommand)>,
    events: Option<EngineEvents>,
    engine: Option<Engine>,
    /// Commands of this frame, sent at its end.
    outbox: Vec<EngineCommand>,
    view: View,
    system_lang: Lang,
    styled: bool,
    /// The picture of the flags, made a texture with the window's style.
    flags: Option<egui::TextureHandle>,
    waterfall: Waterfall,
    tab: Tab,
    /// The tallest the tabs have been: a shorter tab keeps the room, and the windows above stay
    /// where they are, as under WSJT-X's tab widget.
    tabs_height: f32,
    /// The height of the row of columns under the buttons, the last frame: the level meter and
    /// "Pwr" reach its foot, a pixel short, so they never make it taller themselves.
    panel_height: f32,
    said: Option<Said>,
    last_tx: Option<String>,
    /// When "Erase" was last clicked, egui's time.
    erased_at: f64,
    /// When the engine was last told of the operator's activity, egui's time.
    active_at: f64,
    /// The "Pwr" slider while it is dragged.
    pwr_edit: Option<f32>,
    /// The watchdog's alarm is up, and the system was asked for attention.
    runaway: bool,
    /// The dial frequency as typed, while it is.
    dial: Option<String>,
    rx_edit: Option<u32>,
    tx_edit: Option<u32>,
    /// "DX Call", "DX Grid", "Report" and Tx1–Tx6 as typed, while they are.
    dx_call: Option<String>,
    dx_grid: Option<String>,
    report: Option<i8>,
    written: [Option<String>; 6],
    /// WSJT-Z's ignore list as written, while it is.
    ignored_edit: Option<String>,
    /// "AutoCall #" and "Auto CQ #" while they are dragged or typed into.
    turn_edit: [Option<u16>; 2],
    /// WSJT-Z's "Min Signal", the prefixes by band and the CQ targets while they are written.
    min_db_edit: Option<i32>,
    prefix_edit: Option<String>,
    targets_edit: Option<String>,
    /// WSJT-Z's "Custom Alerts" as it is being written.
    custom_alerts_edit: Option<String>,
    lookup: String,
    draft: Option<Draft>,
    /// The settings window opens on the tab it was closed on, as WSJT-X's does.
    settings_tab: SettingsTab,
    /// The path and "at the pace of the air" in the "Open recordings" window while it is open.
    open: Option<(String, bool)>,
    /// WSJT-X's "Confirm Delete" is up, for "Delete all *.wav && *.c2 files in SaveDir".
    confirm_delete: bool,
    /// The folder dialog of "Select", over "Save Directory" or "Open recordings".
    browse: Option<Browse>,
    /// The line of `CALL3.TXT` "Add" found the partner on, while WSJT-X's question whether to
    /// replace it is up.
    call3_has: Option<String>,
    log: Option<LogDraft>,
    /// "About" is up.
    about: bool,
    /// The picture of the author's blog, made a texture with the window's style.
    author: Option<egui::TextureHandle>,
}

impl Station {
    /// The window of a running engine. Closing it ends the engine, and so releases PTT.
    pub fn new(engine: Engine, events: EngineEvents, system_lang: Lang) -> Station {
        let sender = engine.sender();
        let mut station = Station::detached(
            move |c| {
                sender.send(c);
            },
            system_lang,
        );
        station.events = Some(events);
        station.engine = Some(engine);
        station
    }

    /// The window alone: its commands go to `commands`, the engine's events come in through
    /// [`Station::apply`]. `system_lang` is its language while the settings name none.
    pub fn detached(commands: impl FnMut(EngineCommand) + 'static, system_lang: Lang) -> Station {
        Station {
            commands: Box::new(commands),
            events: None,
            engine: None,
            outbox: Vec::new(),
            view: View::default(),
            system_lang,
            styled: false,
            flags: None,
            waterfall: Waterfall::default(),
            tab: Tab::Tx,
            tabs_height: 0.0,
            panel_height: 0.0,
            said: None,
            last_tx: None,
            erased_at: f64::NEG_INFINITY,
            active_at: f64::NEG_INFINITY,
            pwr_edit: None,
            runaway: false,
            dial: None,
            rx_edit: None,
            tx_edit: None,
            dx_call: None,
            dx_grid: None,
            report: None,
            written: Default::default(),
            ignored_edit: None,
            turn_edit: [None; 2],
            min_db_edit: None,
            prefix_edit: None,
            targets_edit: None,
            custom_alerts_edit: None,
            lookup: String::new(),
            draft: None,
            settings_tab: SettingsTab::General,
            open: None,
            confirm_delete: false,
            browse: None,
            call3_has: None,
            log: None,
            about: false,
            author: None,
        }
    }

    /// What the window shows.
    pub fn view(&self) -> &View {
        &self.view
    }

    fn lang(&self) -> Lang {
        // The engine's, one for the window and the page (the owner, 2026-12-18).
        self.view.settings.lang.unwrap_or(self.system_lang)
    }

    /// What an event of the engine changes in the window.
    pub fn apply(&mut self, event: &EngineEvent) {
        match event {
            EngineEvent::Spectrum(row) => self.waterfall.add(row),
            EngineEvent::Notice(n) => self.said = Some(Said::Notice(n.clone())),
            EngineEvent::FreeChoice(c) => self.said = Some(Said::Free(*c)),
            EngineEvent::Logged(l) => {
                self.said = Some(Said::Logged {
                    call: l.call.clone(),
                    simulated: l.simulated,
                });
            }
            EngineEvent::PlaybackDone => self.said = Some(Said::PlaybackDone),
            EngineEvent::Call3Has(line) => self.call3_has = Some(line.clone()),
            EngineEvent::Folder(f) => {
                if let Some(b) = &mut self.browse {
                    b.typed = f.path.display().to_string();
                    b.picked = None;
                    b.folder = Some(f.clone());
                }
            }
            EngineEvent::Transmit(t) if t.on => self.last_tx = Some(t.text.clone()),
            _ => {}
        }
        self.view.apply(event);
    }

    fn pump(&mut self) {
        let Some(events) = self.events.take() else {
            return;
        };
        for _ in 0..EVENTS_PER_FRAME {
            match events.try_recv() {
                Some(e) => self.apply(&e),
                None => break,
            }
        }
        self.events = Some(events);
    }

    /// The whole window, drawn once a frame.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.styled {
            style(&ctx);
            self.flags = Some(flags_texture(&ctx));
            self.author = author_texture(&ctx);
            self.styled = true;
        }
        self.pump();
        look(&ctx, self.view.settings.dark_style);
        let t = self.lang().text();
        self.alert(&ctx);
        self.activity(&ctx);
        self.keys(&ctx);

        egui::Panel::top("menu").show(ui, |ui| self.menu(ui, t));
        if !self.view.settings.waterfall.hidden {
            egui::Panel::top("waterfall")
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    let rows = waterfall::ROWS as f32;
                    let current = &self.view.settings.waterfall;
                    let mut controls = current.controls;
                    let click = self.waterfall.show(ui, &self.view, t, rows, &mut controls);
                    if let Some(c) = click {
                        if c.rx {
                            self.outbox.push(EngineCommand::RxFrequency(c.hz));
                        }
                        // WSJT-X's `setFreq4`: a transmission under way moves there at once.
                        if c.tx {
                            self.outbox.push(EngineCommand::TxFrequencyNow(c.hz));
                        }
                        if c.decode && !self.view.decoding {
                            self.outbox.push(EngineCommand::DecodeAgain);
                        }
                    }
                    let mut new = (controls != current.controls).then(|| WideGraph {
                        controls,
                        ..current.clone()
                    });
                    if current.controls {
                        new = self.waterfall.controls(ui, current, t).or(new);
                    }
                    if let Some(w) = new {
                        self.outbox.push(EngineCommand::Waterfall(w));
                    }
                });
        }
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui, t));
        egui::Panel::bottom("controls").show(ui, |ui| self.controls(ui, t));
        egui::CentralPanel::default().show(ui, |ui| self.windows(ui, t));
        self.settings_window(&ctx, t);
        self.open_window(&ctx, t);
        self.browse_window(&ctx, t);
        self.delete_window(&ctx, t);
        self.call3_window(&ctx, t);
        self.log_window(&ctx, t);
        self.about_window(&ctx, t);

        for c in std::mem::take(&mut self.outbox) {
            (self.commands)(c);
        }
        // The waterfall moves 15 to 20 lines a second; the clock needs a few frames a second, and
        // with the waterfall hidden those are all.
        let busy = !self.view.settings.waterfall.hidden
            && (self.view.listening != Listening::Off || self.view.transmitting.is_some());
        ctx.request_repaint_after(Duration::from_millis(if busy { 50 } else { 250 }));
    }

    /// When the watchdog takes the permission, WSJT-X asks the system for attention
    /// (`QApplication::alert`): the window's entry in the taskbar flashes until it is looked at.
    fn alert(&mut self, ctx: &egui::Context) {
        let tripped = self.view.qso.as_ref().is_some_and(|q| q.watchdog_tripped);
        if tripped && !self.runaway {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }
        self.runaway = tripped;
    }

    /// WSJT-X restarts its Tx watchdog on every key and click in its main window; so does the
    /// window, telling the engine at most once a second.
    fn activity(&mut self, ctx: &egui::Context) {
        let (pressed, now) = ctx.input(|i| {
            let pressed = i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key { pressed: true, .. }
                        | egui::Event::PointerButton { pressed: true, .. }
                )
            });
            (pressed, i.time)
        });
        if pressed && now - self.active_at >= 1.0 {
            self.active_at = now;
            self.outbox.push(EngineCommand::Activity);
        }
    }

    /// WSJT-X's keys: Esc halts Tx, F2 opens the settings; and Ctrl+O the recordings, as WSJT-X's
    /// "Open", and Ctrl+L looks the partner up in `CALL3.TXT`. Alt+1–6 send that message of tab "1" now, Ctrl+1–6 next (WSJT-X's shortcuts of
    /// its "Now" buttons and "Next" radio buttons).
    fn keys(&mut self, ctx: &egui::Context) {
        let open = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
        let digits = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
        ];
        let lookup = KeyboardShortcut::new(Modifiers::COMMAND, Key::L);
        let (esc, f2, ctrl_o, ctrl_l, now, next) = ctx.input_mut(|i| {
            let mut digit = |modifiers| {
                let mut found = None;
                for (n, &key) in digits.iter().enumerate() {
                    if i.consume_shortcut(&KeyboardShortcut::new(modifiers, key)) {
                        found = Some(TXS[n]);
                    }
                }
                found
            };
            let (now, next) = (digit(Modifiers::ALT), digit(Modifiers::COMMAND));
            (
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::F2),
                i.consume_shortcut(&open),
                i.consume_shortcut(&lookup),
                now,
                next,
            )
        });
        // A window on top takes Esc for itself, as WSJT-X's dialogs do.
        if self.draft.is_some()
            || self.open.is_some()
            || self.browse.is_some()
            || self.log.is_some()
            || self.confirm_delete
            || self.call3_has.is_some()
            || self.about
        {
            return;
        }
        if esc {
            self.outbox.push(EngineCommand::HaltTx);
        }
        if f2 {
            self.open_settings();
        }
        if ctrl_o {
            self.open_recordings();
        }
        // WSJT-X's Ctrl+L: "Lookup", and the standard messages made again.
        if ctrl_l && self.view.qso.as_ref().is_some_and(|q| q.partner.is_some()) {
            self.outbox.push(EngineCommand::LookupCall3);
            self.outbox.push(EngineCommand::GenerateMessages);
        }
        // As the buttons: a Hound sends only Tx1 and Tx3.
        let hound = self.view.settings.hound;
        let allowed = |tx: &Tx| !hound || matches!(tx, Tx::Tx1 | Tx::Tx3);
        if self.view.qso.is_some() {
            if let Some(tx) = now.filter(allowed) {
                self.outbox.push(EngineCommand::Now(tx));
            }
            if let Some(tx) = next.filter(allowed) {
                self.outbox.push(EngineCommand::Select(tx));
            }
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui, t: &Text) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button(t.file, |ui| {
                let keys = ui
                    .ctx()
                    .format_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::O));
                if ui
                    .add(egui::Button::new(t.open_recordings).shortcut_text(keys))
                    .clicked()
                {
                    self.open_recordings();
                    ui.close();
                }
                ui.separator();
                if ui.button(t.delete_saved).clicked() {
                    self.confirm_delete = true;
                    ui.close();
                }
                ui.separator();
                if ui
                    .add(egui::Button::new(t.settings_menu).shortcut_text("F2"))
                    .clicked()
                {
                    self.open_settings();
                    ui.close();
                }
                ui.separator();
                if ui.button(t.exit).clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            // WSJT-X's menu "View": "Wide Graph" shows the waterfall or hides it, in the window
            // and on the page alike (the owner, 2026-12-18); hidden, the window is drawn a few
            // times a second instead of with every line of it. Its last item, "Use Dark Style",
            // the look of both.
            ui.menu_button(t.view_menu, |ui| {
                let mut shown = !self.view.settings.waterfall.hidden;
                if ui.checkbox(&mut shown, t.wide_graph).changed() {
                    self.outbox.push(EngineCommand::Waterfall(WideGraph {
                        hidden: !shown,
                        ..self.view.settings.waterfall.clone()
                    }));
                    ui.close();
                }
                let mut dark = self.view.settings.dark_style;
                if ui.checkbox(&mut dark, t.dark_style).changed() {
                    let settings = Settings {
                        dark_style: dark,
                        ..self.view.settings.clone()
                    };
                    self.outbox
                        .push(EngineCommand::Settings(Box::new(settings)));
                    ui.close();
                }
            });
            ui.menu_button(t.mode, |ui| {
                for mode in [Mode::Ft8, Mode::Ft4] {
                    if ui
                        .radio(self.view.settings.mode == mode, mode.name())
                        .clicked()
                    {
                        self.outbox.push(EngineCommand::Mode(mode));
                        ui.close();
                    }
                }
            });
            // WSJT-X's menu "Decode": the depth, and "Enable AP", which WSJT-X has for FT8 alone,
            // its FT4 decoder trying what the QSO allows whenever it decodes. After them JTDX's
            // "AGCc", a button of its main window, which is the decoder's switch as they are.
            ui.menu_button(t.decode_menu, |ui| {
                let s = &self.view.settings;
                let mut decoding = s.decoding.clone();
                for (depth, name) in [
                    (Depth::Quick, t.fast),
                    (Depth::Normal, t.normal),
                    (Depth::Deep, t.deep),
                ] {
                    if ui.radio(decoding.depth == depth, name).clicked() {
                        decoding.depth = depth;
                    }
                }
                ui.separator();
                if s.mode == Mode::Ft8 {
                    ui.checkbox(&mut decoding.ap, t.enable_ap);
                }
                ui.checkbox(&mut decoding.agcc, t.agcc)
                    .on_hover_text(t.agcc_tip);
                if decoding != s.decoding {
                    let settings = Settings {
                        decoding,
                        ..s.clone()
                    };
                    self.outbox
                        .push(EngineCommand::Settings(Box::new(settings)));
                    ui.close();
                }
            });
            // WSJT-X's menu "Save".
            ui.menu_button(t.save_menu, |ui| {
                let s = &self.view.settings;
                let mut save = s.save.clone();
                for (periods, name) in [
                    (SavePeriods::None, t.save_none),
                    (SavePeriods::Decoded, t.save_decoded),
                    (SavePeriods::All, t.save_all),
                ] {
                    if ui.radio(save.periods == periods, name).clicked() {
                        save.periods = periods;
                    }
                }
                ui.checkbox(&mut save.remove_after_30_days, t.remove_after_30_days);
                ui.separator();
                for (all_txt, name) in [
                    (AllTxt::One, t.all_txt_one),
                    (AllTxt::Yearly, t.all_txt_yearly),
                    (AllTxt::Monthly, t.all_txt_monthly),
                    (AllTxt::Off, t.all_txt_off),
                ] {
                    if ui.radio(save.all_txt == all_txt, name).clicked() {
                        save.all_txt = all_txt;
                    }
                }
                if save != s.save {
                    let settings = Settings { save, ..s.clone() };
                    self.outbox
                        .push(EngineCommand::Settings(Box::new(settings)));
                    ui.close();
                }
            });
            // WSJT-X's menu "Help": "About".
            ui.menu_button(t.help_menu, |ui| {
                if ui.button(t.about).clicked() {
                    self.about = true;
                    ui.close();
                }
            });
        });
    }

    // ------------------------------------------------------------------ the two windows

    fn windows(&mut self, ui: &mut egui::Ui, t: &Text) {
        let v = &self.view;
        let mut pick = None;
        ui.columns(2, |cols| {
            // WSJT-X's line between periods before the first decode of each.
            let band: Vec<Row> = v
                .band_activity
                .iter()
                .flat_map(|d| {
                    let separator = d.separator.as_deref().map(|text| Row::Separator {
                        period: d.period,
                        text,
                    });
                    separator.into_iter().chain([Row::Decode(d)])
                })
                .collect();
            let rx = &v.rx_frequency;
            let flags = self.flags.as_ref().map(|f| f.id());
            let band_row = |i| band[i];
            let left = decode_window(
                &mut cols[0],
                t.band_activity,
                (band.len(), band_row),
                true,
                flags,
                v,
                t,
            );
            let right = decode_window(
                &mut cols[1],
                t.rx_frequency,
                (rx.len(), |i| match &rx[i] {
                    Line::Decode(d) => Row::Decode(d),
                    Line::Transmit(x) => Row::Transmit(x),
                }),
                false,
                flags,
                v,
                t,
            );
            pick = left.or(right);
        });
        match pick {
            Some(Pick::Call(id)) => self.outbox.push(EngineCommand::Call(id)),
            Some(Pick::Ignore(id)) => self.outbox.push(EngineCommand::IgnoreDecode(id)),
            None => {}
        }
    }

    // ------------------------------------------------------------------ the controls

    fn controls(&mut self, ui: &mut egui::Ui, t: &Text) {
        let pal = palette(ui);
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            // WSJT-X's "CQ only", first in the row, which says "CQ/73" when 73s count too and
            // which a Hound does not have.
            let s = &self.view.settings;
            if !s.hound {
                let (name, tip) = if s.highlighting.also_73 || s.treat_73 {
                    (t.cq_73, t.cq_73_tip)
                } else {
                    (t.cq_only, t.cq_only_tip)
                };
                let mut on = s.cq_only;
                if ui.checkbox(&mut on, name).on_hover_text(tip).changed() {
                    self.outbox.push(EngineCommand::Settings(Box::new(Settings {
                        cq_only: on,
                        ..s.clone()
                    })));
                }
            }
            let size = vec2(118.0, 24.0);
            let log = ui.add(egui::Button::new(t.log_qso).min_size(size));
            if log.on_hover_text(t.log_qso_tip).clicked() {
                self.open_log();
            }
            let stop = ui.add(egui::Button::new(t.stop).min_size(size));
            if stop.on_hover_text(t.stop_tip).clicked() {
                self.outbox.push(EngineCommand::Monitor(false));
            }
            let monitoring = self.view.listening == Listening::SoundCard;
            if ui
                .add(lit(t.monitor, monitoring, pal.monitor_on, pal.rx).min_size(size))
                .clicked()
            {
                self.outbox.push(EngineCommand::Monitor(!monitoring));
            }
            let erase = ui.add(egui::Button::new(t.erase).min_size(size));
            if erase.on_hover_text(t.erase_tip).clicked() {
                // WSJT-X's "Erase": the right window, and both when clicked again within half a
                // second (`MainWindow::on_EraseButton_clicked`).
                let now = ui.input(|i| i.time);
                let both = now - self.erased_at < 0.5;
                self.erased_at = now;
                self.outbox
                    .push(EngineCommand::Erase(if both { 2 } else { 1 }));
            }
            // WSJT-X's "Decode": cyan while the decoder is busy, and not to be pressed then
            // (`decodeBusy`).
            let busy = self.view.decoding;
            let mut name = RichText::new(t.decode);
            if busy {
                name = name.color(Color32::BLACK);
            }
            let decode = egui::Button::new(name).selected(busy);
            let decode = if busy {
                decode
                    .fill(DECODING)
                    .stroke(Stroke::new(1.0, Color32::BLACK))
            } else {
                decode
            };
            let decode = ui.add_enabled(!busy, decode.min_size(size));
            if decode.on_hover_text(t.decode_tip).clicked() {
                self.outbox.push(EngineCommand::DecodeAgain);
            }
            let enabled = self.view.qso.as_ref().is_some_and(|q| q.tx_enabled);
            if ui
                .add(lit(t.enable_tx, enabled, pal.tx_on, pal.tx).min_size(size))
                .clicked()
            {
                // Lit, it takes the permission away, as WSJT-X's button does.
                self.outbox.push(if enabled {
                    EngineCommand::HaltTx
                } else {
                    EngineCommand::EnableTx
                });
            }
            if ui
                .add(egui::Button::new(t.halt_tx).min_size(size))
                .clicked()
            {
                self.outbox.push(EngineCommand::HaltTx);
            }
            // WSJT-X writes the Tune watchdog's seconds on the button while tuning.
            let tuning = self.view.tuning.as_ref();
            let name = match tuning.and_then(|x| x.left_s) {
                Some(s) => fill(t.seconds_left, &[&s]),
                None => t.tune.to_string(),
            };
            let tune = ui.add(lit(&name, tuning.is_some(), pal.tx_on, pal.tx).min_size(size));
            if tune.on_hover_text(t.tune_tip).clicked() {
                self.outbox.push(EngineCommand::Tune(tuning.is_none()));
            }
            // WSJT-Z's "Pounce", where WSJT-Z has it.
            let mut pounce = self.view.qso.as_ref().is_some_and(|q| q.pounce);
            let check = ui.checkbox(&mut pounce, t.pounce);
            if check.on_hover_text(t.pounce_tip).changed() {
                self.outbox.push(EngineCommand::Pounce(pounce));
            }
        });
        ui.separator();
        // The lines between the columns are drawn after them, as tall as they are: a separator
        // would stretch to the height on offer, and the panel would grow a little each frame.
        let row = ui.horizontal_top(|ui| {
            self.dial_column(ui, t);
            let a = gap(ui);
            self.dx_column(ui, t);
            let b = gap(ui);
            self.frequency_column(ui, t);
            let c = gap(ui);
            // The tabs leave room for WSJT-X's "Pwr" at the right edge of the panel.
            let width = (ui.available_width() - PWR_WIDTH - 8.0).max(0.0);
            ui.allocate_ui(vec2(width, 0.0), |ui| self.tabs(ui, t));
            let level = self.view.settings.audio.tx_level_db;
            let height = self.panel_height - 1.0;
            if let Some(db) = pwr_slider(ui, &mut self.pwr_edit, level, height, t) {
                self.outbox.push(EngineCommand::TxLevel(db));
            }
            [a, b, c]
        });
        self.panel_height = row.response.rect.height();
        for x in row.inner {
            let y = row.response.rect.y_range();
            ui.painter().vline(x, y, Stroke::new(1.0, pal.line));
        }
        ui.add_space(2.0);
    }

    /// The band and the dial frequency, the clock and the level, where WSJT-X has them.
    fn dial_column(&mut self, ui: &mut egui::Ui, t: &Text) {
        let pal = palette(ui);
        let s = &self.view.settings;
        ui.vertical(|ui| {
            ui.set_width(200.0);
            let mut pick = None;
            let mut hound = None;
            ui.horizontal(|ui| {
                let label = ui.label(t.band);
                let combo = egui::ComboBox::from_id_salt("band")
                    .selected_text(band_near(&self.view).unwrap_or("—"))
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        for f in self.view.frequencies.iter().filter(|f| f.mode == s.mode) {
                            let text = format!("{:<6}{:.3}", f.band, f.hz as f64 / 1e6);
                            if ui.selectable_label(f.hz == s.dial_hz, text).clicked() {
                                pick = Some(f.hz);
                            }
                        }
                    });
                combo.response.labelled_by(label.id);
                // WSJT-X's "H" by the dial, red while FT8's Hound is on, and white on it in
                // either look.
                let name: egui::WidgetText = if s.hound {
                    RichText::new(t.hound_button).color(Color32::WHITE).into()
                } else {
                    t.hound_button.into()
                };
                let h = ui.add(lit(name, s.hound, ALARM, pal.tx));
                if h.on_hover_text(t.hound_button_tip).clicked() {
                    hound = Some(!s.hound);
                }
            });
            if let Some(hz) = pick {
                self.outbox.push(EngineCommand::Dial(hz));
            }
            if let Some(hound) = hound {
                let s = Settings { hound, ..s.clone() };
                self.outbox.push(EngineCommand::Settings(Box::new(s)));
            }
            ui.horizontal(|ui| {
                let shown = format!("{:.6}", s.dial_hz as f64 / 1e6);
                let mut text = self.dial.clone().unwrap_or(shown);
                let edit = TextEdit::singleline(&mut text)
                    .font(FontId::monospace(18.0))
                    .desired_width(130.0);
                let field = ui.add(edit);
                let unit = ui.label(t.mhz);
                let field = field.labelled_by(unit.id);
                if field.has_focus() {
                    self.dial = Some(text);
                } else if self.dial.take().is_some() || field.lost_focus() || field.changed() {
                    // Enter or a click elsewhere sets it, and so does a screen reader setting the
                    // field without focusing it; Esc leaves the dial as it was.
                    let escaped = ui.input(|i| i.key_pressed(Key::Escape));
                    match dial_from_text(&text) {
                        Some(hz) if !escaped && hz != s.dial_hz => {
                            self.outbox.push(EngineCommand::Dial(hz));
                        }
                        _ => {}
                    }
                }
            });
            ui.label(RichText::new(utc_now(&self.view)).monospace().size(18.0));
            // Down to the foot of the panel.
            let used = ui.min_rect().height() + ui.spacing().item_spacing.y;
            let height = (self.panel_height - used - 1.0).max(90.0);
            level_meter(ui, self.view.level.as_ref(), height, t);
        });
    }

    /// WSJT-X's "DX Call" and "DX Grid", typed into, and the reports of the QSO.
    fn dx_column(&mut self, ui: &mut egui::Ui, t: &Text) {
        let pal = palette(ui);
        let partner = self.view.qso.as_ref().and_then(|q| q.partner.as_ref());
        let call = partner.map_or(String::new(), |p| p.call.clone());
        let grid = partner
            .and_then(|p| p.grid.as_ref())
            .map(|g| g.to_string())
            .unwrap_or_default();
        ui.vertical(|ui| {
            egui::Grid::new("dx")
                .num_columns(2)
                .spacing([10.0, 2.0])
                .show(ui, |ui| {
                    let call_label = ui.label(RichText::new(t.dx_call).color(pal.dim));
                    let grid_label = ui.label(RichText::new(t.dx_grid).color(pal.dim));
                    ui.end_row();
                    let (field, typed) = entry(ui, &mut self.dx_call, &call, 100.0);
                    field
                        .labelled_by(call_label.id)
                        .on_hover_text(t.dx_call_tip);
                    if let Some(call) = typed {
                        self.outbox.push(EngineCommand::DxCall(call));
                    }
                    let (field, typed) = entry(ui, &mut self.dx_grid, &grid, 100.0);
                    field
                        .labelled_by(grid_label.id)
                        .on_hover_text(t.dx_grid_tip);
                    // What is not a square is not taken, as WSJT-X's box does not take it.
                    match typed.as_deref().map(str::trim) {
                        Some("") => self.outbox.push(EngineCommand::DxGrid(None)),
                        Some(text) => {
                            if let Some(grid) = Grid::parse(text) {
                                self.outbox.push(EngineCommand::DxGrid(Some(grid)));
                            }
                        }
                        None => {}
                    }
                    ui.end_row();
                });
            let partner = self.view.qso.as_ref().and_then(|q| q.partner.as_ref());
            if let Some(b) = partner.and_then(|p| p.bearing) {
                let (az, km) = (b.azimuth.to_string(), b.km.to_string());
                ui.label(fill(t.bearing, &[&az, &km]));
            }
            // WSJT-X's "Lookup" and "Add" under them, for `CALL3.TXT`. A right-click looks the
            // callsign up on QRZ.com or HamQTH, and so does a double-click on "Lookup" on QRZ.com.
            let call = partner.map(|p| p.call.clone());
            ui.horizontal(|ui| {
                let some = call.is_some();
                let lookup = ui.add_enabled(some, egui::Button::new(t.lookup));
                let lookup = lookup.on_hover_text(t.lookup_tip);
                if lookup.clicked() {
                    self.outbox.push(EngineCommand::LookupCall3);
                }
                let add = ui.add_enabled(some, egui::Button::new(t.add));
                let add = add.on_hover_text(t.add_tip);
                if add.clicked() {
                    self.outbox
                        .push(EngineCommand::AddToCall3 { replace: false });
                }
                let site = if lookup.double_clicked() || lookup.secondary_clicked() {
                    Some("https://www.qrz.com/db/")
                } else if add.secondary_clicked() {
                    Some("https://www.hamqth.com/")
                } else {
                    None
                };
                if let (Some(site), Some(call)) = (site, &call) {
                    ui.ctx()
                        .open_url(egui::OpenUrl::new_tab(format!("{site}{call}")));
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new(t.reports).color(pal.dim));
            if let Some(p) = partner {
                let none = "—".to_string();
                let sent = p.rst_sent.as_ref().unwrap_or(&none);
                let rcvd = p.rst_rcvd.as_ref().unwrap_or(&none);
                ui.label(fill(t.sent_rcvd, &[sent, rcvd]));
            }
            // The transceiver's meters, those it reads.
            if !self.view.rig.meters.is_empty() {
                ui.add_space(6.0);
                rig_meters(ui, &self.view.rig.meters, t);
            }
        });
    }

    /// "Tx even/1st", "Hold Tx Freq", the Tx and Rx frequencies; and beside them, where WSJT-Z has
    /// them, "Auto CQ" and "Auto Call". A Hound has "Rx All Freqs" and its red label there, and
    /// the rest is the Hound's, as WSJT-X sets it (`on_actionFT8_triggered`).
    fn frequency_column(&mut self, ui: &mut egui::Ui, t: &Text) {
        let pal = palette(ui);
        let s = &self.view.settings;
        let hound = s.hound;
        ui.vertical(|ui| {
            let mut first = self.view.qso.as_ref().is_some_and(|q| q.tx_first);
            let check = egui::Checkbox::new(&mut first, t.tx_first);
            if ui.add_enabled(!hound, check).changed() {
                self.outbox.push(EngineCommand::TxFirst(first));
            }
            if hound {
                let mut all = s.rx_all_freqs;
                let check = ui.checkbox(&mut all, t.rx_all_freqs);
                if check.on_hover_text(t.rx_all_freqs_tip).changed() {
                    self.outbox.push(EngineCommand::Settings(Box::new(Settings {
                        rx_all_freqs: all,
                        ..s.clone()
                    })));
                }
                indicator(ui, t.hound, Some(ALARM), Color32::WHITE);
            }
            // WSJT-X disables "Hold Tx Freq" and "Tx" while a transmission goes out with split
            // (`transmitDisplay`).
            let held = self.view.tx_frequency_held();
            let mut hold = s.hold_tx || hound;
            let check = egui::Checkbox::new(&mut hold, t.hold_tx);
            if ui.add_enabled(!hound && !held, check).changed() {
                self.outbox.push(EngineCommand::Settings(Box::new(Settings {
                    hold_tx: hold,
                    ..s.clone()
                })));
            }
            egui::Grid::new("tx-rx").num_columns(2).show(ui, |ui| {
                let label = ui.label("Tx");
                let field = ui.add_enabled_ui(!held, |ui| {
                    ui.horizontal(|ui| {
                        let hz =
                            drag_field(ui, label.id, &mut self.tx_edit, s.tx_hz, 0..=5000, t.hz);
                        // WSJT-Z's "Auto" by it: a free Tx frequency, once. A right-click
                        // turns "Keep Tx on a quiet frequency" on or off, green while on.
                        let follow = s.free_freq.follow;
                        let auto = lit(t.free_freq_auto, follow, pal.monitor_on, pal.rx);
                        let auto = ui.add_enabled(!hound, auto);
                        let tip = format!("{}\n\n{}", t.free_freq_tip, t.free_freq_hint);
                        let auto = auto.on_hover_text(tip);
                        if auto.secondary_clicked() {
                            let mut s = s.clone();
                            s.free_freq.follow = !follow;
                            self.outbox.push(EngineCommand::Settings(Box::new(s)));
                        }
                        (hz, auto.clicked())
                    })
                    .inner
                });
                let (hz, auto) = field.inner;
                if let Some(hz) = hz {
                    self.outbox.push(EngineCommand::TxFrequency(hz));
                }
                if auto {
                    self.outbox.push(EngineCommand::FreeFrequency);
                }
                ui.end_row();
                let label = ui.label("Rx");
                let hz = drag_field(ui, label.id, &mut self.rx_edit, s.rx_hz, 0..=5000, t.hz);
                if let Some(hz) = hz {
                    self.outbox.push(EngineCommand::RxFrequency(hz));
                }
                ui.end_row();
                // WSJT-X's "Report", under the frequencies.
                let label = ui.label(t.report).on_hover_text(t.report_tip);
                let report = self.view.qso.as_ref().map_or(-15, |q| q.report);
                let db = drag_field(ui, label.id, &mut self.report, report, -50..=49, t.db);
                if let Some(db) = db {
                    self.outbox.push(EngineCommand::Report(db));
                }
                ui.end_row();
            });
            for (mode, name) in [
                (Automation::AutoCq, t.auto_cq),
                (Automation::AutoCall, t.auto_call),
                (Automation::AutoQueue, t.auto_queue),
            ] {
                let mut on = s.automation == mode;
                let check = egui::Checkbox::new(&mut on, name);
                if ui.add_enabled(!hound, check).changed() {
                    let next = if on { mode } else { Automation::Manual };
                    self.outbox.push(EngineCommand::Automation(next));
                }
            }
            // WSJT-Z's "Mode Now", there while mode switching is on.
            if s.mode_switch.enabled && !hound {
                let now = ui.button(t.mode_now).on_hover_text(t.mode_now_tip);
                if now.clicked() {
                    self.outbox.push(EngineCommand::ModeNow);
                }
            }
            // WSJT-Z's "Filtering", green while it is on.
            let mut on = s.filtering.enabled;
            let title = RichText::new(t.filtering);
            let title = if on {
                title.background_color(FILTERING_ON).color(Color32::WHITE)
            } else {
                title
            };
            let check = ui.checkbox(&mut on, title).on_hover_text(t.filtering_tip);
            if check.changed() {
                let mut s = s.clone();
                s.filtering.enabled = on;
                self.outbox.push(EngineCommand::Settings(Box::new(s)));
            }
        });
    }

    fn tabs(&mut self, ui: &mut egui::Ui, t: &Text) {
        ui.vertical(|ui| {
            ui.set_min_height(self.tabs_height);
            ui.horizontal(|ui| {
                // Nine tabs in a row in Ukrainian too.
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.spacing_mut().button_padding.x = 3.0;
                ui.selectable_value(&mut self.tab, Tab::Tx, "1");
                ui.selectable_value(&mut self.tab, Tab::CallInfo, t.call_info);
                ui.selectable_value(&mut self.tab, Tab::HeardBy, t.heard_by_tab);
                ui.selectable_value(&mut self.tab, Tab::Filtering, t.filtering);
                ui.selectable_value(&mut self.tab, Tab::Prefixes, t.prefixes_tab);
                ui.selectable_value(&mut self.tab, Tab::Ignore, t.ignore_tab);
                ui.selectable_value(&mut self.tab, Tab::Alerts, t.alerts_tab);
                ui.selectable_value(&mut self.tab, Tab::Others, t.others_tab);
                ui.selectable_value(&mut self.tab, Tab::UaHam, "UaHam");
            });
            ui.separator();
            match self.tab {
                Tab::Tx => self.tab_tx(ui, t),
                Tab::UaHam => self.tab_uaham(ui, t),
                Tab::CallInfo => self.tab_call_info(ui, t),
                Tab::HeardBy => self.tab_heard_by(ui, t),
                Tab::Filtering => self.tab_filtering(ui, t),
                Tab::Prefixes => self.tab_prefixes(ui, t),
                Tab::Ignore => self.tab_ignore(ui, t),
                Tab::Alerts => self.tab_alerts(ui, t),
                Tab::Others => self.tab_others(ui, t),
            }
            self.tabs_height = self.tabs_height.max(ui.min_rect().height());
        });
    }

    /// WSJT-X's tab "1": Tx1–Tx6 to write in, the one that goes out next picked under "Next",
    /// and "Now" to send one at once; "Generate Std Msgs" over them. A Hound sends only Tx1 and
    /// Tx3.
    fn tab_tx(&mut self, ui: &mut egui::Ui, t: &Text) {
        let pal = palette(ui);
        let Some(q) = &self.view.qso else {
            return;
        };
        let (next, messages) = (q.next, q.messages.clone());
        let callers = q.callers.clone();
        let hound = self.view.settings.hound;
        let tx1_skipped = q.tx1_skipped;
        let keep_tx5 = q.keep_tx5;
        let macros = self.view.settings.macros.clone();
        let mut macro_picked = None;
        // WSJT-X's double-clicks on Tx1, Tx4 and Tx5, on "Next" or "Now": Tx1 skipped or not, RR73
        // or RRR, the standard 73 back. The first two are settings of the engine.
        let mut double = None;
        // Tab "1" in two blocks: WSJT-X's Tx1–Tx6 on the left, the queue of a pile-up in the room
        // on the right.
        ui.horizontal_top(|ui| {
            let block = egui::Grid::new("tx1-6")
                .num_columns(3)
                .spacing([6.0, 2.0])
                .show(ui, |ui| {
                    let generate = ui.button(t.generate).on_hover_text(t.generate_tip);
                    if generate.clicked() {
                        self.outbox.push(EngineCommand::GenerateMessages);
                    }
                    ui.label(RichText::new(t.next).color(pal.dim))
                        .on_hover_text(t.next_tip);
                    ui.label(RichText::new(t.now).color(pal.dim))
                        .on_hover_text(t.now_tip);
                    ui.end_row();
                    for (n, tx) in TXS.into_iter().enumerate() {
                        // WSJT-X's boxes and radio buttons have no words: a screen reader is given
                        // their names.
                        let name = format!("Tx{}", n + 1);
                        // Tx1 skipped is greyed, as WSJT-X disables its box.
                        let written = &mut self.written[n];
                        let message = &messages[n];
                        let (field, typed) = ui
                            .add_enabled_ui(!(tx == Tx::Tx1 && tx1_skipped == Some(true)), |ui| {
                                if tx != Tx::Tx5 {
                                    return entry(ui, written, message, MESSAGE_WIDTH);
                                }
                                // WSJT-X's Tx5 is a box with "Tx Macros" to drop down.
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    let arrow = ui.spacing().interact_size.y;
                                    let width = MESSAGE_WIDTH - arrow - 2.0;
                                    // Kept, the box is yellow, as WSJT-X's stylesheet has it.
                                    let got = ui
                                        .scope(|ui| {
                                            if keep_tx5 {
                                                let v = ui.visuals_mut();
                                                v.extreme_bg_color = KEPT;
                                                v.override_text_color = Some(Color32::BLACK);
                                            }
                                            entry(ui, written, message, width)
                                        })
                                        .inner;
                                    let list = egui::ComboBox::from_id_salt("macros")
                                        .selected_text("")
                                        .width(arrow)
                                        .show_ui(ui, |ui| {
                                            for text in &macros {
                                                let line = RichText::new(text).monospace();
                                                if ui.selectable_label(false, line).clicked() {
                                                    macro_picked = Some(text.clone());
                                                }
                                            }
                                        });
                                    let id = list.response.id;
                                    ui.ctx().accesskit_node_builder(id, |node| {
                                        node.set_label(t.tx5_macros);
                                    });
                                    list.response.on_hover_text(t.free_text_tip);
                                    got
                                })
                                .inner
                            })
                            .inner;
                        ui.ctx()
                            .accesskit_node_builder(field.id, |node| node.set_label(name.as_str()));
                        if tx == Tx::Tx5 {
                            field.on_hover_text(t.free_text_tip);
                        }
                        if let Some(text) = typed {
                            // Enter in Tx5 adds what is in it to "Tx Macros", as in WSJT-X.
                            let enter = ui.input(|i| i.key_pressed(Key::Enter));
                            if tx == Tx::Tx5 && enter {
                                self.outbox.push(EngineCommand::AddMacro(text.clone()));
                            }
                            self.outbox.push(EngineCommand::Message { tx, text });
                        }
                        let allowed = !hound || matches!(tx, Tx::Tx1 | Tx::Tx3);
                        let radio = ui.add_enabled(allowed, egui::RadioButton::new(next == tx, ""));
                        let label = fill(t.next_tx, &[&name]);
                        ui.ctx()
                            .accesskit_node_builder(radio.id, |node| node.set_label(label));
                        let tip = |first: &str| match tx {
                            Tx::Tx1 => format!("{first}\n{}", t.tx1_double_tip),
                            Tx::Tx4 => format!("{first}\n{}", t.tx4_double_tip),
                            Tx::Tx5 => {
                                format!("{first}\n{}\n{}", t.tx5_double_tip, t.tx5_right_tip)
                            }
                            _ => first.to_string(),
                        };
                        let radio = radio.on_hover_text(tip(t.send_next_tip));
                        if radio.clicked() {
                            self.outbox.push(EngineCommand::Select(tx));
                        }
                        let now = egui::Button::new(format!("Tx {}", n + 1));
                        let now = ui.add_enabled(allowed, now).on_hover_text(tip(t.now_tip));
                        if now.clicked() {
                            self.outbox.push(EngineCommand::Now(tx));
                        }
                        if radio.double_clicked() || now.double_clicked() {
                            double = Some(tx);
                        }
                        // WSJT-X's right-click on Tx5 keeps its text, or lets it go.
                        if tx == Tx::Tx5 && (radio.secondary_clicked() || now.secondary_clicked()) {
                            self.outbox.push(EngineCommand::KeepTx5(!keep_tx5));
                        }
                        ui.end_row();
                    }
                })
                .response
                .rect
                .height();
            ui.separator();
            self.callers(ui, t, &callers, block);
        });
        if let Some(text) = macro_picked {
            self.outbox
                .push(EngineCommand::Message { tx: Tx::Tx5, text });
        }
        let s = &self.view.settings;
        match double {
            // Not where WSJT-X does not let Tx1 be skipped (`elide_tx1_not_allowed`).
            Some(Tx::Tx1) if tx1_skipped.is_some() => {
                self.outbox.push(EngineCommand::Settings(Box::new(Settings {
                    skip_tx1: !s.skip_tx1,
                    ..s.clone()
                })));
            }
            Some(Tx::Tx4) => self.outbox.push(EngineCommand::Settings(Box::new(Settings {
                rr73: !s.rr73,
                ..s.clone()
            }))),
            // A kept text stays, as WSJT-X's `genStdMsgs` leaves it.
            Some(Tx::Tx5) if !keep_tx5 => self.outbox.push(EngineCommand::Message {
                tx: Tx::Tx5,
                text: String::new(),
            }),
            _ => {}
        }
    }

    /// The queue of a pile-up, the right block of tab "1": the partner, those waiting in the
    /// order the automaton takes them (numbered), the gone it calls once among them, then the
    /// postponed, the logged and the gone it called. A double-click on a station, or "Next" for
    /// the first waiting, works it.
    /// The queue in `height`, the height of the Tx1–Tx6 block beside it: a long queue scrolls
    /// there, rather than push the decode windows up and "Next caller" off the window.
    fn callers(
        &mut self,
        ui: &mut egui::Ui,
        t: &Text,
        callers: &[fts_engine::api::Caller],
        height: f32,
    ) {
        let pal = palette(ui);
        use fts_engine::api::Standing;
        let period = period_secs(self.view.settings.mode);
        let waits = |c: &fts_engine::api::Caller| {
            let once = c.standing == Standing::Gone && !c.tried;
            (matches!(c.standing, Standing::Calling | Standing::Back) || once) && !c.held
        };
        // The flag before the call, as in "Band Activity": the country at a glance (the owner,
        // 2026-12-18).
        let flags = self.flags.as_ref().map(|f| f.id());
        ui.vertical(|ui| {
            let top = ui.cursor().top();
            ui.label(RichText::new(t.callers).color(pal.dim));
            let button = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
            let room = height - (ui.cursor().top() - top) - button;
            let mut pick = None;
            let mut n = 0;
            let scroll = egui::ScrollArea::vertical()
                .id_salt("callers")
                .max_height(room.max(2.0 * ui.spacing().interact_size.y));
            scroll.show(ui, |ui| {
                egui::Grid::new("callers")
                    .num_columns(5)
                    .spacing([10.0, 2.0])
                    .show(ui, |ui| {
                        for c in callers {
                            let mark = match c.standing {
                                Standing::Working => "▶".to_string(),
                                _ if waits(c) => {
                                    n += 1;
                                    n.to_string()
                                }
                                _ => String::new(),
                            };
                            ui.label(RichText::new(mark).monospace());
                            flag_place(ui, flags, c.flag.as_deref());
                            let name = if c.held {
                                format!("{} ?", c.call)
                            } else {
                                c.call.clone()
                            };
                            let tip = match &c.country {
                                Some(country) => format!("{country}\n{}", t.caller_tip),
                                None => t.caller_tip.to_string(),
                            };
                            let label = egui::Label::new(RichText::new(name).monospace())
                                .sense(Sense::click());
                            if ui.add(label).on_hover_text(tip).double_clicked() {
                                pick = Some(c.call.clone());
                            }
                            ui.label(RichText::new(format!("{:+03}", c.snr)).monospace());
                            ui.label(RichText::new(standing_text(c, t, period)).color(pal.dim));
                            ui.end_row();
                        }
                    });
            });
            let first = callers.iter().find(|c| waits(c));
            let next = ui.add_enabled(first.is_some(), egui::Button::new(t.next_caller));
            if next.on_hover_text(t.next_caller_tip).clicked() {
                pick = first.map(|c| c.call.clone());
            }
            if let Some(call) = pick {
                self.outbox.push(EngineCommand::Caller(call));
            }
        });
    }

    /// The fork's "UaHam" tab (`wsjtx/UaHam/StatusWidget.cpp`). The fork says there what the
    /// country filter does; here it is switched there too, so that a hunt is one click away.
    fn tab_uaham(&mut self, ui: &mut egui::Ui, t: &Text) {
        let v = &self.view;
        let mut filter = v.settings.filter.clone();
        egui::Grid::new("uaham")
            .num_columns(2)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                ui.label(t.country_filter);
                ui.horizontal(|ui| {
                    let text = fill(t.quick_exclude, &[&filter.excluded.len()]);
                    let exclude = ui.checkbox(&mut filter.exclude, text);
                    exclude.on_hover_text(t.quick_exclude_tip);
                    let text = fill(t.quick_hunt, &[&filter.wanted.len()]);
                    let hunt = ui.checkbox(&mut filter.hunt, text);
                    hunt.on_hover_text(t.quick_hunt_tip);
                });
                ui.end_row();
                ui.label(t.quick_continents)
                    .on_hover_text(t.quick_continents_tip);
                ui.horizontal(|ui| continent_buttons(ui, &mut filter.continents, t, false));
                ui.end_row();
                ui.label(t.decodes_hidden);
                ui.label(v.hidden.to_string());
                ui.end_row();
                ui.label("uahamaward.com:");
                ui.label(site_summary(v, t));
                ui.end_row();
                ui.label(t.qsos_sent);
                ui.label(v.site.sent.to_string());
                ui.end_row();
            });
        if ui.button(t.reset_counters).clicked() {
            self.outbox.push(EngineCommand::ResetCounters);
        }
        if filter != v.settings.filter {
            let mut s = v.settings.clone();
            s.filter = filter;
            self.outbox.push(EngineCommand::Settings(Box::new(s)));
        }
    }

    /// The fork's "Call info" tab (`wsjtx/UaHam/CallInfoWidget.cpp`): what QRZ.com has on a
    /// callsign, for the operator's eyes only.
    fn tab_call_info(&mut self, ui: &mut egui::Ui, t: &Text) {
        let pal = palette(ui);
        ui.horizontal(|ui| {
            let label = ui.label(t.callsign);
            let edit = TextEdit::singleline(&mut self.lookup)
                .desired_width(110.0)
                .char_limit(16);
            let field = ui.add(edit).labelled_by(label.id);
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.button(t.qrz_lookup).clicked() || enter {
                let call = self.lookup.trim().to_ascii_uppercase();
                if !call.is_empty() {
                    self.outbox.push(EngineCommand::Lookup(call));
                }
            }
        });
        if self.view.settings.qrz_user.trim().is_empty() {
            ui.label(RichText::new(t.add_qrz).color(pal.dim));
            return;
        }
        match &self.view.qrz {
            None => {
                ui.label(RichText::new(t.lookup_hint).color(pal.dim));
            }
            Some(QrzAnswer::Failed { call, reason }) => {
                ui.label(fill(t.qrz_failed, &[&format!("{call}: {reason}")]));
            }
            Some(QrzAnswer::Found(r)) => {
                let location = [&r.address, &r.town, &r.state, &r.postcode]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join(", ");
                egui::Grid::new("qrz")
                    .num_columns(2)
                    .spacing([12.0, 2.0])
                    .show(ui, |ui| {
                        for (name, value) in [
                            (t.callsign, r.call.as_str()),
                            (t.name, &r.name),
                            (t.location, &location),
                            (t.country, &r.country),
                            (t.grid, &r.grid),
                            (t.email, &r.email),
                        ] {
                            ui.label(RichText::new(name).color(pal.dim));
                            ui.label(value);
                            ui.end_row();
                        }
                    });
                let call: String = r
                    .call
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '/')
                    .collect();
                let url = format!("https://www.qrz.com/db/{}", call.replace('/', "%2F"));
                ui.hyperlink_to(t.open_qrz, url);
            }
        }
    }

    /// The program's own "Heard by": who hears this station, the last half hour. The stations
    /// that answered it on the air come in always, PSK Reporter's reports of its callsign with
    /// the box ticked. The partner of the QSO stands out.
    fn tab_heard_by(&mut self, ui: &mut egui::Ui, t: &Text) {
        let pal = palette(ui);
        let mut s = self.view.settings.clone();
        let h = &self.view.heard_by;
        ui.horizontal(|ui| {
            ui.checkbox(&mut s.psk_reporter.heard_by, t.heard_by_ask)
                .on_hover_text(t.heard_by_ask_tip);
            match (&h.error, h.asked_s) {
                (Some(e), _) => {
                    ui.label(RichText::new(e).color(pal.warning));
                }
                (None, Some(at)) => {
                    ui.label(RichText::new(fill(t.heard_by_asked, &[&hhmm(at)])).color(pal.dim));
                }
                _ => {}
            }
        });
        if s != self.view.settings {
            self.outbox.push(EngineCommand::Settings(Box::new(s)));
        }
        let h = &self.view.heard_by;
        if h.stations.is_empty() {
            ui.label(RichText::new(t.heard_by_none).color(pal.dim));
            return;
        }
        let mut summary = fill(t.heard_by_summary, &[&h.stations.len(), &h.countries]);
        if let Some((call, km)) = &h.farthest {
            summary += &fill(t.heard_by_farthest, &[call, km]);
        }
        ui.label(summary);
        // How they hear this station against how it hears them: FT8UA's "you are heard weakly".
        if let Some(b) = h.balance {
            ui.label(if b.weak {
                let text = fill(t.heard_weak, &[&b.db.unsigned_abs(), &b.stations]);
                RichText::new(text).color(pal.warning)
            } else {
                RichText::new(fill(
                    t.heard_balance,
                    &[&format!("{:+03}", b.db), &b.stations],
                ))
            });
        }
        let partner = self.view.qso.as_ref().and_then(|q| q.partner.as_ref());
        let partner = partner.map(|p| p.call.as_str());
        let flags = self.flags.as_ref().map(|f| f.id());
        egui::ScrollArea::vertical()
            .id_salt("heard-by")
            .max_height(ui.available_height().max(120.0))
            .show(ui, |ui| {
                egui::Grid::new("heard-by")
                    .num_columns(10)
                    .spacing([12.0, 2.0])
                    .striped(true)
                    .show(ui, |ui| {
                        let [utc, call, country, grid, km, db, band, tx, via] = t.heard_by_columns;
                        for name in [utc, "", call, country, grid, km, db, band, tx, via] {
                            ui.label(RichText::new(name).color(pal.dim));
                        }
                        ui.end_row();
                        for st in &h.stations {
                            let mono = |text: String| RichText::new(text).monospace();
                            ui.label(mono(hhmmss_of(st.time_s)));
                            flag_place(ui, flags, st.flag.as_deref());
                            let mut name = mono(st.call.clone());
                            if Some(st.call.as_str()) == partner {
                                name = name.strong().color(pal.strong);
                            }
                            ui.label(name);
                            ui.label(st.country.clone().unwrap_or_default());
                            ui.label(mono(st.grid.clone()));
                            ui.label(mono(st.km.map(|k| k.to_string()).unwrap_or_default()));
                            ui.label(mono(st.snr.map(|s| format!("{s:+03}")).unwrap_or_default()));
                            ui.label(mono(st.band.clone()));
                            ui.label(mono(st.tx_hz.map(|f| f.to_string()).unwrap_or_default()));
                            let via = match st.via {
                                HeardVia::PskReporter => "PSK Reporter",
                                HeardVia::Air => t.heard_by_air,
                            };
                            let via = if st.reports > 1 {
                                format!("{via} ×{}", st.reports)
                            } else {
                                via.to_string()
                            };
                            ui.label(RichText::new(via).color(pal.dim));
                            ui.end_row();
                        }
                    });
            });
    }

    /// WSJT-Z's "Ignore" tab: the ignore list, one callsign a line, written in or added to.
    fn tab_ignore(&mut self, ui: &mut egui::Ui, t: &Text) {
        let s = &self.view.settings;
        let label = ui
            .horizontal(|ui| {
                let label = ui.label(t.ignored_stations);
                let mut auto = s.ignore.auto;
                let check = ui.checkbox(&mut auto, t.auto_ignore);
                if check.on_hover_text(t.auto_ignore_tip).changed() {
                    let mut s = s.clone();
                    s.ignore.auto = auto;
                    self.outbox.push(EngineCommand::Settings(Box::new(s)));
                }
                label
            })
            .inner;
        ui.horizontal(|ui| {
            let partner = self.view.qso.as_ref().and_then(|q| q.partner.as_ref());
            let add = ui.add_enabled(partner.is_some(), egui::Button::new(t.add_station));
            if add.on_hover_text(t.add_station_tip).clicked() {
                self.outbox.push(EngineCommand::IgnoreDxCall);
            }
            let keep = ui.button(t.add_to_perm_ignore);
            if keep.on_hover_text(t.add_to_perm_ignore_tip).clicked() {
                self.outbox.push(EngineCommand::KeepIgnored);
            }
            if ui
                .button(t.clear)
                .on_hover_text(t.clear_ignore_tip)
                .clicked()
            {
                self.ignored_edit = None;
                self.outbox.push(EngineCommand::ClearIgnored);
            }
        });
        // As the boxes of tab "1": what is written is set when the box is left; Esc leaves the
        // list as it was.
        let shown = self.view.ignored.join("\n");
        let mut text = self.ignored_edit.clone().unwrap_or_else(|| shown.clone());
        let edit = TextEdit::multiline(&mut text)
            .font(FontId::monospace(14.0))
            .desired_rows(4)
            .desired_width(180.0);
        let field = ui.add(edit).labelled_by(label.id);
        let field = field.on_hover_text(t.ignored_tip);
        if field.has_focus() {
            self.ignored_edit = Some(text);
        } else if self.ignored_edit.take().is_some() || field.changed() {
            let escaped = ui.input(|i| i.key_pressed(Key::Escape));
            if !escaped && text != shown {
                let calls = text.split_whitespace().map(String::from).collect();
                self.outbox.push(EngineCommand::IgnoreList(calls));
            }
        }
    }

    /// WSJT-Z's tab "Filtering": a station is filtered when one of the boxes checked is worked
    /// before, on this band or on any. Its continents are the UaHam tab's.
    fn tab_filtering(&mut self, ui: &mut egui::Ui, t: &Text) {
        let mut s = self.view.settings.clone();
        let f = &mut s.filtering;
        ui.horizontal_top(|ui| {
            let groups = [
                (
                    "new-on-band",
                    t.new_on_band,
                    t.new_on_band_tip,
                    &mut f.new_on_band,
                ),
                ("new", t.new_any, t.new_any_tip, &mut f.new),
            ];
            for (id, title, tip, news) in groups {
                ui.group(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(title).strong()).on_hover_text(tip);
                        news_boxes(ui, id, news, t);
                    });
                });
            }
        });
        if s != self.view.settings {
            self.outbox.push(EngineCommand::Settings(Box::new(s)));
        }
    }

    /// WSJT-Z's tab "Prefixes": the prefixes of each band, "Ignore CQ DX from:" and the CQ
    /// targets.
    fn tab_prefixes(&mut self, ui: &mut egui::Ui, t: &Text) {
        let mut s = self.view.settings.clone();
        let f = &mut s.filtering;
        let [off, include, exclude, show_only, prefer] = t.filter_modes;
        ui.horizontal(|ui| {
            let label = ui.label(t.prefix_filter);
            let options = [
                (Prefixes::Off, off),
                (Prefixes::Include, include),
                (Prefixes::Exclude, exclude),
            ];
            let combo = choice(ui, "prefix-filter", &mut f.prefixes, &options);
            combo
                .labelled_by(label.id)
                .on_hover_text(t.prefix_filter_tip);
        });
        let label = ui.label(t.prefix_lines);
        let shown = f.prefix_lines.join("\n");
        let lines = text_field(ui, &mut self.prefix_edit, &shown, true, label.id);
        if let Some(text) = lines.inner {
            f.prefix_lines = text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect();
        }
        lines.response.on_hover_text(t.prefix_lines_tip);
        egui::Grid::new("cq-targets")
            .num_columns(3)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                let label = ui.label(t.cq_dx_from).on_hover_text(t.cq_dx_from_tip);
                // As WSJT-Z lists them, after its blank, which is off.
                let codes = ["AF", "NA", "SA", "OC", "EU", "AS", "AN"];
                let mut options = vec![(None, off)];
                for code in codes {
                    let c = Continent::from_code(code);
                    let name = Continent::ALL.iter().position(|x| Some(*x) == c);
                    options.push((c, name.map_or(code, |i| t.continents[i])));
                }
                let combo = choice(ui, "cq-dx-from", &mut f.cq_dx_from, &options);
                combo.labelled_by(label.id).on_hover_text(t.cq_dx_from_tip);
                ui.end_row();
                let label = ui.label(t.cq_targets).on_hover_text(t.cq_targets_tip);
                let options = [
                    (CqTargets::Off, off),
                    (CqTargets::Include, include),
                    (CqTargets::Exclude, exclude),
                    (CqTargets::ShowOnly, show_only),
                    (CqTargets::Prefer, prefer),
                ];
                let combo = choice(ui, "cq-targets", &mut f.cq_targets, &options);
                combo.labelled_by(label.id).on_hover_text(t.cq_targets_tip);
                let shown = f.cq_target_list.join(",");
                let list = text_field(ui, &mut self.targets_edit, &shown, false, label.id);
                if let Some(text) = list.inner {
                    f.cq_target_list = text
                        .split(|c: char| c == ',' || c.is_whitespace())
                        .filter(|x| !x.is_empty())
                        .map(str::to_ascii_uppercase)
                        .collect();
                }
                list.response.on_hover_text(t.cq_target_list_tip);
                ui.end_row();
            });
        if s != self.view.settings {
            self.outbox.push(EngineCommand::Settings(Box::new(s)));
        }
    }

    /// WSJT-Z's tab "Alerts": a beep and a line in its log for a station calling CQ that is new
    /// as the boxes say, or whose callsign has one of the parts of "Custom Alerts" in it.
    fn tab_alerts(&mut self, ui: &mut egui::Ui, t: &Text) {
        let mut s = self.view.settings.clone();
        let a = &mut s.alerts;
        ui.horizontal_top(|ui| {
            let groups = [
                ("alert-new", t.new_any, &mut a.new),
                ("alert-new-on-band", t.new_on_band, &mut a.new_on_band),
            ];
            for (id, title, news) in groups {
                ui.group(|ui| {
                    ui.vertical(|ui| {
                        let title = ui.label(RichText::new(title).strong());
                        title.on_hover_text(t.new_alerts_tip);
                        news_boxes(ui, id, news, t);
                    });
                });
            }
            ui.vertical(|ui| {
                let label = ui.label(t.custom_alerts);
                let shown = a.custom.join(",");
                let custom = text_field(ui, &mut self.custom_alerts_edit, &shown, false, label.id);
                if let Some(text) = custom.inner {
                    a.custom = text
                        .split(|c: char| c == ',' || c.is_whitespace())
                        .filter(|x| !x.is_empty())
                        .map(str::to_ascii_uppercase)
                        .collect();
                }
                custom.response.on_hover_text(t.custom_alerts_tip);
                let label = ui.label(t.alerts_log);
                let mut log = self
                    .view
                    .alert_log
                    .iter()
                    .fold(String::new(), |mut all, l| {
                        all.push_str(l);
                        all.push('\n');
                        all
                    });
                let field = TextEdit::multiline(&mut log)
                    .font(FontId::monospace(13.0))
                    .desired_rows(5)
                    .desired_width(FIELD_WIDTH)
                    .interactive(false);
                egui::ScrollArea::vertical()
                    .id_salt("alerts-log")
                    .max_height(110.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| ui.add(field).labelled_by(label.id))
                    .inner
                    .on_hover_text(t.alerts_log_tip);
            });
        });
        if s != self.view.settings {
            self.outbox.push(EngineCommand::Settings(Box::new(s)));
        }
    }

    /// WSJT-Z's "Others" tab: its mode switching between Auto Call and Auto CQ, "Treat 73's as
    /// CQ", and the priority of Auto Call.
    fn tab_others(&mut self, ui: &mut egui::Ui, t: &Text) {
        let mut s = self.view.settings.clone();
        // A right-click makes it WSJT-Z's "Smart Mode Switching", or plain again.
        let title = if s.mode_switch.smart {
            t.smart_mode_switching
        } else {
            t.mode_switching
        };
        let check = ui.checkbox(&mut s.mode_switch.enabled, title);
        let check = check.on_hover_text(format!("{}\n\n{}", t.mode_switching_tip, t.smart_tip));
        if check.secondary_clicked() {
            s.mode_switch.smart = !s.mode_switch.smart;
        }
        ui.add_enabled_ui(s.mode_switch.enabled, |ui| {
            egui::Grid::new("mode-switching")
                .num_columns(2)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    let ms = &mut s.mode_switch;
                    let turns = [
                        (t.auto_call_turn, &mut ms.auto_call),
                        (t.auto_cq_turn, &mut ms.auto_cq),
                    ];
                    for ((name, turn), edit) in turns.into_iter().zip(&mut self.turn_edit) {
                        let label = ui.label(name);
                        if let Some(n) = drag_field(ui, label.id, edit, *turn, 0..=999, "") {
                            *turn = n;
                        }
                        ui.end_row();
                    }
                });
            let alternate = ui.checkbox(&mut s.mode_switch.alternate, t.alternate);
            alternate.on_hover_text(t.alternate_tip);
        });
        let treat_73 = ui.checkbox(&mut s.treat_73, t.treat_73);
        treat_73.on_hover_text(t.treat_73_tip);
        // WSJT-Z's "Min Signal".
        ui.horizontal(|ui| {
            let label = ui.label(t.min_signal).on_hover_text(t.min_signal_tip);
            let current = s.filtering.min_db;
            let range = MIN_SIGNAL_OFF..=30;
            if let Some(db) = drag_field(ui, label.id, &mut self.min_db_edit, current, range, t.db)
            {
                s.filtering.min_db = db;
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let label = ui.label(t.priority);
            let options = [
                (Priority::NewCountry, t.new_country_first),
                (Priority::LastDecoded, t.last_decoded),
                (Priority::Strongest, t.strongest),
                (Priority::Farthest, t.farthest),
            ];
            let current = options.iter().find(|(p, _)| *p == s.priority);
            let combo = egui::ComboBox::from_id_salt("priority")
                .selected_text(current.map_or("", |(_, n)| n))
                .width(170.0)
                .show_ui(ui, |ui| {
                    for (p, name) in options {
                        ui.selectable_value(&mut s.priority, p, name);
                    }
                });
            combo
                .response
                .labelled_by(label.id)
                .on_hover_text(t.priority_tip);
        });
        if s != self.view.settings {
            self.outbox.push(EngineCommand::Settings(Box::new(s)));
        }
    }

    // ------------------------------------------------------------------ the status bar

    /// WSJT-X's status bar: receiving or transmitting, the mode, the last message sent; then the
    /// rig and the fork's UaHam indicators, which are not there while what they show is off.
    fn status_bar(&self, ui: &mut egui::Ui, t: &Text) {
        let pal = palette(ui);
        let v = &self.view;
        ui.horizontal(|ui| {
            // WSJT-X's "Tx: TUNE" while tuning.
            let tune = v.tuning.as_ref().map(|x| ("TUNE", x.simulated));
            match v
                .transmitting
                .as_ref()
                .map(|x| (x.text.as_str(), x.simulated))
                .or(tune)
            {
                Some((said, simulated)) => {
                    let mut text = fill(t.tx_status, &[&said]);
                    if simulated {
                        text = format!("{text} {}", t.simulated);
                    }
                    indicator(ui, text, Some(pal.tx_on), pal.tx_on_text);
                }
                None if v.qso.as_ref().is_some_and(|q| q.watchdog_tripped) => {
                    indicator(ui, t.runaway, Some(ALARM), Color32::WHITE);
                }
                None => {
                    let (text, bg) = match v.listening {
                        Listening::SoundCard => (t.receiving, Some(pal.cq)),
                        Listening::Recordings => (t.playback, Some(pal.cq)),
                        Listening::Off => (t.monitor_off, None),
                    };
                    indicator(ui, text, bg, pal.text);
                }
            }
            let band = band_near(v).map(|b| format!("  {b}")).unwrap_or_default();
            indicator(
                ui,
                format!("{}{band}", v.settings.mode.name()),
                None,
                pal.text,
            );
            if let Some(last) = &self.last_tx {
                indicator(ui, fill(t.last_tx, &[last]), None, pal.text);
            }
            let (rig, colour) = rig_summary(v, t, pal);
            indicator(ui, rig, None, colour);
            if let Some(does) = filter_does(&v.settings.filter, t) {
                indicator(
                    ui,
                    fill(t.filter_status, &[&does, &v.hidden]),
                    None,
                    pal.text,
                );
            }
            if v.site.enabled {
                let mut text = if v.site.clients > 0 {
                    fill(t.site_connected, &[&v.site.sent])
                } else {
                    fill(t.site_waiting, &[&port_text(v.site.port)])
                };
                if v.site.unsent > 0 {
                    text += &fill(t.site_unsent, &[&v.site.unsent]);
                }
                let colour = if v.site.error.is_some() {
                    pal.error
                } else if v.site.unsent > 0 {
                    pal.warning
                } else {
                    pal.text
                };
                indicator(ui, text, None, colour);
            }
            if v.clock.sync {
                let (text, colour, tip) = clock_summary(&v.clock, t, pal);
                indicator(ui, text, None, colour).on_hover_text(tip);
            }
            // WSJT-X's "HWD:Nm" in the same place, in a Hound's last two minutes of calling the
            // Fox: yellow in the last one, red when it has taken the permission; "WD:1m" stands
            // over "HWD:2m" (`guiUpdate`).
            let hwd = v.qso.as_ref().and_then(|q| {
                let n = q.hound_minutes.filter(|&n| n <= 2)?;
                (n < 2 || q.watchdog_minutes != Some(1)).then_some(n)
            });
            if let Some(n) = hwd {
                let (bg, colour) = match n {
                    0 => (Some(ALARM), Color32::WHITE),
                    1 => (Some(DARK.warning), Color32::BLACK),
                    _ => (None, pal.text),
                };
                indicator(ui, fill(t.hound_watchdog_label, &[&n]), bg, colour);
            } else if let Some(q) = &v.qso
                && let Some(n) = q.watchdog_minutes
            {
                let (bg, colour) = if q.watchdog_tripped {
                    (Some(ALARM), Color32::WHITE)
                } else if n == 1 && q.tx_enabled {
                    (Some(DARK.warning), Color32::BLACK)
                } else {
                    (None, pal.text)
                };
                indicator(ui, fill(t.watchdog_label, &[&n]), bg, colour);
            }
            // WSJT-Z's "MS n/N" while its mode switching runs.
            if let Some((left, turn)) = v.qso.as_ref().and_then(|q| q.mode_switch) {
                indicator(
                    ui,
                    fill(t.mode_switch_label, &[&left, &turn]),
                    None,
                    pal.text,
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                period_bar(ui, v);
                let (text, colour) = self.said(t, pal);
                ui.add(egui::Label::new(RichText::new(text).color(colour)).truncate());
            });
        });
    }

    /// Warnings and errors first, then the hint to set the callsign, then anything else.
    fn said(&self, t: &Text, pal: &Palette) -> (String, Color32) {
        let call_missing = self.view.running && self.view.settings.my_call.trim().is_empty();
        let said = self.said.as_ref().map(|s| match s {
            Said::Notice(n) => {
                let colour = match n.level {
                    Level::Info => pal.dim,
                    Level::Warning => pal.warning,
                    Level::Error => pal.error,
                };
                (n.text.clone(), colour, n.level != Level::Info)
            }
            Said::Logged { call, simulated } => {
                let template = if *simulated {
                    t.logged_simulated
                } else {
                    t.logged
                };
                (fill(template, &[call]), pal.dim, false)
            }
            Said::PlaybackDone => (t.playback_done.to_string(), pal.dim, false),
            Said::Free(c) => {
                let who = match c.cause {
                    FreeCause::Auto => t.free_freq_auto,
                    FreeCause::Turn => t.auto_cq,
                    FreeCause::Keep => t.free_freq_follow,
                };
                let (from, (low, high)) = (c.from, c.range);
                match c.to {
                    None => (fill(t.free_none, &[&who, &low, &high]), pal.warning, true),
                    Some(to) => {
                        let template = match (to == from, c.by) {
                            (false, FreeBy::Waterfall) => t.free_moved_waterfall,
                            (true, FreeBy::Waterfall) => t.free_stays_waterfall,
                            (false, FreeBy::Decodes) => t.free_moved_decodes,
                            (true, FreeBy::Decodes) => t.free_stays_decodes,
                        };
                        (fill(template, &[&who, &from, &to]), pal.dim, false)
                    }
                }
            }
        });
        match said {
            Some((text, colour, true)) => (text, colour),
            _ if call_missing => (t.set_call.to_string(), pal.warning),
            Some((text, colour, _)) => (text, colour),
            None => (String::new(), pal.dim),
        }
    }

    // ------------------------------------------------------------------ the windows on top

    fn open_settings(&mut self) {
        self.outbox.push(EngineCommand::ListDevices);
        self.outbox.push(EngineCommand::ListRigs);
        let settings = self.view.settings.clone();
        let save_dir = settings.save.dir.as_ref().map(|d| d.display().to_string());
        self.draft = Some(Draft {
            find: String::new(),
            listed: None,
            save_dir: save_dir.unwrap_or_default(),
            permanent: settings.ignore.permanent.calls().join("\n"),
            names: settings.web.names.join(" "),
            servers: settings.clock.servers.join(" "),
            new_macro: String::new(),
            picked_macro: None,
            settings,
            password: String::new(),
            lang: self.lang(),
            testing: None,
        });
    }

    fn open_recordings(&mut self) {
        // What was opened last, here or on the page: the engine keeps it.
        let r = &self.view.settings.recordings;
        self.open = Some((r.path.display().to_string(), r.realtime));
    }

    /// WSJT-X's "Log QSO" (`on_logQSOButton_clicked`, `LogQSO::initLogQSO`): the window, filled
    /// with the QSO the engine offers first, "Tx power" and "Comments" as "Retain" kept them. The
    /// button leaves Tx alone, where WSJT-X's halts it with "Auto Seq" on
    /// (`cease_auto_Tx_after_QSO`): a QSO left before is logged while the next one goes on.
    fn open_log(&mut self) {
        let s = &self.view.settings;
        let now = now_ms(&self.view) as i64;
        let period = if s.mode == Mode::Ft4 { 7_500 } else { 15_000 };
        let kept = &s.log_window;
        let mut d = LogDraft {
            call: String::new(),
            // With no QSO to take it from, the start of the period now.
            start: time_text(now - now % period),
            end: time_text(now),
            mode: s.mode,
            freq: format!("{:.6}", (s.dial_hz + u64::from(s.tx_hz)) as f64 / 1e6),
            rst_sent: String::new(),
            rst_rcvd: String::new(),
            grid: String::new(),
            name: String::new(),
            tx_power: if kept.keep_tx_power {
                kept.tx_power.clone()
            } else {
                String::new()
            },
            keep_tx_power: kept.keep_tx_power,
            comment: if kept.keep_comment {
                kept.comment.clone()
            } else {
                String::new()
            },
            keep_comment: kept.keep_comment,
        };
        if let Some(p) = self.view.qso.as_ref().and_then(|q| q.log.first()) {
            d.take(p);
        }
        self.log = Some(d);
    }

    /// WSJT-X's settings dialog: its tabs, the fork's and WSJT-Z's, each with the groups WSJT-X
    /// has on it; the web page's, field for field.
    fn settings_window(&mut self, ctx: &egui::Context, t: &Text) {
        let pal = palette_of(ctx);
        let Some(mut d) = self.draft.take() else {
            return;
        };
        let devices = self.view.devices.clone().unwrap_or_default();
        let countries = self.view.countries.clone();
        let rigs = self.view.rigs.clone();
        let rig_status = self.view.rig.clone();
        let clock = self.view.clock.clone();
        let mut radio = Vec::new();
        let default_save = self.view.config_dir.join(SAVE_DIR).display().to_string();
        let mut done = None;
        let mut rescan = false;
        let mut test_alert = false;
        let mut browse = None;
        // The same size on every tab, so that nothing moves when another is shown: the buttons
        // stay where they were.
        let height = (ctx.content_rect().height() - SETTINGS_CHROME)
            .clamp(SETTINGS_MIN_HEIGHT, SETTINGS_HEIGHT);
        let modal = egui::Modal::new(egui::Id::unique("settings")).show(ctx, |ui| {
            ui.set_width(SETTINGS_WIDTH);
            // A window's title, and its cross, which closes it as "Cancel" does.
            let title = |ui: &mut egui::Ui| ui.heading(t.settings);
            let (_, closed) =
                egui::Sides::new().show(ui, title, |ui| close_button(ui, t.close).clicked());
            if closed {
                done = Some(false);
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                // Thirteen tabs in a row, as close as WSJT-X's: in Ukrainian too, in a window as
                // narrow as the main one may be.
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().button_padding.x = 2.0;
                for (tab, name) in [
                    (SettingsTab::General, t.general),
                    (SettingsTab::Radio, t.radio),
                    (SettingsTab::Audio, t.audio),
                    (SettingsTab::TxMacros, t.tx_macros),
                    (SettingsTab::Reporting, t.reporting),
                    (SettingsTab::Colors, t.colors),
                    (SettingsTab::Advanced, t.advanced),
                    (SettingsTab::Alerts, t.alerts_tab),
                    (SettingsTab::Filter, t.filter_tab),
                    (SettingsTab::Site, t.site_tab),
                    (SettingsTab::Language, t.language_tab),
                    (SettingsTab::Qrz, t.callbook_tab),
                    (SettingsTab::Wsjtz, t.automation_tab),
                ] {
                    let button = ui.selectable_value(&mut self.settings_tab, tab, name);
                    if tab == SettingsTab::TxMacros {
                        button.on_hover_text(t.tx_macros_tip);
                    }
                }
            });
            ui.separator();
            // A modal gives what is in it the room it had the frame before. The page takes the
            // height it is given and no other, or it would take all that room, the buttons
            // would go past it, and the window would grow by their row a frame.
            // Its bar's room kept on every tab, so that the window is as wide on all.
            let scroll = egui::ScrollArea::vertical()
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .auto_shrink(false)
                .max_height(height)
                .min_scrolled_height(height);
            scroll.show(ui, |ui| {
                ui.set_width(SETTINGS_WIDTH);
                let s = &mut d.settings;
                match self.settings_tab {
                    SettingsTab::General => general_tab(ui, s, t),
                    SettingsTab::Radio => {
                        radio_tab(ui, &mut d, rigs.as_ref(), &rig_status, &mut radio, t);
                    }
                    SettingsTab::Audio => {
                        if audio_tab(ui, s, &mut d.save_dir, &default_save, &devices, t) {
                            let dir = d.save_dir.trim();
                            let from = Some(dir).filter(|d| !d.is_empty()).map(PathBuf::from);
                            browse = Some((Purpose::SaveDir, from));
                        }
                    }
                    SettingsTab::TxMacros => {
                        macros_tab(ui, s, &mut d.new_macro, &mut d.picked_macro, t);
                    }
                    SettingsTab::Reporting => reporting_tab(ui, s, &mut d.names, t),
                    SettingsTab::Colors => rescan = colors_tab(ui, &mut s.highlighting, t),
                    SettingsTab::Advanced => advanced_tab(ui, s, &mut d.servers, &clock, t),
                    SettingsTab::Alerts => test_alert = alerts_tab(ui, &mut s.alerts, t),
                    SettingsTab::Filter => {
                        let shown = (&mut d.find, &mut d.listed);
                        filter_tab(ui, s, &countries, shown, height, t);
                    }
                    SettingsTab::Site => site_tab(ui, s, t),
                    SettingsTab::Language => loose(ui, |ui| {
                        form(ui, "language", |ui| {
                            let options = [Lang::En, Lang::Uk].map(|l| (l, l.name().to_string()));
                            choice_row(ui, t.language, &mut d.lang, &options);
                        });
                    }),
                    SettingsTab::Qrz => qrz_tab(ui, s, &mut d.password, t),
                    SettingsTab::Wsjtz => wsjtz_tab(ui, s, &mut d.permanent, t),
                }
            });
            ui.separator();
            // The folder on the left, and WSJT-X's buttons on the right in the order Windows
            // gives them, in one row under the page.
            let dir = fill(t.config_dir, &[&self.view.config_dir.display()]);
            let folder = |ui: &mut egui::Ui| ui.label(RichText::new(dir).color(pal.dim).small());
            let (_, pressed) = egui::Sides::new()
                .shrink_left()
                .truncate()
                .show(ui, folder, |ui| {
                    let cancel = ui.button(t.cancel).clicked();
                    let ok = ui.button(t.ok).clicked();
                    (ok || cancel).then_some(ok)
                });
            if pressed.is_some() {
                done = pressed;
            }
        });
        if rescan {
            self.outbox.push(EngineCommand::RescanLog);
        }
        if test_alert {
            self.outbox.push(EngineCommand::TestAlert);
        }
        if let Some((purpose, from)) = browse {
            self.start_browse(purpose, from);
        }
        self.outbox.append(&mut radio);
        // The settings saved end "Test CAT" in the engine; closed without, it ends here.
        let tested = d.testing.is_some();
        // Esc is "Cancel", as in WSJT-X's dialogs. A click beside the window does nothing, as
        // there: it would lose what was changed.
        let escaped = || {
            modal.is_top_modal
                && !modal.any_popup_open
                && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        };
        match done {
            Some(true) => self.save_settings(d),
            Some(false) => {}
            None if escaped() => {}
            None => {
                self.draft = Some(d);
                return;
            }
        }
        if tested && done != Some(true) {
            self.outbox.push(EngineCommand::TestCat(None));
        }
    }

    fn save_settings(&mut self, d: Draft) {
        let mut s = d.settings;
        for text in [
            &mut s.my_call,
            &mut s.my_grid,
            &mut s.qrz_user,
            &mut s.rig.host,
            &mut s.udp.server,
            &mut s.n1mm.server,
        ] {
            *text = text.trim().to_string();
        }
        let dir = d.save_dir.trim();
        s.save.dir = (!dir.is_empty()).then(|| PathBuf::from(dir));
        s.ignore.permanent = IgnoreList::new(d.permanent.split_whitespace());
        let list = |text: &str| {
            let names = text.split(|c: char| c.is_whitespace() || c == ',' || c == ';');
            names.filter(|n| !n.is_empty()).map(String::from).collect()
        };
        s.web.names = list(&d.names);
        s.clock.servers = list(&d.servers);
        // The language is the engine's, one for the window and the page.
        s.lang = Some(d.lang);
        self.outbox.push(EngineCommand::Settings(Box::new(s)));
        if !d.password.is_empty() {
            self.outbox.push(EngineCommand::QrzPassword(d.password));
        }
    }

    /// WSJT-X's "File → Open", for a folder of "Save all" files or one of them: typed in, or
    /// picked by "Select" in the folders the engine lists (the system's file dialog would need GTK
    /// on Linux and could not serve the page).
    fn open_window(&mut self, ctx: &egui::Context, t: &Text) {
        let pal = palette_of(ctx);
        let Some((mut path, mut realtime)) = self.open.take() else {
            return;
        };
        let mut done = None;
        let mut select = false;
        let modal = egui::Modal::new(egui::Id::unique("open")).show(ctx, |ui| {
            ui.heading(t.open_recordings.trim_end_matches('…'));
            ui.label(RichText::new(t.open_hint).color(pal.dim));
            ui.horizontal(|ui| {
                let label = ui.label(t.recordings);
                let edit = TextEdit::singleline(&mut path).desired_width(420.0);
                let field = ui.add(edit).labelled_by(label.id);
                if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    done = Some(true);
                }
                if ui.button(t.select).on_hover_text(t.select_tip).clicked() {
                    select = true;
                }
            });
            ui.checkbox(&mut realtime, t.realtime);
            ui.horizontal(|ui| {
                if ui.button(t.cancel).clicked() {
                    done = Some(false);
                }
                if ui.button(t.play).clicked() {
                    done = Some(true);
                }
            });
        });
        match done {
            Some(true) => {
                let path = path.trim();
                // The engine keeps what was opened, for the window and the page alike.
                if !path.is_empty() {
                    self.outbox.push(EngineCommand::Playback {
                        files: vec![PathBuf::from(path)],
                        realtime,
                    });
                }
            }
            Some(false) => {}
            None if modal.should_close() => {}
            None => {
                if select {
                    // The folder of a file typed in, or the folder itself.
                    let typed = PathBuf::from(path.trim());
                    let from = if typed.is_file() {
                        typed.parent().map(std::path::Path::to_path_buf)
                    } else {
                        Some(typed).filter(|p| !p.as_os_str().is_empty())
                    };
                    self.start_browse(Purpose::Recordings, from);
                }
                self.open = Some((path, realtime));
            }
        }
    }

    /// The folder dialog opened, and the engine asked for the folder.
    fn start_browse(&mut self, purpose: Purpose, from: Option<PathBuf>) {
        let wav = purpose == Purpose::Recordings;
        self.browse = Some(Browse {
            purpose,
            folder: None,
            typed: String::new(),
            picked: None,
        });
        self.outbox.push(EngineCommand::Browse { dir: from, wav });
    }

    /// The folder dialog of "Select", as WSJT-X's file dialog: the places, "Up" and the folder
    /// typed in on top, its folders (and for "Open" its `.wav` files) under them. A click picks
    /// one, a double-click goes into a folder or takes a file; "Select" takes what is picked, or
    /// the folder itself.
    fn browse_window(&mut self, ctx: &egui::Context, t: &Text) {
        let Some(mut b) = self.browse.take() else {
            return;
        };
        let wav = b.purpose == Purpose::Recordings;
        let mut go: Option<PathBuf> = None;
        let mut done: Option<Option<PathBuf>> = None;
        let modal = egui::Modal::new(egui::Id::unique("browse")).show(ctx, |ui| {
            ui.set_width(560.0);
            ui.heading(match b.purpose {
                Purpose::SaveDir => t.save_directory,
                Purpose::Recordings => t.open_recordings.trim_end_matches('…'),
            });
            let folder = b.folder.clone();
            ui.horizontal(|ui| {
                let places = folder.as_ref().map_or(&[][..], |f| &f.places[..]);
                ui.menu_button(t.places, |ui| {
                    for place in places {
                        if ui.button(place.display().to_string()).clicked() {
                            go = Some(place.clone());
                        }
                    }
                });
                let parent = folder.as_ref().and_then(|f| f.parent.clone());
                let up = ui.add_enabled(parent.is_some(), egui::Button::new(t.up));
                if up.on_hover_text(t.up_tip).clicked() {
                    go = parent;
                }
                let label = ui.label(t.look_in);
                let edit = TextEdit::singleline(&mut b.typed).desired_width(f32::INFINITY);
                let field = ui.add(edit).labelled_by(label.id);
                if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    go = Some(PathBuf::from(b.typed.trim()));
                }
            });
            let list = egui::ScrollArea::vertical()
                .max_height(320.0)
                .auto_shrink([false, false]);
            egui::Frame::new()
                .fill(ui.visuals().extreme_bg_color)
                .inner_margin(4.0)
                .show(ui, |ui| {
                    list.show(ui, |ui| {
                        let Some(f) = &folder else { return };
                        let entries = f.folders.iter().map(|n| (n, true));
                        for (name, is_folder) in entries.chain(f.wavs.iter().map(|n| (n, false))) {
                            // A folder ends in the separator, as a listing shows it.
                            let text = if is_folder {
                                format!("{name}{}", std::path::MAIN_SEPARATOR)
                            } else {
                                name.clone()
                            };
                            let picked = b.picked.as_ref() == Some(name);
                            let row = ui.selectable_label(picked, text);
                            if row.clicked() {
                                b.picked = Some(name.clone());
                            }
                            if row.double_clicked() {
                                if is_folder {
                                    go = Some(f.path.join(name));
                                } else {
                                    done = Some(Some(f.path.join(name)));
                                }
                            }
                        }
                    });
                });
            ui.horizontal(|ui| {
                if ui.button(t.cancel).clicked() {
                    done = Some(None);
                }
                let chosen = folder.as_ref().map(|f| match &b.picked {
                    // For "Save Directory" a picked folder; for "Open" a file or a folder.
                    Some(name) => f.path.join(name),
                    None => f.path.clone(),
                });
                let select = ui.add_enabled(chosen.is_some(), egui::Button::new(t.select));
                if select.clicked() {
                    done = Some(chosen);
                }
            });
        });
        if let Some(dir) = go {
            self.outbox.push(EngineCommand::Browse {
                dir: Some(dir),
                wav,
            });
        }
        match done {
            Some(Some(path)) => {
                let path = path.display().to_string();
                match b.purpose {
                    Purpose::SaveDir => {
                        if let Some(d) = &mut self.draft {
                            d.save_dir = path;
                        }
                    }
                    Purpose::Recordings => {
                        if let Some(open) = &mut self.open {
                            open.0 = path;
                        }
                    }
                }
            }
            Some(None) => {}
            None if modal.should_close() => {}
            None => self.browse = Some(b),
        }
    }
}

/// What the folder dialog is for.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Purpose {
    SaveDir,
    Recordings,
}

/// The folder dialog: the folder the engine last listed, the path in its field, the line picked.
struct Browse {
    purpose: Purpose,
    folder: Option<fts_engine::api::Folder>,
    typed: String,
    picked: Option<String>,
}

impl Station {
    /// WSJT-X's "Add to CALL3.TXT" question: the line there, "Yes" replaces it.
    fn call3_window(&mut self, ctx: &egui::Context, t: &Text) {
        let Some(line) = self.call3_has.take() else {
            return;
        };
        let mut done = None;
        let modal = egui::Modal::new(egui::Id::unique("call3")).show(ctx, |ui| {
            ui.heading(t.add_to_call3);
            ui.label(fill(t.call3_replace, &[&line]));
            ui.horizontal(|ui| {
                if ui.button(t.yes).clicked() {
                    done = Some(true);
                }
                if ui.button(t.no).clicked() {
                    done = Some(false);
                }
            });
        });
        if done == Some(true) {
            self.outbox
                .push(EngineCommand::AddToCall3 { replace: true });
        }
        if done.is_none() && !modal.should_close() {
            self.call3_has = Some(line);
        }
    }

    /// WSJT-X's "Confirm Delete" (`on_actionDelete_all_wav_files_in_SaveDir_triggered`): the
    /// folder named, "Yes" and "No".
    fn delete_window(&mut self, ctx: &egui::Context, t: &Text) {
        let pal = palette_of(ctx);
        if !self.confirm_delete {
            return;
        }
        let s = &self.view.settings.save;
        let dir = s
            .dir
            .clone()
            .unwrap_or_else(|| self.view.config_dir.join(SAVE_DIR));
        let mut done = None;
        let modal = egui::Modal::new(egui::Id::unique("confirm-delete")).show(ctx, |ui| {
            ui.heading(t.confirm_delete);
            ui.label(fill(t.delete_saved_ask, &[&dir.display()]));
            ui.label(RichText::new(t.delete_saved_note).color(pal.dim));
            ui.horizontal(|ui| {
                if ui.button(t.yes).clicked() {
                    done = Some(true);
                }
                if ui.button(t.no).clicked() {
                    done = Some(false);
                }
            });
        });
        if done == Some(true) {
            self.outbox.push(EngineCommand::DeleteSaved);
        }
        if done.is_some() || modal.should_close() {
            self.confirm_delete = false;
        }
    }

    /// WSJT-X's "About": the program and its version, who made it and their blog, the license,
    /// and that it comes with no warranty, as GPL-3.0's "Appropriate Legal Notices" ask.
    fn about_window(&mut self, ctx: &egui::Context, t: &Text) {
        if !self.about {
            return;
        }
        let pal = palette_of(ctx);
        let mut done = false;
        let modal = egui::Modal::new(egui::Id::unique("about")).show(ctx, |ui| {
            ui.set_min_width(340.0);
            ui.set_max_width(400.0);
            let title = |ui: &mut egui::Ui| ui.heading(t.about);
            let (_, closed) =
                egui::Sides::new().show(ui, title, |ui| close_button(ui, t.close).clicked());
            done |= closed;
            ui.label(RichText::new(format!("FT Station {}", fts_engine::VERSION)).strong());
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if let Some(picture) = &self.author {
                    ui.add(egui::Image::new(picture).fit_to_exact_size(vec2(96.0, 96.0)));
                }
                ui.vertical(|ui| {
                    ui.add_space(14.0);
                    ui.label(RichText::new(AUTHOR).size(20.0).strong());
                    ui.label(t.author_role);
                    ui.hyperlink_to("cyberdev.space", AUTHOR_HOME);
                });
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new(format!("© 2026 {AUTHOR} ·")).color(pal.dim));
                ui.hyperlink_to("GPL-3.0", LICENSE);
            });
            ui.add(egui::Label::new(RichText::new(t.disclaimer).color(pal.dim)).wrap());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                done |= ui.button(t.ok).clicked();
            });
        });
        if done || modal.should_close() {
            self.about = false;
        }
    }

    /// WSJT-X's "Log QSO" window: its fields in its order, the QSOs of the session to pick from,
    /// and a line on how far the exchange went; "OK" while the fields make a QSO.
    fn log_window(&mut self, ctx: &egui::Context, t: &Text) {
        let pal = palette_of(ctx);
        let Some(mut d) = self.log.take() else {
            return;
        };
        let offered = self
            .view
            .qso
            .as_ref()
            .map(|q| q.log.clone())
            .unwrap_or_default();
        let mut done = None;
        let modal = egui::Modal::new(egui::Id::unique("log-qso")).show(ctx, |ui| {
            // Wide enough from the first frame for the fields to be as wide as they ask.
            ui.set_min_width(460.0);
            let title = |ui: &mut egui::Ui| ui.heading(t.log_qso);
            let (_, closed) =
                egui::Sides::new().show(ui, title, |ui| close_button(ui, t.close).clicked());
            if closed {
                done = Some(false);
            }
            ui.label(t.log_confirm);
            ui.add_space(4.0);
            let mut enter = false;
            // A field the name before it names, as wide as asked: a grid's column is as wide as
            // its cells were the frame before, and would hold a field to it.
            let mut field = |ui: &mut egui::Ui, label: egui::Id, value: &mut String, width: f32| {
                let size = vec2(width, ui.spacing().interact_size.y);
                let response = ui
                    .add_sized(size, TextEdit::singleline(value))
                    .labelled_by(label);
                enter |= response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                response
            };
            egui::Grid::new("log-qso-fields")
                .num_columns(2)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    let label = ui.label(t.log_call).id;
                    ui.horizontal(|ui| {
                        field(ui, label, &mut d.call, 110.0);
                        if !offered.is_empty() {
                            egui::ComboBox::from_label(t.log_pick)
                                .selected_text("")
                                .width(24.0)
                                .show_ui(ui, |ui| {
                                    for p in &offered {
                                        if ui.selectable_label(false, offered_text(p)).clicked() {
                                            d.take(p);
                                        }
                                    }
                                });
                        }
                    });
                    ui.end_row();
                    for (name, value) in [(t.log_start, &mut d.start), (t.log_end, &mut d.end)] {
                        let label = ui.label(name).id;
                        field(ui, label, value, 150.0).on_hover_text(t.log_time_tip);
                        ui.end_row();
                    }
                    let label = ui.label(t.mode);
                    egui::ComboBox::from_id_salt("log-mode")
                        .selected_text(d.mode.name())
                        .show_ui(ui, |ui| {
                            for mode in [Mode::Ft8, Mode::Ft4] {
                                ui.selectable_value(&mut d.mode, mode, mode.name());
                            }
                        })
                        .response
                        .labelled_by(label.id);
                    ui.end_row();
                    let label = ui.label(t.band).id;
                    ui.horizontal(|ui| {
                        field(ui, label, &mut d.freq, 110.0).on_hover_text(t.log_freq_tip);
                        let band = dial_from_text(&d.freq).and_then(band_of).unwrap_or("");
                        ui.label(format!("{} {band}", t.mhz));
                    });
                    ui.end_row();
                    for (name, value, width) in [
                        (t.rpt_sent, &mut d.rst_sent, 50.0),
                        (t.rpt_rcvd, &mut d.rst_rcvd, 50.0),
                        (t.log_grid, &mut d.grid, 70.0),
                        (t.log_name, &mut d.name, 150.0),
                    ] {
                        let label = ui.label(name).id;
                        field(ui, label, value, width);
                        ui.end_row();
                    }
                    for (name, value, width, keep) in [
                        (t.tx_power, &mut d.tx_power, 70.0, &mut d.keep_tx_power),
                        (t.comments, &mut d.comment, 260.0, &mut d.keep_comment),
                    ] {
                        let label = ui.label(name).id;
                        ui.horizontal(|ui| {
                            field(ui, label, value, width);
                            ui.checkbox(keep, t.retain);
                        });
                        ui.end_row();
                    }
                });
            let entry = d.entry(t);
            let (said, colour) = match &entry {
                Err(wrong) => (wrong.clone(), pal.warning),
                Ok(e) => offered
                    .iter()
                    .find(|p| p.call.eq_ignore_ascii_case(&e.call))
                    .map_or((String::new(), pal.dim), |p| exchange_said(p, t, pal)),
            };
            ui.add_space(4.0);
            ui.label(RichText::new(said).color(colour));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button(t.cancel).clicked() {
                    done = Some(false);
                }
                if ui
                    .add_enabled(entry.is_ok(), egui::Button::new(t.ok))
                    .clicked()
                {
                    done = Some(true);
                }
            });
            // WSJT-X's "OK" is the button Enter presses.
            if enter && entry.is_ok() {
                done = Some(true);
            }
        });
        // Esc is "Cancel", as in WSJT-X's dialogs, and a click beside the window does nothing:
        // it would lose what was typed.
        let escaped = || {
            modal.is_top_modal
                && !modal.any_popup_open
                && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        };
        match done {
            Some(true) => {
                if let Ok(e) = d.entry(t) {
                    self.outbox.push(EngineCommand::LogQso(Box::new(e)));
                }
            }
            Some(false) => {}
            None if escaped() => {}
            None => self.log = Some(d),
        }
    }
}

impl eframe::App for Station {
    /// What no panel covers, as the waterfall's rows of controls: the panels' colour of the
    /// look, where eframe's own is all but black.
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }

    /// The engine goes with the window: transmitting stops and PTT is released.
    fn on_exit(&mut self) {
        self.engine.take();
    }
}

/// How far a quieter part of a coloured line goes from its text colour to its background.
const QUIETER: f32 = 0.3;

/// The web page's looks, dark and light: WSJT-X's "Use Dark Style" picks one ([`look`]).
fn style(ctx: &egui::Context) {
    for (theme, pal) in [(egui::Theme::Dark, &DARK), (egui::Theme::Light, &LIGHT)] {
        ctx.style_mut_of(theme, |s| {
            let v = &mut s.visuals;
            v.panel_fill = pal.panel;
            v.window_fill = pal.panel2;
            v.extreme_bg_color = pal.bg;
            v.faint_bg_color = pal.panel2;
            v.override_text_color = Some(pal.text);
            v.disabled_alpha = pal.disabled;
            v.hyperlink_color = pal.accent;
            v.warn_fg_color = pal.warning;
            v.error_fg_color = pal.error;
            v.window_stroke = Stroke::new(1.0, pal.line);
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.line);
            if theme == egui::Theme::Light {
                // A box not ticked and a slider's rail, which egui's own grey leaves on the
                // panels' all but unseen.
                v.widgets.inactive.bg_fill = Color32::from_rgb(0xd3, 0xda, 0xe3);
                v.widgets.inactive.bg_stroke =
                    Stroke::new(1.0, Color32::from_rgb(0x9a, 0xa6, 0xb5));
            }
            // Scroll bars in sight whenever there is more than is shown, as WSJT-X's and the
            // page's are: egui's own show only under the mouse.
            s.spacing.scroll = egui::style::ScrollStyle::thin();
        });
    }
}

/// The look the settings ask for, set when it is not the one drawn.
fn look(ctx: &egui::Context, dark: bool) {
    let theme = if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    if ctx.theme() != theme {
        ctx.set_theme(theme);
    }
}

// ---------------------------------------------------------------------- the lines of decodes

#[derive(Clone, Copy)]
enum Row<'a> {
    Decode(&'a DecodeEvent),
    Transmit(&'a Transmission),
    /// WSJT-X's "Blank line between decoding periods".
    Separator {
        period: i64,
        text: &'a str,
    },
}

impl Row<'_> {
    fn period(&self) -> i64 {
        match self {
            Row::Decode(d) => d.period,
            Row::Transmit(x) => x.period,
            Row::Separator { period, .. } => *period,
        }
    }
}

/// WSJT-X's mark of the mode in a line.
fn mode_mark(mode: Mode) -> char {
    if mode == Mode::Ft4 { '+' } else { '~' }
}

/// One of the two windows: its title, WSJT-X's heading and the lines, the newest at the bottom.
/// A double click on a decode answers it, and its menu ignores its sender. `numbered` for "Band
/// Activity": a decode's line has its number in its period first.
fn decode_window<'a>(
    ui: &mut egui::Ui,
    title: &str,
    (n, row): (usize, impl Fn(usize) -> Row<'a>),
    numbered: bool,
    flags: Option<egui::TextureId>,
    v: &View,
    t: &Text,
) -> Option<Pick> {
    let pal = palette(ui);
    ui.vertical_centered(|ui| ui.label(RichText::new(title).strong()));
    let font = FontId::monospace(13.0);
    ui.horizontal(|ui| {
        // Over the columns of the lines: their indent and the frame's edge.
        ui.add_space(INDENT + 1.0);
        let number = if numbered {
            format!("{:>3} ", t.number)
        } else {
            String::new()
        };
        let heading = format!("{number}{HEADING}{}", t.message);
        ui.label(RichText::new(heading).font(font.clone()).color(pal.dim));
    });
    let height = ui.ctx().fonts_mut(|f| f.row_height(&font)) + 3.0;
    // Within the frame's line.
    let digit = ui.ctx().fonts_mut(|f| f.glyph_width(&font, '0'));
    let room = ((ui.available_width() - INDENT - 2.0) / digit) as usize;
    let (least, most) = COUNTRY_CHARS.into_inner();
    let line_chars = LINE_CHARS + if numbered { NUMBER_CHARS } else { 0 };
    let look = Look {
        font,
        height,
        numbered,
        country: room.saturating_sub(line_chars).clamp(least, most),
        flags,
    };
    let mut called = None;
    egui::Frame::NONE
        .fill(pal.bg)
        .stroke(Stroke::new(1.0, pal.line))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical()
                .id_salt(title)
                .auto_shrink(false)
                .stick_to_bottom(true)
                .show_rows(ui, height, n, |ui, range| {
                    for i in range {
                        let starts = i > 0 && row(i - 1).period() != row(i).period();
                        if let Some(pick) = line(ui, row(i), starts, &look, v, t) {
                            called = Some(pick);
                        }
                    }
                });
        });
    called
}

/// The length of a period of the mode, seconds.
fn period_secs(mode: Mode) -> f32 {
    if mode == Mode::Ft4 { 7.5 } else { 15.0 }
}

/// What became of a station in the queue, as the queue says it.
fn standing_text(c: &fts_engine::api::Caller, t: &Text, period: f32) -> String {
    use fts_engine::api::Standing;
    let secs = (c.periods as f32 * period) as u64;
    match c.standing {
        Standing::Calling => format!("{} {}:{:02}", t.caller_calling, secs / 60, secs % 60),
        Standing::Working => format!("{} ×{}", t.caller_working, c.repeats),
        Standing::Postponed => t.caller_postponed.to_string(),
        Standing::Back if c.roger => t.caller_back_roger.to_string(),
        Standing::Back => t.caller_back.to_string(),
        Standing::Logged => t.caller_logged.to_string(),
        Standing::Gone if c.tried => t.caller_gone_tried.to_string(),
        Standing::Gone => t.caller_gone.to_string(),
    }
}

/// The mark a line from a station in the queue carries after its message: what became of the
/// station there.
fn standing_mark(c: &fts_engine::api::Caller) -> &'static str {
    use fts_engine::api::Standing;
    match c.standing {
        Standing::Working => "▶",
        Standing::Calling => "•",
        Standing::Postponed => "⏸",
        Standing::Back => "↩",
        Standing::Logged => "✔",
        Standing::Gone => "↗",
    }
}

/// What the lines of a decode window are drawn with.
struct Look {
    font: FontId,
    height: f32,
    /// A decode's line has its number in its period first: "Band Activity".
    numbered: bool,
    /// The characters of the country's column.
    country: usize,
    /// The picture of the flags, once it is a texture.
    flags: Option<egui::TextureId>,
}

/// A line as WSJT-X prints it, in the colours of WSJT-X's "Colors" tab that the engine gave it,
/// or those a program on UDP asked for; then the country's flag and name with JTDX's mark of a
/// new country, its mark of a new square, and the distance, in columns of their own. A decode's
/// menu has WSJT-Z's "Ignore station".
fn line(
    ui: &mut egui::Ui,
    row: Row<'_>,
    starts: bool,
    look: &Look,
    v: &View,
    t: &Text,
) -> Option<Pick> {
    let pal = palette(ui);
    let Look {
        font,
        height,
        numbered,
        country: country_chars,
        flags,
    } = look;
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), *height), Sense::click());
    let faded = matches!(row, Row::Decode(d) if d.marks.cq_elsewhere);
    let fade = |c: Color32| {
        if faded {
            c.gamma_multiply(pal.faded)
        } else {
            c
        }
    };
    let format = |c: Color32| TextFormat::simple(font.clone(), fade(c));
    let mut job = LayoutJob::default();
    let mut notes = Vec::new();
    let mut queue_note = None;
    let bg;
    let fg;
    let mut background_wave = false;
    let mut id = None;
    // Where the flag goes in the text, and where it is in the picture.
    let mut flag_at = None;
    match row {
        Row::Decode(d) => {
            id = Some(d.id);
            let mut colours = d.marks.colours;
            if let Some(h) = highlight(&v.highlights, &d.text, d.period) {
                colours.background = h.background.or(colours.background);
                colours.foreground = h.foreground.or(colours.foreground);
            }
            bg = colours.background.map(rgb);
            fg = ink(colours.foreground, bg, pal.text);
            // JTDX's marks: on a coloured line, in the line's colour.
            let dim = dim_on(fg, bg, pal);
            let lit = bg.is_some();
            background_wave = d.wave == Wave::Background;
            if *numbered {
                let number = d.number.map(|n| n.to_string()).unwrap_or_default();
                job.append(&format!("{number:>3} "), 0.0, format(dim));
            }
            let head = format!(
                "{} {:>3} {:>4.1} {:>4} {}  ",
                d.time,
                d.snr,
                d.dt,
                d.freq,
                mode_mark(d.mode)
            );
            job.append(&head, 0.0, format(fg));
            let message_at = job.text.chars().count();
            let message = if d.marks.worked { dim } else { fg };
            // The words the fork's "Highlight orange:" and "Highlight blue:" paint, white on
            // their colour.
            let text = format!("{:<22}", d.text);
            let mut rest = text.as_str();
            while !rest.is_empty() {
                let word = rest.split(' ').next().unwrap_or("");
                let paint = d.marks.wanted.iter().find(|(w, _)| w == word);
                let mut f = format(message);
                if let Some((_, colour)) = paint {
                    f = format(Color32::WHITE);
                    f.background = fade(rgb(colour.background()));
                }
                let end = (word.len() + 1).min(rest.len());
                job.append(word, 0.0, f);
                job.append(&rest[word.len()..end], 0.0, format(message));
                rest = &rest[end..];
            }
            // WSJT-X's `?` for a message that fits the signal poorly, and for one that most
            // likely nobody sent, while that doubt holds; as WSJT-X prints it before the number:
            // `? a1`.
            let guess = d.low_confidence || d.marks.held;
            match d.apriori {
                Some(a) if guess => job.append(&format!(" ? a{a}"), 0.0, format(dim)),
                Some(a) => job.append(&format!(" a{a}"), 0.0, format(dim)),
                None if guess => job.append(" ?", 0.0, format(dim)),
                None => {}
            }
            // WSJT-X's continent or zone in place of the country when one of them coloured it.
            let country = d.marks.note.as_ref().or(d.marks.country.as_ref());
            let km = d.marks.km.map(|km| format!(" {:>5} km", km.round()));
            let square = d.marks.new_square;
            // A station in the queue: what became of it there, in the gap after the message's
            // column, whichever line of its it is.
            let queued = d.caller.as_deref().and_then(|call| {
                let q = v.qso.as_ref()?;
                q.callers.iter().find(|c| c.call == call)
            });
            if let Some(c) = queued {
                let period = period_secs(v.settings.mode);
                queue_note = Some(format!("{}: {}", t.callers, standing_text(c, t, period)));
            }
            let flag = d.marks.flag.is_some();
            if country.is_some() || flag || square || km.is_some() || queued.is_some() {
                let used = job.text.chars().count() - message_at;
                let gap = MESSAGE_CHARS.saturating_sub(used) + 2;
                match queued {
                    Some(c) => {
                        job.append(&" ".repeat(gap - 2), 0.0, format(dim));
                        job.append(standing_mark(c), 0.0, format(fg));
                        job.append(" ", 0.0, format(dim));
                    }
                    None => job.append(&" ".repeat(gap), 0.0, format(dim)),
                }
                let cell = d.marks.flag.as_deref().and_then(flags::cell);
                flag_at = cell.map(|cell| (job.text.chars().count(), cell));
                job.append(&" ".repeat(FLAG_CHARS), 0.0, format(dim));
                let mut name = country.map_or("", String::as_str).to_string();
                if name.chars().count() > *country_chars {
                    // The whole of it where the pointer is on the line.
                    notes.push(country.map_or("", String::as_str));
                    name = name.chars().take(country_chars - 1).collect::<String>() + "…";
                }
                let new = d.marks.new_entity;
                let mut f = format(match (new, lit) {
                    (true, false) => pal.new_entity,
                    (true, true) => fg,
                    (false, _) => dim,
                });
                if new && !lit {
                    f.background = fade(pal.new_entity.gamma_multiply(0.18));
                }
                job.append(&name, 0.0, f);
                if square || km.is_some() {
                    let pad = country_chars - name.chars().count();
                    let mark = if square { " ■" } else { "  " };
                    job.append(&" ".repeat(pad), 0.0, format(dim));
                    job.append(mark, 0.0, format(if lit { fg } else { pal.new_square }));
                }
                if let Some(km) = &km {
                    job.append(km, 0.0, format(dim));
                }
            }
            for (on, note) in [
                (d.marks.new_entity, t.new_entity),
                (d.marks.new_square, t.new_square),
                (d.marks.worked, t.worked_before),
                (d.marks.cq_elsewhere, t.cq_elsewhere),
                (background_wave, t.background_wave),
                (d.low_confidence, t.low_confidence),
            ] {
                if on {
                    notes.push(note);
                }
            }
            if let Some(doubt) = d.marks.doubt.filter(|_| d.marks.held) {
                notes.push(match doubt {
                    Doubt::Square => t.doubt_square,
                    Doubt::NoCountry => t.doubt_no_country,
                    Doubt::HashSquare => t.doubt_hash_square,
                    Doubt::Rover => t.doubt_rover,
                    Doubt::FreeText => t.doubt_free_text,
                    Doubt::Telemetry => t.doubt_telemetry,
                    Doubt::Contest => t.doubt_contest,
                    Doubt::HashFox => t.doubt_hash_fox,
                });
            }
        }
        Row::Transmit(x) => {
            bg = x.colours.background.map(rgb);
            fg = ink(x.colours.foreground, bg, pal.text);
            let mark = mode_mark(v.settings.mode);
            let head = format!("{} {:>3} {:>4} {:>4} {mark}  ", x.time, "Tx", "", x.freq);
            job.append(&head, 0.0, format(fg));
            job.append(&x.text, 0.0, format(fg));
            if x.simulated {
                job.append(
                    &format!("  {}", t.simulated),
                    0.0,
                    format(dim_on(fg, bg, pal)),
                );
            }
        }
        // As WSJT-X's dark style draws it, grey right across the window (`insertText`).
        Row::Separator { text, .. } => {
            bg = Some(pal.separator);
            fg = Color32::BLACK;
            job.append(text, 0.0, format(fg));
        }
    }
    let label = job.text.clone();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ListItem, true, &label));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, fade(bg.unwrap_or(Color32::TRANSPARENT)));
        if starts && !matches!(row, Row::Separator { .. }) {
            painter.hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, pal.line));
        }
        if background_wave {
            let edge = Rect::from_min_size(rect.min, vec2(3.0, rect.height()));
            painter.rect_filled(edge, 0.0, BACKGROUND_WAVE);
        }
        if response.hovered() {
            painter.rect_stroke(rect, 0.0, Stroke::new(1.0, pal.line), StrokeKind::Inside);
        }
        let galley = painter.layout_job(job);
        let at = pos2(
            rect.left() + INDENT,
            rect.center().y - galley.size().y / 2.0,
        );
        // The flag in the middle of its place, over the spaces kept for it.
        if let (Some((index, (column, row))), Some(flags)) = (flag_at, flags) {
            let x = |index| at.x + galley.pos_from_cursor(CCursor::new(index)).min.x;
            let middle = (x(index) + x(index + FLAG_CHARS)) / 2.0;
            let place = Rect::from_center_size(pos2(middle, rect.center().y), FLAG_SIZE);
            painter.image(*flags, place, flag_uv((column, row)), fade(Color32::WHITE));
        }
        painter.galley(at, galley, fade(fg));
    }
    let mut notes: Vec<&str> = notes;
    if let Some(note) = &queue_note {
        notes.insert(0, note);
    }
    let response = if notes.is_empty() {
        response
    } else {
        response.on_hover_text(notes.join("; "))
    };
    let mut pick = id.filter(|_| response.double_clicked()).map(Pick::Call);
    if let Some(id) = id {
        response.context_menu(|ui| {
            let item = ui.button(t.ignore_station);
            if item.on_hover_text(t.ignore_station_tip).clicked() {
                pick = Some(Pick::Ignore(id));
                ui.close();
            }
        });
    }
    pick
}

/// The picture of the flags as a texture: it is part of the program, and `fts_core`'s tests
/// read it, so a fault in it is a fault of the build.
#[expect(
    clippy::expect_used,
    reason = "the picture is part of the program and fts_core's tests read it: a fault in it is a fault of the build"
)]
fn flags_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(flags::PICTURE));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().expect("the picture of the flags");
    let mut pixels = vec![0; reader.output_buffer_size().expect("its size")];
    let frame = reader.next_frame(&mut pixels).expect("its pixels");
    let size = [frame.width as usize, frame.height as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, &pixels[..frame.buffer_size()]);
    ctx.load_texture("flags", image, egui::TextureOptions::LINEAR)
}

/// The picture of the author's blog as a texture, for "About": none if it cannot be read.
fn author_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(AUTHOR_PICTURE))
        .read_info()
        .ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut pixels).ok()?;
    if (frame.color_type, frame.bit_depth) != (png::ColorType::Rgba, png::BitDepth::Eight) {
        return None;
    }
    let size = [frame.width as usize, frame.height as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, pixels.get(..frame.buffer_size())?);
    Some(ctx.load_texture("author", image, egui::TextureOptions::LINEAR))
}

fn rgb([r, g, b]: Rgb) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// The colour of the text of a line WSJT-X's "Colors" tab colours: its own, else one that reads
/// on the line's background, as WSJT-X's black reads on its pale colours and the dark look's
/// text on a dark one; on no background the window's own, `text`.
fn ink(foreground: Option<Rgb>, background: Option<Color32>, text: Color32) -> Color32 {
    match (foreground, background) {
        (Some(c), _) => rgb(c),
        (None, Some(bg)) if bg.intensity() > 0.5 => Color32::BLACK,
        (None, Some(_)) => DARK.text,
        (None, None) => text,
    }
}

/// What is said less loudly on a line: between its text and its background.
fn dim_on(fg: Color32, bg: Option<Color32>, pal: &Palette) -> Color32 {
    bg.map_or(pal.dim, |bg| fg.lerp_to_gamma(bg, QUIETER))
}

/// The colours a program on UDP asked for a callsign in `text`.
/// The colours a program on UDP asked for a callsign of `text`, a decode of `period`: the last
/// asked of those for every period and for that one.
fn highlight<'a>(list: &'a [Highlight], text: &str, period: i64) -> Option<&'a Highlight> {
    if list.is_empty() {
        return None;
    }
    let words: Vec<&str> = text
        .split_whitespace()
        .map(|w| w.trim_matches(|c| c == '<' || c == '>'))
        .collect();
    list.iter().rev().find(|h| {
        h.period.is_none_or(|p| p == period)
            && words.iter().any(|w| w.eq_ignore_ascii_case(&h.call))
    })
}

// ---------------------------------------------------------------------- small pieces

/// A button lit while what it starts is on, as WSJT-X lights "Monitor" and "Enable Tx".
fn lit<'a>(
    text: impl Into<egui::WidgetText>,
    on: bool,
    fill: Color32,
    edge: Color32,
) -> egui::Button<'a> {
    let button = egui::Button::new(text).selected(on);
    if on {
        button.fill(fill).stroke(Stroke::new(1.0, edge))
    } else {
        button
    }
}

/// Room between two columns; where the line between them goes.
fn gap(ui: &mut egui::Ui) -> f32 {
    ui.add_space(8.0);
    let x = ui.cursor().left();
    ui.add_space(8.0);
    x
}

/// A box the operator types into, as WSJT-X's: it shows `current` until it is focused, and what
/// is typed is set by Enter, a click elsewhere or a screen reader setting it; Esc leaves it as it
/// was.
fn entry(
    ui: &mut egui::Ui,
    edit: &mut Option<String>,
    current: &str,
    width: f32,
) -> (egui::Response, Option<String>) {
    let mut text = edit.clone().unwrap_or_else(|| current.to_string());
    // At least as wide as asked: a column of a grid offers what its other cells take.
    let field = ui.add(
        TextEdit::singleline(&mut text)
            .font(FontId::monospace(14.0))
            .desired_width(width)
            .min_size(vec2(width, 0.0)),
    );
    if field.has_focus() {
        *edit = Some(text);
        return (field, None);
    }
    let set = edit.take().is_some() || field.changed();
    let escaped = ui.input(|i| i.key_pressed(Key::Escape));
    let typed = (set && !escaped && text.trim() != current).then_some(text);
    (field, typed)
}

/// A label in the status bar.
fn indicator(
    ui: &mut egui::Ui,
    text: impl Into<String>,
    bg: Option<Color32>,
    colour: Color32,
) -> egui::Response {
    let pal = palette(ui);
    egui::Frame::NONE
        .fill(bg.unwrap_or(Color32::TRANSPARENT))
        .stroke(Stroke::new(1.0, pal.line))
        .corner_radius(egui::CornerRadius::same(3))
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| ui.label(RichText::new(text.into()).color(colour)))
        .inner
}

/// WSJT-Z's six boxes of "New" or "New on band", in its two columns.
fn news_boxes(ui: &mut egui::Ui, id: &str, news: &mut News, t: &Text) {
    let [call, dxcc, continent, grid, cq_zone, itu_zone] = t.news;
    egui::Grid::new(id).num_columns(2).show(ui, |ui| {
        ui.checkbox(&mut news.call, call);
        ui.checkbox(&mut news.grid, grid);
        ui.end_row();
        ui.checkbox(&mut news.dxcc, dxcc);
        ui.checkbox(&mut news.cq_zone, cq_zone);
        ui.end_row();
        ui.checkbox(&mut news.continent, continent);
        ui.checkbox(&mut news.itu_zone, itu_zone);
        ui.end_row();
    });
}

/// One of `options` to pick, as a drop-down list.
fn choice<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    id: &str,
    value: &mut T,
    options: &[(T, &str)],
) -> egui::Response {
    let current = options.iter().find(|(v, _)| v == value);
    egui::ComboBox::from_id_salt(id)
        .selected_text(current.map_or("", |(_, n)| *n))
        .show_ui(ui, |ui| {
            for (v, name) in options {
                ui.selectable_value(value, *v, *name);
            }
        })
        .response
}

/// Text sent once written, as the boxes of tab "1": when the field is left. Esc leaves it as it
/// was.
fn text_field(
    ui: &mut egui::Ui,
    edit: &mut Option<String>,
    shown: &str,
    multiline: bool,
    label: egui::Id,
) -> egui::InnerResponse<Option<String>> {
    let mut text = edit.clone().unwrap_or_else(|| shown.to_string());
    let field = if multiline {
        TextEdit::multiline(&mut text)
            .font(FontId::monospace(14.0))
            .desired_rows(4)
    } else {
        TextEdit::singleline(&mut text)
    };
    let response = ui.add(field.desired_width(FIELD_WIDTH)).labelled_by(label);
    let mut set = None;
    if response.has_focus() {
        *edit = Some(text);
    } else if edit.take().is_some() || response.changed() {
        let escaped = ui.input(|i| i.key_pressed(Key::Escape));
        if !escaped && text != shown {
            set = Some(text);
        }
    }
    egui::InnerResponse::new(set, response)
}

/// A number, as a frequency in the passband or the report, sent once set: at the end of a drag,
/// or of typing.
fn drag_field<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    label: egui::Id,
    edit: &mut Option<N>,
    current: N,
    range: std::ops::RangeInclusive<N>,
    unit: &str,
) -> Option<N> {
    let mut value = edit.unwrap_or(current);
    let drag = egui::DragValue::new(&mut value).range(range);
    let drag = if unit.is_empty() {
        drag
    } else {
        drag.suffix(format!(" {unit}"))
    };
    let field = ui
        .add_sized([SPIN_WIDTH, ui.spacing().interact_size.y], drag)
        .labelled_by(label);
    if field.dragged() || field.has_focus() {
        *edit = Some(value);
        return None;
    }
    let set = edit.take().is_some() || field.changed();
    (set && value != current).then_some(value)
}

/// WSJT-X's "Pwr": the transmit level, dB below full scale, sent once set: at the end of a drag,
/// or at a key. A drag sends nothing on its way, so the settings are not written at every step.
/// As tall as the panel lets it (`height`), filled from below up to the level, with a scale in
/// dB beside it and the level under it: WSJT-X's has neither, and only its tip tells the level.
fn pwr_slider(
    ui: &mut egui::Ui,
    edit: &mut Option<f32>,
    current: f32,
    height: f32,
    t: &Text,
) -> Option<f32> {
    let pal = palette(ui);
    const SCALE: f32 = 20.0;
    let column = egui::Layout::top_down(egui::Align::Center);
    ui.allocate_ui_with_layout(vec2(PWR_WIDTH, 0.0), column, |ui| {
        let label = ui.label(t.pwr);
        let mut db = edit.unwrap_or(current);
        let tip = fill(t.pwr_tip, &[&format!("{db:.1}")]);
        let gap = ui.spacing().item_spacing.y;
        let length = (height - ui.min_rect().height() - 2.0 * gap - 13.0).max(120.0);
        let set = ui
            .horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().slider_width = length;
                let (scale, _) = ui.allocate_exact_size(vec2(SCALE, length), Sense::hover());
                let slider = egui::Slider::new(&mut db, -60.0..=0.0)
                    .vertical()
                    .step_by(0.1)
                    .show_value(false)
                    .trailing_fill(true);
                let r = ui.add(slider).labelled_by(label.id).on_hover_text(tip);
                // Where egui's handle stands for a level: the rail less the handle's radius at
                // either end (`slider_core::position_range`).
                let inset = r.rect.width() / 2.5;
                let (bottom, top) = (r.rect.bottom() - inset, r.rect.top() + inset);
                let painter = ui.painter();
                for level in (0..=60).step_by(5) {
                    let y = bottom + (top - bottom) * (60 - level) as f32 / 60.0;
                    let major = level % 10 == 0;
                    let long = if major { 5.0 } else { 3.0 };
                    let tick = Stroke::new(1.0, pal.dim);
                    painter.hline(scale.right() - long..=scale.right(), y, tick);
                    if major {
                        let text = if level == 0 {
                            "0".to_owned()
                        } else {
                            format!("-{level}")
                        };
                        let font = FontId::proportional(9.0);
                        let at = pos2(scale.right() - 6.0, y);
                        painter.text(at, egui::Align2::RIGHT_CENTER, text, font, pal.dim);
                    }
                }
                if r.dragged() {
                    *edit = Some(db);
                    return None;
                }
                let set = edit.take().is_some() || r.changed();
                Some(set)
            })
            .inner;
        let shown = edit.unwrap_or(db);
        ui.label(RichText::new(format!("{shown:.1} {}", t.db)).size(10.0));
        set.and_then(|set| (set && db != current).then_some(db))
    })
    .inner
}

/// The input level as JTDX's meter shows it (`meterwidget.cpp`, `signalmeter.cpp`): the highest
/// sample of a reading in dB of the 16-bit samples (`lib/symspec.f90`), that is its dBFS + 90.3, on
/// a scale of 0 to "90+". Here a column of segments, 2 dB each (3 where it is short), as tall as
/// the panel lets it (`height`), with a tick every 5 dB and a number every 10. A segment is lit in
/// its zone's colour: amber under 30 dB, too quiet for JTDX; green to 80; yellow to 89, close to
/// full scale; red over, where JTDX shows light red. The highest of the last ten readings, which
/// JTDX takes one a half symbol (`m_FFTSize = m_nsps / 2`), so 0.8 s of FT8, stays lit in white.
/// The reading beside it in its zone's colour, clipping in red under it.
fn level_meter(ui: &mut egui::Ui, level: Option<&AudioLevel>, height: f32, t: &Text) {
    let pal = palette(ui);
    /// 20·log10(32768): a full-scale sample in WSJT-X's dB.
    const FULL_SCALE_DB: f32 = 90.3;
    const TOP_DB: f32 = 90.0;
    ui.horizontal_top(|ui| {
        let (area, _) = ui.allocate_exact_size(vec2(44.0, height), Sense::hover());
        let bar = Rect::from_min_max(
            pos2(area.left() + 2.0, area.top() + 5.0),
            pos2(area.left() + 14.0, area.bottom() - 5.0),
        );
        let painter = ui.painter().clone();
        let y = |db: f32| bar.bottom() - bar.height() * (db / TOP_DB).clamp(0.0, 1.0);
        let x = bar.right() + 3.0;
        let tick = Stroke::new(1.0, pal.dim);
        painter.vline(x, bar.y_range(), tick);
        // A number every 10 dB, or every 20 where they would touch; "90+" at the top.
        let every = if bar.height() / 9.0 < 11.0 { 20 } else { 10 };
        for db in (0..=90).step_by(5) {
            let major = db % 10 == 0;
            let long = if major { 5.0 } else { 3.0 };
            painter.hline(x..=x + long, y(db as f32), tick);
            let numbered = db == 90 || (db % every == 0 && db + every <= 90);
            if numbered {
                let text = if db == 90 {
                    "90+".to_owned()
                } else {
                    db.to_string()
                };
                let font = FontId::proportional(10.0);
                let at = pos2(x + 7.0, y(db as f32));
                painter.text(at, egui::Align2::LEFT_CENTER, text, font, pal.dim);
            }
        }
        let reading = level.map(|l| l.peak_db + FULL_SCALE_DB);
        let now = ui.input(|i| i.time);
        let peak = reading.map(|db| {
            ui.data_mut(|d| {
                let seen = d.get_temp_mut_or_insert_with(
                    egui::Id::unique("fts-level-peak"),
                    std::collections::VecDeque::<(f64, f32)>::new,
                );
                seen.push_back((now, db));
                while seen.front().is_some_and(|&(at, _)| now - at > 0.8) {
                    seen.pop_front();
                }
                seen.iter().map(|&(_, v)| v).fold(f32::MIN, f32::max)
            })
        });
        let step = if bar.height() / (TOP_DB / 2.0) >= 3.0 {
            2.0
        } else {
            3.0
        };
        let segments = (TOP_DB / step) as usize;
        let pitch = bar.height() / segments as f32;
        let gap = if pitch >= 4.0 { 1.0 } else { 0.5 };
        let place = |db: f32| ((db / step).round().max(0.0) as usize).min(segments);
        let lit = reading.map_or(0, place);
        let held = peak.map(place).filter(|&p| p > lit).map(|p| p - 1);
        for i in 0..segments {
            let low = bar.bottom() - i as f32 * pitch;
            let segment =
                Rect::from_min_max(pos2(bar.left(), low - pitch + gap), pos2(bar.right(), low));
            let colour = if i < lit {
                level_colour((i as f32 + 0.5) * step)
            } else if held == Some(i) {
                pal.text
            } else {
                pal.unlit
            };
            painter.rect_filled(segment, 1.0, colour);
        }
        ui.vertical(|ui| {
            match reading {
                Some(db) => ui.label(
                    RichText::new(format!("{} {}", db.round(), t.db))
                        .monospace()
                        .size(14.0)
                        .color(pal.zone_text(level_colour(db))),
                ),
                None => ui.label(RichText::new("—").color(pal.dim)),
            };
            if let Some(l) = level.filter(|l| l.clipped > 0.0) {
                let text = fill(t.clipping, &[&format!("{:.2}", l.clipped * 100.0)]);
                ui.label(
                    RichText::new(text)
                        .color(pal.tx_on_text)
                        .background_color(pal.tx_on),
                );
            }
        });
    });
}

/// The zone of the input level `db` ([`level_meter`]): amber too quiet, green good, yellow close
/// to full scale, red at it.
fn level_colour(db: f32) -> Color32 {
    match db {
        db if db < 30.0 => Color32::from_rgb(0xff, 0xb4, 0x00),
        db if db < 80.0 => Color32::from_rgb(0x3f, 0xd4, 0x6b),
        db if db < 89.0 => Color32::from_rgb(0xff, 0xe0, 0x3d),
        _ => Color32::from_rgb(0xff, 0x4a, 0x3d),
    }
}

/// The transceiver's meters as its own panel shows them: a bar of segments each, its scale under
/// it and the reading beside it, lit while it transmits. Only the meters it reads, which the
/// engine lists; as wide as "DX Call" and "DX Grid" above them.
fn rig_meters(ui: &mut egui::Ui, meters: &[Meter], t: &Text) {
    let pal = palette(ui);
    egui::Frame::NONE
        .fill(pal.meter_bg)
        .stroke(Stroke::new(1.0, pal.line))
        .corner_radius(egui::CornerRadius::same(3))
        .inner_margin(egui::Margin::symmetric(6, 4))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for m in meters {
                meter_row(ui, m, t);
            }
        });
}

/// One meter of [`rig_meters`].
fn meter_row(ui: &mut egui::Ui, m: &Meter, t: &Text) {
    let pal = palette(ui);
    const SEGMENTS: usize = 20;
    const NAME: f32 = 30.0;
    const VALUE: f32 = 42.0;
    let (name, tip) = match m.kind {
        MeterKind::Power => (t.meter_power, t.meter_power_tip),
        MeterKind::Swr => (t.meter_swr, t.meter_swr_tip),
        MeterKind::Alc => (t.meter_alc, t.meter_alc_tip),
    };
    let reading = m.value.and_then(|v| meter_text(m.kind, v));
    let (rect, response) = ui.allocate_exact_size(vec2(198.0, 18.0), Sense::hover());
    let shown = reading.clone().unwrap_or_else(|| "—".into());
    let label = format!("{name} {shown}");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, &label));
    response.on_hover_text(tip);
    let painter = ui.painter();
    let bar = Rect::from_min_max(
        pos2(rect.left() + NAME, rect.top() + 1.0),
        pos2(rect.right() - VALUE, rect.top() + 8.0),
    );
    painter.text(
        pos2(rect.left(), bar.center().y),
        egui::Align2::LEFT_CENTER,
        name,
        FontId::proportional(11.0),
        pal.dim,
    );
    let lit = m.value.map_or(0, |v| {
        (meter_place(m.kind, v) * SEGMENTS as f32).round() as usize
    });
    let gap = 1.5;
    let width = (bar.width() - gap * (SEGMENTS - 1) as f32) / SEGMENTS as f32;
    for i in 0..SEGMENTS {
        let x = bar.left() + i as f32 * (width + gap);
        let segment = Rect::from_min_size(pos2(x, bar.top()), vec2(width, bar.height()));
        let middle = (i as f32 + 0.5) / SEGMENTS as f32;
        let colour = if i < lit {
            meter_colour(m.kind, middle)
        } else {
            pal.unlit
        };
        painter.rect_filled(segment, 1.0, colour);
    }
    for &(at, text) in meter_scale(m.kind) {
        let align = if at <= 0.0 {
            egui::Align2::LEFT_TOP
        } else if at >= 1.0 {
            egui::Align2::RIGHT_TOP
        } else {
            egui::Align2::CENTER_TOP
        };
        let x = bar.left() + at * bar.width();
        let font = FontId::proportional(8.0);
        painter.text(pos2(x, bar.bottom() + 1.0), align, text, font, pal.dim);
    }
    let colour = match (m.kind, m.value) {
        (MeterKind::Swr, Some(v)) if reading.is_some() => {
            pal.zone_text(meter_colour(m.kind, meter_place(m.kind, v)))
        }
        (_, Some(_)) => pal.text,
        _ => pal.dim,
    };
    painter.text(
        pos2(rect.right(), bar.center().y + 2.0),
        egui::Align2::RIGHT_CENTER,
        shown,
        FontId::monospace(12.0),
        colour,
    );
}

/// Where a reading stands on its meter, 0 to 1. SWR's is the reflection coefficient, as a
/// transceiver's scale has it: 1.5 a fifth of the way, 2 a third, 3 half, infinity the end.
fn meter_place(kind: MeterKind, value: f32) -> f32 {
    let value = if value.is_nan() { 0.0 } else { value };
    match kind {
        MeterKind::Swr => (1.0 - 2.0 / (value.max(1.0) + 1.0)).clamp(0.0, 1.0),
        MeterKind::Power | MeterKind::Alc => value.clamp(0.0, 1.0),
    }
}

/// A meter's scale: the places of its marks, and what they say.
fn meter_scale(kind: MeterKind) -> &'static [(f32, &'static str)] {
    match kind {
        MeterKind::Power => &[(0.0, "0"), (0.5, "50"), (1.0, "100%")],
        MeterKind::Swr => &[
            (0.0, "1"),
            (0.2, "1.5"),
            (1.0 / 3.0, "2"),
            (0.5, "3"),
            (1.0, "∞"),
        ],
        MeterKind::Alc => &[(0.0, "0"), (0.5, "0.5"), (1.0, "1")],
    }
}

/// The colour of a meter at a place on it: SWR's is green to 1.5, yellow to 2 and red over it,
/// as WSJT-X colours its SWR; ALC's red over half its scale.
fn meter_colour(kind: MeterKind, place: f32) -> Color32 {
    const AMBER: Color32 = Color32::from_rgb(0xff, 0xb4, 0x00);
    const GREEN: Color32 = Color32::from_rgb(0x3f, 0xd4, 0x6b);
    const YELLOW: Color32 = Color32::from_rgb(0xff, 0xe0, 0x3d);
    const RED: Color32 = Color32::from_rgb(0xff, 0x4a, 0x3d);
    match kind {
        MeterKind::Power => AMBER,
        MeterKind::Swr if place <= meter_place(kind, 1.5) => GREEN,
        MeterKind::Swr if place <= meter_place(kind, 2.0) => YELLOW,
        MeterKind::Swr => RED,
        MeterKind::Alc if place <= 0.5 => AMBER,
        MeterKind::Alc => RED,
    }
}

/// A reading as its meter says it; none for an SWR under 1, which is no reading, as WSJT-X
/// takes it.
fn meter_text(kind: MeterKind, value: f32) -> Option<String> {
    match kind {
        MeterKind::Power => Some(format!("{:.0}%", value * 100.0)),
        MeterKind::Swr if value.is_nan() || value < 1.0 => None,
        MeterKind::Swr if value >= 10.0 => Some(format!("{value:.0}")),
        MeterKind::Swr => Some(format!("{value:.2}")),
        MeterKind::Alc => Some(format!("{value:.2}")),
    }
}

/// How far into its period the clock is: red while transmitting.
fn period_bar(ui: &mut egui::Ui, v: &View) {
    let pal = palette(ui);
    let len = if v.settings.mode == Mode::Ft4 {
        7_500
    } else {
        15_000
    };
    let ms = now_ms(v) % len;
    let colour = if v.transmitting.is_some() {
        pal.tx
    } else {
        pal.accent
    };
    ui.add(
        egui::ProgressBar::new(ms as f32 / len as f32)
            .desired_width(110.0)
            .fill(colour)
            .text(format!("{}", ms / 1000)),
    );
}

/// The program's time, ms since 1970: the computer's clock, or the time servers' when the engine
/// keeps it by them (`Settings::clock`).
fn now_ms(v: &View) -> u64 {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64() * 1000.0);
    (ms + v.clock.offset_ms).max(0.0) as u64
}

/// A moment, seconds since 1970, as hh:mm UTC.
fn hhmm(s: i64) -> String {
    let s = s.rem_euclid(86_400);
    format!("{:02}:{:02}", s / 3600, s / 60 % 60)
}

/// A moment, seconds since 1970, as hh:mm:ss UTC.
fn hhmmss_of(s: i64) -> String {
    let s = s.rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// A moment as the "Log QSO" window writes it, UTC.
fn time_text(ms: i64) -> String {
    UtcTime::from_unix(ms.div_euclid(1000)).text()
}

/// A QSO of the session in the "Log QSO" window's list: the station, the reports, the start.
fn offered_text(p: &Partner) -> String {
    let report = |r: &Option<String>| r.clone().unwrap_or_else(|| "—".into());
    let mut text = format!(
        "{}  {} / {}",
        p.call,
        report(&p.rst_sent),
        report(&p.rst_rcvd)
    );
    if let Some(ms) = p.started_ms {
        let t = UtcTime::from_unix(ms.div_euclid(1000));
        text += &format!("  {:02}:{:02}:{:02}", t.hour, t.minute, t.second);
    }
    if p.logged {
        text += "  ✔";
    }
    text
}

/// How far the exchange with `p` went, as the "Log QSO" window says it: the first thing missing
/// for the program to log it by itself (rule 6), or that it is in the log already.
fn exchange_said(p: &Partner, t: &Text, pal: &Palette) -> (String, Color32) {
    let missing = if p.logged {
        let said = if p.site_waiting {
            t.log_logged_waiting
        } else {
            t.log_logged
        };
        return (fill(said, &[&p.call]), pal.warning);
    } else if p.rst_rcvd.is_none() {
        t.log_no_report
    } else if p.rst_sent.is_none() {
        t.log_not_sent
    } else if !p.acked {
        t.log_not_acked
    } else if !p.rogered {
        t.log_not_rogered
    } else {
        return (t.log_complete.into(), pal.dim);
    };
    (missing.into(), pal.warning)
}

/// Where a flag's cell is in the picture of the flags.
fn flag_uv((column, row): (u32, u32)) -> Rect {
    let (columns, rows) = (flags::COLUMNS as f32, flags::ROWS as f32);
    let cell = pos2(column as f32 / columns, row as f32 / rows);
    Rect::from_min_size(cell, vec2(1.0 / columns, 1.0 / rows))
}

/// A country's flag in a place of its own, as a line of "Band Activity" has it; with none, the
/// place empty.
fn flag_place(ui: &mut egui::Ui, flags: Option<egui::TextureId>, flag: Option<&str>) {
    let (place, _) = ui.allocate_exact_size(FLAG_SIZE, Sense::hover());
    if let (Some(flags), Some(cell)) = (flags, flag.and_then(flags::cell)) {
        ui.painter()
            .image(flags, place, flag_uv(cell), Color32::WHITE);
    }
}

/// The time, UTC, as WSJT-X's clock shows it.
fn utc_now(v: &View) -> String {
    let s = now_ms(v) / 1000;
    format!("{:02}:{:02}:{:02}", s / 3600 % 24, s / 60 % 60, s % 60)
}

/// The band of the dial frequency, when it is near a working frequency.
fn band_near(v: &View) -> Option<&str> {
    v.frequencies
        .iter()
        .find(|f| f.hz.abs_diff(v.settings.dial_hz) < 500_000)
        .map(|f| f.band.as_str())
}

/// The dial frequency typed: megahertz, or kilohertz from 1000 up, as WSJT-X's frequency box takes
/// them.
pub fn dial_from_text(text: &str) -> Option<u64> {
    let clean: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == ',' { '.' } else { c })
        .collect();
    let v: f64 = clean.parse().ok()?;
    if !v.is_finite() || v <= 0.0 {
        return None;
    }
    Some((if v >= 1000.0 { v * 1e3 } else { v * 1e6 }).round() as u64)
}

fn rig_summary(v: &View, t: &Text, pal: &Palette) -> (String, Color32) {
    // With no CAT, DTR or RTS may still key PTT through Hamlib: what went wrong with it.
    if v.settings.rig.kind == RigKind::None {
        return match &v.rig.error {
            Some(e) if v.settings.rig.keys_ptt() => {
                (format!("{}: {e}", t.rig_none_status), pal.error)
            }
            _ => (t.rig_none_status.to_string(), pal.text),
        };
    }
    if v.rig.connected {
        let mhz = format!("{:.6}", v.rig.dial_hz as f64 / 1e6);
        let mut text = fill(t.rig_connected, &[&mhz]);
        // WSJT-X's "S" by the dial while the transceiver transmits with split.
        if v.rig.split {
            text.push_str("  S");
        }
        if v.rig.ptt {
            text.push_str("  PTT");
        }
        // What the transceiver refused last.
        match &v.rig.error {
            Some(e) => (format!("{text}: {e}"), pal.error),
            None => (text, pal.text),
        }
    } else {
        let text = match &v.rig.error {
            Some(e) => format!("{}: {e}", t.rig_off),
            None => t.rig_off.to_string(),
        };
        (text, pal.error)
    }
}

/// What the country filter does now, for the status bar: "hunt 12, excluding 4, EU". Nothing
/// when it hides nothing.
fn filter_does(filter: &settings::Filter, t: &Text) -> Option<String> {
    let (hunting, excluding) = (filter.hunting().len(), filter.excluding().len());
    let continents: Vec<&str> = filter.continents.iter().map(|c| c.code()).collect();
    let parts = [
        (hunting > 0).then(|| fill(t.status_hunting, &[&hunting])),
        (excluding > 0).then(|| fill(t.status_excluding, &[&excluding])),
        (!continents.is_empty()).then(|| continents.join(" ")),
    ];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// The continents of the country filter, a button each: with one pressed only its stations are
/// shown. By name, or by the two letters with the name for a tooltip.
fn continent_buttons(ui: &mut egui::Ui, chosen: &mut Vec<Continent>, t: &Text, by_name: bool) {
    for (continent, name) in Continent::ALL.into_iter().zip(t.continents) {
        let on = chosen.contains(&continent);
        let button = if by_name {
            ui.add(egui::Button::new(name).selected(on))
        } else {
            let button = ui.add(egui::Button::new(continent.code()).selected(on));
            button.on_hover_text(name)
        };
        if button.clicked() {
            chosen.retain(|c| *c != continent);
            if !on {
                chosen.push(continent);
            }
        }
    }
}

fn site_summary(v: &View, t: &Text) -> String {
    let site = &v.site;
    let port = port_text(site.port);
    if !site.enabled {
        t.off.to_string()
    } else if let Some(e) = &site.error {
        fill(t.site_error, &[e])
    } else if site.clients > 0 {
        fill(t.connected_on_port, &[&port])
    } else {
        fill(t.waiting_on_port, &[&port])
    }
}

fn port_text(port: Option<u16>) -> String {
    port.map_or_else(|| "—".to_string(), |p| p.to_string())
}

// ---------------------------------------------------------------------- the settings window

/// A group box of WSJT-X's settings, across the page: its title, then `add`'s rows of a name
/// and a field.
fn section(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    group(ui, RichText::new(title).strong(), |ui| form(ui, title, add));
}

/// A group box whose title is `title`, or what `title` adds when it is a widget.
fn group(ui: &mut egui::Ui, title: impl Into<egui::WidgetText>, add: impl FnOnce(&mut egui::Ui)) {
    ui.group(|ui| {
        ui.set_width(ui.available_width());
        ui.label(title);
        add(ui);
    });
}

/// What stands on a tab outside a group, in line with what is in one.
fn loose(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    // `Frame::group`'s margin and its line.
    egui::Frame::new().inner_margin(7).show(ui, add);
}

/// Rows of a name and a field, the names in a column.
fn form(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([10.0, 4.0])
        .min_col_width(190.0)
        .show(ui, add);
}

fn text_row(ui: &mut egui::Ui, name: &str, value: &mut String) {
    let label = ui.label(name);
    let edit = TextEdit::singleline(value).desired_width(FIELD_WIDTH);
    ui.add(edit).labelled_by(label.id);
    ui.end_row();
}

fn number_row<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
) {
    let label = ui.label(name);
    ui.add_sized(
        [SPIN_WIDTH, ui.spacing().interact_size.y],
        egui::DragValue::new(value).range(range),
    )
    .labelled_by(label.id);
    ui.end_row();
}

/// A spin box of WSJT-X's for a watchdog, "Tx watchdog:" in minutes or "Tune watchdog:" in
/// seconds: `(name, suffix, max)`, and "Disabled" at 0.
fn watchdog_row(
    ui: &mut egui::Ui,
    value: &mut u32,
    (name, suffix, max): (&str, &str, u32),
    t: &Text,
) {
    let label = ui.label(name);
    let field = egui::DragValue::new(value)
        .range(0..=max)
        .custom_formatter(|n, _| watchdog_text(n, suffix, t))
        .custom_parser(|text| watchdog_value(text, suffix, t));
    ui.add_sized([SPIN_WIDTH, ui.spacing().interact_size.y], field)
        .labelled_by(label.id);
    ui.end_row();
}

/// A watchdog's number as WSJT-X's spin box shows it.
fn watchdog_text(n: f64, suffix: &str, t: &Text) -> String {
    if n == 0.0 {
        t.disabled.to_string()
    } else {
        format!("{n}{suffix}")
    }
}

/// What is typed into a watchdog's field: a number, with the suffix or without; "Disabled" or
/// nothing is 0.
fn watchdog_value(text: &str, suffix: &str, t: &Text) -> Option<f64> {
    let text = text.trim();
    let text = text.strip_suffix(suffix.trim()).unwrap_or(text).trim();
    if text.is_empty() || text.to_lowercase() == t.disabled.to_lowercase() {
        Some(0.0)
    } else {
        text.parse().ok()
    }
}

fn check_row(ui: &mut egui::Ui, value: &mut bool, name: &str) {
    ui.label("");
    ui.checkbox(value, name);
    ui.end_row();
}

fn choice_row<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut T,
    options: &[(T, String)],
) {
    let label = ui.label(name);
    let current = options
        .iter()
        .find(|(v, _)| v == value)
        .map(|(_, n)| n.clone())
        .unwrap_or_default();
    let combo = egui::ComboBox::from_id_salt(name)
        .selected_text(current)
        .width(FIELD_WIDTH)
        .show_ui(ui, |ui| {
            for (v, n) in options {
                ui.selectable_value(value, v.clone(), n.as_str());
            }
        });
    combo.response.labelled_by(label.id);
    ui.end_row();
}

fn device_options(
    list: &[Device],
    chosen: Option<&String>,
    t: &Text,
) -> Vec<(Option<String>, String)> {
    let mut out = vec![(None, t.system_default.to_string())];
    out.extend(list.iter().map(|d| {
        let name = if d.default {
            format!("{} *", d.name)
        } else {
            d.name.clone()
        };
        (Some(d.id.clone()), name)
    }));
    // A device gone since it was chosen stays in the list, so saving does not lose it.
    if let Some(c) = chosen
        && !list.iter().any(|d| &d.id == c)
    {
        out.push((Some(c.clone()), c.clone()));
    }
    out
}

/// WSJT-X's "General": "Station Details", and of "Behavior" what the program has.
fn general_tab(ui: &mut egui::Ui, s: &mut Settings, t: &Text) {
    section(ui, t.station_details, |ui| {
        text_row(ui, t.my_call, &mut s.my_call);
        text_row(ui, t.my_grid, &mut s.my_grid);
    });
    section(ui, t.display, |ui| {
        let d = &mut s.display;
        for (value, name, tip) in [
            (&mut d.blank_line, t.blank_line, t.blank_line_tip),
            (
                &mut d.blank_line_time,
                t.blank_line_time,
                t.blank_line_time_tip,
            ),
        ] {
            ui.label("");
            ui.checkbox(value, name).on_hover_text(tip);
            ui.end_row();
        }
        check_row(ui, &mut d.principal_prefix, t.principal_prefix);
    });
    section(ui, t.behavior, |ui| {
        check_row(ui, &mut s.rr73, t.rr73);
        ui.label("");
        ui.checkbox(&mut s.tx_qsy_allowed, t.tx_qsy_allowed)
            .on_hover_text(t.tx_qsy_allowed_tip);
        ui.end_row();
        ui.label("");
        ui.checkbox(&mut s.quick_call, t.quick_call)
            .on_hover_text(t.quick_call_tip);
        ui.end_row();
        let tx = (t.tx_watchdog, t.minutes, 99);
        watchdog_row(ui, &mut s.tx_watchdog, tx, t);
        let tune = (t.tune_watchdog, t.seconds, 300);
        watchdog_row(ui, &mut s.tune_watchdog, tune, t);
    });
}

/// WSJT-X's name for `rigctld` among Hamlib's transceivers.
const NET_RIGCTL: &str = "Hamlib NET rigctl";
/// WSJT-X's names of OmniRig's rigs.
const OMNIRIG: [(RigKind, &str); 2] = [
    (RigKind::OmniRig1, "OmniRig Rig 1"),
    (RigKind::OmniRig2, "OmniRig Rig 2"),
];

/// WSJT-X's "Radio" (`Configuration.ui`; `Configuration::impl::set_rig_invariants` for what
/// can be changed with which transceiver). "Rig:" lists Hamlib's transceivers, "Hamlib NET
/// rigctl" among them, which the program speaks to itself, and OmniRig's rigs on Windows.
fn radio_tab(
    ui: &mut egui::Ui,
    d: &mut Draft,
    rigs: Option<&Rigs>,
    status: &RigStatus,
    commands: &mut Vec<EngineCommand>,
    t: &Text,
) {
    let pal = palette(ui);
    let r = &mut d.settings.rig;
    let model = rigs
        .and_then(|l| l.models.iter().find(|m| m.model == r.model))
        .filter(|_| r.kind == RigKind::Hamlib);
    // What a model Hamlib was not asked about can do is not known: everything is offered.
    let (port, cat_ptt, mic_data) = match r.kind {
        RigKind::None => (CatPort::None, false, false),
        RigKind::Rigctld => (CatPort::Network, true, true),
        RigKind::Hamlib => model.map_or((CatPort::Serial, true, true), |m| {
            (m.port, m.cat_ptt, m.mic_data)
        }),
        // WSJT-X's: COM is no port to give, and OmniRig's own settings choose the input.
        RigKind::OmniRig1 | RigKind::OmniRig2 => (CatPort::None, true, false),
    };
    if !cat_ptt && r.ptt == PttMethod::Cat {
        r.ptt = PttMethod::Vox;
    }
    let ports = rigs.map(|l| l.serial_ports.as_slice()).unwrap_or_default();
    let serial = r.kind == RigKind::Hamlib && port == CatPort::Serial;
    let ptt_on_cat_port = |r: &settings::Rig| {
        let p = r.ptt_port.trim();
        serial && (p.is_empty() || p == r.serial_port.trim())
    };
    loose(ui, |ui| {
        form(ui, "rig", |ui| {
            rig_row(ui, r, rigs, t);
            let label = ui.label(t.poll_interval);
            // WSJT-X's whole seconds, and tenths below them: OmniRig polls every 0.1 s.
            let mut seconds = (r.poll_ms as f64 / 1000.0).clamp(0.1, 99.0);
            let field = egui::DragValue::new(&mut seconds)
                .range(0.1..=99.0)
                .speed(0.1)
                .fixed_decimals(1)
                .suffix(t.poll_suffix);
            let field = ui.add(field).labelled_by(label.id);
            if field.on_hover_text(t.poll_interval_tip).changed() {
                r.poll_ms = (seconds * 10.0).round() as u64 * 100;
            }
            ui.end_row();
        });
    });
    ui.add_enabled_ui(port != CatPort::None, |ui| {
        group(ui, RichText::new(t.cat_control).strong(), |ui| {
            form(ui, "cat", |ui| match (r.kind, port) {
                (RigKind::Rigctld, _) => {
                    text_row(ui, t.host, &mut r.host);
                    number_row(ui, t.port, &mut r.port, 1..=65535);
                }
                (_, CatPort::Network) => {
                    let tip = t.network_server_tip;
                    tip_row(ui, t.network_server, tip, &mut r.network_port);
                }
                (_, CatPort::Usb) => tip_row(ui, t.usb_device, t.usb_device_tip, &mut r.usb_port),
                _ => {
                    let names = (t.serial_port, t.serial_port_tip, "");
                    port_row(ui, names, &mut r.serial_port, (ports, true), t);
                }
            });
            ui.add_enabled_ui(serial, |ui| serial_parameters(ui, r, ptt_on_cat_port(r), t));
        });
    });
    // "Test CAT" turns green when the transceiver answers, red when it does not, until its
    // settings change.
    ui.horizontal(|ui| {
        let tested = d.testing.as_ref() == Some(&d.settings.rig);
        let r = &d.settings.rig;
        let fill = match (tested, status.connected, &status.error) {
            (true, true, _) => Some(pal.monitor_on),
            (true, false, Some(_)) => Some(pal.tx_on),
            _ => None,
        };
        let mut button = egui::Button::new(t.test_cat);
        if let Some(fill) = fill {
            button = button.fill(fill);
        }
        let test_cat = ui.add_enabled(r.kind != RigKind::None, button);
        if test_cat.on_hover_text(t.test_cat_tip).clicked() {
            d.testing = Some(r.clone());
            commands.push(EngineCommand::TestCat(Some(Box::new(r.clone()))));
        }
        // With no CAT, DTR and RTS are keyed at once; otherwise once CAT answers.
        let serial_ptt = matches!(r.ptt, PttMethod::Dtr | PttMethod::Rts);
        let can = match r.kind {
            RigKind::None => serial_ptt,
            _ => tested && status.connected && (serial_ptt || r.ptt == PttMethod::Cat),
        };
        let on = tested && status.ptt;
        let button = egui::Button::new(t.test_ptt).selected(on);
        if ui
            .add_enabled(can, button)
            .on_hover_text(t.test_ptt_tip)
            .clicked()
        {
            if !tested {
                d.testing = Some(r.clone());
                commands.push(EngineCommand::TestCat(Some(Box::new(r.clone()))));
            }
            commands.push(EngineCommand::TestPtt(!on));
        }
        // What WSJT-X's "Rig failure" says.
        if let (true, Some(e)) = (tested, &status.error) {
            ui.label(RichText::new(e).color(pal.error));
        }
    });
    let r = &mut d.settings.rig;
    group(ui, RichText::new(t.ptt_method).strong(), |ui| {
        ui.horizontal(|ui| {
            ui.radio_value(&mut r.ptt, PttMethod::Vox, "VOX")
                .on_hover_text(t.vox_tip);
            ui.radio_value(&mut r.ptt, PttMethod::Dtr, "DTR")
                .on_hover_text(t.dtr_tip);
            let cat = egui::RadioButton::new(r.ptt == PttMethod::Cat, "CAT");
            if ui
                .add_enabled(cat_ptt, cat)
                .on_hover_text(t.cat_tip)
                .clicked()
            {
                r.ptt = PttMethod::Cat;
            }
            // Not on the CAT port with its RTS taken by hardware handshake.
            let rts_free = !(ptt_on_cat_port(r) && r.serial.handshake == Handshake::Hardware);
            let rts = egui::RadioButton::new(r.ptt == PttMethod::Rts, "RTS");
            if ui
                .add_enabled(rts_free, rts)
                .on_hover_text(t.rts_tip)
                .clicked()
            {
                r.ptt = PttMethod::Rts;
            }
        });
        form(ui, "ptt-port", |ui| {
            let serial_ptt = matches!(r.ptt, PttMethod::Dtr | PttMethod::Rts);
            let hint = if r.kind == RigKind::Hamlib || r.kind.omnirig().is_some() {
                t.the_cat_port
            } else {
                ""
            };
            let names = (t.port, t.ptt_port_tip, hint);
            port_row(ui, names, &mut r.ptt_port, (ports, serial_ptt), t);
        });
    });
    let source = r.kind != RigKind::None && r.ptt == PttMethod::Cat && mic_data;
    ui.add_enabled_ui(source, |ui| {
        group(ui, RichText::new(t.audio_source).strong(), |ui| {
            ui.horizontal(|ui| {
                let sources = [
                    (AudioSource::Rear, "Rear/Data"),
                    (AudioSource::Front, "Front/Mic"),
                ];
                for (source, name) in sources {
                    ui.radio_value(&mut r.audio_source, source, name)
                        .on_hover_text(t.audio_source_tip);
                }
            });
        });
    });
    group(ui, RichText::new(t.mode).strong(), |ui| {
        ui.horizontal(|ui| {
            ui.radio_value(&mut r.mode, RigMode::None, t.rig_mode_none);
            ui.radio_value(&mut r.mode, RigMode::Usb, "USB");
            ui.radio_value(&mut r.mode, RigMode::Data, "Data/Pkt");
        });
    });
    let cat = r.kind != RigKind::None;
    ui.add_enabled_ui(cat, |ui| {
        group(ui, RichText::new(t.split_operation).strong(), |ui| {
            ui.horizontal(|ui| {
                let split = &mut r.split;
                let options = [
                    (Split::None, t.split_none, t.split_none_tip),
                    (Split::Rig, t.split_rig, t.split_rig_tip),
                    (Split::FakeIt, t.split_fake_it, t.split_fake_it_tip),
                ];
                for (value, text, tip) in options {
                    ui.radio_value(split, value, text).on_hover_text(tip);
                }
            });
        });
    });
    // WSJT-X's "Rig Data", which it has not for OmniRig's rigs: the meters read while
    // transmitting, and the SWR that halts it.
    let meters = matches!(r.kind, RigKind::Rigctld | RigKind::Hamlib);
    ui.add_enabled_ui(meters, |ui| {
        group(ui, RichText::new(t.rig_data).strong(), |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut r.meters, t.pwr_and_swr)
                    .on_hover_text(t.pwr_and_swr_tip);
                let halt = egui::Checkbox::new(&mut r.halt_swr, t.halt_swr);
                ui.add_enabled(r.meters, halt).on_hover_text(t.halt_swr_tip);
            });
        });
    });
    // Where the Hamlib library is, and what it says; where the engine offers it, "Update Hamlib"
    // too.
    section(ui, "Hamlib", |ui| {
        let label = ui.label(t.hamlib_library);
        let library = rigs.map(|l| l.library.as_str()).unwrap_or_default();
        let edit = TextEdit::singleline(&mut r.hamlib)
            .hint_text(library)
            .desired_width(2.0 * FIELD_WIDTH);
        let edit = ui.add(edit).labelled_by(label.id);
        edit.on_hover_text(t.hamlib_library_tip);
        ui.end_row();
        ui.label(t.in_use);
        match rigs {
            Some(Rigs {
                hamlib_error: Some(e),
                omnirig,
                ..
            }) => {
                let missing = if *omnirig {
                    t.hamlib_missing_omnirig
                } else {
                    t.hamlib_missing
                };
                ui.label(RichText::new(fill(missing, &[e])).color(pal.warning))
            }
            Some(l) => ui.label(RichText::new(&l.hamlib).color(pal.dim)),
            None => ui.label(""),
        };
        ui.end_row();
        if let Some(update) = rigs.and_then(|l| l.update.as_ref()) {
            hamlib_update(ui, update, commands, t);
        }
    });
}

/// "Update Hamlib" and "Revert Update", with "Backed up:" while an update is in use: one update
/// at a time, and none over another in use.
fn hamlib_update(ui: &mut egui::Ui, u: &HamlibUpdate, commands: &mut Vec<EngineCommand>, t: &Text) {
    let pal = palette(ui);
    ui.label("");
    ui.horizontal(|ui| {
        let update = egui::Button::new(t.update_hamlib);
        let update = ui.add_enabled(!u.downloading && u.backed_up.is_none(), update);
        let tip = fill(t.update_hamlib_tip, &[&u.version]);
        if update.on_hover_text(tip).clicked() {
            commands.push(EngineCommand::UpdateHamlib);
        }
        let revert = egui::Button::new(t.revert_update);
        let revert = ui.add_enabled(!u.downloading && u.backed_up.is_some(), revert);
        if revert.on_hover_text(t.revert_update_tip).clicked() {
            commands.push(EngineCommand::RevertHamlibUpdate);
        }
        if u.downloading {
            ui.label(RichText::new(t.downloading).color(pal.dim));
        }
    });
    ui.end_row();
    if let Some(replaced) = &u.backed_up {
        ui.label(t.backed_up);
        let replaced = if replaced.is_empty() {
            t.backed_up_none
        } else {
            replaced
        };
        ui.label(RichText::new(replaced).color(pal.dim));
        ui.end_row();
    }
    let said = match &u.error {
        Some(e) => Some(RichText::new(e).color(pal.error)),
        None => u
            .restart
            .then(|| RichText::new(t.after_restart).color(pal.warning)),
    };
    if let Some(said) = said {
        ui.label("");
        ui.label(said);
        ui.end_row();
    }
}

/// WSJT-X's "Rig:": "None", then Hamlib's transceivers by name, "Hamlib NET rigctl" among
/// them, and OmniRig's rigs where the engine has OmniRig. Without the library, the one chosen is
/// still named.
fn rig_row(ui: &mut egui::Ui, r: &mut settings::Rig, rigs: Option<&Rigs>, t: &Text) {
    let label = ui.label(t.rig);
    let current = match r.kind {
        RigKind::None => t.rig_none.to_string(),
        RigKind::Rigctld => NET_RIGCTL.to_string(),
        RigKind::Hamlib if r.model_name.is_empty() => format!("Hamlib #{}", r.model),
        RigKind::Hamlib => r.model_name.clone(),
        RigKind::OmniRig1 => OMNIRIG[0].1.to_string(),
        RigKind::OmniRig2 => OMNIRIG[1].1.to_string(),
    };
    let mut entries: Vec<(RigKind, Option<&RigModel>, &str)> = rigs
        .map(|l| {
            l.models
                .iter()
                .map(|m| (RigKind::Hamlib, Some(m), m.name.as_str()))
                .collect()
        })
        .unwrap_or_default();
    entries.push((RigKind::Rigctld, None, NET_RIGCTL));
    if rigs.is_some_and(|l| l.omnirig) {
        entries.extend(OMNIRIG.map(|(kind, name)| (kind, None, name)));
    }
    entries.sort_by_key(|(_, _, name)| name.to_lowercase());
    let combo = egui::ComboBox::from_id_salt("rig-model")
        .selected_text(current)
        .width(FIELD_WIDTH)
        .height(420.0)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(r.kind == RigKind::None, t.rig_none)
                .clicked()
            {
                r.kind = RigKind::None;
            }
            for (kind, model, name) in entries {
                let selected = r.kind == kind && model.is_none_or(|m| m.model == r.model);
                if ui.selectable_label(selected, name).clicked() {
                    r.kind = kind;
                    if let Some(m) = model {
                        r.model = m.model;
                        r.model_name = m.name.clone();
                    }
                }
            }
        });
    combo.response.labelled_by(label.id);
    ui.end_row();
}

/// A row of a name and a field with WSJT-X's tooltip.
fn tip_row(ui: &mut egui::Ui, name: &str, tip: &str, value: &mut String) {
    let label = ui.label(name);
    let edit = TextEdit::singleline(value).desired_width(FIELD_WIDTH);
    ui.add(edit).labelled_by(label.id).on_hover_text(tip);
    ui.end_row();
}

/// WSJT-X's port combo box, which takes a name typed in too: the field, and the serial ports
/// there are to pick from. `hint` stands in the field while it is empty.
fn port_row(
    ui: &mut egui::Ui,
    (name, tip, hint): (&str, &str, &str),
    value: &mut String,
    (ports, enabled): (&[String], bool),
    t: &Text,
) {
    let label = ui.add_enabled(enabled, egui::Label::new(name));
    ui.horizontal(|ui| {
        let edit = TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(FIELD_WIDTH - 30.0);
        let edit = ui.add_enabled(enabled, edit).labelled_by(label.id);
        edit.on_hover_text(tip);
        let listed = enabled && !ports.is_empty();
        ui.add_enabled_ui(listed, |ui| {
            let combo = egui::ComboBox::from_id_salt(("ports", name))
                .selected_text("")
                .width(20.0)
                .show_ui(ui, |ui| {
                    for p in ports {
                        ui.selectable_value(value, p.clone(), p);
                    }
                });
            let list = t.serial_ports;
            let info = || egui::WidgetInfo::labeled(egui::Role::ComboBox, listed, list);
            combo.response.widget_info(info);
        });
    });
    ui.end_row();
}

/// WSJT-X's "Serial Port Parameters". The force of a control line PTT keys on the CAT port
/// is the PTT's, and RTS is the port's own with hardware handshake.
fn serial_parameters(ui: &mut egui::Ui, r: &mut settings::Rig, ptt_on_cat_port: bool, t: &Text) {
    group(ui, RichText::new(t.serial_port_parameters).strong(), |ui| {
        form(ui, "serial", |ui| {
            let label = ui.label(t.baud_rate);
            let combo = egui::ComboBox::from_id_salt("baud")
                .selected_text(r.serial.baud.to_string())
                .width(FIELD_WIDTH)
                .show_ui(ui, |ui| {
                    for baud in [1200, 2400, 4800, 9600, 19200, 38400, 57600, 115200] {
                        ui.selectable_value(&mut r.serial.baud, baud, baud.to_string());
                    }
                });
            combo
                .response
                .labelled_by(label.id)
                .on_hover_text(t.baud_rate_tip);
            ui.end_row();
            radios_row(
                ui,
                (t.data_bits, t.data_bits_tip),
                &mut r.serial.data_bits,
                &[
                    (DataBits::Default, t.default_value),
                    (DataBits::Seven, t.seven),
                    (DataBits::Eight, t.eight),
                ],
            );
            radios_row(
                ui,
                (t.stop_bits, t.stop_bits_tip),
                &mut r.serial.stop_bits,
                &[
                    (StopBits::Default, t.default_value),
                    (StopBits::One, t.one),
                    (StopBits::Two, t.two),
                ],
            );
            radios_row(
                ui,
                (t.handshake, t.handshake_tip),
                &mut r.serial.handshake,
                &[
                    (Handshake::Default, t.default_value),
                    (Handshake::None, t.handshake_none),
                    (Handshake::XonXoff, "XON/XOFF"),
                    (Handshake::Hardware, t.hardware),
                ],
            );
            ui.label(t.force_control_lines)
                .on_hover_text(t.force_control_lines_tip);
            ui.horizontal(|ui| {
                let dtr_free = !(ptt_on_cat_port && r.ptt == PttMethod::Dtr);
                let rts_free = !(ptt_on_cat_port && r.ptt == PttMethod::Rts)
                    && r.serial.handshake != Handshake::Hardware;
                line_combo(ui, "DTR:", &mut r.serial.dtr, dtr_free, t);
                line_combo(ui, "RTS:", &mut r.serial.rts, rts_free, t);
            });
            ui.end_row();
        });
    });
}

/// A row of WSJT-X's radio buttons in a group box of their own.
fn radios_row<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    (name, tip): (&str, &str),
    value: &mut T,
    options: &[(T, &str)],
) {
    ui.label(name).on_hover_text(tip);
    ui.horizontal(|ui| {
        for (v, text) in options {
            ui.radio_value(value, *v, *text);
        }
    });
    ui.end_row();
}

/// A control line of "Force Control Lines": as the port leaves it, high or low.
fn line_combo(ui: &mut egui::Ui, name: &str, line: &mut ControlLine, enabled: bool, t: &Text) {
    let text = |l: ControlLine| match l {
        ControlLine::Unset => "",
        ControlLine::High => t.high,
        ControlLine::Low => t.low,
    };
    let label = ui.add_enabled(enabled, egui::Label::new(name));
    ui.add_enabled_ui(enabled, |ui| {
        egui::ComboBox::from_id_salt(name)
            .selected_text(text(*line))
            .width(90.0)
            .show_ui(ui, |ui| {
                for l in [ControlLine::Unset, ControlLine::High, ControlLine::Low] {
                    ui.selectable_value(line, l, text(l));
                }
            })
            .response
            .labelled_by(label.id);
    });
}

/// WSJT-X's "Audio": "Soundcard" and "Save Directory"; whether its "Select" was clicked.
fn audio_tab(
    ui: &mut egui::Ui,
    s: &mut Settings,
    save_dir: &mut String,
    default_save: &str,
    devices: &fts_engine::api::Devices,
    t: &Text,
) -> bool {
    let mut select = false;
    section(ui, t.soundcard, |ui| {
        let inputs = device_options(&devices.inputs, s.audio.input.as_ref(), t);
        choice_row(ui, t.input, &mut s.audio.input, &inputs);
        let outputs = device_options(&devices.outputs, s.audio.output.as_ref(), t);
        choice_row(ui, t.output, &mut s.audio.output, &outputs);
        let channels = [
            (Channel::Mono, t.mono.to_string()),
            (Channel::Left, t.left.to_string()),
            (Channel::Right, t.right.to_string()),
        ];
        choice_row(ui, t.channel, &mut s.audio.channel, &channels);
        number_row(ui, t.tx_level, &mut s.audio.tx_level_db, -60.0..=0.0);
    });
    section(ui, t.save_directory, |ui| {
        let label = ui.label(t.location);
        ui.horizontal(|ui| {
            let edit = TextEdit::singleline(save_dir)
                .hint_text(default_save)
                .desired_width(2.0 * FIELD_WIDTH);
            ui.add(edit).labelled_by(label.id);
            select = ui.button(t.select).on_hover_text(t.select_tip).clicked();
        });
        ui.end_row();
    });
    select
}

/// WSJT-X's "Tx Macros": a text, "Add" and "Delete" in a row, and the list under them; the
/// macro clicked is the one "Delete" takes.
fn macros_tab(
    ui: &mut egui::Ui,
    s: &mut Settings,
    new: &mut String,
    picked: &mut Option<usize>,
    t: &Text,
) {
    let pal = palette(ui);
    loose(ui, |ui| {
        ui.horizontal(|ui| {
            let edit = TextEdit::singleline(new).desired_width(2.0 * FIELD_WIDTH);
            let field = ui.add(edit);
            ui.ctx()
                .accesskit_node_builder(field.id, |node| node.set_label(t.new_macro));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if ui.button(t.add).clicked() || enter {
                // Upper case, as WSJT-X makes it; the engine keeps it as it goes out.
                let text = new.trim().to_ascii_uppercase();
                if !text.is_empty() && !s.macros.contains(&text) {
                    s.macros.push(text);
                }
                new.clear();
            }
            let delete = ui.add_enabled(picked.is_some(), egui::Button::new(t.delete));
            if delete.clicked()
                && let Some(i) = picked.take()
                && i < s.macros.len()
            {
                s.macros.remove(i);
            }
        });
        ui.add_space(4.0);
        // Dragged, a macro moves, as in WSJT-X's list (`QAbstractItemView::InternalMove`), and the
        // one picked stays picked.
        let mut moved = None;
        for (i, text) in s.macros.iter().enumerate() {
            let line = RichText::new(text).monospace();
            let row = ui.selectable_label(*picked == Some(i), line);
            let row = row.interact(Sense::click_and_drag());
            if row.clicked() {
                *picked = Some(i);
            }
            row.dnd_set_drag_payload(i);
            if let Some(from) = row.dnd_hover_payload::<usize>() {
                let pointer = ui.input(|input| input.pointer.interact_pos());
                let above = pointer.is_some_and(|p| p.y < row.rect.center().y);
                let y = if above {
                    row.rect.top()
                } else {
                    row.rect.bottom()
                };
                ui.painter()
                    .hline(row.rect.x_range(), y, Stroke::new(2.0, pal.accent));
                if row.dnd_release_payload::<usize>().is_some() {
                    moved = Some((*from, if above { i } else { i + 1 }));
                }
            }
        }
        if let Some((from, to)) = moved
            && from < s.macros.len()
        {
            let text = s.macros[from].clone();
            move_item(&mut s.macros, from, to);
            *picked = s.macros.iter().position(|m| *m == text);
        }
    });
}

/// WSJT-X's "Reporting": "Network Services", "UDP Server" and "Secondary UDP Server". The UDP
/// server is turned on and off by its group's box, where WSJT-X has an empty name for off.
fn reporting_tab(ui: &mut egui::Ui, s: &mut Settings, names: &mut String, t: &Text) {
    let pal = palette(ui);
    section(ui, t.network_services, |ui| {
        check_row(ui, &mut s.psk_reporter.enabled, t.psk);
        text_row(ui, t.antenna, &mut s.psk_reporter.antenna);
        check_row(ui, &mut s.psk_reporter.heard_by, t.heard_by_setting);
    });
    ui.group(|ui| {
        ui.set_width(ui.available_width());
        ui.checkbox(&mut s.udp.enabled, RichText::new(t.udp_group).strong());
        form(ui, t.udp_group, |ui| {
            text_row(ui, t.udp_server, &mut s.udp.server);
            number_row(ui, t.udp_port, &mut s.udp.port, 1..=65535);
            check_row(ui, &mut s.udp.accept_requests, t.accept_udp);
        });
    });
    section(ui, t.secondary_udp, |ui| {
        check_row(ui, &mut s.n1mm.enabled, t.n1mm_enabled);
        text_row(ui, t.server_name, &mut s.n1mm.server);
        number_row(ui, t.server_port, &mut s.n1mm.port, 1..=65535);
    });
    // The program's own, as on the web page: who the web page is served to.
    group(ui, RichText::new(t.web_group).strong(), |ui| {
        let tip = fill(t.web_lan_tip, &[&ft_station_web::DEFAULT_PORT]);
        ui.checkbox(&mut s.web.lan, t.web_lan).on_hover_text(tip);
        ui.horizontal(|ui| {
            let label = ui.label(t.web_names);
            let edit = TextEdit::singleline(names).desired_width(FIELD_WIDTH);
            ui.add(edit)
                .labelled_by(label.id)
                .on_hover_text(t.web_names_tip);
        });
        ui.label(RichText::new(t.web_lan_hint).color(pal.dim));
    });
}

/// WSJT-X's "Colors" (`Configuration.ui`): its list of decode highlighting, the buttons under it
/// and the boxes under them; its LoTW group is left out. True when "Rescan ADIF
/// Log" is pressed, which goes to the engine at once, as WSJT-X rescans before "OK".
fn colors_tab(ui: &mut egui::Ui, h: &mut Highlighting, t: &Text) -> bool {
    let mut rescan = false;
    group(ui, RichText::new(t.decode_highlighting).strong(), |ui| {
        highlight_list(ui, &mut h.items, t);
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(t.reset_1).on_hover_text(t.reset_tip).clicked() {
                h.items = highlight::default_1();
            }
            if ui.button(t.reset_2).on_hover_text(t.reset_tip).clicked() {
                h.items = highlight::default_2();
            }
            let button = ui.button(t.rescan_log).on_hover_text(t.rescan_log_tip);
            rescan = button.clicked();
        });
        ui.checkbox(&mut h.by_mode, t.by_mode)
            .on_hover_text(t.by_mode_tip);
        ui.checkbox(&mut h.only_fields, t.only_fields)
            .on_hover_text(t.only_fields_tip);
        ui.checkbox(&mut h.wae, t.wae);
        ui.checkbox(&mut h.also_73, t.also_73);
        // The fork's "Highlight orange:" and "Highlight blue:".
        let lists = [
            (
                &mut h.orange,
                &mut h.orange_list,
                t.highlight_orange,
                t.highlight_orange_tip,
            ),
            (
                &mut h.blue,
                &mut h.blue_list,
                t.highlight_blue,
                t.highlight_blue_tip,
            ),
        ];
        for (on, list, name, tip) in lists {
            ui.horizontal(|ui| {
                let check = ui.checkbox(on, name).on_hover_text(tip);
                let field = TextEdit::singleline(list).desired_width(FIELD_WIDTH);
                ui.add_enabled(*on, field)
                    .labelled_by(check.id)
                    .on_hover_text(tip);
            });
        }
    });
    rescan
}

/// The name WSJT-X's list gives a kind of highlighting.
fn kind_name(kind: Kind, t: &Text) -> &'static str {
    use Kind::*;
    t.kinds[match kind {
        Cq => 0,
        MyCall => 1,
        Tx => 2,
        Dxcc => 3,
        DxccBand => 4,
        Grid => 5,
        GridBand => 6,
        Call => 7,
        CallBand => 8,
        Continent => 9,
        ContinentBand => 10,
        CqZone => 11,
        CqZoneBand => 12,
        ItuZone => 13,
        ItuZoneBand => 14,
    }]
}

/// An item as WSJT-X's list writes it: its name, and which of its colours are unset.
fn item_text(item: &Item, t: &Text) -> String {
    let unset: Vec<&str> = [(item.foreground, t.fg_unset), (item.background, t.bg_unset)]
        .into_iter()
        .filter_map(|(colour, said)| colour.is_none().then_some(said))
        .collect();
    let name = kind_name(item.kind, t);
    if unset.is_empty() {
        name.to_string()
    } else {
        format!("{name} [{}]", unset.join(" "))
    }
}

/// Move the item at `from` to stand before the one at `to` (`to` the length: last).
fn move_item<T>(items: &mut Vec<T>, from: usize, to: usize) {
    let item = items.remove(from);
    items.insert(if to > from { to - 1 } else { to }, item);
}

/// WSJT-X's `DecodeHighlightingListView`: each item a box with its name in its colours. A click
/// checks it; its menu sets and unsets the colours or resets it to Default 1's; dragging it moves
/// it, higher in the list being higher in priority.
fn highlight_list(ui: &mut egui::Ui, items: &mut Vec<Item>, t: &Text) {
    let pal = palette(ui);
    let height = ui.text_style_height(&egui::TextStyle::Body) + 8.0;
    let mut moved = None;
    for (i, item) in items.iter_mut().enumerate() {
        let name = item_text(item, t);
        let size = vec2(ui.available_width(), height);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        if response.clicked() {
            item.enabled = !item.enabled;
        }
        let on = item.enabled;
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, &name));
        response.dnd_set_drag_payload(i);
        if let Some(from) = response.dnd_hover_payload::<usize>() {
            let pointer = ui.input(|input| input.pointer.interact_pos());
            let above = pointer.is_some_and(|p| p.y < rect.center().y);
            let y = if above { rect.top() } else { rect.bottom() };
            ui.painter()
                .hline(rect.x_range(), y, Stroke::new(2.0, pal.accent));
            if response.dnd_release_payload::<usize>().is_some() {
                moved = Some((*from, if above { i } else { i + 1 }));
            }
        }
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let look = ui.style().interact(&response);
            let check =
                Rect::from_center_size(pos2(rect.left() + 10.0, rect.center().y), vec2(14.0, 14.0));
            painter.rect(check, 2.0, look.bg_fill, look.bg_stroke, StrokeKind::Inside);
            if on {
                let tick = check.shrink(3.0);
                let points = vec![
                    pos2(tick.left(), tick.center().y),
                    pos2(tick.center().x, tick.bottom()),
                    pos2(tick.right(), tick.top()),
                ];
                painter.add(egui::Shape::line(points, look.fg_stroke));
            }
            let strip = Rect::from_min_max(
                pos2(rect.left() + 24.0, rect.top() + 1.0),
                rect.max - vec2(0.0, 1.0),
            );
            let bg = item.background.map(rgb);
            if let Some(bg) = bg {
                painter.rect_filled(strip, 0.0, bg);
            }
            let font = egui::TextStyle::Body.resolve(ui.style());
            let at = pos2(strip.left() + 6.0, strip.center().y);
            painter.text(
                at,
                egui::Align2::LEFT_CENTER,
                &name,
                font,
                ink(item.foreground, bg, pal.text),
            );
        }
        let response = response.on_hover_text(t.highlighting_tip);
        response.context_menu(|ui| {
            let picker = |ui: &mut egui::Ui, colour: &mut Option<Rgb>, start: Color32| {
                let mut c = colour.map_or(start, rgb);
                let alpha = egui::color_picker::Alpha::Opaque;
                if egui::color_picker::color_picker_color32(ui, &mut c, alpha) {
                    *colour = Some([c.r(), c.g(), c.b()]);
                }
            };
            ui.menu_button(t.foreground_color, |ui| {
                picker(ui, &mut item.foreground, Color32::BLACK);
            });
            if ui.button(t.unset_foreground).clicked() {
                item.foreground = None;
                ui.close();
            }
            ui.menu_button(t.background_color, |ui| {
                picker(ui, &mut item.background, Color32::WHITE);
            });
            if ui.button(t.unset_background).clicked() {
                item.background = None;
                ui.close();
            }
            if ui.button(t.reset_item).clicked() {
                let kind = item.kind;
                if let Some(d) = highlight::default_1().into_iter().find(|d| d.kind == kind) {
                    *item = d;
                }
                ui.close();
            }
        });
    }
    if let Some((from, to)) = moved {
        move_item(items, from, to);
    }
}

/// The fork's tab "Alerts" (WSJT-X improved): "Enable Audio Alerts", its boxes of what is new in
/// two columns, on any band and on this one, a line, the others, "Test", and its notes. True when
/// "Test" is clicked, which plays at once.
fn alerts_tab(ui: &mut egui::Ui, a: &mut settings::Alerts, t: &Text) -> bool {
    let pal = palette(ui);
    // A button that stays down while they are on, as the fork's.
    let toggle = ui.add(egui::Button::new(t.enable_alerts).selected(a.enabled));
    if toggle.on_hover_text(t.enable_alerts_tip).clicked() {
        a.enabled = !a.enabled;
    }
    ui.add_space(4.0);
    ui.group(|ui| {
        ui.label(RichText::new(t.audio_alerts).strong());
        let mut boxes = |ui: &mut egui::Ui, id: &str, sounds: &[Sound], names: &[&str]| {
            egui::Grid::new(id).num_columns(2).show(ui, |ui| {
                for (pair, names) in sounds.chunks(2).zip(names.chunks(2)) {
                    for (sound, name) in pair.iter().zip(names) {
                        let mut on = a.sounds.contains(sound);
                        let check = ui.checkbox(&mut on, *name);
                        let check = if *sound == Sound::Wanted {
                            check.on_hover_text(t.alert_wanted_tip)
                        } else {
                            check
                        };
                        if check.changed() {
                            if on {
                                a.sounds.insert(*sound);
                            } else {
                                a.sounds.remove(sound);
                            }
                        }
                    }
                    ui.end_row();
                }
            });
        };
        boxes(ui, "alerts-new", &Sound::NEW, &t.alert_new);
        ui.separator();
        boxes(ui, "alerts-others", &Sound::OTHERS, &t.alert_others);
    });
    let test = ui.button(t.test).on_hover_text(t.test_alerts_tip).clicked();
    ui.add_space(4.0);
    for note in t.alert_notes {
        ui.label(RichText::new(note).color(pal.dim));
    }
    test
}

/// WSJT-X's "Advanced", where its decoding parameters are: the program's own.
fn advanced_tab(
    ui: &mut egui::Ui,
    s: &mut Settings,
    servers: &mut String,
    clock: &ClockStatus,
    t: &Text,
) {
    let pal = palette(ui);
    section(ui, t.decoding, |ui| {
        let depths = [
            (Depth::Quick, t.fast.to_string()),
            (Depth::Normal, t.normal.to_string()),
            (Depth::Deep, t.deep.to_string()),
        ];
        choice_row(ui, t.depth, &mut s.decoding.depth, &depths);
        let presets = [
            (Preset::Economy, t.economy.to_string()),
            (Preset::Recommended, t.recommended.to_string()),
            (Preset::Maximum, t.maximum.to_string()),
        ];
        choice_row(ui, t.preset, &mut s.decoding.preset, &presets);
        number_row(ui, t.band_from, &mut s.decoding.low_hz, 0..=5000);
        number_row(ui, t.band_to, &mut s.decoding.high_hz, 0..=5000);
    });
    // WSJT-X's checkable group "Special operating activity", with the one activity of it there
    // is here.
    ui.group(|ui| {
        ui.set_width(ui.available_width());
        ui.checkbox(&mut s.hound, RichText::new(t.special_activity).strong());
        ui.add_enabled_ui(s.hound, |ui| {
            ui.radio(s.hound, t.hound).on_hover_text(t.hound_tip);
        });
    });
    // The program's own: its clock kept by time servers.
    section(ui, t.clock_group, |ui| {
        ui.label("");
        ui.checkbox(&mut s.clock.sync, t.clock_sync)
            .on_hover_text(t.clock_sync_tip);
        ui.end_row();
        let label = ui.label(t.time_servers);
        let edit = TextEdit::singleline(servers).desired_width(FIELD_WIDTH);
        ui.add_enabled(s.clock.sync, edit)
            .labelled_by(label.id)
            .on_hover_text(t.time_servers_tip);
        ui.end_row();
        if clock.sync {
            let (text, colour, tip) = clock_summary(clock, t, pal);
            ui.label("");
            ui.label(RichText::new(text).color(colour))
                .on_hover_text(tip);
            ui.end_row();
        }
    });
}

/// The program's clock as the status bar says it, its colour and its tip: its offset from the
/// computer's clock, and whether the time servers answered.
fn clock_summary(c: &ClockStatus, t: &Text, pal: &Palette) -> (String, Color32, String) {
    let offset = format!("{:+.3}", c.offset_ms / 1000.0);
    match (&c.server, &c.error) {
        (None, None) => (t.clock_asking.into(), pal.text, t.clock_sync_tip.into()),
        (None, Some(e)) => (t.clock_no_server.into(), pal.error, e.clone()),
        (Some(server), error) => {
            let mut tip = fill(t.clock_tip, &[server, &offset]);
            if let Some(e) = error {
                tip = format!("{tip}\n{e}");
            }
            let colour = if error.is_some() {
                pal.warning
            } else {
                pal.text
            };
            (fill(t.clock_label, &[&offset]), colour, tip)
        }
    }
}

/// "Country Filter", the fork's "UaHam Filter" (`UaHam/SettingsTabs.cpp`, `FilterSettingsWidget`), made of two
/// lists: the group "Country filter" with a switch for each and the continents, what the filter
/// does, and the countries of `cty.dat`, each with a tick to exclude it and a tick to hunt it,
/// of which it has one at most. The list is found in by typing, and narrowed to the excluded or
/// to the wanted (`listed`).
fn filter_tab(
    ui: &mut egui::Ui,
    s: &mut Settings,
    countries: &[Country],
    (find, listed): (&mut String, &mut Option<List>),
    page: f32,
    t: &Text,
) {
    let pal = palette(ui);
    let top = ui.cursor().top();
    let filter = &mut s.filter;
    group(ui, RichText::new(t.country_filter_group).strong(), |ui| {
        ui.checkbox(&mut filter.exclude, t.filter_exclude);
        ui.checkbox(&mut filter.hunt, t.filter_hunt);
        ui.horizontal_wrapped(|ui| {
            ui.label(t.filter_continents);
            continent_buttons(ui, &mut filter.continents, t, true);
        });
    });
    loose(ui, |ui| {
        ui.label(RichText::new(t.filter_explained).color(pal.dim).small());
        ui.add_space(4.0);
        // A prefix kept from another `cty.dat` has no country to stand beside: it is shown
        // first, so that it can be unticked.
        let known = |prefix: &String| countries.iter().any(|c| c.prefix == *prefix);
        let strays = filter.excluded.iter().chain(&filter.wanted);
        let strays = strays.filter(|p| !known(p));
        let strays = strays.map(|p| (fill(t.not_in_cty, &[p]), p.clone()));
        let named = countries
            .iter()
            .map(|c| (format!("{}  ({})", c.name, c.prefix), c.prefix.clone()));
        let typed = find.trim().to_lowercase();
        let rows: Vec<(String, String)> = strays
            .chain(named)
            .filter(|(label, _)| label.to_lowercase().contains(&typed))
            .filter(|(_, prefix)| listed.is_none() || filter.list_of(prefix) == *listed)
            .collect();
        ui.horizontal_wrapped(|ui| {
            let edit = TextEdit::singleline(find)
                .hint_text(t.find_country)
                .desired_width(1.5 * FIELD_WIDTH);
            ui.add(edit);
            ui.selectable_value(listed, None, t.show_all);
            let excluded = fill(t.show_excluded, &[&filter.excluded.len()]);
            ui.selectable_value(listed, Some(List::Excluded), excluded);
            let wanted = fill(t.show_wanted, &[&filter.wanted.len()]);
            ui.selectable_value(listed, Some(List::Wanted), wanted);
            if ui.button(t.untick_shown).clicked() {
                for (_, prefix) in &rows {
                    filter.put(prefix, None);
                }
            }
        });
        if countries.is_empty() {
            ui.label(RichText::new(t.no_cty).color(pal.warning));
        }
        ui.horizontal(|ui| {
            for head in [t.col_exclude, t.col_hunt] {
                let size = vec2(TICK_WIDTH, ui.text_style_height(&egui::TextStyle::Small));
                let (cell, _) = ui.allocate_exact_size(size, Sense::hover());
                let head = RichText::new(head).color(pal.dim).small();
                ui.new_child(egui::UiBuilder::new().max_rect(cell).layout(
                    egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                ))
                .label(head);
            }
            ui.label(RichText::new(t.col_country).color(pal.dim).small());
        });
        let height = ui.spacing().interact_size.y;
        // The list takes what the page has left under what stands over it, less the frame's
        // margin and the warning under it, so that it is there to see without scrolling the
        // page; a little at least, on a low screen, where the page scrolls.
        let warning = filter.hunt && filter.wanted.is_empty();
        let under = 7.0 + if warning { 4.0 + 2.0 * height } else { 0.0 };
        let left = page - (ui.cursor().top() - top) - under;
        egui::ScrollArea::vertical()
            .id_salt("countries")
            .max_height(left.max(COUNTRIES_HEIGHT))
            .auto_shrink([false, true])
            .show_rows(ui, height, rows.len(), |ui, shown| {
                for (label, prefix) in &rows[shown] {
                    ui.horizontal(|ui| {
                        let on = filter.list_of(prefix);
                        let ticks = [
                            (List::Excluded, t.exclude_country),
                            (List::Wanted, t.hunt_country),
                        ];
                        for (list, name) in ticks {
                            let mut ticked = on == Some(list);
                            if tick(ui, &mut ticked, &fill(name, &[label])).changed() {
                                filter.put(prefix, ticked.then_some(list));
                            }
                        }
                        ui.label(label);
                    });
                }
            });
        if warning {
            ui.add_space(4.0);
            ui.label(RichText::new(t.hunt_empty).color(pal.warning));
        }
    });
}

/// A tick in the middle of a column of the countries' list: a checkbox with no text beside it,
/// and `name` for what it is.
fn tick(ui: &mut egui::Ui, ticked: &mut bool, name: &str) -> egui::Response {
    let size = vec2(TICK_WIDTH, ui.spacing().interact_size.y);
    let (cell, _) = ui.allocate_exact_size(size, Sense::hover());
    // A child that is nowhere in the row's layout: `Ui::put` would move the row on from the
    // checkbox, and not from the cell.
    let icon = vec2(ui.spacing().icon_width, size.y);
    let place = egui::UiBuilder::new().max_rect(Rect::from_center_size(cell.center(), icon));
    let response = ui
        .new_child(place)
        .add(egui::Checkbox::without_text(ticked));
    let (enabled, on) = (ui.is_enabled(), *ticked);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, on, name));
    response
}

/// The cross in a window's title, as egui draws its windows': `name` says what it does to a
/// screen reader, and when the pointer is on it.
fn close_button(ui: &mut egui::Ui, name: &str) -> egui::Response {
    let side = ui.spacing().interact_size.y;
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    let look = ui.style().interact(&response);
    let cross =
        Rect::from_center_size(rect.center(), vec2(side, side) * 0.5).expand(look.expansion);
    let painter = ui.painter();
    painter.line_segment([cross.left_top(), cross.right_bottom()], look.fg_stroke);
    painter.line_segment([cross.right_top(), cross.left_bottom()], look.fg_stroke);
    response.on_hover_text(name)
}

/// "Award Site", the fork's "UaHam Site".
fn site_tab(ui: &mut egui::Ui, s: &mut Settings, t: &Text) {
    loose(ui, |ui| {
        ui.checkbox(&mut s.site.enabled, t.site_enabled);
        form(ui, "site", |ui| {
            number_row(ui, t.websocket_port, &mut s.site.port, 0..=65535);
        });
    });
}

/// "Callbook", the fork's "QRZ". The password is never shown: what is typed replaces it.
fn qrz_tab(ui: &mut egui::Ui, s: &mut Settings, password: &mut String, t: &Text) {
    loose(ui, |ui| {
        form(ui, "qrz", |ui| {
            text_row(ui, t.qrz_user, &mut s.qrz_user);
            let label = ui.label(t.password);
            let edit = TextEdit::singleline(password)
                .password(true)
                .desired_width(FIELD_WIDTH);
            ui.add(edit).labelled_by(label.id);
            ui.end_row();
        });
    });
}

/// "Automation", WSJT-Z's tab "WSJT-Z": its group "Ignore List".
fn wsjtz_tab(ui: &mut egui::Ui, s: &mut Settings, permanent: &mut String, t: &Text) {
    section(ui, t.ignore_list, |ui| {
        let label = ui.label(t.permanent_ignore);
        let edit = TextEdit::multiline(permanent)
            .font(FontId::monospace(14.0))
            .desired_rows(5)
            .desired_width(FIELD_WIDTH);
        let field = ui.add(edit).labelled_by(label.id);
        field.on_hover_text(t.permanent_ignore_tip);
        ui.end_row();
        let reset = (t.reset_interval, t.minutes, 999);
        watchdog_row(ui, &mut s.ignore.reset_minutes, reset, t);
    });
    // WSJT-Z's "Apply filtering to stations calling us", of its tab "Misc".
    let callers = ui.checkbox(&mut s.filtering.callers, t.filter_callers);
    callers.on_hover_text(t.filter_callers_tip);
    // WSJT-Z's "Find free freq after auto band/mode change", where its "Auto" looks.
    let free = &mut s.free_freq;
    ui.group(|ui| {
        ui.set_width(ui.available_width());
        ui.checkbox(&mut free.after_switch, t.free_freq_after);
        ui.horizontal(|ui| {
            ui.radio_value(&mut free.wide, true, t.free_freq_wide);
            ui.radio_value(&mut free.wide, false, t.free_freq_narrow);
        });
        // The program's own: "Auto" kept up on its own.
        ui.checkbox(&mut free.follow, t.free_freq_follow)
            .on_hover_text(t.free_freq_follow_tip);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_authors_picture_is_read() {
        let picture = author_texture(&egui::Context::default()).unwrap();
        assert_eq!(picture.resolution(), [192, 192]);
    }

    #[test]
    fn the_dial_takes_megahertz_and_kilohertz() {
        assert_eq!(dial_from_text("14.074"), Some(14_074_000));
        assert_eq!(dial_from_text(" 14.074 000 "), Some(14_074_000));
        assert_eq!(dial_from_text("7,0475"), Some(7_047_500));
        assert_eq!(dial_from_text("14074"), Some(14_074_000));
        assert_eq!(dial_from_text("1840"), Some(1_840_000));
        assert_eq!(dial_from_text("0"), None);
        assert_eq!(dial_from_text("twenty"), None);
    }

    #[test]
    fn a_coloured_line_has_text_that_reads_on_it() {
        // WSJT-X's pale colours take its black; a dark one the window's own; an item's own colour
        // is its own.
        for pal in [&DARK, &LIGHT] {
            let pale = Some(rgb([0x66, 0xff, 0x66]));
            assert_eq!(ink(None, pale, pal.text), Color32::BLACK);
            let dark = Some(rgb([0x20, 0x20, 0x60]));
            assert_eq!(ink(None, dark, pal.text), DARK.text, "in either look");
            assert_eq!(ink(None, None, pal.text), pal.text);
            assert_eq!(ink(Some([0xaa, 0, 0]), None, pal.text), rgb([0xaa, 0, 0]));
            assert_eq!(dim_on(pal.text, None, pal), pal.dim);
        }
        let dim = dim_on(Color32::BLACK, Some(Color32::WHITE), &DARK);
        assert_ne!(dim, Color32::BLACK, "quieter than the text");
    }

    /// WCAG's contrast of two colours, from 1 to 21.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let light = |c: Color32| {
            let linear = |v: u8| {
                let v = f32::from(v) / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b())
        };
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// The quieter text reads (the owner, 2026-12-16: "grey text on the dark background is not
    /// readable"): 4.5 to 1 at least against what it is on, WCAG's least for text, and so does
    /// it on a line of a CQ to others, and what is turned off. The quieter colour itself is 7 to
    /// 1 at least, as it is small. So in either look, and the coloured texts too.
    #[test]
    fn the_quieter_text_reads() {
        // Drawn `alpha` opaque over `bg`, in gamma space as egui blends.
        let over = |c: Color32, alpha, bg: Color32| bg.lerp_to_gamma(c, alpha);
        for pal in [&DARK, &LIGHT] {
            for bg in [pal.bg, pal.panel, pal.panel2] {
                assert!(contrast(pal.dim, bg) >= 7.0, "{bg:?}");
                assert!(
                    contrast(over(pal.text, pal.disabled, bg), bg) >= 4.5,
                    "{bg:?}"
                );
                for c in [
                    pal.warning,
                    pal.error,
                    pal.accent,
                    pal.new_entity,
                    pal.new_square,
                ] {
                    assert!(contrast(c, bg) >= 4.5, "{c:?} on {bg:?}");
                }
            }
            assert!(contrast(over(pal.dim, pal.faded, pal.bg), pal.bg) >= 4.5);
            assert!(contrast(over(pal.text, pal.faded, pal.bg), pal.bg) >= 4.5);
            for fill in [pal.cq, pal.monitor_on] {
                assert!(contrast(pal.text, fill) >= 4.5, "{fill:?}");
            }
            assert!(contrast(pal.tx_on_text, pal.tx_on) >= 4.5);
            assert!(contrast(pal.tick_text, pal.scale_bg) >= 4.5);
            for db in [20.0, 50.0, 85.0, 95.0] {
                let c = pal.zone_text(level_colour(db));
                assert!(contrast(c, pal.panel) >= 4.5, "{db} dB: {c:?}");
            }
        }
        for (fg, bg) in [
            (Color32::BLACK, rgb([0x66, 0xff, 0x66])),
            (Color32::BLACK, Color32::WHITE),
            (DARK.text, rgb([0x20, 0x20, 0x60])),
        ] {
            let dim = dim_on(fg, Some(bg), &DARK);
            assert!(contrast(dim, bg) >= 4.5, "{dim:?} on {bg:?}");
        }
    }

    #[test]
    fn an_item_is_written_and_moved_as_in_wsjtxs_list() {
        let t = Lang::En.text();
        let mut items = highlight::default_2();
        assert_eq!(item_text(&items[0], t), "My Call in message");
        items[0].background = None;
        assert_eq!(item_text(&items[0], t), "My Call in message [b/g unset]");
        items[0].foreground = None;
        assert_eq!(
            item_text(&items[0], t),
            "My Call in message [f/g unset b/g unset]"
        );
        let kinds = |items: &[Item]| items.iter().map(|i| i.kind).take(3).collect::<Vec<_>>();
        move_item(&mut items, 2, 0);
        assert_eq!(
            kinds(&items),
            [Kind::ContinentBand, Kind::MyCall, Kind::Continent]
        );
        move_item(&mut items, 0, 2);
        assert_eq!(
            kinds(&items),
            [Kind::MyCall, Kind::ContinentBand, Kind::Continent]
        );
        move_item(&mut items, 0, 15);
        assert_eq!(items[14].kind, Kind::MyCall);
    }

    #[test]
    fn a_highlight_finds_its_callsign_in_any_word() {
        let h = Highlight {
            call: "K1ABC".into(),
            background: Some([255, 0, 0]),
            foreground: None,
            period: None,
        };
        let last = Highlight {
            background: Some([0, 0, 255]),
            period: Some(7),
            ..h.clone()
        };
        let list = [h, last];
        assert!(highlight(&list, "UR3PKI <k1abc> -10", 6).is_some());
        assert!(highlight(&list, "CQ K1ABCD FN42", 6).is_none());
        // "Last period only" colours that period's decodes alone, over the colours of all.
        let of = |period| {
            highlight(&list, "CQ K1ABC FN42", period)
                .unwrap()
                .background
        };
        assert_eq!(of(7), Some([0, 0, 255]));
        assert_eq!(of(8), Some([255, 0, 0]));
    }

    #[test]
    fn the_watchdog_fields_read_as_wsjtx_writes_them() {
        let t = Lang::En.text();
        assert_eq!(watchdog_text(6.0, t.minutes, t), "6 minutes");
        assert_eq!(watchdog_text(90.0, t.seconds, t), "90 seconds");
        assert_eq!(watchdog_text(0.0, t.minutes, t), "Disabled");
        assert_eq!(watchdog_value("8 minutes", t.minutes, t), Some(8.0));
        assert_eq!(watchdog_value("120 seconds", t.seconds, t), Some(120.0));
        assert_eq!(watchdog_value(" 12 ", t.minutes, t), Some(12.0));
        assert_eq!(watchdog_value("disabled", t.minutes, t), Some(0.0));
        assert_eq!(watchdog_value("soon", t.minutes, t), None);
        let t = Lang::Uk.text();
        assert_eq!(watchdog_text(6.0, t.minutes, t), "6 хвилин");
        assert_eq!(watchdog_text(90.0, t.seconds, t), "90 секунд");
        assert_eq!(watchdog_text(0.0, t.minutes, t), "Вимкнено");
        assert_eq!(watchdog_value("10 хвилин", t.minutes, t), Some(10.0));
        assert_eq!(watchdog_value("вимкнено", t.seconds, t), Some(0.0));
    }
}
