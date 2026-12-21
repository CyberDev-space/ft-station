// SPDX-License-Identifier: GPL-3.0-only
//! The DXCC entity of a callsign, from AD1C's `cty.dat`.
//!
//! Ported from WSJT-X 3.0.2: the file format and the lookup from `logbook/AD1CCty.cpp`, the part
//! of a compound callsign that names the entity from `Radio.cpp` (`effective_prefix`), and the
//! entities DARC counts and ARRL does not from `widgets/displaytext.cpp`.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::collections::HashMap;
use std::fmt;

/// A continent, as `cty.dat` names it. Settings keep it by its two letters ([`Continent::code`]).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum Continent {
    #[serde(rename = "AF")]
    Africa,
    #[serde(rename = "AN")]
    Antarctica,
    #[serde(rename = "AS")]
    Asia,
    #[serde(rename = "EU")]
    Europe,
    #[serde(rename = "NA")]
    NorthAmerica,
    #[serde(rename = "OC")]
    Oceania,
    #[serde(rename = "SA")]
    SouthAmerica,
}

impl Continent {
    /// Every continent, by its two letters.
    pub const ALL: [Continent; 7] = [
        Continent::Africa,
        Continent::Antarctica,
        Continent::Asia,
        Continent::Europe,
        Continent::NorthAmerica,
        Continent::Oceania,
        Continent::SouthAmerica,
    ];

    /// The two letters `cty.dat` and the `CQ` of a message use: `AF`, `EU`, `NA`...
    pub fn code(self) -> &'static str {
        match self {
            Continent::Africa => "AF",
            Continent::Antarctica => "AN",
            Continent::Asia => "AS",
            Continent::Europe => "EU",
            Continent::NorthAmerica => "NA",
            Continent::Oceania => "OC",
            Continent::SouthAmerica => "SA",
        }
    }

    /// The continent of two letters, as [`code`](Self::code) gives them.
    pub fn from_code(code: &str) -> Option<Self> {
        Some(match code {
            "AF" => Continent::Africa,
            "AN" => Continent::Antarctica,
            "AS" => Continent::Asia,
            "EU" => Continent::Europe,
            "NA" => Continent::NorthAmerica,
            "OC" => Continent::Oceania,
            "SA" => Continent::SouthAmerica,
            _ => return None,
        })
    }
}

/// An entity of `cty.dat`: a DXCC entity, or one of the six DARC counts for its WAE award only
/// (Sicily, Shetland and the like).
#[derive(Clone, Debug, PartialEq)]
pub struct Entity {
    pub name: String,
    /// `cty.dat`'s key for the entity: `UR`, `JA`, `K`. Unlike its place in the file, which every
    /// update of the file renumbers, it names the same entity from one file to the next, so it is
    /// what settings keep.
    pub primary_prefix: String,
    pub continent: Continent,
    pub cq_zone: u8,
    pub itu_zone: u8,
    /// Degrees, north positive.
    pub latitude: f32,
    /// Degrees, east positive. The file has west positive.
    pub longitude: f32,
    /// Local time less UTC, hours. The file has UTC less local time.
    pub utc_offset: f32,
    /// Counted by DARC for its WAE award, not by ARRL for DXCC.
    pub wae_only: bool,
}

/// What `cty.dat` says about one callsign.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place<'a> {
    /// The DXCC entity. For a station in one of DARC's own WAE entities it is the DXCC entity
    /// that one lies in, as in WSJT-X with "Include extra WAE entities" off: Sicily is Italy.
    pub entity: &'a Entity,
    /// The entity the file lists the callsign under: for a station in one of DARC's own WAE
    /// entities that one, as in WSJT-X with "Include extra WAE entities" on: Sicily.
    pub listed: &'a Entity,
    /// The zones, continent and position of the callsign itself, which `cty.dat` can set apart
    /// from the entity's: a US station in the 0 call area is in CQ zone 4, not 5.
    pub cq_zone: u8,
    pub itu_zone: u8,
    pub continent: Continent,
    /// Degrees, north positive.
    pub latitude: f32,
    /// Degrees, east positive.
    pub longitude: f32,
}

/// A `cty.dat` that could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CtyError {
    /// The line, counted from 1.
    pub line: usize,
    pub what: String,
}

impl fmt::Display for CtyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cty.dat, line {}: {}", self.line, self.what)
    }
}

impl std::error::Error for CtyError {}

/// The entities DARC counts for WAE and ARRL does not, each with the primary prefix of the DXCC
/// entity it lies in. WSJT-X folds them by name (`widgets/displaytext.cpp`).
const WAE_IN_DXCC: [(&str, &str); 6] = [
    ("4U1V", "OE"), // Vienna International Centre: Austria
    ("GM/s", "GM"), // Shetland Islands: Scotland
    ("IG9", "I"),   // African Italy: Italy
    ("IT9", "I"),   // Sicily: Italy
    ("JW/b", "JW"), // Bear Island: Svalbard
    ("TA1", "TA"),  // European Turkey: Turkey
];

/// One entry of an entity's list: a prefix, or with `=` before it a whole callsign, and what it
/// sets apart from the entity.
#[derive(Clone, Debug)]
struct Prefix {
    entity: usize,
    /// A whole callsign (`=` in the file), not a prefix.
    exact: bool,
    cq_zone: Option<u8>,
    itu_zone: Option<u8>,
    position: Option<(f32, f32)>,
    continent: Option<Continent>,
}

/// The contents of a `cty.dat`.
#[derive(Clone, Debug, Default)]
pub struct Cty {
    /// In the order of the file.
    entities: Vec<Entity>,
    /// For each entity, the DXCC entity: itself, or for a WAE one the entity it lies in.
    dxcc: Vec<usize>,
    by_primary_prefix: HashMap<String, usize>,
    /// By the prefix or callsign without `=` and without what it sets apart. Where the file has
    /// one twice, the first counts, as in WSJT-X.
    prefixes: HashMap<String, Prefix>,
    /// `VER20250115`: the date of the file, as AD1C writes it into the file as a callsign.
    version: Option<String>,
}

impl Cty {
    /// Read the text of a `cty.dat` (the "big" one, `cty.dat` of WSJT-X, or any other in the same
    /// format).
    ///
    /// An entity is a line of eight fields, each ending with `:` — name, CQ zone, ITU zone,
    /// continent, latitude, longitude (west positive), UTC less local time, primary prefix (with a
    /// `*` before it for a WAE entity) — and after it its prefixes, separated by commas, over as
    /// many lines as it takes, up to a `;`.
    pub fn parse(text: &str) -> Result<Self, CtyError> {
        let mut cty = Cty::default();
        let mut lines = text.lines().enumerate().map(|(i, l)| (i + 1, l));
        while let Some((number, line)) = lines.next() {
            let fields: Vec<&str> = line.split(':').collect();
            if fields.len() < 8 {
                // WSJT-X passes over a line that is not an entity's.
                continue;
            }
            let entity = cty.entities.len();
            cty.entities.push(Self::parse_entity(&fields, number)?);
            // Its prefixes, up to the `;`.
            let mut list = String::new();
            loop {
                let Some((_, more)) = lines.next() else {
                    return Err(CtyError {
                        line: number,
                        what: "the list of prefixes has no `;`".into(),
                    });
                };
                list.push_str(more.trim());
                if list.ends_with(';') {
                    list.pop();
                    break;
                }
            }
            for item in list.split(',') {
                cty.add_prefix(item.trim(), entity, number)?;
            }
        }
        for (i, e) in cty.entities.iter().enumerate() {
            cty.by_primary_prefix
                .entry(e.primary_prefix.clone())
                .or_insert(i);
        }
        cty.dxcc = (0..cty.entities.len())
            .map(|i| {
                let e = &cty.entities[i];
                WAE_IN_DXCC
                    .iter()
                    .find(|(wae, _)| e.wae_only && *wae == e.primary_prefix)
                    .and_then(|(_, dxcc)| cty.by_primary_prefix.get(*dxcc).copied())
                    .unwrap_or(i)
            })
            .collect();
        Ok(cty)
    }

    fn parse_entity(fields: &[&str], line: usize) -> Result<Entity, CtyError> {
        let bad = |what: &str| CtyError {
            line,
            what: format!("{what}: {:?}", fields[..8].join(":")),
        };
        let number = |i: usize| fields[i].trim().parse::<f32>().map_err(|_| bad("a number"));
        let zone = |i: usize| fields[i].trim().parse::<u8>().map_err(|_| bad("a zone"));
        let mut primary = fields[7].trim();
        let wae_only = primary.starts_with('*');
        if wae_only {
            primary = &primary[1..];
        }
        if primary.is_empty() {
            return Err(bad("no primary prefix"));
        }
        Ok(Entity {
            name: fields[0].trim().to_string(),
            primary_prefix: primary.to_string(),
            continent: Continent::from_code(fields[3].trim()).ok_or_else(|| bad("a continent"))?,
            cq_zone: zone(1)?,
            itu_zone: zone(2)?,
            latitude: number(4)?,
            longitude: -number(5)?,
            utc_offset: -number(6)?,
            wae_only,
        })
    }

    /// Add one entry of an entity's list: `UR`, `=UR3IDD/MM(15)`, `AA0(4)[7]`.
    fn add_prefix(&mut self, item: &str, entity: usize, line: usize) -> Result<(), CtyError> {
        if item.is_empty() {
            return Ok(());
        }
        let (exact, item) = match item.strip_prefix('=') {
            Some(call) => (true, call),
            None => (false, item),
        };
        let end = item.find(['(', '[', '<', '{', '~']).unwrap_or(item.len());
        let key = &item[..end];
        let rest = &item[end..];
        let bad = |what: &str| CtyError {
            line,
            what: format!("{what} in {item:?}"),
        };
        let between = |open: char, close: char| -> Option<&str> {
            let from = rest.find(open)? + 1;
            let to = rest[from..].find(close)? + from;
            Some(&rest[from..to])
        };
        let zone = |s: &str| s.trim().parse::<u8>().map_err(|_| bad("a zone"));
        let cq_zone = between('(', ')').map(zone).transpose()?;
        let itu_zone = between('[', ']').map(zone).transpose()?;
        let position = match between('<', '>') {
            Some(s) => {
                let (lat, lon) = s.split_once('/').ok_or_else(|| bad("a position"))?;
                let lat: f32 = lat.trim().parse().map_err(|_| bad("a latitude"))?;
                let lon: f32 = lon.trim().parse().map_err(|_| bad("a longitude"))?;
                Some((lat, -lon))
            }
            None => None,
        };
        let continent = match between('{', '}') {
            Some(code) => {
                Some(Continent::from_code(code.trim()).ok_or_else(|| bad("a continent"))?)
            }
            None => None,
        };
        if exact && key.starts_with("VER") && key[3..].bytes().all(|b| b.is_ascii_digit()) {
            self.version = Some(key.to_string());
        }
        self.prefixes.entry(key.to_string()).or_insert(Prefix {
            entity,
            exact,
            cq_zone,
            itu_zone,
            position,
            continent,
        });
        Ok(())
    }

    /// The entity of `call`, its zones and its position. `None` when `cty.dat` cannot place it,
    /// and for a station at sea or in the air (`/MM`, `/AM`), which is in no entity.
    ///
    /// The search is WSJT-X's. A callsign listed whole in the file is taken as listed. Otherwise
    /// the part that names the entity ([`effective_prefix`]) is cut shorter and shorter until it is
    /// one of the file's prefixes.
    pub fn lookup(&self, call: &str) -> Option<Place<'_>> {
        let call = call.trim().to_ascii_uppercase();
        if call.is_empty() || !call.is_ascii() || call.ends_with("/MM") || call.ends_with("/AM") {
            return None;
        }
        let mut search = effective_prefix(&call);
        if search.len() != call.len()
            && let Some(p) = self.prefixes.get(call.as_str())
            && p.exact
        {
            return Some(self.place(&call, p));
        }
        while !search.is_empty() {
            if let Some(p) = self.prefixes.get(search)
                && (!p.exact || call.len() == search.len())
            {
                return Some(self.place(&call, p));
            }
            search = &search[..search.len() - 1];
        }
        None
    }

    fn place(&self, call: &str, p: &Prefix) -> Place<'_> {
        // WSJT-X: "KG4 2x1 and 2x3 calls that map to Gitmo are mainland US not Gitmo".
        let listed = if call.starts_with("KG4") && call.len() != 5 && call.len() != 3 {
            self.by_primary_prefix.get("K").copied().unwrap_or(p.entity)
        } else {
            p.entity
        };
        let e = &self.entities[listed];
        let (latitude, longitude) = p.position.unwrap_or((e.latitude, e.longitude));
        Place {
            entity: &self.entities[self.dxcc[listed]],
            listed: e,
            cq_zone: p.cq_zone.unwrap_or(e.cq_zone),
            itu_zone: p.itu_zone.unwrap_or(e.itu_zone),
            continent: p.continent.unwrap_or(e.continent),
            latitude,
            longitude,
        }
    }

    /// The DXCC entities, without DARC's own WAE ones, in the order of the file.
    pub fn entities(&self) -> impl Iterator<Item = &Entity> {
        self.entities.iter().filter(|e| !e.wae_only)
    }

    /// The entity whose primary prefix is `primary_prefix`.
    pub fn entity(&self, primary_prefix: &str) -> Option<&Entity> {
        self.by_primary_prefix
            .get(primary_prefix)
            .map(|&i| &self.entities[i])
    }

    /// The date of the file as AD1C marks it, `VER20250115`, if it is marked.
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }
}

/// The part of a callsign that names its entity: of `DL/K1ABC` and of `K1ABC/DL` the `DL`, of
/// `EA3/F1UGD/P` the `EA3`, of `F1UGD/P` the whole `F1UGD`. Only the first `/` counts, as in
/// WSJT-X: of the two sides of it the shorter is the prefix, unless it is a suffix that names no
/// place (`/P`, `/QRP`, `/7`...).
pub fn effective_prefix(call: &str) -> &str {
    let Some(slash) = call.find('/') else {
        return call;
    };
    let right = &call[slash + 1..];
    if right.len() >= slash || names_no_place(right) {
        &call[..slash]
    } else {
        right
    }
}

/// WSJT-X's `non_prefix_suffix`: `^([0-9AMPQR]|QRP|F[DF]|[AM]M|L[HT]|LGT)$`.
fn names_no_place(suffix: &str) -> bool {
    matches!(
        suffix,
        "QRP" | "FD" | "FF" | "AM" | "MM" | "LH" | "LT" | "LGT"
    ) || matches!(
        suffix.as_bytes(),
        [b'0'..=b'9' | b'A' | b'M' | b'P' | b'Q' | b'R']
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use proptest::prelude::*;

    /// Entities of the `cty.dat` WSJT-X 3.0.2 ships (AD1C, `VER20250115`), each cut down to the
    /// lines these tests need.
    pub(crate) const EXCERPT: &str = "\
Spain:                    14:  37:  EU:   40.32:     3.43:    -1.0:  EA:
    AM,AN,AO,EA,EB,EC,ED,EE,EF,EG,EH,=AM95WARD,=EA1EEY/LGT;
France:                   14:  27:  EU:   46.00:    -2.00:    -1.0:  F:
    F,HW,HX,HY,TH,TM,TO,TP,TQ,TV,TX,=4U60UO,=F/DL5SE/LH;
Fed. Rep. of Germany:     14:  28:  EU:   51.00:   -10.00:    -1.0:  DL:
    DA,DB,DC,DD,DE,DF,DG,DH,DI,DJ,DK,DL,DM,DN,DO,DP,DQ,DR,Y2,Y3,Y4,Y5,Y6,Y7,Y8,Y9,=DA0BHV/LGT;
Italy:                    15:  28:  EU:   42.82:   -12.58:    -1.0:  I:
    4U,I,=II0PN/MM(40),=II1RT/N;
Sicily:                   15:  28:  EU:   37.50:   -14.00:    -1.0:  *IT9:
    IB9,ID9,IE9,IF9,II9,IJ9,IO9,IP9,IQ9,IR9,IT9,IU9,IW9,IY9,=II9HQ;
Japan:                    25:  45:  AS:   36.40:  -138.38:    -9.0:  JA:
    7J,7K,7L,7M,7N,8J,8K,8L,8M,8N,JA,JE,JF,JG,JH,JI,JJ,JK,JL,JM,JN,JO,JP,JQ,JR,JS,=7N2DAB/LH,
    =JO1ZYB/L;
United States:            05:  08:  NA:   37.60:    91.87:     5.0:  K:
    AA,AB,AC,AD,AE,AF,AG,AI,AJ,AK,K,N,W,=N2NL/MM(7),=NH7RO/M,=NM5RC/P,=NQ4I/AM,=YL3IZ/MM,
    AA0(4)[7],K0(4)[7],N0(4)[7],W0(4)[7];
Guantanamo Bay:           08:  11:  NA:   20.00:    75.00:     5.0:  KG4:
    KG4,=KG44WW,=KG4AC,=W1AW/KG4;
Hawaii:                   31:  61:  OC:   21.12:   157.48:    10.0:  KH6:
    AH6,AH7,KH6,KH7,NH6,NH7,WH6,WH7,=AA2TT;
Bonaire:                  09:  11:  SA:   12.20:    68.25:     4.0:  PJ4:
    PJ4;
Canada:                   05:  09:  NA:   44.35:    78.75:     5.0:  VE:
    CF,CG,CJ,CK,VA,VB,VC,VE,VG,VX,VY9,XL,XM,=VE2EM/M,=VER20250115,
    VE2[4];
Ukraine:                  16:  29:  EU:   50.00:   -30.00:    -2.0:  UR:
    EM,EN,EO,U5,UR,US,UT,UU,UV,UW,UX,UY,UZ,=KT5X/US0Q,=UR3IDD/MM(15),
    =UU9CW/LH;
";

    fn cty() -> Cty {
        Cty::parse(EXCERPT).unwrap()
    }

    fn prefix_of(call: &str) -> Option<String> {
        cty().lookup(call).map(|p| p.entity.primary_prefix.clone())
    }

    #[test]
    fn plain_callsigns_find_their_entity() {
        for (call, prefix) in [
            ("UR3PKI", "UR"),
            ("ur3pki", "UR"),
            ("US5WE", "UR"),
            ("EM0U", "UR"),
            ("JA1ABC", "JA"),
            ("7K1XYZ", "JA"),
            ("8N3HQ", "JA"),
            ("K1ABC", "K"),
            ("W9XYZ", "K"),
            ("AA2TT", "KH6"), // listed whole: a mainland prefix, a station in Hawaii
            ("KH6ABC", "KH6"),
            ("DL1ABC", "DL"),
            ("EA3AB", "EA"),
        ] {
            assert_eq!(prefix_of(call).as_deref(), Some(prefix), "{call}");
        }
        assert_eq!(prefix_of("ZZ9ZZZ"), None);
        assert_eq!(prefix_of(""), None);
    }

    #[test]
    fn compound_callsigns_find_the_entity_they_operate_from() {
        for (call, prefix) in [
            ("DL/K1ABC", "DL"),
            ("K1ABC/DL", "DL"),
            ("PJ4/K1ABC", "PJ4"),
            ("K1ABC/KH6", "KH6"),
            ("KH6/UR3PKI", "KH6"),
            ("EA3/F1UGD/P", "EA"),
            ("F1UGD/P", "F"),
            ("UR3PKI/QRP", "UR"),
            ("UR3PKI/M", "UR"),
            ("K1ABC/4", "K"),
            ("JA1ABC/LH", "JA"),
            ("F/DL5SE/LH", "F"), // listed whole
            ("KT5X/US0Q", "UR"), // listed whole, though its shorter side is a US callsign
            ("W1AW/KG4", "KG4"),
        ] {
            assert_eq!(prefix_of(call).as_deref(), Some(prefix), "{call}");
        }
    }

    #[test]
    fn a_station_at_sea_or_in_the_air_is_in_no_entity() {
        assert_eq!(prefix_of("UR3PKI/MM"), None);
        assert_eq!(prefix_of("K1ABC/AM"), None);
        // Even one the file lists whole: WSJT-X asks first whether it is at sea.
        assert_eq!(prefix_of("UR3IDD/MM"), None);
    }

    #[test]
    fn guantanamo_is_only_two_letter_suffixes() {
        assert_eq!(prefix_of("KG4AB").as_deref(), Some("KG4"));
        assert_eq!(prefix_of("KG4AC").as_deref(), Some("KG4"));
        assert_eq!(prefix_of("KG4A").as_deref(), Some("K"));
        assert_eq!(prefix_of("KG4ABC").as_deref(), Some("K"));
    }

    #[test]
    fn a_wae_entity_counts_as_its_dxcc_entity() {
        let cty = cty();
        let sicily = cty.lookup("IT9ABC").unwrap();
        assert_eq!(sicily.entity.primary_prefix, "I");
        assert_eq!(sicily.entity.name, "Italy");
        // The callsign's own place is still Sicily's, and so is the entity it is listed under.
        assert_eq!(sicily.latitude, 37.5);
        assert_eq!(sicily.listed.primary_prefix, "IT9");
        assert_eq!(cty.lookup("I1ABC").unwrap().listed.primary_prefix, "I");
        assert!(cty.entities().all(|e| !e.wae_only));
        assert_eq!(cty.entities().count(), 11);
        assert_eq!(cty.lookup("II9HQ").unwrap().entity.primary_prefix, "I");
        assert!(cty.entity("IT9").unwrap().wae_only);
    }

    #[test]
    fn a_line_of_the_list_can_set_zones_apart() {
        let cty = cty();
        let k0 = cty.lookup("K0ABC").unwrap();
        assert_eq!((k0.cq_zone, k0.itu_zone), (4, 7));
        assert_eq!(k0.entity.primary_prefix, "K");
        let k1 = cty.lookup("K1ABC").unwrap();
        assert_eq!((k1.cq_zone, k1.itu_zone), (5, 8));
        let ve2 = cty.lookup("VE2ABC").unwrap();
        assert_eq!((ve2.cq_zone, ve2.itu_zone), (5, 4));
    }

    #[test]
    fn the_entity_carries_what_the_file_says() {
        let cty = cty();
        let ur = cty.entity("UR").unwrap();
        assert_eq!(ur.name, "Ukraine");
        assert_eq!(ur.continent, Continent::Europe);
        assert_eq!((ur.cq_zone, ur.itu_zone), (16, 29));
        assert_eq!((ur.latitude, ur.longitude), (50.0, 30.0));
        assert_eq!(ur.utc_offset, 2.0);
        let k = cty.entity("K").unwrap();
        assert_eq!(k.longitude, -91.87);
        assert_eq!(k.utc_offset, -5.0);
        assert_eq!(cty.version(), Some("VER20250115"));
    }

    #[test]
    fn effective_prefix_follows_wsjtx() {
        for (call, prefix) in [
            ("UR3PKI", "UR3PKI"),
            ("DL/UR3PKI", "DL"),
            ("UR3PKI/DL", "DL"),
            ("UR3PKI/P", "UR3PKI"),
            ("UR3PKI/QRP", "UR3PKI"),
            ("UR3PKI/LGT", "UR3PKI"),
            ("UR3PKI/7", "UR3PKI"),
            ("VP2E/K1ABC", "VP2E"),
            ("EA3/F1UGD/P", "EA3"),
        ] {
            assert_eq!(effective_prefix(call), prefix, "{call}");
        }
    }

    #[test]
    fn a_damaged_file_says_where() {
        let err = Cty::parse("Ukraine: 16: 29: XX: 50.00: -30.00: -2.0: UR:\n UR;\n").unwrap_err();
        assert_eq!(err.line, 1);
        let err = Cty::parse("Ukraine: 16: 29: EU: 50.00: -30.00: -2.0: UR:\n UR,\n").unwrap_err();
        assert_eq!(err.line, 1);
        let err =
            Cty::parse("Ukraine: 16: 29: EU: 50.00: -30.00: -2.0: UR:\n UR(x);\n").unwrap_err();
        assert_eq!(err.line, 1);
    }

    /// The whole file, when `FTS_CTY_DAT` names one: `FTS_CTY_DAT=.../cty.dat cargo test -p fts-core`.
    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "the test reads the file it is given; the crate itself reads none"
    )]
    fn a_whole_cty_dat_reads() {
        let Some(path) = option_env!("FTS_CTY_DAT") else {
            return;
        };
        let text = std::fs::read_to_string(path).unwrap();
        let cty = Cty::parse(&text).unwrap();
        assert!(cty.entities().count() > 330, "{}", cty.entities().count());
        for (call, prefix) in [
            ("UR3PKI", "UR"),
            ("JA1ABC", "JA"),
            ("K1ABC", "K"),
            ("DL/K1ABC", "DL"),
            ("PJ4/K1ABC", "PJ4"),
            ("EA3/F1UGD/P", "EA"),
            ("R1941MB", "UA"),
            ("IT9ABC", "I"),
        ] {
            assert_eq!(
                cty.lookup(call).map(|p| p.entity.primary_prefix.as_str()),
                Some(prefix),
                "{call}"
            );
        }
    }

    /// Something like `cty.dat`: an entity's line of eight fields, a list of prefixes with what
    /// overrides them, and whatever else a file may hold in their place.
    fn cty_like() -> impl Strategy<Value = String> {
        let field = prop_oneof!["[A-Za-z0-9 .*-]{0,8}", "\\PC{0,6}"];
        let entity = prop::collection::vec(field, 8..10).prop_map(|fields| fields.join(":"));
        let item = prop_oneof![
            "=?[A-Z0-9/]{1,6}",
            "[A-Z0-9=/(){}<>\\[\\]~. -]{0,12}",
            "\\PC{0,6}",
        ];
        let list = (prop::collection::vec(item, 0..6), any::<bool>()).prop_map(|(items, ended)| {
            format!("    {}{}", items.join(","), if ended { ";" } else { "" })
        });
        let line = prop_oneof![entity, list, "\\PC{0,20}"];
        prop::collection::vec(line, 0..8).prop_map(|lines| lines.join("\n"))
    }

    proptest! {
        /// `cty.dat` is a file from elsewhere: whatever it holds is read or refused, and what
        /// was read places a callsign or does not.
        #[test]
        fn any_text_reads_as_cty_dat_or_is_refused(text in cty_like(), call in "[A-Z0-9/]{0,10}") {
            if let Ok(cty) = Cty::parse(&text) {
                let _ = cty.lookup(&call);
            }
        }

        /// A callsign comes off the air, from another program or from the operator: any text is
        /// placed or is not.
        #[test]
        fn any_text_is_looked_up_as_a_callsign(call in prop_oneof!["[A-Za-z0-9/]{0,12}", "\\PC{0,12}"]) {
            let cty = Cty::parse(EXCERPT).unwrap();
            let _ = cty.lookup(&call);
            prop_assert!(call.contains(effective_prefix(&call)));
        }
    }
}
