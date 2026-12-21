// SPDX-License-Identifier: GPL-3.0-only
//! The sound card through cpal: which devices there are, the input taken down to 12 kHz and
//! stamped with the time, the output that plays a transmission at its moment. Each stream counts
//! its frames against the clock, and works at the rate the card is found to run at
//! ([`TrueRate`]).
//!
//! A cpal stream is not `Send` on every system, so each lives on a thread of its own, which
//! builds it and keeps it until told to stop.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Instant;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use mfsk_core::engine::dsp::resample::LinearResamplerI16To12k;

use crate::api::{AudioLevel, Device, Devices};
use crate::rx::{Meter, TrueRate};
use crate::settings::Channel;
use crate::time::now_ms;

pub(crate) fn devices() -> Devices {
    let host = cpal::default_host();
    let id = |d: &cpal::Device| d.id().ok().map(|i| i.to_string());
    let default_in = host.default_input_device().as_ref().and_then(id);
    let default_out = host.default_output_device().as_ref().and_then(id);
    let mut out = Devices::default();
    let Ok(list) = host.devices() else { return out };
    for d in list {
        let (Some(id), Ok(desc)) = (id(&d), d.description()) else {
            continue;
        };
        let device = |default: &Option<String>| Device {
            id: id.clone(),
            name: desc.name().to_string(),
            default: default.as_deref() == Some(id.as_str()),
        };
        if desc.supports_input() {
            out.inputs.push(device(&default_in));
        }
        if desc.supports_output() {
            out.outputs.push(device(&default_out));
        }
    }
    out
}

fn find(host: &cpal::Host, id: Option<&str>, input: bool) -> Result<cpal::Device, String> {
    match id {
        Some(id) => {
            let parsed: cpal::DeviceId = id.parse().map_err(|e| format!("{id}: {e:?}"))?;
            host.device_by_id(&parsed)
                .ok_or_else(|| format!("no sound device {id}"))
        }
        None if input => host
            .default_input_device()
            .ok_or_else(|| "no sound input".to_string()),
        None => host
            .default_output_device()
            .ok_or_else(|| "no sound output".to_string()),
    }
}

/// What the operator is told of a stream's trouble after its start, as cpal says it. Not its
/// "xrun". For the input on Windows that is WASAPI's mark of a break in the data, which an input
/// whose clock runs faster than the computer's gets every few seconds with nothing lost (an SDR
/// Malamute: over 300 a minute); audio that is lost is missed where the periods are put together
/// ([`crate::rx::Assembler`]), and told from there. For an alert it is a gap in a sound that
/// plays on: cpal goes on with the stream after it.
fn trouble(e: &cpal::Error) -> Option<String> {
    match e.kind() {
        cpal::ErrorKind::Xrun => None,
        _ => Some(e.to_string()),
    }
}

/// A stream kept on its own thread until dropped.
struct Kept {
    stop: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Kept {
    fn drop(&mut self) {
        self.stop = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn keep<R: Send + 'static>(
    name: &str,
    build: impl FnOnce() -> Result<(cpal::Stream, R), String> + Send + 'static,
) -> Result<(Kept, R), String> {
    let (ready_tx, ready_rx) = mpsc::channel();
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let thread = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || match build() {
            Ok((stream, r)) => {
                let _ = ready_tx.send(Ok(r));
                // Until the sender goes.
                let _ = stop_rx.recv();
                drop(stream);
            }
            Err(e) => {
                let _ = ready_tx.send(Err(e));
            }
        })
        .map_err(|e| e.to_string())?;
    let r = ready_rx
        .recv()
        .map_err(|_| "the audio thread ended".to_string())??;
    Ok((
        Kept {
            stop: Some(stop_tx),
            thread: Some(thread),
        },
        r,
    ))
}

/// The input, running until dropped.
pub(crate) struct Capture {
    _kept: Kept,
}

struct Input<A, L, R> {
    channels: usize,
    channel: Channel,
    meter: Meter,
    resampler: LinearResamplerI16To12k,
    clock: Instant,
    rate: TrueRate,
    mono: Vec<f32>,
    pcm: Vec<i16>,
    out: Vec<i16>,
    on_audio: A,
    on_level: L,
    on_rate: R,
}

impl<A: FnMut(f64, Vec<i16>), L: FnMut(AudioLevel), R: FnMut(f64)> Input<A, L, R> {
    fn push<T: Sample>(&mut self, data: &[T])
    where
        f32: FromSample<T>,
    {
        // The callback comes when its last sample is in.
        let end_ms = now_ms();
        let frames = data.len() / self.channels;
        if let Some(rate) = self.rate.push(self.clock.elapsed().as_secs_f64(), frames) {
            // From the rate the card runs at, so that a second heard is 12 000 samples.
            self.resampler = LinearResamplerI16To12k::new(rate.round() as u32);
            (self.on_rate)(rate);
        }
        self.mono.clear();
        for frame in data.chunks(self.channels) {
            let x = match self.channel {
                Channel::Left => f32::from_sample(frame[0]),
                Channel::Right => f32::from_sample(frame[frame.len().min(2) - 1]),
                Channel::Mono => {
                    frame.iter().map(|&s| f32::from_sample(s)).sum::<f32>() / frame.len() as f32
                }
            };
            self.mono.push(x);
        }
        self.meter.push(&self.mono, &mut self.on_level);
        // Saturate, never wrap: a clipped input stays a clipped input.
        self.pcm.clear();
        self.pcm.extend(
            self.mono
                .iter()
                .map(|x| (x * 32768.0).round().clamp(-32768.0, 32767.0) as i16),
        );
        let mut produced = 0;
        let mut consumed = 0;
        self.out
            .resize(self.resampler.max_output_for(self.pcm.len()) + 16, 0);
        while consumed < self.pcm.len() {
            let (c, p) = self
                .resampler
                .process(&self.pcm[consumed..], &mut self.out[produced..]);
            consumed += c;
            produced += p;
            if c == 0 && p == 0 {
                break;
            }
        }
        if produced > 0 {
            let t0 = end_ms - produced as f64 * 1000.0 / f64::from(crate::rx::RATE);
            (self.on_audio)(t0, self.out[..produced].to_vec());
        }
    }
}

impl Capture {
    /// Listen to `id` (`None`: the system's default input). `on_audio` gets 12 kHz audio and the
    /// time of its first sample, milliseconds since 1970; `on_level` the level four times a
    /// second; `on_rate` the rate the card says it runs at and the one it is found to, when that
    /// is another; `on_error` what goes wrong after the start.
    pub(crate) fn start(
        id: Option<String>,
        channel: Channel,
        on_audio: impl FnMut(f64, Vec<i16>) + Send + 'static,
        on_level: impl FnMut(AudioLevel) + Send + 'static,
        on_rate: impl FnMut(u32, f64) + Send + 'static,
        on_error: impl FnMut(String) + Send + 'static,
    ) -> Result<Capture, String> {
        let (kept, ()) = keep("audio-in", move || {
            let host = cpal::default_host();
            let device = find(&host, id.as_deref(), true)?;
            let config = device.default_input_config().map_err(|e| e.to_string())?;
            let rate = config.sample_rate();
            let mut on_rate = on_rate;
            let mut input = Input {
                channels: config.channels().max(1) as usize,
                channel,
                meter: Meter::new(rate),
                resampler: LinearResamplerI16To12k::new(rate),
                clock: Instant::now(),
                rate: TrueRate::new(rate),
                mono: Vec::new(),
                pcm: Vec::new(),
                out: Vec::new(),
                on_audio,
                on_level,
                on_rate: move |found| on_rate(rate, found),
            };
            let mut on_error = on_error;
            let err = move |e: cpal::Error| {
                if let Some(e) = trouble(&e) {
                    on_error(e);
                }
            };
            let c = config.config();
            let stream = match config.sample_format() {
                SampleFormat::F32 => {
                    device.build_input_stream(c, move |d: &[f32], _: &_| input.push(d), err, None)
                }
                SampleFormat::I16 => {
                    device.build_input_stream(c, move |d: &[i16], _: &_| input.push(d), err, None)
                }
                SampleFormat::I32 => {
                    device.build_input_stream(c, move |d: &[i32], _: &_| input.push(d), err, None)
                }
                SampleFormat::U16 => {
                    device.build_input_stream(c, move |d: &[u16], _: &_| input.push(d), err, None)
                }
                f => return Err(format!("sample format {f:?} is not supported")),
            }
            .map_err(|e| e.to_string())?;
            stream.play().map_err(|e| e.to_string())?;
            Ok((stream, ()))
        })?;
        Ok(Capture { _kept: kept })
    }
}

struct Signal {
    id: u64,
    samples: Vec<f32>,
    /// When its first sample is to be heard, milliseconds since 1970.
    start_ms: f64,
    /// The next sample, once it has started.
    pos: Option<usize>,
    /// Over and over until silenced: Tune's tone.
    repeat: bool,
}

/// What is playing: nothing, or a transmission or Tune's tone, waiting for its moment or under
/// way.
#[derive(Default)]
struct Play {
    signal: Option<Signal>,
}

/// What plays, under its lock.
#[expect(
    clippy::expect_used,
    reason = "the lock is poisoned only by a thread that panicked holding it, and what plays does not go on past that"
)]
fn held(play: &Mutex<Play>) -> MutexGuard<'_, Play> {
    play.lock().expect("no thread panics holding what plays")
}

/// Fill one buffer of mono samples: silence, and the signal where it falls. A signal whose moment
/// has passed starts with the samples it is late by left out, as WSJT-X's `Modulator` does, so
/// what goes out keeps its place in time. The signal's id comes back when it has ended.
fn fill(play: &mut Play, out: &mut [f32], now_ms: f64, rate: f64) -> Option<u64> {
    out.fill(0.0);
    let sig = play.signal.as_mut()?;
    let frames = out.len();
    let (mut f, mut i) = if let Some(p) = sig.pos {
        (0, p)
    } else {
        let offset = ((now_ms - sig.start_ms) * rate / 1000.0).round() as i64;
        if offset + frames as i64 <= 0 {
            return None;
        }
        if offset < 0 {
            ((-offset) as usize, 0)
        } else {
            (0, offset as usize)
        }
    };
    while f < frames && i < sig.samples.len() {
        out[f] = sig.samples[i];
        f += 1;
        i += 1;
        if sig.repeat && i == sig.samples.len() {
            i = 0;
        }
    }
    sig.pos = Some(i);
    if i >= sig.samples.len() {
        let id = sig.id;
        play.signal = None;
        return Some(id);
    }
    None
}

/// The output, running until dropped, silent but for a transmission.
pub(crate) struct Output {
    _kept: Kept,
    play: Arc<Mutex<Play>>,
    /// The rate the card is found to run at, a whole number of hertz: its nominal rate until
    /// the count against the clock says otherwise.
    rate: Arc<AtomicU32>,
}

impl Output {
    /// Open `id` (`None`: the system's default output). `on_done` hears the id of each signal as
    /// it ends; `on_rate` the rate the card says it runs at and the one it is found to, when
    /// that is another.
    pub(crate) fn start(
        id: Option<String>,
        on_done: impl FnMut(u64) + Send + 'static,
        on_rate: impl FnMut(u32, f64) + Send + 'static,
        on_error: impl FnMut(String) + Send + 'static,
    ) -> Result<Output, String> {
        let play = Arc::new(Mutex::new(Play::default()));
        let p = play.clone();
        let (kept, rate) = keep("audio-out", move || {
            let host = cpal::default_host();
            let device = find(&host, id.as_deref(), false)?;
            let config = device.default_output_config().map_err(|e| e.to_string())?;
            let rate = config.sample_rate();
            let channels = config.channels().max(1) as usize;
            let mut on_error = on_error;
            let err = move |e: cpal::Error| on_error(e.to_string());
            let c = config.config();
            let found = Arc::new(AtomicU32::new(rate));
            let f = found.clone();
            fn callback<T: SizedSample + FromSample<f32>>(
                play: Arc<Mutex<Play>>,
                channels: usize,
                rate: u32,
                found: Arc<AtomicU32>,
                mut on_done: impl FnMut(u64) + Send + 'static,
                mut on_rate: impl FnMut(u32, f64) + Send + 'static,
            ) -> impl FnMut(&mut [T], &cpal::OutputCallbackInfo) + Send + 'static {
                let mut mono = Vec::new();
                let clock = Instant::now();
                let mut meter = TrueRate::new(rate);
                move |data: &mut [T], _| {
                    mono.resize(data.len() / channels, 0.0);
                    if let Some(r) = meter.push(clock.elapsed().as_secs_f64(), mono.len()) {
                        found.store(r.round() as u32, Ordering::Relaxed);
                        on_rate(rate, r);
                    }
                    let rate = f64::from(found.load(Ordering::Relaxed));
                    let done = fill(&mut held(&play), &mut mono, now_ms(), rate);
                    for (frame, &x) in data.chunks_mut(channels).zip(&mono) {
                        frame.fill(T::from_sample(x));
                    }
                    if let Some(id) = done {
                        on_done(id);
                    }
                }
            }
            let stream = match config.sample_format() {
                SampleFormat::F32 => device.build_output_stream(
                    c,
                    callback::<f32>(p, channels, rate, f, on_done, on_rate),
                    err,
                    None,
                ),
                SampleFormat::I16 => device.build_output_stream(
                    c,
                    callback::<i16>(p, channels, rate, f, on_done, on_rate),
                    err,
                    None,
                ),
                SampleFormat::I32 => device.build_output_stream(
                    c,
                    callback::<i32>(p, channels, rate, f, on_done, on_rate),
                    err,
                    None,
                ),
                SampleFormat::U16 => device.build_output_stream(
                    c,
                    callback::<u16>(p, channels, rate, f, on_done, on_rate),
                    err,
                    None,
                ),
                f => return Err(format!("sample format {f:?} is not supported")),
            }
            .map_err(|e| e.to_string())?;
            stream.play().map_err(|e| e.to_string())?;
            Ok((stream, found))
        })?;
        Ok(Output {
            _kept: kept,
            play,
            rate,
        })
    }

    /// The samples the card takes in a second: what a signal for it is to be made at.
    pub(crate) fn rate(&self) -> u32 {
        self.rate.load(Ordering::Relaxed)
    }

    /// Play `samples` (at [`Output::rate`]) from `start_ms`, in place of anything playing.
    pub(crate) fn play(&self, id: u64, samples: Vec<f32>, start_ms: f64) {
        held(&self.play).signal = Some(Signal {
            id,
            samples,
            start_ms,
            pos: None,
            repeat: false,
        });
    }

    /// Play `samples` over and over from `start_ms`, in place of anything playing, until
    /// silenced or replaced: Tune's tone. They should hold whole cycles of it. It never ends by
    /// itself, so no id comes back for it.
    pub(crate) fn repeat(&self, samples: Vec<f32>, start_ms: f64) {
        held(&self.play).signal = Some(Signal {
            id: u64::MAX,
            samples,
            start_ms,
            pos: None,
            repeat: true,
        });
    }

    /// Silence, at once.
    pub(crate) fn silence(&self) {
        held(&self.play).signal = None;
    }
}

/// Play `tones` (hertz and milliseconds, 0 Hz a pause) on the system's default output, on a
/// thread of its own that ends with them: the audio alerts. Never on the output that feeds the
/// transceiver, `tx` (`None`: the default one), where the alert would go on the air by VOX: then
/// it says why not, as it does when there is no output. What goes wrong once the thread plays
/// is told to `failed`.
pub(crate) fn alert(
    tones: Vec<(u32, u32)>,
    tx: Option<&str>,
    failed: impl Fn(String) + Send + Sync + 'static,
) -> Result<(), String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "no sound output".to_string())?;
    let id = device.id().ok().map(|i| i.to_string());
    if tx.is_none() || id.as_deref() == tx {
        return Err("the system's default output is the transceiver's".into());
    }
    let failed = Arc::new(failed);
    std::thread::Builder::new()
        .name("alert".into())
        .spawn(move || {
            if let Err(e) = play_alert(&tones, &failed) {
                failed(e);
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn play_alert(
    tones: &[(u32, u32)],
    failed: &Arc<impl Fn(String) + Send + Sync + 'static>,
) -> Result<(), String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "no sound output".to_string())?;
    let config = device.default_output_config().map_err(|e| e.to_string())?;
    let rate = config.sample_rate();
    let channels = config.channels().max(1) as usize;
    let samples = Arc::new(synthesize(tones, rate));
    let ms: u32 = tones.iter().map(|(_, ms)| ms).sum();
    fn callback<T: SizedSample + FromSample<f32>>(
        samples: Arc<Vec<f32>>,
        channels: usize,
    ) -> impl FnMut(&mut [T], &cpal::OutputCallbackInfo) + Send + 'static {
        let mut at = 0;
        move |data: &mut [T], _| {
            for frame in data.chunks_mut(channels) {
                let x = samples.get(at).copied().unwrap_or(0.0);
                at += 1;
                frame.fill(T::from_sample(x));
            }
        }
    }
    let c = config.config();
    let failed = failed.clone();
    let err = move |e: cpal::Error| {
        if let Some(why) = trouble(&e) {
            failed(why);
        }
    };
    let stream = match config.sample_format() {
        SampleFormat::F32 => {
            device.build_output_stream(c, callback::<f32>(samples, channels), err, None)
        }
        SampleFormat::I16 => {
            device.build_output_stream(c, callback::<i16>(samples, channels), err, None)
        }
        SampleFormat::I32 => {
            device.build_output_stream(c, callback::<i32>(samples, channels), err, None)
        }
        SampleFormat::U16 => {
            device.build_output_stream(c, callback::<u16>(samples, channels), err, None)
        }
        f => return Err(format!("sample format {f:?} is not supported")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    // What is still in the card's buffer plays out before the stream goes.
    std::thread::sleep(std::time::Duration::from_millis(u64::from(ms) + 300));
    Ok(())
}

/// The samples of `tones` at `rate`: sines at a quarter of full scale, each faded in and out over
/// 5 ms so that none clicks.
fn synthesize(tones: &[(u32, u32)], rate: u32) -> Vec<f32> {
    let mut out = Vec::new();
    for &(hz, ms) in tones {
        let n = (u64::from(rate) * u64::from(ms) / 1000) as usize;
        let fade = (rate as usize / 200).min(n / 2).max(1);
        for i in 0..n {
            if hz == 0 {
                out.push(0.0);
                continue;
            }
            let edge = i.min(n - 1 - i);
            let gain = if edge < fade {
                0.5 - 0.5 * (std::f32::consts::PI * edge as f32 / fade as f32).cos()
            } else {
                1.0
            };
            let phase = std::f32::consts::TAU * hz as f32 * i as f32 / rate as f32;
            out.push(0.25 * gain * phase.sin());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An alert's tones: their lengths, the pause silent, no click at the edges.
    #[test]
    fn an_alert_is_made_of_its_tones() {
        let s = synthesize(&[(1000, 10), (0, 5), (500, 20)], 8000);
        assert_eq!(s.len(), 80 + 40 + 160);
        assert!(s[80..120].iter().all(|&x| x == 0.0));
        assert!(s[0].abs() < 1e-6 && s[79].abs() < 0.02);
        assert!(s.iter().all(|x| x.abs() <= 0.25));
        assert!(s[..80].iter().any(|x| x.abs() > 0.2));
    }

    /// A stream's trouble is told as cpal says it, but for the break WASAPI marks in the data
    /// of a card that runs fast, which for an alert is an underrun in a sound that plays on.
    #[test]
    fn a_break_marked_in_the_input_is_not_lost_audio() {
        let xrun = cpal::Error::from(cpal::ErrorKind::Xrun);
        assert_eq!(trouble(&xrun), None);
        let gone = cpal::Error::from(cpal::ErrorKind::DeviceNotAvailable);
        assert_eq!(trouble(&gone), Some(gone.to_string()));
    }

    #[test]
    fn a_signal_starts_at_its_moment_and_a_late_one_leaves_out_what_is_past() {
        let samples: Vec<f32> = (1..=100).map(|i| i as f32).collect();
        // Due 2 ms after this buffer of 10 frames at 1 kHz starts: 2 frames of silence first.
        let mut play = Play {
            signal: Some(Signal {
                id: 7,
                samples: samples.clone(),
                start_ms: 1002.0,
                pos: None,
                repeat: false,
            }),
        };
        let mut out = vec![9.0; 10];
        assert_eq!(fill(&mut play, &mut out, 1000.0, 1000.0), None);
        assert_eq!(&out[..4], &[0.0, 0.0, 1.0, 2.0]);
        // Then on without a gap, whatever the clock says.
        fill(&mut play, &mut out, 5000.0, 1000.0);
        assert_eq!(out[0], 9.0);
        // 95 frames late: the last 5 go out, and the signal is over.
        let mut late = Play {
            signal: Some(Signal {
                id: 8,
                samples,
                start_ms: 0.0,
                pos: None,
                repeat: false,
            }),
        };
        assert_eq!(fill(&mut late, &mut out, 95.0, 1000.0), Some(8));
        assert_eq!(&out[..6], &[96.0, 97.0, 98.0, 99.0, 100.0, 0.0]);
        assert!(late.signal.is_none());
    }

    #[test]
    fn a_tone_goes_round_until_silenced() {
        let mut play = Play {
            signal: Some(Signal {
                id: u64::MAX,
                samples: vec![1.0, 2.0, 3.0],
                start_ms: 1001.0,
                pos: None,
                repeat: true,
            }),
        };
        let mut out = vec![9.0; 8];
        assert_eq!(fill(&mut play, &mut out, 1000.0, 1000.0), None);
        assert_eq!(out, [0.0, 1.0, 2.0, 3.0, 1.0, 2.0, 3.0, 1.0]);
        assert_eq!(fill(&mut play, &mut out, 1008.0, 1000.0), None);
        assert_eq!(out, [2.0, 3.0, 1.0, 2.0, 3.0, 1.0, 2.0, 3.0]);
        assert!(play.signal.is_some());
    }
}
