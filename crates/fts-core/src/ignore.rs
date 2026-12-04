// SPDX-License-Identifier: GPL-3.0-only
//! WSJT-Z's "Ignored stations" (`widgets/mainwindow.cpp`: `pte_IgnoredStations`,
//! `callsignFiltered`; `Configuration.cpp`: `permIgnoreList`): stations Band Activity does not
//! show unless they call me, and the automaton neither answers nor calls.
//!
//! A station is one by its base callsign: ignoring K1ABC ignores K1ABC/P and VE3/K1ABC too, as the
//! automaton's attempt limits go by it. WSJT-Z compares the callsign as written.

use serde::{Deserialize, Serialize};

use crate::message::{base_call, is_callsign, same_station};

/// A list of stations, each once, in the order they came.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<String>", into = "Vec<String>")]
pub struct IgnoreList(Vec<String>);

impl IgnoreList {
    /// The list as written, one callsign a line or a word: upper case, what is no callsign left
    /// out, each station once.
    pub fn new<S: AsRef<str>>(calls: impl IntoIterator<Item = S>) -> Self {
        let mut list = IgnoreList::default();
        for call in calls {
            list.add(call.as_ref());
        }
        list
    }

    pub fn calls(&self) -> &[String] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether the station is on the list, by its base callsign.
    pub fn contains(&self, call: &str) -> bool {
        self.0.iter().any(|c| same_station(c, call))
    }

    /// Add a callsign: false when it is none, or the station is there already.
    pub fn add(&mut self, call: &str) -> bool {
        let call = call.trim().to_ascii_uppercase();
        if !is_callsign(&call) || base_call(&call).len() < 3 || self.contains(&call) {
            return false;
        }
        self.0.push(call);
        true
    }

    /// Add the stations of `other` not here yet, as WSJT-Z's "Add to permaIgnore" does (merge
    /// only, never removes); false when none was new.
    pub fn merge(&mut self, other: &IgnoreList) -> bool {
        let mut added = false;
        for call in &other.0 {
            added |= self.add(call);
        }
        added
    }
}

impl From<Vec<String>> for IgnoreList {
    fn from(calls: Vec<String>) -> Self {
        IgnoreList::new(calls)
    }
}

impl From<IgnoreList> for Vec<String> {
    fn from(list: IgnoreList) -> Self {
        list.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_station_is_on_the_list_by_its_base_callsign() {
        let list = IgnoreList::new([" k1abc ", "", "CQ", "73", "PJ4/W1AW", "K1ABC/P", "dl1xyz"]);
        assert_eq!(list.calls(), ["K1ABC", "PJ4/W1AW", "DL1XYZ"]);
        for call in ["K1ABC", "K1ABC/P", "VE3/K1ABC", "W1AW", "dl1xyz"] {
            assert!(list.contains(call), "{call}");
        }
        assert!(!list.contains("K1AB") && !list.contains("UR3PKI"));
    }

    #[test]
    fn lists_merge_without_doubles() {
        let mut permanent = IgnoreList::new(["K1ABC"]);
        assert!(!permanent.merge(&IgnoreList::new(["K1ABC/P"])));
        assert!(permanent.merge(&IgnoreList::new(["K1ABC", "W1AW"])));
        assert_eq!(permanent.calls(), ["K1ABC", "W1AW"]);
        let json = serde_json::to_string(&permanent).unwrap();
        assert_eq!(json, r#"["K1ABC","W1AW"]"#);
        let read: IgnoreList = serde_json::from_str(r#"["w1aw", "W1AW", "nonsense!"]"#).unwrap();
        assert_eq!(read.calls(), ["W1AW"]);
    }
}
