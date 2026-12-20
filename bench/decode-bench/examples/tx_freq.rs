// SPDX-License-Identifier: GPL-3.0-only
//! Whether a smarter "Auto" Tx frequency is worth building: where each way of choosing it puts
//! our signal, and how often a receiver then decodes it.
//!
//! ```text
//! cargo run --release -p decode-bench --example tx_freq -- [--levels -24,-22,-20] [--lags 2,4,20]
//!     [--hold DB] [--ways WAY,..] [--threads N] [--cache DIR] SERIES_DIR...
//! ```
//!
//! A series is a directory of consecutive FT8 periods from one receiver: `YYMMDD_HHMMSS.wav`
//! as WSJT-X saves them, or `test_NN.wav` numbered in order. For each period, each way chooses
//! a Tx frequency from what it would have heard `lag` periods before (an even lag is the same
//! half-minute, as an operator calling CQ on even periods hears only the odd ones while
//! transmitting). Our CQ is then synthesised at that frequency into the period itself, at a
//! level against the period's noise, and a new session decodes the band around it. The period
//! stands for what the receiver at the other end hears: the band is shared, its local noise is
//! not, and that is the bench's limit.
//!
//! The ways, each in WSJT-Z's range 500–2000 Hz:
//! - `fixed`: 1500 Hz always.
//! - `random`: a frequency at random each period.
//! - `wsjtz`: WSJT-Z's "Auto" as the program has it (`fts_core::slots::free`): the nearest
//!   frequency to the last choice that no decode of the last three periods, of both halves of
//!   the minute, comes within 50 Hz of.
//! - `parity`: the same, from the decodes of our own half-minute only (`lag` and `lag + 2`).
//! - `quiet`: the frequency with the least power over its 60 Hz in the waterfall's spectrum of
//!   our own half-minute (`lag` and `lag + 2`), undecoded signals and splatter included.
//! - `steady`: `quiet` that stays where it is until its place has `--hold` dB (3) more power
//!   than the quietest: a CQ that does not move each period.
//! - `other`: `quiet` from the other half-minute, the last two periods: all a station calling
//!   CQ each minute hears while it does.
//! - `blend`: `quiet` from both: our half-minute `lag` before, the other one now.
//! - `oracle`: `quiet` from the period itself: the best any choice from our receiver could do.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use fts_decode::{Ft8, Session, unlimited};
use mfsk_core::prelude::{Mode as MfskMode, TxAudio, encode};
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;

const RATE: usize = 12_000;
/// The spectrum's bin, 6.25 Hz.
const N: usize = 1920;
const BIN: f32 = RATE as f32 / N as f32;
const BINS: usize = 480;
/// WSJT-Z's range without "Wide".
const RANGE: (u32, u32) = (500, 2000);
const MESSAGES: [&str; 2] = ["CQ K1ABC FN42", "CQ W9XYZ EN52"];
const WAYS: [&str; 9] = [
    "fixed", "random", "wsjtz", "parity", "quiet", "steady", "other", "blend", "oracle",
];

struct Period {
    slot: i64,
    audio: Vec<i16>,
    /// What a full decode of it found, by frequency.
    decodes: Vec<f32>,
    /// Mean power a bin, 0–3000 Hz, over the signals' time.
    power: Vec<f32>,
    /// A bin's noise: the 20th percentile of 200–3000 Hz.
    noise: f32,
}

fn usage() -> ! {
    eprintln!(
        "usage: tx_freq [--levels L,L..] [--lags K,K..] [--hold DB] [--ways W,W..] [--threads N] [--cache DIR] SERIES_DIR..."
    );
    std::process::exit(2);
}

fn list<T: std::str::FromStr>(s: Option<String>) -> Vec<T> {
    s.unwrap_or_else(|| usage())
        .split(',')
        .map(|v| v.trim().parse().unwrap_or_else(|_| usage()))
        .collect()
}

/// The period's number from its name: 15 s slots since 2000 for `YYMMDD_HHMMSS`, the number
/// for `test_NN`.
fn slot_of(path: &Path) -> Option<i64> {
    let stem = path.file_stem()?.to_str()?;
    if let Some(n) = stem.strip_prefix("test_") {
        return n.parse().ok();
    }
    let (date, time) = stem.split_once('_')?;
    if date.len() != 6 || time.len() != 6 {
        return None;
    }
    let num = |s: &str| s.parse::<i64>().ok();
    let (y, m, d) = (num(&date[..2])?, num(&date[2..4])?, num(&date[4..])?);
    let (hh, mm, ss) = (num(&time[..2])?, num(&time[2..4])?, num(&time[4..])?);
    // Days from civil (H. Hinnant), from 2000-03-01.
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1;
    Some((days * 86_400 + hh * 3600 + mm * 60 + ss) / 15)
}

fn load(path: &Path) -> Option<Vec<i16>> {
    let mut r = hound::WavReader::open(path).ok()?;
    let spec = r.spec();
    if spec.sample_rate as usize != RATE || spec.channels != 1 || spec.bits_per_sample != 16 {
        eprintln!("{}: not 12 kHz mono 16 bit, left out", path.display());
        return None;
    }
    r.samples::<i16>().collect::<Result<_, _>>().ok()
}

/// Mean power a bin over 0.5–13.5 s, Hann window, half overlap.
fn spectrum(audio: &[f32]) -> Vec<f32> {
    let fft = FftPlanner::<f32>::new().plan_fft_forward(N);
    let window: Vec<f32> = (0..N)
        .map(|i| (std::f32::consts::PI * i as f32 / N as f32).sin().powi(2))
        .collect();
    let mut power = vec![0.0f32; BINS];
    let mut frames = 0;
    let mut start = RATE / 2;
    while start + N <= (RATE * 27 / 2).min(audio.len()) {
        let mut buf: Vec<Complex<f32>> = (0..N)
            .map(|i| Complex::new(audio[start + i] * window[i], 0.0))
            .collect();
        fft.process(&mut buf);
        for (p, c) in power.iter_mut().zip(&buf) {
            *p += c.norm_sqr();
        }
        frames += 1;
        start += N / 2;
    }
    power.iter_mut().for_each(|p| *p /= frames.max(1) as f32);
    power
}

fn noise_of(power: &[f32]) -> f32 {
    let mut band: Vec<f32> = power[(200.0 / BIN) as usize..].to_vec();
    band.sort_by(f32::total_cmp);
    band[band.len() / 5]
}

fn to_f32(audio: &[i16]) -> Vec<f32> {
    audio.iter().map(|&s| f32::from(s)).collect()
}

/// A full decode's frequencies, as the program's waterfall and "Band Activity" would have them.
fn decode_all(audio: &[i16]) -> Vec<f32> {
    let mut session = Session::<Ft8>::with_band(fts_decode::DEFAULT_BAND);
    let mut found: Vec<f32> = session
        .decode_fast(0, audio, &unlimited)
        .into_iter()
        .map(|d| d.freq_hz)
        .collect();
    session.decode_background(&unlimited, &mut |d| found.push(d.freq_hz));
    found
}

/// Power over a signal's 50 Hz and 10 Hz either side, in noise bins.
fn load_at(power: &[f32], noise: f32, f: u32) -> f32 {
    let lo = ((f as f32 - 10.0) / BIN).floor() as usize;
    let hi = (((f as f32 + 60.0) / BIN).ceil() as usize).min(BINS - 1);
    power[lo..=hi].iter().sum::<f32>() / noise
}

fn score(history: &[&Period], f: u32) -> f32 {
    history.iter().map(|p| load_at(&p.power, p.noise, f)).sum()
}

/// `quietest`, but the current frequency is kept until it has `hold` times the power of that.
fn steady(history: &[&Period], current: u32, hold: f32) -> u32 {
    let best = quietest(history);
    if score(history, current) <= hold * score(history, best) {
        current
    } else {
        best
    }
}

fn quietest(history: &[&Period]) -> u32 {
    (RANGE.0..=RANGE.1)
        .step_by(10)
        .min_by(|&a, &b| score(history, a).total_cmp(&score(history, b)))
        .unwrap()
}

fn free(history: &[&Period], current: u32) -> u32 {
    let busy: Vec<u32> = history
        .iter()
        .flat_map(|p| p.decodes.iter().map(|&f| f.round() as u32))
        .collect();
    fts_core::slots::free(&busy, current, fts_core::Mode::Ft8, false).unwrap_or(current)
}

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// A way's choice for a period: the series, the period, the frequency.
type Pick = (usize, usize, u32);

/// One decode to make: our CQ at `freq` and `level` dB in period `period` of series `series`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Job {
    series: usize,
    period: usize,
    freq: u32,
    level: i32,
}

fn main() {
    let mut levels: Vec<i32> = vec![-24, -22, -20];
    let mut lags: Vec<i64> = vec![2, 4, 20];
    let mut hold_db = 3.0f32;
    let mut only: Vec<String> = Vec::new();
    let mut threads = 4;
    let mut cache: Option<PathBuf> = None;
    let mut dirs = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--levels" => levels = list(args.next()),
            "--lags" => lags = list(args.next()),
            "--hold" => hold_db = list::<f32>(args.next())[0],
            "--ways" => only = list(args.next()),
            "--threads" => threads = list::<usize>(args.next())[0],
            "--cache" => cache = Some(args.next().unwrap_or_else(|| usage()).into()),
            s if s.starts_with("--") => usage(),
            _ => dirs.push(PathBuf::from(a)),
        }
    }
    if dirs.is_empty() || lags.iter().any(|k| k % 2 != 0 || *k < 2) {
        usage();
    }

    // The series: their periods, each decoded in full once (cached by name).
    let mut series: Vec<Vec<Period>> = Vec::new();
    for dir in &dirs {
        let mut files: Vec<(i64, PathBuf)> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| {
                let p = e.ok()?.path();
                (p.extension()? == "wav").then(|| Some((slot_of(&p)?, p)))?
            })
            .collect();
        files.sort();
        let key = dir
            .to_string_lossy()
            .replace(['/', '.'], "_")
            .trim_matches('_')
            .to_string();
        let cached: Option<HashMap<i64, Vec<f32>>> = cache.as_ref().and_then(|c| {
            let text = std::fs::read_to_string(c.join(format!("{key}.tsv"))).ok()?;
            Some(
                text.lines()
                    .filter_map(|l| {
                        let (slot, freqs) = l.split_once('\t')?;
                        let freqs = freqs
                            .split(',')
                            .filter(|f| !f.is_empty())
                            .map(|f| f.parse().unwrap())
                            .collect();
                        Some((slot.parse().ok()?, freqs))
                    })
                    .collect(),
            )
        });
        let audio: Vec<(i64, Vec<i16>)> = files
            .iter()
            .filter_map(|(slot, p)| Some((*slot, load(p)?)))
            .collect();
        let decodes: Vec<Vec<f32>> = match &cached {
            Some(c) if audio.iter().all(|(s, _)| c.contains_key(s)) => {
                audio.iter().map(|(s, _)| c[s].clone()).collect()
            }
            _ => {
                let out = Mutex::new(vec![Vec::new(); audio.len()]);
                let next = AtomicUsize::new(0);
                std::thread::scope(|scope| {
                    for _ in 0..threads {
                        scope.spawn(|| {
                            loop {
                                let i = next.fetch_add(1, Ordering::Relaxed);
                                if i >= audio.len() {
                                    break;
                                }
                                let found = decode_all(&audio[i].1);
                                out.lock().unwrap()[i] = found;
                            }
                        });
                    }
                });
                let out = out.into_inner().unwrap();
                if let Some(c) = &cache {
                    std::fs::create_dir_all(c).unwrap();
                    let text: String = audio
                        .iter()
                        .zip(&out)
                        .map(|((s, _), f)| {
                            let f: Vec<String> = f.iter().map(|x| format!("{x:.1}")).collect();
                            format!("{s}\t{}\n", f.join(","))
                        })
                        .collect();
                    std::fs::write(c.join(format!("{key}.tsv")), text).unwrap();
                }
                out
            }
        };
        let periods: Vec<Period> = audio
            .into_iter()
            .zip(decodes)
            .map(|((slot, audio), decodes)| {
                let power = spectrum(&to_f32(&audio));
                let noise = noise_of(&power);
                Period {
                    slot,
                    audio,
                    decodes,
                    power,
                    noise,
                }
            })
            .collect();
        eprintln!(
            "s{}: {}: {} periods",
            series.len() + 1,
            dir.display(),
            periods.len()
        );
        series.push(periods);
    }

    // What the unit signal puts into the spectrum, for the level against the noise: WSJT-X's
    // SNR is the signal's power against the noise in 2500 Hz.
    let unit = {
        let tx = encode(MfskMode::Ft8, MESSAGES[0]).unwrap();
        let frame = tx.synthesize(&TxAudio::new(RATE as u32, 1500.0));
        let mut audio = vec![0.0f32; RATE * 15];
        let start = tx.tx_buffer_start(RATE as u32);
        for (i, s) in frame.iter().enumerate() {
            if start + i < audio.len() {
                audio[start + i] = *s;
            }
        }
        spectrum(&audio).iter().sum::<f32>()
    };
    let noise_bins = 2500.0 / BIN;

    // The choices: for each lag, way and period, the frequency.
    let hold = 10f32.powf(hold_db / 10.0);
    let shown = |way: &str| only.is_empty() || only.iter().any(|w| w == way);
    let mut choices: BTreeMap<(i64, &str), Vec<Pick>> = BTreeMap::new();
    let mut moves: BTreeMap<(i64, &str), usize> = BTreeMap::new();
    for &lag in &lags {
        for (s, periods) in series.iter().enumerate() {
            let at: HashMap<i64, usize> = periods
                .iter()
                .enumerate()
                .map(|(i, p)| (p.slot, i))
                .collect();
            let get = |slot: i64| at.get(&slot).map(|&i| &periods[i]);
            let mut last: HashMap<&str, u32> = HashMap::new();
            for (i, p) in periods.iter().enumerate() {
                let (Some(a), Some(b), Some(c), Some(d)) = (
                    get(p.slot - lag + 1),
                    get(p.slot - lag),
                    get(p.slot - lag - 1),
                    get(p.slot - lag - 2),
                ) else {
                    continue;
                };
                let (Some(e), Some(g)) = (get(p.slot - 1), get(p.slot - 3)) else {
                    continue;
                };
                let random = RANGE.0
                    + (splitmix((s as u64) << 32 | i as u64) % u64::from((RANGE.1 - RANGE.0) / 10))
                        as u32
                        * 10;
                let current = |way: &str| *last.get(way).unwrap_or(&1500);
                let picks = [
                    ("fixed", 1500),
                    ("random", random),
                    ("wsjtz", free(&[a, b, c], current("wsjtz"))),
                    ("parity", free(&[b, d], current("parity"))),
                    ("quiet", quietest(&[b, d])),
                    ("steady", steady(&[b, d], current("steady"), hold)),
                    ("other", quietest(&[e, g])),
                    ("blend", quietest(&[b, d, e, g])),
                    ("oracle", quietest(&[p])),
                ];
                for (way, f) in picks {
                    if !shown(way) {
                        continue;
                    }
                    if last.get(way).is_some_and(|&l| l != f) {
                        *moves.entry((lag, way)).or_default() += 1;
                    }
                    last.insert(way, f);
                    choices.entry((lag, way)).or_default().push((s, i, f));
                }
            }
        }
    }

    // The decodes, each once.
    let mut jobs: Vec<Job> = choices
        .values()
        .flatten()
        .flat_map(|&(series, period, freq)| {
            levels.iter().map(move |&level| Job {
                series,
                period,
                freq,
                level,
            })
        })
        .collect();
    jobs.sort();
    jobs.dedup();
    eprintln!("{} decodes", jobs.len());
    let results: Mutex<HashMap<Job, (bool, f32)>> = Mutex::new(HashMap::new());
    let next = AtomicUsize::new(0);
    let series = Arc::new(series);
    let started = std::time::Instant::now();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    if n >= jobs.len() {
                        break;
                    }
                    if n.is_multiple_of(500) {
                        eprintln!(
                            "{n} / {} in {:.0} s",
                            jobs.len(),
                            started.elapsed().as_secs_f32()
                        );
                    }
                    let job = jobs[n];
                    let p = &series[job.series][job.period];
                    let text = MESSAGES[(p.slot.rem_euclid(4) / 2) as usize];
                    let tx = encode(MfskMode::Ft8, text).unwrap();
                    let frame = tx.synthesize(&TxAudio::new(RATE as u32, job.freq as f32));
                    let gain =
                        (10f32.powf(job.level as f32 / 10.0) * p.noise * noise_bins / unit).sqrt();
                    let mut audio = to_f32(&p.audio);
                    let start = tx.tx_buffer_start(RATE as u32);
                    for (i, s) in frame.iter().enumerate() {
                        if let Some(a) = audio.get_mut(start + i) {
                            *a += gain * s;
                        }
                    }
                    let audio: Vec<i16> = audio
                        .iter()
                        .map(|&s| s.round().clamp(-32768.0, 32767.0) as i16)
                        .collect();
                    let band = (job.freq as f32 - 100.0, job.freq as f32 + 100.0);
                    let mut session = Session::<Ft8>::with_band(band);
                    let mut found = session.decode_fast(0, &audio, &unlimited);
                    session.decode_background(&unlimited, &mut |d| found.push(d));
                    let hit = found.iter().find(|d| d.text == text);
                    let r = (hit.is_some(), hit.map_or(f32::NAN, |d| d.snr_db));
                    results.lock().unwrap().insert(job, r);
                }
            });
        }
    });
    let results = results.into_inner().unwrap();

    // Calibration: what the decoder says of the level asked.
    for &level in &levels {
        let said: Vec<f32> = results
            .iter()
            .filter(|(j, r)| j.level == level && r.0)
            .map(|(_, r)| r.1)
            .collect();
        let mean = said.iter().sum::<f32>() / said.len().max(1) as f32;
        println!(
            "level {level:+} dB: the decoder says {mean:+.1} dB on average ({} decoded)",
            said.len()
        );
    }
    println!();
    print!("{:>4} {:>8} {:>6} {:>6}", "lag", "way", "n", "moves");
    for level in &levels {
        print!(" {:>7}", format!("{level:+}dB"));
    }
    print!(" {:>7}", "all");
    for s in 0..dirs.len() {
        print!(" {:>6}", format!("s{}", s + 1));
    }
    println!();
    for &lag in &lags {
        for way in WAYS.into_iter().filter(|w| shown(w)) {
            let picks = &choices[&(lag, way)];
            print!(
                "{lag:>4} {way:>8} {:>6} {:>6}",
                picks.len(),
                moves.get(&(lag, way)).unwrap_or(&0)
            );
            let (mut all, mut all_n) = (0, 0);
            for &level in &levels {
                let ok = picks
                    .iter()
                    .filter(|&&(series, period, freq)| {
                        results[&Job {
                            series,
                            period,
                            freq,
                            level,
                        }]
                            .0
                    })
                    .count();
                all += ok;
                all_n += picks.len();
                print!(" {:>6.1}%", 100.0 * ok as f32 / picks.len() as f32);
            }
            print!(" {:>6.1}%", 100.0 * all as f32 / all_n as f32);
            // Each series alone, all levels.
            for s in 0..dirs.len() {
                let mine: Vec<_> = picks.iter().filter(|p| p.0 == s).collect();
                let ok: usize = levels
                    .iter()
                    .map(|&level| {
                        mine.iter()
                            .filter(|&&&(series, period, freq)| {
                                results[&Job {
                                    series,
                                    period,
                                    freq,
                                    level,
                                }]
                                    .0
                            })
                            .count()
                    })
                    .sum();
                let n = mine.len() * levels.len();
                print!(" {:>5.1}%", 100.0 * ok as f32 / n.max(1) as f32);
            }
            println!();
        }
        println!();
    }
}
