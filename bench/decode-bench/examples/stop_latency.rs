// SPDX-License-Identifier: GPL-3.0-only
//! How quickly the background phase returns once it is told to stop.
//!
//! ```text
//! cargo run --release -p decode-bench --example stop_latency -- WAV...
//! ```
//!
//! For the shallowest and the deepest fast phase, and for each recording, the background phase
//! is first run to its end, to see how long it takes and how many times it asks whether to go
//! on. Then it is run again and again, told to stop 37 ms later each time, and the time from the
//! word to its return is taken. Printed per depth: the median, the 95th percentile and the worst
//! of those times.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use fts_decode::{FastDepth, Ft8Session, unlimited};

fn load(path: &str) -> Vec<i16> {
    hound::WavReader::open(path)
        .unwrap()
        .samples::<i16>()
        .map(Result::unwrap)
        .collect()
}

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    for depth in [FastDepth::Quick, FastDepth::Deep] {
        let mut latencies = Vec::new();
        for f in &files {
            let audio = load(f);
            let mut s = Ft8Session::new();
            s.set_fast_depth(depth);
            let t = Instant::now();
            let fast = s.decode_fast(&audio, &unlimited).len();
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
                "{depth:?} {f}: fast {fast} in {t_fast:.3} s, background +{n} in {t_bg:.3} s, asked {} times",
                asked.load(Ordering::Relaxed)
            );
            // Stop it at one moment after another and time the return.
            let mut at = 0.01;
            while at < t_bg {
                let mut s = Ft8Session::new();
                s.set_fast_depth(depth);
                s.decode_fast(&audio, &unlimited);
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
                at += 0.037;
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
