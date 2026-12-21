// SPDX-License-Identifier: GPL-3.0-only
//! What an interface shows, folded from the engine's events.
//!
//! The engine says what changed. A window that opens late, or misses some events, needs what is:
//! a second browser tab, a page reloaded, a connection too slow for everything. [`View`] keeps
//! it: the last word of each kind, and the lines the two decode windows hold, within limits.

use std::collections::VecDeque;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::api::*;
use crate::settings::{RigKind, Settings, Split};

/// Decodes the "Band Activity" window keeps.
pub const BAND_ACTIVITY_LINES: usize = 1000;
/// Lines the "Rx Frequency" window keeps.
pub const RX_FREQUENCY_LINES: usize = 300;
/// Notices kept.
pub const NOTICES: usize = 20;
/// Logged QSOs kept.
pub const LOGGED: usize = 20;
/// Callsigns coloured for one period alone, kept.
pub const HIGHLIGHTED_PERIODS: usize = 100;
/// The lines of WSJT-Z's "Alerts log" kept.
pub const ALERT_LOG: usize = 500;

/// A line of the "Rx Frequency" window: a decode, or the station's own transmission.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Line {
    Decode(Box<DecodeEvent>),
    Transmit(Transmission),
}

/// Everything an interface shows, as the engine's events have left it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    /// Between [`EngineEvent::Started`] and [`EngineEvent::Stopped`].
    pub running: bool,
    pub version: String,
    pub config_dir: PathBuf,
    pub settings: Settings,
    pub devices: Option<Devices>,
    /// The transceivers Hamlib knows and the serial ports, once asked for.
    pub rigs: Option<Rigs>,
    pub listening: Listening,
    /// The last period heard or transmitted in.
    pub period: Option<PeriodEvent>,
    /// The decoder is busy: WSJT-X's "Decode" is lit and cannot be pressed.
    pub decoding: bool,
    pub level: Option<AudioLevel>,
    pub rig: RigStatus,
    pub qso: Option<QsoStatus>,
    /// The transmission under way.
    pub transmitting: Option<Transmission>,
    /// "Tune" under way.
    pub tuning: Option<Tuning>,
    /// Decodes the country filter has hidden.
    pub hidden: u64,
    /// The countries of `cty.dat`, by name: what the country filter's list offers.
    pub countries: Vec<Country>,
    /// WSJT-Z's ignore list.
    pub ignored: Vec<String>,
    /// WSJT-Z's "Alerts log", the newest last.
    #[serde(default)]
    pub alert_log: VecDeque<String>,
    pub site: SiteStatus,
    /// The program's clock against the computer's.
    #[serde(default)]
    pub clock: ClockStatus,
    pub qrz: Option<QrzAnswer>,
    /// The panel "Heard by".
    #[serde(default)]
    pub heard_by: HeardBy,
    /// The callsigns the programs on UDP asked to be coloured.
    pub highlights: Vec<Highlight>,
    pub band_activity: VecDeque<DecodeEvent>,
    pub rx_frequency: VecDeque<Line>,
    /// The QSOs completed, the newest last.
    pub logged: VecDeque<Logged>,
    /// The newest last.
    pub notices: VecDeque<Notice>,
    /// Hz between the bins of a waterfall line.
    pub hz_per_bin: f32,
    /// The working frequencies for the band list.
    pub frequencies: Vec<Frequency>,
}

impl Default for View {
    fn default() -> Self {
        View {
            running: false,
            version: String::new(),
            config_dir: PathBuf::new(),
            settings: Settings::default(),
            devices: None,
            rigs: None,
            listening: Listening::Off,
            heard_by: HeardBy::default(),
            period: None,
            decoding: false,
            level: None,
            rig: RigStatus::default(),
            qso: None,
            transmitting: None,
            tuning: None,
            hidden: 0,
            countries: Vec::new(),
            ignored: Vec::new(),
            alert_log: VecDeque::new(),
            site: SiteStatus::default(),
            clock: ClockStatus::default(),
            qrz: None,
            highlights: Vec::new(),
            band_activity: VecDeque::new(),
            rx_frequency: VecDeque::new(),
            logged: VecDeque::new(),
            notices: VecDeque::new(),
            hz_per_bin: crate::rx::RATE as f32 / crate::rx::FFT_LEN as f32,
            frequencies: working_frequencies(),
        }
    }
}

fn push<T>(list: &mut VecDeque<T>, item: T, limit: usize) {
    list.push_back(item);
    while list.len() > limit {
        list.pop_front();
    }
}

impl View {
    /// The Tx frequency and "Hold Tx Freq" are not the operator's to change now, and the engine
    /// takes neither: WSJT-X disables both while a transmission or Tune is on the air with
    /// split, unless "Allow Tx frequency changes while transmitting" is on
    /// (`MainWindow::transmitDisplay`).
    pub fn tx_frequency_held(&self) -> bool {
        let on_air = self.transmitting.as_ref().is_some_and(|t| !t.simulated)
            || self.tuning.as_ref().is_some_and(|t| !t.simulated);
        let rig = &self.settings.rig;
        let split = rig.kind != RigKind::None && rig.split != Split::None;
        on_air && split && !self.settings.tx_qsy_allowed
    }

    /// What `event` changes.
    pub fn apply(&mut self, event: &EngineEvent) {
        match event {
            EngineEvent::Started {
                version,
                settings,
                config_dir,
            } => {
                *self = View {
                    running: true,
                    version: version.clone(),
                    config_dir: config_dir.clone(),
                    settings: settings.clone(),
                    ..View::default()
                }
            }
            EngineEvent::Settings(s) => self.settings = s.clone(),
            EngineEvent::Devices(d) => self.devices = Some(d.clone()),
            EngineEvent::Rigs(r) => self.rigs = Some(r.clone()),
            EngineEvent::Listening(l) => self.listening = *l,
            EngineEvent::Period(p) => self.period = Some(p.clone()),
            EngineEvent::Decoding(busy) => self.decoding = *busy,
            EngineEvent::Decode(d) => {
                if d.rx_window {
                    push(
                        &mut self.rx_frequency,
                        Line::Decode(Box::new(d.clone())),
                        RX_FREQUENCY_LINES,
                    );
                }
                if d.band_activity {
                    push(&mut self.band_activity, d.clone(), BAND_ACTIVITY_LINES);
                }
            }
            EngineEvent::AlertLog(lines) => {
                for line in lines {
                    push(&mut self.alert_log, line.clone(), ALERT_LOG);
                }
            }
            EngineEvent::Spectrum(_)
            | EngineEvent::Alert(_)
            | EngineEvent::PlaybackDone
            | EngineEvent::FreeChoice(_)
            | EngineEvent::Call3Has(_)
            | EngineEvent::Folder(_) => {}
            EngineEvent::Level(l) => self.level = Some(*l),
            EngineEvent::Rig(r) => self.rig = r.clone(),
            EngineEvent::Qso(q) => self.qso = Some(q.clone()),
            EngineEvent::Transmit(t) if t.on => {
                self.transmitting = Some(t.clone());
                push(
                    &mut self.rx_frequency,
                    Line::Transmit(t.clone()),
                    RX_FREQUENCY_LINES,
                );
            }
            EngineEvent::Transmit(_) => self.transmitting = None,
            EngineEvent::Tuning(t) => self.tuning = t.clone(),
            EngineEvent::Logged(l) => push(&mut self.logged, l.clone(), LOGGED),
            EngineEvent::Hidden(n) => self.hidden = *n,
            EngineEvent::Countries(c) => self.countries = c.clone(),
            EngineEvent::Ignored(calls) => self.ignored = calls.clone(),
            EngineEvent::Site(s) => self.site = s.clone(),
            EngineEvent::Clock(c) => self.clock = c.clone(),
            EngineEvent::Qrz(a) => self.qrz = Some(a.clone()),
            EngineEvent::HeardBy(h) => self.heard_by = h.clone(),
            // WSJT-X's `DisplayText::highlight_callsign`: a callsign's colours replace those it
            // had for the same decodes, and none take them away; "CLEARALL!" takes all away.
            EngineEvent::Highlight(h) if h.call == "CLEARALL!" => self.highlights.clear(),
            EngineEvent::Highlight(h) => {
                self.highlights.retain(|old| {
                    !(old.call.eq_ignore_ascii_case(&h.call) && old.period == h.period)
                });
                if h.background.is_some() || h.foreground.is_some() {
                    self.highlights.push(h.clone());
                }
                // Those of a period alone go when the period is long gone.
                let periods = self
                    .highlights
                    .iter()
                    .filter(|h| h.period.is_some())
                    .count();
                if periods > HIGHLIGHTED_PERIODS
                    && let Some(first) = self.highlights.iter().position(|h| h.period.is_some())
                {
                    self.highlights.remove(first);
                }
            }
            EngineEvent::Cleared(window) => {
                if *window != 1 {
                    self.band_activity.clear();
                }
                if *window != 0 {
                    self.rx_frequency.clear();
                }
            }
            EngineEvent::Notice(n) => push(&mut self.notices, n.clone(), NOTICES),
            EngineEvent::Stopped => {
                self.running = false;
                self.transmitting = None;
                self.tuning = None;
                self.decoding = false;
                self.listening = Listening::Off;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(id: u64, freq: u32, rx_window: bool) -> EngineEvent {
        EngineEvent::Decode(DecodeEvent {
            id,
            mode: Mode::Ft8,
            period: 7,
            time: "101500".into(),
            snr: -10,
            dt: 0.1,
            freq,
            text: format!("CQ K{id}ABC FN42"),
            wave: Wave::Fast,
            apriori: None,
            low_confidence: false,
            marks: Marks::default(),
            to_me: false,
            caller: None,
            cq: true,
            rx_window,
            band_activity: true,
            number: Some(1),
            separator: None,
        })
    }

    fn transmit(on: bool) -> EngineEvent {
        EngineEvent::Transmit(Transmission {
            period: 8,
            time: "101515".into(),
            text: "K1ABC UR3PKI KN29".into(),
            freq: 1500,
            on,
            simulated: false,
            colours: Colours::default(),
        })
    }

    #[test]
    fn the_two_windows_fill_and_clear_as_wsjtx_does() {
        let mut v = View::default();
        v.apply(&EngineEvent::Started {
            version: "0.1.0".into(),
            settings: Settings::default(),
            config_dir: "/c".into(),
        });
        assert!(v.running);
        v.apply(&decode(1, 1000, false));
        v.apply(&decode(2, 1505, true));
        v.apply(&transmit(true));
        assert_eq!(v.band_activity.len(), 2);
        assert_eq!(v.rx_frequency.len(), 2);
        assert!(matches!(&v.rx_frequency[0], Line::Decode(d) if d.id == 2));
        assert!(matches!(&v.rx_frequency[1], Line::Transmit(t) if t.on));
        assert!(v.transmitting.is_some());
        v.apply(&transmit(false));
        assert!(v.transmitting.is_none());
        let tune = Tuning {
            left_s: Some(90),
            simulated: false,
        };
        v.apply(&EngineEvent::Tuning(Some(tune.clone())));
        assert_eq!(v.tuning, Some(tune));
        v.apply(&EngineEvent::Tuning(None));
        assert!(v.tuning.is_none());
        assert_eq!(
            v.rx_frequency.len(),
            2,
            "the end of a transmission adds no line"
        );

        v.apply(&EngineEvent::Cleared(1));
        assert_eq!((v.band_activity.len(), v.rx_frequency.len()), (2, 0));
        v.apply(&decode(3, 1500, true));
        v.apply(&EngineEvent::Cleared(0));
        assert_eq!((v.band_activity.len(), v.rx_frequency.len()), (0, 1));
        v.apply(&EngineEvent::Cleared(2));
        assert_eq!((v.band_activity.len(), v.rx_frequency.len()), (0, 0));

        for id in 0..BAND_ACTIVITY_LINES as u64 + 5 {
            v.apply(&decode(id, 1500, true));
        }
        assert_eq!(v.band_activity.len(), BAND_ACTIVITY_LINES);
        assert_eq!(v.band_activity.front().map(|d| d.id), Some(5));
        assert_eq!(v.rx_frequency.len(), RX_FREQUENCY_LINES);

        v.apply(&EngineEvent::Decoding(true));
        assert!(v.decoding);
        v.apply(&EngineEvent::Stopped);
        assert!(!v.running);
        assert!(!v.decoding, "a stopped engine decodes nothing");
    }

    /// WSJT-X's "Tx" field and "Hold Tx Freq" (`transmitDisplay`): held while a transmission or
    /// Tune is on the air with split, unless the settings allow frequency changes then.
    #[test]
    fn the_tx_frequency_is_held_on_the_air_with_split() {
        let mut v = View::default();
        let split = |v: &mut View, split, allowed| {
            v.settings.rig.kind = RigKind::Rigctld;
            v.settings.rig.split = split;
            v.settings.tx_qsy_allowed = allowed;
        };
        split(&mut v, Split::Rig, false);
        assert!(!v.tx_frequency_held(), "nothing on the air");
        v.apply(&transmit(true));
        assert!(v.tx_frequency_held());
        split(&mut v, Split::FakeIt, false);
        assert!(v.tx_frequency_held());
        split(&mut v, Split::Rig, true);
        assert!(!v.tx_frequency_held(), "the settings allow it");
        split(&mut v, Split::None, false);
        assert!(!v.tx_frequency_held(), "no split");
        split(&mut v, Split::Rig, false);
        v.settings.rig.kind = RigKind::None;
        assert!(!v.tx_frequency_held(), "no CAT, no split");
        v.settings.rig.kind = RigKind::Rigctld;
        v.apply(&transmit(false));
        assert!(!v.tx_frequency_held());
        let tune = |simulated| {
            EngineEvent::Tuning(Some(Tuning {
                left_s: None,
                simulated,
            }))
        };
        v.apply(&tune(false));
        assert!(v.tx_frequency_held());
        v.apply(&tune(true));
        assert!(!v.tx_frequency_held(), "nothing goes to the transceiver");
    }

    /// Band Activity has what the engine puts there (an ignored station that does not call me
    /// stays out of it); Rx Frequency shows what is near the Rx frequency as ever.
    #[test]
    fn band_activity_has_what_the_engine_puts_there() {
        let mut v = View::default();
        let out = |id| {
            let EngineEvent::Decode(mut d) = decode(id, 1500, true) else {
                panic!("decode() makes a decode")
            };
            d.band_activity = false;
            EngineEvent::Decode(d)
        };
        v.apply(&out(1));
        v.apply(&decode(2, 1000, false));
        v.apply(&decode(3, 1500, true));
        let ids = |list: &VecDeque<DecodeEvent>| list.iter().map(|d| d.id).collect::<Vec<_>>();
        assert_eq!(ids(&v.band_activity), [2, 3]);
        assert_eq!(v.rx_frequency.len(), 2);
        v.apply(&EngineEvent::Ignored(vec!["K1ABC".into()]));
        assert_eq!(v.ignored, ["K1ABC"]);
    }

    #[test]
    fn a_highlight_is_replaced_and_taken_away() {
        let mut v = View::default();
        let h = |call: &str, bg: Option<[u8; 3]>, period| {
            EngineEvent::Highlight(Highlight {
                call: call.into(),
                background: bg,
                foreground: None,
                period,
            })
        };
        v.apply(&h("K1ABC", Some([255, 0, 0]), None));
        v.apply(&h("k1abc", Some([0, 255, 0]), None));
        v.apply(&h("W9XYZ", Some([0, 0, 255]), None));
        assert_eq!(v.highlights.len(), 2);
        assert_eq!(v.highlights[0].background, Some([0, 255, 0]));
        assert_eq!(v.highlights[1].background, Some([0, 0, 255]));
        // "Last period only" stands beside the colours of every period.
        v.apply(&h("K1ABC", Some([1, 2, 3]), Some(7)));
        assert_eq!(v.highlights.len(), 3);
        v.apply(&h("K1ABC", None, None));
        assert_eq!(v.highlights.len(), 2);
        v.apply(&h("K1ABC", None, Some(7)));
        assert_eq!(v.highlights.len(), 1);
        // Those of a period alone are kept for so many periods.
        for p in 0..HIGHLIGHTED_PERIODS as i64 + 5 {
            v.apply(&h("SP9XYZ", Some([1, 2, 3]), Some(p)));
        }
        assert_eq!(v.highlights.len(), 1 + HIGHLIGHTED_PERIODS);
        assert_eq!(v.highlights[1].period, Some(5));
        v.apply(&h("CLEARALL!", None, None));
        assert!(v.highlights.is_empty());
    }

    #[test]
    fn a_new_engine_starts_a_new_view() {
        let mut v = View::default();
        v.apply(&decode(1, 1500, true));
        v.apply(&EngineEvent::Hidden(4));
        v.apply(&EngineEvent::Started {
            version: "0.1.0".into(),
            settings: Settings::default(),
            config_dir: "/c".into(),
        });
        assert!(v.band_activity.is_empty() && v.rx_frequency.is_empty());
        assert_eq!(v.hidden, 0);
        assert_eq!(v.hz_per_bin, 12_000.0 / 4096.0);
        assert!(!v.frequencies.is_empty());
    }
}
