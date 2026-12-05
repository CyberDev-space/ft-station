// SPDX-License-Identifier: GPL-3.0-only
//! What a session is told of the QSO, and WSJT-X's "Enable AP": the partner's reply is found
//! under the noise near Rx, as WSJT-X finds it, and with AP off nothing is taken as known.
//!
//! The signals are synthetic, one station at 1500 Hz in noise that is the same on every machine.

use std::sync::atomic::{AtomicUsize, Ordering};

use fts_decode::{
    Decode, Ft4, Ft4Session, Ft8, Ft8Session, QsoProgress, SAMPLE_RATE, Session, Wave, unlimited,
};
use mfsk_core::engine::tx::{message_to_tones, synthesize_i16, tx_buffer_start};
use mfsk_core::msg::wsjt77::pack77;
use mfsk_core::prelude::{Mode as CoreMode, TxAudio, encode};

/// What the partner sends: the RR73 the operator's R-report waits for.
const RR73: &str = "UR3PKI W9XYZ RR73";
/// The amplitude of a signal the decoder does not read with nothing assumed: -22 dB in
/// 2500 Hz.
const FAINT: i16 = 70;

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

/// A period of `mode` in noise with `text` sent in it at 1500 Hz and `amplitude`.
fn on_air(mode: CoreMode, text: &str, amplitude: i16, seed: u64) -> Vec<i16> {
    let tx = encode(mode, text).unwrap();
    let frame = tx.synthesize_i16(&TxAudio::new(SAMPLE_RATE, 1500.0), amplitude);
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

/// A period in noise with the partner's RR73 in it at 1500 Hz as nearly every station sends
/// it: WSJT-X up to 3.2 and the programs that follow it pack RR73 as the square RR73, and the
/// library's own encoder as the acknowledgment WSJT-X 3.3 sends.
fn rr73_as_a_square<P>(samples: usize, amplitude: i16, seed: u64) -> Vec<i16>
where
    P: mfsk_core::engine::Protocol + mfsk_core::engine::tx::FskWaveform,
{
    let mut message = pack77("UR3PKI", "W9XYZ", "RR73").unwrap();
    // The square RR73 is 32373 of the fifteen bits a square takes.
    for (i, bit) in message[59..74].iter_mut().enumerate() {
        *bit = (32373 >> (14 - i) & 1) as u8;
    }
    let tones = message_to_tones::<P>(&message);
    let frame = synthesize_i16::<P>(&tones, SAMPLE_RATE, 1500.0, amplitude);
    let mut audio = noise_of(samples, seed);
    let start = tx_buffer_start::<P>(SAMPLE_RATE);
    for (a, f) in audio[start..].iter_mut().zip(&frame) {
        *a = a.saturating_add(*f);
    }
    audio
}

fn texts(decodes: &[Decode]) -> Vec<&str> {
    decodes.iter().map(|d| d.text.as_str()).collect()
}

/// A session that knows the QSO: UR3PKI's R-report has gone to W9XYZ, who is at Rx.
fn in_qso<P: fts_decode::Mode>() -> Session<P> {
    let mut session = Session::<P>::new();
    session.set_rx_freq(Some(1500.0));
    session.set_tx_freq(Some(1200.0));
    session.set_qso("UR3PKI", "KO21", "W9XYZ", "EN52", QsoProgress::RogerReport);
    session
}

/// The amplitude of an FT4 signal the decoder does not read with nothing assumed: -19 dB.
const FAINT_FT4: i16 = 100;

#[test]
fn the_partners_rr73_is_found_under_the_noise_with_the_qso_known() {
    let (mut in_time, mut at_rx, mut without_square) = (0, 0, 0);
    for seed in 101..111 {
        let faint = on_air(CoreMode::Ft8, RR73, FAINT, seed);
        assert!(
            Ft8Session::new().decode(12, &faint).is_empty(),
            "seed {seed}: the signal is not under the noise"
        );
        // Read with all of it taken as known (a6), it is found before the reply deadline. Where
        // the signal agrees with that in too few bits it is picked at Rx from what the partner
        // could send (a8), the first thing once the fast wave is out, and believed when the
        // signal agrees with the pick in enough of its symbols.
        let mut session = in_qso::<Ft8>();
        let fast = session.decode_fast(12, &faint, &unlimited);
        let mut late = Vec::new();
        session.decode_background(&unlimited, &mut |d| late.push(d));
        let found = |d: &Decode| (d.text.clone(), d.apriori, d.wave);
        match (&fast[..], &late[..]) {
            ([d], []) => {
                assert_eq!(found(d), (RR73.into(), Some(6), Wave::Fast), "seed {seed}");
                in_time += 1;
            }
            ([], [d]) => {
                assert_eq!(
                    found(d),
                    (RR73.into(), Some(8), Wave::Background),
                    "seed {seed}"
                );
                at_rx += 1;
            }
            ([], []) => (),
            _ => panic!("seed {seed}: {fast:?}, then {late:?}"),
        }

        // With no DX Grid there is no list at Rx, and what the signal agrees with too little is
        // not believed.
        let mut session = in_qso::<Ft8>();
        session.set_qso("UR3PKI", "KO21", "W9XYZ", "", QsoProgress::RogerReport);
        let found = session.decode_fast(12, &faint, &unlimited);
        if let [d] = &found[..] {
            assert_eq!((d.text.as_str(), d.apriori), (RR73, Some(6)), "seed {seed}");
            without_square += 1;
        } else {
            assert!(found.is_empty(), "seed {seed}: {found:?}");
        }
    }
    // Five of ten at -22 dB, as the decoder stands, and two more at Rx.
    assert!(without_square >= 4, "{without_square}");
    assert_eq!(in_time, without_square);
    assert!(at_rx >= 1, "{at_rx}");
}

/// Nearly every RR73 on the air is the square: of 120 in 91 periods of 20 m, 118. The library
/// takes as known the RR73 of WSJT-X 3.3 (a6), so the square is found with the two callsigns
/// known and the rest left to the signal (a3).
#[test]
fn rr73_sent_as_the_square_is_found_with_the_callsigns_known() {
    let (mut ft8, mut ft4) = (0, 0);
    for seed in 101..111 {
        let faint = rr73_as_a_square::<Ft8>(180_000, FAINT, seed);
        assert!(
            Ft8Session::new().decode(12, &faint).is_empty(),
            "seed {seed}: the signal is not under the noise"
        );
        // No DX Grid, so no list at Rx: what is found is found by the fast wave.
        let mut session = in_qso::<Ft8>();
        session.set_qso("UR3PKI", "KO21", "W9XYZ", "", QsoProgress::RogerReport);
        let found = session.decode_fast(12, &faint, &unlimited);
        if let [d] = &found[..] {
            assert_eq!((d.text.as_str(), d.apriori), (RR73, Some(3)), "seed {seed}");
            ft8 += 1;
        } else {
            assert!(found.is_empty(), "seed {seed}: {found:?}");
        }
        // With DX Grid the list at Rx is looked at where the fast wave found nothing. The
        // square is not on the library's list, and the best of the rest, a report of the
        // partner's, agrees with the signal in too few symbols to be believed.
        let late = in_qso::<Ft8>().decode(12, &faint);
        assert_eq!(texts(&late), texts(&found), "seed {seed}");

        let faint = rr73_as_a_square::<Ft4>(90_000, FAINT_FT4, seed);
        let found = in_qso::<Ft4>().decode_fast(12, &faint, &unlimited);
        if let [d] = &found[..] {
            assert_eq!((d.text.as_str(), d.apriori), (RR73, Some(3)), "seed {seed}");
            ft4 += 1;
        } else {
            assert!(found.is_empty(), "seed {seed}: {found:?}");
        }
    }
    assert!(ft8 >= 2, "{ft8}");
    assert!(ft4 >= 2, "{ft4}");
}

/// WSJT-X's a8, the look at Rx for what the partner could send, cannot be stopped, and the reply
/// deadline does not wait for it (rule 3): it is the first thing the background phase does.
#[test]
fn rx_is_looked_at_once_the_fast_wave_is_out() {
    let noise = noise_of(180_000, 7);
    let mut session = in_qso::<Ft8>();
    assert!(session.decode_fast(12, &noise, &unlimited).is_empty());
    assert_eq!(session.looks_at_rx(), 0);
    // The background is asked once whether it may go on, and has looked by the second time.
    let asked = AtomicUsize::new(0);
    session.decode_background(&|| asked.fetch_add(1, Ordering::Relaxed) == 0, &mut |_| ());
    assert_eq!(session.looks_at_rx(), 1);
    assert!(session.decode_background(&unlimited, &mut |_| ()));
    assert_eq!(session.looks_at_rx(), 1);

    // No look without the partner's square, with "Enable AP" off, or in FT4.
    session.set_qso("UR3PKI", "KO21", "W9XYZ", "", QsoProgress::RogerReport);
    session.decode(14, &noise);
    session.set_qso("UR3PKI", "KO21", "W9XYZ", "EN52", QsoProgress::RogerReport);
    session.set_ap(false);
    session.decode(16, &noise);
    assert_eq!(session.looks_at_rx(), 1);
    let mut ft4 = in_qso::<Ft4>();
    ft4.decode(12, &noise_of(90_000, 7));
    assert_eq!(ft4.looks_at_rx(), 0);
}

/// WSJT-X's `ltry_a8` (`lib/decoder.f90`): with a decode within 3 Hz of Rx there is nothing to
/// look for, and a period is looked at once.
#[test]
fn rx_is_not_looked_at_with_a_decode_there() {
    let mut session = in_qso::<Ft8>();
    let loud = on_air(CoreMode::Ft8, RR73, 400, 101);
    assert_eq!(texts(&session.decode(12, &loud)), [RR73]);
    assert_eq!(session.looks_at_rx(), 0);

    session.decode(14, &noise_of(180_000, 7));
    assert_eq!(session.looks_at_rx(), 1);
    assert!(session.decode_again(1500.0, &unlimited, &mut |_| ()));
    assert_eq!(session.looks_at_rx(), 1);
    // The operator moves Rx and has the period decoded again: that is another place to look.
    session.set_rx_freq(Some(1490.0));
    assert!(session.decode_again(1490.0, &unlimited, &mut |_| ()));
    assert_eq!(session.looks_at_rx(), 2);
}

/// WSJT-X's `la8` (`lib/ft8_decode.f90`): a message found in the list (a7) that names the
/// partner is the partner's, and Rx is not looked at.
#[test]
fn rx_is_not_looked_at_when_the_list_has_the_partner() {
    let report = "UR3PKI W9XYZ R-05";
    let faint = on_air(CoreMode::Ft8, RR73, FAINT, 101);
    for listed in [true, false] {
        // The operator only listens, so nothing of the QSO is tried on the candidates, and Rx
        // is 20 Hz below the partner: no decode is within 3 Hz of it.
        let mut session = in_qso::<Ft8>();
        session.set_cq_only(true);
        session.set_rx_freq(Some(1480.0));
        if listed {
            let loud = on_air(CoreMode::Ft8, report, 400, 1);
            assert_eq!(texts(&session.decode(10, &loud)), [report]);
        }
        let looks = session.looks_at_rx();
        let found = session.decode(12, &faint);
        if listed {
            assert_eq!(texts(&found), [RR73]);
            assert_eq!(found[0].apriori, Some(7));
            assert_eq!(session.looks_at_rx(), looks);
        } else {
            assert!(found.is_empty(), "{found:?}");
            assert_eq!(session.looks_at_rx(), looks + 1);
        }
    }
}

#[test]
fn only_near_rx_or_tx() {
    // WSJT-X's `napwid`: what names the partner is tried within 50 Hz of Rx or Tx.
    let faint = on_air(CoreMode::Ft8, RR73, FAINT, 101);
    let mut away = in_qso::<Ft8>();
    away.set_rx_freq(Some(1600.0));
    assert!(away.decode(12, &faint).is_empty());
    away.set_tx_freq(Some(1530.0));
    assert_eq!(texts(&away.decode(14, &faint)), [RR73]);
}

#[test]
fn an_operator_who_only_listens_is_called_by_nobody() {
    // WSJT-X's `lapcqonly`: with "Enable Tx" off for 300 s nothing of the QSO is taken as known.
    let faint = on_air(CoreMode::Ft8, RR73, FAINT, 101);
    let mut listening = Ft8Session::new();
    listening.set_rx_freq(Some(1500.0));
    listening.set_tx_freq(Some(1200.0));
    // No DX Grid: with one WSJT-X still looks at Rx for what the partner could send (a8).
    listening.set_qso("UR3PKI", "KO21", "W9XYZ", "", QsoProgress::RogerReport);
    listening.set_cq_only(true);
    assert!(listening.decode(12, &faint).is_empty());
    listening.set_cq_only(false);
    assert_eq!(texts(&listening.decode(14, &faint)), [RR73]);

    // FT4's decoder is told the same (`ft4_decode.f90`).
    let mut found = 0;
    for seed in 101..111 {
        let faint = on_air(CoreMode::Ft4, RR73, FAINT_FT4, seed);
        let mut listening = in_qso::<Ft4>();
        listening.set_cq_only(true);
        assert!(
            listening.decode_fast(12, &faint, &unlimited).is_empty(),
            "seed {seed}"
        );
        listening.set_cq_only(false);
        found += listening.decode_fast(14, &faint, &unlimited).len();
    }
    assert!(found >= 3, "{found}");
}

#[test]
fn a_cq_under_the_noise_is_found_in_a_qso_as_out_of_one() {
    // A CQ is taken as known wherever the QSO stands: being in one loses no message.
    let cq = "CQ K1ABC FN42";
    let mut by_a1 = 0;
    for seed in 201..211 {
        let faint = on_air(CoreMode::Ft8, cq, 80, seed);
        let mut out = Ft8Session::new();
        out.set_rx_freq(Some(1500.0));
        let out = out.decode_fast(12, &faint, &unlimited);
        assert_eq!(
            in_qso::<Ft8>().decode_fast(12, &faint, &unlimited),
            out,
            "seed {seed}"
        );
        by_a1 += out.iter().filter(|d| d.apriori == Some(1)).count();
    }
    assert!(by_a1 >= 2, "{by_a1}");
}

#[test]
fn with_ap_off_nothing_is_taken_as_known() {
    let faint = on_air(CoreMode::Ft8, RR73, FAINT, 101);
    let mut off = in_qso::<Ft8>();
    off.set_ap(false);
    assert!(off.decode(12, &faint).is_empty());

    // Nor is a station heard a cycle earlier looked for again (a7, a9).
    let heard = "K1ABC UR3PKI KN29";
    let mut session = Ft8Session::new();
    assert_eq!(
        texts(&session.decode(10, &on_air(CoreMode::Ft8, heard, 300, 1))),
        [heard]
    );
    session.set_ap(false);
    assert!(
        session
            .decode(12, &on_air(CoreMode::Ft8, heard, FAINT, 101))
            .is_empty()
    );
    // Back on, it is.
    session.set_ap(true);
    assert_eq!(
        texts(&session.decode(14, &on_air(CoreMode::Ft8, heard, FAINT, 101))),
        [heard]
    );
}

#[test]
fn ft4_finds_it_too_and_has_no_switch() {
    let mut found = 0;
    for seed in 101..111 {
        let faint = on_air(CoreMode::Ft4, RR73, FAINT_FT4, seed);
        assert!(
            Ft4Session::new().decode(12, &faint).is_empty(),
            "seed {seed}: the signal is not under the noise"
        );
        let with = in_qso::<Ft4>().decode_fast(12, &faint, &unlimited);
        // WSJT-X's FT4 decoder tries what the QSO allows whatever "Enable AP" says.
        let mut off = in_qso::<Ft4>();
        off.set_ap(false);
        assert_eq!(off.decode_fast(12, &faint, &unlimited), with, "seed {seed}");
        if let [d] = &with[..] {
            assert_eq!((d.text.as_str(), d.apriori), (RR73, Some(6)), "seed {seed}");
            found += 1;
        }
    }
    // Four of ten at -19 dB, as the decoder stands.
    assert!(found >= 3, "{found}");
}
