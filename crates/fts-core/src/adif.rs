// SPDX-License-Identifier: GPL-3.0-only
//! The ADIF log: what was worked before, and the record of a new QSO.
//!
//! Records are written the way WSJT-X 3.0.2 writes them (`logbook/logbook.cpp`,
//! `LogBook::QSOToADIF`), so that a log kept here reads in WSJT-X, in loggers and on
//! uahamaward.com as one of WSJT-X's does. Reading follows WSJT-X's `logbook/WorkedBefore.cpp`:
//! an optional header up to `<EOH>`, then records up to `<EOR>`, and FT4, which ADIF files as a
//! submode of MFSK, under its own name. Nothing here touches a file: the engine reads and appends.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::borrow::Borrow;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::Hash;

use crate::Mode;
use crate::cty::{Continent, Cty};
use crate::grid::Grid;

/// One record of an ADIF file: its fields in the order they came, names in lower case.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    fields: Vec<(String, String)>,
}

impl Record {
    /// The value of the field `name` (any case), if the record has it.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// The band, in lower case: the `BAND` field, or the band of `FREQ` when there is none.
    pub fn band(&self) -> Option<String> {
        if let Some(b) = self.get("band").map(str::trim).filter(|b| !b.is_empty()) {
            Some(b.to_ascii_lowercase())
        } else {
            let mhz: f64 = self.get("freq")?.trim().parse().ok()?;
            whole_hz(mhz * 1e6).and_then(band_of).map(str::to_string)
        }
    }

    /// The mode, in upper case, with FT4 and the other submodes of MFSK under their own names.
    pub fn mode(&self) -> Option<String> {
        let mode = self
            .get("mode")
            .map(str::trim)
            .unwrap_or("")
            .to_ascii_uppercase();
        let submode = self
            .get("submode")
            .map(str::trim)
            .unwrap_or("")
            .to_ascii_uppercase();
        let mode = if (mode.is_empty() || mode == "MFSK") && !submode.is_empty() {
            submode
        } else {
            mode
        };
        (!mode.is_empty()).then_some(mode)
    }
}

/// The records of an ADIF file. A header is whatever comes before `<EOH>` when the text does not
/// start with a field. A field whose length cannot be read is passed over, and so is anything
/// after the last `<EOR>`.
pub fn parse(text: &str) -> Vec<Record> {
    let chars: Vec<char> = text.chars().collect();
    let lower = |c: &[char]| c.iter().collect::<String>().to_ascii_lowercase();
    let mut i = 0;
    if chars.iter().find(|c| !c.is_whitespace()) != Some(&'<') {
        match find_tag(&chars, "<eoh>") {
            Some(at) => i = at + 5,
            None => return Vec::new(),
        }
    }
    let mut records = Vec::new();
    let mut record = Record::default();
    while let Some(open) = chars[i..].iter().position(|&c| c == '<').map(|p| p + i) {
        let Some(close) = chars[open..]
            .iter()
            .position(|&c| c == '>')
            .map(|p| p + open)
        else {
            break;
        };
        let tag = lower(&chars[open + 1..close]);
        i = close + 1;
        if tag == "eor" {
            if !record.fields.is_empty() {
                records.push(std::mem::take(&mut record));
            }
            continue;
        }
        let mut parts = tag.split(':');
        let (Some(name), Some(Ok(len))) = (
            parts.next(),
            parts.next().map(|l| l.trim().parse::<usize>()),
        ) else {
            continue;
        };
        let end = i.saturating_add(len).min(chars.len());
        let value: String = chars[i..end].iter().collect();
        i = end;
        record.fields.push((name.trim().to_string(), value));
    }
    records
}

fn find_tag(chars: &[char], tag: &str) -> Option<usize> {
    let tag: Vec<char> = tag.chars().collect();
    chars
        .windows(tag.len())
        .position(|w| w.iter().zip(&tag).all(|(a, b)| a.eq_ignore_ascii_case(b)))
}

/// `x` Hz to the nearest whole hertz, or `None` where it is no frequency: not a number, below
/// zero, or more than a `u64` holds. A log file, a transceiver or rigctld may say anything.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a whole number from 0 to below 2^64, which a u64 holds"
)]
pub fn whole_hz(x: f64) -> Option<u64> {
    let hz = x.round();
    (0.0..2f64.powi(64)).contains(&hz).then_some(hz as u64)
}

/// The ADIF band (`20m`) of a frequency, by the ranges of the ADIF 3.1 band list from 2190 m to
/// 23 cm.
pub fn band_of(hz: u64) -> Option<&'static str> {
    const BANDS: [(&str, u64, u64); 20] = [
        ("2190m", 135_700, 137_800),
        ("630m", 472_000, 479_000),
        ("560m", 501_000, 504_000),
        ("160m", 1_800_000, 2_000_000),
        ("80m", 3_500_000, 4_000_000),
        ("60m", 5_060_000, 5_450_000),
        ("40m", 7_000_000, 7_300_000),
        ("30m", 10_100_000, 10_150_000),
        ("20m", 14_000_000, 14_350_000),
        ("17m", 18_068_000, 18_168_000),
        ("15m", 21_000_000, 21_450_000),
        ("12m", 24_890_000, 24_990_000),
        ("10m", 28_000_000, 29_700_000),
        ("8m", 40_000_000, 45_000_000),
        ("6m", 50_000_000, 54_000_000),
        ("4m", 70_000_000, 71_000_000),
        ("2m", 144_000_000, 148_000_000),
        ("1.25m", 222_000_000, 225_000_000),
        ("70cm", 420_000_000, 450_000_000),
        ("23cm", 1_240_000_000, 1_300_000_000),
    ];
    BANDS
        .iter()
        .find(|(_, lo, hi)| (*lo..=*hi).contains(&hz))
        .map(|(name, _, _)| *name)
}

/// A moment in UTC, to the second.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UtcTime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl UtcTime {
    /// The moment `seconds` after 1970-01-01 00:00:00 UTC.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "civil_from_days keeps the day in 1 to 31 and the month in 1 to 12, and the time of day below 86 400 s; a year past an i32, two billion years away, wraps"
    )]
    pub fn from_unix(seconds: i64) -> Self {
        let days = seconds.div_euclid(86_400);
        let of_day = seconds.rem_euclid(86_400);
        // Howard Hinnant's `civil_from_days`.
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
        UtcTime {
            year,
            month,
            day,
            hour: (of_day / 3600) as u8,
            minute: (of_day % 3600 / 60) as u8,
            second: (of_day % 60) as u8,
        }
    }

    /// `YYYYMMDD`, as ADIF has a date.
    pub fn adif_date(&self) -> String {
        format!("{:04}{:02}{:02}", self.year, self.month, self.day)
    }

    /// `HHMMSS`, as ADIF has a time.
    pub fn adif_time(&self) -> String {
        format!("{:02}{:02}{:02}", self.hour, self.minute, self.second)
    }

    /// The seconds since 1970-01-01 00:00:00 UTC: [`UtcTime::from_unix`] undone.
    pub fn to_unix(self) -> i64 {
        // Howard Hinnant's `days_from_civil`.
        let (m, d) = (i64::from(self.month), i64::from(self.day));
        let y = i64::from(self.year) - i64::from(m <= 2);
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        days * 86_400
            + i64::from(self.hour) * 3600
            + i64::from(self.minute) * 60
            + i64::from(self.second)
    }

    /// `dd/MM/yyyy HH:mm:ss`, as WSJT-X's "Log QSO" window shows the start and the end.
    pub fn text(&self) -> String {
        format!(
            "{:02}/{:02}/{:04} {:02}:{:02}:{:02}",
            self.day, self.month, self.year, self.hour, self.minute, self.second
        )
    }

    /// What [`UtcTime::text`] writes, read back; `None` for a moment there is no such.
    pub fn parse_text(text: &str) -> Option<UtcTime> {
        let (date, time) = text.trim().split_once(char::is_whitespace)?;
        let date: Vec<&str> = date.split('/').collect();
        let time: Vec<&str> = time.trim().split(':').collect();
        let [day, month, year] = date[..] else {
            return None;
        };
        let [hour, minute, second] = time[..] else {
            return None;
        };
        let t = UtcTime {
            year: year.parse().ok()?,
            month: month.parse().ok()?,
            day: day.parse().ok()?,
            hour: hour.parse().ok()?,
            minute: minute.parse().ok()?,
            second: second.parse().ok()?,
        };
        // The 31st of April or 25 o'clock turns into another moment and back.
        (UtcTime::from_unix(t.to_unix()) == t).then_some(t)
    }
}

/// A finished QSO, as it goes into the log.
#[derive(Clone, Debug, PartialEq)]
pub struct Qso {
    pub call: String,
    /// The square the station sent, if it sent one.
    pub grid: Option<Grid>,
    pub mode: Mode,
    /// The reports as sent and as received: `-10`, `+05`.
    pub rst_sent: String,
    pub rst_rcvd: String,
    /// When the QSO started and when it ended.
    pub start: UtcTime,
    pub end: UtcTime,
    /// The frequency transmitted on: the dial plus the audio offset, as WSJT-X logs it.
    pub freq_hz: u64,
    pub my_call: String,
    pub my_grid: Option<Grid>,
    /// What WSJT-X's "Log QSO" window adds when the operator fills it in; left out when empty.
    pub tx_power: String,
    pub comment: String,
    pub name: String,
}

impl Qso {
    /// The ADIF band of the QSO.
    pub fn band(&self) -> Option<&'static str> {
        band_of(self.freq_hz)
    }

    /// The record, one line ending with `<eor>`, field for field as WSJT-X writes it.
    pub fn to_adif(&self) -> String {
        let mut t = String::new();
        let mut field = |name: &str, value: &str| {
            if !t.is_empty() {
                t.push(' ');
            }
            let _ = write!(t, "<{name}:{}>{value}", value.chars().count());
        };
        field("call", &self.call);
        field(
            "gridsquare",
            &self.grid.map(|g| g.to_string()).unwrap_or_default(),
        );
        match self.mode.adif() {
            (mode, None) => field("mode", mode),
            (mode, Some(submode)) => {
                field("mode", mode);
                field("submode", submode);
            }
        }
        field("rst_sent", &self.rst_sent);
        field("rst_rcvd", &self.rst_rcvd);
        field("qso_date", &self.start.adif_date());
        field("time_on", &self.start.adif_time());
        field("qso_date_off", &self.end.adif_date());
        field("time_off", &self.end.adif_time());
        field("band", self.band().unwrap_or(""));
        field("freq", &format!("{:.6}", self.freq_hz as f64 / 1e6));
        field("station_callsign", &self.my_call);
        if let Some(grid) = self.my_grid {
            field("my_gridsquare", &grid.to_string());
        }
        // In WSJT-X's order (`LogBook::QSOToADIF`).
        for (name, value) in [
            ("tx_pwr", &self.tx_power),
            ("comment", &self.comment),
            ("name", &self.name),
        ] {
            if !value.is_empty() {
                field(name, value);
            }
        }
        t.push_str(" <eor>");
        t
    }
}

/// The header of a new log file.
pub fn header() -> String {
    "ft-station ADIF log\n<adif_ver:5>3.1.4 <programid:10>ft-station <eoh>\n".to_string()
}

/// Where something counts as worked, as WSJT-X's `WorkedBefore` looks it up: on a band or on
/// any, in a mode or in any.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct On<'a> {
    /// `20m`; `None` for any band.
    pub band: Option<&'a str>,
    /// `FT8`; `None` for any mode.
    pub mode: Option<&'a str>,
}

impl<'a> On<'a> {
    /// On `band` in `mode`.
    pub fn band_mode(band: &'a str, mode: &'a str) -> Self {
        On {
            band: Some(band),
            mode: Some(mode),
        }
    }
}

/// What was worked before, as WSJT-X's `logbook/WorkedBefore.cpp` keeps it: callsigns, DXCC
/// entities, squares and their fields, continents and zones, each with the bands and modes it
/// was worked on.
#[derive(Clone, Debug, Default)]
pub struct Worked {
    calls: Seen<String>,
    /// By primary prefix.
    entities: Seen<String>,
    /// By primary prefix, with DARC's own WAE entities apart: Sicily, not Italy.
    listed: Seen<String>,
    squares: Seen<String>,
    fields: Seen<String>,
    continents: Seen<Continent>,
    cq_zones: Seen<u8>,
    itu_zones: Seen<u8>,
    qsos: usize,
}

/// Things worked, each with the bands (lower case) and modes (upper case) it was worked on.
#[derive(Clone, Debug)]
struct Seen<K>(HashMap<K, Vec<(String, String)>>);

impl<K> Default for Seen<K> {
    fn default() -> Self {
        Seen(HashMap::new())
    }
}

impl<K: Hash + Eq> Seen<K> {
    fn add(&mut self, what: K, band: &str, mode: &str) {
        let on = (band.to_ascii_lowercase(), mode.to_ascii_uppercase());
        let list = self.0.entry(what).or_default();
        if !list.contains(&on) {
            list.push(on);
        }
    }

    fn has<Q: Hash + Eq + ?Sized>(&self, what: &Q, on: On) -> bool
    where
        K: Borrow<Q>,
    {
        self.0.get(what).is_some_and(|list| {
            list.iter().any(|(band, mode)| {
                on.band.is_none_or(|b| band.eq_ignore_ascii_case(b))
                    && on.mode.is_none_or(|m| mode.eq_ignore_ascii_case(m))
            })
        })
    }
}

impl Worked {
    /// Everything in the log `text`, the entities by `cty`. A record without a callsign is passed
    /// over, as WSJT-X passes it over; one without a band or a mode counts on no band or in no
    /// mode, as in WSJT-X.
    pub fn from_log(text: &str, cty: &Cty) -> Self {
        let mut worked = Worked::default();
        for r in parse(text) {
            if let Some(call) = r.get("call") {
                let grid = r
                    .get("gridsquare")
                    .and_then(|g| Grid::parse(g.get(..4).unwrap_or(g)));
                let band = r.band().unwrap_or_default();
                worked.add(call, grid, &band, &r.mode().unwrap_or_default(), cty);
            }
        }
        worked
    }

    /// Add a QSO with `call` on `band` (`20m`) in `mode` (`FT8`).
    pub fn add(&mut self, call: &str, grid: Option<Grid>, band: &str, mode: &str, cty: &Cty) {
        let call = call.trim().to_ascii_uppercase();
        if call.is_empty() {
            return;
        }
        if let Some(place) = cty.lookup(&call) {
            let entity = &place.entity.primary_prefix;
            self.entities.add(entity.clone(), band, mode);
            self.listed
                .add(place.listed.primary_prefix.clone(), band, mode);
            self.continents.add(place.continent, band, mode);
            self.cq_zones.add(place.cq_zone, band, mode);
            self.itu_zones.add(place.itu_zone, band, mode);
        }
        if let Some(grid) = grid {
            let square = grid.square();
            self.squares.add(square.to_string(), band, mode);
            self.fields.add(square[..2].to_string(), band, mode);
        }
        self.calls.add(call, band, mode);
        self.qsos += 1;
    }

    /// Add a QSO just logged.
    pub fn add_qso(&mut self, qso: &Qso, cty: &Cty) {
        if let Some(band) = qso.band() {
            self.add(&qso.call, qso.grid, band, qso.mode.name(), cty);
        }
    }

    /// The QSOs counted: WSJT-X's "worked-before records".
    pub fn qsos(&self) -> usize {
        self.qsos
    }

    pub fn call(&self, call: &str, on: On) -> bool {
        self.calls
            .has(call.trim().to_ascii_uppercase().as_str(), on)
    }

    /// Whether the DXCC entity of primary prefix `entity` was worked.
    pub fn entity(&self, entity: &str, on: On) -> bool {
        self.entities.has(entity, on)
    }

    /// Whether the entity of primary prefix `entity` was worked, DARC's own WAE entities apart: a
    /// QSO with Sicily counts for Sicily here, not for Italy.
    pub fn listed(&self, entity: &str, on: On) -> bool {
        self.listed.has(entity, on)
    }

    pub fn square(&self, grid: Grid, on: On) -> bool {
        self.squares.has(grid.square(), on)
    }

    /// Whether a square in the field of `grid` (its two letters) was worked.
    pub fn field(&self, grid: Grid, on: On) -> bool {
        self.fields.has(&grid.square()[..2], on)
    }

    pub fn continent(&self, continent: Continent, on: On) -> bool {
        self.continents.has(&continent, on)
    }

    pub fn cq_zone(&self, zone: u8, on: On) -> bool {
        self.cq_zones.has(&zone, on)
    }

    pub fn itu_zone(&self, zone: u8, on: On) -> bool {
        self.itu_zones.has(&zone, on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cty::tests::EXCERPT;
    use proptest::prelude::*;

    /// Two records as WSJT-X 3.0.2 writes them, after a header of another program.
    const LOG: &str = "\
Exported by some logger
<adif_ver:5>3.1.4 <EOH>
<call:5>K1ABC <gridsquare:4>FN42 <mode:3>FT8 <rst_sent:3>-10 <rst_rcvd:3>-12 <qso_date:8>20261203 <time_on:6>072115 <qso_date_off:8>20261203 <time_off:6>072245 <band:3>20m <freq:9>14.075512 <station_callsign:6>UR3PKI <my_gridsquare:4>KN29 <eor>
<call:6>JA1XYZ <gridsquare:4>PM95 <mode:4>MFSK <submode:3>FT4 <rst_sent:3>+02 <rst_rcvd:3>-05 <qso_date:8>20261203 <time_on:6>091500 <qso_date_off:8>20261203 <time_off:6>091530 <freq:9>14.081200 <station_callsign:6>UR3PKI <EOR>
<call:3>bad";

    #[test]
    fn records_read_with_their_fields() {
        let records = parse(LOG);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].get("CALL"), Some("K1ABC"));
        assert_eq!(records[0].get("time_on"), Some("072115"));
        assert_eq!(records[0].band().as_deref(), Some("20m"));
        assert_eq!(records[0].mode().as_deref(), Some("FT8"));
        // No BAND field: the band of the frequency. FT4 under its own name.
        assert_eq!(records[1].band().as_deref(), Some("20m"));
        assert_eq!(records[1].mode().as_deref(), Some("FT4"));
    }

    #[test]
    fn a_log_without_a_header_reads_too() {
        let records = parse("<call:5>K1ABC <band:3>20m <mode:3>FT8 <eor>\n");
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].get("call"), Some("K1ABC"));
        // A header that never ends holds no records.
        assert!(parse("Just text, no header end").is_empty());
    }

    #[test]
    fn a_value_is_as_long_as_its_field_says() {
        let r = &parse("<comment:7:S>ab<c>de <call:5>K1ABC<eor>")[0];
        assert_eq!(r.get("comment"), Some("ab<c>de"));
        assert_eq!(r.get("call"), Some("K1ABC"));
        let r = &parse("<name:4>Νίκος <call:5>K1ABC<eor>")[0];
        assert_eq!(r.get("name"), Some("Νίκο"));
    }

    /// A frequency is a whole number of hertz, and what is no frequency is none.
    #[test]
    fn a_frequency_is_whole_hertz_or_none() {
        assert_eq!(whole_hz(14_074_000.4), Some(14_074_000));
        assert_eq!(whole_hz(14_074_000.5), Some(14_074_001));
        assert_eq!(whole_hz(-0.4), Some(0));
        let past_u64 = 2f64.powi(64);
        assert_eq!(whole_hz(past_u64 - 2048.0), Some(u64::MAX - 2047));
        for x in [
            -1.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            past_u64,
            1e30,
        ] {
            assert_eq!(whole_hz(x), None, "{x}");
        }
    }

    #[test]
    fn what_was_worked_is_known_by_band_and_mode() {
        let cty = Cty::parse(EXCERPT).unwrap();
        let worked = Worked::from_log(LOG, &cty);
        let on = On::band_mode;
        assert_eq!(worked.qsos(), 2);
        assert!(worked.call("K1ABC", on("20m", "FT8")));
        assert!(worked.call("k1abc", on("20M", "ft8")));
        assert!(!worked.call("K1ABC", on("40m", "FT8")));
        assert!(!worked.call("K1ABC", on("20m", "FT4")));
        assert!(worked.entity("K", on("20m", "FT8")));
        assert!(worked.entity("JA", on("20m", "FT4")));
        assert!(!worked.entity("JA", on("20m", "FT8")));
        let fn42 = Grid::parse("FN42").unwrap();
        assert!(worked.square(fn42, on("20m", "FT8")));
        assert!(worked.square(Grid::parse("FN42xx").unwrap(), on("20m", "FT8")));
        assert!(!worked.square(Grid::parse("FN43").unwrap(), on("20m", "FT8")));
        // On any band, in any mode: WSJT-X's "New DXCC" without "on Band", and without
        // "Highlight by Mode".
        let anywhere = On::default();
        assert!(worked.call(
            "K1ABC",
            On {
                band: Some("20m"),
                mode: None
            }
        ));
        assert!(worked.call(
            "K1ABC",
            On {
                band: None,
                mode: Some("FT8")
            }
        ));
        assert!(!worked.call(
            "K1ABC",
            On {
                band: None,
                mode: Some("FT4")
            }
        ));
        assert!(worked.entity("JA", anywhere) && !worked.entity("DL", anywhere));
        // The field of a square, the continent and the zones of the station's place.
        assert!(worked.field(Grid::parse("FN31").unwrap(), anywhere));
        assert!(!worked.field(Grid::parse("FM31").unwrap(), anywhere));
        assert!(worked.continent(Continent::Asia, on("20m", "FT4")));
        assert!(!worked.continent(Continent::Asia, on("20m", "FT8")));
        assert!(!worked.continent(Continent::Europe, anywhere));
        assert!(worked.cq_zone(5, anywhere) && worked.itu_zone(8, anywhere));
        assert!(worked.cq_zone(25, anywhere) && !worked.cq_zone(14, anywhere));
        assert!(worked.itu_zone(45, anywhere) && !worked.itu_zone(28, anywhere));
    }

    #[test]
    fn a_wae_entity_is_kept_both_ways() {
        let cty = Cty::parse(EXCERPT).unwrap();
        let log = "<call:6>IT9ABC <band:3>20m <mode:3>FT8 <eor> <call:5>K1ABC <eor>";
        let worked = Worked::from_log(log, &cty);
        let anywhere = On::default();
        // Sicily is Italy for DXCC, and Sicily apart from Italy for WAE.
        assert!(worked.entity("I", anywhere) && !worked.entity("IT9", anywhere));
        assert!(worked.listed("IT9", anywhere) && !worked.listed("I", anywhere));
        // A record with no band and no mode counts on no band and in no mode, as WSJT-X's does.
        assert_eq!(worked.qsos(), 2);
        assert!(worked.call("K1ABC", anywhere));
        assert!(!worked.call(
            "K1ABC",
            On {
                band: Some("20m"),
                mode: None
            }
        ));
        assert!(!worked.call(
            "K1ABC",
            On {
                band: None,
                mode: Some("FT8")
            }
        ));
    }

    fn qso() -> Qso {
        Qso {
            call: "K1ABC".into(),
            grid: Grid::parse("FN42"),
            mode: Mode::Ft8,
            rst_sent: "-10".into(),
            rst_rcvd: "-12".into(),
            start: UtcTime::from_unix(1_796_282_475),
            end: UtcTime::from_unix(1_796_282_565),
            freq_hz: 14_075_512,
            my_call: "UR3PKI".into(),
            my_grid: Grid::parse("KN29"),
            tx_power: String::new(),
            comment: String::new(),
            name: String::new(),
        }
    }

    #[test]
    fn a_qso_is_written_as_wsjtx_writes_it() {
        assert_eq!(
            qso().to_adif(),
            "<call:5>K1ABC <gridsquare:4>FN42 <mode:3>FT8 <rst_sent:3>-10 <rst_rcvd:3>-12 \
             <qso_date:8>20261203 <time_on:6>072115 <qso_date_off:8>20261203 <time_off:6>072245 \
             <band:3>20m <freq:9>14.075512 <station_callsign:6>UR3PKI <my_gridsquare:4>KN29 <eor>"
        );
        let ft4 = Qso {
            mode: Mode::Ft4,
            grid: None,
            ..qso()
        };
        assert!(
            ft4.to_adif()
                .contains("<gridsquare:0> <mode:4>MFSK <submode:3>FT4 ")
        );
        // What the operator wrote into "Log QSO", after the station, as WSJT-X writes it.
        let filled = Qso {
            tx_power: "50".into(),
            comment: "Δοκιμή, 73".into(),
            name: "John".into(),
            ..qso()
        };
        assert!(filled.to_adif().ends_with(
            "<my_gridsquare:4>KN29 <tx_pwr:2>50 <comment:10>Δοκιμή, 73 <name:4>John <eor>"
        ));
    }

    #[test]
    fn a_written_qso_reads_back() {
        let cty = Cty::parse(EXCERPT).unwrap();
        let text = header() + &qso().to_adif() + "\n";
        let worked = Worked::from_log(&text, &cty);
        assert!(worked.call("K1ABC", On::band_mode("20m", "FT8")));
        let mut more = Worked::default();
        more.add_qso(&qso(), &cty);
        assert!(more.entity("K", On::band_mode("20m", "FT8")));
    }

    #[test]
    fn unix_time_turns_into_a_date() {
        let t = UtcTime::from_unix(0);
        assert_eq!((t.year, t.month, t.day, t.hour), (1970, 1, 1, 0));
        let t = UtcTime::from_unix(1_796_282_475);
        assert_eq!(
            (t.adif_date(), t.adif_time()),
            ("20261203".into(), "072115".into())
        );
        // Back to the second, and as "Log QSO" writes it.
        assert_eq!(t.to_unix(), 1_796_282_475);
        assert_eq!(t.text(), "03/12/2026 07:21:15");
        assert_eq!(UtcTime::parse_text(" 03/12/2026  07:21:15 "), Some(t));
        for wrong in [
            "31/04/2026 07:21:15",
            "03/12/2026 25:00:00",
            "03/12/2026",
            "x",
        ] {
            assert_eq!(UtcTime::parse_text(wrong), None, "{wrong}");
        }
        assert_eq!(UtcTime::from_unix(-1).to_unix(), -1);
        // 2024 was a leap year.
        let t = UtcTime::from_unix(1_709_164_800);
        assert_eq!(t.adif_date(), "20240229");
    }

    /// Something like a log: fields whose lengths are any number, the tags that end a record
    /// and a header, and whatever else a file may hold.
    fn log_like() -> impl Strategy<Value = String> {
        let field = |len: BoxedStrategy<String>| {
            ("[A-Za-z_]{1,10}", len, "\\PC{0,8}")
                .prop_map(|(name, len, value)| format!("<{name}:{len}>{value}"))
        };
        let piece = prop_oneof![
            field((0usize..12).prop_map(|n| n.to_string()).boxed()),
            // The largest numbers a length reads as: what is added to them must not wrap.
            field(
                (usize::MAX - 64..=usize::MAX)
                    .prop_map(|n| n.to_string())
                    .boxed()
            ),
            field("[0-9]{0,24}(:[A-Za-z])?".boxed()),
            Just("<eor>".to_string()),
            Just("<EOH>".to_string()),
            "\\PC{0,12}",
            "[<>:0-9 ]{0,8}",
        ];
        prop::collection::vec(piece, 0..12).prop_map(|pieces| pieces.concat())
    }

    proptest! {
        /// A log comes from anywhere: whatever the text, it reads, and its records hold no more
        /// than the text has.
        #[test]
        fn any_text_reads_as_a_log(text in log_like()) {
            let held: usize = parse(&text)
                .iter()
                .flat_map(|r| &r.fields)
                .map(|(_, value)| value.chars().count())
                .sum();
            prop_assert!(held <= text.chars().count());
            let cty = Cty::parse(EXCERPT).unwrap();
            let _ = Worked::from_log(&text, &cty);
        }

        /// A time written is read back as it was; any other text is a time or none.
        #[test]
        fn a_time_written_reads_back(
            seconds in 0i64..253_402_300_800,
            text in prop_oneof!["\\PC{0,24}", "[0-9/: ]{0,24}"],
        ) {
            let t = UtcTime::from_unix(seconds);
            prop_assert_eq!(UtcTime::parse_text(&t.text()), Some(t));
            let _ = UtcTime::parse_text(&text);
        }
    }
}
