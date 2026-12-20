//! WSJT-Z's filtering of Band Activity: its switch "Filtering" by the frequencies, "Min Signal" of
//! its tab "Others", and its tabs "Filtering" and "Prefixes" (`MainWindow::callsignFiltered` of
//! WSJT-Z's `widgets/mainwindow.cpp`). Band Activity leaves a filtered station out unless it calls
//! me, and Auto Call does not call it, as with one on the ignore list.
//!
//! WSJT-Z's continents are the country filter's here, and its "LOTW Only" is left out: the program
//! keeps no list of LoTW's users.

use mfsk_core::msg::wsjt77::Wsjt77Fields;
use serde::{Deserialize, Serialize};

use crate::cty::{Continent, Place};
use crate::highlight::Kind;
use crate::marks::{Marker, sender};
use crate::message::Message;

/// "Min Signal" at this is off: WSJT-Z's spin box goes no lower.
pub const MIN_SIGNAL_OFF: i32 = -30;

/// What WSJT-Z's filtering is set to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filtering {
    /// "Filtering": off, nothing of the rest filters.
    pub enabled: bool,
    /// "Min Signal": a station heard weaker, in dB, is filtered; [`MIN_SIGNAL_OFF`] is off.
    pub min_db: i32,
    /// "New": a station is filtered when one of the boxes checked is worked before, on any band.
    pub new: News,
    /// "New on band": the same on this band.
    pub new_on_band: News,
    /// What the prefixes of this band do.
    pub prefixes: Prefixes,
    /// One line a band: `80m:SP,GB,DE`, or `40m:+poland,+england` for a part of the name of the
    /// country.
    pub prefix_lines: Vec<String>,
    /// "Ignore CQ DX from:": a `CQ DX` from this continent is filtered.
    pub cq_dx_from: Option<Continent>,
    /// What the CQ targets listed do.
    pub cq_targets: CqTargets,
    /// The CQ targets: `NA`, `JA`, `TEST`.
    pub cq_target_list: Vec<String>,
    /// "Apply filtering to stations calling us", of WSJT-Z's settings: the automaton does not
    /// answer a station filtered that calls me. Off, it does.
    pub callers: bool,
}

impl Default for Filtering {
    /// As WSJT-Z starts: "Filtering" checked, with nothing to filter.
    fn default() -> Self {
        Filtering {
            enabled: true,
            min_db: MIN_SIGNAL_OFF,
            new: News::default(),
            new_on_band: News::default(),
            prefixes: Prefixes::Off,
            prefix_lines: Vec::new(),
            cq_dx_from: None,
            cq_targets: CqTargets::Off,
            cq_target_list: Vec::new(),
            callers: false,
        }
    }
}

/// WSJT-Z's boxes "Call", "DXCC", "Continent", "Grid", "CQ zone" and "ITU zone".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct News {
    pub call: bool,
    pub dxcc: bool,
    pub continent: bool,
    pub grid: bool,
    pub cq_zone: bool,
    pub itu_zone: bool,
}

impl News {
    /// Each box with what it is about: on any band, or with `band` on this one.
    pub fn boxes(self, band: bool) -> [(bool, Kind); 6] {
        let kinds = if band {
            [
                Kind::CallBand,
                Kind::DxccBand,
                Kind::ContinentBand,
                Kind::GridBand,
                Kind::CqZoneBand,
                Kind::ItuZoneBand,
            ]
        } else {
            [
                Kind::Call,
                Kind::Dxcc,
                Kind::Continent,
                Kind::Grid,
                Kind::CqZone,
                Kind::ItuZone,
            ]
        };
        let on = [
            self.call,
            self.dxcc,
            self.continent,
            self.grid,
            self.cq_zone,
            self.itu_zone,
        ];
        [0, 1, 2, 3, 4, 5].map(|i| (on[i], kinds[i]))
    }
}

/// WSJT-Z's "Off", "Include" and "Exclude" of the prefixes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Prefixes {
    #[default]
    Off,
    /// Only the stations the prefixes of this band name.
    Include,
    /// All but them.
    Exclude,
}

/// WSJT-Z's "Off", "Include", "Exclude", "Show only" and "Prefer" of the CQ targets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CqTargets {
    #[default]
    Off,
    /// A CQ to a target not listed is filtered.
    Include,
    /// A CQ to a target listed is filtered.
    Exclude,
    /// Only a CQ to a target listed passes: no other message, no plain CQ, no `CQ DX`.
    ShowOnly,
    /// Auto Call calls a CQ to a target listed before any other.
    Prefer,
}

/// What the filtering says of a decode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    pub filtered: bool,
    /// A CQ to a target listed, with "Prefer".
    pub preferred: bool,
}

impl Marker<'_> {
    /// What the filtering says of a decode heard at `snr` dB, by the station that sent it. A
    /// decode that names no sender is not filtered.
    pub fn filtered(&self, filtering: &Filtering, fields: &Wsjt77Fields, snr: i32) -> Verdict {
        let f = filtering;
        let Some((call, grid)) = sender(fields).filter(|_| f.enabled) else {
            return Verdict::default();
        };
        let place = self.cty.lookup(&call);
        let filtered = Verdict {
            filtered: true,
            preferred: false,
        };
        if f.min_db > MIN_SIGNAL_OFF && snr < f.min_db {
            return filtered;
        }
        let cq_to = match Message::from_fields(fields) {
            Some(Message::Cq { to, .. }) => Some(to),
            _ => None,
        };
        let (out, preferred) = f.by_target(cq_to.as_ref().map(Option::as_deref), place);
        if out {
            return filtered;
        }
        if f.new != News::default() || f.new_on_band != News::default() {
            let new = self.news(&call, grid, place);
            // A box is about something worked when what it is about is not new. A message with no
            // square says nothing of a square, as WSJT-Z finds no square in it worked.
            let worked = |(on, kind): (bool, Kind)| {
                let grid_kind = matches!(kind, Kind::Grid | Kind::GridBand);
                on && !new.contains(&kind) && (grid.is_some() || !grid_kind)
            };
            let boxes = f.new.boxes(false).into_iter();
            if boxes.chain(f.new_on_band.boxes(true)).any(worked) {
                return filtered;
            }
        }
        if f.prefixed_out(self.band, &call, place) {
            return filtered;
        }
        Verdict {
            filtered: false,
            preferred,
        }
    }
}

impl Filtering {
    /// Whether the CQ targets or "Ignore CQ DX from:" filter a message, and whether it is a CQ
    /// to a target "Prefer" puts first. `cq_to` is `None` for a message that is no CQ, and what
    /// follows the CQ for one that is.
    #[expect(
        clippy::option_option,
        reason = "no CQ, a CQ to everybody and a CQ to somebody are three things"
    )]
    fn by_target(&self, cq_to: Option<Option<&str>>, place: Option<Place>) -> (bool, bool) {
        let show_only = self.cq_targets == CqTargets::ShowOnly;
        let Some(to) = cq_to else {
            return (show_only, false);
        };
        match to {
            None => (show_only, false),
            Some("DX") => {
                let from = place.map(|p| p.continent);
                (
                    show_only || (from.is_some() && from == self.cq_dx_from),
                    false,
                )
            }
            Some(target) => {
                if self.cq_target_list.is_empty() {
                    return (false, false);
                }
                let listed = self
                    .cq_target_list
                    .iter()
                    .any(|t| t.eq_ignore_ascii_case(target));
                match self.cq_targets {
                    CqTargets::Off => (false, false),
                    CqTargets::Exclude => (listed, false),
                    CqTargets::Include | CqTargets::ShowOnly => (!listed, false),
                    CqTargets::Prefer => (false, listed),
                }
            }
        }
    }

    /// Whether the prefixes of `band` leave `call` out. A band with no line, or a line with
    /// nothing after the band, leaves nobody out.
    fn prefixed_out(&self, band: &str, call: &str, place: Option<Place>) -> bool {
        if self.prefixes == Prefixes::Off {
            return false;
        }
        let entries = self.prefix_lines.iter().find_map(|line| {
            let (b, list) = line.split_once(':')?;
            b.trim().eq_ignore_ascii_case(band).then_some(list)
        });
        let entries: Vec<&str> = entries
            .into_iter()
            .flat_map(|list| list.split(','))
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .collect();
        if entries.is_empty() {
            return false;
        }
        let call = call.to_ascii_uppercase();
        // A name by a part of it, as WSJT-Z looks in `entity_name`: of the DXCC entity, or of
        // DARC's WAE entity it lies in.
        let named = |part: &str| {
            let part = part.to_lowercase();
            place.is_some_and(|p| {
                [&p.entity.name, &p.listed.name]
                    .iter()
                    .any(|name| name.to_lowercase().contains(&part))
            })
        };
        let matches = entries.iter().any(|e| match e.strip_prefix('+') {
            Some(part) => named(part),
            None => call.starts_with(&e.to_ascii_uppercase()),
        });
        match self.prefixes {
            Prefixes::Include => !matches,
            Prefixes::Exclude => matches,
            Prefixes::Off => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mode;
    use crate::adif::Worked;
    use crate::cty::Cty;
    use crate::cty::tests::EXCERPT;
    use crate::filter::CountryFilter;
    use crate::grid::Grid;
    use crate::highlight::Highlighting;
    use crate::ignore::IgnoreList;
    use crate::marks::tests::on_air;

    #[test]
    fn wsjt_z_filters_band_activity() {
        let cty = Cty::parse(EXCERPT).unwrap();
        let log = "<call:5>K1ABC <gridsquare:4>FN42 <mode:3>FT8 <band:3>20m <eor>\
                   <call:6>DL1ABC <gridsquare:4>JO62 <mode:3>FT8 <band:3>40m <eor>";
        let worked = Worked::from_log(log, &cty);
        let (filter, ignored) = (CountryFilter::default(), IgnoreList::default());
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
            principal_prefix: false,
        };
        let verdict = |f: &Filtering, text: &str, snr: i32| {
            let v = marker.filtered(f, &on_air(text, true), snr);
            (v.filtered, v.preferred)
        };
        let out = |f: &Filtering, text: &str| verdict(f, text, 0).0;
        let mut f = Filtering::default();
        // As WSJT-Z starts: nothing filtered.
        assert!(!out(&f, "CQ K1ABC FN42"));
        // "Min Signal".
        f.min_db = -10;
        assert!(verdict(&f, "CQ W9XYZ EN52", -11).0);
        assert!(!verdict(&f, "CQ W9XYZ EN52", -10).0);
        // At its lowest it is off, however weak the station.
        f.min_db = MIN_SIGNAL_OFF;
        assert!(!verdict(&f, "CQ W9XYZ EN52", MIN_SIGNAL_OFF - 1).0);
        f.min_db = -10;
        // Off, nothing filters.
        f.enabled = false;
        assert!(!verdict(&f, "CQ W9XYZ EN52", -20).0);
        let mut f = Filtering::default();
        // "New" call: K1ABC is worked, W9XYZ is not, and its reports and its CQs alike.
        f.new.call = true;
        assert!(out(&f, "CQ K1ABC FN42") && out(&f, "UR3PKI K1ABC -10"));
        assert!(!out(&f, "CQ W9XYZ EN52"));
        // "New on band" DXCC: Germany is worked on 40 m, not on 20 m; on any band it is.
        let mut f = Filtering::default();
        f.new_on_band.dxcc = true;
        assert!(!out(&f, "CQ DL2XYZ JO31") && out(&f, "CQ W9XYZ EN52"));
        f.new_on_band.dxcc = false;
        f.new.dxcc = true;
        assert!(out(&f, "CQ DL2XYZ JO31"));
        // A square: worked FN42 is filtered; a message with none is not.
        let mut f = Filtering::default();
        f.new.grid = true;
        assert!(out(&f, "CQ W1AW FN42") && !out(&f, "CQ W1AW FN31"));
        assert!(!out(&f, "UR3PKI W1AW -10"));
        // North America is worked, Asia is not; a station of no country is worked as far as its
        // country goes, as in WSJT-Z.
        let mut f = Filtering::default();
        f.new.continent = true;
        assert!(out(&f, "CQ W9XYZ EN52") && !out(&f, "CQ JA1XYZ PM95"));
        assert!(out(&f, "CQ ZS1ABC KF15"));
        // Prefixes of this band.
        let mut f = Filtering {
            prefixes: Prefixes::Exclude,
            prefix_lines: vec!["40m:EA".into(), "20m: K1, +germany".into()],
            ..Filtering::default()
        };
        assert!(out(&f, "CQ K1ABC FN42") && out(&f, "CQ DL2XYZ JO31"));
        assert!(!out(&f, "CQ W9XYZ EN52") && !out(&f, "CQ EA1XYZ IN80"));
        f.prefixes = Prefixes::Include;
        assert!(!out(&f, "CQ K1ABC FN42") && !out(&f, "CQ DL2XYZ JO31"));
        assert!(out(&f, "CQ W9XYZ EN52") && out(&f, "UR3PKI EA1XYZ -10"));
        // A band with no line leaves everyone.
        f.prefix_lines = vec!["40m:EA".into()];
        assert!(!out(&f, "CQ W9XYZ EN52"));
        // "Ignore CQ DX from:".
        let f = Filtering {
            cq_dx_from: Some(Continent::NorthAmerica),
            ..Filtering::default()
        };
        assert!(out(&f, "CQ DX W9XYZ EN52") && !out(&f, "CQ DX DL2XYZ JO31"));
        assert!(!out(&f, "CQ W9XYZ EN52"));
        // CQ targets.
        let mut f = Filtering {
            cq_targets: CqTargets::Exclude,
            cq_target_list: vec!["EU".into(), "POTA".into()],
            ..Filtering::default()
        };
        assert!(out(&f, "CQ EU W9XYZ EN52") && out(&f, "CQ POTA W9XYZ EN52"));
        assert!(!out(&f, "CQ NA W9XYZ EN52") && !out(&f, "CQ W9XYZ EN52"));
        f.cq_targets = CqTargets::Include;
        assert!(!out(&f, "CQ EU W9XYZ EN52") && out(&f, "CQ NA W9XYZ EN52"));
        assert!(!out(&f, "CQ W9XYZ EN52") && !out(&f, "CQ DX W9XYZ EN52"));
        f.cq_targets = CqTargets::ShowOnly;
        assert!(!out(&f, "CQ EU W9XYZ EN52") && out(&f, "CQ NA W9XYZ EN52"));
        assert!(out(&f, "CQ W9XYZ EN52") && out(&f, "CQ DX W9XYZ EN52"));
        assert!(out(&f, "UR3PKI W9XYZ EN52"));
        f.cq_targets = CqTargets::Prefer;
        assert_eq!(verdict(&f, "CQ EU W9XYZ EN52", 0), (false, true));
        assert_eq!(verdict(&f, "CQ W9XYZ EN52", 0), (false, false));
    }
}
