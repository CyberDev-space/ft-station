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
//!   one, that pass once more when there is more to subtract, and the ensemble, which decodes
//!   the period again seen a little differently.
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

#![forbid(unsafe_code)]

use std::collections::VecDeque;

pub use mfsk_core::decoder::QsoProgress;
use mfsk_core::decoder::{
    ApMode, Decodable, DecodeParams, Decoder, Depth, FrameState, Ft4Strategy, Ft8Candidate,
    Ft8Strategy, MessageFilter, QsoContext, Row, SlotInput, SlotResult, Station, Tuning,
};
use mfsk_core::engine::frame::{DecodeMethod, DecodeResult};
use mfsk_core::engine::list_repeat::ListRepeat;
use mfsk_core::engine::rx_gain;
use mfsk_core::engine::search_cells::SearchCells;
pub use mfsk_core::ft4::Ft4;
use mfsk_core::ft4::repeat::PASS_ID_REPEAT;
pub use mfsk_core::ft8::Ft8;
use mfsk_core::ft8::list_decode::PASS_ID_A7_REPEAT;
pub use mfsk_core::msg::wsjt77::Wsjt77Fields;
use mfsk_core::msg::wsjt77::{
    Pack77Options, is_valid_callsign, pack28, pack77_message, unpack77_fields,
};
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

/// A station found one cycle earlier and not decoded now has most often sent its message
/// again, and the list of what it could send now is a poor judge of that: the list's best
/// message has to lie 1.3 times nearer the signal than the best of its other two hundred, and
/// a message with a compound or a hashed callsign, or a directed CQ, has no list at all. So
/// the message is first tried as it was (the library's `list_repeat`, a change of the fork; the
/// idea is JTDX's, `lib/ft8sd1.f90`), and the list is read where the audio does not bear it
/// out. The two bounds are for the two figures of the test: how far the signal's bit metrics
/// agree with the 97 check bits of the message, which tell it from every other one, and with
/// its 77 message bits. For a message that was not sent each figure is about a standard normal
/// number, so 3.75 lets a wrong message through about once in ten thousand tries.
///
/// On 806 periods of the operator's recordings it adds 378 messages to 27 543, and 470 to the
/// 26 565 of the fast wave, with no false decode more in the 2418 versions of those periods
/// that hold no signal. Of the 334 new ones on 20 m and 15 m JTDX or WSJT-X has 144 in the same
/// period, and no decode contradicts any of the others.
const FT8_REPEAT: ListRepeat = ListRepeat {
    check: 3.75,
    message: 2.0,
};

/// FT4's decoder has no list, in WSJT-X or in JTDX, but a station sends its message again until
/// it hears what it waits for there too. So a message of the last four cycles that the period
/// has not had, nor anything else from its station, is looked for again as it was, within 3 Hz
/// and 0.1 s of where it was last heard (the library's `repeat` for FT4, a change of the fork;
/// the idea is jtdx_contest's hint memory, `lib/ft4_mod1.f90`), and taken by the test FT8's
/// repeat puts to it ([`FT8_REPEAT`]), with the same bounds, on the metrics of four symbols
/// together.
///
/// On the 2175 periods of the operator's FT4 series it finds 1167 messages more in what is left
/// of the audio once everything found is taken out of it, of which jtdx_contest or WSJT-X has
/// 445 in the same period. 16 other messages a period put to the test there in place of each
/// one, the message with its last 16 bits drawn at random, pass it 6 times in 17 295, so 0.4
/// false decodes are to be expected in that time.
const FT4_REPEAT: ListRepeat = FT8_REPEAT;

/// How near to where a station was heard another one heard later takes its place, Hz: the 3 Hz
/// either way FT4's repeat looks through, as jtdx_contest's hint memory (`ft4hint_find`).
const PLACE_HZ: f32 = 3.0;

/// Where the decode at the best start a candidate's search finds gives nothing, FT4 decodes at
/// the runner-up of its coarse sweep too, a start 48 ms or more from the best one, by belief
/// propagation alone (the library's `second_peak`, a change of the fork; jtdx_contest's second
/// DT peak, `lib/ft4b.f90`, item 57): the weaker of two stations on one carrier.
///
/// On the 2175 periods of the operator's FT4 series it finds 120 messages more, of which
/// jtdx_contest or WSJT-X has 78 in the same period, and 3 fewer, with the same 21 false decodes
/// in the 6525 periods without a signal. jtdx_contest decodes there with the OSD and the
/// a-priori passes too: here those made 5 false decodes more.
const FT4_SECOND_PEAK: bool = true;

/// In how many of the 174 bits a message found with the operator's QSO taken as known (a2 to
/// a6) may disagree with the signal.
const QSO_MAX_ERRORS: u32 = 24;

/// The library's a-priori passes, by what each takes as known (`ApPassMask`, its
/// `msg/ap.rs`): a CQ (WSJT-X's a1), the operator's callsign (a2), the operator's and the
/// partner's (a3), and those two with RRR, 73 or RR73 (a4, a5, a6). RR73 has a pass for each
/// of its two codes, the acknowledgment WSJT-X 3.3 sends and the square RR73 nearly every
/// station sends; the library tries the second wherever the first is allowed ([`BOTH_RR73`]).
const PASS_CQ: u8 = 12;
const PASS_MY_CALL: u8 = 5;
const PASS_PARTNER: u8 = 8;
const PASS_RRR: u8 = 9;
const PASS_73: u8 = 11;
const PASS_RR73: u8 = 10;
const PASS_RR73_SQUARE: u8 = 13;

/// The library's passes of the search for the DX call (its `ApHint::dx_search`, a change of the
/// fork; JTDX's `iaptype` 31, 36 and 35): `CQ DxCall` with the square in DX Grid when there is
/// one, and `??? DxCall RR73` (in both codes) or `??? DxCall 73`, all across the band (a10).
const PASS_CQ_DX: u8 = 7;
const PASS_DX_RR73: u8 = 24;
const PASS_DX_RR73_SQUARE: u8 = 25;
const PASS_DX_73: u8 = 26;

/// RR73 is looked for in both of its codes (the library's `grid_rr73`, a change of the fork):
/// with the QSO taken as known (a6), in the list of what a station heard a cycle earlier may
/// send (a7) and at Rx (a8). The library alone knows the acknowledgment of WSJT-X 3.3,
/// `MAXGRID4 + 3`; WSJT-X up to 3.2, JTDX and the programs on their code send RR73 as the
/// square RR73 (`pack77_1`, `lib/77bit/packjt77.f90`) and take that as known (`mrr73`,
/// `lib/ft8/ft8b.f90`): of 120 RR73 in 91 periods of 20 m, 118.
const BOTH_RR73: bool = true;

/// A late signal is read to the end of what was recorded (the library's `audio_end`, a change
/// of the fork). WSJT-X reads 14.06 s of a period (`NP2=2812`, `lib/ft8/ft8b.f90` and
/// `lib/ft8/sync8d.f90`), where its own audio is sure to have got to, and from 0.18 the
/// library does as well: a signal that starts later than +0.92 s is left without the end of
/// its closing Costas array, though the period is recorded up to the moment it is decoded
/// at, 14.4 s, and a recording may hold all 15 s. Nothing is read past the end of the audio:
/// a symbol that lies half in the zeros after it moves the fine sync of a weak signal.
const TO_THE_END: bool = true;

/// The coarse search scores each of its passes on another figure of the spectrum, as JTDX
/// (`lib/sync8.f90`; the library's `search_cells`, a change of the fork): the magnitude in the
/// first pass of three, the power in the second and `|re| + |im|` in the third, where WSJT-X
/// scores them all on the power.
const SEARCH_CELLS: SearchCells = SearchCells::ByPass;

/// The coarse search counts the nine symbols a plain CQ fixes beside the Costas arrays and keeps
/// the better score, with them or without, as JTDX (`lib/sync8.f90`; the library's `search_cq`,
/// a change of the fork), but on WSJT-X's figure of the noise: with JTDX's own, as with the frame
/// of a spectrum JTDX takes, the search found fewer messages here.
const SEARCH_CQ: bool = true;

/// How far either side of where a signal should start the coarse search looks for it, seconds
/// (the library's `sync_lag`, a change of the fork). WSJT-X looks 2.5 s (`JZ=62`,
/// `lib/ft8/sync8.f90`), and a station whose clock is late by more than that is not found at
/// all; JTDX keeps a signal as late as +3.0 s (`lib/sync8.f90`) but none earlier than -2.0 s.
/// Both sides are heard on the air: in three hours of 40 m on 17 December JTDX logged 24 decodes
/// at +2.5 to +2.8 s, WSJT-X 16 earlier than -2.0 s.
const SYNC_LAG_S: f32 = 3.0;

/// Whether FT8 takes a decode out of the audio at the start, near its DT, where its waveform fits
/// best (the library's `subtract_matched`, a change of the fork), in the library's SIC passes and
/// in the session's own subtractions. A DT lies on the fine sync's 5 ms grid, and a strong signal
/// subtracted there is left far above the noise, over the weaker ones beside it. JTDX moves the
/// start before it subtracts (`lib/ft8b.f90`); WSJT-X does not.
const FT8_SUBTRACT_MATCHED: bool = true;

/// WSJT-X's `ltry_a8` (`lib/decoder.f90`): with a decode this near Rx, Hz, Rx is not looked at
/// for what the partner could send (a8).
const RX_DECODED_HZ: f32 = 3.0;

/// In how many of its 79 symbols the message the look at Rx picks (a8) may disagree with the
/// signal; WSJT-X takes it up to 54 (`nhard`, `lib/ft8/ft8_a8d.f90`). The message is the best of
/// some two hundred the partner could send, and half of its symbols, the sync and the two
/// callsigns, are the same in all of them: a signal of the partner's carries any of them past
/// WSJT-X's limit, whatever it says. What the look gives under that limit for replies that come
/// late (`decode-bench --example ap_qso`: 362 periods of 20 m, 268 of 15 m, 38 of 40 m):
/// - the recordings as they are, the list with the RR73 of WSJT-X 3.3 alone: 29 messages, 7
///   of them not what the partner sent, another report, a roger too many, a report for an
///   RR73; those disagree in 34 to 45 symbols, and 19 of the 22 that are right in no more
///   than 33;
/// - read at the rate the transceiver's sound runs at (`TrueRate`, the engine's `rx.rs`): 47
///   messages, 6 of them wrong, five a report for an RR73, and two of those within this
///   limit, at 28 and 32 symbols;
/// - at that rate with RR73 in both codes ([`BOTH_RR73`]): 47 messages, one of them wrong,
///   another report, at 39 symbols; of the 46 that are right 37 disagree in no more than 33
///   and 43 in no more than 38.
const RX_LIST_MAX_SYMBOLS: u32 = 33;

/// How far from Rx a signal found is taken out of the audio before the look at Rx, Hz. The look
/// takes in 9 Hz below Rx to 53 Hz above it (the library's `ft8/downsample.rs`), and a signal is
/// 50 Hz wide.
const RX_NEIGHBOUR_HZ: f32 = 65.0;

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

/// How long before the reply deadline the search of a fast phase is to be told to stop
/// ([`Session::decode_fast_in`]): the time of what follows the word. The candidates in hand are
/// finished, and then the list is read (a7). On 60 periods of a busy 20 m band, one thread,
/// the two took 17 ms on average and 28 ms at most on a fast core of the machine this was
/// written on, and 27 and 47 ms on a slow one, which is about what the computer at the
/// transceiver has. A list that needs more is stopped by the deadline, and the background
/// wave reads it.
pub const TAIL_TIME: std::time::Duration = std::time::Duration::from_millis(50);

/// WSJT-X's limit for [`Decode::low_confidence`]: `if(qual.lt.0.17) decoded0(37:37)='?'`
/// (`lib/decoder.f90`).
const LOW_QUALITY: f32 = 0.17;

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
    /// `CQ`. 2 to 6, of the QSO told with [`Session::set_qso`]: it is to the operator (2), from
    /// the partner to the operator (3), and that with RRR (4), 73 (5) or RR73 (6). 7: it is one
    /// of those a station heard one cycle earlier could send next, picked by its fit to the
    /// signal and not decoded, so it is wrong more often than the rest; or what the station
    /// sent then, or in FT4 in one of the last four cycles, found sent again. 8: it is one of those
    /// the partner could send to the operator, picked the same way at Rx. 9, a number WSJT-X
    /// does not have: it is from a station heard in one of the last three cycles, looked for
    /// where it was heard with the callsign it called, or its own, taken as known. What that
    /// search finds with nothing taken as known has no number. 10, which WSJT-X has not either:
    /// it is from the station in DX Call, looked for across the band ([`Session::set_dx_search`]),
    /// a `CQ` or the end of its QSO with another station.
    pub apriori: Option<u8>,
    /// WSJT-X's `?` before that number: the message was arrived at with something assumed, and
    /// it fits the signal poorly. The figure is WSJT-X's `qual`, which the library gives with
    /// the decode (`DecodeResult::quality`), and the limit is WSJT-X's 0.17 (`ft8_decoded`
    /// and `ft4_decoded`, `lib/decoder.f90`). WSJT-X keeps a decode so marked from PSK
    /// Reporter (`MainWindow::pskPost`) and tells the programs on UDP of it
    /// (`MainWindow::postDecode`), and does nothing else with the mark: its sequencer
    /// answers such a message as any other. A message from a list (7, 8) is picked and not
    /// decoded, and WSJT-X has constants for those (`lib/ft8_decode.f90`): none of the first
    /// kind is marked, and of the second those the symbols speak for too weakly (`plog`
    /// under -147). FT4's figure is that of the set of soft bits the message was found on,
    /// which is not always the set `jt9` would have found it on.
    pub low_confidence: bool,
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
///
/// The residual has since been decoded a second time when there is more to subtract from it,
/// which those figures lack: on a busy band 0.40 s more for a period of FT8, and under 0.01 s
/// for FT4, for 0.4 % and 0.5 % more messages.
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
        /// The look at Rx for what the partner could send.
        AtRx,
        /// The full-depth decode of the audio as recorded.
        Deep,
        /// The decode of what is left when every message found so far is subtracted.
        Residual,
        /// The look in the list of the cycle before (a7) at what is left when every message
        /// found so far is subtracted.
        List,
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
        (f64::from(hz) * len as f64 / f64::from(SAMPLE_RATE)).round() as i64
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
                let mut x: Vec<Complex<f32>> = audio
                    .iter()
                    .map(|&v| Complex::new(f32::from(v), 0.0))
                    .collect();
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
                let hz = (Self::bins(hz, len) as f64 * f64::from(SAMPLE_RATE) / len as f64) as f32;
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

/// Whether WSJT-X sends `call`, not a standard callsign, in full in a message of its own: its CQ
/// packs as type 2 (a standard callsign with /P) or type 4 (any other of up to eleven
/// characters), not as free text, and the decoder takes it from the air as a callsign. Not one
/// with /R: WSJT-X drops a message with it outside a contest (`ft8b.f90`), and so does the
/// library.
fn sendable(call: &str) -> bool {
    !call.ends_with("/R")
        && pack77_message(&format!("CQ {call}"), &Pack77Options::new()).is_ok_and(|p| {
            p.i3 != 0
                && unpack77_fields(&p.bits, &CallsignHashTable::new())
                    .is_some_and(|cq| cq.is_plausible() && cq.callsigns().any(|c| c == call))
        })
}

/// Whether `s` is a four-character square, as a standard message carries it. `RR73` is the
/// roger, not the square.
fn is_square(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 4
        && (b'A'..=b'R').contains(&b[0])
        && (b'A'..=b'R').contains(&b[1])
        && b[2].is_ascii_digit()
        && b[3].is_ascii_digit()
        && s != "RR73"
}

/// The callsign of the station that sent `found`, when the message gives it in full or as a
/// hash the table knows.
fn sender(found: &DecodeResult, table: &CallsignHashTable) -> Option<String> {
    let call = match unpack77_fields(found.message77(), table)? {
        Wsjt77Fields::Standard { call2, .. } => call2,
        Wsjt77Fields::Nonstandard { call2, .. } => call2?,
        _ => return None,
    };
    let call = call.trim_matches(['<', '>']);
    (call != "...").then(|| call.to_string())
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
    /// Whether WSJT-X's "Enable AP" turns the mode's a-priori decoding off, as FT8's does
    /// (`lft8apon`). FT4's has no such switch: its decoder tries what the QSO allows whenever it
    /// decodes (`ft4_decode.f90` takes no `lapon`).
    #[doc(hidden)]
    const AP_SWITCH: bool;
    /// The library's passes for what the partner sends once it has the report, as WSJT-X's
    /// decoder of the mode tries them (`naptypes`, the rows of the R-report and of the rogers):
    /// a message from the partner whatever it says (a3), and FT8 one that says RRR, 73 or RR73
    /// (a4 to a6), FT4 only RR73.
    #[doc(hidden)]
    const ROGER_PASSES: &'static [u8];
    /// The band [`Session::decode_again`] decodes, Hz, the operator listening at `rx_hz` and the
    /// session searching `band`.
    #[doc(hidden)]
    fn again_band(rx_hz: f32, band: (f32, f32)) -> (f32, f32);
    /// Set `decoder` up for `unit`, taking `hint` as known. With `list`, what was found one
    /// cycle earlier, it also looks, where the mode can, for what those stations may be sending
    /// now (a7). The audio the unit decodes ends at sample `audio_end`, and what follows is
    /// padding.
    #[doc(hidden)]
    fn configure(
        decoder: &mut Decoder<Self>,
        unit: Unit,
        list: Option<Vec<DecodeResult>>,
        hint: ApHint,
        audio_end: usize,
    );
    /// Whether the mode's decoder can look at Rx for what the partner could send (a8), as
    /// WSJT-X's FT8 decoder does and its FT4 decoder does not.
    #[doc(hidden)]
    const AT_RX: bool;
    /// Where the stations of a period are all on the air, seconds from its start: what the
    /// receiver's gain at the start of the period is measured against
    /// ([`Session::set_agc_compensation`]).
    #[doc(hidden)]
    const MIDDLE: (f32, f32);
    /// Look at Rx for what the partner could send, picked by its fit to the signal (a8), with
    /// the callsigns and the square of `hint` and nothing else tried. It cannot be stopped: on
    /// the machine this was written on it takes 0.17 s, whatever the band holds. A mode with no
    /// such decoder finds nothing.
    #[doc(hidden)]
    fn at_rx(decoder: &mut Decoder<Self>, audio: &[i16], hint: ApHint) -> Vec<Row<DecodeResult>>;
    /// Whether the mode's decoder looks in the list of earlier cycles for what their stations
    /// send now: FT8's for what each could send next (a7) or what it sent ([`FT8_REPEAT`]), as
    /// WSJT-X's does, FT4's for what it sent ([`FT4_REPEAT`]), which WSJT-X's does not.
    #[doc(hidden)]
    const LIST: bool;
    /// How many cycles back the list reaches: FT8's a7 the one before, FT4's repeat four, as
    /// jtdx_contest's hint memory (`nft4hintdepth`).
    #[doc(hidden)]
    const LIST_CYCLES: i64;
    /// Whether the mode's decoder can look for DX Call across the band
    /// ([`Session::set_dx_search`]), as JTDX's FT8 decoder does.
    #[doc(hidden)]
    const DX_SEARCH: bool;
    /// Whether the mode's decoder takes as known a DX call that is not a standard one, as
    /// JTDX's FT8 decoder does: one with /P or /R after it, a compound one, a special event's
    /// of seven characters or more.
    #[doc(hidden)]
    const NONSTANDARD: bool;
    /// Look in `list` for what its stations send in `audio`, with no candidate searched or
    /// decoded. The decoder is set up for [`Unit::List`]. The rows, and whether the list was
    /// read to the end, which `keep_going` may stop. A mode with no such decoder finds nothing.
    #[doc(hidden)]
    fn in_list(
        decoder: &mut Decoder<Self>,
        audio: &[i16],
        list: Vec<DecodeResult>,
        keep_going: KeepGoing<'_>,
    ) -> (Vec<Row<DecodeResult>>, bool);
    /// Take the signal of `found` out of `audio`.
    #[doc(hidden)]
    fn subtract(audio: &mut [i16], found: &DecodeResult);
    /// Tell `decoder` the band whose noise its reports are measured against, when that is
    /// another than the one it searches; `None` for the one it searches. For FT8, which is
    /// decoded again in 40 Hz; FT4's band then takes in the session's, and it has nothing to
    /// be told.
    #[doc(hidden)]
    fn noise_band(decoder: &mut Decoder<Self>, band: Option<(f32, f32)>);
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
    const AP_SWITCH: bool = true;
    const AT_RX: bool = true;
    const LIST: bool = true;
    const LIST_CYCLES: i64 = 1;
    const DX_SEARCH: bool = true;
    const NONSTANDARD: bool = true;
    const MIDDLE: (f32, f32) = rx_gain::MIDDLE_FT8;
    const ROGER_PASSES: &'static [u8] = &[PASS_PARTNER, PASS_RRR, PASS_73, PASS_RR73];
    // WSJT-X's own: `ifa=nfqso-20`, `ifb=nfqso+20` when it decodes a period again
    // (`lib/ft8_decode.f90`, `nagain`).
    fn again_band(rx_hz: f32, _: (f32, f32)) -> (f32, f32) {
        ((rx_hz - 20.0).max(0.0), rx_hz + 20.0)
    }

    fn configure(
        decoder: &mut Decoder<Self>,
        unit: Unit,
        list: Option<Vec<DecodeResult>>,
        hint: ApHint,
        audio_end: usize,
    ) {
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
        extras.a7_list = list;
        extras.a7_repeat = Some(FT8_REPEAT);
        extras.grid_rr73 = BOTH_RR73;
        extras.audio_end = TO_THE_END.then_some(audio_end);
        extras.search_cells = SEARCH_CELLS;
        extras.search_cq = SEARCH_CQ;
        extras.sync_lag = Some(SYNC_LAG_S);
        extras.subtract_matched = FT8_SUBTRACT_MATCHED;
        extras.ap_hint = Some(hint);
        extras.filter = MessageFilter::AlsoAccept(also_accept);
    }

    #[expect(
        clippy::expect_used,
        reason = "the strategy is SinglePass, set here: mfsk-core refuses candidates only to SicEarly and a sniper"
    )]
    fn at_rx(decoder: &mut Decoder<Self>, audio: &[i16], hint: ApHint) -> Vec<Row<DecodeResult>> {
        // No candidate and no hypothesis: what is left of the decode is the list at Rx.
        let extras = decoder.extras_mut();
        extras.tuning.strategy = Some(Ft8Strategy::SinglePass);
        extras.a7_list = None;
        extras.ap_hint = Some(hint.with_allow(ApPassMask::NONE));
        let result = decoder.decode_candidates(&SlotInput::i16(audio), &[]);
        decoder.extras_mut().ap_hint = None;
        result
            .expect("a single pass takes the candidates it is given")
            .rows
    }

    fn in_list(
        decoder: &mut Decoder<Self>,
        audio: &[i16],
        list: Vec<DecodeResult>,
        keep_going: KeepGoing<'_>,
    ) -> (Vec<Row<DecodeResult>>, bool) {
        // No candidate, and a hint that names nobody: what is left of the decode is the list.
        let extras = decoder.extras_mut();
        extras.tuning.strategy = Some(Ft8Strategy::SinglePass);
        extras.a7_list = Some(list);
        #[expect(
            clippy::expect_used,
            reason = "the strategy is SinglePass, set above: mfsk-core refuses candidates only to SicEarly and a sniper"
        )]
        let result = decoder
            .decode_candidates(&SlotInput::i16(audio).list_budget(keep_going), &[])
            .expect("a single pass takes the candidates it is given");
        decoder.extras_mut().a7_list = None;
        (result.rows, !result.budget.exhausted)
    }

    fn subtract(audio: &mut [i16], found: &DecodeResult) {
        if FT8_SUBTRACT_MATCHED {
            mfsk_core::ft8::subtract::subtract_signal_lpf_matched(audio, found);
        } else {
            mfsk_core::ft8::subtract::subtract_signal_lpf(audio, found);
        }
    }

    fn noise_band(decoder: &mut Decoder<Self>, band: Option<(f32, f32)>) {
        decoder.extras_mut().baseline_band = band;
    }

    #[expect(
        clippy::expect_used,
        reason = "the strategy is SinglePass, set here: mfsk-core refuses candidates only to SicEarly and a sniper"
    )]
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
    const AP_SWITCH: bool = false;
    const AT_RX: bool = false;
    const LIST: bool = true;
    const LIST_CYCLES: i64 = 4;
    const DX_SEARCH: bool = false;
    const NONSTANDARD: bool = false;
    const MIDDLE: (f32, f32) = rx_gain::MIDDLE_FT4;
    const ROGER_PASSES: &'static [u8] = &[PASS_PARTNER, PASS_RR73];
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

    fn configure(
        decoder: &mut Decoder<Self>,
        unit: Unit,
        list: Option<Vec<DecodeResult>>,
        hint: ApHint,
        _audio_end: usize,
    ) {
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
        extras.grid_rr73 = BOTH_RR73;
        extras.ap_hint = Some(hint);
        extras.filter = MessageFilter::AlsoAccept(also_accept);
        extras.repeat = list.map(|list| (list, FT4_REPEAT));
        extras.second_peak = FT4_SECOND_PEAK;
    }

    fn at_rx(_: &mut Decoder<Self>, _: &[i16], _: ApHint) -> Vec<Row<DecodeResult>> {
        Vec::new()
    }

    fn in_list(
        decoder: &mut Decoder<Self>,
        audio: &[i16],
        list: Vec<DecodeResult>,
        keep_going: KeepGoing<'_>,
    ) -> (Vec<Row<DecodeResult>>, bool) {
        // No candidate: what is left of the decode is the look for the messages of the list.
        let extras = decoder.extras_mut();
        extras.tuning.strategy = Some(Ft4Strategy::SinglePass);
        extras.tuning.max_cand = Some(0);
        extras.repeat = Some((list, FT4_REPEAT));
        let result = decoder.decode(&SlotInput::i16(audio).list_budget(keep_going));
        decoder.extras_mut().repeat = None;
        (result.rows, !result.budget.exhausted)
    }

    fn subtract(audio: &mut [i16], found: &DecodeResult) {
        mfsk_core::ft4::subtract::subtract_signal_lpf(audio, found);
    }

    fn noise_band(_: &mut Decoder<Self>, _: Option<(f32, f32)>) {}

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
    /// The number of the period [`Session::decode_fast`] was last given.
    period: i64,
    /// Its audio.
    audio: Vec<i16>,
    /// What has been found in it, in the order it was found.
    found: Vec<DecodeResult>,
    /// What the look in the list made out in it and the session did not believe
    /// ([`FT8_LIST_MAX_ERRORS`]): shown to nobody, and looked for again a cycle later.
    leads: Vec<DecodeResult>,
    /// What was found in the two periods before it, each with its number, and after it the
    /// period's leads: the list of the period two back is where the stations of this period's
    /// turn to send are looked for (a7).
    lists: VecDeque<(i64, Vec<DecodeResult>)>,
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
    /// WSJT-X's "Enable AP": [`Session::set_ap`].
    ap: bool,
    /// WSJT-X's `lapcqonly`: [`Session::set_cq_only`].
    cq_only: bool,
    /// JTDX's search for the DX call: [`Session::set_dx_search`].
    dx_search: bool,
    /// JTDX's "AGCc": [`Session::set_agc_compensation`].
    agc_compensation: bool,
    /// Where Rx was, and who the partner, when the period was looked at for what the partner
    /// could send (a8): a period is looked at once for each.
    looked_at: Option<(f32, String)>,
    /// A message of the period found in the list (a7) names the partner: WSJT-X's `la8`, with
    /// which Rx is not looked at.
    partner_listed: bool,
    /// How many times Rx has been looked at.
    looks: u64,
    /// How many of `found` the residual lacked when it was last decoded to the end in this
    /// period: lacking as many it is the same audio, and holds nothing more.
    residual_decoded: Option<usize>,
    /// How many times a residual has been decoded to the end.
    residual_decodes: u64,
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
            audio: Vec::new(),
            found: Vec::new(),
            leads: Vec::new(),
            lists: VecDeque::new(),
            queue: VecDeque::new(),
            known: 0,
            residual: Vec::new(),
            subtracted: 0,
            heard: Vec::new(),
            ap: true,
            cq_only: false,
            dx_search: false,
            agc_compensation: false,
            looked_at: None,
            partner_listed: false,
            looks: 0,
            residual_decoded: None,
            residual_decodes: 0,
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

    /// WSJT-X's `nftx`: the Tx frequency in Hz, or `None`, for what is decoded from now on. FT8
    /// tries what names the partner within 50 Hz of it as well as of Rx (`napwid`, `ft8b.f90`).
    pub fn set_tx_freq(&mut self, hz: Option<f32>) {
        self.decoder.params_mut().tx_freq_hz = hz;
    }

    /// What WSJT-X tells its decoder of the QSO before every period, for a-priori decoding: the
    /// operator's callsign and square (`mycall`, `mygrid`), the partner's from DX Call and DX
    /// Grid (`hiscall`, `hisgrid`; empty with none), and where the QSO stands (`nQSOProgress`,
    /// which follows the message that goes out next).
    ///
    /// The decoder then tries the messages the QSO waits for, as WSJT-X's does (`naptypes`,
    /// `ft8b.f90`, `ft4_decode.f90`): one to the operator anywhere in the band (a2), and one from
    /// the partner to the operator, with a report or not, RRR, 73 or RR73 (a3–a6), within 50 Hz
    /// of Rx or Tx. Which of them, the progress says: calling CQ, a reply to it; waiting for a
    /// report, the call and the report; waiting for RR73, the rogers. FT8 also looks at Rx for
    /// every message the partner could send, its square known (a8, `ft8_a8d.f90`). A callsign
    /// the message carries only as a hash is not tried, nor a QSO with no Rx frequency.
    ///
    /// Two things are not WSJT-X's. A CQ (a1) is tried wherever the QSO stands, as it was before
    /// the session was told of one; WSJT-X's rows of a QSO under way leave it out, and with it
    /// the faintest CQs of the period. And the QSO is taken as known where WSJT-X itself
    /// decodes, in the fast phase and in the full-depth decode: the residual, the stations heard
    /// before and the ensemble are further tries at the same audio, and each would be one more
    /// chance for noise to pass for a message of the QSO.
    pub fn set_qso(
        &mut self,
        my_call: &str,
        my_grid: &str,
        dx_call: &str,
        dx_grid: &str,
        progress: QsoProgress,
    ) {
        let params = self.decoder.params_mut();
        params.station = Station::new(my_call, my_grid);
        params.qso = QsoContext::new(dx_call, dx_grid, progress);
    }

    /// WSJT-X's "Enable AP" of FT8 (`lft8apon`): whether the decoder takes anything as known,
    /// for what is decoded from now on; on unless switched off. Off, FT8 tries no a-priori
    /// hypothesis, a CQ (a1) and [`set_qso`](Self::set_qso)'s included, looks for nothing in the
    /// list of what the stations heard a cycle earlier could send now (a7), and the stations heard
    /// in the last cycles are not looked for (a9). FT4's decoder has no such switch in WSJT-X:
    /// there this changes nothing.
    pub fn set_ap(&mut self, on: bool) {
        self.ap = on;
    }

    /// WSJT-X's `lapcqonly`: with `only`, of the QSO told with [`set_qso`](Self::set_qso) nothing
    /// is taken as known but what FT8 looks for at Rx (a8), for what is decoded from now on; a CQ
    /// (a1) still is. WSJT-X sets it when "Enable Tx" has been off, with no transmission and no
    /// "Tune", for 300 s, and never for a recording played back (`MainWindow::decode`): an
    /// operator who only listens is called by nobody. Not set unless told.
    pub fn set_cq_only(&mut self, only: bool) {
        self.cq_only = only;
    }

    /// JTDX's search for the DX call (`lenabledxcsearch`; `iaptype` 31, 35 and 36,
    /// `lib/ft8_mod1.f90:33-60` and `lib/ft8b.f90` of JTDX 2.2.159), for what is decoded from
    /// now on: the operator has a station in DX Call and is not in a QSO with it, "Enable Tx"
    /// off. FT8 then looks across the band for its CQ, with the square in DX Grid when there
    /// is one, and for the end of its QSO with another station, RR73 or 73 (a10). Of the QSO
    /// told with [`set_qso`](Self::set_qso) nothing else is taken as known but the operator's
    /// own callsign (a2), which [`set_cq_only`](Self::set_cq_only) leaves out as well, and
    /// what FT8 looks for at Rx (a8). A DX call that is not a standard callsign is looked for as
    /// WSJT-X sends it ([`Mode::NONSTANDARD`]); one that no message carries in full
    /// (`PJ4/K1ABC/QRP`) is not. Off unless told.
    pub fn set_dx_search(&mut self, on: bool) {
        self.dx_search = on;
    }

    /// JTDX's "AGCc", for the periods decoded from now on; off unless switched on, as in JTDX.
    /// A receiver with its AGC on holds its gain raised from the end of one period's
    /// transmissions until the next one's come up. On the recordings of the operator's
    /// transceiver the first 0.6 s of a period of a busy band stand 10 dB over the rest of it,
    /// and the first symbol of a signal that starts on time lies across the fall. On, the gain
    /// of the start is measured against the middle of the period and the start of the audio
    /// divided by it, before anything of the period is decoded
    /// (`mfsk_core::engine::rx_gain`); what decodes the period again later has the same
    /// audio. A period whose start is as loud as its middle is left as it is, to within what
    /// such a measurement scatters by. FT4's periods are evened out as FT8's are.
    ///
    /// On those recordings it finds 16 771 messages in 362 periods of 20 m where 16 524 are
    /// found without it, and 1321 in 200 periods of FT4 where 1294 are. The reports come out
    /// higher, by 1.6 dB on average there: the noise a report is measured against is that of
    /// the whole period, and the raised start no longer adds to it.
    pub fn set_agc_compensation(&mut self, on: bool) {
        self.agc_compensation = on;
    }

    /// Whether anything is taken as known: "Enable AP", which FT4 does not have.
    fn ap_on(&self) -> bool {
        self.ap || !P::AP_SWITCH
    }

    /// What the decoder takes as known in `unit`.
    fn hint(&self, unit: Unit) -> ApHint {
        if !self.ap_on() {
            return ApHint::off();
        }
        let params = self.decoder.params();
        let (my_call, dx_call) = (&params.station.call, &params.qso.his_call);
        // A callsign a message carries in full, as the library's own hint asks (`apsym`,
        // `ft8b.f90`).
        let standard = |call: &str| !call.is_empty() && pack28(call).is_some();
        // The DX call can be another, taken as WSJT-X sends it (the library's `nonstandard`, a
        // change of the fork; JTDX's `ndxnsaptypes`, `lib/ft8_mod1.f90`): with /P or /R after
        // it in its own field, any other in full in a message of type 4, `CQ PJ4/K1ABC` or
        // `<UR3PKI> PJ4/K1ABC RR73`, and as a hash in a report, `UR3PKI <PJ4/K1ABC> -10`.
        let nonstandard = !standard(dx_call) && P::NONSTANDARD && sendable(dx_call);
        let dx_known = standard(dx_call) || nonstandard;
        let mut passes = vec![PASS_CQ];
        // The library is told how closely the signal has to agree with what a hypothesis of
        // the QSO finds (`fits_the_qso`), and looks past a find that does not, on to the LLR
        // sets and the hypotheses that follow, for one that does. When there is none it hands
        // back the first one, which the session refuses as it did before; the library has
        // subtracted it as before too, and that uncovers what lies under it.
        let mut hint = ApHint::new().with_look_past(QSO_MAX_ERRORS);
        // The QSO is for the decode WSJT-X makes too: the fast phase, and the full-depth decode
        // that stands in for one cut short.
        let fast = matches!(unit, Unit::Fast(_) | Unit::Deep);
        // JTDX's search for the DX call, the operator not in a QSO with it: none of the
        // QSO's messages is waited for (`stophint`, `ft8b.f90`).
        let searching = fast && P::DX_SEARCH && self.dx_search && dx_known;
        if fast && standard(my_call) {
            hint = hint.with_call1(my_call);
            if dx_known {
                hint = hint.with_call2(dx_call).with_nonstandard(nonstandard);
            }
            // The partner's square is not told here: with it the library looks at Rx for the
            // partner (a8) at the end of its decode, which the reply deadline does not stop.
            // The session makes that look once the fast wave is out (`look_at_rx`).
            if !self.cq_only {
                let waited_for: &[u8] = match params.qso.progress {
                    _ if searching => &[PASS_MY_CALL],
                    QsoProgress::Calling => &[PASS_MY_CALL],
                    QsoProgress::Replying | QsoProgress::Report => &[PASS_MY_CALL, PASS_PARTNER],
                    QsoProgress::Signoff => &[PASS_PARTNER, PASS_MY_CALL],
                    // The R-report has gone out, or the rogers.
                    _ => P::ROGER_PASSES,
                };
                passes.extend(
                    waited_for
                        .iter()
                        .filter(|&&pass| pass == PASS_MY_CALL || dx_known),
                );
            }
        }
        if searching {
            // The square is that of the search's CQ alone: as the hint's own, it would make the
            // library look at Rx (a8) at the end of the fast phase too.
            hint = hint
                .with_call2(dx_call)
                .with_nonstandard(nonstandard)
                .with_dx_search(true);
            let grid = params.qso.his_grid.get(..4).map(str::to_ascii_uppercase);
            if let Some(grid) = grid.filter(|g| is_square(g)) {
                hint = hint.with_dx_grid(&grid);
            }
            passes.extend([PASS_CQ_DX, PASS_DX_RR73, PASS_DX_73]);
        }
        hint.with_allow(ApPassMask::only(&passes))
    }

    /// What the look at Rx for the partner (a8) takes as known: both callsigns and the
    /// partner's square, as WSJT-X's needs them (`lib/ft8_decode.f90`: `hiscall` of three
    /// characters, `hisgrid` of four), the partner's a callsign that is not a standard one too
    /// where the hypotheses take it ([`Mode::NONSTANDARD`]). `None` when no such look is made:
    /// a mode without one, "Enable AP" off, no Rx, or a callsign or the square missing. An
    /// operator who only listens does not change it (`lapcqonly` is for the hypotheses of
    /// `ft8b.f90`).
    fn rx_hint(&self) -> Option<(f32, ApHint)> {
        let params = self.decoder.params();
        let (my_call, dx_call) = (&params.station.call, &params.qso.his_call);
        let (dx_grid, rx) = (&params.qso.his_grid, params.rx_freq_hz?);
        let standard = |call: &str| !call.is_empty() && pack28(call).is_some();
        let known = P::AT_RX
            && self.ap_on()
            && standard(my_call)
            && (standard(dx_call) || P::NONSTANDARD && sendable(dx_call))
            && dx_call.len() >= 3
            && dx_grid.len() >= 4;
        let hint = ApHint::new()
            .with_call1(my_call)
            .with_call2(dx_call)
            .with_his_grid(dx_grid);
        known.then_some((rx, hint))
    }

    /// How many times the session has looked at Rx for the partner (a8).
    #[doc(hidden)]
    pub fn looks_at_rx(&self) -> u64 {
        self.looks
    }

    /// How many times the session has decoded what is left of a period to the end.
    #[doc(hidden)]
    pub fn residual_decodes(&self) -> u64 {
        self.residual_decodes
    }

    /// Whether a message the pass `pass` found, with part of the QSO taken as known, is
    /// believed. What is taken as known the signal does not vouch for, and the fewer bits are
    /// left to it the less it says: so what the message adds has to fit the QSO, and the signal
    /// has to agree with the message closely enough.
    fn fits_the_qso(&self, pass: u8, hard_errors: u32, fields: Option<&Wsjt77Fields>) -> bool {
        let exchange = match fields {
            Some(Wsjt77Fields::Standard { exchange, .. }) => exchange.as_str(),
            _ => "",
        };
        let (roger, rest) = match exchange.strip_prefix("R ") {
            Some(rest) => (true, rest),
            None => (false, exchange),
        };
        let square = is_square(rest).then_some(rest);
        match pass {
            // A square with a roger is a contest's exchange, which no caller sends here: half
            // of what noise gives carries it.
            PASS_MY_CALL => hard_errors <= QSO_MAX_ERRORS && !(roger && square.is_some()),
            // The partner's square is the one in DX Grid. The sixteen bits left to the signal
            // are a square, with a roger or without, in 99 of 100 that noise gives.
            PASS_PARTNER => {
                hard_errors <= QSO_MAX_ERRORS
                    && square.is_none_or(|square| {
                        let known = &self.decoder.params().qso.his_grid;
                        !roger
                            && known
                                .get(..4)
                                .is_some_and(|k| k.eq_ignore_ascii_case(square))
                    })
            }
            PASS_RRR | PASS_73 | PASS_RR73 | PASS_RR73_SQUARE => hard_errors <= QSO_MAX_ERRORS,
            // The DX's CQ carries a square, the one in DX Grid when there is one, or nothing.
            PASS_CQ_DX => {
                hard_errors <= QSO_MAX_ERRORS && !roger && (square.is_some() || rest.is_empty())
            }
            // The end of the DX's QSO is sent to a station: the field the search leaves to the
            // signal holds a callsign, not CQ, QRZ or DE.
            PASS_DX_RR73 | PASS_DX_RR73_SQUARE | PASS_DX_73 => {
                let to = match fields {
                    Some(
                        Wsjt77Fields::Standard { call1, .. }
                        | Wsjt77Fields::Nonstandard { call1, .. },
                    ) => call1.as_str(),
                    _ => "",
                };
                hard_errors <= QSO_MAX_ERRORS
                    && !to.is_empty()
                    && !["CQ", "QRZ", "DE"].contains(&to)
                    && !to.starts_with("CQ ")
            }
            _ => true,
        }
    }

    /// Set the decoder up for `unit`: [`Mode::configure`] with what the unit takes as known.
    /// With `listed` the stations found one cycle earlier are looked for in the list of what
    /// each could send now (WSJT-X's a7), and in FT4 what the stations of the last four cycles
    /// sent is looked for sent again ([`FT4_REPEAT`]).
    fn configure(&mut self, unit: Unit, listed: bool) {
        let hint = self.hint(unit);
        // WSJT-X's a7 is a-priori decoding too, and "Enable AP" off leaves it out (`lft8apon`,
        // `lib/ft8_decode.f90`).
        let list = (listed && self.ap_on()).then(|| self.list());
        // Where the audio ends: the zeros after it are what a period decoded before its end
        // is padded with. A member of the ensemble that sees the audio later sees its end
        // later too.
        let mut end = self
            .audio
            .iter()
            .rposition(|&s| s != 0)
            .map_or(0, |i| i + 1);
        if let Unit::Ensemble(member) = unit
            && let View::Delay(samples) = P::ENSEMBLE[member].view
        {
            end = (end + samples).min(self.audio.len());
        }
        P::configure(&mut self.decoder, unit, list, hint, end);
    }

    /// What was found one cycle earlier, in the period two before this one, and for a mode whose
    /// list reaches further ([`Mode::LIST_CYCLES`]) in the cycles before that, the latest first:
    /// all of it, the background phase's finds too, and what the look in the list made out
    /// there without being believed. WSJT-X keeps that list for every decode of the period
    /// (`msg0(:,jseq,0)`, `lib/ft8_decode.f90`), so a decode that stands in for a fast phase cut
    /// short looks in it as that phase did; and it enters every a7 decode in it
    /// (`ft8_a7_save`), so a station that came through too poorly to be believed is still
    /// looked for where it was. A message heard in more than one cycle is looked for where it
    /// was heard last: the library looks for the first of the same message only.
    ///
    /// What another station sent at a place a later cycle heard a station at is left out: the
    /// place has been taken. jtdx_contest leaves out more, everything of a cycle before the
    /// latest that had something there (`ft4hint_find`), and so what the station there sent
    /// before as well, which it may well send again.
    fn list(&self) -> Vec<DecodeResult> {
        let table = self.decoder.state().hash_table();
        let mut list: Vec<DecodeResult> = Vec::new();
        // The stations of the later cycles, and where they were heard.
        let mut stations: Vec<(f32, String)> = Vec::new();
        for cycles in 1..=P::LIST_CYCLES {
            let Some((_, found)) = self
                .lists
                .iter()
                .find(|(period, _)| *period == self.period - 2 * cycles)
            else {
                continue;
            };
            let mut heard = Vec::new();
            for entry in found {
                let call = sender(entry, table);
                let taken = stations.iter().any(|(hz, station)| {
                    (hz - entry.freq_hz).abs() <= PLACE_HZ && call.as_ref() != Some(station)
                });
                if !taken {
                    heard.extend(call.map(|call| (entry.freq_hz, call)));
                    list.push(entry.clone());
                }
            }
            stations.extend(heard);
        }
        list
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
    /// candidates done, and the background phase starts from a full-depth decode. The look in
    /// the list (a7) is stopped by the same word, so a phase stopped here reads no list; a
    /// caller with a deadline to keep gives the list a time of its own with
    /// [`decode_fast_in`](Self::decode_fast_in).
    pub fn decode_fast(
        &mut self,
        period: i64,
        samples: &[i16],
        keep_going: KeepGoing<'_>,
    ) -> Vec<Decode> {
        self.decode_fast_in(period, samples, keep_going, keep_going)
    }

    /// [`decode_fast`](Self::decode_fast) stopped in two steps, which is what keeps it to the
    /// reply deadline. `candidates` is asked while the candidates are decoded, and is to say stop
    /// [`TAIL_TIME`] before the deadline; `keep_going` is the deadline itself, asked while the
    /// list is read (a7), which ends the decode.
    ///
    /// WSJT-X's decoder has no deadline, and the library's lists asked for none: after a fast
    /// phase the deadline had stopped, the candidates in hand were finished and then the whole
    /// list of the cycle before was read, tens of milliseconds past the deadline (rule 3).
    /// Stopped by the same word as the candidates, the list would lose its finds to the
    /// background wave whenever the candidates took all of the time, and a message of the list
    /// finds far more in a millisecond than a candidate at the end of the search does.
    pub fn decode_fast_in(
        &mut self,
        period: i64,
        samples: &[i16],
        candidates: KeepGoing<'_>,
        keep_going: KeepGoing<'_>,
    ) -> Vec<Decode> {
        let mut found = std::mem::take(&mut self.found);
        let leads: Vec<_> = std::mem::take(&mut self.leads)
            .into_iter()
            .filter(|lead| !found.iter().any(|f| f.message77() == lead.message77()))
            .collect();
        found.extend(leads);
        self.lists.push_back((self.period, found));
        self.lists
            .retain(|(p, _)| (period - 2 * P::LIST_CYCLES..period).contains(p));
        self.period = period;
        self.audio.clear();
        self.audio.extend_from_slice(samples);
        if self.agc_compensation {
            rx_gain::level_start(&mut self.audio, P::MIDDLE);
        }
        self.subtracted = 0;
        self.residual_decoded = None;
        self.looked_at = None;
        self.partner_listed = false;
        self.heard
            .retain(|h| (period - MEMORY_PERIODS..period).contains(&h.period));

        // The stations heard a cycle earlier are looked for in the list by the full-depth decode
        // of the audio as recorded: this phase when it is that deep, and the background's first
        // unit when it is not or when the reply deadline cut it short.
        let unit = Unit::Fast(self.fast);
        self.configure(unit, self.fast == FastDepth::Deep);
        let result = self.decoder.decode(
            &SlotInput::i16(&self.audio)
                .budget(candidates)
                .list_budget(keep_going),
        );
        let mut decodes = Vec::new();
        self.keep_new(result.rows, unit, &mut |d| decodes.push(d));

        self.queue.clear();
        // WSJT-X's decode of a period ends with the look at Rx for the partner (a8). It cannot
        // be stopped, so it is not for the reply deadline to wait on: it comes first once the
        // fast wave is out.
        if P::AT_RX {
            self.queue.push_back(Unit::AtRx);
        }
        // A fast phase that ran to the end at full depth has done the background's first unit.
        if self.fast != FastDepth::Deep || result.budget.exhausted {
            self.queue.push_back(Unit::Deep);
        }
        if self.preset.residual {
            self.queue.push_back(Unit::Residual);
        }
        // The list is read once more in what is left. The decode that read it first looked for
        // each of its stations in the audio less what the search had found, with what the list
        // itself gave still in it. A station of the cycle before that lies under one of those,
        // or under a signal the residual gave, is made out now, and is then not searched for
        // as a station heard.
        if P::LIST && self.preset.heard && self.ap_on() {
            self.queue.push_back(Unit::List);
        }
        if self.preset.heard && self.ap_on() {
            self.queue.push_back(Unit::Heard);
        }
        // What is left is decoded once more when those have found more to subtract: the two
        // passes are JTDX's second and third decoding cycles (`lib/ft8_decode.f90`, `npass` 6
        // and 9), whose passes 4 to 9 search what its first three left. JTDX takes the audio
        // of a cycle half a sample earlier or later, the mean of each two neighbouring
        // samples. That is not done: in 296 periods of the recordings it brought 4 messages
        // more, and 2 more false decodes in the versions of those periods that hold no signal.
        if self.preset.residual {
            self.queue.push_back(Unit::Residual);
        }
        // And the list once more after that decode, in what is left of it: a station of the
        // cycle before may lie under what the search for the stations heard found, or under
        // what the residual gave the second time.
        if P::LIST && self.preset.heard && self.ap_on() {
            self.queue.push_back(Unit::List);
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
        (!self.audio.is_empty()).then_some(self.period)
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
            self.configure(unit, false);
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
            // The report is measured against the noise of the session's band and this one
            // together, as the period's own decode measures its reports. In 40 Hz the signal
            // looked for is most of what the decoder's noise baseline is fitted to, and the
            // report came out tens of decibels off, up to +56 dB on the recordings; WSJT-X
            // takes another estimate when it decodes again (`xsnr` for `xsnr2`,
            // `lib/ft8/ft8b.f90`, `nagain`), on another scale. The decoder's own check of a
            // doubtful decode (`nsync`, -25 dB) judges by the same report.
            P::noise_band(
                &mut self.decoder,
                Some((band.0.min(near.0), band.1.max(near.1))),
            );
            let result = self
                .decoder
                .decode(&SlotInput::i16(audio).budget(keep_going));
            P::noise_band(&mut self.decoder, None);
            self.decoder.params_mut().band_hz = band;
            self.keep_new(result.rows, unit, on_decode);
            if result.budget.exhausted {
                return false;
            }
        }
        // WSJT-X's a8 runs when a period is decoded again too: here if Rx or the partner is
        // another than the period was looked at for.
        if keep_going() {
            self.look_at_rx(on_decode);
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
        self.leads.clear();
        self.lists.clear();
        self.queue.clear();
        self.heard.clear();
    }

    /// One background unit. `false` when `keep_going` stopped it.
    fn run(
        &mut self,
        unit: Unit,
        keep_going: KeepGoing<'_>,
        on_decode: &mut dyn FnMut(Decode),
    ) -> bool {
        // A full-depth decode in the background is there because the fast phase was not one, or
        // was stopped: it looks in the list too, and after a stopped phase finds there what
        // that phase, with less of the band taken out of the audio, did not.
        if unit == Unit::AtRx {
            self.look_at_rx(on_decode);
            return true;
        }
        self.configure(unit, unit == Unit::Deep);
        let result = match unit {
            #[expect(
                clippy::unreachable,
                reason = "AtRx has returned above, and the background's queue holds no unit of the fast phase"
            )]
            Unit::Fast(_) | Unit::AtRx => unreachable!("not a decode of the background"),
            // The list is read within the background's time too: it gives way to the next
            // period's decode as the candidates do.
            Unit::Deep => self.decoder.decode(
                &SlotInput::i16(&self.audio)
                    .budget(keep_going)
                    .list_budget(keep_going),
            ),
            Unit::Residual => {
                if !self.subtract_known(keep_going) {
                    return false;
                }
                // Nothing was found since this audio was decoded.
                if self.residual_decoded == Some(self.subtracted) {
                    return true;
                }
                let result = self
                    .decoder
                    .decode(&SlotInput::i16(&self.residual).budget(keep_going));
                if !result.budget.exhausted {
                    self.residual_decoded = Some(self.subtracted);
                    self.residual_decodes += 1;
                }
                result
            }
            Unit::List => return self.look_in_list(keep_going, on_decode),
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
                let seen: &[i16] = if let View::Part(from, to) = view {
                    let width = band.1 - band.0;
                    self.decoder.params_mut().band_hz =
                        (band.0 + from * width, band.0 + to * width);
                    audio
                } else {
                    moved = view.of(audio);
                    &moved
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

    /// Read the list of the cycle before once more (a7), or in FT4 of the last four cycles, in
    /// the residual. The library looks for every station of the list it has not itself decoded
    /// in the period, and here it decodes nothing itself: the stations the period has had are
    /// taken out of the list first, with the messages it has had. `false` when `keep_going`
    /// stopped it.
    fn look_in_list(
        &mut self,
        keep_going: KeepGoing<'_>,
        on_decode: &mut dyn FnMut(Decode),
    ) -> bool {
        if !self.subtract_known(keep_going) {
            return false;
        }
        // What the period had when the unit's turn came, and not what the unit itself found
        // before it was stopped: started again it reads the same list.
        let table = self.decoder.state().hash_table();
        let had = &self.found[..self.known];
        let senders: Vec<String> = had.iter().filter_map(|f| sender(f, table)).collect();
        let list: Vec<DecodeResult> = self
            .list()
            .into_iter()
            .filter(|entry| {
                !had.iter().any(|f| f.message77() == entry.message77())
                    && sender(entry, table).is_none_or(|call| !senders.contains(&call))
            })
            .collect();
        if list.is_empty() {
            return true;
        }
        let (rows, done) = P::in_list(&mut self.decoder, &self.residual, list, keep_going);
        self.keep_new(rows, Unit::List, on_decode);
        done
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

    /// WSJT-X's a8 (`ft8_a8d`, called from `lib/ft8_decode.f90`): once the search is over, Rx
    /// is looked at for what the partner could send, the message picked by its fit to the
    /// signal. As in WSJT-X, not when the period has a decode within 3 Hz of Rx (`ltry_a8`,
    /// `lib/decoder.f90`) or one found in the list that names the partner (`la8`). A message
    /// from the partner that fits the QSO and was not believed, the signal agreeing with it in
    /// too few bits, is no decode: the look has it too, by what was missing.
    ///
    /// The library makes this look itself at the end of its decode, on what is left of the
    /// audio, whatever was decoded at Rx, and the reply deadline does not stop it: the fast
    /// phase would overrun by the 0.17 s it takes. The session makes it instead, as the
    /// background's first unit, with what was found beside Rx taken out of the audio first.
    /// What it finds reaches the operator that much after the fast wave, as WSJT-X's a8 follows
    /// the rest of its decode. A period is looked at once for an Rx and a partner.
    fn look_at_rx(&mut self, on_decode: &mut dyn FnMut(Decode)) {
        let Some((rx, hint)) = self.rx_hint() else {
            return;
        };
        let partner = self.decoder.params().qso.his_call.clone();
        let looked = self
            .looked_at
            .as_ref()
            .is_some_and(|(at, who)| *at == rx && *who == partner);
        let decoded = |f: &DecodeResult| (f.freq_hz - rx).abs() < RX_DECODED_HZ;
        if looked || self.partner_listed || self.found.iter().any(decoded) {
            return;
        }
        let mut audio = self.audio.clone();
        for found in &self.found {
            if (found.freq_hz - rx).abs() <= RX_NEIGHBOUR_HZ {
                P::subtract(&mut audio, found);
            }
        }
        let rows = P::at_rx(&mut self.decoder, &audio, hint);
        self.looked_at = Some((rx, partner));
        self.looks += 1;
        self.keep_new(rows, Unit::AtRx, on_decode);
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
                // A message found sent again has passed the library's own test of it
                // ([`FT8_REPEAT`], [`FT4_REPEAT`]), which is not a count of errors.
                (Some(DecodeMethod::ListA7), _)
                    if [PASS_ID_A7_REPEAT, PASS_ID_REPEAT].contains(&row.native.pass) =>
                {
                    u32::MAX
                }
                (Some(DecodeMethod::ListA7), _) => FT8_LIST_MAX_ERRORS,
                (Some(DecodeMethod::ListA8), _) => RX_LIST_MAX_SYMBOLS,
                (_, Unit::Ensemble(_)) => P::ENSEMBLE_MAX_ERRORS,
                _ => u32::MAX,
            };
            if row.native.hard_errors > limit {
                // A message the list gave and the audio bears out too poorly to be shown is a
                // lead: the station may come through a cycle later.
                if method == Some(DecodeMethod::ListA7)
                    && !self
                        .leads
                        .iter()
                        .any(|lead| lead.message77() == row.native.message77())
                {
                    self.leads.push(row.native);
                }
                continue;
            }
            let table = self.decoder.state().hash_table();
            let fields = unpack77_fields(row.native.message77(), table);
            if matches!(method, Some(DecodeMethod::Ap { .. }))
                && unit != Unit::Heard
                && !self.fits_the_qso(row.native.pass, row.native.hard_errors, fields.as_ref())
            {
                continue;
            }
            self.heard
                .extend(Heard::of(self.period, &row.native, table));
            let apriori = match method {
                Some(DecodeMethod::Ap { .. }) if unit == Unit::Heard => Some(9),
                // The library numbers what was taken as known only for the hypotheses it
                // makes of the QSO itself. The session's are the same ones, under the same
                // passes.
                Some(DecodeMethod::Ap { .. }) => match row.native.pass {
                    PASS_CQ => Some(1),
                    PASS_MY_CALL => Some(2),
                    PASS_PARTNER => Some(3),
                    PASS_RRR => Some(4),
                    PASS_73 => Some(5),
                    PASS_RR73 | PASS_RR73_SQUARE => Some(6),
                    // JTDX's search for the DX call; WSJT-X has no number for it.
                    PASS_CQ_DX | PASS_DX_RR73 | PASS_DX_RR73_SQUARE | PASS_DX_73 => Some(10),
                    _ => None,
                },
                Some(DecodeMethod::ListA7) => Some(7),
                Some(DecodeMethod::ListA8) => Some(8),
                _ => None,
            };
            // `nap.ne.0 .and. qual.lt.0.17`.
            let low_confidence =
                apriori.is_some() && row.native.quality.is_some_and(|q| q < LOW_QUALITY);
            self.found.push(row.native);
            let d = row.decoded;
            let partner = &self.decoder.params().qso.his_call;
            self.partner_listed |= method == Some(DecodeMethod::ListA7)
                && !partner.is_empty()
                && d.text.contains(partner.as_str());
            on_decode(Decode {
                freq_hz: d.freq_hz,
                dt_sec: d.dt_sec,
                snr_db: d.snr_db,
                text: d.text,
                fields,
                wave,
                apriori,
                low_confidence,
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
            for bit in &mut payload {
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

    /// The passes `hint` allows, in the order of their numbers.
    fn passes(hint: &ApHint) -> Vec<u8> {
        (0..32).filter(|&pass| hint.allow.allows(pass)).collect()
    }

    /// A session of an operator at 1500 Hz with DX Call and DX Grid filled in.
    fn told<P: Mode>(progress: QsoProgress) -> Session<P> {
        let mut session = Session::<P>::new();
        session.set_rx_freq(Some(1500.0));
        session.set_qso("UR3PKI", "KO21", "W9XYZ", "EN52", progress);
        session
    }

    #[test]
    fn what_is_taken_as_known_follows_the_qso_as_in_wsjtx() {
        use QsoProgress::*;
        // WSJT-X's `naptypes` (`ft8b.f90`, `ft4_decode.f90`) in the library's pass numbers: 12
        // is a1, 5 a2, 8 a3, 9 a4, 11 a5, 10 a6. A CQ is tried in every row, which WSJT-X's
        // rows of a QSO under way leave out.
        let fast = Unit::Fast(FastDepth::Deep);
        for (progress, ft8, ft4) in [
            (Calling, &[5, 12][..], &[5, 12][..]),
            (Replying, &[5, 8, 12], &[5, 8, 12]),
            (Report, &[5, 8, 12], &[5, 8, 12]),
            (RogerReport, &[8, 9, 10, 11, 12], &[8, 10, 12]),
            (Rogers, &[8, 9, 10, 11, 12], &[8, 10, 12]),
            (Signoff, &[5, 8, 12], &[5, 8, 12]),
        ] {
            assert_eq!(
                passes(&told::<Ft8>(progress).hint(fast)),
                ft8,
                "{progress:?}"
            );
            assert_eq!(
                passes(&told::<Ft4>(progress).hint(fast)),
                ft4,
                "{progress:?}"
            );
        }
        // With no DX Call there is no partner to take as known.
        let mut nobody = told::<Ft8>(RogerReport);
        nobody.set_qso("UR3PKI", "KO21", "", "", RogerReport);
        assert_eq!(passes(&nobody.hint(fast)), [12]);
        nobody.set_qso("UR3PKI", "KO21", "", "", Replying);
        assert_eq!(passes(&nobody.hint(fast)), [5, 12]);
        // A DX call that is not a standard one is taken as known as WSJT-X sends it; the
        // operator's own has to be a standard one.
        let mut compound = told::<Ft8>(Replying);
        compound.set_qso("UR3PKI", "KO21", "PJ4/W9XYZ", "", Replying);
        assert_eq!(passes(&compound.hint(fast)), [5, 8, 12]);
        compound.set_qso("UR3PKI/P", "KO21", "W9XYZ", "EN52", Replying);
        let hint = compound.hint(fast);
        assert_eq!(passes(&hint), [12]);
        assert_eq!((hint.call1, hint.call2, hint.his_grid), (None, None, None));
    }

    #[test]
    fn the_qso_is_told_to_the_decode_wsjtx_makes() {
        let session = told::<Ft8>(QsoProgress::RogerReport);
        for unit in [Unit::Fast(FastDepth::Quick), Unit::Deep] {
            let hint = session.hint(unit);
            assert_eq!(passes(&hint), [8, 9, 10, 11, 12], "{unit:?}");
            assert_eq!(
                (hint.call1.as_deref(), hint.call2.as_deref()),
                (Some("UR3PKI"), Some("W9XYZ")),
                "{unit:?}"
            );
            // The library is not told the square: with it it would look at Rx itself, at the
            // end of its decode and whatever the time.
            assert_eq!(hint.his_grid, None, "{unit:?}");
        }
        // What the background adds to WSJT-X's decode takes only a CQ as known, as it did
        // before the session was told of any QSO.
        for unit in [Unit::Residual, Unit::Heard, Unit::Ensemble(0)] {
            let hint = session.hint(unit);
            assert_eq!(passes(&hint), [12], "{unit:?}");
            assert_eq!(
                (hint.call1, hint.call2, hint.his_grid),
                (None, None, None),
                "{unit:?}"
            );
        }
        // The callsigns and the square are what the session's look at Rx (a8) is told.
        let (rx, at_rx) = session.rx_hint().unwrap();
        assert_eq!(rx, 1500.0);
        assert_eq!(
            (
                at_rx.call1.as_deref(),
                at_rx.call2.as_deref(),
                at_rx.his_grid.as_deref()
            ),
            (Some("UR3PKI"), Some("W9XYZ"), Some("EN52"))
        );
    }

    #[test]
    fn rx_is_looked_at_with_both_callsigns_the_square_and_rx_known() {
        let looks = |session: &Session<Ft8>| session.rx_hint().is_some();
        let mut session = told::<Ft8>(QsoProgress::RogerReport);
        assert!(looks(&session));
        // WSJT-X's a8 wants `hisgrid` of four characters and `hiscall` of three
        // (`lib/ft8_decode.f90`).
        for (dx_call, dx_grid, looked) in [
            ("W9XYZ", "", false),
            ("W9XYZ", "EN", false),
            ("W9XYZ", "EN52ab", true),
            ("", "EN52", false),
            // One that is not a standard callsign too, as WSJT-X 3.3's a8 takes it.
            ("PJ4/W9XYZ", "EN52", true),
            ("W9XYZ/R", "EN52", false),
        ] {
            session.set_qso("UR3PKI", "KO21", dx_call, dx_grid, QsoProgress::RogerReport);
            assert_eq!(looks(&session), looked, "{dx_call} {dx_grid}");
        }
        session.set_qso("", "KO21", "W9XYZ", "EN52", QsoProgress::RogerReport);
        assert!(!looks(&session));
        // There is no place to look at without Rx.
        let mut session = told::<Ft8>(QsoProgress::RogerReport);
        session.set_rx_freq(None);
        assert!(!looks(&session));
        // WSJT-X's FT4 decoder has no a8.
        assert!(told::<Ft4>(QsoProgress::RogerReport).rx_hint().is_none());
    }

    #[test]
    fn an_operator_who_only_listens_has_a_cq_and_rx_taken_as_known() {
        // WSJT-X's `lapcqonly`: a1 alone, and a8, which it does not turn off.
        let fast = Unit::Fast(FastDepth::Deep);
        for mut session in [
            told::<Ft8>(QsoProgress::RogerReport),
            told(QsoProgress::Calling),
        ] {
            session.set_cq_only(true);
            let hint = session.hint(fast);
            assert_eq!(passes(&hint), [12]);
            assert_eq!(
                (hint.call1.as_deref(), hint.call2.as_deref()),
                (Some("UR3PKI"), Some("W9XYZ"))
            );
            assert!(session.rx_hint().is_some());
        }
        // FT4's decoder is told the same (`ft4_decode.f90`, `lapcqonly`).
        let mut ft4 = told::<Ft4>(QsoProgress::RogerReport);
        ft4.set_cq_only(true);
        assert_eq!(passes(&ft4.hint(fast)), [12]);
    }

    /// JTDX's search for the DX call (`iaptype` 31, 35, 36): the CQ of the station in DX Call,
    /// with the square in DX Grid, and the end of its QSO with another station, in WSJT-X's
    /// decode; of the QSO nothing is waited for but the operator's own callsign, which an
    /// operator who only listens leaves out too, and the look at Rx (a8).
    #[test]
    fn the_dx_call_is_looked_for_while_the_operator_waits() {
        let fast = Unit::Fast(FastDepth::Deep);
        for (progress, cq_only, looked) in [
            (QsoProgress::Replying, false, vec![5, 7, 12, 24, 26]),
            (QsoProgress::RogerReport, false, vec![5, 7, 12, 24, 26]),
            (QsoProgress::Replying, true, vec![7, 12, 24, 26]),
        ] {
            let mut session = told::<Ft8>(progress);
            session.set_cq_only(cq_only);
            session.set_dx_search(true);
            for unit in [fast, Unit::Deep] {
                let hint = session.hint(unit);
                assert_eq!(passes(&hint), looked, "{progress:?} {cq_only} {unit:?}");
                assert!(hint.dx_search);
                assert_eq!(
                    (hint.call2.as_deref(), hint.dx_grid.as_deref()),
                    (Some("W9XYZ"), Some("EN52"))
                );
                // The library is still not told a square of the hint's own: the look at Rx
                // stays the session's, once the fast wave is out.
                assert_eq!(
                    (hint.grid.as_deref(), hint.his_grid.as_deref()),
                    (None, None)
                );
            }
            for unit in [Unit::Residual, Unit::Heard, Unit::Ensemble(0)] {
                let hint = session.hint(unit);
                assert_eq!(passes(&hint), [12], "{unit:?}");
                assert!(!hint.dx_search, "{unit:?}");
            }
            assert!(session.rx_hint().is_some());
        }
        let mut session = told::<Ft8>(QsoProgress::Replying);
        session.set_dx_search(true);
        // The square of six characters, as WSJT-X writes it; with none the CQ is looked for
        // with any.
        session.set_qso("UR3PKI", "KO21", "W9XYZ", "en52ab", QsoProgress::Replying);
        assert_eq!(session.hint(fast).dx_grid.as_deref(), Some("EN52"));
        session.set_qso("UR3PKI", "KO21", "W9XYZ", "", QsoProgress::Replying);
        assert_eq!(session.hint(fast).dx_grid, None);
        assert!(session.hint(fast).dx_search);
        // A DX call that is not a standard one is looked for as WSJT-X sends it.
        session.set_qso("UR3PKI", "KO21", "PJ4/W9XYZ", "FK52", QsoProgress::Replying);
        let hint = session.hint(fast);
        assert!(hint.dx_search && hint.nonstandard);
        assert_eq!(hint.call2.as_deref(), Some("PJ4/W9XYZ"));
        // A callsign no message carries in full is not.
        session.set_qso("UR3PKI", "KO21", "PJ4/W9XYZ/QRP", "", QsoProgress::Replying);
        assert!(!session.hint(fast).dx_search);
        // Nor by FT4's decoder, which has no such search.
        let mut ft4 = told::<Ft4>(QsoProgress::Replying);
        ft4.set_dx_search(true);
        assert!(!ft4.hint(fast).dx_search);
        // Nor with "Enable AP" off.
        let mut off = told::<Ft8>(QsoProgress::Replying);
        off.set_dx_search(true);
        off.set_ap(false);
        assert!(passes(&off.hint(fast)).is_empty());
    }

    /// A DX call that is not a standard one is taken as known as WSJT-X sends it, in every
    /// hypothesis of the QSO with it and in the look at Rx, by FT8's decoder alone; a text that
    /// is no callsign, one no message carries in full, or one with /R, is not.
    #[test]
    fn a_dx_call_that_is_not_a_standard_one_is_taken_as_known_too() {
        let fast = Unit::Fast(FastDepth::Deep);
        for dx in ["EM35UARL", "PJ4/W9XYZ", "W9XYZ/P", "W9XYZ/QRP"] {
            for progress in [QsoProgress::Replying, QsoProgress::RogerReport] {
                let mut session = told::<Ft8>(progress);
                session.set_qso("UR3PKI", "KO21", dx, "EN52", progress);
                let hint = session.hint(fast);
                assert_eq!(
                    (
                        hint.call1.as_deref(),
                        hint.call2.as_deref(),
                        hint.nonstandard
                    ),
                    (Some("UR3PKI"), Some(dx), true),
                    "{dx} {progress:?}"
                );
                let mut standard = told::<Ft8>(progress);
                standard.set_qso("UR3PKI", "KO21", "W9XYZ", "EN52", progress);
                assert_eq!(passes(&hint), passes(&standard.hint(fast)), "{dx}");
                assert!(!standard.hint(fast).nonstandard);
                let (_, at_rx) = session.rx_hint().expect("the look at Rx");
                assert_eq!(at_rx.call2.as_deref(), Some(dx));
            }
        }
        for dx in [
            "W9XYZ/R",
            "PJ4/W9XYZ/QRP",
            "HELLO",
            "W9XYZ/ABCDEFGH",
            "<...>",
        ] {
            let mut session = told::<Ft8>(QsoProgress::Replying);
            session.set_qso("UR3PKI", "KO21", dx, "EN52", QsoProgress::Replying);
            let hint = session.hint(fast);
            assert_eq!(hint.call2, None, "{dx}");
            assert_eq!(passes(&hint), [5, 12], "{dx}");
            assert!(session.rx_hint().is_none(), "{dx}");
        }
        let mut ft4 = told::<Ft4>(QsoProgress::RogerReport);
        ft4.set_qso("UR3PKI", "KO21", "EM35UARL", "", QsoProgress::RogerReport);
        assert_eq!(ft4.hint(fast).call2, None);
    }

    /// What the search finds names the DX call where it was taken as known: a CQ has a square
    /// or none, and the end of a QSO goes to a station.
    #[test]
    fn what_the_search_finds_has_to_be_a_cq_or_the_end_of_a_qso() {
        let session = told::<Ft8>(QsoProgress::Replying);
        let message = |call1: &str, exchange: &str| Wsjt77Fields::Standard {
            call1: call1.into(),
            call2: "W9XYZ".into(),
            exchange: exchange.into(),
        };
        let fits = |pass, errors, call1: &str, exchange: &str| {
            session.fits_the_qso(pass, errors, Some(&message(call1, exchange)))
        };
        for (exchange, believed) in [
            ("EN52", true),
            ("JO31", true),
            ("", true),
            ("-12", false),
            ("R-12", false),
            ("R EN52", false),
            ("RR73", false),
            ("73", false),
        ] {
            assert_eq!(fits(PASS_CQ_DX, 20, "CQ", exchange), believed, "{exchange}");
        }
        assert!(!fits(PASS_CQ_DX, QSO_MAX_ERRORS + 1, "CQ", "EN52"));
        for pass in [PASS_DX_RR73, PASS_DX_RR73_SQUARE, PASS_DX_73] {
            assert!(fits(pass, QSO_MAX_ERRORS, "JA1XYZ", "RR73"), "{pass}");
            assert!(fits(pass, 20, "<...>", "RR73"), "{pass}");
            assert!(!fits(pass, QSO_MAX_ERRORS + 1, "JA1XYZ", "RR73"), "{pass}");
            for to in ["CQ", "QRZ", "DE", "CQ DX", "CQ 290"] {
                assert!(!fits(pass, 20, to, "RR73"), "{pass} {to}");
            }
        }
        // A message of type 4, from a DX call that is not a standard one.
        let type4 = |call1: &str, exchange| Wsjt77Fields::Nonstandard {
            call1: call1.into(),
            call2: Some("PJ4/W9XYZ".into()),
            exchange,
        };
        assert!(session.fits_the_qso(PASS_CQ_DX, 20, Some(&type4("CQ", ""))));
        for pass in [PASS_DX_RR73, PASS_DX_73] {
            assert!(session.fits_the_qso(pass, 20, Some(&type4("<...>", "RR73"))));
            assert!(session.fits_the_qso(pass, 20, Some(&type4("<JA1XYZ>", "73"))));
            assert!(!session.fits_the_qso(pass, 20, Some(&type4("CQ", "RR73"))));
        }
    }

    #[test]
    fn enable_ap_off_takes_nothing_as_known_in_ft8_alone() {
        let fast = Unit::Fast(FastDepth::Deep);
        let mut ft8 = told::<Ft8>(QsoProgress::RogerReport);
        ft8.set_ap(false);
        for unit in [fast, Unit::Deep, Unit::Residual, Unit::Ensemble(0)] {
            let hint = ft8.hint(unit);
            assert!(passes(&hint).is_empty(), "{unit:?}");
            assert_eq!(
                (hint.call1, hint.call2, hint.his_grid),
                (None, None, None),
                "{unit:?}"
            );
        }
        assert!(ft8.rx_hint().is_none());
        let mut ft4 = told::<Ft4>(QsoProgress::RogerReport);
        ft4.set_ap(false);
        assert_eq!(passes(&ft4.hint(fast)), [8, 10, 12]);
    }

    #[test]
    fn what_is_found_with_the_qso_known_has_to_fit_it() {
        let message = |exchange: &str| Wsjt77Fields::Standard {
            call1: "UR3PKI".into(),
            call2: "W9XYZ".into(),
            exchange: exchange.into(),
        };
        // DX Grid is EN52.
        let session = told::<Ft8>(QsoProgress::Report);
        let fits = |pass, errors, exchange: &str| {
            session.fits_the_qso(pass, errors, Some(&message(exchange)))
        };
        // The signal has to agree with what was not taken as known.
        for pass in [PASS_MY_CALL, PASS_PARTNER, PASS_RRR, PASS_73, PASS_RR73] {
            assert!(fits(pass, QSO_MAX_ERRORS, "RR73"), "{pass}");
            assert!(!fits(pass, QSO_MAX_ERRORS + 1, "RR73"), "{pass}");
        }
        // A CQ taken as known is believed as the library believes it.
        assert!(fits(PASS_CQ, 35, "EN52"));
        // Anyone calls from any square, and nobody with a roger and a square.
        for (exchange, believed) in [
            ("JO31", true),
            ("-12", true),
            ("R-12", true),
            ("", true),
            ("R JO31", false),
        ] {
            assert_eq!(fits(PASS_MY_CALL, 20, exchange), believed, "{exchange}");
        }
        // The partner's square is the one in DX Grid.
        for (exchange, believed) in [
            ("EN52", true),
            ("-12", true),
            ("R-12", true),
            ("RRR", true),
            ("RR73", true),
            ("73", true),
            ("", true),
            ("EN53", false),
            ("R EN52", false),
        ] {
            assert_eq!(fits(PASS_PARTNER, 20, exchange), believed, "{exchange}");
        }
        // Six characters of DX Grid name the same square; with none, no square is the partner's.
        let mut session = told::<Ft8>(QsoProgress::Report);
        session.set_qso("UR3PKI", "KO21", "W9XYZ", "en52ab", QsoProgress::Report);
        assert!(session.fits_the_qso(PASS_PARTNER, 20, Some(&message("EN52"))));
        session.set_qso("UR3PKI", "KO21", "W9XYZ", "", QsoProgress::Report);
        assert!(!session.fits_the_qso(PASS_PARTNER, 20, Some(&message("EN52"))));
        assert!(session.fits_the_qso(PASS_PARTNER, 20, Some(&message("-12"))));
    }

    #[test]
    fn a_session_can_move_to_another_thread() {
        fn is_send<T: Send>() {}
        is_send::<Ft8Session>();
        is_send::<Ft4Session>();
    }
}
