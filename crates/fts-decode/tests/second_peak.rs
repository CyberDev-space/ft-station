// SPDX-License-Identifier: GPL-3.0-only
//! FT4's second DT peak (jtdx_contest's, `lib/ft4b.f90`, item 57): of two places on one carrier
//! where a station's sync lies, a session reads the weaker one when the stronger one holds nothing
//! to read.
//!
//! The signals are synthetic, in noise that is the same on every machine.

use fts_decode::{Decode, Ft4Session, SAMPLE_RATE};
use mfsk_core::engine::tx::{dt0_buffer_start, synth_lead_samples, synthesize};
use mfsk_core::ft4::Ft4;
use mfsk_core::prelude::{Mode as CoreMode, encode};
use mfsk_core::{FrameLayout, ModulationParams};

/// What the weaker station sends.
const TEXT: &str = "CQ K1ABC FN42";

/// 7.5 s of Gaussian noise, 1000 RMS, the same for a seed on every machine, with each
/// `(frame, dt_sec)` of `frames` added.
fn on_air(frames: &[(&[f32], f32)], seed: u64) -> Vec<i16> {
    let mut state = seed;
    let mut uniform = move || {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u64 << 24) as f32
    };
    // The sum of twelve uniform numbers less six has unit variance.
    let mut audio: Vec<f32> = (0..90_000)
        .map(|_| ((0..12).map(|_| uniform()).sum::<f32>() - 6.0) * 1000.0)
        .collect();
    for &(frame, dt_sec) in frames {
        let start = dt0_buffer_start::<Ft4>(SAMPLE_RATE) + (dt_sec * SAMPLE_RATE as f32) as usize;
        for (a, f) in audio[start..].iter_mut().zip(frame) {
            *a += f;
        }
    }
    audio.iter().map(|&a| a as i16).collect()
}

/// The frame of `text` at 1500 Hz, at `snr_db` in 2500 Hz as WSJT-X gives it.
#[expect(
    clippy::expect_used,
    reason = "a helper of the tests, which Clippy does not take for test code: a text that does not encode is a fault of the test"
)]
fn frame(text: &str, snr_db: f32) -> Vec<f32> {
    // 2500 / 6000 of the noise's power is in 2500 Hz.
    let amplitude = 1000.0 * (2.0 * 10f32.powf(snr_db / 10.0) * 2500.0 / 6000.0).sqrt();
    let tx = encode(CoreMode::Ft4, text).expect("a message that encodes");
    let tones = tx.tones().to_vec();
    synthesize::<Ft4>(&tones, SAMPLE_RATE, 1500.0, amplitude)
}

/// `frame` with its data symbols silent: the sync of a station that holds nothing to read, such
/// as what a subtraction that missed leaves of one.
fn sync_only(mut frame: Vec<f32>) -> Vec<f32> {
    let (lead, nsps) = (synth_lead_samples::<Ft4>(SAMPLE_RATE), Ft4::NSPS as usize);
    for k in 0..Ft4::N_SYMBOLS as usize {
        let sync = Ft4::SYNC_MODE.blocks().iter().any(|b| {
            (b.start_symbol as usize..b.start_symbol as usize + b.pattern.len()).contains(&k)
        });
        if !sync {
            frame[lead + k * nsps..lead + (k + 1) * nsps].fill(0.0);
        }
    }
    frame
}

fn texts(decodes: &[Decode]) -> Vec<&str> {
    decodes.iter().map(|d| d.text.as_str()).collect()
}

#[test]
fn the_weaker_of_two_stations_on_one_carrier_is_read() {
    // The sync of a station 2 dB above another on the same carrier, which starts 0.5 s after
    // it, with nothing to read in it: the best place of the search is its start, where nothing
    // decodes, and the runner-up of the search is where the other station starts. The library
    // reads nothing there without its second peak (its `second_peak_tests`).
    let weak = frame(TEXT, -8.0);
    let decoy = sync_only(frame("CQ W9XYZ EN37", -6.0));
    for seed in 1..=10 {
        let alone = Ft4Session::new().decode(10, &on_air(&[(&weak, 0.5)], seed));
        assert_eq!(texts(&alone), [TEXT], "seed {seed}");
        let nothing = Ft4Session::new().decode(10, &on_air(&[(&decoy, 0.0)], seed));
        assert!(nothing.is_empty(), "seed {seed}: {nothing:?}");

        let both = on_air(&[(&decoy, 0.0), (&weak, 0.5)], seed);
        let found = Ft4Session::new().decode(10, &both);
        assert_eq!(texts(&found), [TEXT], "seed {seed}");
    }
}
