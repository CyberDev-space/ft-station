// SPDX-License-Identifier: GPL-3.0-only
//! The receive side before the decoder: the period's timing, the audio of a period put together
//! by the clock, the level and clipping of the input, the waterfall.

use std::collections::VecDeque;
use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

use crate::api::{AudioLevel, Mode, SpectrumRow};
use crate::settings::{Settings, Spec};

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
        (self.period_ms * i64::from(RATE) / 1000) as usize
    }

    pub fn decode_samples(&self) -> usize {
        (self.decode_ms * i64::from(RATE) / 1000) as usize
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
/// the audio by its time again, and what is missing then is told.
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
    /// hand out each period that reaches its decoding moment. The samples missing before these
    /// come back: audio that was lost, within a period.
    pub fn push(&mut self, t0_ms: f64, samples: &[i16], out: &mut Vec<Ready>) -> usize {
        let per_ms = f64::from(RATE) / 1000.0;
        let period_ms = self.timing.period_ms as f64;
        let mut lost = 0;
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
                lost += at.saturating_sub(self.pos);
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
        lost
    }
}

/// The sample rate of a sound card as the computer's clock finds it.
///
/// A card gives, and takes, the samples its own clock counts, and calls that 48 kHz whatever it
/// is; WSJT-X takes it at its word. A card that is fast stretches all that is heard, so that a
/// signal slides against the decoder's symbols, further the later in the period, and squeezes
/// all that is sent. The USB input of an SDR Malamute runs at 48 177 Hz, 0.37 % over, while
/// its output takes the 48 000 it says: on a busy band a fifth to a quarter of the messages
/// are lost to that, and Windows marks a break in the input every 2.7 s, when one more packet
/// has come than it counted on
/// (`docs/bench/own-recordings.md`, "Sample rate of the transceiver's audio").
///
/// Frames are counted against a steady clock, with a mark every second, and the rate is the
/// slope of the line through the marks of the last two minutes. It is taken into use once it is
/// further from the one in use than the marks could put it, which the rate of a card with an
/// honest clock never is: such a card stays at its nominal rate.
pub struct TrueRate {
    nominal: f64,
    in_use: f64,
    frames: u64,
    /// When counting started, and the last call.
    since: Option<f64>,
    last: Option<f64>,
    /// The seconds and the frames counted by then.
    marks: VecDeque<(f64, u64)>,
}

/// A mark this often; marks kept this long; no rate from less than this. Seconds. Two minutes
/// of marks tell a rate from the one in use when it is 0.016 % from it: more than the crystals
/// of an honest card and of the computer are apart, and less than the decoder would notice.
const MARK_S: f64 = 1.0;
const MARKS_S: f64 = 120.0;
const SHORTEST_S: f64 = 20.0;
/// The first second of a stream is not counted: an output fills its buffer then.
const SETTLING_S: f64 = 1.0;
/// A call this long after the one before is a stall: what was counted is dropped.
const STALL_S: f64 = 0.5;
/// How far a mark may be from the line, seconds: a callback late, a packet more or less.
const MARK_OFF_S: f64 = 0.015;
/// Further from the nominal rate than this is no clock running off.
const FURTHEST: f64 = 0.02;

impl TrueRate {
    pub fn new(nominal: u32) -> Self {
        TrueRate {
            nominal: f64::from(nominal),
            in_use: f64::from(nominal),
            frames: 0,
            since: None,
            last: None,
            marks: VecDeque::new(),
        }
    }

    /// `frames` more have come, or gone, by `now`, seconds on a steady clock. The rate to use
    /// from now on comes back when it changes.
    pub fn push(&mut self, now: f64, frames: usize) -> Option<f64> {
        if self
            .last
            .is_some_and(|last| !(0.0..=STALL_S).contains(&(now - last)))
        {
            self.marks.clear();
            self.since = None;
        }
        self.last = Some(now);
        if now - *self.since.get_or_insert(now) < SETTLING_S {
            return None;
        }
        self.frames += frames as u64;
        if self.marks.back().is_some_and(|&(t, _)| now - t < MARK_S) {
            return None;
        }
        self.marks.push_back((now, self.frames));
        while self.marks.front().is_some_and(|&(t, _)| now - t > MARKS_S) {
            self.marks.pop_front();
        }
        let (rate, off) = self.measured()?;
        if (rate / self.nominal - 1.0).abs() > FURTHEST
            || (rate / self.in_use - 1.0).abs() <= 4.0 * off
        {
            return None;
        }
        self.in_use = rate;
        Some(rate)
    }

    /// The slope of the line through the marks, and how far off it may be, as a part of it: that
    /// of a line through as many points spread evenly, each off by [`MARK_OFF_S`].
    fn measured(&self) -> Option<(f64, f64)> {
        let (&(t0, n0), &(t1, _)) = (self.marks.front()?, self.marks.back()?);
        let span = t1 - t0;
        if span < SHORTEST_S {
            return None;
        }
        let n = self.marks.len() as f64;
        let (mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0);
        for &(t, f) in &self.marks {
            let (x, y) = (t - t0, (f - n0) as f64);
            sx += x;
            sy += y;
            sxx += x * x;
            sxy += x * y;
        }
        let rate = (n * sxy - sx * sy) / (n * sxx - sx * sx);
        Some((rate, MARK_OFF_S * (12.0 / n).sqrt() / span))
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

/// The waterfall as WSJT-X's "Wide Graph" makes it (`widegraph.cpp`, `plotter.cpp`, `flat4.f90`):
/// a spectrum every 750 samples (16 a second), each from the last 4096 (2.93 Hz a bin,
/// 0–6000 Hz); "N Avg" of them averaged into a line; a baseline shaped as the lower envelope of
/// the noise in the band decoded, a level or, with "Flatten", a curve; and "Gain" and "Zero"
/// turning decibels over the baseline into brightness 0–255.
///
/// Where WSJT-X is not followed:
/// * the baseline is raised to the middle of the noise, which "Zero" 0 puts at [`NOISE`], so the
///   noise looks the same at any "N Avg" and "Gain", on any band and at any volume. In WSJT-X the
///   noise moves with all of them, and with "Flatten" off nothing levels it at all;
/// * the baseline follows the band slowly, so a line does not flicker with the noise in it. WSJT-X
///   fits each line afresh, but each of its lines is many spectra.
pub struct Spectrum {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    ring: Vec<i16>,
    at: usize,
    /// Samples in the ring, up to its length: a spectrum of a ring still part empty would be of
    /// silence that was not heard.
    filled: usize,
    since: usize,
    scratch: Vec<Complex<f32>>,
    look: Look,
    /// The power of the spectra of the line under way, summed.
    sum: Vec<f32>,
    summed: u32,
    /// dB a bin.
    base: Option<Vec<f32>>,
    /// The period's lines over the baseline, summed: in dB for "Cumulative", as power for "Linear
    /// Avg".
    period_db: Vec<f32>,
    period_power: Vec<f32>,
    period_lines: u32,
    /// The stamp of the period begun, for its first line.
    stamp: Option<String>,
    /// The raw power of the spectra of the period under way, summed, 0–3200 Hz, and how many:
    /// what the quietest Tx frequency is found in ([`Spectrum::take_heard`]).
    heard: Vec<f32>,
    heard_spectra: u32,
}

/// The bins [`Spectrum::take_heard`] gives: up to 3200 Hz.
const HEARD_BINS: usize = (3200 * FFT_LEN as u32).div_ceil(RATE) as usize;

pub const FFT_LEN: usize = 4096;
pub const HOP: usize = 750;
/// The brightness of the middle of the noise at "Zero" 0: an eighth of the palette, the first of
/// the colours of WSJT-X's "Default" over black.
pub const NOISE: f32 = 32.0;

/// What the settings ask of the lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// "N Avg".
    pub average: u32,
    pub flatten: bool,
    pub gain: i32,
    pub zero: i32,
    /// The band decoded, Hz: the baseline is fitted to it.
    pub band: (u32, u32),
    /// The spectrum under the waterfall, when it has room ("Spec n %").
    pub graph: bool,
    pub spec: Spec,
    pub spec_gain: i32,
    pub spec_zero: i32,
    pub smooth: u32,
}

impl Look {
    pub fn of(s: &Settings) -> Look {
        let w = &s.waterfall;
        Look {
            average: w.average.max(1),
            flatten: w.flatten,
            gain: w.gain,
            zero: w.zero,
            band: (s.decoding.low_hz, s.decoding.high_hz),
            graph: w.spec_percent > 0,
            spec: w.spec,
            spec_gain: w.spec_gain,
            spec_zero: w.spec_zero,
            smooth: w.smooth,
        }
    }
}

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
            filled: 0,
            since: 0,
            scratch: vec![Complex::default(); FFT_LEN],
            look: Look::of(&Settings::default()),
            sum: vec![0.0; FFT_LEN / 2],
            summed: 0,
            base: None,
            period_db: vec![0.0; FFT_LEN / 2],
            period_power: vec![0.0; FFT_LEN / 2],
            period_lines: 0,
            stamp: None,
            heard: vec![0.0; HEARD_BINS],
            heard_spectra: 0,
        }
    }
}

impl Spectrum {
    pub fn new(look: Look) -> Self {
        Spectrum {
            look,
            ..Spectrum::default()
        }
    }

    /// New settings: a new "N Avg" starts the line afresh, a new band or "Flatten" the baseline.
    pub fn set(&mut self, look: Look) {
        if look.average != self.look.average {
            self.sum.fill(0.0);
            self.summed = 0;
        }
        if look.band != self.look.band || look.flatten != self.look.flatten {
            self.base = None;
        }
        self.look = look;
    }

    /// The mean power of each bin over the period under way, 0–3200 Hz, [`Spectrum::HZ_PER_BIN`]
    /// apart, and how many spectra it is of; the sum starts afresh.
    pub fn take_heard(&mut self) -> (Vec<f32>, u32) {
        let n = self.heard_spectra;
        let mean = self.heard.iter().map(|p| p / n.max(1) as f32).collect();
        self.heard.fill(0.0);
        self.heard_spectra = 0;
        (mean, n)
    }

    /// The width of a bin, Hz.
    pub const HZ_PER_BIN: f32 = RATE as f32 / FFT_LEN as f32;

    /// How many spectra a period of `period_ms` is: [`Spectrum::take_heard`] of a whole one.
    pub fn spectra_in(period_ms: i64) -> u32 {
        (period_ms * i64::from(RATE) / 1000 / HOP as i64) as u32
    }

    /// A period begins: the means of the spectrum start afresh, and its first line carries
    /// `stamp` (WSJT-X's `savg`, its time stamp).
    pub fn new_period(&mut self, stamp: String) {
        self.period_db.fill(0.0);
        self.period_power.fill(0.0);
        self.period_lines = 0;
        self.stamp = Some(stamp);
    }

    pub fn push(&mut self, samples: &[i16], out: &mut Vec<SpectrumRow>) {
        for &s in samples {
            self.ring[self.at] = s;
            self.at = (self.at + 1) % FFT_LEN;
            self.filled = (self.filled + 1).min(FFT_LEN);
            self.since += 1;
            if self.since == HOP {
                self.since = 0;
                if self.filled < FFT_LEN {
                    continue;
                }
                self.add();
                if self.summed >= self.look.average {
                    out.push(self.line());
                }
            }
        }
    }

    fn add(&mut self) {
        for (k, c) in self.scratch.iter_mut().enumerate() {
            let s = f32::from(self.ring[(self.at + k) % FFT_LEN]) / 32768.0;
            *c = Complex::new(s * self.window[k], 0.0);
        }
        self.fft.process(&mut self.scratch);
        for (sum, c) in self.sum.iter_mut().zip(&self.scratch) {
            *sum += c.norm_sqr();
        }
        self.summed += 1;
        for (h, c) in self.heard.iter_mut().zip(&self.scratch) {
            *h += c.norm_sqr();
        }
        self.heard_spectra += 1;
    }

    fn line(&mut self) -> SpectrumRow {
        let n = self.summed as f32;
        let dbs: Vec<f32> = self
            .sum
            .iter()
            .map(|p| 10.0 * (p / n + 1e-20).log10())
            .collect();
        self.sum.fill(0.0);
        self.summed = 0;
        let hz = RATE as f32 / FFT_LEN as f32;
        let (low, high) = self.look.band;
        let lo = ((low as f32 / hz) as usize).min(dbs.len() - 1);
        let hi = ((high as f32 / hz).ceil() as usize).clamp(lo + 1, dbs.len());
        let mut fit = baseline(&dbs, lo..hi, if self.look.flatten { 5 } else { 1 });
        let mut over: Vec<f32> = (lo..hi).map(|i| dbs[i] - fit[i]).collect();
        let half = over.len() / 2;
        let (_, middle, _) = over.select_nth_unstable_by(half, f32::total_cmp);
        let middle = *middle;
        for f in &mut fit {
            *f += middle;
        }
        // Followed slowly, but a jump of more than 10 dB, as when listening starts or the band or
        // the volume changes, at once.
        let mid = (lo + hi) / 2;
        let base = match self.base.as_mut() {
            Some(base) if (fit[mid] - base[mid]).abs() <= 10.0 => {
                for (b, f) in base.iter_mut().zip(&fit) {
                    *b += 0.1 * (f - *b);
                }
                base
            }
            _ => self.base.insert(fit),
        };
        // WSJT-X: 10·√(bins summed · spectra averaged / 15)·10^(0.015·gain) steps a decibel, plus
        // "Zero" (`CPlotter::draw`). Here the bins are not summed, and a decibel at "Gain" 0 is
        // the 255/60 steps the waterfall had before it had a "Gain".
        let look = self.look;
        let steps =
            255.0 / 60.0 * (look.average as f32).sqrt() * 10f32.powf(0.015 * look.gain as f32);
        let zero = NOISE + look.zero as f32;
        let over: Vec<f32> = dbs.iter().zip(base.iter()).map(|(d, b)| d - b).collect();
        for ((db, power), o) in self
            .period_db
            .iter_mut()
            .zip(&mut self.period_power)
            .zip(&over)
        {
            *db += o;
            *power += 10f32.powf(o / 10.0);
        }
        self.period_lines += 1;
        SpectrumRow {
            hz_per_bin: hz,
            bins: over
                .iter()
                .map(|o| (steps * o + zero).round().clamp(0.0, 255.0) as u8)
                .collect(),
            graph: if look.graph {
                self.graph(&over)
            } else {
                Vec::new()
            },
            stamp: self.stamp.take(),
        }
    }

    /// The spectrum under the waterfall as WSJT-X draws it (`CPlotter::draw`): decibels over the
    /// baseline times 10^(0.02·"Spectrum gain") plus "Spectrum zero", 70 dB to its height with the
    /// noise a tenth of the way up; here as heights 0–255. "Linear Avg" is the decibels of the
    /// period's mean power, smoothed "Smooth" times over three bins.
    fn graph(&self, over: &[f32]) -> Vec<u8> {
        let look = self.look;
        let gain = 10f32.powf(0.02 * look.spec_gain as f32);
        let n = self.period_lines.max(1) as f32;
        let values: Vec<f32> = match look.spec {
            Spec::Current => over.to_vec(),
            Spec::Cumulative => self.period_db.iter().map(|s| s / n).collect(),
            Spec::LinearAvg => {
                let mut v: Vec<f32> = self
                    .period_power
                    .iter()
                    .map(|p| 10.0 * (p / n).max(1e-6).log10())
                    .collect();
                for _ in 1..look.smooth {
                    v = (0..v.len())
                        .map(|i| {
                            let a = v[i.saturating_sub(1)];
                            let c = v[(i + 1).min(v.len() - 1)];
                            (a + v[i] + c) / 3.0
                        })
                        .collect();
                }
                v
            }
        };
        values
            .iter()
            .map(|v| {
                let y = gain * v + look.spec_zero as f32;
                ((0.1 + y / 70.0) * 255.0).round().clamp(0.0, 255.0) as u8
            })
            .collect()
    }
}

/// `flat4.f90`: the lower envelope of the noise in `band` (in each of ten parts, the points at or
/// under its tenth percentile, as `pctile.f90` finds it) fitted with a polynomial of `terms`
/// terms. Outside `band` the baseline is its value at the nearer edge, not the polynomial run
/// wild.
fn baseline(dbs: &[f32], band: std::ops::Range<usize>, terms: usize) -> Vec<f32> {
    const PARTS: usize = 10;
    let len = band.len();
    let parts = if len >= PARTS { PARTS } else { 1 };
    let part = len / parts;
    // −1 to 1 across the band: the same fit as WSJT-X's in bins from the middle, better
    // conditioned.
    let mid = (band.start + band.end - 1) as f64 / 2.0;
    let half = (len as f64 / 2.0).max(1.0);
    let x = |i: usize| (i as f64 - mid) / half;
    let mut points = Vec::new();
    for n in 0..parts {
        let a = band.start + n * part;
        let b = if n + 1 == parts { band.end } else { a + part };
        let mut v = dbs[a..b].to_vec();
        let j = ((v.len() as f32 * 0.1).round() as usize).clamp(1, v.len()) - 1;
        let (_, p, _) = v.select_nth_unstable_by(j, f32::total_cmp);
        let p = *p;
        points.extend(
            (a..b)
                .filter(|&i| dbs[i] <= p)
                .map(|i| (x(i), f64::from(dbs[i]))),
        );
    }
    let a = polyfit(&points, terms);
    (0..dbs.len())
        .map(|i| {
            let t = x(i.clamp(band.start, band.end - 1));
            a.iter().rev().fold(0.0, |y, c| y * t + c) as f32
        })
        .collect()
}

/// `polyfit.f90`: the least-squares coefficients of `terms` powers of x, lowest first. Points too
/// few for the terms get fewer terms.
fn polyfit(points: &[(f64, f64)], terms: usize) -> Vec<f64> {
    let terms = terms.clamp(1, points.len().max(1));
    if points.is_empty() {
        return vec![0.0];
    }
    // The normal equations, solved by elimination.
    let mut m = vec![vec![0.0; terms + 1]; terms];
    for &(x, y) in points {
        let mut powers = vec![1.0; 2 * terms - 1];
        for k in 1..powers.len() {
            powers[k] = powers[k - 1] * x;
        }
        for (j, row) in m.iter_mut().enumerate() {
            for k in 0..terms {
                row[k] += powers[j + k];
            }
            row[terms] += y * powers[j];
        }
    }
    for c in 0..terms {
        let pivot = (c..terms)
            .max_by(|&a, &b| m[a][c].abs().total_cmp(&m[b][c].abs()))
            .unwrap_or(c);
        m.swap(c, pivot);
        if m[c][c].abs() < 1e-9 {
            return polyfit(points, terms - 1);
        }
        for r in c + 1..terms {
            let f = m[r][c] / m[c][c];
            for k in c..=terms {
                m[r][k] -= f * m[c][k];
            }
        }
    }
    let mut a = vec![0.0; terms];
    for c in (0..terms).rev() {
        let known: f64 = (c + 1..terms).map(|k| m[c][k] * a[k]).sum();
        a[c] = (m[c][terms] - known) / m[c][c];
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rule 3: a period is decoded at WSJT-X's moment, 14.4 s into FT8's and 6.048 s into FT4's,
    /// and the fast wave ends 150 ms before the next period's transmission starts, 15.35 s and
    /// 7.65 s after the start of the period decoded.
    #[test]
    fn a_period_is_decoded_and_answered_at_wsjtxs_moments() {
        let (ft8, ft4) = (Timing::of(Mode::Ft8), Timing::of(Mode::Ft4));
        assert_eq!((ft8.decode_ms, ft8.reply_deadline_ms()), (14_400, 15_350));
        assert_eq!((ft4.decode_ms, ft4.reply_deadline_ms()), (6_048, 7_650));
    }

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
    fn audio_missing_within_a_period_is_told() {
        let mut a = Assembler::new(Timing::of(Mode::Ft8));
        let mut out = Vec::new();
        let start = 1000.0 * 15_000.0;
        let block = vec![1i16; 120];
        let mut lost = 0;
        // Blocks of 10 ms, each a little late or early, and 0.3 s of them gone 5 s in.
        for i in (0..500).chain(530..900) {
            let jitter = [0.0, 4.0, -3.0, 7.0][i % 4];
            lost += a.push(start + i as f64 * 10.0 + jitter, &block, &mut out);
        }
        // 0.3 s at 12 kHz, as near as the blocks are on time.
        assert!((3500..=3700).contains(&lost), "{lost}");
        // The first block of a period is placed by its time whatever came before: nothing lost.
        assert_eq!(a.push(start + 15_000.0 + 2_000.0, &block, &mut out), 0);
    }

    /// The card of the test, for `seconds`: `rate` frames a second, handed over every 10 ms, a
    /// little late or early, in the packets of a card of 48 kHz: as a rule one, and now and then
    /// two, or none.
    fn card(meter: &mut TrueRate, rate: f64, from: f64, seconds: f64) -> Vec<(f64, f64)> {
        let mut told = Vec::new();
        let (mut ready, mut seed) = (0.0, 1u32);
        for i in 0..(seconds * 100.0) as usize {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let now = from + i as f64 * 0.01 + f64::from(seed >> 16) % 6.0 * 0.001;
            ready += rate / 100.0;
            while ready >= 480.0 {
                ready -= 480.0;
                told.extend(meter.push(now, 480).map(|r| (now - from, r)));
            }
        }
        told
    }

    #[test]
    fn an_honest_card_keeps_its_nominal_rate() {
        // As it says, and a hundred parts in a million over and under.
        for rate in [48_000.0, 48_005.0, 47_995.0] {
            let mut meter = TrueRate::new(48_000);
            assert_eq!(card(&mut meter, rate, 5.0, 600.0), [], "{rate}");
        }
    }

    #[test]
    fn a_card_that_runs_off_is_measured() {
        // An SDR Malamute's USB sound, 48 177 Hz called 48 000, and a card as slow as that is
        // fast.
        for rate in [48_177.0, 47_823.0] {
            let mut meter = TrueRate::new(48_000);
            let told = card(&mut meter, rate, 5.0, 300.0);
            let (at, first) = told[0];
            assert!((21.0..23.0).contains(&at), "{rate}: {at} s");
            assert!((first / rate - 1.0).abs() < 5e-4, "{rate}: {first}");
            let (_, last) = told[told.len() - 1];
            assert!((last / rate - 1.0).abs() < 1e-4, "{rate}: {last}");
            assert!(told.len() <= 4, "{rate}: {told:?}");
        }
    }

    #[test]
    fn a_stall_starts_the_count_again_and_a_wild_rate_is_not_believed() {
        let mut meter = TrueRate::new(48_000);
        // 15 s, a stall of 2 s, 15 s more: neither run is long enough.
        assert_eq!(card(&mut meter, 48_177.0, 0.0, 15.0), []);
        assert_eq!(card(&mut meter, 48_177.0, 17.0, 15.0), []);
        // The count carries on: a rate comes 21 s after the stall.
        let told = card(&mut meter, 48_177.0, 32.0, 10.0);
        assert_eq!(told.len(), 1, "{told:?}");
        // 5 % off is a fault, not a clock.
        let mut meter = TrueRate::new(48_000);
        assert_eq!(card(&mut meter, 50_400.0, 0.0, 120.0), []);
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
        let mut full = tone;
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
        // A line every 750 samples once the ring is full: at 4500 and on.
        assert_eq!(rows.len(), 11);
        let row = rows.last().unwrap();
        assert_eq!(row.bins.len(), FFT_LEN / 2);
        assert_eq!(row.hz_per_bin * 512.0, 1500.0);
        assert_eq!(row.bins[512], 255);
        // The noise sits a little above the floor.
        let mut noise = row.bins[300..400].to_vec();
        noise.sort_unstable();
        assert!((10..100).contains(&noise[50]), "{}", noise[50]);
    }

    /// A tone at 1500 Hz over noise, `n` samples, or the noise alone.
    fn tone(n: usize, amplitude: f32) -> Vec<i16> {
        let mut seed: u32 = 1;
        (0..n)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = ((seed >> 16) % 201) as f32 - 100.0;
                let phase = 2.0 * std::f32::consts::PI * 1500.0 * i as f32 / 12_000.0;
                (amplitude * phase.sin() + noise) as i16
            })
            .collect()
    }

    fn middle(v: &[u8]) -> u8 {
        let mut v = v.to_vec();
        v.sort_unstable();
        v[v.len() / 2]
    }

    #[test]
    fn the_spectrum_under_the_waterfall_is_wsjtxs() {
        // "Spec n %" 0: no spectrum, and no stamp until a period begins.
        let mut s = Spectrum::default();
        let mut rows = Vec::new();
        s.push(&tone(12_000, 3000.0), &mut rows);
        assert!(rows.iter().all(|r| r.graph.is_empty() && r.stamp.is_none()));

        let mut settings = Settings::default();
        settings.waterfall.spec_percent = 30;
        let look = |spec: Spec| Look {
            spec,
            ..Look::of(&settings)
        };
        // "Current": the noise a tenth of the way up, the tone near the top.
        let mut s = Spectrum::new(look(Spec::Current));
        s.new_period("12:00:15    20m".into());
        let mut rows = Vec::new();
        s.push(&tone(12_000, 3000.0), &mut rows);
        assert_eq!(rows[0].stamp.as_deref(), Some("12:00:15    20m"));
        assert!(rows[1..].iter().all(|r| r.stamp.is_none()));
        let row = rows.last().unwrap();
        assert_eq!(row.graph.len(), FFT_LEN / 2);
        assert!(
            (20..=32).contains(&middle(&row.graph[300..400])),
            "{:?}",
            &row.graph[300..400]
        );
        assert!(row.graph[512] > 200, "{}", row.graph[512]);
        // "Spectrum gain" and "Spectrum zero" as WSJT-X's: zero lifts it all.
        let mut lifted = Spectrum::new(Look {
            spec_zero: 35,
            ..look(Spec::Current)
        });
        let mut up = Vec::new();
        lifted.push(&tone(12_000, 3000.0), &mut up);
        let up = up.last().unwrap();
        assert!(middle(&up.graph[300..400]) >= middle(&row.graph[300..400]) + 120);

        // "Cumulative" keeps the period's tone after it stops, until a new period begins.
        for spec in [Spec::Cumulative, Spec::LinearAvg] {
            let mut kept = Spectrum::new(look(spec));
            let mut fresh = Spectrum::new(look(spec));
            for s in [&mut kept, &mut fresh] {
                s.push(&tone(12_000, 3000.0), &mut Vec::new());
                s.push(&tone(FFT_LEN, 0.0), &mut Vec::new());
            }
            fresh.new_period("12:00:30    20m".into());
            let (mut a, mut b) = (Vec::new(), Vec::new());
            kept.push(&tone(3000, 0.0), &mut a);
            fresh.push(&tone(3000, 0.0), &mut b);
            let (a, b) = (a.last().unwrap(), b.last().unwrap());
            assert!(a.graph[512] > 100, "{spec:?}: {}", a.graph[512]);
            assert!(b.graph[512] < 60, "{spec:?}: {}", b.graph[512]);
            assert!(b.stamp.is_none(), "the stamp is on the first line only");
        }
    }

    /// Noise as a sound card gives it, its spectrum falling with frequency when `slope` is over 0:
    /// each sample is the noise plus `slope` times the one before.
    fn noise(n: usize, slope: f32) -> Vec<i16> {
        let mut seed: u32 = 7;
        let mut y = 0.0;
        (0..n)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let x = ((seed >> 16) % 2001) as f32 - 1000.0;
                y = x + slope * y;
                (y / 4.0) as i16
            })
            .collect()
    }

    fn lines(look: Look, samples: &[i16]) -> Vec<SpectrumRow> {
        let mut s = Spectrum::new(look);
        let mut rows = Vec::new();
        s.push(samples, &mut rows);
        rows
    }

    /// The brightness `pct` per cent of the way up around `hz`, over all the lines.
    fn pct(rows: &[SpectrumRow], hz: f32, pct: usize) -> i32 {
        let bin = (hz / rows[0].hz_per_bin) as usize;
        let mut v: Vec<u8> = rows
            .iter()
            .flat_map(|r| r.bins[bin - 30..bin + 30].to_vec())
            .collect();
        v.sort_unstable();
        i32::from(v[v.len() * pct / 100])
    }

    fn median(rows: &[SpectrumRow], hz: f32) -> i32 {
        pct(rows, hz, 50)
    }

    #[test]
    fn n_avg_spectra_make_a_line() {
        let look = Look::of(&Settings::default());
        assert_eq!(look.average, 1);
        assert_eq!(look.band, (200, 3000));
        // 4500 samples fill the ring and make the first line; then a second has 16.
        let samples = noise(4500 + 12_000, 0.0);
        assert_eq!(lines(look, &samples).len(), 17);
        let four = Look { average: 4, ..look };
        assert_eq!(lines(four, &samples).len(), 4);
        // A new "N Avg" starts the line under way afresh.
        let mut s = Spectrum::new(four);
        let mut rows = Vec::new();
        let at = |n: usize| 4500 + HOP * n;
        s.push(&samples[..at(2)], &mut rows);
        assert!(rows.is_empty(), "three spectra of four");
        s.set(Look { average: 2, ..look });
        s.push(&samples[at(2)..at(3)], &mut rows);
        assert!(rows.is_empty());
        s.push(&samples[at(3)..at(4)], &mut rows);
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn flatten_takes_the_slope_out_of_the_noise() {
        // About 13 dB more noise at 500 Hz than at 2500 Hz.
        let samples = noise(48_000, 0.95);
        let look = Look::of(&Settings::default());
        let level = lines(
            Look {
                flatten: false,
                ..look
            },
            &samples,
        );
        let flat = lines(look, &samples);
        let tilt = |rows: &[SpectrumRow]| median(rows, 500.0) - median(rows, 2500.0);
        assert!(
            tilt(&level) > 40,
            "a level leaves the slope: {}",
            tilt(&level)
        );
        assert!(
            tilt(&flat).abs() < 12,
            "a curve takes it out: {}",
            tilt(&flat)
        );
        // Outside the band the baseline is its edge, not the polynomial run off.
        assert!(median(&flat, 4500.0) < median(&flat, 2900.0));
    }

    #[test]
    fn gain_and_zero_turn_decibels_into_brightness() {
        let samples = noise(24_000, 0.0);
        let look = Look::of(&Settings::default());
        let rows = |gain, zero, average| {
            lines(
                Look {
                    average,
                    gain,
                    zero,
                    ..look
                },
                &samples,
            )
        };
        let plain = rows(0, 0, 1);
        // The middle of the noise is at NOISE, and "Zero" moves it.
        assert!((median(&plain, 1500.0) - NOISE as i32).abs() <= 2);
        let up = median(&rows(0, 50, 1), 1500.0);
        assert!((up - median(&plain, 1500.0) - 50).abs() <= 1, "{up}");
        // "Gain" spreads the noise, 10^(0.015·gain) times: 0.18 at −50, 5.6 at 50.
        let spread = |r: &[SpectrumRow]| pct(r, 1500.0, 90) - median(r, 1500.0);
        let s = spread(&plain) as f32;
        assert!(s > 10.0, "{s}");
        let low = spread(&rows(-50, 0, 1)) as f32;
        assert!((low - s * 0.178).abs() <= 1.5, "{low} {s}");
        assert!((median(&rows(50, 0, 1), 1500.0) - NOISE as i32).abs() <= 6);
        // Averaging narrows the noise, and WSJT-X's √(N Avg) gives its spread back, and more: the
        // spectra overlap, so four narrow it less than four apart would.
        let averaged = rows(0, 0, 4);
        assert!((median(&averaged, 1500.0) - NOISE as i32).abs() <= 6);
        let a = spread(&averaged) as f32;
        assert!(a > s && a < s * 2.0, "{a} {s}");
    }

    #[test]
    fn a_polynomial_is_fitted_as_polyfit_fits_it() {
        let points: Vec<(f64, f64)> = (0..20)
            .map(|i| {
                let x = f64::from(i) / 10.0 - 1.0;
                (x, 3.0 - 2.0 * x + 0.5 * x * x * x)
            })
            .collect();
        let a = polyfit(&points, 5);
        for (got, want) in a.iter().zip([3.0, -2.0, 0.0, 0.5, 0.0]) {
            assert!((got - want).abs() < 1e-6, "{a:?}");
        }
        // One point gives a level; none, nothing.
        assert_eq!(polyfit(&[(0.5, 7.0)], 5), vec![7.0]);
        assert_eq!(polyfit(&[], 5), vec![0.0]);
    }
}
