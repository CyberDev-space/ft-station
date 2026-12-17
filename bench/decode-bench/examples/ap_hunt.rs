// SPDX-License-Identifier: GPL-3.0-only
//! What looking for DX Call across the band gives an operator who waits for that station with
//! "Enable Tx" off (JTDX's search for the DX call, `fts_decode::Session::set_dx_search`): of the
//! CQs and of the RR73s and 73s that end a QSO which only the background phase finds, after the
//! reply deadline, how many the fast phase finds once the decoder looks for their sender.
//!
//! ```text
//! cargo run --release -p decode-bench --example ap_hunt -- WAV...
//! ```
//!
//! The recordings are one receiver's consecutive periods of FT8, decoded in order by one
//! session, as `ap_qso` decodes them. A message looked at is a CQ (`CQ X` with a square or
//! none) or the end of a QSO (`Y X RR73`, `Y X 73`) whose sender `X` is a callsign in full: a
//! standard one, or another, sent as WSJT-X sends it (`CQ PJ4/K1ABC`, `<Y> PJ4/K1ABC RR73`,
//! `CQ K1ABC/P FN42`), which is counted apart (`CQ ns`, `end ns`). For each of them only the
//! background phase found, the period is decoded again by the fast phase of three new sessions,
//! Rx on the message and no Tx: one told nothing; one told that the operator has `X` in DX
//! Call, with the square heard from it before, if any, and has not transmitted for five
//! minutes, as a station tells it now: FT8 then looks at Rx for what `X` could send to the
//! operator, its CQ among it (a8, the background's first unit, out 0.2 s after the fast wave);
//! and one told the same and to look for `X` across the band. A told session knows `X` in full,
//! as the station's does once it is in DX Call, and a callsign sent as a hash is the same
//! whether a session resolves it or not. Printed: each message and what found it (`a10?`: with
//! WSJT-X's `?`), then what the searching session found that the period's whole decode did not,
//! which may be false.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use fts_decode::{Decode, Ft8, KeepGoing, QsoProgress, Session, Wave, Wsjt77Fields, unlimited};
use mfsk_core::msg::wsjt77::pack28;

/// The operator, as `bench.sh` tells the decoder of a QSO.
const MY_CALL: &str = "UR3PKI";
const MY_GRID: &str = "KO21";

fn load(path: &str) -> Vec<i16> {
    hound::WavReader::open(path)
        .unwrap()
        .samples::<i16>()
        .map(Result::unwrap)
        .collect()
}

/// The number of the period from the time in the file's name, as `decode-bench --series` takes
/// it.
fn period_of(path: &str) -> Option<i64> {
    let time = Path::new(path).file_stem()?.to_str()?.rsplit('_').next()?;
    if time.len() != 6 || !time.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let field = |i: usize| time[i..i + 2].parse::<i64>().unwrap();
    Some((field(0) * 3600 + field(2) * 60 + field(4)) / 15)
}

fn is_grid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 4
        && b[0].is_ascii_uppercase()
        && b[1].is_ascii_uppercase()
        && b[2].is_ascii_digit()
        && b[3].is_ascii_digit()
        && s != "RR73"
}

/// A callsign in full, not a hash or a token.
fn full(c: &str) -> bool {
    c.bytes().any(|b| b.is_ascii_digit())
        && c.bytes().any(|b| b.is_ascii_uppercase())
        && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'/')
}

/// A message the search looks for: its sender, and whether it is a CQ or the end of a QSO, with
/// ` ns` after that when the sender's callsign is not a standard one.
fn looked_for(d: &Decode) -> Option<(String, &'static str)> {
    let (call1, call2, exchange) = match &d.fields {
        Some(Wsjt77Fields::Standard {
            call1,
            call2,
            exchange,
        }) => (call1.as_str(), call2.as_str(), exchange.as_str()),
        // Type 4: `CQ PJ4/K1ABC`, and `<Y> PJ4/K1ABC RR73` with the sender second.
        Some(Wsjt77Fields::Nonstandard {
            call1,
            call2: Some(call2),
            exchange,
        }) => (call1.as_str(), call2.as_str(), *exchange),
        _ => return None,
    };
    if !full(call2) {
        return None;
    }
    let to_someone = !["CQ", "QRZ", "DE"].contains(&call1) && !call1.starts_with("CQ ");
    let cq = call1 == "CQ" && (exchange.is_empty() || is_grid(exchange));
    let kind = match (cq, pack28(call2).is_some()) {
        (true, true) => "CQ",
        (true, false) => "CQ ns",
        _ if !to_someone || !matches!(exchange, "RR73" | "73") => return None,
        (false, true) => "end",
        (false, false) => "end ns",
    };
    Some((call2.to_string(), kind))
}

/// Whether two texts are the same message, a callsign sent as a hash being the same whether the
/// decoder resolved it or not.
fn same(a: &str, b: &str) -> bool {
    fn words(t: &str) -> impl Iterator<Item = &str> {
        t.split(' ')
            .map(|w| if w.starts_with('<') { "<>" } else { w })
    }
    words(a).eq(words(b))
}

/// The square each station sent last, as a station fills DX Grid.
fn learn(grids: &mut HashMap<String, String>, decodes: &[Decode]) {
    for d in decodes {
        if let Some(Wsjt77Fields::Standard {
            call2, exchange, ..
        }) = &d.fields
        {
            let grid = exchange.strip_prefix("R ").unwrap_or(exchange);
            if is_grid(grid) && !call2.starts_with('<') {
                grids.insert(call2.clone(), grid.to_string());
            }
        }
    }
}

/// What a session told nothing, told the DX call, and told to search for it found of a message.
#[derive(Default)]
struct Tally {
    messages: u32,
    plain: u32,
    now: u32,
    now_look: u32,
    search: u32,
    search_look: u32,
}

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    if files.is_empty() || files.iter().any(|f| f.starts_with("--")) {
        eprintln!("usage: ap_hunt WAV...");
        std::process::exit(2);
    }
    let mut session = Session::<Ft8>::new();
    let mut grids: HashMap<String, String> = HashMap::new();
    let mut by_kind: HashMap<&'static str, Tally> = HashMap::new();
    let mut extra = Vec::new();
    for (i, file) in files.iter().enumerate() {
        let audio = load(file);
        let period = period_of(file).unwrap_or(i as i64);
        let fast = session.decode_fast(period, &audio, &unlimited);
        let mut background = Vec::new();
        session.decode_background(&unlimited, &mut |d| background.push(d));
        let all: Vec<&str> = fast
            .iter()
            .chain(&background)
            .map(|d| d.text.as_str())
            .collect();
        for d in &background {
            let Some((dx, kind)) = looked_for(d) else {
                continue;
            };
            let grid = grids.get(&dx).cloned().unwrap_or_default();
            // 0: told nothing; 1: DX Call, as now; 2: and the search for it.
            let fast_of = |how: u8| {
                let mut s = Session::<Ft8>::new();
                s.set_rx_freq(Some(d.freq_hz));
                if how > 0 {
                    s.learn_callsign(&dx);
                    s.set_qso(MY_CALL, MY_GRID, &dx, &grid, QsoProgress::Replying);
                    s.set_cq_only(true);
                    s.set_dx_search(how == 2);
                }
                let mut found = s.decode_fast(period, &audio, &unlimited);
                if how > 0 {
                    // The background asks before each unit whether it may go on: once, for the
                    // first, the look at Rx.
                    let asked = AtomicUsize::new(0);
                    let once: KeepGoing<'_> = &|| asked.fetch_add(1, Ordering::Relaxed) == 0;
                    s.decode_background(once, &mut |d| found.push(d));
                }
                found
            };
            let (plain, now, search) = (fast_of(0), fast_of(1), fast_of(2));
            let found = |v: &[Decode], wave: Wave| {
                v.iter()
                    .find(|x| same(&x.text, &d.text) && x.wave == wave)
                    .map(|x| {
                        let doubt = if x.low_confidence { "?" } else { "" };
                        format!("a{}{doubt}", x.apriori.unwrap_or(0))
                    })
            };
            let p = found(&plain, Wave::Fast);
            let (n, nl) = (found(&now, Wave::Fast), found(&now, Wave::Background));
            let (s, sl) = (found(&search, Wave::Fast), found(&search, Wave::Background));
            let show = |f: &Option<String>| f.clone().unwrap_or_else(|| "-".to_string());
            println!(
                "{file}\t{:.0} Hz\t{:.0} dB\t{}\tgrid {}\tplain {}\tnow {} {}\tsearch {} {}",
                d.freq_hz,
                d.snr_db,
                d.text,
                if grid.is_empty() { "-" } else { &grid },
                show(&p),
                show(&n),
                show(&nl),
                show(&s),
                show(&sl),
            );
            let t = by_kind.entry(kind).or_default();
            t.messages += 1;
            t.plain += p.is_some() as u32;
            t.now += n.is_some() as u32;
            t.now_look += (n.is_none() && nl.is_some()) as u32;
            t.search += s.is_some() as u32;
            t.search_look += (s.is_none() && sl.is_some()) as u32;
            for x in &search {
                if !all.iter().any(|t| same(t, &x.text))
                    && !plain.iter().any(|y| same(&y.text, &x.text))
                    && !extra.iter().any(|(t, _)| t == &x.text)
                {
                    extra.push((
                        x.text.clone(),
                        format!(
                            "{file}\t{:.0} Hz\t{:.0} dB\t{}\ta{}{}\t{dx}",
                            x.freq_hz,
                            x.snr_db,
                            x.text,
                            x.apriori.unwrap_or(0),
                            if x.low_confidence { "?" } else { "" }
                        ),
                    ));
                }
            }
        }
        learn(&mut grids, &fast);
        learn(&mut grids, &background);
    }
    let mut total = Tally::default();
    for kind in ["CQ", "end", "CQ ns", "end ns"] {
        let t = by_kind.remove(kind).unwrap_or_default();
        println!(
            "{kind}: {} messages only the background found; the fast phase finds {} told nothing, {} told DX Call and the look at Rx {} more, {} searching for it and the look {} more",
            t.messages, t.plain, t.now, t.now_look, t.search, t.search_look
        );
        total.messages += t.messages;
        total.plain += t.plain;
        total.now += t.now;
        total.now_look += t.now_look;
        total.search += t.search;
        total.search_look += t.search_look;
    }
    println!(
        "{} periods: {} messages only the background found; the fast phase finds {} told nothing, {} told DX Call and the look at Rx {} more, {} searching for it and the look {} more",
        files.len(),
        total.messages,
        total.plain,
        total.now,
        total.now_look,
        total.search,
        total.search_look
    );
    println!(
        "found searching and not by the period's whole decode: {}",
        extra.len()
    );
    for (_, e) in extra {
        println!("  {e}");
    }
}
