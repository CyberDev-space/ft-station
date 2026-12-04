// SPDX-License-Identifier: GPL-3.0-only
//! The engine as an interface drives it: recordings in, events out.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use fts_decode::{Ft8Session, Wave as DecodeWave};
use fts_engine::api::{Automation, Wave};
use fts_engine::playback::{period_from_name, read_wav};
use fts_engine::rx::Timing;
use fts_engine::{Engine, EngineCommand, EngineEvent, Options, Settings, settings};
use mfsk_core::encoder::{TxAudio, encode};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fts-engine-it-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Settings that reach for nothing outside the test: no UDP, no site.
fn quiet(mut s: Settings) -> Settings {
    s.udp.enabled = false;
    s.site.enabled = false;
    s
}

/// Run the engine over `files` and return its events up to the end of the playback.
fn play(
    dir: &Path,
    settings: Settings,
    before: &[EngineCommand],
    files: Vec<PathBuf>,
) -> Vec<EngineEvent> {
    settings::save(dir, &quiet(settings), "").unwrap();
    let (engine, events) = Engine::start(Options {
        config_dir: Some(dir.to_path_buf()),
    })
    .unwrap();
    for c in before {
        engine.send(c.clone());
    }
    engine.send(EngineCommand::Playback {
        files,
        realtime: false,
    });
    let deadline = Instant::now() + Duration::from_secs(600);
    let mut out = Vec::new();
    loop {
        let e = events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("the playback to end");
        if e == EngineEvent::PlaybackDone {
            break;
        }
        out.push(e);
    }
    out
}

/// Recordings played through the engine give the decodes the decoder gives them, period by
/// period, fast phase first, each once.
#[test]
fn a_recorded_series_gives_the_decoders_decodes() {
    let dir = temp_dir("series");
    let ft8 = Timing::of(fts_engine::api::Mode::Ft8);
    let mut files: Vec<PathBuf> = std::fs::read_dir("../../testdata/ft8/ft8_lib")
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let name = p.file_name().unwrap().to_str().unwrap();
            name.starts_with("191111_1101") && name.ends_with(".wav")
        })
        .collect();
    files.sort();
    assert_eq!(files.len(), 3);

    // The decoder alone, as `fts-decode` gives it.
    let mut session = Ft8Session::new();
    let mut expected = Vec::new();
    for f in &files {
        let period = period_from_name(f, ft8).unwrap();
        let mut samples = read_wav(f).unwrap();
        samples.resize(ft8.period_samples(), 0);
        for d in session.decode(period, &samples) {
            let wave = match d.wave {
                DecodeWave::Fast => Wave::Fast,
                DecodeWave::Background => Wave::Background,
            };
            expected.push((period, d.text, wave));
        }
    }
    assert!(expected.len() >= 10, "{expected:?}");

    let events = play(&dir, Settings::default(), &[], files.clone());
    let got: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            EngineEvent::Decode(d) => Some((d.period, d.text.clone(), d.wave)),
            _ => None,
        })
        .collect();
    assert_eq!(got, expected);
    let periods: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            EngineEvent::Period(p) => Some((p.period, p.transmitted)),
            _ => None,
        })
        .collect();
    assert_eq!(periods.len(), 3);
    assert!(periods.iter().all(|&(_, tx)| !tx));
    // The time of a decode is its period's start, as WSJT-X prints it.
    let first = events.iter().find_map(|e| match e {
        EngineEvent::Decode(d) => Some(d.time.clone()),
        _ => None,
    });
    assert_eq!(first.as_deref(), Some("110115"));
}

/// One FT8 period at 12 kHz: `text` at 1500 Hz where WSJT-X puts it, over noise; silence
/// (noise) for `None`.
fn period_audio(text: Option<&str>, seed: u32) -> Vec<i16> {
    let mut samples = vec![0i32; 180_000];
    if let Some(text) = text {
        let e = encode(mfsk_core::Mode::Ft8, text).unwrap();
        let start = e.tx_buffer_start(12_000);
        for (i, s) in e
            .synthesize_i16(&TxAudio::new(12_000, 1500.0), 3000)
            .into_iter()
            .enumerate()
        {
            samples[start + i] += s as i32;
        }
    }
    let mut x = seed;
    samples
        .into_iter()
        .map(|s| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (s + ((x >> 16) % 2001) as i32 - 1000) as i16
        })
        .collect()
}

fn write_wav(path: &Path, samples: &[i16]) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 12_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for &s in samples {
        w.write_sample(s).unwrap();
    }
    w.finalize().unwrap();
}

/// A whole QSO with a recording: auto-call answers a CQ, the exchange goes through, the QSO is
/// complete, and as nothing went out it goes into no log.
#[test]
fn a_qso_with_a_recording_is_complete_and_logged_nowhere() {
    let dir = temp_dir("qso");
    let rec = dir.join("rec");
    std::fs::create_dir_all(&rec).unwrap();
    // 2026-12-04 10:15:00, an even period: K1ABC calls in the even ones, we answer in the odd.
    let script = [
        ("261204_101500", Some("CQ K1ABC FN42")),
        ("261204_101515", None),
        ("261204_101530", Some("UR3PKI K1ABC -12")),
        ("261204_101545", None),
        ("261204_101600", Some("UR3PKI K1ABC RR73")),
        ("261204_101615", None),
    ];
    let files: Vec<PathBuf> = script
        .iter()
        .enumerate()
        .map(|(i, (name, text))| {
            let path = rec.join(format!("{name}.wav"));
            write_wav(&path, &period_audio(*text, i as u32 + 1));
            path
        })
        .collect();
    let settings = Settings {
        my_call: "UR3PKI".into(),
        my_grid: "KN29".into(),
        automation: Automation::AutoCall,
        ..Settings::default()
    };
    let events = play(&dir, settings, &[EngineCommand::EnableTx], files);

    let sent: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            EngineEvent::Transmit(t) if t.on => Some((t.period % 2, t.text.clone(), t.simulated)),
            _ => None,
        })
        .collect();
    assert_eq!(sent.len(), 3, "{sent:?}");
    assert_eq!(sent[0], (1, "K1ABC UR3PKI KN29".to_string(), true));
    assert!(sent[1].1.starts_with("K1ABC UR3PKI R"), "{sent:?}");
    assert_eq!(sent[2].1, "K1ABC UR3PKI 73");
    // The periods transmitted in were not decoded.
    let skipped = events
        .iter()
        .filter(|e| matches!(e, EngineEvent::Period(p) if p.transmitted))
        .count();
    assert_eq!(skipped, 3);

    let logged: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            EngineEvent::Logged(l) => Some(l),
            _ => None,
        })
        .collect();
    assert_eq!(logged.len(), 1, "{events:?}");
    let l = logged[0];
    assert_eq!(l.call, "K1ABC");
    assert_eq!(l.grid.map(|g| g.to_string()).as_deref(), Some("FN42"));
    assert_eq!(l.rst_rcvd, "-12");
    assert_eq!(l.band, "20m");
    assert!(l.simulated);
    // From our first call: the period after the CQ.
    assert!(l.adif.contains("<time_on:6>101515"), "{}", l.adif);
    // Nothing went out, so nothing went into the log.
    assert!(!dir.join(settings::LOG_FILE).exists());
}
