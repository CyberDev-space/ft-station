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
//!   for as long as the caller lets it: a full-depth decode if the fast phase was not one, then
//!   a pass over what is left once every message found so far has been subtracted.
//!
//! Nothing here reads a clock or starts a thread. Both phases take a predicate that says whether
//! to go on, so the caller decides what a deadline is and when the next period is due; a phase
//! that is told to stop returns what it has found. One session is one decoder, kept between
//! periods because it holds the callsign hash table.
//!
//! The numbers in the comments were measured on recordings off the air.

use mfsk_core::decoder::{
    ApMode, Decodable, DecodeParams, Decoder, Depth, MessageFilter, Row, SlotInput, Tuning,
};
use mfsk_core::engine::frame::DecodeResult;
pub use mfsk_core::ft4::Ft4;
pub use mfsk_core::ft8::Ft8;
use mfsk_core::msg::wsjt77::{Wsjt77Fields, is_valid_callsign};

/// Audio sample rate every session expects, Hz.
pub const SAMPLE_RATE: u32 = 12_000;

/// The audio band searched when none is given, Hz: what `jt9 -L 200 -H 3000` searches.
pub const DEFAULT_BAND: (f32, f32) = (200.0, 3000.0);

/// The sync threshold of FT8's residual pass, against 1.3 for the full-depth decode. On 63
/// recordings the pass adds 15 messages at 1.15, 16 at 1.0 and 21 at 0.8; on 189 periods that
/// hold no signal it adds no false decode at 1.15, one at 1.0 and two at 0.8.
const FT8_RESIDUAL_SYNC_MIN: f32 = 1.15;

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
    /// The phase that found it.
    pub wave: Wave,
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
    }

    pub trait Sealed {}
}
use unit::Unit;

/// A mode a [`Session`] decodes: [`Ft8`] or [`Ft4`].
pub trait Mode: Decodable<Row = DecodeResult> + unit::Sealed {
    /// Set `decoder` up for `unit`.
    #[doc(hidden)]
    fn configure(decoder: &mut Decoder<Self>, unit: Unit);
    /// Take the signal of `found` out of `audio`.
    #[doc(hidden)]
    fn subtract(audio: &mut [i16], found: &DecodeResult);
}

impl unit::Sealed for Ft8 {}
impl Mode for Ft8 {
    fn configure(decoder: &mut Decoder<Self>, unit: Unit) {
        let mut tuning = Tuning::default();
        decoder.params_mut().depth = match unit {
            Unit::Fast(FastDepth::Quick) => {
                tuning.osd = Some(true);
                Depth::Fast
            }
            Unit::Fast(FastDepth::Normal) => Depth::Normal,
            Unit::Fast(FastDepth::Deep) | Unit::Deep => Depth::Deep,
            Unit::Residual => {
                tuning.sync_min = Some(FT8_RESIDUAL_SYNC_MIN);
                Depth::Deep
            }
        };
        decoder.extras_mut().tuning = tuning;
        decoder.extras_mut().filter = MessageFilter::AlsoAccept(also_accept);
    }

    fn subtract(audio: &mut [i16], found: &DecodeResult) {
        mfsk_core::ft8::subtract::subtract_signal_lpf(audio, found);
    }
}

impl unit::Sealed for Ft4 {}
impl Mode for Ft4 {
    fn configure(decoder: &mut Decoder<Self>, unit: Unit) {
        decoder.params_mut().depth = match unit {
            Unit::Fast(FastDepth::Quick) => Depth::Fast,
            Unit::Fast(FastDepth::Normal) => Depth::Normal,
            // The residual pass keeps the decoder's own threshold, 1.18. On 2175 recordings a
            // lower one adds 9 messages to 15 507 at 0.9 and none below that, and from 0.8 down
            // one false decode on 6525 periods that hold no signal
            // (`docs/bench/own-recordings.md`).
            Unit::Fast(FastDepth::Deep) | Unit::Deep | Unit::Residual => Depth::Deep,
        };
        decoder.extras_mut().filter = MessageFilter::AlsoAccept(also_accept);
    }

    fn subtract(audio: &mut [i16], found: &DecodeResult) {
        mfsk_core::ft4::subtract::subtract_signal_lpf(audio, found);
    }
}

/// A decoder for one mode that lives across periods.
///
/// It is `Send`: a period is decoded on one thread at a time, and that thread may change.
pub struct Session<P: Mode> {
    decoder: Decoder<P>,
    fast: FastDepth,
    /// The period [`Session::decode_fast`] was last given.
    audio: Vec<i16>,
    /// What has been found in it, in the order it was found.
    found: Vec<DecodeResult>,
    /// The background unit that comes next, `None` when the period is done or was discarded.
    next: Option<Unit>,
    /// How many of `found` the residual pass subtracts: those there were when its turn came. A
    /// pass that was stopped starts again from the same audio, not from one with its own first
    /// finds taken out, so that stopping it changes nothing in the end.
    known: usize,
}

/// FT8: 15 s periods.
pub type Ft8Session = Session<Ft8>;
/// FT4: 7.5 s periods.
pub type Ft4Session = Session<Ft4>;

impl<P: Mode> Session<P> {
    /// A session searching [`DEFAULT_BAND`], with the fast phase at full depth.
    pub fn new() -> Self {
        Self::with_band(DEFAULT_BAND)
    }

    /// A session searching `band` (low, high) in Hz, with a-priori decoding on and the fast phase
    /// at full depth.
    ///
    /// The band should lie inside the receiver's passband. Stretched to 5000 Hz over a filter
    /// that ends at 2.9 kHz, FT8's fast phase takes 1.2 s a period instead of 0.7 s; FT4, whose
    /// noise baseline is one polynomial over the band, loses 6 % of its messages at 4000 Hz
    /// (`docs/bench/own-recordings.md`).
    pub fn with_band(band: (f32, f32)) -> Self {
        Self {
            decoder: Decoder::<P>::new(DecodeParams::for_band(band).ap(ApMode::Full)),
            fast: FastDepth::default(),
            audio: Vec::new(),
            found: Vec::new(),
            next: None,
            known: 0,
        }
    }

    /// Change how much the fast phase does, from the next period on.
    pub fn set_fast_depth(&mut self, depth: FastDepth) {
        self.fast = depth;
    }

    /// The fast phase of a new period: decode `samples` (12 kHz mono, the whole period) and
    /// return what was found, in the order it was found, each message once.
    ///
    /// `keep_going` is the reply deadline. When it says stop the search ends with the strongest
    /// candidates done, and the background phase starts from a full-depth decode.
    pub fn decode_fast(&mut self, samples: &[i16], keep_going: KeepGoing<'_>) -> Vec<Decode> {
        self.audio.clear();
        self.audio.extend_from_slice(samples);
        self.found.clear();

        P::configure(&mut self.decoder, Unit::Fast(self.fast));
        let result = self
            .decoder
            .decode(&SlotInput::i16(&self.audio).budget(keep_going));
        let mut decodes = Vec::new();
        self.keep_new(result.rows, Wave::Fast, &mut |d| decodes.push(d));
        // A fast phase that ran to the end at full depth has done the background's first unit.
        if self.fast == FastDepth::Deep && !result.budget.exhausted {
            self.residual_is_next();
        } else {
            self.next = Some(Unit::Deep);
        }
        decodes
    }

    /// The background phase of the period [`decode_fast`](Self::decode_fast) was last given:
    /// hand every further message to `on_decode`, each once. Returns `true` when there is nothing
    /// left to do, `false` when `keep_going` stopped it.
    ///
    /// The caller stops it when the next period is to be decoded. After a period it transmitted
    /// in there is none to decode, so the phase simply has longer. Called again after a stop it
    /// starts the unit it was in anew and hands on only what that unit had not found yet: in the
    /// end the messages are those of a phase that was never stopped, in the same order.
    pub fn decode_background(
        &mut self,
        keep_going: KeepGoing<'_>,
        on_decode: &mut dyn FnMut(Decode),
    ) -> bool {
        while let Some(unit) = self.next {
            if !keep_going() {
                return false;
            }
            P::configure(&mut self.decoder, unit);
            let result = if unit == Unit::Residual {
                let mut residual = self.audio.clone();
                for found in &self.found[..self.known] {
                    if !keep_going() {
                        return false;
                    }
                    P::subtract(&mut residual, found);
                }
                self.decoder
                    .decode(&SlotInput::i16(&residual).budget(keep_going))
            } else {
                self.decoder
                    .decode(&SlotInput::i16(&self.audio).budget(keep_going))
            };
            let stopped = result.budget.exhausted;
            self.keep_new(result.rows, Wave::Background, on_decode);
            if stopped {
                return false;
            }
            match unit {
                Unit::Residual => self.next = None,
                _ => self.residual_is_next(),
            }
        }
        true
    }

    /// Both phases to the end: every message of the period, the fast wave first.
    pub fn decode(&mut self, samples: &[i16]) -> Vec<Decode> {
        let mut decodes = self.decode_fast(samples, &unlimited);
        self.decode_background(&unlimited, &mut |d| decodes.push(d));
        decodes
    }

    /// Drop the period in hand, so that the background phase has nothing to work on: for a
    /// change of band or frequency, after which its decodes would be taken for the new one's.
    /// The callsign hash table is kept.
    pub fn discard_period(&mut self) {
        self.audio.clear();
        self.found.clear();
        self.next = None;
    }

    /// The pass over the residual comes next: of the audio less everything found by now.
    fn residual_is_next(&mut self) {
        self.next = Some(Unit::Residual);
        self.known = self.found.len();
    }

    /// Hand on the rows whose message this period has not had yet, and remember them.
    fn keep_new(
        &mut self,
        rows: Vec<Row<DecodeResult>>,
        wave: Wave,
        on_decode: &mut dyn FnMut(Decode),
    ) {
        for row in rows {
            let message = row.native.message77();
            if self.found.iter().any(|f| f.message77() == message) {
                continue;
            }
            self.found.push(row.native);
            let d = row.decoded;
            on_decode(Decode {
                freq_hz: d.freq_hz,
                dt_sec: d.dt_sec,
                snr_db: d.snr_db,
                text: d.text,
                wave,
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
    use mfsk_core::msg::CallsignHashTable;
    use mfsk_core::msg::wsjt77::unpack77_fields;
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
    fn ft8_decodes_what_was_encoded() {
        let found = Ft8Session::new().decode(&period(CoreMode::Ft8, "CQ UR3PKI KN29", 15.0));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].text, "CQ UR3PKI KN29");
        assert_eq!(found[0].wave, Wave::Fast);
        assert!((found[0].freq_hz - 1500.0).abs() < 2.0, "{found:?}");
    }

    #[test]
    fn ft4_decodes_what_was_encoded() {
        let found = Ft4Session::new().decode(&period(CoreMode::Ft4, "CQ UR3PKI KN29", 7.5));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].text, "CQ UR3PKI KN29");
    }

    #[test]
    fn a_session_survives_several_periods() {
        let mut session = Ft8Session::new();
        for text in ["CQ UR3PKI KN29", "UR3PKI K1ABC FN42", "K1ABC UR3PKI -07"] {
            let found = session.decode(&period(CoreMode::Ft8, text, 15.0));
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
        let found = Ft8Session::new().decode(&period(CoreMode::Ft8, "CQ R1941MB", 15.0));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].text, "CQ R1941MB");

        let found = Ft4Session::new().decode(&period(CoreMode::Ft4, "CQ R1941MB", 7.5));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].text, "CQ R1941MB");

        // Five digits are still not a callsign's number.
        let found = Ft8Session::new().decode(&period(CoreMode::Ft8, "CQ R19415MB", 15.0));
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
        let found = Ft8Session::new().decode(&period(CoreMode::Ft8, "CQ EA3/F1UGD/P", 15.0));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].text, "CQ EA3/F1UGD/P");

        let found = Ft4Session::new().decode(&period(CoreMode::Ft4, "CQ EA3/F1UGD/P", 7.5));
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
            let found = ft8.decode(&period(CoreMode::Ft8, "CQ UR3PKI KN29", 15.0));
            assert_eq!(found.len(), 1, "FT8 {depth:?}: {found:?}");
            assert_eq!(found[0].wave, Wave::Fast, "FT8 {depth:?}");

            let mut ft4 = Ft4Session::new();
            ft4.set_fast_depth(depth);
            let found = ft4.decode(&period(CoreMode::Ft4, "CQ UR3PKI KN29", 7.5));
            assert_eq!(found.len(), 1, "FT4 {depth:?}: {found:?}");
            assert_eq!(found[0].wave, Wave::Fast, "FT4 {depth:?}");
        }
    }

    #[test]
    fn a_fast_phase_stopped_at_once_leaves_the_message_to_the_background() {
        let audio = period(CoreMode::Ft8, "CQ UR3PKI KN29", 15.0);
        let mut session = Ft8Session::new();
        let fast = session.decode_fast(&audio, &|| false);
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
        assert!(session.decode_fast(&audio, &|| false).is_empty());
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
