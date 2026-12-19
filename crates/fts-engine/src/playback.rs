// SPDX-License-Identifier: GPL-3.0-only
//! Recordings in place of the sound card: WSJT-X's "Save all" files, one period a file.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use mfsk_core::engine::dsp::resample::resample_f32_to_12k;

use crate::rx::{RATE, Timing};
use crate::time::now_ms;

/// A recording as 12 kHz mono: the first channel, resampled if it was made at another rate.
pub fn read_wav(path: &Path) -> Result<Vec<i16>, String> {
    let mut reader =
        hound::WavReader::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let spec = reader.spec();
    let channels = spec.channels.max(1) as usize;
    let err = |e: hound::Error| format!("{}: {e}", path.display());
    let first: Vec<f32> = match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Int, 16) if spec.sample_rate == RATE => {
            let all: Vec<i16> = reader
                .samples::<i16>()
                .collect::<Result<_, _>>()
                .map_err(err)?;
            return Ok(all.into_iter().step_by(channels).collect());
        }
        (hound::SampleFormat::Int, bits) => {
            let scale = 1.0 / (1u64 << (bits - 1)) as f32;
            reader
                .samples::<i32>()
                .step_by(channels)
                .map(|s| s.map(|s| s as f32 * scale))
                .collect::<Result<_, _>>()
                .map_err(err)?
        }
        (hound::SampleFormat::Float, _) => reader
            .samples::<f32>()
            .step_by(channels)
            .collect::<Result<_, _>>()
            .map_err(err)?,
    };
    Ok(resample_f32_to_12k(&first, spec.sample_rate))
}

/// The recordings named: a folder stands for its `.wav` files in the order of their names, which
/// for WSJT-X's "Save all" files is the order they were made in.
pub fn expand(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for path in paths {
        if path.is_dir() {
            let mut files: Vec<PathBuf> = std::fs::read_dir(&path)
                .into_iter()
                .flatten()
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|f| {
                    f.is_file() && f.extension().is_some_and(|x| x.eq_ignore_ascii_case("wav"))
                })
                .collect();
            files.sort();
            out.extend(files);
        } else {
            out.push(path);
        }
    }
    out
}

/// The period a file of WSJT-X's "Save all" is named after, `YYMMDD_HHMMSS`, if it is.
pub fn period_from_name(path: &Path, timing: Timing) -> Option<i64> {
    let stem = path.file_stem()?.to_str()?;
    let b = stem.as_bytes();
    if b.len() < 13 || b[6] != b'_' || !b[..6].iter().chain(&b[7..13]).all(u8::is_ascii_digit) {
        return None;
    }
    let n = |i: usize| (b[i] - b'0') as i64 * 10 + (b[i + 1] - b'0') as i64;
    let (year, month, day) = (2000 + n(0), n(2), n(4));
    let (hour, minute, second) = (n(7), n(9), n(11));
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    let seconds = days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second;
    Some(timing.period_at(seconds * 1000))
}

/// Days since 1970-01-01 of a date of the Gregorian calendar (H. Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Play `files` as a sound card would, one to a period from the next period on, in blocks of
/// 20 ms as the clock goes: the computer's clock, `offset_ms` ahead, the program's. Each file is
/// cut or filled with silence to a whole period.
pub fn spawn_realtime(
    files: Vec<std::path::PathBuf>,
    timing: Timing,
    offset_ms: f64,
    stop: Arc<AtomicBool>,
    mut on_audio: impl FnMut(f64, Vec<i16>) + Send + 'static,
    mut on_error: impl FnMut(String) + Send + 'static,
    on_end: impl FnOnce() + Send + 'static,
) -> JoinHandle<()> {
    std::thread::Builder::new()
        .name("playback".into())
        .spawn(move || {
            let sleep_until = |t: f64| loop {
                if stop.load(Ordering::Relaxed) {
                    return false;
                }
                let left = t - (now_ms() + offset_ms);
                if left <= 0.0 {
                    return true;
                }
                std::thread::sleep(Duration::from_secs_f64((left / 1000.0).min(0.05)));
            };
            let block = RATE as usize / 50;
            let mut next = timing.period_at((now_ms() + offset_ms) as i64) + 1;
            for path in files {
                let mut samples = match read_wav(&path) {
                    Ok(s) => s,
                    Err(e) => {
                        on_error(e);
                        continue;
                    }
                };
                samples.resize(timing.period_samples(), 0);
                let start = timing.start_ms(next) as f64;
                next += 1;
                for (k, chunk) in samples.chunks(block).enumerate() {
                    let t = start + k as f64 * 20.0;
                    if !sleep_until(t + 20.0) {
                        return;
                    }
                    on_audio(t, chunk.to_vec());
                }
            }
            on_end();
        })
        .expect("a thread for playback")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Mode;

    #[test]
    fn a_save_all_file_names_its_period() {
        let ft8 = Timing::of(Mode::Ft8);
        // 2026-12-04 10:15:30 UTC.
        assert_eq!(
            period_from_name(Path::new("dir/261204_101530.wav"), ft8),
            Some(1_796_379_330 / 15)
        );
        assert_eq!(period_from_name(Path::new("websdr_test1.wav"), ft8), None);
        assert_eq!(period_from_name(Path::new("000000_000002.wav"), ft8), None);
        assert_eq!(days_from_civil(2000, 1, 1), 10_957);
    }

    #[test]
    fn a_folder_stands_for_its_recordings_in_order() {
        let dir = crate::tests::temp_dir("expand");
        for name in ["261204_101515.wav", "261204_101500.WAV", "notes.txt"] {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        std::fs::create_dir_all(dir.join("inner.wav")).unwrap();
        let other = PathBuf::from("elsewhere/a.wav");
        assert_eq!(
            expand(vec![dir.clone(), other.clone()]),
            vec![
                dir.join("261204_101500.WAV"),
                dir.join("261204_101515.wav"),
                other
            ]
        );
    }
}
