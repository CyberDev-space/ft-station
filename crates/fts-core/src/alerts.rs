//! Audio alerts: those of the fork's settings tab "Alerts", from WSJT-X improved
//! (`DisplayText::AudioAlerts`, `MainWindow::readFromStdout`), and those of WSJT-Z's tab
//! "Alerts" (`MainWindow::callsignFiltered`). WSJT-X improved speaks recordings of its own; the
//! sounds here are tones of their own, a pattern for each.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::filtering::News;
use crate::highlight::Kind;
use crate::marks::Marks;
use crate::message::{Message, same_station};

/// A sound, in the order a period's are played: the fork's, as `AudioAlerts` takes them, then
/// WSJT-Z's beep.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sound {
    /// "My Call": a message to me.
    MyCall,
    /// "DX Call or DX Grid in message".
    DxCall,
    /// "Wanted callsigns, grids, prefixes and directional calls": what "Highlight orange:" or
    /// "Highlight blue:" paints.
    Wanted,
    Dxcc,
    DxccBand,
    Continent,
    ContinentBand,
    CqZone,
    CqZoneBand,
    ItuZone,
    ItuZoneBand,
    Grid,
    GridBand,
    /// "CQ in message".
    Cq,
    /// WSJT-Z's alert: its beep.
    Beep,
    /// The fork's "Test".
    Test,
}

impl Sound {
    /// The fork's boxes of what is new, as its tab sets them in two columns: on any band, then on
    /// this band.
    pub const NEW: [Sound; 10] = [
        Sound::Continent,
        Sound::ContinentBand,
        Sound::Dxcc,
        Sound::DxccBand,
        Sound::CqZone,
        Sound::CqZoneBand,
        Sound::ItuZone,
        Sound::ItuZoneBand,
        Sound::Grid,
        Sound::GridBand,
    ];
    /// Its boxes under the line, in the same two columns.
    pub const OTHERS: [Sound; 4] = [Sound::MyCall, Sound::Wanted, Sound::DxCall, Sound::Cq];

    /// What the sound is made of: hertz and milliseconds, 0 Hz a pause. Something new on any band
    /// rises over three tones, on this band over two.
    pub fn tones(self) -> &'static [(u32, u32)] {
        match self {
            Sound::MyCall => &[(1320, 90), (0, 60), (1320, 90), (0, 60), (1320, 90)],
            Sound::DxCall => &[(1050, 110), (0, 70), (1050, 110)],
            Sound::Wanted => &[(880, 120), (1320, 180)],
            Sound::Dxcc => &[(660, 100), (990, 100), (1320, 160)],
            Sound::DxccBand => &[(660, 100), (990, 180)],
            Sound::Continent => &[(523, 100), (784, 100), (1047, 160)],
            Sound::ContinentBand => &[(523, 100), (784, 180)],
            Sound::CqZone => &[(740, 100), (988, 100), (1245, 160)],
            Sound::CqZoneBand => &[(740, 100), (988, 180)],
            Sound::ItuZone => &[(830, 100), (1109, 100), (1397, 160)],
            Sound::ItuZoneBand => &[(830, 100), (1109, 180)],
            Sound::Grid => &[(587, 100), (880, 100), (1175, 160)],
            Sound::GridBand => &[(587, 100), (880, 180)],
            Sound::Cq => &[(900, 140)],
            Sound::Beep => &[(1000, 160)],
            Sound::Test => &[(523, 150), (659, 150), (784, 150), (1047, 250)],
        }
    }

    /// The sound of something new, by the kind WSJT-X's highlighting calls it. A new callsign has
    /// none in the fork.
    fn of_new(kind: Kind) -> Option<Sound> {
        Some(match kind {
            Kind::Dxcc => Sound::Dxcc,
            Kind::DxccBand => Sound::DxccBand,
            Kind::Continent => Sound::Continent,
            Kind::ContinentBand => Sound::ContinentBand,
            Kind::CqZone => Sound::CqZone,
            Kind::CqZoneBand => Sound::CqZoneBand,
            Kind::ItuZone => Sound::ItuZone,
            Kind::ItuZoneBand => Sound::ItuZoneBand,
            Kind::Grid => Sound::Grid,
            Kind::GridBand => Sound::GridBand,
            _ => return None,
        })
    }
}

/// The tones of `sounds` one after another, a pause between two.
pub fn tones(sounds: &BTreeSet<Sound>) -> Vec<(u32, u32)> {
    let mut all = Vec::new();
    for (i, sound) in sounds.iter().enumerate() {
        if i > 0 {
            all.push((0, 300));
        }
        all.extend_from_slice(sound.tones());
    }
    all
}

/// What the alerts are set to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    /// The fork's "Enable Audio Alerts".
    pub enabled: bool,
    /// The fork's boxes checked.
    pub sounds: BTreeSet<Sound>,
    /// WSJT-Z's "New" of its tab "Alerts": a station calling CQ with one of the boxes checked new
    /// on any band.
    pub new: News,
    /// WSJT-Z's "New on band": the same on this band.
    pub new_on_band: News,
    /// WSJT-Z's "Custom Alerts": parts of a callsign calling CQ (`SP`, `FVE`, `SQ9FVE`).
    pub custom: Vec<String>,
}

/// A decode as the alerts see it.
pub struct Heard<'a> {
    pub message: &'a Message,
    pub marks: &'a Marks,
    /// What is new about the sender of a CQ, or of a message that signs off with "Highlight also
    /// messages with 73 or RR73" or "Treat 73's as CQ"; nothing for any other message.
    pub news: &'a [Kind],
    pub to_me: bool,
    /// The station in DX Call and its square.
    pub dx_call: Option<&'a str>,
    pub dx_grid: Option<&'a str>,
}

impl Alerts {
    /// The fork's sounds for a decode, when "Enable Audio Alerts" is on.
    pub fn sounds(&self, h: &Heard) -> BTreeSet<Sound> {
        let mut all = BTreeSet::new();
        if !self.enabled {
            return all;
        }
        if h.to_me {
            all.insert(Sound::MyCall);
        }
        let from_dx = h
            .dx_call
            .is_some_and(|dx| same_station(h.message.from(), dx));
        let square = match h.message {
            Message::Cq { grid, .. } => *grid,
            Message::To {
                exchange: crate::message::Exchange::Call(grid),
                ..
            } => *grid,
            _ => None,
        };
        let dx_square = h
            .dx_grid
            .zip(square)
            .is_some_and(|(dx, g)| dx.len() >= 4 && g.square().eq_ignore_ascii_case(&dx[..4]));
        if from_dx || dx_square {
            all.insert(Sound::DxCall);
        }
        if !h.marks.wanted.is_empty() {
            all.insert(Sound::Wanted);
        }
        all.extend(h.news.iter().filter_map(|k| Sound::of_new(*k)));
        if matches!(h.message, Message::Cq { .. }) {
            all.insert(Sound::Cq);
        }
        all.retain(|s| self.sounds.contains(s));
        all
    }

    /// Whether WSJT-Z's alerts take a CQ (or a 73 with "Treat 73's as CQ") from `call`, whose
    /// news are `news`: one of its parts of a callsign, or a box checked of what is new.
    pub fn wsjtz(&self, call: &str, news: &[Kind]) -> bool {
        let call = call.to_ascii_uppercase();
        let custom = self
            .custom
            .iter()
            .any(|part| !part.is_empty() && call.contains(&part.to_ascii_uppercase()));
        let boxes = self.new.boxes(false).into_iter();
        let new = boxes
            .chain(self.new_on_band.boxes(true))
            .any(|(on, kind)| on && news.contains(&kind));
        custom || new
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::highlight::Wanted;

    fn heard<'a>(message: &'a Message, marks: &'a Marks, news: &'a [Kind]) -> Heard<'a> {
        Heard {
            message,
            marks,
            news,
            to_me: false,
            dx_call: None,
            dx_grid: None,
        }
    }

    /// The fork's boxes: what each sounds for, and nothing while "Enable Audio Alerts" is off.
    #[test]
    fn the_forks_boxes_sound_for_what_they_name() {
        let all = Alerts {
            enabled: true,
            sounds: Sound::NEW.into_iter().chain(Sound::OTHERS).collect(),
            ..Alerts::default()
        };
        let cq = Message::parse("CQ K1ABC FN42").unwrap();
        let marks = Marks::default();
        let news = [Kind::Dxcc, Kind::DxccBand, Kind::Call, Kind::GridBand];
        let got = all.sounds(&heard(&cq, &marks, &news));
        let want = [Sound::Dxcc, Sound::DxccBand, Sound::GridBand, Sound::Cq];
        assert_eq!(got, want.into_iter().collect());
        // To me, from DX Call, painted.
        let reply = Message::parse("UR3PKI K1ABC -10").unwrap();
        let painted = Marks {
            wanted: vec![("K1ABC".into(), Wanted::Orange)],
            ..Marks::default()
        };
        let h = Heard {
            to_me: true,
            dx_call: Some("K1ABC"),
            ..heard(&reply, &painted, &[])
        };
        let want = [Sound::MyCall, Sound::DxCall, Sound::Wanted];
        assert_eq!(all.sounds(&h), want.into_iter().collect());
        // DX Grid in a message from another.
        let grid = Message::parse("W9XYZ W1AW FN42").unwrap();
        let h = Heard {
            dx_grid: Some("FN42mn"),
            ..heard(&grid, &marks, &[])
        };
        assert_eq!(all.sounds(&h), [Sound::DxCall].into_iter().collect());
        // Only the boxes checked; none with the alerts off.
        let some = Alerts {
            sounds: [Sound::Cq].into_iter().collect(),
            ..all.clone()
        };
        assert_eq!(some.sounds(&heard(&cq, &marks, &news)).len(), 1);
        let off = Alerts {
            enabled: false,
            ..all
        };
        assert!(off.sounds(&heard(&cq, &marks, &news)).is_empty());
    }

    /// Each of the fork's boxes of what is new sounds for its own news and for no other.
    #[test]
    fn every_box_of_what_is_new_sounds_for_its_news() {
        let boxes = [
            (Kind::Continent, Sound::Continent),
            (Kind::ContinentBand, Sound::ContinentBand),
            (Kind::Dxcc, Sound::Dxcc),
            (Kind::DxccBand, Sound::DxccBand),
            (Kind::CqZone, Sound::CqZone),
            (Kind::CqZoneBand, Sound::CqZoneBand),
            (Kind::ItuZone, Sound::ItuZone),
            (Kind::ItuZoneBand, Sound::ItuZoneBand),
            (Kind::Grid, Sound::Grid),
            (Kind::GridBand, Sound::GridBand),
        ];
        assert_eq!(boxes.map(|(_, sound)| sound), Sound::NEW);
        let all = Alerts {
            enabled: true,
            sounds: Sound::NEW.into_iter().collect(),
            ..Alerts::default()
        };
        let reply = Message::parse("UR3PKI K1ABC -10").unwrap();
        let marks = Marks::default();
        for (kind, sound) in boxes {
            let got = all.sounds(&heard(&reply, &marks, &[kind]));
            assert_eq!(got, [sound].into_iter().collect(), "{kind:?}");
        }
        // A new callsign has no box in the fork.
        let calls = [Kind::Call, Kind::CallBand];
        assert!(all.sounds(&heard(&reply, &marks, &calls)).is_empty());
    }

    /// "DX Call or DX Grid in message": DX Grid sounds for its own square, a CQ's as well, and
    /// for no other; fewer than four characters name no square.
    #[test]
    fn dx_grid_sounds_for_its_own_square_alone() {
        let all = Alerts {
            enabled: true,
            sounds: [Sound::DxCall].into_iter().collect(),
            ..Alerts::default()
        };
        let marks = Marks::default();
        let sounds = |text: &str, dx_grid: &str| {
            let message = Message::parse(text).unwrap();
            let h = Heard {
                dx_grid: Some(dx_grid),
                ..heard(&message, &marks, &[])
            };
            all.sounds(&h)
        };
        assert_eq!(
            sounds("CQ K1ABC FN42", "fn42"),
            [Sound::DxCall].into_iter().collect()
        );
        assert!(sounds("CQ K1ABC EM10", "FN42").is_empty());
        assert!(sounds("W9XYZ W1AW EM10", "FN42").is_empty());
        assert!(sounds("CQ K1ABC FN42", "FN").is_empty());
    }

    /// WSJT-Z's alerts: what is new, and its parts of callsigns.
    #[test]
    fn wsjt_zs_alerts_take_what_is_new_and_custom_parts() {
        let mut a = Alerts::default();
        assert!(!a.wsjtz("K1ABC", &[Kind::Call, Kind::Dxcc]));
        a.new.dxcc = true;
        assert!(a.wsjtz("K1ABC", &[Kind::Dxcc]));
        assert!(!a.wsjtz("K1ABC", &[Kind::DxccBand]));
        a.new_on_band.call = true;
        assert!(a.wsjtz("K1ABC", &[Kind::CallBand]));
        let custom = Alerts {
            custom: vec!["fve".into(), "SP".into()],
            ..Alerts::default()
        };
        assert!(custom.wsjtz("SQ9FVE", &[]) && custom.wsjtz("SP1ABC", &[]));
        assert!(!custom.wsjtz("K1ABC", &[]));
    }

    #[test]
    fn a_periods_sounds_play_in_order_with_a_pause_between() {
        let sounds: BTreeSet<Sound> = [Sound::Cq, Sound::MyCall].into_iter().collect();
        let t = tones(&sounds);
        assert_eq!(t[..5], *Sound::MyCall.tones());
        assert_eq!(t[5], (0, 300));
        assert_eq!(t[6..], *Sound::Cq.tones());
    }
}
