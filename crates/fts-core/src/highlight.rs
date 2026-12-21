// SPDX-License-Identifier: GPL-3.0-only
//! WSJT-X's decode highlighting: the kinds of decode its "Colors" tab colours, in the order of
//! priority the operator gives them, the two lists it resets to
//! (`models/DecodeHighlightingModel.cpp`), and the colours a line gets from them (`set_colours`
//! in `widgets/displaytext.cpp`). What a decode is, a CQ or a new continent, the marks find
//! ([`crate::marks`]).

use serde::{Deserialize, Serialize};

/// A kind of decode WSJT-X colours, by its name in the list. WSJT-X's "LoTW User" is left
/// out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// "CQ in message": a CQ or a QRZ, and with "Highlight also messages with 73 or RR73" a
    /// message that signs off.
    Cq,
    /// "My Call in message": a message to this station.
    MyCall,
    /// "Transmitted message": this station's own, and a decode of a message from its callsign.
    Tx,
    /// "New DXCC".
    Dxcc,
    /// "New DXCC on Band".
    DxccBand,
    Grid,
    GridBand,
    Call,
    CallBand,
    Continent,
    ContinentBand,
    CqZone,
    CqZoneBand,
    ItuZone,
    ItuZoneBand,
}

/// A colour: red, green, blue.
pub type Rgb = [u8; 3];

/// A line of WSJT-X's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub kind: Kind,
    pub enabled: bool,
    /// Unset, the colour is left to the items below, and after them to the window's own.
    pub foreground: Option<Rgb>,
    pub background: Option<Rgb>,
}

/// The colours of a line, each unset where no enabled item that applies to it sets it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Colours {
    pub foreground: Option<Rgb>,
    pub background: Option<Rgb>,
}

/// WSJT-X's "Decode Highlighting" and the boxes under it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Highlighting {
    /// Highest priority first.
    pub items: Vec<Item>,
    /// "Only grid Fields sought": a grid is new only in a field not worked yet.
    pub only_fields: bool,
    /// "Include extra WAE entities": DARC's own WAE entities count apart from the DXCC entities
    /// they lie in, Sicily apart from Italy.
    pub wae: bool,
    /// "Highlight also messages with 73 or RR73".
    pub also_73: bool,
    /// "Highlight by Mode": new in this mode, rather than in any.
    pub by_mode: bool,
    /// The fork's "Highlight orange:" and "Highlight blue:" (from WSJT-X improved): their boxes
    /// and lists ([`Wanted`]).
    pub orange: bool,
    pub orange_list: String,
    pub blue: bool,
    pub blue_list: String,
}

impl Default for Highlighting {
    /// As WSJT-X starts: Default 1, and only "Highlight also messages with 73 or RR73" checked.
    fn default() -> Self {
        Highlighting {
            items: default_1(),
            only_fields: false,
            wae: false,
            also_73: true,
            by_mode: false,
            orange: false,
            orange_list: String::new(),
            blue: false,
            blue_list: String::new(),
        }
    }
}

/// A word of a message the fork's "Highlight orange:" or "Highlight blue:" paints, white on its
/// colour (`MainWindow::readFromStdout` of WSJT-X improved): the sender's callsign, its square, or
/// the target of a CQ. A list names a callsign with a comma after it (`K1ABC,`), a prefix of two or
/// three characters with a semicolon (`SP;`, `HB9;`), a square by itself (`FN42`), and a CQ's
/// target between commas (`,EU,`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wanted {
    Orange,
    Blue,
}

impl Wanted {
    /// The colour of the word's background, with white on it.
    pub fn background(self) -> Rgb {
        match self {
            Wanted::Orange => [225, 75, 0],
            Wanted::Blue => [0, 100, 255],
        }
    }
}

impl Highlighting {
    /// The words of a message from `call`, with `grid` and, for a CQ, `cq_to`, that the lists
    /// paint. Blue over orange, as WSJT-X improved paints blue after it.
    pub fn wanted(
        &self,
        call: &str,
        grid: Option<&str>,
        cq_to: Option<&str>,
    ) -> Vec<(String, Wanted)> {
        let mut words: Vec<(String, Wanted)> = Vec::new();
        let lists = [
            (self.orange, &self.orange_list, Wanted::Orange),
            (self.blue, &self.blue_list, Wanted::Blue),
        ];
        for (on, list, colour) in lists {
            if !on || list.trim().is_empty() {
                continue;
            }
            let list = list.to_ascii_uppercase();
            let mut paint = |word: &str| {
                words.retain(|(w, _)| w != word);
                words.push((word.to_string(), colour));
            };
            let prefix = |n: usize| {
                call.get(..n)
                    .is_some_and(|p| list.contains(&format!("{p};")))
            };
            if call.len() > 2 && (list.contains(&format!("{call},")) || prefix(3) || prefix(2)) {
                paint(call);
            }
            if let Some(grid) = grid.filter(|g| g.len() > 3 && list.contains(*g)) {
                paint(grid);
            }
            let between = format!(",{list}");
            if let Some(to) = cq_to.filter(|to| between.contains(&format!(",{to},"))) {
                paint(to);
            }
        }
        words
    }
}

const fn item(kind: Kind, enabled: bool, foreground: Option<Rgb>, background: Option<Rgb>) -> Item {
    Item {
        kind,
        enabled,
        foreground,
        background,
    }
}

/// "Reset Highlighting to Default 1": WSJT-X's own colours and order, and what "Reset this item
/// to defaults" gives an item.
pub fn default_1() -> Vec<Item> {
    use Kind::*;
    vec![
        item(MyCall, true, None, Some([0xff, 0x66, 0x66])),
        item(Continent, true, None, Some([0xff, 0x00, 0x63])),
        item(ContinentBand, true, None, Some([0xff, 0x99, 0xc2])),
        item(CqZone, true, None, Some([0xff, 0xbf, 0x00])),
        item(CqZoneBand, true, None, Some([0xff, 0xe4, 0x99])),
        item(ItuZone, false, None, Some([0xa6, 0xff, 0x00])),
        item(ItuZoneBand, false, None, Some([0xdd, 0xff, 0x99])),
        item(Dxcc, true, None, Some([0xff, 0x00, 0xff])),
        item(DxccBand, true, None, Some([0xff, 0xaa, 0xff])),
        item(Grid, false, None, Some([0xff, 0x80, 0x00])),
        item(GridBand, false, None, Some([0xff, 0xcc, 0x99])),
        item(Call, false, None, Some([0x00, 0xff, 0xff])),
        item(CallBand, false, None, Some([0x99, 0xff, 0xff])),
        item(Cq, true, None, Some([0x66, 0xff, 0x66])),
        item(Tx, true, None, Some([0xff, 0xff, 0x00])),
    ]
}

/// "Reset Highlighting to Default 2": dark red on pastels.
pub fn default_2() -> Vec<Item> {
    use Kind::*;
    const RED: Option<Rgb> = Some([0xaa, 0x00, 0x00]);
    vec![
        item(MyCall, true, RED, Some([0x00, 0xff, 0xff])),
        item(Continent, true, RED, Some([0xff, 0x50, 0xff])),
        item(ContinentBand, true, RED, Some([0xff, 0x82, 0xff])),
        item(Dxcc, true, RED, Some([0xff, 0xff, 0x00])),
        item(DxccBand, true, RED, Some([0xff, 0xff, 0x9b])),
        item(CqZone, true, RED, Some([0xaa, 0xaa, 0x00])),
        item(CqZoneBand, true, RED, Some([0xaa, 0xaa, 0x7f])),
        item(ItuZone, true, RED, Some([0x37, 0xbd, 0xff])),
        item(ItuZoneBand, true, RED, Some([0x91, 0xde, 0xff])),
        item(Grid, true, RED, Some([0xff, 0xa8, 0x80])),
        item(GridBand, true, RED, Some([0xff, 0xcd, 0x9b])),
        item(Call, true, RED, Some([0x64, 0xff, 0x64])),
        item(CallBand, true, RED, Some([0xb4, 0xff, 0xb4])),
        item(Cq, true, RED, Some([0xc3, 0xc3, 0xc3])),
        item(Tx, true, Some([0, 0, 0]), Some([0xff, 0xa5, 0xc6])),
    ]
}

impl Highlighting {
    /// Every kind once, as WSJT-X's list has it: a kind given twice keeps its first place, and
    /// one missing goes to the end as Default 1 has it. A list from an older settings file, or
    /// one written by hand, is then whole.
    pub fn tidy(&mut self) {
        let mut seen = Vec::new();
        self.items.retain(|i| {
            let first = !seen.contains(&i.kind);
            seen.push(i.kind);
            first
        });
        let missing: Vec<Item> = default_1()
            .into_iter()
            .filter(|d| !seen.contains(&d.kind))
            .collect();
        self.items.extend(missing);
    }

    /// `colours` with what `kinds` give a line: for the background and the foreground apart,
    /// the colour of the enabled item of highest priority among them that sets it
    /// (`set_colours`). Returns the kind of the enabled item of highest priority among them.
    pub fn paint(&self, kinds: &[Kind], colours: &mut Colours) -> Option<Kind> {
        let mut top = None;
        for item in self.items.iter().rev() {
            if item.enabled && kinds.contains(&item.kind) {
                if item.background.is_some() {
                    colours.background = item.background;
                }
                if item.foreground.is_some() {
                    colours.foreground = item.foreground;
                }
                top = Some(item.kind);
            }
        }
        top
    }

    /// The colours of this station's own transmission (`displayTransmittedText`).
    pub fn transmitted(&self) -> Colours {
        let mut colours = Colours::default();
        self.paint(&[Kind::Tx], &mut colours);
        colours
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fork's "Highlight orange:" and "Highlight blue:", as WSJT-X improved reads its lists.
    #[test]
    fn the_lists_paint_callsigns_prefixes_squares_and_targets() {
        let h = Highlighting {
            orange: true,
            orange_list: "k1abc,HB9;FN31,EU,".into(),
            blue: true,
            blue_list: "W9XYZ,EN52,K1ABC,".into(),
            ..Highlighting::default()
        };
        use Wanted::*;
        let w = |call, grid, to| h.wanted(call, grid, to);
        assert_eq!(w("HB9ABC", Some("JN47"), None), [("HB9ABC".into(), Orange)]);
        assert_eq!(w("W1AW", Some("FN31"), None), [("FN31".into(), Orange)]);
        assert_eq!(w("DL1ABC", None, Some("EU")), [("EU".into(), Orange)]);
        // Blue over orange.
        assert_eq!(w("K1ABC", Some("FN42"), None), [("K1ABC".into(), Blue)]);
        assert_eq!(w("W9XYZ", Some("EN52"), None).len(), 2);
        // A callsign whole, with its comma: not one that begins with it.
        assert!(w("K1ABCD", None, None).is_empty());
        // A list unchecked paints nothing.
        let off = Highlighting {
            orange: false,
            ..h.clone()
        };
        assert_eq!(off.wanted("HB9ABC", None, None), []);
    }

    #[test]
    fn the_two_defaults_list_every_kind_once() {
        for list in [default_1(), default_2()] {
            let mut h = Highlighting {
                items: list.clone(),
                ..Highlighting::default()
            };
            h.tidy();
            assert_eq!(h.items, list);
        }
        assert_eq!(default_1()[0].kind, Kind::MyCall);
        assert_eq!(default_1()[13].kind, Kind::Cq);
        assert_eq!(default_2()[3].kind, Kind::Dxcc);
    }

    #[test]
    fn a_list_comes_back_whole() {
        let mut h = Highlighting {
            items: vec![
                item(Kind::Cq, false, None, None),
                item(Kind::Tx, true, None, None),
                item(Kind::Cq, true, None, None),
            ],
            ..Highlighting::default()
        };
        h.tidy();
        assert_eq!(h.items.len(), 15);
        assert_eq!(
            &h.items[..2],
            &[
                item(Kind::Cq, false, None, None),
                item(Kind::Tx, true, None, None)
            ]
        );
        assert_eq!(h.items[2], default_1()[0]);
    }

    #[test]
    fn each_colour_comes_from_the_first_item_that_sets_it() {
        let mut h = Highlighting::default();
        let cq = [Kind::Dxcc, Kind::DxccBand, Kind::Cq];
        let mut c = Colours::default();
        // New DXCC is above New DXCC on Band and CQ: magenta.
        assert_eq!(h.paint(&cq, &mut c), Some(Kind::Dxcc));
        assert_eq!(c.background, Some([0xff, 0x00, 0xff]));
        assert_eq!(c.foreground, None);
        // Disabled, it leaves the line to the next one down.
        h.items[7].enabled = false;
        let mut c = Colours::default();
        assert_eq!(h.paint(&cq, &mut c), Some(Kind::DxccBand));
        assert_eq!(c.background, Some([0xff, 0xaa, 0xff]));
        // With no background of its own, an item takes the top place and leaves the background
        // to those below it; its foreground is the line's.
        h.items[8].background = None;
        h.items[8].foreground = Some([1, 2, 3]);
        let mut c = Colours::default();
        assert_eq!(h.paint(&cq, &mut c), Some(Kind::DxccBand));
        assert_eq!(
            c,
            Colours {
                foreground: Some([1, 2, 3]),
                background: Some([0x66, 0xff, 0x66])
            }
        );
        // Nothing enabled applies: the colours are left as they were.
        let mut c = Colours::default();
        assert_eq!(h.paint(&[Kind::Grid], &mut c), None);
        assert_eq!(c, Colours::default());
        assert_eq!(h.transmitted().background, Some([0xff, 0xff, 0x00]));
    }

    #[test]
    fn the_settings_keep_the_list() {
        let h = Highlighting {
            items: default_2(),
            by_mode: true,
            ..Highlighting::default()
        };
        let json = serde_json::to_string(&h).unwrap();
        assert!(json.contains(
            r#"{"kind":"my_call","enabled":true,"foreground":[170,0,0],"background":[0,255,255]}"#
        ));
        assert_eq!(serde_json::from_str::<Highlighting>(&json).unwrap(), h);
        // A settings file from before the list: WSJT-X's defaults.
        assert_eq!(
            serde_json::from_str::<Highlighting>("{}").unwrap(),
            Highlighting::default()
        );
    }
}
