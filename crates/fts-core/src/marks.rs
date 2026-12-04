// SPDX-License-Identifier: GPL-3.0-only
//! What the log, `cty.dat`, the country filter and the ignore list say about the station that sent
//! a message.
//!
//! The same marks colour a decode on the screen (a new country, a new square, worked before: the
//! marks JTDX shows) and weigh in the automaton's choice of whom to answer and whom to call.

use crate::Mode;
use crate::adif::Worked;
use crate::cty::{Continent, Cty};
use crate::filter::CountryFilter;
use crate::grid::{Grid, path};
use crate::ignore::IgnoreList;
use crate::message::{Exchange, Message};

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
        let mode = self.mode.name();
        Marks {
            new_entity: entity
                .as_deref()
                .is_some_and(|e| !self.worked.entity(e, self.band, mode)),
            new_square: grid.is_some_and(|g| !self.worked.square(g, self.band, mode)),
            worked: self.worked.call(call, self.band, mode),
            km: grid
                .zip(self.my_grid)
                .map(|(theirs, mine)| path(mine, theirs).km),
            hidden: self.filter.hides(entity.as_deref()),
            ignored: self.ignored.contains(call),
            cq_elsewhere: cq_to.is_some_and(|to| self.elsewhere(to, place.map(|p| p.continent))),
            entity,
        }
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
    use crate::message::tests::over_the_air;

    #[test]
    fn a_station_is_marked_by_the_log_the_country_list_and_the_filter() {
        let cty = Cty::parse(EXCERPT).unwrap();
        let log = "<call:5>K1ABC <gridsquare:4>FN42 <mode:3>FT8 <band:3>20m <eor>";
        let worked = Worked::from_log(log, &cty);
        let filter = CountryFilter::new(FilterMode::Hide, ["JA"]);
        let ignored = IgnoreList::new(["W1AW"]);
        let marker = Marker {
            cty: &cty,
            worked: &worked,
            filter: &filter,
            ignored: &ignored,
            my_call: "UR3PKI",
            my_grid: Grid::parse("KN29"),
            band: "20m",
            mode: Mode::Ft8,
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
        let marker = Marker {
            cty: &cty,
            worked: &worked,
            filter: &filter,
            ignored: &ignored,
            my_call: "UR3PKI",
            my_grid: None,
            band: "20m",
            mode: Mode::Ft8,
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
}
