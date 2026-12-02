// SPDX-License-Identifier: GPL-3.0-only
//! The regression floor: ft8_lib's 22 on-air FT8 recordings against what WSJT-X's `jt9` decodes
//! from them.
//!
//! The reference is `testdata/ft8/ft8_lib/ft8_lib_jt9_beta6.tsv`: every line
//! `jt9 -8 -d 3 -L 200 -H 3000` of WSJT-X v3.3.0-beta6 printed, 402 decodes (from mfsk-core's
//! `tests/fixtures/`; see `testdata/SOURCES.md`). mfsk-core holds itself to all 402 in its own
//! `tests/ft8_real_recordings_vs_jt9.rs`; this test holds *this project's* session to the same,
//! so that a change of the pinned revision, of the session's parameters or of the layers built
//! on top cannot lose a decode unnoticed.
//!
//! Decodes `jt9` lacks are allowed only from [`ATTESTED`], the six mfsk-core documents as real
//! signals; anything else fails as a phantom.
//!
//! One decode sits on a rounding margin (`191111_110130`: `DO2JHE LZ1JZ -13`, by OSD at 29 hard
//! errors): mfsk-core notes that an FFT kernel that rounds differently (NEON on aarch64) could
//! flip it. The exact count is therefore asserted on x86-64 and one miss is tolerated elsewhere.

use std::collections::BTreeSet;

use fts_decode::Ft8Session;

const REFERENCE: &str = include_str!("../../../testdata/ft8/ft8_lib/ft8_lib_jt9_beta6.tsv");
const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testdata/ft8/ft8_lib/");

/// (recording, message): from mfsk-core's `ATTESTED`, with its evidence for each.
const ATTESTED: &[(&str, &str)] = &[
    ("191111_110215", "SP7NHS YC2FCE -15"),
    ("websdr_test1", "CQ EA5OL IM99"),
    ("websdr_test2", "UA9SIX GM0LIR R-07"),
    ("websdr_test4", "CQ CU2DX HM77"),
    ("websdr_test7", "CU2DX R2DQA KO96"),
    ("websdr_test7", "EA8PP JH0INP PM96"),
];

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

#[test]
fn every_jt9_decode_is_found_and_nothing_unattested_is_added() {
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
        // A session per recording, as the reference was made: `jt9` on one file at a time.
        let found = Ft8Session::new().decode(&load(file));
        let texts: BTreeSet<&str> = found.iter().map(|d| d.text.as_str()).collect();
        for (_, msg) in reference.iter().filter(|(f, _)| f == file) {
            if !texts.contains(msg) {
                missed.push(format!("{file}: {msg}"));
            }
        }
        for text in texts {
            if !reference.contains(&(*file, text)) && !ATTESTED.contains(&(*file, text)) {
                phantoms.push(format!("{file}: {text}"));
            }
        }
    }

    assert!(
        phantoms.is_empty(),
        "decodes jt9 lacks that are not attested as real signals: {phantoms:#?}"
    );
    let tolerated = if cfg!(target_arch = "x86_64") { 0 } else { 1 };
    assert!(
        missed.len() <= tolerated,
        "jt9 decodes not found ({} tolerated here): {missed:#?}",
        tolerated
    );
}
