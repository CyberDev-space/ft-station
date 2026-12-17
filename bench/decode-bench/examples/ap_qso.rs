// SPDX-License-Identifier: GPL-3.0-only
//! What telling the decoder the QSO gives the operator: of the replies only the background phase
//! finds, after the reply deadline, how many the fast phase finds once the decoder knows the QSO
//! they belong to, as WSJT-X's does with "Enable AP".
//!
//! ```text
//! cargo run --release -p decode-bench --example ap_qso -- [--mode ft8|ft4] [--told FILE] WAV...
//! ```
//!
//! The recordings are one receiver's consecutive periods, decoded in order by one session, as a
//! station decodes them, the number of a period taken from the time in its file's name
//! (`261203_072115.wav`), or from the order given. A reply is a standard message from one station
//! to another, both callsigns in full: `B` answering `A`'s CQ with its square, or a report, an
//! R-report, RRR, RR73 or 73. For each reply only the background phase found, the period is
//! decoded again by the fast phase of two new sessions, Rx and Tx on the reply: one told nothing,
//! and one told the QSO as `A`'s station would tell it, `A` the operator, `B` in DX Call with the
//! square heard from it before, if any, and the progress that waits for that reply. An operator
//! calling CQ knows nobody: for a reply to a CQ, DX Call is empty. The told session then does
//! what its background does first, FT8's look at Rx for what the partner could send (a8), which
//! is out 0.2 s after the fast wave. Printed: each reply and whether the two found it, then what
//! the told session found that the period's whole decode did not, which may be false.
//!
//! A reply from a station whose callsign is not a standard one, as WSJT-X sends it, with a hash
//! for one of the two callsigns (`UR3PKI <PJ4/K1ABC> -10`, `<UR3PKI> PJ4/K1ABC RR73`), is counted
//! apart (`ns`), once the decode resolved the hash. The told session knows `B` in full, as the
//! station's does once it is in DX Call, and a callsign sent as a hash is the same whether a
//! session resolves it or not.
//!
//! `--told FILE` writes every decode of the sessions told a QSO, a line each (file, Rx, the reply
//! waited for, then the decode: Hz, dB, wave, what was assumed, text). A change in how a find of
//! a hypothesis is judged shows there in the signals beside the reply as well, which the count of
//! replies does not see: a find the decoder no longer subtracts takes with it what lay under it.

use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use fts_decode::{
    Decode, Ft4, Ft8, KeepGoing, QsoProgress, Session, Wave, Wsjt77Fields, unlimited,
};
use mfsk_core::msg::wsjt77::pack28;

fn load(path: &str) -> Vec<i16> {
    hound::WavReader::open(path)
        .unwrap()
        .samples::<i16>()
        .map(Result::unwrap)
        .collect()
}

/// The number of the period from the time in the file's name, as `decode-bench --series` takes
/// it.
fn period_of(path: &str, ft4: bool) -> Option<i64> {
    let time = Path::new(path).file_stem()?.to_str()?.rsplit('_').next()?;
    if time.len() != 6 || !time.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let field = |i: usize| time[i..i + 2].parse::<i64>().unwrap();
    let seconds = field(0) * 3600 + field(2) * 60 + field(4);
    Some(if ft4 {
        (2 * seconds + 7) / 15
    } else {
        seconds / 15
    })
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

/// A reply: from `call2` to `call1`, and the progress of `call1`'s QSO that waits for it.
fn reply(d: &Decode) -> Option<(String, String, QsoProgress)> {
    let Some(Wsjt77Fields::Standard {
        call1,
        call2,
        exchange,
    }) = &d.fields
    else {
        return None;
    };
    // A callsign in full, not a hash: the decoder itself drops one it cannot take as known.
    let full = |c: &str| {
        c.bytes().any(|b| b.is_ascii_digit())
            && c.bytes().any(|b| b.is_ascii_uppercase())
            && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'/')
    };
    if ["CQ", "QRZ", "DE"].contains(&call1.as_str())
        || call1.starts_with("CQ ")
        || !full(call1)
        || !full(call2)
    {
        return None;
    }
    let progress = match exchange.as_str() {
        "RRR" | "RR73" => QsoProgress::RogerReport,
        "73" => QsoProgress::Rogers,
        e if e.starts_with("R+") || e.starts_with("R-") => QsoProgress::Report,
        e if e.starts_with('+') || e.starts_with('-') => QsoProgress::Replying,
        e if e.is_empty() || is_grid(e) => QsoProgress::Calling,
        _ => return None,
    };
    Some((call1.clone(), call2.clone(), progress))
}

/// A reply with a hash in it, from or to a callsign that is not a standard one: type 1 with the
/// sender as a hash (`UR3PKI <PJ4/K1ABC> -10`), or type 4 (`<UR3PKI> PJ4/K1ABC RR73`). Only
/// with the hash resolved, as `reply` gives it.
fn reply_hashed(d: &Decode) -> Option<(String, String, QsoProgress)> {
    let resolved = |c: &str| {
        c.strip_prefix('<')
            .and_then(|c| c.strip_suffix('>'))
            .filter(|c| *c != "...")
            .map(str::to_string)
    };
    match &d.fields {
        Some(Wsjt77Fields::Standard {
            call1,
            call2,
            exchange,
        }) if call2.starts_with('<') => {
            let fields = Wsjt77Fields::Standard {
                call1: call1.clone(),
                call2: resolved(call2)?,
                exchange: exchange.clone(),
            };
            let (a, b, progress) = reply(&Decode {
                fields: Some(fields),
                ..d.clone()
            })?;
            // A message to a station from a standard callsign sent as a hash is a compound
            // station's own answer, not a reply from one.
            (pack28(&b).is_none()).then_some((a, b, progress))
        }
        Some(Wsjt77Fields::Nonstandard {
            call1,
            call2: Some(call2),
            exchange,
        }) if call1.starts_with('<') => {
            let progress = match *exchange {
                "RRR" | "RR73" => QsoProgress::RogerReport,
                "73" => QsoProgress::Rogers,
                // `<UR3PKI> PJ4/K1ABC`: answering a CQ, the square left out.
                _ => QsoProgress::Calling,
            };
            Some((resolved(call1)?, call2.clone(), progress))
        }
        _ => None,
    }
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

fn run<P: fts_decode::Mode>(files: &[String], ft4: bool, mut told_out: Option<std::fs::File>) {
    let mut session = Session::<P>::new();
    let mut grids: HashMap<String, String> = HashMap::new();
    let (mut replies, mut plain_found, mut told_found, mut looked_found) = (0, 0, 0, 0);
    // The replies with a hash in them, counted apart.
    let mut hashed_total = (0, 0, 0, 0);
    let mut by_progress: HashMap<String, (u32, u32, u32, u32)> = HashMap::new();
    let mut extra = Vec::new();
    for (i, file) in files.iter().enumerate() {
        let audio = load(file);
        let period = period_of(file, ft4).unwrap_or(i as i64);
        let fast = session.decode_fast(period, &audio, &unlimited);
        let mut background = Vec::new();
        session.decode_background(&unlimited, &mut |d| background.push(d));
        let all: Vec<&str> = fast
            .iter()
            .chain(&background)
            .map(|d| d.text.as_str())
            .collect();
        for d in &background {
            let (hashed, (a, b, progress)) = match (reply(d), reply_hashed(d)) {
                (Some(r), _) => (false, r),
                (None, Some(r)) => (true, r),
                (None, None) => continue,
            };
            // A hash is the same resolved or not, where the reply carries one.
            let eq = |x: &str, y: &str| if hashed { same(x, y) } else { x == y };
            let grid = grids.get(&b).cloned().unwrap_or_default();
            let fast_of = |told: bool| {
                let mut s = Session::<P>::new();
                s.set_rx_freq(Some(d.freq_hz));
                s.set_tx_freq(Some(d.freq_hz));
                if told && progress == QsoProgress::Calling {
                    s.set_qso(&a, "", "", "", progress);
                } else if told {
                    if pack28(&b).is_none() {
                        s.learn_callsign(&b);
                    }
                    s.set_qso(&a, "", &b, &grid, progress);
                }
                let mut found = s.decode_fast(period, &audio, &unlimited);
                if told && !ft4 {
                    // The background asks before each unit whether it may go on: once, for the
                    // first, the look at Rx.
                    let asked = AtomicUsize::new(0);
                    let once: KeepGoing<'_> = &|| asked.fetch_add(1, Ordering::Relaxed) == 0;
                    s.decode_background(once, &mut |d| found.push(d));
                }
                found
            };
            let plain = fast_of(false);
            let told = fast_of(true);
            let found = |v: &[Decode], wave: Wave| {
                v.iter()
                    .find(|x| eq(&x.text, &d.text) && x.wave == wave)
                    .map(|x| x.apriori)
            };
            let (p, t) = (found(&plain, Wave::Fast), found(&told, Wave::Fast));
            let looked = found(&told, Wave::Background);
            if let Some(out) = told_out.as_mut() {
                let name = Path::new(file).file_name().unwrap().to_string_lossy();
                for x in &told {
                    writeln!(
                        out,
                        "{name}\t{:.0}\t{}\t{:.0}\t{:.0}\t{:?}\ta{}\t{}",
                        d.freq_hz,
                        d.text,
                        x.freq_hz,
                        x.snr_db,
                        x.wave,
                        x.apriori.unwrap_or(0),
                        x.text
                    )
                    .expect("the file is written");
                }
            }
            println!(
                "{file}\t{:.0} Hz\t{:.0} dB\t{}\t{progress:?}\tgrid {}\tplain {}\ttold {}",
                d.freq_hz,
                d.snr_db,
                d.text,
                if grid.is_empty() { "-" } else { &grid },
                p.map_or("-".to_string(), |a| format!("a{}", a.unwrap_or(0))),
                t.or(looked)
                    .map_or("-".to_string(), |a| format!("a{}", a.unwrap_or(0))),
            );
            if hashed {
                hashed_total.0 += 1;
                hashed_total.1 += p.is_some() as u32;
                hashed_total.2 += t.is_some() as u32;
                hashed_total.3 += looked.is_some() as u32;
            } else {
                replies += 1;
                plain_found += p.is_some() as u32;
                told_found += t.is_some() as u32;
                looked_found += looked.is_some() as u32;
            }
            let key = if hashed {
                format!("ns {progress:?}")
            } else {
                format!("{progress:?}")
            };
            let e = by_progress.entry(key).or_default();
            e.0 += 1;
            e.1 += p.is_some() as u32;
            e.2 += t.is_some() as u32;
            e.3 += looked.is_some() as u32;
            for x in &told {
                if !all.iter().any(|y| eq(y, &x.text))
                    && !plain.iter().any(|y| eq(&y.text, &x.text))
                {
                    extra.push(format!(
                        "{file}\t{:.0} Hz\t{:.0} dB\t{}\ta{}",
                        x.freq_hz,
                        x.snr_db,
                        x.text,
                        x.apriori.unwrap_or(0)
                    ));
                }
            }
        }
        learn(&mut grids, &fast);
        learn(&mut grids, &background);
    }
    let mut keys: Vec<_> = by_progress.keys().cloned().collect();
    keys.sort();
    for k in keys {
        let (n, p, t, l) = by_progress[&k];
        println!(
            "{k}: {n} replies, fast phase without the QSO {p}, with it {t}, the look at Rx {l} more"
        );
    }
    println!(
        "{} periods: {replies} replies only the background found; the fast phase finds {plain_found} without the QSO, {told_found} with it, and the look at Rx that follows it {looked_found} more",
        files.len()
    );
    let (n, p, t, l) = hashed_total;
    println!(
        "with a hash: {n} replies only the background found; the fast phase finds {p} without the QSO, {t} with it, and the look at Rx that follows it {l} more"
    );
    println!(
        "found with the QSO and not by the period's whole decode: {}",
        extra.len()
    );
    for e in extra {
        println!("  {e}");
    }
}

fn main() {
    let mut ft4 = false;
    let mut told = None;
    let mut files = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--mode" => {
                ft4 = match args.next().as_deref() {
                    Some("ft8") => false,
                    Some("ft4") => true,
                    _ => usage(),
                }
            }
            "--told" => {
                let path = args.next().unwrap_or_else(|| usage());
                told = Some(std::fs::File::create(&path).unwrap_or_else(|e| {
                    eprintln!("{path}: {e}");
                    std::process::exit(2);
                }));
            }
            s if s.starts_with("--") => usage(),
            _ => files.push(a),
        }
    }
    if files.is_empty() {
        usage();
    }
    if ft4 {
        run::<Ft4>(&files, true, told);
    } else {
        run::<Ft8>(&files, false, told);
    }
}

fn usage() -> ! {
    eprintln!("usage: ap_qso [--mode ft8|ft4] [--told FILE] WAV...");
    std::process::exit(2);
}
