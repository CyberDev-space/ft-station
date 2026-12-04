// SPDX-License-Identifier: GPL-3.0-only
//! What the Rx frequency gives a fast phase that the reply deadline cuts short: how often the
//! station the operator works, at Rx, is among its messages.
//!
//! ```text
//! cargo run --release -p decode-bench --example rx_first -- [--fraction F] WAV...
//! ```
//!
//! Each FT8 recording is decoded by a new session's fast phase to the end: its messages are the
//! stations an operator could be working, and the number of times the phase asked whether to go
//! on is its work. Then the phase is run again, told to stop once it has asked `F` (0.5 unless
//! given) of that many times, as a machine with `F` of the speed it needs would be stopped by the
//! deadline: once without an Rx frequency, and once with Rx on each of those stations in turn.
//! Printed: how many of the stations the cut phase found, without and with Rx on them. The stop
//! counts asks, not seconds, so the numbers do not depend on how busy the machine is.

use std::sync::atomic::{AtomicUsize, Ordering};

use fts_decode::{Ft8Session, unlimited};

fn load(path: &str) -> Vec<i16> {
    hound::WavReader::open(path)
        .unwrap()
        .samples::<i16>()
        .map(Result::unwrap)
        .collect()
}

fn usage() -> ! {
    eprintln!("usage: rx_first [--fraction F] WAV...");
    std::process::exit(2);
}

fn main() {
    let mut fraction = 0.5;
    let mut files = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--fraction" => {
                fraction = args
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
    let (mut stations, mut without, mut with) = (0, 0, 0);
    for file in &files {
        let audio = load(file);
        let asked = AtomicUsize::new(0);
        let whole = Ft8Session::new().decode_fast(0, &audio, &|| {
            asked.fetch_add(1, Ordering::Relaxed);
            unlimited()
        });
        let limit = (asked.load(Ordering::Relaxed) as f64 * fraction) as usize;
        let cut = |rx: Option<f32>| {
            let n = AtomicUsize::new(0);
            let mut session = Ft8Session::new();
            session.set_rx_freq(rx);
            session
                .decode_fast(0, &audio, &|| n.fetch_add(1, Ordering::Relaxed) < limit)
                .into_iter()
                .map(|d| d.text)
                .collect::<Vec<_>>()
        };
        let plain = cut(None);
        let (mut a, mut b) = (0, 0);
        for station in &whole {
            a += plain.contains(&station.text) as usize;
            b += cut(Some(station.freq_hz)).contains(&station.text) as usize;
        }
        println!("{file}\t{}\t{a}\t{b}", whole.len());
        stations += whole.len();
        without += a;
        with += b;
    }
    println!(
        "{} recordings, fast phase stopped at {fraction} of its asks: {stations} stations, \
         {without} found without Rx, {with} with Rx on them",
        files.len()
    );
}
