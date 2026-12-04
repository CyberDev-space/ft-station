// SPDX-License-Identifier: GPL-3.0-only
//! The receive side before the decoder: the period's timing, the audio of a period put together
//! by the clock, the level and clipping of the input, the waterfall.

use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

use crate::api::{AudioLevel, Mode, SpectrumRow};

/// The decoder's sample rate.
pub const RATE: u32 = fts_decode::SAMPLE_RATE;

/// When things happen in a period of a mode, milliseconds from its start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    pub period_ms: i64,
    /// When the period is decoded: WSJT-X's `hsymStop`, 50 half-symbols of FT8 (14.4 s) and 21
    /// of FT4 (6.048 s). A signal that started late enough to end after it is not in the decode.
    pub decode_ms: i64,
    /// When the audio of a transmission starts: WSJT-X's `Modulator` `delay_ms`, 500 ms for FT8
    /// and 300 ms for FT4 (`Encoded::tx_buffer_start` of mfsk-core says the same).
    pub tx_delay_ms: i64,
}

impl Timing {
    pub fn of(mode: Mode) -> Self {
        match mode {
            Mode::Ft8 => Timing {
                period_ms: 15_000,
                decode_ms: 14_400,
                tx_delay_ms: 500,
            },
            Mode::Ft4 => Timing {
                period_ms: 7_500,
                decode_ms: 6_048,
                tx_delay_ms: 300,
            },
        }
    }

    /// The end of the reply deadline, from the start of the period decoded: the fast decodes must
    /// be in, and the automaton's answer made, before the next period's transmission starts, with
    /// 150 ms for the answer, PTT and the audio. FT8: 15.35 s, 0.95 s after the decode starts;
    /// FT4: 7.65 s, 1.6 s after.
    pub fn reply_deadline_ms(&self) -> i64 {
        self.period_ms + self.tx_delay_ms - 150
    }

    /// The samples of a whole period.
    pub fn period_samples(&self) -> usize {
        (self.period_ms * RATE as i64 / 1000) as usize
    }

    pub fn decode_samples(&self) -> usize {
        (self.decode_ms * RATE as i64 / 1000) as usize
    }

    /// The period `unix_ms` falls in.
    pub fn period_at(&self, unix_ms: i64) -> i64 {
        unix_ms.div_euclid(self.period_ms)
    }

    pub fn start_ms(&self, period: i64) -> i64 {
        period * self.period_ms
    }
}

/// A period heard up to its decoding moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Ready {
    pub period: i64,
    /// The whole period at 12 kHz: zeros where nothing was heard, after the decoding moment too.
    pub samples: Vec<i16>,
}

/// Puts a stream of 12 kHz audio together into periods by the clock.
///
/// The first block of a period is placed by its time, as WSJT-X's `Detector` starts its buffer
/// again when the clock passes a period's start; within the period the audio follows on, so a
/// sound card whose clock runs a little fast or slow against the computer's shifts the signals by
/// at most what it gains in one period. A gap of more than 0.1 s (a stall, lost buffers) places
/// the audio by its time again.
pub struct Assembler {
    timing: Timing,
    period: Option<i64>,
    buf: Vec<i16>,
    pos: usize,
    delivered: bool,
}

const RESYNC_SAMPLES: usize = RATE as usize / 10;

impl Assembler {
    pub fn new(timing: Timing) -> Self {
        Assembler {
            timing,
            period: None,
            buf: vec![0; timing.period_samples()],
            pos: 0,
            delivered: false,
        }
    }

    pub fn timing(&self) -> Timing {
        self.timing
    }

    /// Add `samples`, the first heard at `t0_ms` (milliseconds since 1970 UTC, fractional), and
    /// hand out each period that reaches its decoding moment.
    pub fn push(&mut self, t0_ms: f64, samples: &[i16], out: &mut Vec<Ready>) {
        let per_ms = RATE as f64 / 1000.0;
        let period_ms = self.timing.period_ms as f64;
        let mut i = 0;
        while i < samples.len() {
            let t = t0_ms + i as f64 / per_ms;
            let p = (t / period_ms).floor() as i64;
            let at = (((t - p as f64 * period_ms) * per_ms).round() as usize).min(self.buf.len());
            if self.period != Some(p) {
                self.period = Some(p);
                self.buf.fill(0);
                self.pos = at;
                // Heard from past its decoding moment: nothing of it to decode.
                self.delivered = at >= self.timing.decode_samples();
            } else if at.abs_diff(self.pos) > RESYNC_SAMPLES {
                self.pos = at;
            }
            // The first sample of the next period by the clock.
            let next = (((p + 1) as f64 * period_ms - t0_ms) * per_ms)
                .ceil()
                .max(0.0) as usize;
            let end = next.clamp(i + 1, samples.len());
            let n = (end - i).min(self.buf.len() - self.pos);
            self.buf[self.pos..self.pos + n].copy_from_slice(&samples[i..i + n]);
            self.pos += n;
            // What does not fit is a clock that ran fast: dropped.
            i = end;
            if !self.delivered && self.pos >= self.timing.decode_samples() {
                self.delivered = true;
                out.push(Ready {
                    period: p,
                    samples: self.buf.clone(),
                });
            }
        }
    }
}

/// The level of the input, worked out on the device's own samples before resampling, a quarter
/// of a second at a time.
///
/// Clipping shows in two ways (`docs/bench/own-recordings.md`, "The station's sound path"):
/// samples at full scale, and the flat tops a clipped signal keeps after something after the
/// clipping (the Windows volume slider) has turned it down. A flat top is three or more equal
/// samples in a row at the highest or the lowest value of the block: the peak of a band-limited
/// signal at 48 kHz moves between samples, so these come only from clipping, or a strong hum.
pub struct Meter {
    block: usize,
    buf: Vec<f32>,
}

const FULL_SCALE: f32 = 32767.0 / 32768.0;

impl Meter {
    pub fn new(device_rate: u32) -> Self {
        let block = (device_rate / 4).max(1) as usize;
        Meter {
            block,
            buf: Vec::with_capacity(block),
        }
    }

    /// Add samples (-1..1); a level comes out for each block completed.
    pub fn push(&mut self, samples: &[f32], mut out: impl FnMut(AudioLevel)) {
        for &x in samples {
            self.buf.push(x);
            if self.buf.len() == self.block {
                out(level(&self.buf));
                self.buf.clear();
            }
        }
    }
}

fn db(x: f32) -> f32 {
    if x > 0.0 {
        (20.0 * x.log10()).max(-120.0)
    } else {
        -120.0
    }
}

pub fn level(buf: &[f32]) -> AudioLevel {
    let n = buf.len().max(1);
    let hi = buf.iter().copied().fold(f32::MIN, f32::max);
    let lo = buf.iter().copied().fold(f32::MAX, f32::min);
    let peak = hi.abs().max(lo.abs());
    let rms = (buf.iter().map(|x| x * x).sum::<f32>() / n as f32).sqrt();
    let mut clipped = 0;
    let mut i = 0;
    while i < buf.len() {
        let x = buf[i];
        let mut j = i + 1;
        while j < buf.len() && buf[j] == x {
            j += 1;
        }
        let run = j - i;
        if x.abs() >= FULL_SCALE || (run >= 3 && x != 0.0 && (x == hi || x == lo)) {
            clipped += run;
        }
        i = j;
    }
    AudioLevel {
        rms_db: db(rms),
        peak_db: db(peak),
        clipped: clipped as f32 / n as f32,
    }
}

/// The waterfall: a line of the spectrum every 750 samples (16 a second), each from the last
/// 4096 samples (2.93 Hz a bin, 0–6000 Hz), in brightness 0–255 against a noise floor that
/// follows the band.
pub struct Spectrum {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    ring: Vec<i16>,
    at: usize,
    since: usize,
    floor_db: Option<f32>,
    scratch: Vec<Complex<f32>>,
}

pub const FFT_LEN: usize = 4096;
pub const HOP: usize = 750;

impl Default for Spectrum {
    fn default() -> Self {
        let fft = FftPlanner::new().plan_fft_forward(FFT_LEN);
        let window = (0..FFT_LEN)
            .map(|i| {
                let x = std::f32::consts::PI * i as f32 / FFT_LEN as f32;
                x.sin() * x.sin()
            })
            .collect();
        Spectrum {
            fft,
            window,
            ring: vec![0; FFT_LEN],
            at: 0,
            since: 0,
            floor_db: None,
            scratch: vec![Complex::default(); FFT_LEN],
        }
    }
}

impl Spectrum {
    pub fn push(&mut self, samples: &[i16], out: &mut Vec<SpectrumRow>) {
        for &s in samples {
            self.ring[self.at] = s;
            self.at = (self.at + 1) % FFT_LEN;
            self.since += 1;
            if self.since == HOP {
                self.since = 0;
                out.push(self.row());
            }
        }
    }

    fn row(&mut self) -> SpectrumRow {
        for (k, c) in self.scratch.iter_mut().enumerate() {
            let s = self.ring[(self.at + k) % FFT_LEN] as f32 / 32768.0;
            *c = Complex::new(s * self.window[k], 0.0);
        }
        self.fft.process(&mut self.scratch);
        let dbs: Vec<f32> = self.scratch[..FFT_LEN / 2]
            .iter()
            .map(|c| 10.0 * (c.norm_sqr() + 1e-20).log10())
            .collect();
        // The noise floor: the 20th percentile of 200–3000 Hz, followed slowly.
        let hz = RATE as f32 / FFT_LEN as f32;
        let mut band: Vec<f32> = dbs[(200.0 / hz) as usize..(3000.0 / hz) as usize].to_vec();
        let k = band.len() / 5;
        let (_, p20, _) = band.select_nth_unstable_by(k, f32::total_cmp);
        let p20 = *p20;
        let floor = match self.floor_db {
            None => p20,
            Some(f) => f + 0.1 * (p20 - f),
        };
        self.floor_db = Some(floor);
        SpectrumRow {
            hz_per_bin: hz,
            bins: dbs
                .iter()
                .map(|d| ((d - floor + 6.0) * 255.0 / 60.0).clamp(0.0, 255.0) as u8)
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_period_is_put_together_by_the_clock() {
        let t = Timing::of(Mode::Ft8);
        let mut a = Assembler::new(t);
        let mut out = Vec::new();
        // Monitoring starts 2 s into period 1000, in blocks of 10 ms.
        let start = 1000.0 * 15_000.0 + 2_000.0;
        let block = vec![1i16; 120];
        let mut ms = start;
        while ms < start + 12_000.0 {
            a.push(ms, &block, &mut out);
            ms += 10.0;
        }
        assert!(out.is_empty());
        while out.is_empty() {
            a.push(ms, &block, &mut out);
            ms += 10.0;
        }
        // Handed out at 14.4 s: zeros before monitoring started and after the decoding moment.
        assert!((ms - 1000.0 * 15_000.0 - 14_400.0).abs() <= 10.0, "{ms}");
        let r = &out[0];
        assert_eq!(r.period, 1000);
        assert_eq!(r.samples.len(), 180_000);
        assert_eq!(r.samples[23_999], 0);
        assert_eq!(r.samples[24_000], 1);
        assert_eq!(r.samples[172_799], 1);
        assert_eq!(r.samples[173_000], 0);
    }

    #[test]
    fn a_block_across_the_start_of_a_period_is_split_by_the_clock() {
        let t = Timing::of(Mode::Ft4);
        let mut a = Assembler::new(t);
        let mut out = Vec::new();
        // One block of 8 s from 7 s into period 10: the end of 10 and most of 11.
        let samples: Vec<i16> = (0..96_000).map(|i| (i % 1000) as i16 + 1).collect();
        a.push(10.0 * 7_500.0 + 7_000.0, &samples, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].period, 11);
        // The sample 0.5 s into the block is the first of period 11.
        assert_eq!(out[0].samples[0], samples[6_000]);
        assert_eq!(out[0].samples[72_575], samples[6_000 + 72_575]);
    }

    #[test]
    fn flat_tops_count_as_clipping_and_a_clean_tone_does_not() {
        let rate = 48_000.0;
        let tone: Vec<f32> = (0..12_000)
            .map(|i| 0.5 * (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / rate).sin())
            .collect();
        let clean = level(&tone);
        assert_eq!(clean.clipped, 0.0);
        assert!((clean.peak_db + 6.02).abs() < 0.1, "{}", clean.peak_db);
        assert!((clean.rms_db + 9.03).abs() < 0.1, "{}", clean.rms_db);
        // Clipped at 0.3 and turned down: flat tops below full scale.
        let clipped: Vec<f32> = tone.iter().map(|x| x.clamp(-0.3, 0.3) * 0.8).collect();
        assert!(level(&clipped).clipped > 0.2);
        // Full scale counts even without a flat top.
        let mut full = tone.clone();
        full[100] = 1.0;
        assert_eq!(level(&full).clipped, 1.0 / 12_000.0);
    }

    #[test]
    fn a_tone_shows_in_its_bin_of_the_waterfall() {
        let mut s = Spectrum::default();
        let mut seed: u32 = 1;
        let samples: Vec<i16> = (0..12_000)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = ((seed >> 16) % 201) as f32 - 100.0;
                (3000.0 * (2.0 * std::f32::consts::PI * 1500.0 * i as f32 / 12_000.0).sin() + noise)
                    as i16
            })
            .collect();
        let mut rows = Vec::new();
        s.push(&samples, &mut rows);
        assert_eq!(rows.len(), 16);
        let row = rows.last().unwrap();
        assert_eq!(row.bins.len(), FFT_LEN / 2);
        assert_eq!(row.hz_per_bin * 512.0, 1500.0);
        assert_eq!(row.bins[512], 255);
        // The noise sits a little above the floor.
        let mut noise = row.bins[300..400].to_vec();
        noise.sort();
        assert!((10..100).contains(&noise[50]), "{}", noise[50]);
    }
}
