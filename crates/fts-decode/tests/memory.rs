// SPDX-License-Identifier: GPL-3.0-only
//! What a session remembers from one period to the next: a station heard in the last cycles is
//! looked for again under the noise, and only there, then and for as long as it was heard.
//!
//! The signals are synthetic, one station at 1500 Hz in noise that is the same on every machine,
//! except in the last test, which takes a busy band from the air.

use std::sync::atomic::{AtomicUsize, Ordering};

use fts_decode::{Decode, FastDepth, Ft4Session, Ft8Session, Preset, SAMPLE_RATE, Wave, unlimited};
use mfsk_core::prelude::{Mode as CoreMode, TxAudio, encode};

/// What the station sends.
const TEXT: &str = "K1ABC UR3PKI KN29";
/// The amplitude of a signal the decoder reads with nothing assumed: -10 dB in 2500 Hz.
const LOUD: i16 = 300;
/// One it does not: -22 dB.
const FAINT: i16 = 70;

/// Gaussian noise, 1000 RMS, the same for a seed on every machine: a period of FT8.
fn noise(seed: u64) -> Vec<i16> {
    noise_of(15 * SAMPLE_RATE as usize, seed)
}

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

/// A period of FT8 noise with `text` sent in it at `amplitude`.
fn on_air(text: &str, amplitude: i16, seed: u64) -> Vec<i16> {
    on_air_in(CoreMode::Ft8, text, amplitude, seed)
}

fn on_air_in(mode: CoreMode, text: &str, amplitude: i16, seed: u64) -> Vec<i16> {
    let tx = encode(mode, text).unwrap();
    let frame = tx.synthesize_i16(&TxAudio::new(SAMPLE_RATE, 1500.0), amplitude);
    // 15 s and 7.5 s.
    let samples = if mode == CoreMode::Ft8 {
        180_000
    } else {
        90_000
    };
    let mut audio = noise_of(samples, seed);
    let start = tx.tx_buffer_start(SAMPLE_RATE);
    for (a, f) in audio[start..].iter_mut().zip(&frame) {
        *a = a.saturating_add(*f);
    }
    audio
}

/// A session that heard the station in period 10.
fn heard() -> Ft8Session {
    let mut session = Ft8Session::new();
    let found = session.decode(10, &on_air(TEXT, LOUD, 1));
    assert_eq!(texts(&found), [TEXT]);
    assert_eq!(found[0].apriori, None);
    session
}

fn texts(decodes: &[Decode]) -> Vec<&str> {
    decodes.iter().map(|d| d.text.as_str()).collect()
}

#[test]
fn a_station_heard_a_cycle_earlier_is_found_again_under_the_noise() {
    for seed in 101..106 {
        let faint = on_air(TEXT, FAINT, seed);
        assert!(
            Ft8Session::new().decode(12, &faint).is_empty(),
            "seed {seed}: the signal is not under the noise"
        );

        let found = heard().decode(12, &faint);
        assert_eq!(texts(&found), [TEXT], "seed {seed}");
        assert_eq!(found[0].apriori, Some(7), "seed {seed}");
        assert_eq!(found[0].wave, Wave::Fast, "seed {seed}");
        assert!((found[0].freq_hz - 1500.0).abs() < 1.0, "{found:?}");
    }
}

#[test]
fn it_is_found_saying_the_next_thing_too() {
    // The report that follows the locator in a QSO.
    let next = "K1ABC UR3PKI R-12";
    let found = heard().decode(12, &on_air(next, FAINT, 101));
    assert_eq!(texts(&found), [next]);
    assert_eq!(found[0].apriori, Some(7));
}

#[test]
fn it_is_looked_for_in_its_turn_for_three_cycles() {
    let faint = on_air(TEXT, FAINT, 101);
    // The next period is the other stations' turn to send.
    assert!(heard().decode(11, &faint).is_empty());
    // After a cycle that was not decoded, such as one the station transmitted in, it is looked
    // for where it was heard, with the callsign it called known.
    for period in [14, 16] {
        let found = heard().decode(period, &faint);
        assert_eq!(texts(&found), [TEXT], "period {period}");
        assert_eq!(found[0].apriori, Some(9), "period {period}");
        assert_eq!(found[0].wave, Wave::Background, "period {period}");
    }
    // Four cycles on it is forgotten.
    assert!(heard().decode(18, &faint).is_empty());
}

#[test]
fn a_discarded_period_takes_what_was_heard_with_it() {
    let mut session = heard();
    session.discard_period();
    assert!(session.decode(12, &on_air(TEXT, FAINT, 101)).is_empty());
}

#[test]
fn nothing_is_found_where_the_station_no_longer_sends() {
    for seed in 201..221 {
        let mut session = heard();
        session.set_preset(Preset::MAXIMUM);
        for period in [12, 14, 16] {
            let found = session.decode(period, &noise(seed + 100 * period as u64));
            assert!(found.is_empty(), "seed {seed}, period {period}: {found:?}");
        }
    }
}

#[test]
fn another_station_on_its_frequency_is_not_taken_for_it() {
    // One that sends in step with the station heard, too faint to read as a rule: its tones
    // are as good as any to be taken for one of the messages looked for.
    for seed in 301..311 {
        for d in heard().decode(12, &on_air("CQ DL1XYZ JO62", FAINT, seed)) {
            assert_eq!(d.text, "CQ DL1XYZ JO62", "seed {seed}");
        }
    }
}

#[test]
fn ft4_looks_for_a_station_heard_before_too() {
    // FT4 has no list, and the gain is smaller: about a decibel in noise like this one.
    const AT: i16 = 120;
    let (mut alone, mut remembered) = (0, 0);
    for seed in 101..111 {
        let weak = on_air_in(CoreMode::Ft4, TEXT, AT, seed);
        alone += Ft4Session::new()
            .decode(12, &weak)
            .iter()
            .filter(|d| d.text == TEXT)
            .count();

        let mut session = Ft4Session::new();
        let found = session.decode(10, &on_air_in(CoreMode::Ft4, TEXT, 4 * LOUD, seed));
        assert_eq!(texts(&found), [TEXT], "seed {seed}");
        for d in session.decode(12, &weak) {
            assert_eq!(d.text, TEXT, "seed {seed}");
            remembered += 1;
        }
    }
    assert!(alone < remembered, "{alone} alone, {remembered} remembered");
}

#[test]
fn with_a_shallow_fast_phase_it_is_found_in_the_background() {
    let mut session = heard();
    session.set_fast_depth(FastDepth::Quick);
    let fast = session.decode_fast(12, &on_air(TEXT, FAINT, 101), &unlimited);
    assert!(fast.is_empty(), "{fast:?}");
    let mut background = Vec::new();
    assert!(session.decode_background(&unlimited, &mut |d| background.push(d)));
    assert_eq!(texts(&background), [TEXT]);
    assert_eq!(background[0].apriori, Some(7));
    assert_eq!(background[0].wave, Wave::Background);
}

/// Period `n` of a busy band, 38 periods of one receiver.
fn busy(n: usize) -> Vec<i16> {
    let path = format!(
        "{}/../../testdata/ft8/ft8_lib/20m_busy/test_{n:02}.wav",
        env!("CARGO_MANIFEST_DIR")
    );
    hound::WavReader::open(&path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .samples::<i16>()
        .map(Result::unwrap)
        .collect()
}

/// A session that has heard three cycles of one sequence of the busy band. They are decoded with
/// the fast phase alone, which is quicker and remembers as much for what this test needs.
fn heard_on_the_air() -> Ft8Session {
    let mut session = Ft8Session::new();
    session.set_preset(Preset::ECONOMY);
    for n in [14, 16, 18] {
        session.decode(n as i64, &busy(n));
    }
    session.set_preset(Preset::RECOMMENDED);
    session
}

/// The text, the wave and the mark of each decode, a hashed callsign reduced to `<>`.
fn plain(decodes: &[Decode]) -> Vec<(String, Wave, Option<u8>)> {
    decodes
        .iter()
        .map(|d| {
            let mut text = d.text.clone();
            if let (Some(a), Some(b)) = (text.find('<'), text.find('>')) {
                text.replace_range(a + 1..b, "");
            }
            (text, d.wave, d.apriori)
        })
        .collect()
}

#[test]
fn stopping_the_search_for_stations_heard_before_leaves_the_session_whole() {
    // OR7EG called CQ in the three cycles before, and now answers RX3ASQ at -24 dB, under
    // what the decoder reads with nothing assumed.
    let audio = busy(20);
    let stop_after = |polls: usize| {
        let asked = AtomicUsize::new(0);
        move || asked.fetch_add(1, Ordering::Relaxed) < polls
    };

    let mut session = heard_on_the_air();
    let mut whole = session.decode_fast(20, &audio, &unlimited);
    let asked = AtomicUsize::new(0);
    let counting = || {
        asked.fetch_add(1, Ordering::Relaxed);
        true
    };
    assert!(session.decode_background(&counting, &mut |d| whole.push(d)));
    let questions = asked.load(Ordering::Relaxed);
    assert!(
        whole
            .iter()
            .any(|d| d.text == "RX3ASQ OR7EG -07" && d.apriori == Some(9)),
        "{whole:?}"
    );
    let whole = plain(&whole);

    // The search is the last unit of the preset: these stops fall in it.
    for polls in [questions - 1, questions - 10, questions - 40] {
        let mut session = heard_on_the_air();
        let mut found = session.decode_fast(20, &audio, &unlimited);
        let done = session.decode_background(&stop_after(polls), &mut |d| found.push(d));
        assert!(!done, "{polls} of {questions} questions did not stop it");
        assert!(session.decode_background(&unlimited, &mut |d| found.push(d)));
        assert_eq!(plain(&found), whole, "resumed after {polls} of {questions}");
    }
}
