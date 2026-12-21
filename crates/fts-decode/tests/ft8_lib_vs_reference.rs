// SPDX-License-Identifier: GPL-3.0-only
//! The regression floor: ft8_lib's 22 on-air FT8 recordings against the reference decodes of
//! them.
//!
//! The reference is `testdata/ft8/ft8_lib/ft8_lib_jt9_beta6.tsv`: every decode of the
//! recordings at full depth over 200 to 3000 Hz, 402 of them (from mfsk-core's
//! `tests/fixtures/`; see `testdata/SOURCES.md`). mfsk-core holds itself to all 402 in its own
//! `tests/ft8_real_recordings_vs_jt9.rs`; this test holds *this project's* session to the same,
//! so that a change of the pinned revision, of the session's parameters or of the layers built
//! on top cannot lose a decode unnoticed. All 402 have to be in the fast wave of a session whose
//! fast phase runs at full depth: that phase is as deep as the reference.
//!
//! Decodes the reference lacks are allowed only from [`ATTESTED`], each with the evidence there
//! is of its being a real signal; anything else fails as a phantom. The same recordings played
//! backwards hold no signal at all, and there only [`FALSE_WHEN_REVERSED`] may be decoded: a
//! change that adds false decodes fails here.
//!
//! One decode sits on a rounding margin (`191111_110130`: `DO2JHE LZ1JZ -13`, by OSD at 29 hard
//! errors): mfsk-core notes that an FFT kernel that rounds differently (NEON on aarch64) could
//! flip it. The exact sets are therefore asserted on x86-64 and one difference is tolerated
//! elsewhere.

use std::collections::BTreeSet;

use fts_decode::{FastDepth, Ft8Session, Wave};

const REFERENCE: &str = include_str!("../../../testdata/ft8/ft8_lib/ft8_lib_jt9_beta6.tsv");
const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/ft8/ft8_lib/");

/// (recording, message): the decodes the reference lacks that are taken for real signals.
const ATTESTED: &[(&str, &str)] = &[
    // Fast wave. mfsk-core attests these six, with its evidence for each, in its own test. It
    // leaves the first undecided; `CQ YC2FCE OI42` below settles it.
    ("191111_110215", "SP7NHS YC2FCE -15"),
    ("websdr_test1", "CQ EA5OL IM99"),
    ("websdr_test2", "UA9SIX GM0LIR R-07"),
    ("websdr_test4", "CQ CU2DX HM77"),
    ("websdr_test7", "CU2DX R2DQA KO96"),
    ("websdr_test7", "EA8PP JH0INP PM96"),
    // The end of the QSO the reference has in the four periods before (`EA8BEV LU3DW -14` and
    // `-13`, `LU3DW EA8BEV R-03`), on LU3DW's frequency and at his DT, -1.5 s: his signal
    // starts a second before the recording does. ft8_lib's own list of this recording has it
    // (`websdr_test13.txt`). It is decoded since the fine sync compares its positions over the
    // symbols that lie inside the audio at all of them (the library's `audio_end`).
    ("websdr_test13", "EA8BEV LU3DW RR73"),
    // Under a stronger signal: 1357 Hz and -2 dB, while `RA1CP OM7JG JN98` (+14 dB) and
    // `RA1CP R2ZBK KO80` sit at 1385 Hz, inside its eight tones. In the next period DL8FBD
    // answers it with `ON6OM DL8FBD 73`, which the reference has (`websdr_test5`): a 73 follows
    // an RR73. Decoded since some passes of the coarse search score the magnitude of the
    // spectrum and not its power (the library's `search_cells`): a strong tone among the bins
    // taken for a signal's noise weighs less there.
    ("websdr_test4", "DL8FBD ON6OM RR73"),
    // Six hertz below `EA8TH F8DBF R-04` (+2 dB) and 0.4 s later, at -6 dB. ft8_lib's own list of
    // the recording has it (`websdr_test6.txt`), UT9LB answers RZ3OA on the same frequency two
    // periods later (`RZ3OA UT9LB -06`, which the reference has in `websdr_test8`), and KN89 is
    // in Ukraine, the country of the callsign. Decoded since `search_cells`, as the one above.
    ("websdr_test6", "CQ UT9LB KN89"),
    // Since the coarse search looks 3.0 s either side of where a signal should start (the
    // library's `sync_lag`), where the reference's decoder looks 2.5 s: stations whose clock is
    // late, and what lies under them, which that decoder cannot take out of the audio without
    // finding them first.
    //
    // UA9SIX repeats the report the reference has from it two periods earlier (`websdr_test1`,
    // 1517 Hz, DT 2.4 s), on the same frequency, now at DT 2.55 s.
    ("websdr_test3", "GM0LIR UA9SIX -09"),
    // A QSO in two periods on one frequency and at one DT, 1578 Hz and 2.7 s: a report, then a
    // roger; two false decodes do not come out with one pair of callsigns. On the recording the
    // tones of the message are the strongest of the eight in 58 and 53 of the 58 data symbols.
    ("websdr_test1", "R7FE IK4ISR -12"),
    ("websdr_test3", "R7FE IK4ISR RRR"),
    // The CQ the reference has on the same frequency two and four periods earlier
    // (`websdr_test4` and `websdr_test6`, 272 Hz), now at DT 2.8 s; ft8_lib's own lists of those
    // recordings have it too.
    ("websdr_test8", "CQ DL8ALH JN58"),
    // At DT 2.97 s, +9 dB: its tones are the strongest in all 58 data symbols, and JN70 is in the
    // IU8 call area.
    ("websdr_test1", "CQ IU8DMZ JN70"),
    // At DT 2.85 s, +11 dB, from a program that packs a nonstandard callsign from the left: the
    // hard decisions of its symbols are this text so packed, where the library packs it from
    // the right, which makes other symbols of the text. The twelve bits of the hash, 55 of the
    // 58 of the callsign and the seven after them agree.
    ("websdr_test1", "CQ LZ532PSO"),
    // Under the late signals, their tones among those of `R7FE IK4ISR -12` (+12 dB, 17 and 22 Hz
    // away) and of `CQ IU8DMZ JN70` (+9 dB, 10 Hz away). YP4XMAS is on the air at the same DT two
    // periods later (`<...> YP4XMAS`, which the reference has in `websdr_test3`); JN08 is in
    // France; EY8MM works a pileup in this period (`EY8MM YB1BML 73`, which the reference has).
    ("websdr_test1", "CQ YP4XMAS"),
    ("websdr_test1", "CQ F5JQQ JN08"),
    ("websdr_test1", "EY8MM EA3NW -15"),
    // Ten hertz under `GM0LIR UA9SIX -09` (+8 dB, DT 2.55 s): the station the reference has on
    // the same frequency and at the same DT two periods earlier (`R2ATW IZ0VLL -16`,
    // `websdr_test1`, 1506 Hz, 1.1 s), with a new report.
    ("websdr_test3", "R2ATW IZ0VLL -08"),
    // Background wave, the residual pass.
    //
    // Another station calling EY8MM (above), at -25 dB, with OI33, a square of West Java, the YB1
    // call area.
    ("websdr_test3", "EY8MM YB1BZV OI33"),
    // YC2FCE is the station of the first line above, four periods earlier, in another message
    // and decoded by a session that had not heard the other: two false decodes do not come out
    // with one callsign. OI42 is in the YC2 call area.
    ("191111_110115", "CQ YC2FCE OI42"),
    // The reference has the same message on the same frequency two periods earlier
    // (`191111_110630`), and the reference's decoder, run multithreaded, decodes it in this one.
    ("191111_110700", "<...> DF1XG JO53"),
    // Undecided: the callsign is nowhere else in the recordings. For it: FN20 is in the N2 call
    // area, where a grid drawn at random falls about once in two thousand (the false CQs of
    // `FALSE_WHEN_REVERSED` and of `decode-bench --false` have theirs in an ocean and on another
    // continent), and another station of the USA, K8JDC, is in the same period.
    ("websdr_test11", "CQ N2KBF FN20"),
    // The answer to `K8JDC LZ3CQ -25` of the period before, and the reference has this same
    // message on the same frequency two periods later (`websdr_test13`).
    ("websdr_test11", "LZ3CQ K8JDC R-08"),
    // Background, since a decode is subtracted where its waveform fits. The reference has these
    // same two messages two periods before (`191111_110630`, 1722 and 1695 Hz): both stations
    // sent them again.
    ("191111_110700", "CQ SM7HZK JO76"),
    ("191111_110700", "JA2GQT F8NHF -10"),
    // HA1BL calls SQ7MRR, whose CQ the reference has in `websdr_test4` and `websdr_test6` and
    // whom ON7AN calls in this same period; the reference has HA1BL with this grid in
    // `websdr_test5`.
    ("websdr_test7", "SQ7MRR HA1BL JN87"),
];

/// (recording, message): what is decoded from the recordings played backwards. Each is a false
/// decode by construction; the list may only shrink.
const FALSE_WHEN_REVERSED: &[(&str, &str)] = &[("websdr_test6", "CQ ND0KSH HC32")];

/// How many differences from the exact sets are let through: none where they were made.
fn tolerated() -> usize {
    usize::from(cfg!(not(target_arch = "x86_64")))
}

fn reference() -> BTreeSet<(&'static str, &'static str)> {
    REFERENCE
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f[0], f[4])
        })
        .collect()
}

fn load(file: &str) -> Vec<i16> {
    let path = format!("{DIR}{file}.wav");
    hound::WavReader::open(&path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .samples::<i16>()
        .map(Result::unwrap)
        .collect()
}

/// A session per recording, as the reference was made: one file at a time.
fn session() -> Ft8Session {
    let mut session = Ft8Session::new();
    session.set_fast_depth(FastDepth::Deep);
    session
}

#[test]
fn every_reference_decode_is_in_the_fast_wave_and_nothing_unattested_is_added() {
    let reference = reference();
    let files: BTreeSet<&str> = reference.iter().map(|(f, _)| *f).collect();
    assert_eq!(files.len(), 22);
    assert_eq!(
        REFERENCE
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .count(),
        402
    );

    let mut missed = Vec::new();
    let mut phantoms = Vec::new();
    for file in &files {
        let found = session().decode(0, &load(file));
        let fast: BTreeSet<&str> = found
            .iter()
            .filter(|d| d.wave == Wave::Fast)
            .map(|d| d.text.as_str())
            .collect();
        for (_, msg) in reference.iter().filter(|(f, _)| f == file) {
            if !fast.contains(msg) {
                missed.push(format!("{file}: {msg}"));
            }
        }
        for d in &found {
            let pair = (*file, d.text.as_str());
            if !reference.contains(&pair) && !ATTESTED.contains(&pair) {
                phantoms.push(format!("{file}: {} ({:?})", d.text, d.wave));
            }
        }
    }

    assert!(
        phantoms.is_empty(),
        "decodes the reference lacks that are not attested as real signals: {phantoms:#?}"
    );
    assert!(
        missed.len() <= tolerated(),
        "reference decodes not in the fast wave ({} tolerated here): {missed:#?}",
        tolerated()
    );
}

#[test]
fn recordings_played_backwards_decode_to_nothing_new() {
    let files: BTreeSet<&str> = reference().iter().map(|(f, _)| *f).collect();
    let mut unexpected = Vec::new();
    for file in &files {
        let mut audio = load(file);
        audio.reverse();
        for d in session().decode(0, &audio) {
            if !FALSE_WHEN_REVERSED.contains(&(*file, d.text.as_str())) {
                unexpected.push(format!("{file}: {} ({:?})", d.text, d.wave));
            }
        }
    }
    assert!(
        unexpected.len() <= tolerated(),
        "false decodes that were not there before ({} tolerated here): {unexpected:#?}",
        tolerated()
    );
}

/// The `?`. The reference made eleven of the 402 with the message taken for a CQ (`a1` in its
/// last column) and marked three of them. The session makes the eleven the same way and marks
/// the same three: the figure is the reference's, the ones that sit on its limit of 0.17
/// included (0.1665 and 0.1678 marked, 0.1703 not; mfsk-core's `tests/decode_quality.rs` has
/// the figures). A decode with nothing assumed has no mark.
#[test]
fn the_question_mark_is_where_the_reference_puts_it() {
    let tagged: Vec<(&str, &str, bool)> = REFERENCE
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let tag = f.get(5).copied().unwrap_or("");
            tag.contains("a1").then(|| (f[0], f[4], tag.contains('?')))
        })
        .collect();
    assert_eq!(tagged.len(), 11, "{tagged:?}");
    let files: BTreeSet<&str> = tagged.iter().map(|t| t.0).collect();

    // (made with the message taken for a CQ, marked) of the eleven.
    let (mut compared, mut marked) = (0, 0);
    let mut differ = Vec::new();
    for file in &files {
        let found = session().decode(0, &load(file));
        for d in &found {
            assert!(
                d.apriori.is_some() || !d.low_confidence,
                "{file}: {} is marked with nothing assumed",
                d.text
            );
        }
        for (_, msg, reference_marks) in tagged.iter().filter(|t| t.0 == *file) {
            let d = found
                .iter()
                .find(|d| d.text == *msg)
                .unwrap_or_else(|| panic!("{file}: {msg} is not decoded"));
            compared += usize::from(d.apriori == Some(1));
            marked += usize::from(d.low_confidence);
            if d.low_confidence != *reference_marks {
                differ.push(format!("{file}: {msg}"));
            }
        }
    }
    // Three of the figures are within 0.004 of the limit: where the FFT rounds differently
    // each of them may fall on the other side.
    assert!(differ.len() <= 3 * tolerated(), "{differ:#?}");
    // `CQ OE4ATS JN87` (`websdr_test11`) is decoded with nothing assumed since a decode is
    // subtracted where its waveform fits.
    if tolerated() == 0 {
        assert_eq!((compared, marked), (10, 3));
    }
}
