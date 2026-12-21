// SPDX-License-Identifier: GPL-3.0-only
//! JTDX's "AGCc": a receiver's AGC holds its gain raised over the start of a period, and the
//! session, told to, evens the start out before it decodes the period.
//!
//! The signals are synthetic: eight stations in noise that is the same on every machine, with
//! the gain of a receiver put on the audio by hand.

use fts_decode::{Ft4Session, Ft8Session, SAMPLE_RATE};
use mfsk_core::encoder::{EncodeOptions, encode_with};
use mfsk_core::engine::rx_gain;
use mfsk_core::prelude::{Mode as CoreMode, TxAudio};

fn noise_of(samples: usize, seed: u64) -> Vec<i16> {
    let mut state = seed;
    let mut uniform = move || {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u64 << 24) as f32
    };
    // The sum of twelve uniform numbers less six has unit variance.
    (0..samples)
        .map(|_| (((0..12).map(|_| uniform()).sum::<f32>() - 6.0) * 1000.0) as i16)
        .collect()
}

const STATIONS: [(&str, f32); 8] = [
    ("CQ K1ABC FN42", 420.0),
    ("CQ W9XYZ EN52", 760.0),
    ("CQ DL1ABC JO62", 1090.0),
    ("CQ G4ABC IO91", 1410.0),
    ("CQ JA1ABC PM95", 1750.0),
    ("CQ VK2ABC QF56", 2080.0),
    ("CQ PY2ABC GG66", 2400.0),
    ("CQ ZS6ABC KG33", 2730.0),
];

/// A period of `mode` as the station has it when it decodes: the eight stations in noise, each
/// at `amplitude` and on time, and nothing after the moment of WSJT-X's decode (14.4 s of FT8's
/// 15, 6.048 s of FT4's 7.5).
#[expect(
    clippy::expect_used,
    reason = "a helper of the tests, which Clippy does not take for test code: a text that does not encode is a fault of the test"
)]
fn on_air(mode: CoreMode, amplitude: i16, seed: u64) -> Vec<i16> {
    let (samples, heard) = if mode == CoreMode::Ft8 {
        (180_000, 172_800)
    } else {
        (90_000, 72_576)
    };
    let mut audio = noise_of(samples, seed);
    for (text, hz) in STATIONS {
        let tx = encode_with(mode, text, &EncodeOptions::new()).expect("a message that encodes");
        let frame = tx.synthesize_i16(&TxAudio::new(SAMPLE_RATE, hz), amplitude);
        let start = tx.tx_buffer_start(SAMPLE_RATE);
        for (a, f) in audio[start..].iter_mut().zip(&frame) {
            *a = a.saturating_add(*f);
        }
    }
    audio[heard..].fill(0);
    audio
}

/// The gain of a receiver whose AGC held `db` over the pause between two periods and lets it
/// go between 0.64 s and 0.88 s, when the stations of the period come up: what the recordings
/// of a transceiver with its AGC on show at the start of every period of a busy band.
fn raised(audio: &[i16], db: f32) -> Vec<i16> {
    let mut audio = audio.to_vec();
    for (i, s) in audio.iter_mut().enumerate().take(10_560) {
        let left = ((10_560 - i) as f32 / 2_880.0).min(1.0);
        let v = f32::from(*s) * 10f32.powf(db * left / 20.0);
        *s = v.round().clamp(-32_768.0, 32_767.0) as i16;
    }
    audio
}

/// The amplitude of a signal at -21 dB in 2500 Hz, where FT8 is decoded more often than not.
const WEAK: i16 = 80;

#[test]
fn a_raised_start_costs_weak_signals_and_the_switch_gives_them_back() {
    let (mut level, mut lost, mut evened) = (0, 0, 0);
    for seed in 1..=5 {
        let flat = on_air(CoreMode::Ft8, WEAK, seed);
        let up = raised(&flat, 12.0);
        let a = Ft8Session::new().decode(12, &flat).len();
        // Off unless switched on: the period is decoded as the receiver gave it.
        let b = Ft8Session::new().decode(12, &up).len();
        let mut session = Ft8Session::new();
        session.set_agc_compensation(true);
        let c = session.decode(12, &up).len();
        assert!(b <= c, "seed {seed}: {b} as it is, {c} evened out");
        level += a;
        lost += b;
        evened += c;
    }
    // Measured: 30 of the 40 messages with the gain level, 21 with the start 12 dB up, 31 with
    // that evened out.
    assert!(
        lost + 5 <= evened,
        "{lost} as it is, {evened} evened out, {level} with the gain level"
    );
    assert!(
        level <= evened + 3,
        "{evened} evened out, {level} with the gain level"
    );
}

/// The switch is the library's levelling with the middle of the mode's period, done once before
/// anything of the period is decoded: the session decodes what a session without the switch
/// decodes of the audio levelled by hand.
#[test]
fn the_start_is_evened_out_as_the_library_measures_it_in_both_modes() {
    let flat = on_air(CoreMode::Ft8, 110, 21);
    let up = raised(&flat, 12.0);
    let mut by_hand = up.clone();
    rx_gain::level_start(&mut by_hand, rx_gain::MIDDLE_FT8).expect("a whole period");
    assert_ne!(by_hand, up);
    let mut session = Ft8Session::new();
    session.set_agc_compensation(true);
    let evened = session.decode(12, &up);
    assert_eq!(evened.len(), 8);
    assert_eq!(evened, Ft8Session::new().decode(12, &by_hand));
    assert_ne!(evened, Ft8Session::new().decode(12, &up));
    // Switched off again, the next period is decoded as it is.
    session.set_agc_compensation(false);
    assert_eq!(session.decode(14, &up), {
        let mut plain = Ft8Session::new();
        plain.decode(12, &by_hand);
        plain.decode(14, &up)
    });

    // FT4's period is too short for FT8's middle: it has its own.
    let flat = on_air(CoreMode::Ft4, 200, 22);
    let up = raised(&flat, 12.0);
    assert!(rx_gain::start_gain_db(&up, rx_gain::MIDDLE_FT8).is_none());
    let mut by_hand = up.clone();
    rx_gain::level_start(&mut by_hand, rx_gain::MIDDLE_FT4).expect("FT4's period");
    assert_ne!(by_hand, up);
    let mut session = Ft4Session::new();
    session.set_agc_compensation(true);
    let evened = session.decode(12, &up);
    assert_eq!(evened.len(), 8);
    assert_eq!(evened, Ft4Session::new().decode(12, &by_hand));
    assert_ne!(evened, Ft4Session::new().decode(12, &up));
}
