// SPDX-License-Identifier: GPL-3.0-only
//! Which decodes the program doubts (`fts_core::marks::Doubt`): a square outside the country of
//! the callsign, a callsign of no country, a form nobody sends.
//!
//! ```text
//! cargo run --release -p decode-bench --example doubts -- [-v] [--rest] [--my-call CALL]
//!     [--band BAND] CTY.DAT CSV...
//! ```
//!
//! Each CSV is what `decode-bench --csv` wrote. Its messages are read as the engine reads a
//! decode, marked by the same code, and heard in the order of the file, a recording a period:
//! so a doubt is let go where the engine would let it go: on the second hearing of the same
//! callsign with the same square, or once the callsign is surely on the air. Of a run with
//! `--false`, where every decode is a false one,
//! this says how many the program marks; of a run on the recordings themselves, how many decodes
//! of stations that are there it marks with them.
//!
//! Printed for each file: its messages; those of them that call CQ, and with `--my-call` those
//! that call that station, which are the ones the automaton can start a QSO with; how many of
//! each are doubted and how many of those are held. `-v` lists the doubted, `--rest` those not
//! doubted. A message is counted once a recording, as `decode-bench` counts it. The CSV has the
//! text of a message and not its fields, so a callsign that came as a hash is read from the text:
//! `<...>` as one the decoder could not resolve. `--band` is the band of the recordings (`20m`),
//! below 30 MHz of which a rover is doubted; none when it is not given.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use mfsk_core::msg::CallsignHashTable;
use mfsk_core::msg::wsjt77::{Pack77Options, Wsjt77Fields, pack77_message, unpack77_fields};

use fts_core::Mode;
use fts_core::adif::Worked;
use fts_core::cty::Cty;
use fts_core::filter::CountryFilter;
use fts_core::highlight::Highlighting;
use fts_core::ignore::IgnoreList;
use fts_core::marks::{Doubt, Doubts, Marker};
use fts_core::message::{Exchange, Message};

/// The fields of one line of the CSV: quoted where `decode-bench` quotes them.
fn fields(line: &str) -> Vec<String> {
    let (mut out, mut field, mut quoted) = (Vec::new(), String::new(), false);
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut field)),
            c => field.push(c),
        }
    }
    out.push(field);
    out
}

/// `text` as the decoder gives it: packed, and unpacked with the callsigns of the text known but
/// one written `<...>`, which a hash of a callsign nobody named stands for.
fn on_air(text: &str) -> Option<Wsjt77Fields> {
    let packed = pack77_message(&text.replace("<...>", "<ZZ9ZZZ>"), &Pack77Options::new()).ok()?;
    let mut table = CallsignHashTable::new();
    table.learn(text);
    unpack77_fields(&packed.bits, &table)
}

fn name(doubt: Doubt) -> &'static str {
    match doubt {
        Doubt::Square => "square",
        Doubt::NoCountry => "no country",
        Doubt::HashSquare => "hash square",
        Doubt::Rover => "rover",
        Doubt::FreeText => "free text",
        Doubt::Telemetry => "telemetry",
        Doubt::Contest => "contest",
        Doubt::HashFox => "hash fox",
    }
}

#[derive(Default)]
struct Count {
    all: usize,
    doubted: BTreeMap<&'static str, usize>,
    held: usize,
}

impl Count {
    fn add(&mut self, doubt: Option<Doubt>, held: bool) {
        self.all += 1;
        if let Some(doubt) = doubt {
            *self.doubted.entry(name(doubt)).or_default() += 1;
        }
        self.held += usize::from(held);
    }

    fn say(&self, what: &str) {
        let why: Vec<String> = self
            .doubted
            .iter()
            .map(|(why, n)| format!("{why} {n}"))
            .collect();
        println!(
            "  {what:<26} {:>6}   doubted {:>3} ({}), held {}",
            self.all,
            self.doubted.values().sum::<usize>(),
            why.join(", "),
            self.held
        );
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut flag = |name: &str| {
        let at = args.iter().position(|a| a == name);
        at.map(|i| args.remove(i)).is_some()
    };
    let (verbose, rest) = (flag("-v"), flag("--rest"));
    let mut option = |name: &str| match args.iter().position(|a| a == name) {
        Some(i) => {
            args.remove(i);
            args.remove(i)
        }
        None => String::new(),
    };
    let (my_call, band) = (option("--my-call"), option("--band"));
    if args.len() < 2 {
        eprintln!("usage: doubts [-v] [--rest] [--my-call CALL] [--band BAND] CTY.DAT CSV...");
        std::process::exit(2);
    }
    let cty = std::fs::read_to_string(&args[0]).unwrap_or_else(|e| panic!("{}: {e}", args[0]));
    let cty = Cty::parse(&cty).unwrap_or_else(|e| panic!("{}: {e}", args[0]));
    let (worked, filter) = (Worked::default(), CountryFilter::default());
    let (ignored, highlighting) = (IgnoreList::default(), Highlighting::default());
    let marker = Marker {
        cty: &cty,
        worked: &worked,
        filter: &filter,
        ignored: &ignored,
        my_call: &my_call,
        my_grid: None,
        band: &band,
        mode: Mode::Ft8,
        highlighting: &highlighting,
        principal_prefix: false,
    };
    println!("cty.dat: {}", cty.version().unwrap_or("no date"));
    for path in &args[1..] {
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let mut lines = text.lines();
        let head = fields(lines.next().unwrap_or_default());
        let column = |name: &str| head.iter().position(|h| h == name);
        let (file, message) = (column("file").unwrap(), column("message").unwrap());
        let (engine, snr, ap) = (column("engine").unwrap(), column("snr_db"), column("ap"));
        let mut first_engine = None;
        let mut periods: BTreeMap<String, i64> = BTreeMap::new();
        let mut seen = HashSet::new();
        let mut doubts = Doubts::default();
        let (mut all, mut cqs, mut to_me) = (Count::default(), Count::default(), Count::default());
        let (mut unpacked, mut read, mut with_square) = (0, 0, 0);
        let mut callsigns: BTreeSet<String> = BTreeSet::new();
        let mut let_go: BTreeSet<String> = BTreeSet::new();
        for line in lines {
            let f = fields(line);
            if *first_engine.get_or_insert_with(|| f[engine].clone()) != f[engine] {
                continue;
            }
            if !seen.insert((f[file].clone(), f[message].clone())) {
                continue;
            }
            let next = periods.len() as i64;
            let period = *periods.entry(f[file].clone()).or_insert(next);
            let ap = ap.map_or("", |i| f[i].as_str());
            let heard = matches!(ap, "" | "a1" | "a2");
            let on_air = on_air(&f[message]);
            unpacked += usize::from(on_air.is_some());
            let parsed = on_air.as_ref().and_then(Message::from_fields);
            let doubt = on_air.as_ref().and_then(|f| marker.marks_of(f).doubt);
            let held = match &parsed {
                Some(m) => {
                    read += 1;
                    let squared = matches!(
                        m,
                        Message::Cq { grid: Some(_), .. }
                            | Message::To {
                                exchange: Exchange::Call(Some(_)),
                                ..
                            }
                    );
                    with_square += usize::from(squared);
                    doubts.holds(m, doubt, period, heard)
                }
                None => match &on_air {
                    Some(f) => doubts.holds_unread(f, doubt, heard),
                    None => doubt.is_some(),
                },
            };
            all.add(doubt, held);
            if let Some(m) = &parsed {
                if matches!(m, Message::Cq { .. }) {
                    cqs.add(doubt, held);
                }
                if !my_call.is_empty()
                    && matches!(m, Message::To { exchange: Exchange::Call(_) | Exchange::Report(_), .. } if m.is_to(&my_call))
                {
                    to_me.add(doubt, held);
                }
                if doubt.is_some() {
                    callsigns.insert(m.from().to_string());
                    if !held {
                        let_go.insert(m.from().to_string());
                    }
                }
            }
            if (verbose && doubt.is_some()) || (rest && doubt.is_none()) {
                let why = match doubt {
                    Some(doubt) => name(doubt),
                    None if parsed.is_some() => "",
                    None => "not read",
                };
                let state = match (doubt, held) {
                    (Some(_), true) => "held",
                    (Some(_), false) => "let go",
                    _ => "",
                };
                println!(
                    "    {:>4} {:<3} {:<26} {why:<11} {state:<6} {}",
                    snr.map_or("", |i| f[i].as_str()),
                    ap,
                    f[message],
                    f[file].rsplit('/').next().unwrap_or_default()
                );
            }
        }
        println!(
            "{path}: {} recordings; {unpacked} messages that pack, {read} of them read as a QSO's, \
             {with_square} of those with a square",
            periods.len()
        );
        all.say("messages");
        cqs.say("CQs");
        if !my_call.is_empty() {
            to_me.say(&format!("calls to {my_call}"));
        }
        println!(
            "  callsigns doubted: {}; let go: {}{}",
            callsigns.len(),
            let_go.len(),
            if let_go.is_empty() {
                String::new()
            } else {
                format!(" ({})", let_go.into_iter().collect::<Vec<_>>().join(", "))
            }
        );
    }
}
