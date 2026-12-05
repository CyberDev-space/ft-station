// SPDX-License-Identifier: GPL-3.0-only
//! What telling the decoder a QSO costs: how often the fast phase, and the look at Rx that
//! follows it, find a message of a QSO nobody is in.
//!
//! ```text
//! cargo run --release -p decode-bench --example ap_false -- [--mode ft8|ft4] [--progress P]
//!     [--fraction F] [--threads N] WAV...
//! ```
//!
//! Each recording is decoded by the fast phase of new sessions told a QSO between two callsigns
//! that are not on the air, with Rx every 200 Hz from 300 to 2900 Hz and Tx 100 Hz above it, so
//! that every signal of the band is within 50 Hz of one or the other once; then by the
//! background's first unit, FT8's look at Rx for what the partner could send (a8). Every message
//! that names one of the two callsigns is a false decode. Printed: each of them, and how many
//! there were per period decoded.
//!
//! With `--fraction` the fast phase is stopped at that share of the asks a whole one makes, as
//! the reply deadline stops it on a slower machine, and the look follows what it left undecoded.
//! It counts asks, not seconds, so the numbers do not depend on how busy the machine is.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use fts_decode::{Decode, Ft4, Ft8, KeepGoing, QsoProgress, Session};

const MY_CALL: &str = "UR0QQQ";
const DX_CALL: &str = "K0QQQ";
const DX_GRID: &str = "FN42";

fn load(path: &str) -> Vec<i16> {
    hound::WavReader::open(path)
        .unwrap()
        .samples::<i16>()
        .map(Result::unwrap)
        .collect()
}

/// The fast phase, stopped after `asks` asks if there is a limit, and with `look` what the
/// background does first: FT8's look at Rx.
fn fast_and_look<P: fts_decode::Mode>(
    s: &mut Session<P>,
    audio: &[i16],
    look: bool,
    asks: Option<usize>,
) -> Vec<Decode> {
    let n = AtomicUsize::new(0);
    let limited: KeepGoing<'_> = &|| asks.is_none_or(|l| n.fetch_add(1, Ordering::Relaxed) < l);
    let mut found = s.decode_fast(0, audio, limited);
    if look {
        // The background asks before each unit whether it may go on: once, for the first.
        let asked = AtomicUsize::new(0);
        let once: KeepGoing<'_> = &|| asked.fetch_add(1, Ordering::Relaxed) == 0;
        s.decode_background(once, &mut |d| found.push(d));
    }
    found
}

fn run<P: fts_decode::Mode>(
    files: &[String],
    progress: QsoProgress,
    fraction: Option<f64>,
    threads: usize,
    look: bool,
) {
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    let decoded = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(file) = files.get(i) else {
                        break;
                    };
                    let audio = load(file);
                    for rx in (300..=2900).step_by(200) {
                        let told = || {
                            let mut s = Session::<P>::new();
                            s.set_rx_freq(Some(rx as f32));
                            s.set_tx_freq(Some(rx as f32 + 100.0));
                            s.set_qso(MY_CALL, "KO21", DX_CALL, DX_GRID, progress);
                            s
                        };
                        // How many times a whole fast phase asks whether to go on.
                        let asks = fraction.map(|f| {
                            let asked = AtomicUsize::new(0);
                            told().decode_fast(0, &audio, &|| {
                                asked.fetch_add(1, Ordering::Relaxed);
                                true
                            });
                            (asked.load(Ordering::Relaxed) as f64 * f) as usize
                        });
                        for d in fast_and_look(&mut told(), &audio, look, asks) {
                            if d.text.contains(MY_CALL) || d.text.contains(DX_CALL) {
                                found.lock().unwrap().push(format!(
                                    "{file}\tRx {rx}\t{:.0} Hz\t{:.0} dB\t{}\ta{}",
                                    d.freq_hz,
                                    d.snr_db,
                                    d.text,
                                    d.apriori.unwrap_or(0)
                                ));
                            }
                        }
                        decoded.fetch_add(1, Ordering::Relaxed);
                    }
                }
            });
        }
    });
    let mut found = found.into_inner().unwrap();
    found.sort();
    for line in &found {
        println!("{line}");
    }
    let stopped = fraction.map_or(String::new(), |f| format!(", stopped at {f} of their asks"));
    println!(
        "{} recordings, {} fast phases told {MY_CALL} is in a QSO with {DX_CALL} ({progress:?}){stopped}: {} false decodes",
        files.len(),
        decoded.load(Ordering::Relaxed),
        found.len()
    );
}

fn main() {
    let mut ft4 = false;
    let mut progress = QsoProgress::RogerReport;
    let mut fraction = None;
    let mut threads = 4;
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
            "--progress" => {
                progress = match args.next().as_deref() {
                    Some("calling") => QsoProgress::Calling,
                    Some("replying") => QsoProgress::Replying,
                    Some("report") => QsoProgress::Report,
                    Some("roger-report") => QsoProgress::RogerReport,
                    Some("rogers") => QsoProgress::Rogers,
                    Some("signoff") => QsoProgress::Signoff,
                    _ => usage(),
                }
            }
            "--fraction" => {
                fraction = Some(
                    args.next()
                        .and_then(|v| v.parse().ok())
                        .unwrap_or_else(|| usage()),
                )
            }
            "--threads" => {
                threads = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or_else(|| usage())
            }
            s if s.starts_with("--") => usage(),
            _ => files.push(a),
        }
    }
    if files.is_empty() {
        usage();
    }
    if ft4 {
        run::<Ft4>(&files, progress, fraction, threads, false);
    } else {
        run::<Ft8>(&files, progress, fraction, threads, true);
    }
}

fn usage() -> ! {
    eprintln!(
        "usage: ap_false [--mode ft8|ft4] [--progress P] [--fraction F] [--threads N] WAV..."
    );
    std::process::exit(2);
}
