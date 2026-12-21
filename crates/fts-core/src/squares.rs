// SPDX-License-Identifier: GPL-3.0-only
//! The grid squares each DXCC entity reaches: could a station of this entity be in this square?
//!
//! The table is `data/dxcc_squares.txt`, built into the program. It is JTDX_CONTEST's
//! (`geodata/dxcc_grids.json`, by Tihomir Sokcevic CE3TSK), cut from the map of the world for
//! every entity of `cty.dat`; the file's header names its sources, and `make_dxcc_squares.py`
//! beside it says what was changed on the way here. The question is asked as JTDX_CONTEST asks it
//! (`geodata::gridFitsEntity` with its defaults, `geodata/geodata.h`): generously, because the
//! answer "no" is used to doubt a decode. A square counts as the entity's when the entity, or
//! another under the same administration, reaches it or one of the eight squares around it. A
//! square is 110 to 220 km wide, and a holder of an Alaskan callsign may well sit in Ohio.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::grid::Grid;

const TABLE: &str = include_str!("../data/dxcc_squares.txt");

/// Whether a station of the entity `primary_prefix` (as `cty.dat` keys it: `UR`, `VP8/h`) can be
/// in the square of `grid`. `None` for an entity the table does not have: what cannot be judged
/// is not doubted.
pub fn fits(primary_prefix: &str, grid: Grid) -> Option<bool> {
    let table = TABLE_READ.get_or_init(|| Table::read(TABLE));
    let reach = &table.reach[*table.entities.get(&primary_prefix.to_ascii_uppercase())?];
    let (east, north) = place(grid.square())?;
    Some((-1..=1).any(|up| {
        // No square lies past a pole; the 180th meridian has squares on both sides.
        let north = north + up;
        (0..180).contains(&north)
            && (-1..=1).any(|right| {
                let east = (east + right).rem_euclid(180);
                reach.binary_search(&((east * 180 + north) as u16)).is_ok()
            })
    }))
}

static TABLE_READ: OnceLock<Table> = OnceLock::new();

struct Table {
    /// By primary prefix in upper case: which of `reach`.
    entities: HashMap<String, usize>,
    /// The squares an entity, or the administration it is under, reaches: sorted.
    reach: Vec<Vec<u16>>,
}

impl Table {
    /// Read the table. It is part of the program, so a fault in it is a fault of the build: the
    /// tests read it whole.
    #[expect(
        clippy::expect_used,
        reason = "the table is part of the program and the tests read it whole: a fault in it is a fault of the build"
    )]
    fn read(text: &str) -> Table {
        let mut names: Vec<String> = Vec::new();
        let mut own: Vec<Vec<u16>> = Vec::new();
        let mut groups: Vec<Vec<String>> = Vec::new();
        for line in text.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let squares = |words: &str, to: &mut Vec<u16>| {
                to.extend(words.split_whitespace().map(|w| {
                    let (east, north) = place(w).expect("a square");
                    (east * 180 + north) as u16
                }));
            };
            if let Some(group) = line.strip_prefix('=') {
                let (_, members) = group.split_once(':').expect("a group's members");
                groups.push(members.split_whitespace().map(str::to_string).collect());
            } else if line.starts_with(' ') {
                squares(line, own.last_mut().expect("an entity above"));
            } else {
                let (name, rest) = line.split_once(':').expect("an entity");
                names.push(name.to_string());
                own.push(Vec::new());
                squares(rest, own.last_mut().expect("the entity just added"));
            }
        }
        let entities: HashMap<String, usize> = names.into_iter().zip(0..).collect();
        let mut reach = own.clone();
        for group in &groups {
            let members: Vec<usize> = group.iter().map(|m| entities[m]).collect();
            let all: Vec<u16> = members.iter().flat_map(|&m| own[m].clone()).collect();
            for &m in &members {
                reach[m] = all.clone();
            }
        }
        for r in &mut reach {
            r.sort_unstable();
            r.dedup();
        }
        Table { entities, reach }
    }
}

/// A square as steps of two degrees east of 180° W and of one degree north of the South Pole.
fn place(square: &str) -> Option<(i32, i32)> {
    let b = square.as_bytes();
    let field = |c: u8| matches!(c, b'A'..=b'R').then(|| i32::from(c - b'A'));
    let digit = |c: u8| c.is_ascii_digit().then(|| i32::from(c - b'0'));
    match *b {
        [e, n, e2, n2] => Some((field(e)? * 10 + digit(e2)?, field(n)? * 10 + digit(n2)?)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fits_in(prefix: &str, square: &str) -> Option<bool> {
        fits(prefix, Grid::parse(square).unwrap())
    }

    #[test]
    fn the_table_is_read_whole() {
        let table = Table::read(TABLE);
        assert_eq!(table.entities.len(), 346);
        assert!(table.reach.iter().all(|r| r.is_sorted()));
        let squares = |p: &str| table.reach[table.entities[p]].len();
        assert_eq!(squares("UR"), 61);
        // The United States, Alaska, Hawaii and the rest reach the same squares: all of them.
        assert_eq!(
            (squares("K"), squares("KL"), squares("KH6")),
            (811, 811, 811)
        );
    }

    #[test]
    fn a_square_is_the_entitys_or_beside_it() {
        // Kyiv, Lviv, Sevastopol.
        for square in ["KO50", "KN29", "KN64"] {
            assert_eq!(fits_in("UR", square), Some(true), "{square}");
        }
        // One square off the coast of Crimea, and one more.
        assert_eq!(fits_in("UR", "KN63"), Some(true));
        assert_eq!(fits_in("UR", "KN62"), Some(false));
        // Rome is not Oman, and the open ocean is nobody's.
        assert_eq!(fits_in("A4", "JN61"), Some(false));
        assert_eq!(fits_in("K", "AD21"), Some(false));
        // While Crimea is occupied, a Russian callsign from Sevastopol is no phantom either.
        assert_eq!(fits_in("UA", "KN64"), Some(true));
    }

    #[test]
    fn an_administration_counts_as_one() {
        // An Alaskan callsign in Ohio, an Asiatic Russian one in Moscow, a Sicilian one in Milan.
        assert_eq!(fits_in("KL", "EN80"), Some(true));
        assert_eq!(fits_in("UA9", "KO85"), Some(true));
        assert_eq!(fits_in("IT9", "JN45"), Some(true));
        // But not a German one in Ohio.
        assert_eq!(fits_in("DL", "EN80"), Some(false));
    }

    #[test]
    fn the_key_is_cty_dats_in_any_case_and_an_unknown_entity_is_not_judged() {
        assert_eq!(fits_in("VP8/h", "GC07"), fits_in("VP8/H", "GC07"));
        assert!(fits_in("VP8/h", "GC07").is_some());
        assert_eq!(fits_in("QQ", "KO50"), None);
    }

    #[test]
    fn the_world_goes_round() {
        // Tuvalu ends at the 180th meridian: the square across it is beside Tuvalu, the next is not.
        assert_eq!(fits_in("T2", "RI91"), Some(true));
        assert_eq!(fits_in("T2", "AI01"), Some(true));
        assert_eq!(fits_in("T2", "AI11"), Some(false));
    }
}
