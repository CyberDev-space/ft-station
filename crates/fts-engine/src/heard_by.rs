// SPDX-License-Identifier: GPL-3.0-only
//! "Heard by": who hears this station. PSK Reporter's reception reports of its callsign, asked
//! for as its developer page says (`https://pskreporter.info/pskdev.html`): no more than once
//! every five minutes, five minutes after a transmission, so that every receiver has sent its
//! reports. Only the callsign goes out, and only while the operator has the panel ask.
//!
//! The query is the only thing this module does on the network; what the reports mean for the
//! panel is put together by the engine, with the stations that answered on the air.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use crate::api::{Balance, HeardBy, HeardStation, HeardVia};

pub const QUERY_URL: &str = "https://retrieve.pskreporter.info/query";
/// PSK Reporter asks for no more than one query in five minutes.
pub const ASK_EVERY_S: i64 = 300;
/// What the panel shows: the last half hour.
pub const KEEP_S: i64 = 1800;
/// Reports keep coming for a while after the last transmission: receivers send theirs every two
/// to five minutes.
pub const TRAIL_S: i64 = 600;

/// A reception report of this station, as PSK Reporter gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Reception {
    pub receiver: String,
    pub locator: String,
    /// The frequency it was heard on, Hz: the receiver's dial and the audio of the decode.
    pub frequency: u64,
    /// When, seconds since 1970: the receiver's time of the report.
    pub time_s: i64,
    pub mode: String,
    pub snr: Option<i32>,
}

/// PSK Reporter's answer: its last sequence number, for the next query, and the reports.
pub fn read(xml: &str) -> Result<(Option<u64>, Vec<Reception>), String> {
    if !xml.contains("<receptionReports") {
        let first = xml.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        return Err(format!(
            "PSK Reporter: unexpected answer: {}",
            first.chars().take(120).collect::<String>()
        ));
    }
    let mut seq = None;
    let mut reports = Vec::new();
    for tag in xml.split('<').skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        let (name, attrs) = tag
            .split_once(char::is_whitespace)
            .unwrap_or((tag.trim_end_matches('/'), ""));
        let attr = |key: &str| attribute(attrs, key);
        match name {
            "lastSequenceNumber" => seq = attr("value").and_then(|v| v.parse().ok()),
            "receptionReport" => {
                let (Some(receiver), Some(frequency), Some(time_s)) = (
                    attr("receiverCallsign"),
                    attr("frequency").and_then(|f| f.parse().ok()),
                    attr("flowStartSeconds").and_then(|t| t.parse().ok()),
                ) else {
                    continue;
                };
                reports.push(Reception {
                    receiver: receiver.to_ascii_uppercase(),
                    locator: attr("receiverLocator").unwrap_or_default(),
                    frequency,
                    time_s,
                    mode: attr("mode").unwrap_or_default(),
                    snr: attr("sNR").and_then(|s| s.parse().ok()),
                });
            }
            _ => {}
        }
    }
    Ok((seq, reports))
}

/// The value of `key="…"` among a tag's attributes.
fn attribute(attrs: &str, key: &str) -> Option<String> {
    let mut rest = attrs;
    while let Some(at) = rest.find(key) {
        let before = rest[..at].chars().next_back();
        let after = &rest[at + key.len()..];
        if before.is_none_or(char::is_whitespace)
            && let Some(value) = after.strip_prefix("=\"")
        {
            return value.split('"').next().map(str::to_string);
        }
        rest = after;
    }
    None
}

/// When to ask: five minutes after the first transmission, then every five minutes while the
/// station transmits and for a while after, then not until it transmits again.
#[derive(Clone, Copy, Debug, Default)]
pub struct Asking {
    last_tx: Option<i64>,
    next: Option<i64>,
    /// PSK Reporter's last sequence number: the next query asks for what came after it.
    pub seq: Option<u64>,
}

impl Asking {
    /// A transmission at `now`, seconds since 1970.
    pub fn transmitted(&mut self, now: i64) {
        self.last_tx = Some(now);
        if self.next.is_none() {
            self.next = Some(now + ASK_EVERY_S);
        }
    }

    pub fn due(&self, now: i64) -> bool {
        self.next.is_some_and(|n| now >= n)
    }

    /// Asked at `now`: again in five minutes while reports of the transmissions may still come.
    pub fn asked(&mut self, now: i64) {
        self.next = self
            .last_tx
            .filter(|t| now - t < TRAIL_S)
            .map(|_| now + ASK_EVERY_S);
    }
}

/// What the panel shows of `reports`, the last half hour of them at `now`: a line a station and
/// band, its last report with the last decibels it gave, the newest first.
pub fn sum_up(reports: &[HeardStation], now: i64) -> HeardBy {
    let mut stations: Vec<HeardStation> = Vec::new();
    let mut fresh: Vec<&HeardStation> =
        reports.iter().filter(|r| now - r.time_s < KEEP_S).collect();
    fresh.sort_by_key(|r| r.time_s);
    for r in fresh {
        match stations
            .iter_mut()
            .find(|s| s.call == r.call && s.band == r.band)
        {
            Some(s) => {
                let (snr, reports) = (r.snr.or(s.snr), s.reports + 1);
                let (grid, km) = if r.grid.is_empty() {
                    (s.grid.clone(), s.km)
                } else {
                    (r.grid.clone(), r.km)
                };
                *s = HeardStation {
                    grid,
                    km,
                    snr,
                    reports,
                    ..r.clone()
                };
            }
            None => stations.push(HeardStation {
                reports: 1,
                ..r.clone()
            }),
        }
    }
    stations.sort_by_key(|s| std::cmp::Reverse(s.time_s));
    let mut countries: Vec<&str> = stations
        .iter()
        .filter_map(|s| s.country.as_deref())
        .collect();
    countries.sort_unstable();
    countries.dedup();
    let farthest = stations
        .iter()
        .filter_map(|s| s.km.map(|km| (s.call.clone(), km)))
        .max_by_key(|(_, km)| *km);
    HeardBy {
        countries: u32::try_from(countries.len()).unwrap_or(u32::MAX),
        farthest,
        stations,
        ..HeardBy::default()
    }
}

/// The thread that asks: a callsign and the last sequence number in, PSK Reporter's answer out
/// through `on_answer`.
pub struct Fetcher {
    requests: Option<mpsc::Sender<(String, Option<u64>)>>,
    thread: Option<JoinHandle<()>>,
}

pub type Answer = Result<(Option<u64>, Vec<Reception>), String>;

impl Fetcher {
    pub fn start(on_answer: impl Fn(Answer) + Send + 'static) -> Fetcher {
        let (tx, rx) = mpsc::channel::<(String, Option<u64>)>();
        let thread = std::thread::Builder::new()
            .name("heard-by".into())
            .spawn(move || {
                let agent: ureq::Agent = ureq::Agent::config_builder()
                    .timeout_global(Some(Duration::from_secs(30)))
                    .build()
                    .into();
                for (call, seq) in rx {
                    let mut request = agent
                        .get(QUERY_URL)
                        .query("senderCallsign", &call)
                        .query("flowStartSeconds", format!("-{KEEP_S}"))
                        .query("rronly", "1");
                    if let Some(seq) = seq {
                        request = request.query("lastseqno", seq.to_string());
                    }
                    let answer = request
                        .call()
                        .map_err(|e| format!("PSK Reporter: {e}"))
                        .and_then(|mut r| {
                            r.body_mut()
                                .read_to_string()
                                .map_err(|e| format!("PSK Reporter: {e}"))
                        })
                        .and_then(|xml| read(&xml));
                    on_answer(answer);
                }
            })
            .ok();
        Fetcher {
            requests: Some(tx),
            thread,
        }
    }

    pub fn ask(&self, call: &str, seq: Option<u64>) {
        if let Some(tx) = &self.requests {
            let _ = tx.send((call.to_string(), seq));
        }
    }
}

impl Drop for Fetcher {
    fn drop(&mut self) {
        self.requests = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// How many stations [`balance`] weighs at least.
pub const BALANCE_MIN: usize = 6;
/// How much worse, dB, a station is heard than it hears for [`balance`] to call it weak.
pub const WEAK_DB: i32 = -8;

/// How the stations of the panel hear this one against how it hears them: the median of each
/// one's report less `heard`, how this station heard that one, over the lines that have both;
/// `None` with fewer than [`BALANCE_MIN`] of them. FT8UA's `HeardWeak.java` (uaro-radio/FT8UA):
/// the path is much the same both ways, so a station heard [`WEAK_DB`] worse than it hears, with
/// power like its neighbours', has its audio level and ALC, its antenna and SWR to look at.
/// FT8UA weighs the log's QSOs and PSK Reporter's reports of a day; this, the panel's half hour,
/// follows a change of power, audio level or antenna within the half hour.
pub fn balance(
    stations: &[HeardStation],
    heard: impl Fn(&HeardStation) -> Option<i32>,
) -> Option<Balance> {
    let mut d: Vec<i32> = stations
        .iter()
        .filter_map(|s| Some(s.snr?.saturating_sub(heard(s)?)))
        .collect();
    if d.len() < BALANCE_MIN {
        return None;
    }
    d.sort_unstable();
    let half = d.len() / 2;
    // Of an even count, the mean of the middle two, rounded toward zero.
    let db = if d.len().is_multiple_of(2) {
        i32::midpoint(d[half - 1], d[half])
    } else {
        d[half]
    };
    Some(Balance {
        db,
        stations: u32::try_from(d.len()).unwrap_or(u32::MAX),
        weak: db <= WEAK_DB,
    })
}

/// A line of the panel before it is summed up, as the engine makes it of a report.
pub fn station(call: &str, band: &str, time_s: i64, via: HeardVia) -> HeardStation {
    HeardStation {
        call: call.to_string(),
        band: band.to_string(),
        time_s,
        via,
        reports: 1,
        ..HeardStation::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// The shape of a real answer, with made-up stations.
    const ANSWER: &str = r#"<?xml version="1.0"?>
<receptionReports >
  <lastSequenceNumber value="76146102722"/>
  <maxFlowStartSeconds value="1797772144"/>
  <receptionReport receiverCallsign="ea8xyz" receiverLocator="IL27HX" senderCallsign="UR3PKI" senderLocator="KO21" frequency="14075986" flowStartSeconds="1797772141" mode="FT8" senderDXCC="Ukraine" senderDXCCCode="UR" senderDXCCLocator="KO50" sNR="-15" />
  <receptionReport receiverCallsign="K1ABC" receiverLocator="EN12sm93cj" senderCallsign="UR3PKI" senderLocator="KO21" frequency="14075990" flowStartSeconds="1797772140" mode="FT8" senderLotwUpload="2026-11-26" fractionalFrequency="0.5" sNR="-24" />
  <receptionReport receiverCallsign="G4XYZ" senderCallsign="UR3PKI" frequency="14075988" flowStartSeconds="1797772139" mode="FT8" />
  <receptionReport senderCallsign="UR3PKI" frequency="14075988" flowStartSeconds="1797772139" />
</receptionReports>
"#;

    #[test]
    fn psk_reporters_answer_is_read() {
        let (seq, reports) = read(ANSWER).unwrap();
        assert_eq!(seq, Some(76_146_102_722));
        assert_eq!(reports.len(), 3, "the one without a receiver is left out");
        assert_eq!(
            reports[0],
            Reception {
                receiver: "EA8XYZ".into(),
                locator: "IL27HX".into(),
                frequency: 14_075_986,
                time_s: 1_797_772_141,
                mode: "FT8".into(),
                snr: Some(-15),
            }
        );
        // "frequency" is not taken from "fractionalFrequency".
        assert_eq!(reports[1].frequency, 14_075_990);
        assert_eq!(reports[1].locator, "EN12sm93cj");
        assert_eq!((reports[2].snr, reports[2].locator.as_str()), (None, ""));
        // Nothing heard: no reports, and the sequence number all the same.
        let empty = "<?xml version=\"1.0\"?>\n<receptionReports >\n  <lastSequenceNumber value=\"7\"/>\n</receptionReports>\n";
        assert_eq!(read(empty), Ok((Some(7), Vec::new())));
        assert!(read("<html>Too many requests</html>").is_err());
    }

    #[test]
    fn it_asks_five_minutes_on_and_stops_after_the_last_transmission() {
        let mut a = Asking::default();
        assert!(!a.due(0), "nothing transmitted, nothing to ask");
        a.transmitted(1000);
        a.transmitted(1030);
        assert!(!a.due(1299));
        assert!(a.due(1300), "five minutes after the first");
        a.asked(1300);
        a.transmitted(1500);
        assert!(!a.due(1599));
        assert!(a.due(1600));
        // The last transmission at 1500: asked at 1600 and 1900, then no more.
        a.asked(1600);
        assert!(a.due(1900));
        a.asked(1900);
        assert!(a.due(2200));
        a.asked(2200);
        assert!(!a.due(10_000));
        a.transmitted(20_000);
        assert!(a.due(20_300));
    }

    #[test]
    fn a_station_is_a_line_with_its_last_report() {
        let r = |call: &str, band: &str, t: i64, snr: Option<i32>, km: Option<u32>| HeardStation {
            snr,
            km,
            country: Some(call[..1].to_string()),
            ..station(call, band, t, HeardVia::PskReporter)
        };
        let reports = [
            r("K1ABC", "20m", 1000, Some(-20), Some(7000)),
            r("K1ABC", "20m", 1300, Some(-14), None),
            r("K1ABC", "40m", 1100, Some(-9), None),
            r("DL1XYZ", "20m", 1200, None, Some(1500)),
            r("OLD", "20m", 1300 - KEEP_S, Some(0), Some(9000)),
        ];
        let h = sum_up(&reports, 1300);
        let lines: Vec<_> = h
            .stations
            .iter()
            .map(|s| (s.call.as_str(), s.band.as_str(), s.snr, s.km, s.reports))
            .collect();
        assert_eq!(
            lines,
            [
                ("K1ABC", "20m", Some(-14), Some(7000), 2),
                ("DL1XYZ", "20m", None, Some(1500), 1),
                ("K1ABC", "40m", Some(-9), None, 1),
            ]
        );
        assert_eq!(h.countries, 2);
        assert_eq!(h.farthest, Some(("K1ABC".into(), 7000)));
    }

    /// FT8UA's "you are heard weakly": their reports less this station's own of them, the
    /// median of six lines at least, weak from 8 dB worse. A line without a report, or of a
    /// station this one did not hear, is not weighed.
    #[test]
    fn how_they_hear_is_weighed_against_how_they_are_heard() {
        let line = |call: &str, snr: Option<i32>| HeardStation {
            snr,
            ..station(call, "20m", 1000, HeardVia::PskReporter)
        };
        // How this station heard each, by the digit of its callsign.
        let heard = |s: &HeardStation| s.call[1..2].parse::<i32>().ok().map(|n| -n);
        let mut lines = vec![
            line("K1A", Some(-10)),
            line("K2A", Some(-12)),
            line("K3A", Some(-11)),
            line("K4A", Some(-13)),
            line("KXA", Some(-30)),
            line("K5A", None),
        ];
        assert_eq!(balance(&lines, heard), None, "four lines weighed");
        lines.push(line("K6A", Some(-15)));
        assert_eq!(balance(&lines, heard), None, "five");
        lines.push(line("K7A", Some(-10)));
        // -9, -10, -8, -9, -9, -3: even, the mean of the middle two.
        assert_eq!(
            balance(&lines, heard),
            Some(Balance {
                db: -9,
                stations: 6,
                weak: true
            })
        );
        let mut more = |call: &str| {
            lines.push(line(call, Some(0)));
            balance(&lines, heard).map(|b| (b.db, b.weak))
        };
        // And +8: odd, the middle one.
        assert_eq!(more("K8A"), Some((-9, true)));
        // And +9: -9 and -8 make -8.5, rounded toward zero; weak.
        assert_eq!(more("K9A"), Some((-8, true)));
        // And +2: the middle one, -8; weak.
        assert_eq!(more("K2B"), Some((-8, true)));
        // And +1: -8 and -3 make -5.5; not weak.
        assert_eq!(more("K1B"), Some((-5, false)));
        assert_eq!(balance(&lines, heard).map(|b| b.stations), Some(10));
        // A report from outside overflows nothing.
        let far = |snr| vec![line("K1A", Some(snr)); 6];
        let db = |lines: &[HeardStation], heard| balance(lines, |_| Some(heard)).map(|b| b.db);
        assert_eq!(db(&far(i32::MAX), -1), Some(i32::MAX));
        assert_eq!(db(&far(i32::MIN), 1), Some(i32::MIN));
    }

    /// Something like PSK Reporter's answer: its elements with any attributes, cut and mangled.
    fn answer_like() -> impl Strategy<Value = String> {
        let attribute = prop_oneof![
            "(receiverCallsign|receiverLocator|frequency|flowStartSeconds|mode|sNR|value)=\"[^\"]{0,12}\"",
            "[A-Za-z]{1,8}=\"?[^\"<>]{0,8}\"?",
            "\\PC{0,6}",
        ];
        let name = "(receptionReport|lastSequenceNumber|activeReceiver|[A-Za-z]{1,8})";
        let element = (name, prop::collection::vec(attribute, 0..6), "(/>|>|)")
            .prop_map(|(name, attributes, end)| format!("<{name} {}{end}", attributes.join(" ")));
        let piece = prop_oneof![element, Just("<receptionReports".to_string()), "\\PC{0,10}"];
        prop::collection::vec(piece, 0..12).prop_map(|pieces| pieces.concat())
    }

    proptest! {
        /// PSK Reporter's answer is what a server on the network sent: any text is read or
        /// refused, and no report is read that the text has not.
        #[test]
        fn any_text_reads_as_an_answer_or_is_refused(xml in answer_like()) {
            if let Ok((_, reports)) = read(&xml) {
                prop_assert!(reports.len() <= xml.matches("<receptionReport").count());
            }
        }
    }
}
