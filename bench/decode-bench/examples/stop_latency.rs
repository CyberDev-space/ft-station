// SPDX-License-Identifier: GPL-3.0-only
//! How quickly the background phase returns once it is told to stop.
//!
//! ```text
//! cargo run --release -p decode-bench --example stop_latency -- WAV...
//! ```
//!
//! The recordings are taken as consecutive periods of one receiver, so that the session works as
//! it does on the air: for each recording from the third on, a session first decodes the one two
//! periods earlier, and remembers what it heard there. Then, for the shallowest and the deepest
//! fast phase and with every unit of the background (the maximum preset), the background phase
//! is run to its end, to see how long it takes and how many times it asks whether to go on, and
//! then again and again, told to stop `STEP` later each time, and the time from the word to its
//! return is taken. Printed per depth: the median, the 95th percentile and the worst of those
//! times.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use fts_decode::{FastDepth, Ft8Session, Preset, unlimited};

/// How much later each stop comes than the one before, seconds.
const STEP: f64 = 0.1;

fn load(path: &str) -> Vec<i16> {
    hound::WavReader::open(path)
        .unwrap()
        .samples::<i16>()
        .map(Result::unwrap)
        .collect()
}

/// A session that has heard `earlier` as period 0, about to decode period 2. Period 0 is decoded
/// at full depth and no further, which remembers what the decoder's list needs and most of what
/// the search for the stations heard before does, in a fraction of the time.
fn session(depth: FastDepth, earlier: &[i16]) -> Ft8Session {
    let mut s = Ft8Session::new();
    s.set_preset(Preset::ECONOMY);
    s.decode(0, earlier);
    s.set_fast_depth(depth);
    s.set_preset(Preset::MAXIMUM);
    s
}

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    if files.len() < 3 {
        eprintln!("usage: stop_latency WAV WAV WAV... (consecutive periods of one receiver)");
        std::process::exit(2);
    }
    let audio: Vec<Vec<i16>> = files.iter().map(|f| load(f)).collect();
    for depth in [FastDepth::Quick, FastDepth::Deep] {
        let mut latencies = Vec::new();
        for i in 2..files.len() {
            let mut s = session(depth, &audio[i - 2]);
            let t = Instant::now();
            let fast = s.decode_fast(2, &audio[i], &unlimited).len();
            let t_fast = t.elapsed().as_secs_f64();
            let asked = AtomicUsize::new(0);
            let mut n = 0;
            let t = Instant::now();
            s.decode_background(
                &|| {
                    asked.fetch_add(1, Ordering::Relaxed);
                    true
                },
                &mut |_| n += 1,
            );
            let t_bg = t.elapsed().as_secs_f64();
            println!(
                "{depth:?} {}: fast {fast} in {t_fast:.3} s, background +{n} in {t_bg:.3} s, asked {} times",
                files[i],
                asked.load(Ordering::Relaxed)
            );
            // Stop it at one moment after another and time the return.
            let mut at = 0.01;
            while at < t_bg {
                let mut s = session(depth, &audio[i - 2]);
                s.decode_fast(2, &audio[i], &unlimited);
                let stop = AtomicBool::new(false);
                let took = std::thread::scope(|scope| {
                    let w = scope.spawn(|| {
                        s.decode_background(&|| !stop.load(Ordering::Relaxed), &mut |_| {})
                    });
                    std::thread::sleep(Duration::from_secs_f64(at));
                    let raised = Instant::now();
                    stop.store(true, Ordering::Relaxed);
                    let done = w.join().unwrap();
                    (!done).then(|| raised.elapsed().as_secs_f64())
                });
                if let Some(t) = took {
                    latencies.push(t);
                }
                at += STEP;
            }
        }
        latencies.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let n = latencies.len();
        if n > 0 {
            println!(
                "{depth:?}: {n} stops; median {:.3} s, 95 % {:.3} s, worst {:.3} s",
                latencies[n / 2],
                latencies[n * 95 / 100],
                latencies[n - 1]
            );
        }
    }
}
