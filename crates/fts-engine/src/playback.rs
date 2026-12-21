// SPDX-License-Identifier: GPL-3.0-only
//! Recordings in place of the sound card: WSJT-X's "Save all" files, one period a file.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use mfsk_core::engine::dsp::resample::resample_f32_to_12k;

use crate::rx::{RATE, Timing};
use crate::time::now_ms;

/// The lowest rate a recording is read at. A header may claim any: none at all, or one so low
/// that the same sound at 12 kHz would not fit in memory.
const MIN_WAV_RATE: u32 = 1_000;

/// A recording as 12 kHz mono: the first channel, resampled if it was made at another rate.
pub fn read_wav(path: &Path) -> Result<Vec<i16>, String> {
    let named = |e: String| format!("{}: {e}", path.display());
    let file = std::fs::File::open(path).map_err(|e| named(e.to_string()))?;
    wav(std::io::BufReader::new(file)).map_err(named)
}

/// [`read_wav`] of what a file holds, whatever its header claims.
fn wav(file: impl std::io::Read) -> Result<Vec<i16>, String> {
    let mut reader = hound::WavReader::new(file).map_err(|e| e.to_string())?;
    let spec = reader.spec();
    if spec.sample_rate < MIN_WAV_RATE {
        return Err(format!("a sample rate of {} Hz", spec.sample_rate));
    }
    let channels = spec.channels.max(1) as usize;
    let err = |e: hound::Error| e.to_string();
    let first: Vec<f32> = match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Int, 16) if spec.sample_rate == RATE => {
            let all: Vec<i16> = reader
                .samples::<i16>()
                .collect::<Result<_, _>>()
                .map_err(err)?;
            return Ok(all.into_iter().step_by(channels).collect());
        }
        (hound::SampleFormat::Int, bits) => {
            // Up to 32 bits: of a wider sample the reader gives none, whatever the header says.
            let scale = 1.0 / (1u64 << (bits.clamp(1, 32) - 1)) as f32;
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
    let n = |i: usize| i64::from(b[i] - b'0') * 10 + i64::from(b[i + 1] - b'0');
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
    files: Vec<PathBuf>,
    timing: Timing,
    offset_ms: f64,
    stop: Arc<AtomicBool>,
    on_audio: impl FnMut(f64, Vec<i16>) + Send + 'static,
    on_error: impl FnMut(String) + Send + 'static,
    on_end: impl FnOnce() + Send + 'static,
) -> JoinHandle<()> {
    #[expect(
        clippy::expect_used,
        reason = "the system refuses a thread only when out of threads or memory: the engine stops then, and unwinding releases PTT"
    )]
    let thread = std::thread::Builder::new()
        .name("playback".into())
        .spawn(move || play(files, timing, offset_ms, &stop, on_audio, on_error, on_end))
        .expect("a thread for playback");
    thread
}

/// The playback thread: `spawn_realtime`'s files played until they end or `stop` is set.
fn play(
    files: Vec<PathBuf>,
    timing: Timing,
    offset_ms: f64,
    stop: &AtomicBool,
    mut on_audio: impl FnMut(f64, Vec<i16>),
    mut on_error: impl FnMut(String),
    on_end: impl FnOnce(),
) {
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
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the clock's milliseconds since 1970 and its offset, which an NTP era bounds: far inside an i64"
    )]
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Mode;
    use proptest::prelude::*;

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

    /// The `fmt ` chunk of a WAV file as its fields say; the extensible form with the bits that
    /// count and the GUID of integer or of floating-point samples.
    fn fmt_chunk(
        format: u16,
        channels: u16,
        rate: u32,
        bits: u16,
        valid_bits: u16,
        float: bool,
    ) -> Vec<u8> {
        let block = channels.wrapping_mul(bits / 8);
        let mut fmt = Vec::new();
        fmt.extend(format.to_le_bytes());
        fmt.extend(channels.to_le_bytes());
        fmt.extend(rate.to_le_bytes());
        fmt.extend(u32::from(block).wrapping_mul(rate).to_le_bytes());
        fmt.extend(block.to_le_bytes());
        fmt.extend(bits.to_le_bytes());
        if format == 0xfffe {
            fmt.extend(22u16.to_le_bytes());
            fmt.extend(valid_bits.to_le_bytes());
            fmt.extend(0u32.to_le_bytes());
            fmt.push(if float { 3 } else { 1 });
            fmt.extend([
                0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71,
            ]);
        }
        fmt
    }

    /// A WAV file of a `fmt ` chunk and `sound`, of which its header says there are `claimed`
    /// bytes.
    fn wav_file(fmt: &[u8], sound: &[u8], claimed: u32) -> Vec<u8> {
        let mut file = b"RIFF".to_vec();
        file.extend(
            u32::try_from(20 + fmt.len() + sound.len())
                .unwrap()
                .to_le_bytes(),
        );
        file.extend(b"WAVEfmt ");
        file.extend(u32::try_from(fmt.len()).unwrap().to_le_bytes());
        file.extend(fmt);
        file.extend(b"data");
        file.extend(claimed.to_le_bytes());
        file.extend(sound);
        file
    }

    /// Something like a WAV file: a header that claims any format, rate, width and number of
    /// channels, and a few bytes of sound: whole samples, as many as it says, or fewer.
    fn wav_like() -> impl Strategy<Value = Vec<u8>> {
        let format =
            prop_oneof![3 => Just(1u16), 1 => Just(3), 3 => Just(0xfffe), 1 => any::<u16>()];
        let rate = prop_oneof![
            Just(0u32),
            Just(1),
            Just(MIN_WAV_RATE - 1),
            Just(6_400),
            Just(RATE),
            Just(48_000),
            MIN_WAV_RATE..200_000,
        ];
        let bits = prop_oneof![2 => Just(8u16), 2 => Just(16), 1 => Just(24), 1 => Just(32), 1 => any::<u16>()];
        let header = (format, 0u16..4, rate, bits, any::<u16>(), any::<bool>());
        let sound = prop::collection::vec(any::<u8>(), 0..64);
        (header, sound, prop::bool::weighted(0.8)).prop_map(|(header, mut sound, whole)| {
            let (format, channels, rate, bits, valid_bits, float) = header;
            let fmt = fmt_chunk(format, channels, rate, bits, valid_bits, float);
            if whole {
                let block = usize::from(channels.wrapping_mul(bits / 8)).max(1);
                sound.truncate(sound.len() - sound.len() % block);
                wav_file(&fmt, &sound, u32::try_from(sound.len()).unwrap())
            } else {
                wav_file(&fmt, &sound, u32::MAX - 1)
            }
        })
    }

    proptest! {
        /// A file may have any name: it names a period or it does not.
        #[test]
        fn any_name_is_a_period_or_none(
            name in prop_oneof!["[0-9]{6}_[0-9]{6}\\PC{0,6}", "[0-9_]{0,16}", "\\PC{0,16}"],
        ) {
            let _ = period_from_name(Path::new(&name), Timing::of(Mode::Ft8));
        }

        /// A file may claim anything of itself: it reads as a recording or is refused.
        #[test]
        fn any_file_reads_as_a_recording_or_is_refused(file in wav_like()) {
            let _ = wav(std::io::Cursor::new(file));
        }
    }

    /// A header may claim no sample rate at all, or one no recording has.
    #[test]
    fn a_recording_with_no_sample_rate_is_refused() {
        let header = |rate: u32| wav_file(&fmt_chunk(1, 1, rate, 16, 0, false), &[1, 0], 2);
        assert_eq!(
            wav(std::io::Cursor::new(header(0))),
            Err("a sample rate of 0 Hz".to_string())
        );
        assert!(wav(std::io::Cursor::new(header(5))).is_err());
        assert_eq!(wav(std::io::Cursor::new(header(RATE))), Ok(vec![1]));
    }
}
