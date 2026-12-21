// SPDX-License-Identifier: GPL-3.0-only
//! WSJT-X's "Save": a period heard on the air written as WSJT-X writes it
//! (`MainWindow::save_wave_file`, `BWFFile`): `yyMMdd_hhmmss.wav` after the period's start in
//! UTC, 12 kHz, 16 bits, mono, the samples first and WSJT-X's INFO list after them. `jt9`,
//! WSJT-X and this program's playback read it, so the bench's own series can come from the
//! program itself.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use fts_core::Mode;
use fts_core::adif::UtcTime;

use crate::playback::period_from_name;
use crate::rx::{RATE, Timing};
use crate::settings::SavePeriods;

/// How long WSJT-X's "Remove saved files after 30 days" keeps a file.
pub(crate) const KEEP: Duration = Duration::from_hours(30 * 24);

/// A period to be written.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Recording {
    pub period: i64,
    pub path: PathBuf,
    /// The whole file.
    pub bytes: Vec<u8>,
}

/// What a file says of itself, in WSJT-X's INFO list.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Info {
    /// `ISRC`: "callsign; grid".
    pub source: String,
    /// `ICMT`: "Mode=FT8; Freq=14.074000; DXCall=K1ABC; DXGrid=FN42".
    pub comment: String,
    /// `ISFT`: the program and its version.
    pub software: String,
    /// `ICRD`: when the file was made, UTC, to the millisecond.
    pub created: String,
}

/// The file of the period that starts at `start_ms`.
pub(crate) fn file_name(start_ms: i64) -> String {
    let t = UtcTime::from_unix(start_ms.div_euclid(1000));
    format!(
        "{:02}{:02}{:02}_{:02}{:02}{:02}.wav",
        t.year.rem_euclid(100),
        t.month,
        t.day,
        t.hour,
        t.minute,
        t.second
    )
}

/// The samples WSJT-X writes of a period: FT8's whole 15 s, silent after its decoding moment, and
/// FT4's 6.048 s up to it (`samples=m_TRperiod*12000; if(m_mode=="FT4") samples=21*3456;`).
pub(crate) fn samples_written(mode: Mode) -> usize {
    let t = Timing::of(mode);
    match mode {
        Mode::Ft8 => t.period_samples(),
        Mode::Ft4 => t.decode_samples(),
    }
}

/// A moment as WSJT-X's `ICRD` has it: `yyyy-MM-ddTHH:mm:ss.zzzZ`.
pub(crate) fn created(unix_ms: i64) -> String {
    let t = UtcTime::from_unix(unix_ms.div_euclid(1000));
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        t.year,
        t.month,
        t.day,
        t.hour,
        t.minute,
        t.second,
        unix_ms.rem_euclid(1000)
    )
}

/// The bytes of a file: the canonical 44-byte header, the samples, then the INFO list in
/// WSJT-X's order. A reader that takes the header for 44 bytes, as `jt9` does, reads it too.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a recording is a period, 15 s of 12 kHz audio, and a few texts: RIFF's 32-bit sizes hold it"
)]
pub(crate) fn wav(samples: &[i16], info: &Info) -> Vec<u8> {
    let mut list = b"INFO".to_vec();
    for (id, text) in [
        (b"ICMT", &info.comment),
        (b"ICRD", &info.created),
        (b"ISFT", &info.software),
        (b"ISRC", &info.source),
    ] {
        let mut value = text.as_bytes().to_vec();
        value.push(0);
        list.extend_from_slice(id);
        list.extend_from_slice(&(value.len() as u32).to_le_bytes());
        let odd = value.len() % 2 == 1;
        list.extend(value);
        if odd {
            list.push(0);
        }
    }
    let data = samples.len() * 2;
    let riff = 4 + (8 + 16) + (8 + data) + (8 + list.len());
    let mut out = Vec::with_capacity(8 + riff);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(riff as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data as u32).to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out.extend_from_slice(b"LIST");
    out.extend_from_slice(&(list.len() as u32).to_le_bytes());
    out.extend(list);
    out
}

/// Holds a period heard until it is known whether "Save decoded" writes it: until anything is
/// decoded in it, or the next period comes.
#[derive(Debug, Default)]
pub(crate) struct Saver {
    held: Option<Recording>,
}

impl Saver {
    /// A period heard on the air: what is to be written now.
    pub(crate) fn heard(&mut self, periods: SavePeriods, r: Recording) -> Option<Recording> {
        self.held = None;
        match periods {
            SavePeriods::None => None,
            SavePeriods::Decoded => {
                self.held = Some(r);
                None
            }
            SavePeriods::All => Some(r),
        }
    }

    /// Something was decoded in `period`: its file, if it waits for that.
    pub(crate) fn decoded(&mut self, period: i64) -> Option<Recording> {
        self.held.take_if(|r| r.period == period)
    }
}

/// Write the file, its folder made if need be. One of the same name is replaced, as WSJT-X
/// replaces it.
pub(crate) fn write(r: &Recording) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{}: {e}", r.path.display());
    if let Some(dir) = r.path.parent() {
        fs::create_dir_all(dir).map_err(failed)?;
    }
    fs::write(&r.path, &r.bytes).map_err(failed)
}

/// WSJT-X's "Remove saved files after 30 days" (`remove_old_files`): the files "Save" makes in
/// `dir`, last changed before `before`; how many went. WSJT-X removes every file of the folder;
/// here only the `.wav` files named as "Save" names them go, so nothing else kept there is lost.
pub(crate) fn remove_old(dir: &Path, before: SystemTime) -> usize {
    remove(dir, |e| {
        e.metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t < before)
    })
}

/// WSJT-X's "Delete all *.wav && *.c2 files in SaveDir": the files "Save" makes in `dir`, old or
/// new; how many went. As with [`remove_old`], other files kept there stay, `.c2` files too,
/// which only WSJT-X's JT65 and WSPR make.
pub(crate) fn remove_all(dir: &Path) -> usize {
    remove(dir, |_| true)
}

fn remove(dir: &Path, goes: impl Fn(&fs::DirEntry) -> bool) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for e in entries.flatten() {
        let path = e.path();
        if goes(&e) && is_saved(&path) && fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// A file named as "Save" names its files.
fn is_saved(path: &Path) -> bool {
    let wav = path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("wav"));
    let named = path.file_stem().is_some_and(|s| s.len() == 13);
    wav && named && path.is_file() && period_from_name(path, Timing::of(Mode::Ft8)).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::read_wav;
    use crate::tests::temp_dir;

    fn info() -> Info {
        Info {
            source: "UR3PKI; KN29".into(),
            comment: "Mode=FT8; Freq=14.074000; DXCall=K1ABC; DXGrid=FN42".into(),
            software: "ft-station v0.1.0".into(),
            created: created(1_796_379_314_062),
        }
    }

    fn recording(dir: &Path, period: i64) -> Recording {
        let start = Timing::of(Mode::Ft8).start_ms(period);
        Recording {
            period,
            path: dir.join(file_name(start)),
            bytes: wav(&[1, -2, 3], &info()),
        }
    }

    #[test]
    fn a_file_is_named_after_the_start_of_its_period() {
        // 2026-12-04 10:15:00 UTC, and the FT4 period 7.5 s after it.
        assert_eq!(file_name(1_796_379_300_000), "261204_101500.wav");
        assert_eq!(file_name(1_796_379_307_500), "261204_101507.wav");
        assert_eq!(created(1_796_379_314_062), "2026-12-04T10:15:14.062Z");
        let t = Timing::of(Mode::Ft8);
        let period = t.period_at(1_796_379_300_000);
        let named = Path::new("/save").join(file_name(t.start_ms(period)));
        assert_eq!(period_from_name(&named, t), Some(period));
    }

    /// As much as WSJT-X writes: its own files in `testdata` are as long.
    #[test]
    fn a_period_is_written_as_long_as_wsjtx_writes_it() {
        assert_eq!(samples_written(Mode::Ft8), 180_000);
        assert_eq!(samples_written(Mode::Ft4), 21 * 3456);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata");
        let ft8 = read_wav(&root.join("ft8/misc/210703_133430.wav")).unwrap();
        let ft4 = read_wav(&root.join("ft4/000000_000002.wav")).unwrap();
        assert_eq!(ft8.len(), samples_written(Mode::Ft8));
        assert_eq!(ft4.len(), samples_written(Mode::Ft4));
    }

    /// The header, the samples and WSJT-X's INFO list, read back by the playback and by a reader
    /// that takes the header for its canonical 44 bytes.
    #[test]
    fn a_file_reads_back_as_written() {
        let dir = temp_dir("save-wav");
        let samples: Vec<i16> = (0..12_000)
            .map(|i| i16::try_from((i * 37) % 6000 - 3000).unwrap())
            .collect();
        let bytes = wav(&samples, &info());
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(
            u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize,
            bytes.len() - 8
        );
        assert_eq!(&bytes[36..40], b"data");
        let body = &bytes[44..44 + samples.len() * 2];
        let raw: Vec<i16> = body
            .chunks(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect();
        assert_eq!(raw, samples);
        let list = &bytes[44 + samples.len() * 2..];
        assert_eq!(&list[..4], b"LIST");
        assert_eq!(&list[8..12], b"INFO");
        let text = String::from_utf8_lossy(list);
        for word in [
            "ICMT",
            "Mode=FT8; Freq=14.074000; DXCall=K1ABC; DXGrid=FN42\0",
            "ICRD",
            "2026-12-04T10:15:14.062Z\0",
            "ISFT",
            "ISRC",
            "UR3PKI; KN29\0",
        ] {
            assert!(text.contains(word), "{word}: {text}");
        }
        let path = dir.join("261204_101500.wav");
        fs::write(&path, &bytes).unwrap();
        assert_eq!(read_wav(&path).unwrap(), samples);
        let _ = fs::remove_dir_all(&dir);
    }

    /// "Save all" writes every period at once; "Save decoded" holds one until anything is decoded
    /// in it, and lets it go when the next comes with nothing decoded.
    #[test]
    fn save_decoded_writes_only_the_periods_with_decodes() {
        let dir = Path::new("/save");
        let mut saver = Saver::default();
        assert_eq!(saver.heard(SavePeriods::None, recording(dir, 1)), None);
        assert_eq!(saver.decoded(1), None);
        let all = saver.heard(SavePeriods::All, recording(dir, 2));
        assert_eq!(all.map(|r| r.period), Some(2));
        assert_eq!(saver.decoded(2), None, "written already");

        assert_eq!(saver.heard(SavePeriods::Decoded, recording(dir, 3)), None);
        assert_eq!(saver.decoded(2), None, "another period");
        assert_eq!(saver.decoded(3).map(|r| r.period), Some(3));
        assert_eq!(saver.decoded(3), None, "once");
        saver.heard(SavePeriods::Decoded, recording(dir, 4));
        saver.heard(SavePeriods::Decoded, recording(dir, 5));
        assert_eq!(saver.decoded(4), None, "nothing in it before the next came");
        assert!(saver.decoded(5).is_some());
    }

    /// Only the files "Save" makes go, and only old ones; the folder is made when need be.
    #[test]
    fn old_saved_files_are_removed_and_nothing_else() {
        let dir = temp_dir("save-remove");
        let old = recording(&dir.join("save"), 100);
        write(&old).unwrap();
        let other = dir.join("save").join("notes.wav");
        fs::write(&other, b"kept").unwrap();
        let named_more = dir.join("save").join("261204_101500_b.wav");
        fs::write(&named_more, b"kept").unwrap();
        let later = SystemTime::now() + Duration::from_secs(60);
        assert_eq!(remove_old(&dir.join("save"), SystemTime::UNIX_EPOCH), 0);
        assert_eq!(remove_old(&dir.join("save"), later), 1);
        assert!(!old.path.exists() && other.exists() && named_more.exists());
        assert_eq!(remove_old(&dir.join("nowhere"), later), 0);
        let new = recording(&dir.join("save"), 200);
        write(&new).unwrap();
        assert_eq!(remove_all(&dir.join("save")), 1);
        assert!(!new.path.exists() && other.exists() && named_more.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
