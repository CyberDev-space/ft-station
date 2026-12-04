// SPDX-License-Identifier: GPL-3.0-only
//! The decoding layer over `mfsk-core`, without I/O.
//!
//! A period is decoded in two phases, the split `jtdx_contest` makes between its receive phase
//! and `ft8_background` (`reference/jtdx_contest/lib/decoder.f90`, units 5, 6 and 3 of
//! `ft8_unit`):
//!
//! - the **fast phase** ([`Session::decode_fast`]) is what fits before the reply deadline, about
//!   a second after the period ends. Its decodes are the ones a QSO is answered from;
//! - the **background phase** ([`Session::decode_background`]) keeps working on the same audio
//!   for as long as the caller lets it and as far as the [`Preset`] goes: a full-depth decode
//!   if the fast phase was not one, a pass over what is left once every message found so far
//!   has been subtracted, a search for the stations heard in the last periods and not in this
//!   one, and the ensemble, which decodes the period again seen a little differently.
//!
//! Nothing here reads a clock or starts a thread. Both phases take a predicate that says whether
//! to go on, so the caller decides what a deadline is and when the next period is due; a phase
//! that is told to stop returns what it has found.
//!
//! One session is one decoder, kept between periods: it holds the callsign hash table and what
//! was heard in the last periods, so the caller numbers the periods it hands over. What was
//! heard is used twice. In FT8 a station heard one cycle earlier, 30 s ago, is looked for again
//! at its frequency among the messages it could be sending now (WSJT-X's a7 list decoder, which
//! `mfsk-core` has), by the decode at full depth. In both modes a station heard up to three
//! cycles earlier and not in this period is looked for in the background at its place, with
//! the callsign it called, or its own, given to the decoder as known (the library's a-priori
//! hint).
//!
//! The numbers in the comments were measured on recordings off the air.

use std::collections::VecDeque;

use mfsk_core::decoder::{
    ApMode, Decodable, DecodeParams, Decoder, Depth, FrameState, Ft4Strategy, Ft8Candidate,
    Ft8Strategy, MessageFilter, Row, SlotInput, SlotResult, Tuning,
};
use mfsk_core::engine::frame::{DecodeMethod, DecodeResult};
pub use mfsk_core::ft4::Ft4;
pub use mfsk_core::ft8::Ft8;
pub use mfsk_core::msg::wsjt77::Wsjt77Fields;
use mfsk_core::msg::wsjt77::{is_valid_callsign, pack28, unpack77_fields};
use mfsk_core::msg::{ApHint, ApPassMask, CallsignHashTable};

/// Audio sample rate every session expects, Hz.
pub const SAMPLE_RATE: u32 = 12_000;

/// The audio band searched when none is given, Hz: what `jt9 -L 200 -H 3000` searches.
pub const DEFAULT_BAND: (f32, f32) = (200.0, 3000.0);

/// The sync threshold of FT8's residual pass, against 1.3 for the full-depth decode. On 63
/// recordings the pass adds 15 messages at 1.15, 16 at 1.0 and 21 at 0.8; on 189 periods that
/// hold no signal it adds no false decode at 1.15, one at 1.0 and two at 0.8.
const FT8_RESIDUAL_SYNC_MIN: f32 = 1.15;

/// How many of the 174 bits of a message taken from the list of what a station could send may
/// disagree with the signal. Such a message is the best of some two hundred, however badly it
/// fits, so where the station no longer sends the decoder still picks one now and then: 153
/// times in 3177 periods of seven series that hold no signal but follow one with signals
/// (`decode-bench --series --false`). Those disagree in 56 bits or more, a random message in 87;
/// of 835 such decodes on 362 periods of 20 m, 790 disagree in no more than 55, and none that a
/// decoder without memory confirms disagrees in more than 52.
const FT8_LIST_MAX_ERRORS: u32 = 55;

/// For how many periods a station is looked for after it was heard: three of its turns to send.
const MEMORY_PERIODS: i64 = 6;

/// How far on each side of a station's frequency FT4 is decoded when the station is looked
/// for, Hz. The decoder has no way to be told where a signal is, and its noise baseline is one
/// curve over the band it searches: on 400 periods the search adds 33 messages at 150 Hz, 93 at
/// 250, 105 at 300, 88 at 350 and 76 at 500.
const FT4_SEARCH_HZ: f32 = 300.0;

/// Whether `call` is a callsign whose number is four digits, as a rule a year: `R1941MB`.
///
/// The shape is the one `mfsk-core` asks of a callsign sent in full (`is_c58_special_call` in its
/// `msg/wsjt77.rs`): a prefix of one to three characters that holds a letter, the number, a
/// suffix of letters. The library takes a number of three digits at most.
fn has_four_digit_number(call: &str) -> bool {
    let b = call.as_bytes();
    let Some(last) = b.iter().rposition(u8::is_ascii_digit) else {
        return false;
    };
    let first = b[..last]
        .iter()
        .rposition(|c| !c.is_ascii_digit())
        .map_or(0, |i| i + 1);
    let (prefix, suffix) = (&b[..first], &b[last + 1..]);
    last + 1 - first == 4
        && (1..=3).contains(&prefix.len())
        && prefix.iter().all(u8::is_ascii_alphanumeric)
        && prefix.iter().any(u8::is_ascii_alphabetic)
        && !suffix.is_empty()
        && suffix.iter().all(u8::is_ascii_uppercase)
}

/// Whether `call` is a callsign with a designator on both sides: `EA3/F1UGD/P`, a French station
/// working portable from Spain.
///
/// The library takes one stroke, with a designator of one to three characters before the
/// callsign or after it (`is_valid_callsign` in its `msg/wsjt77.rs`). This is the same with a
/// designator on each side of what the library takes for a callsign without a stroke.
fn has_two_designators(call: &str) -> bool {
    let designator =
        |s: &str| (1..=3).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric());
    let mut parts = call.split('/');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(before), Some(base), Some(after), None) => {
            designator(before) && is_valid_callsign(base) && designator(after)
        }
        _ => false,
    }
}

/// What a session accepts beyond the library's own verdict on a message: one that names in full
/// a callsign with a four-digit number, or one with a designator on both sides.
///
/// The library refuses such a message as implausible, where `jt9` prints it, and a signal that
/// is not accepted is not subtracted, so the stations under it are lost with it. On the
/// operator's recordings (`docs/bench/own-recordings.md`) the first shape is `R1941MB`, which
/// `jt9` decodes at up to +13 dB: accepting it brings 171 messages on 362 periods of 20 m and 77
/// on 151 of 80 m. The second is `EA3/F1UGD/P`: 61 messages on 268 periods of 15 m. Neither adds
/// a false decode to the periods that hold no signal, 9777 of them for the second.
fn also_accept(message: &Wsjt77Fields) -> bool {
    matches!(message, Wsjt77Fields::Nonstandard { .. })
        && message
            .callsigns()
            .any(|call| has_four_digit_number(call) || has_two_designators(call))
}

/// Whether a phase may go on. It is asked before every candidate and every subtraction,
/// thousands of times a period; `false` stops the phase there, within milliseconds, with what it
/// has found so far.
pub type KeepGoing<'a> = &'a (dyn Fn() -> bool + Sync);

/// The [`KeepGoing`] that never stops a phase: `&unlimited`.
pub fn unlimited() -> bool {
    true
}

/// Which phase found a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wave {
    /// The fast phase: before the reply deadline.
    Fast,
    /// The background phase: after it.
    Background,
}

/// One decoded message.
#[derive(Clone, Debug, PartialEq)]
pub struct Decode {
    /// Frequency of the lowest tone in the audio passband, Hz.
    pub freq_hz: f32,
    /// Start of the signal against the period's nominal start, seconds (positive is late).
    pub dt_sec: f32,
    /// SNR in WSJT-X's 2500 Hz reference bandwidth, dB.
    pub snr_db: f32,
    /// The message as text.
    pub text: String,
    /// The message as its fields, a hashed callsign resolved as far as this session has heard it
    /// in full: what the QSO logic reads, where the text is what is shown.
    pub fields: Option<Wsjt77Fields>,
    /// The phase that found it.
    pub wave: Wave,
    /// What was assumed about the message to arrive at it, as the number WSJT-X prints after the
    /// text (`a1`, `a7`); `None` for a message decoded with nothing assumed. 1: the message is a
    /// `CQ`. 7: it is one of those a station heard one cycle earlier could send next, picked by
    /// its fit to the signal and not decoded, so it is wrong more often than the rest. 9, a
    /// number WSJT-X does not have: it is from a station heard in one of the last three cycles,
    /// looked for where it was heard with the callsign it called, or its own, taken as known.
    /// What that search finds with nothing taken as known has no number.
    pub apriori: Option<u8>,
}

/// How much the fast phase does. What it leaves out the background phase does afterwards, so the
/// choice moves messages between the two waves and hardly changes how many there are in the end.
///
/// The times are the mean and the longest for one FT8 period on one performance core of an
/// i7-12650H; the shares are of the messages `jt9 -d 3` finds in the same 63 recordings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FastDepth {
    /// WSJT-X's "Fast" with OSD added (FT4: without): 0.11 s, 0.14 s at most; 88 % of the
    /// messages.
    Quick,
    /// WSJT-X's "Normal": 0.33 s, 0.47 s at most; 96 %.
    Normal,
    /// WSJT-X's "Deep", the whole of `jt9 -d 3`: 0.56 s, 0.72 s at most; all but 6 of 1504.
    #[default]
    Deep,
}

/// How much a session does for a period beyond decoding it once at full depth.
///
/// The times are processor seconds for one period of FT8 and of FT4 on one performance core of
/// an i7-12650H, on 60 and 400 periods of 20 m; the gains are on the operator's recordings, 362
/// periods of FT8 and 2175 of FT4 on 20 m.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preset {
    /// Whether what is left of the audio, with every message found subtracted, is decoded.
    residual: bool,
    /// Whether the stations heard in the last periods are looked for.
    heard: bool,
    /// Whether the ensemble is decoded.
    ensemble: bool,
}

impl Preset {
    /// The decode at full depth and nothing after it: 0.76 s for FT8, 0.07 s for FT4.
    pub const ECONOMY: Preset = Preset {
        residual: false,
        heard: false,
        ensemble: false,
    };
    /// The residual and the stations heard before: 1.51 s and 0.11 s, and 4.8 % more messages
    /// of FT8 than [`ECONOMY`](Self::ECONOMY), 3.4 % more of FT4, with no more false decodes.
    pub const RECOMMENDED: Preset = Preset {
        residual: true,
        heard: true,
        ensemble: false,
    };
    /// The ensemble as well: 4.28 s and 0.25 s, and 0.7 % more messages of FT8 than
    /// [`RECOMMENDED`](Self::RECOMMENDED), 1.9 % more of FT4. On two of the seven series of FT8
    /// it decoded one false message more.
    pub const MAXIMUM: Preset = Preset {
        residual: true,
        heard: true,
        ensemble: true,
    };
}

impl Default for Preset {
    fn default() -> Self {
        Preset::RECOMMENDED
    }
}

mod unit {
    use super::FastDepth;

    /// One pass over a period's audio.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Unit {
        /// The fast phase.
        Fast(FastDepth),
        /// The full-depth decode of the audio as recorded.
        Deep,
        /// The decode of what is left when every message found so far is subtracted.
        Residual,
        /// The search for the stations heard in the last periods, each at its place.
        Heard,
        /// The decode of a member of the ensemble.
        Ensemble(usize),
    }

    /// What a member of the ensemble decodes that the passes before it did not: the period's
    /// audio seen a little differently.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum View {
        /// Later by so many samples.
        Delay(usize),
        /// Higher by so many hertz.
        Shift(f32),
        /// Only a part of the band, from this share of its width to that one.
        Part(f32, f32),
    }

    /// A member of the ensemble: one more decode of the period.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Member {
        /// Of the residual, and not of the audio as recorded.
        pub residual: bool,
        pub view: View,
    }

    /// A station as it was heard: when, where, and the callsigns of its message.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Heard {
        pub period: i64,
        pub freq_hz: f32,
        pub dt_sec: f32,
        /// Whom it was sending to, `CQ` included; empty when that cannot be given to the
        /// decoder as known.
        pub call1: String,
        /// The station itself.
        pub call2: String,
    }

    pub trait Sealed {}
}
use unit::{Heard, Member, Unit, View};

impl View {
    /// By how many bins of a transform over `len` samples a shift of `hz` moves the spectrum.
    fn bins(hz: f32, len: usize) -> i64 {
        (hz as f64 * len as f64 / SAMPLE_RATE as f64).round() as i64
    }

    /// `audio` as this view has it.
    fn of(self, audio: &[i16]) -> Vec<i16> {
        match self {
            View::Delay(samples) => {
                let mut out = vec![0i16; audio.len()];
                if samples < audio.len() {
                    out[samples..].copy_from_slice(&audio[..audio.len() - samples]);
                }
                out
            }
            // The spectrum moved by whole bins: 1/15 Hz for FT8, 1/6 Hz for FT4.
            View::Shift(hz) => {
                use rustfft::num_complex::Complex;
                let n = audio.len();
                let bins = Self::bins(hz, n);
                let mut planner = rustfft::FftPlanner::<f32>::new();
                let mut x: Vec<Complex<f32>> =
                    audio.iter().map(|&v| Complex::new(v as f32, 0.0)).collect();
                planner.plan_fft_forward(n).process(&mut x);
                let mut y = vec![Complex::new(0f32, 0.0); n];
                for k in 1..n / 2 {
                    let from = k as i64 - bins;
                    if from >= 1 && (from as usize) < n / 2 {
                        y[k] = x[from as usize];
                        y[n - k] = y[k].conj();
                    }
                }
                planner.plan_fft_inverse(n).process(&mut y);
                y.iter()
                    .map(|c| (c.re / n as f32).round().clamp(-32768.0, 32767.0) as i16)
                    .collect()
            }
            View::Part(..) => audio.to_vec(),
        }
    }

    /// Put a decode of [`of`](Self::of) the audio where its signal is in the audio itself,
    /// `len` samples long.
    fn restore(self, row: &mut Row<DecodeResult>, len: usize) {
        match self {
            View::Delay(samples) => {
                let seconds = samples as f32 / SAMPLE_RATE as f32;
                row.native.dt_sec -= seconds;
                row.decoded.dt_sec -= seconds;
            }
            View::Shift(hz) => {
                let hz = (Self::bins(hz, len) as f64 * SAMPLE_RATE as f64 / len as f64) as f32;
                row.native.freq_hz -= hz;
                row.decoded.freq_hz -= hz;
            }
            View::Part(..) => {}
        }
    }
}

impl Heard {
    /// `found` in `period` as something to look for again: a standard message from a callsign
    /// that can be given to the decoder as known.
    fn of(period: i64, found: &DecodeResult, table: &CallsignHashTable) -> Option<Self> {
        let Some(Wsjt77Fields::Standard { call1, call2, .. }) =
            unpack77_fields(found.message77(), table)
        else {
            return None;
        };
        let known = |call: &str| !call.starts_with('<') && pack28(call).is_some();
        known(&call2).then(|| Heard {
            period,
            freq_hz: found.freq_hz,
            dt_sec: found.dt_sec,
            call1: if known(&call1) { call1 } else { String::new() },
            call2,
        })
    }

    /// What the decoder is told to take as known when it looks for the station, the likeliest
    /// first. The library tries what fixes both callsigns only near the operator's QSO
    /// frequency, Rx, and the stations heard are all over the band, so each hint fixes one: the
    /// station called
    /// (the library's pass 5) and, with `to_anyone`, the station itself (pass 6), whoever it
    /// sends to. The first also has a CQ tried (pass 12). The numbers are the library's:
    /// `ap_passes` in its `msg/pipeline_ap.rs` and the two its FT8 and FT4 decoders add.
    fn hints(&self, to_anyone: bool) -> Vec<ApHint> {
        let mut hints = Vec::new();
        if !self.call1.is_empty() {
            // A CQ is what pass 12 tries anyway.
            let passes: &[u8] = if self.call1 == "CQ" { &[12] } else { &[5, 12] };
            let called = ApHint::new().with_call1(&self.call1);
            hints.push(called.with_allow(ApPassMask::only(passes)));
        }
        if to_anyone {
            let passes: &[u8] = if hints.is_empty() { &[6, 12] } else { &[6] };
            let sender = ApHint::new().with_call2(&self.call2);
            hints.push(sender.with_allow(ApPassMask::only(passes)));
        }
        hints
    }
}

/// Whether the message of `row` is a standard one sent by `call`.
fn sent_by(row: &Row<DecodeResult>, call: &str, table: &CallsignHashTable) -> bool {
    matches!(
        unpack77_fields(row.native.message77(), table),
        Some(Wsjt77Fields::Standard { call2, .. }) if call2 == call
    )
}

/// A mode a [`Session`] decodes: [`Ft8`] or [`Ft4`].
pub trait Mode: Decodable<Row = DecodeResult, State = FrameState> + unit::Sealed {
    /// The ensemble, the members that add most first.
    #[doc(hidden)]
    const ENSEMBLE: &'static [Member];
    /// In how many of the 174 bits of its message a decode of the ensemble may disagree with
    /// the signal. A member is one more chance for noise to pass for a message, and the
    /// messages it adds are the weakest of the period.
    #[doc(hidden)]
    const ENSEMBLE_MAX_ERRORS: u32;
    /// Whether a station heard before is also looked for sending to a station not heard
    /// before, with only its own callsign known.
    #[doc(hidden)]
    const TO_ANYONE: bool;
    /// The band [`Session::decode_again`] decodes, Hz, the operator listening at `rx_hz` and the
    /// session searching `band`.
    #[doc(hidden)]
    fn again_band(rx_hz: f32, band: (f32, f32)) -> (f32, f32);
    /// Set `decoder` up for `unit`. With `listed` it also looks, where the mode can, for what
    /// the stations heard one cycle earlier may be sending now, and remembers what it finds as
    /// the period's.
    #[doc(hidden)]
    fn configure(decoder: &mut Decoder<Self>, unit: Unit, listed: bool);
    /// Take the signal of `found` out of `audio`.
    #[doc(hidden)]
    fn subtract(audio: &mut [i16], found: &DecodeResult);
    /// The SNR of `found` with the band the decoder is set to behind it. FT8 decodes it again
    /// where it was found; FT4 has it already, its band taking in the session's. `None` when it
    /// does not decode there.
    #[doc(hidden)]
    fn snr_in_band(
        decoder: &mut Decoder<Self>,
        audio: &[i16],
        found: &DecodeResult,
        keep_going: KeepGoing<'_>,
    ) -> Option<f32>;
    /// Decode `audio` where `station` was heard, taking `hint` as known. The decoder is set up
    /// for [`Unit::Heard`].
    #[doc(hidden)]
    fn look_for(
        decoder: &mut Decoder<Self>,
        audio: &[i16],
        station: &Heard,
        hint: ApHint,
        keep_going: KeepGoing<'_>,
    ) -> SlotResult<DecodeResult>;
}

impl unit::Sealed for Ft8 {}
impl Mode for Ft8 {
    // On 362 periods of 20 m after the residual and the search, each adds 36, 27, 13 and 8
    // messages to those before it. Parts of the band, which FT4 gains from, add two more here.
    const ENSEMBLE: &'static [Member] = &[
        Member {
            residual: false,
            view: View::Shift(0.8),
        },
        Member {
            residual: true,
            view: View::Shift(-0.8),
        },
        Member {
            residual: false,
            view: View::Delay(128),
        },
        Member {
            residual: true,
            view: View::Shift(1.6),
        },
    ];
    // With no limit a member decodes 12 to 29 false messages in the 1086 periods of 20 m that
    // hold no signal, as many as the decoder itself does (25), and eight members 91. With the
    // limit at 18 they decode none, at 19 one, at 20 five.
    const ENSEMBLE_MAX_ERRORS: u32 = 18;
    // On 362 periods of 20 m the station's own callsign finds 138 messages that the callsign it
    // called does not, and neither finds any in the 1086 periods that hold no signal.
    const TO_ANYONE: bool = true;
    // WSJT-X's own: `ifa=nfqso-20`, `ifb=nfqso+20` when it decodes a period again
    // (`lib/ft8_decode.f90`, `nagain`).
    fn again_band(rx_hz: f32, _: (f32, f32)) -> (f32, f32) {
        ((rx_hz - 20.0).max(0.0), rx_hz + 20.0)
    }

    fn configure(decoder: &mut Decoder<Self>, unit: Unit, listed: bool) {
        let mut tuning = Tuning::default();
        decoder.params_mut().depth = match unit {
            Unit::Fast(FastDepth::Quick) => {
                tuning.osd = Some(true);
                Depth::Fast
            }
            Unit::Fast(FastDepth::Normal) => Depth::Normal,
            _ => Depth::Deep,
        };
        let residual = match unit {
            Unit::Residual => true,
            Unit::Ensemble(member) => Self::ENSEMBLE[member].residual,
            _ => false,
        };
        if residual {
            tuning.sync_min = Some(FT8_RESIDUAL_SYNC_MIN);
        }
        let extras = decoder.extras_mut();
        extras.tuning = tuning;
        extras.a7 = listed;
        extras.ap_hint = None;
        extras.filter = MessageFilter::AlsoAccept(also_accept);
    }

    fn subtract(audio: &mut [i16], found: &DecodeResult) {
        mfsk_core::ft8::subtract::subtract_signal_lpf(audio, found);
    }

    fn snr_in_band(
        decoder: &mut Decoder<Self>,
        audio: &[i16],
        found: &DecodeResult,
        keep_going: KeepGoing<'_>,
    ) -> Option<f32> {
        let strategy = decoder
            .extras_mut()
            .tuning
            .strategy
            .replace(Ft8Strategy::SinglePass);
        let result = decoder.decode_candidates(
            &SlotInput::i16(audio).budget(keep_going),
            &[Ft8Candidate::new(found.freq_hz, found.dt_sec)],
        );
        decoder.extras_mut().tuning.strategy = strategy;
        result
            .expect("a single pass takes the candidates it is given")
            .rows
            .into_iter()
            .find(|row| row.native.message77() == found.message77())
            .map(|row| row.native.snr_db)
    }

    fn look_for(
        decoder: &mut Decoder<Self>,
        audio: &[i16],
        station: &Heard,
        hint: ApHint,
        keep_going: KeepGoing<'_>,
    ) -> SlotResult<DecodeResult> {
        // The decoder is told where the signal is and searches nothing, so no threshold of
        // the search stands in the way; from there on it decodes as it always does.
        let extras = decoder.extras_mut();
        extras.tuning.strategy = Some(Ft8Strategy::SinglePass);
        extras.ap_hint = Some(hint);
        let result = decoder.decode_candidates(
            &SlotInput::i16(audio).budget(keep_going),
            &[Ft8Candidate::new(station.freq_hz, station.dt_sec)],
        );
        decoder.extras_mut().ap_hint = None;
        result.expect("a single pass takes the candidates it is given")
    }
}

impl unit::Sealed for Ft4 {}
impl Mode for Ft4 {
    // Parts of the band most of all: FT4's noise baseline is one curve over the band searched,
    // and in a narrower band it lies closer to the noise. Eight of fourteen tried, the one that
    // adds most to those before it first: on 2175 periods of 20 m after the residual and the
    // search they add 101, 67, 50, 25, 15, 10, 10 and 10 messages.
    const ENSEMBLE: &'static [Member] = &[
        Member {
            residual: true,
            view: View::Delay(38),
        },
        Member {
            residual: false,
            view: View::Part(0.45, 1.0),
        },
        Member {
            residual: true,
            view: View::Part(0.23, 0.53),
        },
        Member {
            residual: true,
            view: View::Part(0.47, 0.77),
        },
        Member {
            residual: false,
            view: View::Part(0.0, 0.55),
        },
        Member {
            residual: true,
            view: View::Part(0.0, 0.3),
        },
        Member {
            residual: true,
            view: View::Part(0.45, 1.0),
        },
        Member {
            residual: true,
            view: View::Shift(1.3),
        },
    ];
    // Fourteen members tried on 6525 periods of 20 m that hold no signal decode no false message
    // at 18, one at 21, six at 24 and 13 with no limit.
    const ENSEMBLE_MAX_ERRORS: u32 = 18;
    // With only the station's own callsign known FT4 takes noise for a message of it, 11 times
    // in 6525 periods that hold no signal, and none with the callsign it called known.
    const TO_ANYONE: bool = false;
    // WSJT-X decodes all of FT4's band again (`lib/ft4_decode.f90` has no `nagain`); here as
    // far as 300 Hz past Rx too, when Rx lies outside it. Not a narrow band around Rx: FT4's
    // noise baseline is one curve over the band decoded, which a signal in a few hundred hertz
    // lifts, and its SNR came out 10 dB low in 600 Hz.
    fn again_band(rx_hz: f32, band: (f32, f32)) -> (f32, f32) {
        if rx_hz < band.0 || rx_hz > band.1 {
            let near = ((rx_hz - FT4_SEARCH_HZ).max(0.0), rx_hz + FT4_SEARCH_HZ);
            (band.0.min(near.0), band.1.max(near.1))
        } else {
            band
        }
    }

    // FT4 has no list decoder, in WSJT-X or in the library: `listed` changes nothing.
    fn configure(decoder: &mut Decoder<Self>, unit: Unit, _listed: bool) {
        decoder.params_mut().depth = match unit {
            Unit::Fast(FastDepth::Quick) => Depth::Fast,
            Unit::Fast(FastDepth::Normal) => Depth::Normal,
            // The residual pass keeps the decoder's own threshold, 1.18. On 2175 recordings a
            // lower one adds 9 messages to 15 507 at 0.9 and none below that, and from 0.8 down
            // one false decode on 6525 periods that hold no signal
            // (`docs/bench/own-recordings.md`).
            _ => Depth::Deep,
        };
        let extras = decoder.extras_mut();
        extras.tuning = Tuning::default();
        extras.ap_hint = None;
        extras.filter = MessageFilter::AlsoAccept(also_accept);
    }

    fn subtract(audio: &mut [i16], found: &DecodeResult) {
        mfsk_core::ft4::subtract::subtract_signal_lpf(audio, found);
    }

    fn snr_in_band(
        _: &mut Decoder<Self>,
        _: &[i16],
        found: &DecodeResult,
        _: KeepGoing<'_>,
    ) -> Option<f32> {
        Some(found.snr_db)
    }

    fn look_for(
        decoder: &mut Decoder<Self>,
        audio: &[i16],
        station: &Heard,
        hint: ApHint,
        keep_going: KeepGoing<'_>,
    ) -> SlotResult<DecodeResult> {
        let band = decoder.params_mut().band_hz;
        decoder.params_mut().band_hz = (
            (station.freq_hz - FT4_SEARCH_HZ).max(band.0),
            (station.freq_hz + FT4_SEARCH_HZ).min(band.1),
        );
        let extras = decoder.extras_mut();
        extras.tuning.strategy = Some(Ft4Strategy::SinglePass);
        extras.ap_hint = Some(hint);
        let result = decoder.decode(&SlotInput::i16(audio).budget(keep_going));
        decoder.extras_mut().ap_hint = None;
        decoder.params_mut().band_hz = band;
        result
    }
}

/// A decoder for one mode that lives across periods.
///
/// It is `Send`: a period is decoded on one thread at a time, and that thread may change.
pub struct Session<P: Mode> {
    decoder: Decoder<P>,
    fast: FastDepth,
    preset: Preset,
    /// The period [`Session::decode_fast`] was last given, as the decoder numbers it: the
    /// caller's number plus `shift`.
    period: i64,
    /// What separates the decoder's numbers from the caller's. The decoder looks two periods
    /// back and keeps two, so moving its numbers on by two puts what it remembers out of its
    /// reach.
    shift: i64,
    /// Its audio.
    audio: Vec<i16>,
    /// What has been found in it, in the order it was found.
    found: Vec<DecodeResult>,
    /// The background units still to run, the next one first: none when the period is done or
    /// was discarded.
    queue: VecDeque<Unit>,
    /// How many of `found` there were when the turn of the unit at the head of the queue came:
    /// the ones a unit that works on the residual subtracts. A unit that was stopped starts
    /// again from the same audio, not from one with its own first finds taken out, so that
    /// stopping it changes nothing in the end.
    known: usize,
    /// The audio less the first `subtracted` of `found`.
    residual: Vec<i16>,
    subtracted: usize,
    /// The stations heard in this period and in the [`MEMORY_PERIODS`] before it.
    heard: Vec<Heard>,
}

/// FT8: 15 s periods.
pub type Ft8Session = Session<Ft8>;
/// FT4: 7.5 s periods.
pub type Ft4Session = Session<Ft4>;

impl<P: Mode> Session<P> {
    /// A session searching [`DEFAULT_BAND`], with the fast phase at full depth and the
    /// recommended preset.
    pub fn new() -> Self {
        Self::with_band(DEFAULT_BAND)
    }

    /// A session searching `band` (low, high) in Hz, with a-priori decoding on, the fast phase
    /// at full depth and the recommended preset.
    ///
    /// The band should lie inside the receiver's passband. Stretched to 5000 Hz over a filter
    /// that ends at 2.9 kHz, FT8's fast phase takes 1.2 s a period instead of 0.7 s; FT4, whose
    /// noise baseline is one polynomial over the band, loses 6 % of its messages at 4000 Hz
    /// (`docs/bench/own-recordings.md`).
    pub fn with_band(band: (f32, f32)) -> Self {
        Self {
            decoder: Decoder::<P>::new(DecodeParams::for_band(band).ap(ApMode::Full)),
            fast: FastDepth::default(),
            preset: Preset::default(),
            period: 0,
            shift: 0,
            audio: Vec::new(),
            found: Vec::new(),
            queue: VecDeque::new(),
            known: 0,
            residual: Vec::new(),
            subtracted: 0,
            heard: Vec::new(),
        }
    }

    /// Change how much the fast phase does, from the next period on.
    pub fn set_fast_depth(&mut self, depth: FastDepth) {
        self.fast = depth;
    }

    /// Change how much the background phase does, from the next period on.
    pub fn set_preset(&mut self, preset: Preset) {
        self.preset = preset;
    }

    /// WSJT-X's `nfqso`: the operator's Rx frequency in Hz, or `None`, for what is decoded from
    /// now on. The library does with it what WSJT-X's decoders do. The candidates within 10 Hz of
    /// it are tried first (FT8 `sync8.f90`, FT4 `getcandidates4.f90`), so a fast phase that the
    /// reply deadline cuts short has done the station the operator works, whose frequency a
    /// double click puts Rx on. FT4 also decodes the candidates within 50 Hz of it harder
    /// (`maxosd`, `ft4_decode.f90`).
    pub fn set_rx_freq(&mut self, hz: Option<f32>) {
        self.decoder.params_mut().rx_freq_hz = hz;
    }

    /// The fast phase of a new period: decode `samples` (12 kHz mono, the whole period) and
    /// return what was found, in the order it was found, each message once.
    ///
    /// `period` numbers the period: consecutive periods have consecutive numbers, as the time a
    /// period starts at divided by its length does. What was heard is remembered against these
    /// numbers, so a period that was not decoded, such as one the station transmitted in, is a
    /// number that never comes.
    ///
    /// `keep_going` is the reply deadline. When it says stop the search ends with the strongest
    /// candidates done, and the background phase starts from a full-depth decode.
    pub fn decode_fast(
        &mut self,
        period: i64,
        samples: &[i16],
        keep_going: KeepGoing<'_>,
    ) -> Vec<Decode> {
        self.period = period + self.shift;
        self.audio.clear();
        self.audio.extend_from_slice(samples);
        self.found.clear();
        self.subtracted = 0;
        let now = self.period;
        self.heard
            .retain(|h| (now - MEMORY_PERIODS..now).contains(&h.period));

        // The stations heard a cycle earlier are looked for in the list once a period, by the
        // full-depth decode of the audio as recorded: this phase when it is that deep, the
        // background's first unit when it is not. The decoder remembers what that decode found
        // as the period's, and drops the list it was given.
        let unit = Unit::Fast(self.fast);
        P::configure(&mut self.decoder, unit, self.fast == FastDepth::Deep);
        let result = self.decoder.decode(
            &SlotInput::i16(&self.audio)
                .period(self.period)
                .budget(keep_going),
        );
        let mut decodes = Vec::new();
        self.keep_new(result.rows, unit, &mut |d| decodes.push(d));

        self.queue.clear();
        // A fast phase that ran to the end at full depth has done the background's first unit.
        if self.fast != FastDepth::Deep || result.budget.exhausted {
            self.queue.push_back(Unit::Deep);
        }
        if self.preset.residual {
            self.queue.push_back(Unit::Residual);
        }
        if self.preset.heard {
            self.queue.push_back(Unit::Heard);
        }
        if self.preset.ensemble {
            self.queue
                .extend((0..P::ENSEMBLE.len()).map(Unit::Ensemble));
        }
        self.known = self.found.len();
        decodes
    }

    /// The background phase of the period [`decode_fast`](Self::decode_fast) was last given:
    /// hand every further message to `on_decode`, each once. Returns `true` when there is nothing
    /// left to do, `false` when `keep_going` stopped it.
    ///
    /// The caller stops it when the next period is to be decoded. After a period it transmitted
    /// in there is none to decode, so the phase simply has longer. Called again after a stop it
    /// starts the unit it was in anew and hands on only what that unit had not found yet: in the
    /// end the messages are those of a phase that was never stopped, in the same order. What a
    /// stopped phase did not find is not remembered for the periods to come.
    pub fn decode_background(
        &mut self,
        keep_going: KeepGoing<'_>,
        on_decode: &mut dyn FnMut(Decode),
    ) -> bool {
        while let Some(&unit) = self.queue.front() {
            if !keep_going() || !self.run(unit, keep_going, on_decode) {
                return false;
            }
            self.queue.pop_front();
            self.known = self.found.len();
        }
        true
    }

    /// Both phases to the end: every message of the period, the fast wave first.
    pub fn decode(&mut self, period: i64, samples: &[i16]) -> Vec<Decode> {
        let mut decodes = self.decode_fast(period, samples, &unlimited);
        self.decode_background(&unlimited, &mut |d| decodes.push(d));
        decodes
    }

    /// The number of the period in hand, as the caller gave it: the one
    /// [`decode_again`](Self::decode_again) decodes. `None` before the first period and after
    /// [`discard_period`](Self::discard_period).
    pub fn period_in_hand(&self) -> Option<i64> {
        (!self.audio.is_empty()).then_some(self.period - self.shift)
    }

    /// WSJT-X's "Decode": the period in hand once more, where the operator listens, and every
    /// message it had not had yet handed to `on_decode`, once, as the background phase does.
    ///
    /// FT8 is decoded 20 Hz either side of `rx_hz`, as WSJT-X decodes a period again
    /// (`lib/ft8_decode.f90`, `nagain`); FT4 over the session's band, as WSJT-X decodes all of
    /// FT4's band again. The band may lie outside the one the session searches, the operator
    /// listening wherever the passband goes: FT8's band then lies outside it, and FT4's reaches
    /// 300 Hz past `rx_hz`. In it the audio as recorded is decoded at full depth, as WSJT-X
    /// does, and with the preset's residual also what is left of it once every message found in
    /// the period is subtracted, which takes the neighbours out.
    ///
    /// The decoder's list of the period, which the period's own decode made, is neither read nor
    /// replaced: the period gets no hints from itself, and the next one is looked for in as it
    /// would have been. What is found is heard, as anything found in the period is. The
    /// background phase, if it is not over, goes on after this as after a stop.
    ///
    /// Returns `false` when `keep_going` stopped it, with what it had found by then handed on.
    pub fn decode_again(
        &mut self,
        rx_hz: f32,
        keep_going: KeepGoing<'_>,
        on_decode: &mut dyn FnMut(Decode),
    ) -> bool {
        if self.audio.is_empty() {
            return true;
        }
        let near = P::again_band(rx_hz, self.decoder.params().band_hz);
        let mut units = vec![Unit::Deep];
        if self.preset.residual {
            units.push(Unit::Residual);
        }
        for unit in units {
            P::configure(&mut self.decoder, unit, false);
            let residual;
            let audio = if unit == Unit::Residual {
                match self.less_everything_found(keep_going) {
                    Some(a) => {
                        residual = a;
                        &residual
                    }
                    None => return false,
                }
            } else {
                &self.audio
            };
            let band = self.decoder.params_mut().band_hz;
            self.decoder.params_mut().band_hz = near;
            let result = self
                .decoder
                .decode(&SlotInput::i16(audio).budget(keep_going));
            // The SNR is taken again over the session's band and this one together. In 40 Hz
            // the signal itself lifts the noise baseline the decoder measures it against, and
            // it comes out at up to +56 dB; WSJT-X takes another estimate when it decodes again
            // (`xsnr` for `xsnr2`, `lib/ft8/ft8b.f90`, `nagain`), which the library does not
            // have. A message that does not decode there with the wider baseline is left out:
            // the decoder's own check (`nsync`, -25 dB) has turned it down.
            self.decoder.params_mut().band_hz = (band.0.min(near.0), band.1.max(near.1));
            let mut stopped = result.budget.exhausted;
            let mut rows = Vec::new();
            for mut row in result.rows {
                if self.has(&row.native) {
                    continue;
                }
                let Some(snr) = P::snr_in_band(&mut self.decoder, audio, &row.native, keep_going)
                else {
                    stopped |= !keep_going();
                    continue;
                };
                row.native.snr_db = snr;
                row.decoded.snr_db = snr;
                rows.push(row);
            }
            self.decoder.params_mut().band_hz = band;
            self.keep_new(rows, unit, on_decode);
            if stopped {
                return false;
            }
        }
        true
    }

    /// Whether the period has had this message.
    fn has(&self, found: &DecodeResult) -> bool {
        let message = found.message77();
        self.found.iter().any(|f| f.message77() == message)
    }

    /// The audio less every message found in it, apart from the residual the background phase
    /// works on, which keeps what it has. `None` when `keep_going` stopped it.
    fn less_everything_found(&self, keep_going: KeepGoing<'_>) -> Option<Vec<i16>> {
        let (mut audio, done) = if self.subtracted > 0 {
            (self.residual.clone(), self.subtracted)
        } else {
            (self.audio.clone(), 0)
        };
        for found in &self.found[done..] {
            if !keep_going() {
                return None;
            }
            P::subtract(&mut audio, found);
        }
        Some(audio)
    }

    /// Remember `call` in full, so that a hash of it decodes as the callsign: a compound callsign
    /// the station itself sends hashed. `false` when it is not a callsign the table can hold.
    pub fn learn_callsign(&mut self, call: &str) -> bool {
        self.decoder.learn_callsign(call)
    }

    /// Drop the period in hand, so that the background phase has nothing to work on: for a
    /// change of band or frequency, after which its decodes would be taken for the new one's.
    /// What was heard goes with it: a station is not looked for where it was not heard. The
    /// callsign hash table is kept.
    pub fn discard_period(&mut self) {
        self.audio.clear();
        self.found.clear();
        self.queue.clear();
        self.heard.clear();
        self.shift += 2;
    }

    /// One background unit. `false` when `keep_going` stopped it.
    fn run(
        &mut self,
        unit: Unit,
        keep_going: KeepGoing<'_>,
        on_decode: &mut dyn FnMut(Decode),
    ) -> bool {
        // A full-depth decode in the background is there because the fast phase was not one, or
        // was stopped: it is the one that looks in the list. After a stopped fast phase the
        // decoder has dropped the list already, so this decode finds nothing in it, but what it
        // finds becomes the period's list in place of what the stopped phase found. On 60
        // periods of 20 m with the fast phase stopped at 0.4 s, that gives 1790 messages, and
        // keeping the stopped phase's list instead 1769; not stopped, 1837.
        P::configure(&mut self.decoder, unit, unit == Unit::Deep);
        let result = match unit {
            Unit::Fast(_) => unreachable!("the fast phase is not a background unit"),
            Unit::Deep => self.decoder.decode(
                &SlotInput::i16(&self.audio)
                    .period(self.period)
                    .budget(keep_going),
            ),
            Unit::Residual => {
                if !self.subtract_known(keep_going) {
                    return false;
                }
                self.decoder
                    .decode(&SlotInput::i16(&self.residual).budget(keep_going))
            }
            Unit::Heard => return self.look_for_heard(keep_going, on_decode),
            Unit::Ensemble(member) => {
                let Member { residual, view } = P::ENSEMBLE[member];
                if residual && !self.subtract_known(keep_going) {
                    return false;
                }
                let audio = if residual {
                    &self.residual
                } else {
                    &self.audio
                };
                let band = self.decoder.params_mut().band_hz;
                let moved;
                let seen: &[i16] = match view {
                    View::Part(from, to) => {
                        let width = band.1 - band.0;
                        self.decoder.params_mut().band_hz =
                            (band.0 + from * width, band.0 + to * width);
                        audio
                    }
                    _ => {
                        moved = view.of(audio);
                        &moved
                    }
                };
                let mut result = self
                    .decoder
                    .decode(&SlotInput::i16(seen).budget(keep_going));
                self.decoder.params_mut().band_hz = band;
                for row in &mut result.rows {
                    view.restore(row, audio.len());
                }
                result
            }
        };
        let done = !result.budget.exhausted;
        self.keep_new(result.rows, unit, on_decode);
        done
    }

    /// Look for the stations heard in the last periods and not in this one, each where it was
    /// heard, in the residual. Only a message of the station looked for is taken. `false` when
    /// `keep_going` stopped it.
    fn look_for_heard(
        &mut self,
        keep_going: KeepGoing<'_>,
        on_decode: &mut dyn FnMut(Decode),
    ) -> bool {
        if !self.subtract_known(keep_going) {
            return false;
        }
        for station in self.sought() {
            for hint in station.hints(P::TO_ANYONE) {
                if !keep_going() {
                    return false;
                }
                let result = P::look_for(
                    &mut self.decoder,
                    &self.residual,
                    &station,
                    hint,
                    keep_going,
                );
                let stopped = result.budget.exhausted;
                let table = self.decoder.state().hash_table();
                let rows: Vec<_> = result
                    .rows
                    .into_iter()
                    .filter(|row| sent_by(row, &station.call2, table))
                    .collect();
                let before = self.found.len();
                self.keep_new(rows, Unit::Heard, on_decode);
                if stopped {
                    return false;
                }
                if self.found.len() > before {
                    break;
                }
            }
        }
        true
    }

    /// The stations to look for: those heard in the earlier periods of this period's turn, the
    /// latest first, each once, less those found in this period.
    fn sought(&self) -> Vec<Heard> {
        let mut stations: Vec<Heard> = Vec::new();
        for age in (2..=MEMORY_PERIODS).step_by(2) {
            for station in self.heard.iter().filter(|h| h.period == self.period - age) {
                let call = &station.call2;
                let found = self
                    .heard
                    .iter()
                    .any(|h| h.period == self.period && h.call2 == *call);
                if !found && !stations.iter().any(|s| s.call2 == *call) {
                    stations.push(station.clone());
                }
            }
        }
        stations
    }

    /// Bring the residual to the audio less the first `known` messages found. `false` when
    /// `keep_going` stopped it; what was subtracted stays subtracted.
    fn subtract_known(&mut self, keep_going: KeepGoing<'_>) -> bool {
        if self.subtracted == 0 {
            self.residual.clear();
            self.residual.extend_from_slice(&self.audio);
        }
        while self.subtracted < self.known {
            if !keep_going() {
                return false;
            }
            P::subtract(&mut self.residual, &self.found[self.subtracted]);
            self.subtracted += 1;
        }
        true
    }

    /// Hand on the rows of `unit` whose message this period has not had yet and that are to be
    /// believed, and remember them.
    fn keep_new(
        &mut self,
        rows: Vec<Row<DecodeResult>>,
        unit: Unit,
        on_decode: &mut dyn FnMut(Decode),
    ) {
        let wave = match unit {
            Unit::Fast(_) => Wave::Fast,
            _ => Wave::Background,
        };
        for row in rows {
            if self.has(&row.native) {
                continue;
            }
            let method = row.detail.method;
            let limit = match (method, unit) {
                (Some(DecodeMethod::ListA7), _) => FT8_LIST_MAX_ERRORS,
                (_, Unit::Ensemble(_)) => P::ENSEMBLE_MAX_ERRORS,
                _ => u32::MAX,
            };
            if row.native.hard_errors > limit {
                continue;
            }
            let table = self.decoder.state().hash_table();
            self.heard
                .extend(Heard::of(self.period, &row.native, table));
            let fields = unpack77_fields(row.native.message77(), table);
            self.found.push(row.native);
            let d = row.decoded;
            on_decode(Decode {
                freq_hz: d.freq_hz,
                dt_sec: d.dt_sec,
                snr_db: d.snr_db,
                text: d.text,
                fields,
                wave,
                apriori: match method {
                    Some(DecodeMethod::Ap { .. }) if unit == Unit::Heard => Some(9),
                    Some(DecodeMethod::Ap { iaptype }) => iaptype,
                    Some(DecodeMethod::ListA7) => Some(7),
                    Some(DecodeMethod::ListA8) => Some(8),
                    _ => None,
                },
            });
        }
    }
}

impl<P: Mode> Default for Session<P> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mfsk_core::prelude::{Mode as CoreMode, TxAudio, encode};

    /// One clean signal in an otherwise silent period.
    fn period(mode: CoreMode, text: &str, seconds: f32) -> Vec<i16> {
        let tx = encode(mode, text).unwrap();
        let frame = tx.synthesize_i16(&TxAudio::new(SAMPLE_RATE, 1500.0), 20_000);
        let mut audio = vec![0i16; (seconds * SAMPLE_RATE as f32) as usize];
        let start = tx.tx_buffer_start(SAMPLE_RATE);
        let end = (start + frame.len()).min(audio.len());
        audio[start..end].copy_from_slice(&frame[..end - start]);
        audio
    }

    #[test]
    fn a_view_moves_the_signal_and_is_put_back() {
        let audio = period(CoreMode::Ft8, "CQ UR3PKI KN29", 15.0);
        let plain = Ft8Session::new().decode(0, &audio);
        // The decoder gives the frequency in steps of 0.5 Hz and the time in steps of 5 ms.
        for (view, hz, seconds) in [
            (View::Delay(128), 0.0, 128.0 / 12000.0),
            (View::Delay(240), 0.0, 0.02),
            (View::Shift(0.8), 0.8, 0.0),
            (View::Shift(-1.6), -1.6, 0.0),
        ] {
            let found = Ft8Session::new().decode(0, &view.of(&audio));
            assert_eq!(found.len(), 1, "{view:?}: {found:?}");
            assert_eq!(found[0].text, plain[0].text);
            let (d_hz, d_s) = (
                found[0].freq_hz - plain[0].freq_hz - hz,
                found[0].dt_sec - plain[0].dt_sec - seconds,
            );
            assert!(d_hz.abs() <= 0.3, "{view:?}: {d_hz} Hz off");
            assert!(d_s.abs() <= 0.003, "{view:?}: {d_s} s off");
        }
    }

    #[test]
    fn what_is_heard_is_kept_with_its_callsigns() {
        let mut session = Ft8Session::new();
        for (number, text, call1, call2) in [
            (0, "CQ UR3PKI KN29", "CQ", "UR3PKI"),
            (1, "UR3PKI K1ABC FN42", "UR3PKI", "K1ABC"),
            (2, "K1ABC UR3PKI R-07", "K1ABC", "UR3PKI"),
            (3, "CQ DX K1ABC FN42", "CQ DX", "K1ABC"),
        ] {
            session.decode(number, &period(CoreMode::Ft8, text, 15.0));
            let heard = session.heard.last().unwrap();
            assert_eq!(
                (heard.period, heard.call1.as_str(), heard.call2.as_str()),
                (number, call1, call2),
                "{text}"
            );
            assert!((heard.freq_hz - 1500.0).abs() < 2.0, "{heard:?}");
            // Both callsigns can be given to the decoder as known.
            assert!(pack28(call1).is_some() && pack28(call2).is_some(), "{text}");
        }

        // A message whose sender does not fit the field of a standard callsign is not one to
        // look for again.
        let found = session.decode(4, &period(CoreMode::Ft8, "CQ R1941MB", 15.0));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(session.heard.iter().all(|h| h.period != 4));

        // Nothing older than three cycles is kept.
        session.decode(9, &period(CoreMode::Ft8, "CQ UR3PKI KN29", 15.0));
        let periods: Vec<i64> = session.heard.iter().map(|h| h.period).collect();
        assert_eq!(periods, [3, 9]);
    }

    #[test]
    fn ft8_decodes_what_was_encoded() {
        let found = Ft8Session::new().decode(0, &period(CoreMode::Ft8, "CQ UR3PKI KN29", 15.0));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].text, "CQ UR3PKI KN29");
        assert_eq!(found[0].wave, Wave::Fast);
        assert!((found[0].freq_hz - 1500.0).abs() < 2.0, "{found:?}");
    }

    #[test]
    fn ft4_decodes_what_was_encoded() {
        let found = Ft4Session::new().decode(0, &period(CoreMode::Ft4, "CQ UR3PKI KN29", 7.5));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].text, "CQ UR3PKI KN29");
    }

    #[test]
    fn a_session_survives_several_periods() {
        let mut session = Ft8Session::new();
        let texts = ["CQ UR3PKI KN29", "UR3PKI K1ABC FN42", "K1ABC UR3PKI -07"];
        for (number, text) in (0..).zip(texts) {
            let found = session.decode(number, &period(CoreMode::Ft8, text, 15.0));
            assert_eq!(found.len(), 1, "{text}: {found:?}");
            assert_eq!(found[0].text, text);
        }
    }

    #[test]
    fn a_four_digit_number_is_told_from_other_callsigns() {
        for call in ["R1941MB", "9A1991AB", "EM1500K"] {
            assert!(has_four_digit_number(call), "{call}");
        }
        // Three digits and five, no prefix, no suffix, a prefix of four, a digit in the suffix,
        // and what is not a bare callsign at all.
        for call in [
            "R194MB",
            "R19415MB",
            "1941MB",
            "R1941",
            "ABCD1941E",
            "R1941M1",
            "UR3PKI",
            "SM/R1CR",
            "<R1941MB>",
            "CQ",
        ] {
            assert!(!has_four_digit_number(call), "{call}");
        }
    }

    #[test]
    fn a_callsign_with_a_four_digit_number_is_decoded() {
        let found = Ft8Session::new().decode(0, &period(CoreMode::Ft8, "CQ R1941MB", 15.0));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].text, "CQ R1941MB");

        let found = Ft4Session::new().decode(0, &period(CoreMode::Ft4, "CQ R1941MB", 7.5));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].text, "CQ R1941MB");

        // Five digits are still not a callsign's number.
        let found = Ft8Session::new().decode(0, &period(CoreMode::Ft8, "CQ R19415MB", 15.0));
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn two_designators_are_told_from_other_callsigns() {
        for call in ["EA3/F1UGD/P", "F/DL1ABC/P", "OH0/SM5XY/M", "4X/UR3PKI/1"] {
            assert!(has_two_designators(call), "{call}");
        }
        // One stroke and three, an empty designator and one of four characters, no callsign in
        // the middle, and what is not a bare callsign at all.
        for call in [
            "EA3/F1UGD",
            "F1UGD/P",
            "EA3/F1UGD/P/M",
            "/F1UGD/P",
            "EA3/F1UGD/",
            "EA3X/F1UGD/P",
            "EA3/F1UGD/QRPP",
            "EA3/123/P",
            "EA3//P",
            "UR3PKI",
            "<EA3/F1UGD/P>",
            "CQ",
        ] {
            assert!(!has_two_designators(call), "{call}");
        }
    }

    #[test]
    fn a_callsign_with_two_designators_is_decoded() {
        let found = Ft8Session::new().decode(0, &period(CoreMode::Ft8, "CQ EA3/F1UGD/P", 15.0));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].text, "CQ EA3/F1UGD/P");

        let found = Ft4Session::new().decode(0, &period(CoreMode::Ft4, "CQ EA3/F1UGD/P", 7.5));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].text, "CQ EA3/F1UGD/P");
    }

    /// The ceiling on what a session accepts beyond the library. A false decode is 77 random bits,
    /// and one that is accepted is subtracted with whatever lies under it. Of 2 M uniform payloads
    /// (the generator of `phantom_survival_is_bounded` in the library's `msg/wsjt77.rs`) the
    /// library keeps 654 566; this is the count [`also_accept`] adds to them, so that a loosening
    /// has to move it on purpose.
    #[test]
    fn what_a_session_accepts_beyond_the_library_is_bounded() {
        const ADDED: usize = 798;
        let table = CallsignHashTable::new();
        let mut x: u64 = 0x2026_0920_0000_0001;
        let mut added = 0;
        for _ in 0..2_000_000 {
            let mut payload = [0u8; 77];
            for bit in payload.iter_mut() {
                x = x
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                *bit = ((x >> 33) & 1) as u8;
            }
            if let Some(message) = unpack77_fields(&payload, &table) {
                added += usize::from(!message.is_plausible() && also_accept(&message));
            }
        }
        assert_eq!(added, ADDED);
    }

    #[test]
    fn every_fast_depth_decodes_a_clean_signal_in_the_fast_wave() {
        for depth in [FastDepth::Quick, FastDepth::Normal, FastDepth::Deep] {
            let mut ft8 = Ft8Session::new();
            ft8.set_fast_depth(depth);
            let found = ft8.decode(0, &period(CoreMode::Ft8, "CQ UR3PKI KN29", 15.0));
            assert_eq!(found.len(), 1, "FT8 {depth:?}: {found:?}");
            assert_eq!(found[0].wave, Wave::Fast, "FT8 {depth:?}");

            let mut ft4 = Ft4Session::new();
            ft4.set_fast_depth(depth);
            let found = ft4.decode(0, &period(CoreMode::Ft4, "CQ UR3PKI KN29", 7.5));
            assert_eq!(found.len(), 1, "FT4 {depth:?}: {found:?}");
            assert_eq!(found[0].wave, Wave::Fast, "FT4 {depth:?}");
        }
    }

    /// Two stations in a period: the fast phase decodes the one at the Rx frequency first,
    /// whichever it is, so that a deadline that cuts the phase short leaves it decoded.
    #[test]
    fn the_station_at_the_rx_frequency_is_decoded_first() {
        fn two(mode: CoreMode, seconds: f32) -> Vec<i16> {
            let mut audio = vec![0i16; (seconds * SAMPLE_RATE as f32) as usize];
            for (text, hz, amplitude) in [
                ("CQ K1ABC FN42", 1000.0, 12_000),
                ("UR3PKI W9XYZ RR73", 2000.0, 4_000),
            ] {
                let tx = encode(mode, text).unwrap();
                let frame = tx.synthesize_i16(&TxAudio::new(SAMPLE_RATE, hz), amplitude);
                let start = tx.tx_buffer_start(SAMPLE_RATE);
                for (a, f) in audio[start..].iter_mut().zip(frame) {
                    *a = a.saturating_add(f);
                }
            }
            audio
        }
        fn first<P: Mode>(audio: &[i16], rx: Option<f32>) -> String {
            let mut session = Session::<P>::new();
            session.set_rx_freq(rx);
            let found = session.decode_fast(0, audio, &unlimited);
            assert_eq!(found.len(), 2, "{rx:?}: {found:?}");
            found[0].text.clone()
        }
        let ft8 = two(CoreMode::Ft8, 15.0);
        let ft4 = two(CoreMode::Ft4, 7.5);
        for (rx, text) in [(1000.0, "CQ K1ABC FN42"), (2000.0, "UR3PKI W9XYZ RR73")] {
            assert_eq!(first::<Ft8>(&ft8, Some(rx)), text, "FT8 at {rx} Hz");
            assert_eq!(first::<Ft4>(&ft4, Some(rx)), text, "FT4 at {rx} Hz");
        }
    }

    #[test]
    fn a_fast_phase_stopped_at_once_leaves_the_message_to_the_background() {
        let audio = period(CoreMode::Ft8, "CQ UR3PKI KN29", 15.0);
        let mut session = Ft8Session::new();
        let fast = session.decode_fast(0, &audio, &|| false);
        assert!(fast.is_empty(), "{fast:?}");
        let mut background = Vec::new();
        assert!(session.decode_background(&unlimited, &mut |d| background.push(d)));
        assert_eq!(background.len(), 1, "{background:?}");
        assert_eq!(background[0].text, "CQ UR3PKI KN29");
        assert_eq!(background[0].wave, Wave::Background);
    }

    #[test]
    fn a_discarded_period_gives_the_background_nothing_to_do() {
        let audio = period(CoreMode::Ft8, "CQ UR3PKI KN29", 15.0);
        let mut session = Ft8Session::new();
        // Stopped at once, so the message is still to be found.
        assert!(session.decode_fast(0, &audio, &|| false).is_empty());
        session.discard_period();
        let mut background = Vec::new();
        assert!(session.decode_background(&unlimited, &mut |d| background.push(d)));
        assert!(background.is_empty(), "{background:?}");
    }

    #[test]
    fn a_session_can_move_to_another_thread() {
        fn is_send<T: Send>() {}
        is_send::<Ft8Session>();
        is_send::<Ft4Session>();
    }
}
