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
/// One that even the look in the list makes out too poorly to be believed: -24 dB.
const FAINTER: i16 = 54;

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

#[expect(
    clippy::expect_used,
    reason = "a helper of the tests, which Clippy does not take for test code: a text that does not encode is a fault of the test"
)]
fn on_air_in(mode: CoreMode, text: &str, amplitude: i16, seed: u64) -> Vec<i16> {
    let tx = encode(mode, text).expect("a message that encodes");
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
fn a_message_sent_again_is_believed_where_the_list_is_not() {
    // At -24 dB the list makes the message out too: it is the nearest of the two hundred, but
    // with more wrong bits than the session takes from the list, where the nearest is always
    // some message. Tried as the message it was, it is borne out by its check bits, which no
    // other message shares.
    let found = heard().decode(12, &on_air(TEXT, FAINTER, 301));
    assert_eq!(texts(&found), [TEXT]);
    assert_eq!((found[0].apriori, found[0].wave), (Some(7), Wave::Fast));
}

#[test]
fn a_message_the_list_does_not_hold_is_found_sent_again() {
    // A directed CQ and a compound callsign: WSJT-X's list is of the messages of two plain
    // callsigns, and reads the first as the pair `CQ DX`.
    for text in ["CQ DX UR3PKI KN29", "K1ABC/P UR3PKI KN29", "CQ PJ4/UR3PKI"] {
        let mut session = Ft8Session::new();
        let found = session.decode(10, &on_air(text, LOUD, 1));
        assert_eq!(texts(&found), [text]);
        let faint = on_air(text, FAINT, 101);
        assert!(Ft8Session::new().decode(12, &faint).is_empty(), "{text}");
        let found = session.decode(12, &faint);
        assert_eq!(texts(&found), [text]);
        assert_eq!(
            (found[0].apriori, found[0].wave),
            (Some(7), Wave::Fast),
            "{text}"
        );
    }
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
    // The station sends something else now, so it is the look for the station that finds it,
    // and not the look for what it sent, which must not take the signal for that: the gain is
    // smaller than FT8's, about a decibel in noise like this one.
    const AT: i16 = 120;
    const NOW: &str = "K1ABC UR3PKI R-10";
    let (mut alone, mut remembered) = (0, 0);
    for seed in 101..111 {
        let weak = on_air_in(CoreMode::Ft4, NOW, AT, seed);
        alone += Ft4Session::new()
            .decode(12, &weak)
            .iter()
            .filter(|d| d.text == NOW)
            .count();

        let mut session = Ft4Session::new();
        let found = session.decode(10, &on_air_in(CoreMode::Ft4, TEXT, 4 * LOUD, seed));
        assert_eq!(texts(&found), [TEXT], "seed {seed}");
        for d in session.decode(12, &weak) {
            assert_eq!(d.text, NOW, "seed {seed}");
            remembered += 1;
        }
    }
    assert!(alone < remembered, "{alone} alone, {remembered} remembered");
}

#[test]
fn ft4_finds_what_a_station_sent_in_its_last_four_cycles_sent_again() {
    // At -19.5 dB a session that heard nothing before reads none of it. One that heard the
    // station eight periods earlier, and only noise since, finds its message in the fast wave,
    // sent again (a7).
    const AT: i16 = 100;
    for seed in 101..106 {
        let faint = on_air_in(CoreMode::Ft4, TEXT, AT, seed);
        let alone = Ft4Session::new().decode(18, &faint);
        assert!(alone.is_empty(), "seed {seed}: {alone:?}");

        let mut session = Ft4Session::new();
        let found = session.decode(10, &on_air_in(CoreMode::Ft4, TEXT, 4 * LOUD, seed));
        assert_eq!(texts(&found), [TEXT], "seed {seed}");
        for period in [12, 14, 16] {
            let found = session.decode(period, &noise_of(90_000, seed + 100 * period as u64));
            assert!(found.is_empty(), "seed {seed}, period {period}: {found:?}");
        }
        let fast = session.decode_fast(18, &faint, &unlimited);
        assert_eq!(texts(&fast), [TEXT], "seed {seed}");
        assert_eq!(fast[0].apriori, Some(7));
    }
}

#[test]
fn ft4_does_not_look_for_a_station_where_another_has_been_heard_since() {
    // The station sends its message again in period 18, faint, where it was heard in period
    // 10. Had another station been heard there in period 12, the repeat does not look for it:
    // the place was taken. What the station itself sent there in period 12 takes nothing.
    const AT: i16 = 100;
    for seed in 101..104 {
        let faint = on_air_in(CoreMode::Ft4, TEXT, AT, seed);
        for (then, sought) in [("CQ DL1XYZ JO62", false), ("K1ABC UR3PKI R-10", true)] {
            let mut session = Ft4Session::new();
            let found = session.decode(10, &on_air_in(CoreMode::Ft4, TEXT, 4 * LOUD, seed));
            assert_eq!(texts(&found), [TEXT], "seed {seed}");
            let found = session.decode(12, &on_air_in(CoreMode::Ft4, then, 4 * LOUD, seed + 1));
            assert_eq!(texts(&found), [then], "seed {seed}");
            for period in [14, 16] {
                let found = session.decode(period, &noise_of(90_000, seed + 100 * period as u64));
                assert!(found.is_empty(), "seed {seed}, period {period}: {found:?}");
            }
            let fast = session.decode_fast(18, &faint, &unlimited);
            let repeated: Vec<&str> = fast
                .iter()
                .filter(|d| d.apriori == Some(7))
                .map(|d| d.text.as_str())
                .collect();
            let expected: &[&str] = if sought { &[TEXT] } else { &[] };
            assert_eq!(repeated, expected, "seed {seed}, {then}: {fast:?}");
        }
    }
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

#[test]
fn a_fast_phase_stopped_by_the_deadline_leaves_the_list_to_the_background() {
    // Another station, 12 dB louder, sends two tones above the one heard a cycle earlier, over
    // six of its eight. The reply deadline stops the fast phase before it has read the louder
    // one, and the list with it. The background phase starts from a full-depth decode, which
    // takes the louder signal out of the audio and then looks in the same list.
    let over = "CQ DL1XYZ JO62";
    let mut audio = on_air(TEXT, FAINT, 101);
    let tx = encode(CoreMode::Ft8, over).unwrap();
    let frame = tx.synthesize_i16(&TxAudio::new(SAMPLE_RATE, 1512.5), LOUD);
    for (a, f) in audio[tx.tx_buffer_start(SAMPLE_RATE)..]
        .iter_mut()
        .zip(&frame)
    {
        *a = a.saturating_add(*f);
    }

    let mut session = heard();
    let fast = session.decode_fast(12, &audio, &|| false);
    assert!(fast.is_empty(), "{fast:?}");
    let mut background = Vec::new();
    assert!(session.decode_background(&unlimited, &mut |d| background.push(d)));
    assert_eq!(texts(&background), [over, TEXT]);
    assert_eq!(background[1].apriori, Some(7));
    assert_eq!(background[1].wave, Wave::Background);
}

#[test]
fn the_list_has_a_time_of_its_own_when_the_candidates_are_stopped() {
    // The candidates are stopped at once, as a slow machine's are before long on a busy band,
    // and the look in the list has its time: the station heard a cycle earlier is found by it,
    // in the fast wave.
    let faint = on_air(TEXT, FAINT, 101);
    let mut session = heard();
    let fast = session.decode_fast_in(12, &faint, &|| false, &unlimited);
    assert_eq!(texts(&fast), [TEXT]);
    assert_eq!((fast[0].apriori, fast[0].wave), (Some(7), Wave::Fast));
    // Stopped by the same word as the candidates, the list is not read, and the background
    // wave reads it.
    let mut session = heard();
    let fast = session.decode_fast(12, &faint, &|| false);
    assert!(fast.is_empty(), "{fast:?}");
    let mut background = Vec::new();
    assert!(session.decode_background(&unlimited, &mut |d| background.push(d)));
    assert_eq!(texts(&background), [TEXT]);
    assert_eq!(
        (background[0].apriori, background[0].wave),
        (Some(7), Wave::Background)
    );
}

#[test]
fn what_the_background_found_is_in_the_list_a_cycle_later() {
    // Period 12 was not decoded, so in 14 the station is found by the search, in the background.
    let mut session = heard();
    let found = session.decode(14, &on_air(TEXT, FAINT, 101));
    assert_eq!(texts(&found), [TEXT]);
    assert_eq!(found[0].apriori, Some(9));
    assert_eq!(found[0].wave, Wave::Background);
    // What the background found is the period's as much as what the fast phase did: a cycle
    // later the station is in the list, and the fast phase finds it.
    let found = session.decode(16, &on_air(TEXT, FAINT, 102));
    assert_eq!(texts(&found), [TEXT]);
    assert_eq!(found[0].apriori, Some(7));
    assert_eq!(found[0].wave, Wave::Fast);
}

#[test]
fn what_the_list_gave_and_was_not_believed_is_looked_for_a_cycle_later() {
    // In period 12 the station sends the next thing, further under the noise: it is not the
    // message of the cycle before, and the look in the list makes it out with more wrong bits
    // than the session accepts, so nothing is shown.
    let next = "K1ABC UR3PKI R-12";
    let mut session = heard();
    let found = session.decode(12, &on_air(next, FAINTER, 329));
    assert!(found.is_empty(), "{found:?}");
    // It is a lead all the same, as every a7 decode is in WSJT-X's table: in period 14 the
    // fast phase looks for the station in the list. Without the lead only the search for the
    // stations heard before finds it there, in the background (a9).
    let found = session.decode(14, &on_air(next, FAINT, 101));
    assert_eq!(texts(&found), [next]);
    assert_eq!(found[0].apriori, Some(7));
    assert_eq!(found[0].wave, Wave::Fast);
}

#[test]
fn a_station_under_one_the_list_gave_is_found_when_the_list_is_read_again() {
    // Two stations of the cycle before send again, both under the noise, one two tones above
    // the other and 2.5 dB louder. The fast phase reads the list in the audio as it is: the
    // louder one is made out, and the other, with the louder one over six of its eight tones,
    // is not. The background takes what was found out of the audio and reads the list once
    // more, and the other station is there.
    let over = "CQ DL1XYZ JO62";
    let both = |under: i16, above: i16, seed: u64| {
        let mut audio = on_air(TEXT, under, seed);
        let tx = encode(CoreMode::Ft8, over).unwrap();
        let frame = tx.synthesize_i16(&TxAudio::new(SAMPLE_RATE, 1512.5), above);
        for (a, f) in audio[tx.tx_buffer_start(SAMPLE_RATE)..]
            .iter_mut()
            .zip(&frame)
        {
            *a = a.saturating_add(*f);
        }
        audio
    };
    for seed in [400, 401, 403] {
        let mut session = Ft8Session::new();
        let first = session.decode(10, &both(LOUD / 2, LOUD, 1));
        assert_eq!(texts(&first), [over, TEXT]);

        let again = both(60, 80, seed);
        let fast = session.decode_fast(12, &again, &unlimited);
        assert_eq!(texts(&fast), [over], "seed {seed}");
        assert_eq!(fast[0].apriori, Some(7), "seed {seed}");
        let mut background = Vec::new();
        assert!(session.decode_background(&unlimited, &mut |d| background.push(d)));
        assert_eq!(texts(&background), [TEXT], "seed {seed}");
        assert_eq!(
            (background[0].apriori, background[0].wave),
            (Some(7), Wave::Background),
            "seed {seed}"
        );

        // The preset that looks for no station heard before does not read the list again.
        let mut session = Ft8Session::new();
        session.decode(10, &both(LOUD / 2, LOUD, 1));
        session.set_preset(Preset::ECONOMY);
        assert_eq!(texts(&session.decode(12, &again)), [over], "seed {seed}");
    }
}

#[test]
fn decoding_a_period_again_leaves_the_list_as_it_was() {
    // Were the decode again to replace the period's list, which the period's own decode made,
    // with what it found away from the station, nothing would be listed for period 12, and
    // the station would be found there only by the search, as a9.
    let mut session = heard();
    for rx in [500.0, 1500.0] {
        let mut again = Vec::new();
        assert!(session.decode_again(rx, &unlimited, &mut |d| again.push(d)));
        assert!(again.is_empty(), "{rx} Hz: {again:?}");
    }
    let found = session.decode(12, &on_air(TEXT, FAINT, 101));
    assert_eq!(texts(&found), [TEXT]);
    assert_eq!(found[0].apriori, Some(7));
}

#[test]
fn a_period_is_decoded_again_around_rx_wherever_the_band_ends() {
    let audio = on_air(TEXT, LOUD, 1);
    let whole = Ft8Session::new().decode(10, &audio);
    let band_ends = || {
        let mut session = Ft8Session::with_band((200.0, 1000.0));
        assert!(session.decode(10, &audio).is_empty());
        assert_eq!(session.period_in_hand(), Some(10));
        session
    };
    let again = |session: &mut Ft8Session, rx: f32| {
        let mut found = Vec::new();
        assert!(session.decode_again(rx, &unlimited, &mut |d| found.push(d)));
        found
    };
    // WSJT-X's 20 Hz either side of Rx; the station's lowest tone is at 1500 Hz.
    assert!(again(&mut band_ends(), 1525.0).is_empty());
    let mut session = band_ends();
    let found = again(&mut session, 1515.0);
    assert_eq!(texts(&found), [TEXT]);
    assert_eq!(found[0].wave, Wave::Background);
    // The SNR the whole band gives it: in 40 Hz of it the decoder alone would give much more.
    assert!(
        (found[0].snr_db - whole[0].snr_db).abs() <= 2.0,
        "{} dB again, {} dB over the band",
        found[0].snr_db,
        whole[0].snr_db
    );
    assert!(again(&mut session, 1515.0).is_empty(), "nothing new");

    // Stopped, it hands on nothing and leaves the period to a decode again that is not.
    let mut session = band_ends();
    let mut found = Vec::new();
    assert!(!session.decode_again(1515.0, &|| false, &mut |d| found.push(d)));
    assert!(found.is_empty());
    assert_eq!(texts(&again(&mut session, 1515.0)), [TEXT]);

    // There is none before the first period, and none after one is discarded.
    let mut session = Ft8Session::new();
    assert_eq!(session.period_in_hand(), None);
    assert!(again(&mut session, 1500.0).is_empty());
    let mut session = band_ends();
    session.discard_period();
    assert_eq!(session.period_in_hand(), None);
    assert!(again(&mut session, 1515.0).is_empty());
}

#[test]
fn decoded_again_a_station_under_a_louder_one_is_found_with_it() {
    // A station at -16 dB sends two tones under one 6 dB louder, over six of its eight, and is
    // not read until the louder signal is out of the audio. Decoded again between the two, the
    // decoder reads the louder one, subtracts it and reads the other, and both come with the
    // report the band gives them. While the report was had by decoding each find once more
    // where it was found, the audio as recorded did not give the weaker one there, and it was
    // left out.
    let over = "CQ DL1XYZ JO62";
    let mut audio = on_air(TEXT, LOUD / 2, 1);
    let tx = encode(CoreMode::Ft8, over).unwrap();
    let frame = tx.synthesize_i16(&TxAudio::new(SAMPLE_RATE, 1512.5), LOUD);
    for (a, f) in audio[tx.tx_buffer_start(SAMPLE_RATE)..]
        .iter_mut()
        .zip(&frame)
    {
        *a = a.saturating_add(*f);
    }
    let whole = Ft8Session::new().decode(10, &audio);
    assert_eq!(texts(&whole), [over, TEXT]);

    // The preset with no pass over the residual: the one decode has both to find.
    let mut session = Ft8Session::with_band((200.0, 1000.0));
    session.set_preset(Preset::ECONOMY);
    assert!(session.decode(10, &audio).is_empty());
    let mut found = Vec::new();
    assert!(session.decode_again(1506.0, &unlimited, &mut |d| found.push(d)));
    assert_eq!(texts(&found), [over, TEXT]);
    for (again, first) in found.iter().zip(&whole) {
        assert!(
            (again.snr_db - first.snr_db).abs() <= 1.0,
            "{}: {} dB again, {} dB over the band",
            again.text,
            again.snr_db,
            first.snr_db
        );
    }
}

#[test]
fn ft4_is_decoded_again_over_its_band_and_as_far_as_rx() {
    // WSJT-X decodes all of FT4's band again; a narrow band around Rx would put the station
    // itself under the noise baseline.
    let audio = on_air_in(CoreMode::Ft4, TEXT, 4 * LOUD, 1);
    let whole = Ft4Session::new().decode(10, &audio);
    // The station is at 1500 Hz: within the band, and 300 Hz past an Rx below or above it.
    for (band, rx, expected) in [
        ((200.0, 3000.0), 700.0, 0),
        ((200.0, 1000.0), 700.0, 0),
        ((200.0, 1000.0), 2000.0, 1),
        ((2000.0, 3000.0), 1700.0, 1),
        ((2000.0, 3000.0), 1950.0, 0),
    ] {
        let mut session = Ft4Session::with_band(band);
        let first = session.decode(10, &audio);
        let mut found = Vec::new();
        assert!(session.decode_again(rx, &unlimited, &mut |d| found.push(d)));
        assert_eq!(
            found.len(),
            expected,
            "{band:?} {rx} Hz: {found:?}, first {first:?}"
        );
        for d in &found {
            assert!(
                (d.snr_db - whole[0].snr_db).abs() <= 2.0,
                "{} dB again, {} dB over the band",
                d.snr_db,
                whole[0].snr_db
            );
        }
    }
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
