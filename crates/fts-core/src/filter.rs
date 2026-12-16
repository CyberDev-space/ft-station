// SPDX-License-Identifier: GPL-3.0-only
//! Which stations reach the operator, decided by DXCC entity and by continent.
//!
//! It began as the country filter of the UaHam fork of WSJT-X (`UaHam/CountryFilter.hpp`): one
//! list of entities, either hidden ("Block") or the only ones shown ("Only"). Here those are two
//! lists that live side by side, the excluded and the wanted, and the continents beside them:
//!
//! * a station of an **excluded** entity is hidden, and it is not worked: one that works from
//!   the entity, and one whose home callsign is of it, wherever it works from
//!   ([`CountryFilter::excluded_entity`]);
//! * while there are **wanted** entities, which is a hunt, every other station is hidden;
//! * with **continents** chosen, a station of any other continent is hidden.
//!
//! A hunt and the continents only hide ([`CountryFilter::hides`]): what they hide is of no
//! interest now, and nothing forbids it. The counter of hidden decodes the fork's class keeps
//! for the main window is the engine's to keep: this is the decision alone.

use std::collections::BTreeSet;

use crate::cty::{Continent, Cty, Entity};
use crate::message::base_call;

/// A country filter. An entity is named by its primary prefix (`UR`, `JA`, `K`), which is what a
/// settings file keeps; its place in `cty.dat` is not kept: every update of the file renumbers
/// them.
///
/// The station asked about is its entity and its continent; `None` is one `cty.dat` could not
/// place: free text, a hashed callsign not yet resolved, a station at sea.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CountryFilter {
    excluded: BTreeSet<String>,
    /// Empty: no hunt.
    wanted: BTreeSet<String>,
    /// Empty: every continent.
    continents: BTreeSet<Continent>,
}

impl CountryFilter {
    /// The same filter with these entities excluded.
    pub fn excluding(mut self, entities: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.excluded = set(entities);
        self
    }

    /// The same filter hunting these entities. With none of them there is no hunt: one with
    /// nothing wanted yet would hide the whole band, which is never what switching it on meant.
    pub fn hunting(mut self, entities: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.wanted = set(entities);
        self
    }

    /// The same filter letting through only the stations of `continents`; with none of them, of
    /// every continent.
    pub fn on_continents(mut self, continents: impl IntoIterator<Item = Continent>) -> Self {
        self.continents = continents.into_iter().collect();
        self
    }

    /// Whether the filter can hide anything.
    pub fn active(&self) -> bool {
        !(self.excluded.is_empty() && self.wanted.is_empty() && self.continents.is_empty())
    }

    /// Whether the station is of an excluded entity. One `cty.dat` cannot place is not, as
    /// nothing says it is.
    pub fn excludes(&self, station: Option<(&str, Continent)>) -> bool {
        station.is_some_and(|(entity, _)| self.excluded.contains(entity))
    }

    /// The excluded entity the station that signs `call` is of, by where it works or by whose
    /// it is. Where it works from is what `cty.dat` makes of the whole callsign; whose it is, of
    /// the callsign a compound one is built on, its home one ([`base_call`]). `DL/RA3XYZ` works
    /// from Germany and is a station of European Russia all the same, as `RA3XYZ/MM` is at sea,
    /// in no entity at all; `UA3/K1ABC` works from European Russia. An exclusion is of the
    /// people as much as of the place.
    ///
    /// A hunt and the continents go by where the station works alone ([`CountryFilter::hides`]):
    /// that is what an award counts.
    pub fn excluded_entity<'a>(&self, cty: &'a Cty, call: &str) -> Option<&'a Entity> {
        if self.excluded.is_empty() {
            return None;
        }
        [call, base_call(call)].into_iter().find_map(|call| {
            let entity = cty.lookup(call)?.entity;
            self.excluded
                .contains(&entity.primary_prefix)
                .then_some(entity)
        })
    }

    /// Whether the station is hidden by where it works: its entity is excluded, or there is a
    /// hunt and it is not wanted, or continents are chosen and it is of another. A hunt and the
    /// continents hide a station `cty.dat` cannot place, as nothing says it is one of those let
    /// through. An entity both excluded and wanted is hidden. A station excluded by its home
    /// callsign is hidden as well, which is its callsign's to say
    /// ([`CountryFilter::excluded_entity`]).
    pub fn hides(&self, station: Option<(&str, Continent)>) -> bool {
        let wanted = self.wanted.is_empty()
            || station.is_some_and(|(entity, _)| self.wanted.contains(entity));
        let here = self.continents.is_empty()
            || station.is_some_and(|(_, continent)| self.continents.contains(&continent));
        self.excludes(station) || !wanted || !here
    }
}

fn set(entities: impl IntoIterator<Item = impl Into<String>>) -> BTreeSet<String> {
    entities
        .into_iter()
        .map(Into::into)
        .filter(|prefix: &String| !prefix.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const JAPAN: Option<(&str, Continent)> = Some(("JA", Continent::Asia));
    const USA: Option<(&str, Continent)> = Some(("K", Continent::NorthAmerica));
    const UKRAINE: Option<(&str, Continent)> = Some(("UR", Continent::Europe));

    /// Four countries as the real `cty.dat` has them: every `R` and `U` is European Russia's
    /// unless a longer prefix says otherwise, as Ukraine's do.
    const CTY: &str = "\
Fed. Rep. of Germany:     14:  28:  EU:   51.00:   -10.00:    -1.0:  DL:
    DA,DB,DC,DD,DE,DF,DG,DH,DI,DJ,DK,DL,DM,DN,DO,DP,DQ,DR;
European Russia:          16:  29:  EU:   53.65:   -41.37:    -4.0:  UA:
    R,U;
United States:            05:  08:  NA:   37.60:    91.87:     5.0:  K:
    AA,AB,AC,AD,AE,AF,AG,AI,AJ,AK,K,N,W;
Ukraine:                  16:  29:  EU:   50.00:   -30.00:    -2.0:  UR:
    EM,EN,EO,U5,UR,US,UT,UU,UV,UW,UX,UY,UZ;
";

    /// An exclusion takes the stations that work from the country and those whose home callsign
    /// is of it, wherever they work from.
    #[test]
    fn a_station_is_excluded_by_where_it_works_and_by_its_home_callsign() {
        let cty = Cty::parse(CTY).unwrap();
        let f = CountryFilter::default().excluding(["UA"]);
        let excluded = |call: &str| f.excluded_entity(&cty, call).map(|e| e.name.as_str());
        for call in [
            "RA3XYZ",
            "RA3XYZ/P",
            // An American in Russia.
            "UA3/K1ABC",
            "K1ABC/UA3",
            // A Russian in Germany, in the USA, at sea and in the air.
            "DL/RA3XYZ",
            "DL/RA3XYZ/P",
            "RA3XYZ/W4",
            "RA3XYZ/MM",
            "RA3XYZ/AM",
        ] {
            assert_eq!(excluded(call), Some("European Russia"), "{call}");
        }
        for call in [
            "K1ABC",
            "DL1ABC",
            "UR3PKI",
            "DL/UR3PKI",
            // A rover, not Russia's `R`.
            "K1ABC/R",
            "K1ABC/MM",
            "",
            "<...>",
        ] {
            assert_eq!(excluded(call), None, "{call}");
        }
        // Nothing excluded: nobody is, and a hunt goes by where the station works alone.
        let hunt = CountryFilter::default().hunting(["DL"]);
        assert_eq!(hunt.excluded_entity(&cty, "RA3XYZ"), None);
    }

    #[test]
    fn the_excluded_entities_are_hidden_and_nothing_else() {
        let f = CountryFilter::default().excluding(["JA", "K"]);
        assert!(f.active());
        for excluded in [JAPAN, USA] {
            assert!(f.excludes(excluded) && f.hides(excluded));
        }
        for other in [UKRAINE, None] {
            assert!(!f.excludes(other) && !f.hides(other));
        }
    }

    #[test]
    fn a_hunt_hides_everything_but_the_wanted_entities_and_excludes_nothing() {
        let f = CountryFilter::default().hunting(["JA"]);
        assert!(f.active());
        assert!(!f.hides(JAPAN));
        assert!(f.hides(UKRAINE));
        assert!(f.hides(None), "nothing says it is wanted");
        for station in [JAPAN, UKRAINE, None] {
            assert!(!f.excludes(station));
        }
    }

    /// The two lists side by side: the hunt decides what is shown, and what is excluded stays
    /// excluded under it.
    #[test]
    fn a_hunt_goes_before_the_exclusions_and_leaves_them_excluded() {
        let f = CountryFilter::default().excluding(["K"]).hunting(["JA"]);
        assert!(!f.hides(JAPAN) && !f.excludes(JAPAN));
        assert!(f.hides(UKRAINE) && !f.excludes(UKRAINE));
        assert!(f.hides(USA) && f.excludes(USA));
        // The settings keep an entity on one list. Were it on both, it is excluded.
        let f = CountryFilter::default().excluding(["JA"]).hunting(["JA"]);
        assert!(f.hides(JAPAN) && f.excludes(JAPAN));
    }

    #[test]
    fn a_filter_with_nothing_on_its_lists_hides_nothing() {
        for f in [
            CountryFilter::default(),
            CountryFilter::default().excluding([""]).hunting([""]),
            CountryFilter::default().hunting(Vec::<String>::new()),
        ] {
            assert!(!f.active(), "{f:?}");
            assert!(!f.hides(UKRAINE) && !f.hides(None), "{f:?}");
        }
    }

    /// The continents are a filter beside the lists: a station has to pass every one that is on.
    #[test]
    fn the_continents_let_through_only_their_stations() {
        let continents = [Continent::Asia, Continent::Oceania];
        let f = CountryFilter::default().on_continents(continents);
        assert!(f.active());
        assert!(!f.hides(JAPAN));
        assert!(f.hides(USA) && f.hides(UKRAINE));
        assert!(f.hides(None), "nothing says where it is");
        assert!(!f.excludes(USA), "hidden, and not excluded");
        // With an exclusion: Japan is in Asia, and excluded.
        let f = CountryFilter::default()
            .excluding(["JA"])
            .on_continents(continents);
        assert!(f.hides(JAPAN) && f.hides(USA));
        // With a hunt: the wanted of those continents.
        let f = CountryFilter::default()
            .hunting(["JA", "K"])
            .on_continents(continents);
        assert!(!f.hides(JAPAN));
        assert!(f.hides(USA), "wanted, and not there");
        assert!(f.hides(UKRAINE));
    }
}
