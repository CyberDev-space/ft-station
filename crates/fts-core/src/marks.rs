// SPDX-License-Identifier: GPL-3.0-only
//! What the log, `cty.dat`, the country filter and the ignore list say about the station that sent
//! a message.
//!
//! The same marks colour a decode on the screen (a new country, a new square, worked before: the
//! marks JTDX shows; the colours of WSJT-X's "Colors" tab) and weigh in the automaton's choice of
//! whom to answer and whom to call.

use crate::Mode;
use crate::adif::{On, Worked};
use crate::cty::{Continent, Cty, Place};
use crate::filter::CountryFilter;
use crate::grid::{Grid, path};
use crate::highlight::{Colours, Highlighting, Kind};
use crate::ignore::IgnoreList;
use crate::message::{Exchange, Message, same_station};

/// The marks of one decode.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Marks {
    /// The DXCC entity of the sender, by primary prefix, when `cty.dat` places it.
    pub entity: Option<String>,
    /// No QSO with the entity on this band in this mode.
    pub new_entity: bool,
    /// The message carries a square with no QSO on this band in this mode.
    pub new_square: bool,
    /// The sender was worked on this band in this mode.
    pub worked: bool,
    /// Kilometres to the square the message carries, when both squares are known.
    pub km: Option<f64>,
    /// The country filter hides the sender.
    pub hidden: bool,
    /// The sender is on the ignore list (WSJT-Z's "Ignored stations"): Band Activity shows it only
    /// when it calls me, and the automaton starts nothing with it.
    pub ignored: bool,
    /// A CQ meant for others: `CQ DX` from my own continent, a CQ to another continent, a CQ
    /// asking to be answered on another frequency (`CQ 290`).
    pub cq_elsewhere: bool,
    /// The colours of WSJT-X's "Colors" tab.
    pub colours: Colours,
    /// What WSJT-X writes after a CQ in place of the country when a new continent or zone
    /// coloured it: `EU`, `CQ Zone 14`, `ITU Zone 28`; and with "Include extra WAE entities" a
    /// WAE entity's own prefix (`IT9`).
    pub note: Option<String>,
}

/// Everything the marks are made of.
#[derive(Clone, Copy, Debug)]
pub struct Marker<'a> {
    pub cty: &'a Cty,
    pub worked: &'a Worked,
    pub filter: &'a CountryFilter,
    pub ignored: &'a IgnoreList,
    pub my_call: &'a str,
    pub my_grid: Option<Grid>,
    /// The band and mode the station works now: `20m`, FT8.
    pub band: &'a str,
    pub mode: Mode,
    pub highlighting: &'a Highlighting,
}

impl Marker<'_> {
    pub fn marks(&self, message: &Message) -> Marks {
        let (call, grid, cq_to) = match message {
            Message::Cq { from, to, grid } => (from, *grid, to.as_deref()),
            Message::To {
                from,
                exchange: Exchange::Call(grid),
                ..
            } => (from, *grid, None),
            Message::To { from, .. } | Message::DxPedition { from, .. } => (from, None, None),
        };
        let place = self.cty.lookup(call);
        let entity = place.as_ref().map(|p| p.entity.primary_prefix.clone());
        let here = On::band_mode(self.band, self.mode.name());
        let (colours, note) = self.colours(message, call, grid, place);
        Marks {
            new_entity: entity
                .as_deref()
                .is_some_and(|e| !self.worked.entity(e, here)),
            new_square: grid.is_some_and(|g| !self.worked.square(g, here)),
            worked: self.worked.call(call, here),
            km: grid
                .zip(self.my_grid)
                .map(|(theirs, mine)| path(mine, theirs).km),
            hidden: self.filter.hides(entity.as_deref()),
            ignored: self.ignored.contains(call),
            cq_elsewhere: cq_to.is_some_and(|to| self.elsewhere(to, place.map(|p| p.continent))),
            entity,
            colours,
            note,
        }
    }

    /// WSJT-X's colours for a decode (`DisplayText::displayDecodedText`): a CQ, or with "Highlight
    /// also messages with 73 or RR73" a message that signs off, by what is new about its sender;
    /// over that a message to this station, or one from its callsign.
    fn colours(
        &self,
        message: &Message,
        call: &str,
        grid: Option<Grid>,
        place: Option<Place>,
    ) -> (Colours, Option<String>) {
        let h = self.highlighting;
        let mut colours = Colours::default();
        let mut note = None;
        let signs_off = message
            .exchanges()
            .iter()
            .any(|(.., e)| matches!(e, Exchange::Rr73 | Exchange::SeventyThree));
        if matches!(message, Message::Cq { .. }) || (signs_off && h.also_73) {
            let mut kinds = self.news(call, grid, place);
            kinds.push(Kind::Cq);
            let top = h.paint(&kinds, &mut colours);
            note = place.and_then(|p| match top {
                Some(Kind::Continent | Kind::ContinentBand) => Some(p.continent.code().into()),
                Some(Kind::CqZone | Kind::CqZoneBand) => Some(format!("CQ Zone {}", p.cq_zone)),
                Some(Kind::ItuZone | Kind::ItuZoneBand) => Some(format!("ITU Zone {}", p.itu_zone)),
                _ if h.wae && p.listed.wae_only => Some(p.listed.primary_prefix.clone()),
                _ => None,
            });
        }
        if !self.my_call.is_empty() {
            if message.is_to(self.my_call) {
                h.paint(&[Kind::MyCall], &mut colours);
            } else if same_station(message.from(), self.my_call) {
                h.paint(&[Kind::Tx], &mut colours);
            }
        }
        (colours, note)
    }

    /// What is new about the station `call` at `grid` (`DisplayText::appendWorkedB4`), on any band
    /// and on this one: in this mode with "Highlight by Mode", else in any. An entity `cty.dat`
    /// does not know is not new, nor its continent and zones, nor a grid not given.
    fn news(&self, call: &str, grid: Option<Grid>, place: Option<Place>) -> Vec<Kind> {
        let h = self.highlighting;
        let w = self.worked;
        let mode = h.by_mode.then(|| self.mode.name());
        let anywhere = On { band: None, mode };
        // WSJT-X looks on any band when the dial is on none.
        let here = On {
            band: Some(self.band).filter(|b| !b.is_empty()),
            mode,
        };
        let mut new = Vec::new();
        let mut check = |worked: &dyn Fn(On) -> bool, kind: Kind, on_band: Kind| {
            if !worked(anywhere) {
                new.push(kind);
            }
            if !worked(here) {
                new.push(on_band);
            }
        };
        if let Some(p) = place {
            let entity = |on: On| match h.wae {
                true => w.listed(&p.listed.primary_prefix, on),
                false => w.entity(&p.entity.primary_prefix, on),
            };
            check(&entity, Kind::Dxcc, Kind::DxccBand);
            check(
                &|on| w.continent(p.continent, on),
                Kind::Continent,
                Kind::ContinentBand,
            );
            check(
                &|on| w.cq_zone(p.cq_zone, on),
                Kind::CqZone,
                Kind::CqZoneBand,
            );
            check(
                &|on| w.itu_zone(p.itu_zone, on),
                Kind::ItuZone,
                Kind::ItuZoneBand,
            );
        }
        if let Some(g) = grid {
            let grid = |on: On| match h.only_fields {
                true => w.field(g, on),
                false => w.square(g, on),
            };
            check(&grid, Kind::Grid, Kind::GridBand);
        }
        check(&|on| w.call(call, on), Kind::Call, Kind::CallBand);
        new
    }

    /// Whether a CQ to `to` from a station on `theirs` leaves me out.
    fn elsewhere(&self, to: &str, theirs: Option<Continent>) -> bool {
        let mine = self.cty.lookup(self.my_call).map(|p| p.continent);
        if to.bytes().all(|b| b.is_ascii_digit()) {
            return true;
        }
        if to == "DX" {
            return mine.is_some() && mine == theirs;
        }
        match Continent::from_code(to) {
            Some(wanted) => mine != Some(wanted),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cty::tests::EXCERPT;
    use crate::filter::FilterMode;
    use crate::highlight::Rgb;
    use crate::message::tests::over_the_air;

    #[test]
    fn a_station_is_marked_by_the_log_the_country_list_and_the_filter() {
        let cty = Cty::parse(EXCERPT).unwrap();
        let log = "<call:5>K1ABC <gridsquare:4>FN42 <mode:3>FT8 <band:3>20m <eor>";
        let worked = Worked::from_log(log, &cty);
        let filter = CountryFilter::new(FilterMode::Hide, ["JA"]);
        let ignored = IgnoreList::new(["W1AW"]);
        let highlighting = Highlighting::default();
        let marker = Marker {
            cty: &cty,
            worked: &worked,
            filter: &filter,
            ignored: &ignored,
            my_call: "UR3PKI",
            my_grid: Grid::parse("KN29"),
            band: "20m",
            mode: Mode::Ft8,
            highlighting: &highlighting,
        };
        let m = marker.marks(&over_the_air("CQ K1ABC FN42").unwrap());
        assert_eq!(m.entity.as_deref(), Some("K"));
        assert!(m.worked && !m.new_entity && !m.new_square && !m.hidden && !m.cq_elsewhere);
        assert!(!m.ignored);
        assert_eq!(m.km.map(f64::round), Some(6953.0));
        // Another US station in another square: the country is not new, the square is.
        let m = marker.marks(&over_the_air("CQ W1AW FN31").unwrap());
        assert!(!m.worked && !m.new_entity && m.new_square);
        // W1AW is ignored, from whatever place it calls.
        assert!(m.ignored);
        assert!(marker.marks(&over_the_air("CQ VE3/W1AW").unwrap()).ignored);
        // Japan: new, and hidden.
        let m = marker.marks(&over_the_air("UR3PKI JA1XYZ PM95").unwrap());
        assert!(m.new_entity && m.new_square && m.hidden);
        // No square, no distance.
        let m = marker.marks(&over_the_air("UR3PKI JA1XYZ -10").unwrap());
        assert!(m.km.is_none() && !m.new_square);
        // Worked on 20 m, not on 40 m.
        let m = Marker {
            band: "40m",
            ..marker
        }
        .marks(&over_the_air("CQ K1ABC FN42").unwrap());
        assert!(!m.worked && m.new_entity);
    }

    #[test]
    fn a_cq_for_others_is_marked() {
        let cty = Cty::parse(EXCERPT).unwrap();
        let (worked, filter) = (Worked::default(), CountryFilter::default());
        let ignored = IgnoreList::default();
        let highlighting = Highlighting::default();
        let marker = Marker {
            cty: &cty,
            worked: &worked,
            filter: &filter,
            ignored: &ignored,
            my_call: "UR3PKI",
            my_grid: None,
            band: "20m",
            mode: Mode::Ft8,
            highlighting: &highlighting,
        };
        let elsewhere = |text: &str| marker.marks(&over_the_air(text).unwrap()).cq_elsewhere;
        // DX from Europe is not for a European; from North America it is.
        assert!(elsewhere("CQ DX DL1ABC JO62"));
        assert!(!elsewhere("CQ DX K1ABC FN42"));
        assert!(!elsewhere("CQ EU K1ABC FN42"));
        assert!(elsewhere("CQ NA DL1ABC JO62"));
        assert!(elsewhere("CQ 290 K1ABC FN42"));
        assert!(!elsewhere("CQ POTA K1ABC FN42"));
        assert!(!elsewhere("CQ K1ABC FN42"));
    }

    const CQ: Option<Rgb> = Some([0x66, 0xff, 0x66]);
    const MY_CALL: Option<Rgb> = Some([0xff, 0x66, 0x66]);
    const TX: Option<Rgb> = Some([0xff, 0xff, 0x00]);
    const CONTINENT: Option<Rgb> = Some([0xff, 0x00, 0x63]);
    const CONTINENT_BAND: Option<Rgb> = Some([0xff, 0x99, 0xc2]);
    const CQ_ZONE: Option<Rgb> = Some([0xff, 0xbf, 0x00]);
    const DXCC: Option<Rgb> = Some([0xff, 0x00, 0xff]);
    const GRID: Option<Rgb> = Some([0xff, 0x80, 0x00]);

    /// The background and the note WSJT-X gives `text` heard on `band` in FT8, the log `log`.
    fn lit(log: &str, h: &Highlighting, band: &str, text: &str) -> (Option<Rgb>, Option<String>) {
        let cty = Cty::parse(EXCERPT).unwrap();
        let worked = Worked::from_log(log, &cty);
        let (filter, ignored) = (CountryFilter::default(), IgnoreList::default());
        let marker = Marker {
            cty: &cty,
            worked: &worked,
            filter: &filter,
            ignored: &ignored,
            my_call: "UR3PKI",
            my_grid: None,
            band,
            mode: Mode::Ft8,
            highlighting: h,
        };
        let m = marker.marks(&over_the_air(text).unwrap());
        (m.colours.background, m.note)
    }

    /// The US and Japan on 20 m, the US in FT8 and Japan in FT4; Germany on 40 m in FT8.
    const LOG: &str = "<call:5>K1ABC <gridsquare:4>FN42 <mode:3>FT8 <band:3>20m <eor>\
                       <call:6>JA1XYZ <gridsquare:4>PM95 <mode:3>FT4 <band:3>20m <eor>\
                       <call:6>DL1ABC <gridsquare:4>JO62 <mode:3>FT8 <band:3>40m <eor>";

    #[test]
    fn a_cq_is_coloured_by_what_is_new_about_its_sender() {
        let h = Highlighting::default();
        let lit = |band, text| lit(LOG, &h, band, text);
        // Worked before: green, as any CQ. A new call and a new grid are off in Default 1.
        assert_eq!(lit("20m", "CQ K1ABC FN42"), (CQ, None));
        assert_eq!(lit("20m", "CQ W1AW FN31"), (CQ, None));
        // Europe was worked on 40 m, not on 20 m: the continent on the band, and its name.
        assert_eq!(
            lit("20m", "CQ DL2XYZ JO50"),
            (CONTINENT_BAND, Some("EU".into()))
        );
        assert_eq!(lit("40m", "CQ DL2XYZ JO50"), (CQ, None));
        // Spain on 40 m: Europe and CQ zone 14 were worked there, Spain was not.
        assert_eq!(lit("40m", "CQ EA1ABC IN53"), (DXCC, None));
        // Italy on 40 m: CQ zone 15 is new, above the new country.
        assert_eq!(
            lit("40m", "CQ I1ABC JN61"),
            (CQ_ZONE, Some("CQ Zone 15".into()))
        );
        // QRZ and CQ DX are CQs too.
        assert_eq!(lit("40m", "QRZ EA1ABC").0, DXCC);
        assert_eq!(lit("40m", "CQ DX EA1ABC IN53").0, DXCC);
        // Not a CQ: no colour.
        assert_eq!(lit("40m", "DL2XYZ EA1ABC -10"), (None, None));
        // On no band WSJT-X looks on any band.
        assert_eq!(lit("", "CQ DL2XYZ JO50"), (CQ, None));
    }

    #[test]
    fn the_boxes_under_the_list_change_what_is_new() {
        // "Highlight by Mode": Japan was worked in FT4 only.
        let mut h = Highlighting::default();
        assert_eq!(lit(LOG, &h, "20m", "CQ JA2ABC PM85"), (CQ, None));
        h.by_mode = true;
        assert_eq!(
            lit(LOG, &h, "20m", "CQ JA2ABC PM85"),
            (CONTINENT, Some("AS".into()))
        );
        // "Only grid Fields sought": FN31 is a new square in field FN, worked before.
        let mut h = Highlighting::default();
        h.items
            .iter_mut()
            .find(|i| i.kind == Kind::Grid)
            .unwrap()
            .enabled = true;
        assert_eq!(lit(LOG, &h, "20m", "CQ W1AW FN31").0, GRID);
        h.only_fields = true;
        assert_eq!(lit(LOG, &h, "20m", "CQ W1AW FN31").0, CQ);
        assert_eq!(lit(LOG, &h, "20m", "CQ W1AW EN31").0, GRID);
        // "Include extra WAE entities": Sicily is new when only Italy was worked.
        let italy = "<call:5>I1ABC <mode:3>FT8 <band:3>40m <eor>";
        let mut h = Highlighting::default();
        assert_eq!(lit(italy, &h, "40m", "CQ IT9ABC JM78"), (CQ, None));
        h.wae = true;
        assert_eq!(
            lit(italy, &h, "40m", "CQ IT9ABC JM78"),
            (DXCC, Some("IT9".into()))
        );
        assert_eq!(lit(italy, &h, "40m", "CQ I2ABC JN45"), (CQ, None));
        // "Highlight also messages with 73 or RR73".
        let mut h = Highlighting::default();
        assert_eq!(lit(LOG, &h, "40m", "K1ABC EA1ABC RR73").0, DXCC);
        assert_eq!(lit(LOG, &h, "40m", "K1ABC EA1ABC 73").0, DXCC);
        h.also_73 = false;
        assert_eq!(lit(LOG, &h, "40m", "K1ABC EA1ABC RR73").0, None);
    }

    #[test]
    fn my_own_call_is_coloured_over_the_rest() {
        let mut h = Highlighting::default();
        // To me: My Call, over the colours of a sign-off.
        assert_eq!(lit(LOG, &h, "20m", "UR3PKI K1ABC -10").0, MY_CALL);
        assert_eq!(lit(LOG, &h, "20m", "UR3PKI K1ABC RR73").0, MY_CALL);
        assert_eq!(lit(LOG, &h, "20m", "UR3PKI/P K1ABC -10").0, MY_CALL);
        // From my callsign: my own message, heard; the Tx colour.
        assert_eq!(lit(LOG, &h, "20m", "K1ABC UR3PKI R-10").0, TX);
        assert_eq!(lit(LOG, &h, "20m", "CQ UR3PKI KN29").0, TX);
        // A colour turned off leaves the line to what comes under it.
        h.items[0].enabled = false;
        assert_eq!(lit(LOG, &h, "20m", "UR3PKI K1ABC RR73").0, CQ);
        assert_eq!(lit(LOG, &h, "20m", "UR3PKI K1ABC -10").0, None);
    }
}
