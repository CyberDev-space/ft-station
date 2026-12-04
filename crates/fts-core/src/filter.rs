// SPDX-License-Identifier: GPL-3.0-only
//! Which stations reach the operator, decided by DXCC entity.
//!
//! Ported from the UaHam fork of WSJT-X, `UaHam/CountryFilter.hpp`. The counter of hidden decodes
//! that class keeps for the main window is the engine's to keep: this is the decision alone.

use std::collections::BTreeSet;

/// What the filter does with the entities on its list.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum FilterMode {
    /// Every station through, whatever the list holds.
    #[default]
    Off,
    /// The listed entities are hidden.
    Hide,
    /// Everything but the listed entities is hidden.
    Only,
}

/// A country filter: a mode and a list of DXCC entities, each named by its primary prefix (`UR`,
/// `JA`, `K`), which is what a settings file keeps. The place of an entity in `cty.dat` is not:
/// every update of the file renumbers them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CountryFilter {
    mode: FilterMode,
    entities: BTreeSet<String>,
}

impl CountryFilter {
    pub fn new(
        mode: FilterMode,
        primary_prefixes: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        let entities = primary_prefixes
            .into_iter()
            .map(Into::into)
            .filter(|p: &String| !p.is_empty())
            .collect();
        Self { mode, entities }
    }

    pub fn mode(&self) -> FilterMode {
        self.mode
    }

    /// The entities on the list, by primary prefix.
    pub fn entities(&self) -> impl Iterator<Item = &str> {
        self.entities.iter().map(String::as_str)
    }

    /// Whether the filter can hide anything. "Only" with nothing chosen yet would hide the whole
    /// band, which is never what switching the mode on meant, so an empty list turns the filter
    /// off in either mode.
    pub fn active(&self) -> bool {
        self.mode != FilterMode::Off && !self.entities.is_empty()
    }

    /// Whether a station of `entity` (its primary prefix) is hidden. `None` is a station
    /// `cty.dat` could not place: free text, a hashed callsign not yet resolved, a station at sea.
    /// "Hide" lets it through, as nothing says it is one of the hidden ones; "Only" hides it, as
    /// nothing says it is one of the wanted ones.
    pub fn hides(&self, entity: Option<&str>) -> bool {
        if !self.active() {
            return false;
        }
        let listed = entity.is_some_and(|p| self.entities.contains(p));
        match self.mode {
            FilterMode::Off => false,
            FilterMode::Hide => listed,
            FilterMode::Only => !listed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hide_hides_the_listed_entities_and_nothing_else() {
        let f = CountryFilter::new(FilterMode::Hide, ["JA", "K"]);
        assert!(f.hides(Some("JA")));
        assert!(f.hides(Some("K")));
        assert!(!f.hides(Some("UR")));
        assert!(!f.hides(None));
    }

    #[test]
    fn only_hides_everything_but_the_listed_entities() {
        let f = CountryFilter::new(FilterMode::Only, ["JA"]);
        assert!(!f.hides(Some("JA")));
        assert!(f.hides(Some("UR")));
        assert!(f.hides(None));
    }

    #[test]
    fn off_or_an_empty_list_hides_nothing() {
        for f in [
            CountryFilter::new(FilterMode::Off, ["JA"]),
            CountryFilter::new(FilterMode::Only, Vec::<String>::new()),
            CountryFilter::new(FilterMode::Hide, [""]),
            CountryFilter::default(),
        ] {
            assert!(!f.active(), "{f:?}");
            assert!(!f.hides(Some("UR")) && !f.hides(None), "{f:?}");
        }
    }
}
