// SPDX-License-Identifier: GPL-3.0-only
//! The engine as an interface drives it: recordings in, events out.

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "what a test leans on fails the test, as in its body"
)]

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fts_decode::{Ft8Session, Wave as DecodeWave};
use fts_engine::api::{Automation, Listening, MeterKind, QrzAnswer, RigStatus, Tx, Wave};
use fts_engine::playback::{period_from_name, read_wav};
use fts_engine::rx::Timing;
use fts_engine::settings::{PttMethod, RigKind};
use fts_engine::{Engine, EngineCommand, EngineEvent, EngineEvents, Options, Settings, settings};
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

/// The engine over a configuration folder holding these settings.
fn start(dir: &Path, settings: Settings) -> (Engine, EngineEvents) {
    settings::save(dir, &quiet(settings), "").unwrap();
    Engine::start(Options {
        config_dir: Some(dir.to_path_buf()),
        ..Options::default()
    })
    .unwrap()
}

/// The events up to the first that `last` picks, that one too.
fn until(events: &EngineEvents, last: impl Fn(&EngineEvent) -> bool) -> Vec<EngineEvent> {
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut out = Vec::new();
    loop {
        let e = events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("the event awaited");
        let done = last(&e);
        out.push(e);
        if done {
            return out;
        }
    }
}

/// Run the engine over `files`: the engine, and its events to the end of the playback.
fn play(
    dir: &Path,
    settings: Settings,
    before: &[EngineCommand],
    files: Vec<PathBuf>,
) -> (Engine, EngineEvents, Vec<EngineEvent>) {
    let (engine, events) = start(dir, settings);
    for c in before {
        engine.send(c.clone());
    }
    engine.send(EngineCommand::Playback {
        files,
        realtime: false,
    });
    let out = until(&events, |e| *e == EngineEvent::PlaybackDone);
    (engine, events, out)
}

/// Three periods of a busy band, one after the other.
fn series() -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir("../../testdata/ft8/ft8_lib")
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let name = p.file_name().unwrap().to_str().unwrap();
            name.starts_with("191111_1101") && p.extension().is_some_and(|e| e == "wav")
        })
        .collect();
    files.sort();
    assert_eq!(files.len(), 3);
    files
}

/// Recordings played through the engine give the decodes the decoder gives them, period by
/// period, fast phase first, each once.
#[test]
fn a_recorded_series_gives_the_decoders_decodes() {
    let dir = temp_dir("series");
    let ft8 = Timing::of(fts_engine::api::Mode::Ft8);
    let files = series();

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
    assert!(expected.len() >= 9, "{expected:?}");

    // A folder stands for its recordings: these three are alone in theirs.
    let folder = dir.join("rec");
    std::fs::create_dir_all(&folder).unwrap();
    for f in &files {
        std::fs::copy(f, folder.join(f.file_name().unwrap())).unwrap();
    }
    let (_engine, _rest, events) = play(&dir, Settings::default(), &[], vec![folder]);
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
    // The source of the sound: the recordings, and nothing once they are over.
    let first_period = events
        .iter()
        .position(|e| matches!(e, EngineEvent::Period(_)));
    let recordings = events
        .iter()
        .position(|e| *e == EngineEvent::Listening(Listening::Recordings));
    assert!(recordings < first_period && recordings.is_some());
    assert_eq!(
        events[events.len() - 2..],
        [
            EngineEvent::Listening(Listening::Off),
            EngineEvent::PlaybackDone
        ]
    );
}

/// A double-click on a decode, as in WSJT-X: Rx goes to the station, and Tx with it unless held;
/// the station is looked up on QRZ.com; only the decodes near Rx go to the Rx Frequency window.
#[test]
fn a_double_click_moves_the_frequencies_and_looks_the_station_up() {
    let dir = temp_dir("double-click");
    let settings = Settings {
        my_call: "UR3PKI".into(),
        my_grid: "KN29".into(),
        rx_hz: 1295,
        // An account with no password: QRZ answers without the network that there is none.
        qrz_user: "nobody".into(),
        ..Settings::default()
    };
    let (engine, events, played) = play(&dir, settings, &[], series());
    let decodes: Vec<_> = played
        .iter()
        .filter_map(|e| match e {
            EngineEvent::Decode(d) => Some(d.clone()),
            _ => None,
        })
        .collect();
    let near: Vec<_> = decodes
        .iter()
        .filter(|d| d.rx_window)
        .map(|d| d.text.as_str())
        .collect();
    assert_eq!(near, ["CQ R7IW LN35"], "{decodes:?}");
    let id_of = |text: &str| decodes.iter().find(|d| d.text == text).unwrap().id;

    engine.send(EngineCommand::Call(id_of("CQ TA6CQ KN70")));
    let got = until(&events, |e| matches!(e, EngineEvent::Qrz(_)));
    let last_settings = got.iter().rev().find_map(|e| match e {
        EngineEvent::Settings(s) => Some(s.clone()),
        _ => None,
    });
    let s = last_settings.expect("the frequencies moved");
    assert_eq!((s.rx_hz, s.tx_hz), (682, 682));
    let partner = got.iter().rev().find_map(|e| match e {
        EngineEvent::Qso(q) => q.partner.clone(),
        _ => None,
    });
    assert_eq!(partner.map(|p| p.call).as_deref(), Some("TA6CQ"));
    assert!(
        matches!(got.last(), Some(EngineEvent::Qrz(QrzAnswer::Failed { call, .. })) if call == "TA6CQ")
    );

    // "Hold Tx Freq": Tx stays where it is.
    engine.send(EngineCommand::Settings(Box::new(Settings {
        hold_tx: true,
        ..s
    })));
    engine.send(EngineCommand::Call(id_of("CQ DX R6WA LN32")));
    let got = until(&events, |e| matches!(e, EngineEvent::Qrz(_)));
    let s = got.iter().rev().find_map(|e| match e {
        EngineEvent::Settings(s) => Some(s.clone()),
        _ => None,
    });
    assert_eq!(s.map(|s| (s.rx_hz, s.tx_hz)), Some((2096, 682)));

    engine.send(EngineCommand::ResetCounters);
    until(&events, |e| *e == EngineEvent::Hidden(0));

    // "Erase" once: the Rx frequency window is clear, and the band activity can still be
    // answered.
    engine.send(EngineCommand::Erase(1));
    until(&events, |e| *e == EngineEvent::Cleared(1));
    engine.send(EngineCommand::Call(id_of("CQ TA6CQ KN70")));
    until(
        &events,
        |e| matches!(e, EngineEvent::Qrz(QrzAnswer::Failed { call, .. }) if call == "TA6CQ"),
    );
    // Twice: both are clear, and what was in them is no longer there to answer.
    engine.send(EngineCommand::Erase(2));
    until(&events, |e| *e == EngineEvent::Cleared(2));
    engine.send(EngineCommand::Call(id_of("CQ DX R6WA LN32")));
    engine.send(EngineCommand::ResetCounters);
    let got = until(&events, |e| *e == EngineEvent::Hidden(0));
    assert!(
        !got.iter()
            .any(|e| matches!(e, EngineEvent::Qso(_) | EngineEvent::Settings(_))),
        "{got:?}"
    );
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
            samples[start + i] += i32::from(s);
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

/// WSJT-X's "Decode": the last period once more, around the Rx frequency, here beyond the band
/// the decoder searches. The decoder is busy meanwhile, and a notice says what it found.
#[test]
fn decode_takes_the_last_period_again_where_rx_is() {
    let dir = temp_dir("decode-again");
    let rec = dir.join("rec");
    std::fs::create_dir_all(&rec).unwrap();
    let path = rec.join("261204_101500.wav");
    let audio = period_audio(Some("CQ K1ABC FN42"), 1);
    write_wav(&path, &audio);
    let mut settings = Settings {
        rx_hz: 1200,
        ..Settings::default()
    };
    // The band searched stops short of the station.
    settings.decoding.low_hz = 200;
    settings.decoding.high_hz = 1000;
    let (engine, events) = start(&dir, settings);
    let notice = |got: &[EngineEvent]| {
        got.iter().rev().find_map(|e| match e {
            EngineEvent::Notice(n) => Some(n.text.clone()),
            _ => None,
        })
    };
    let busy = |got: &[EngineEvent]| {
        got.iter()
            .filter_map(|e| match e {
                EngineEvent::Decoding(b) => Some(*b),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let again = |rx_hz: Option<u32>| {
        if let Some(hz) = rx_hz {
            engine.send(EngineCommand::RxFrequency(hz));
        }
        engine.send(EngineCommand::DecodeAgain);
        until(
            &events,
            |e| matches!(e, EngineEvent::Notice(n) if n.text.contains("decoded again") || n.text.contains("to decode")),
        )
    };

    let got = again(None);
    assert_eq!(notice(&got).as_deref(), Some("Nothing to decode yet"));
    assert_eq!(busy(&got), [true, false]);

    engine.send(EngineCommand::Playback {
        files: vec![path],
        realtime: false,
    });
    let got = until(&events, |e| *e == EngineEvent::PlaybackDone);
    assert!(!got.iter().any(|e| matches!(e, EngineEvent::Decode(_))));
    assert_eq!(busy(&got), [true, false], "the fast phase");

    // Away from the station, and then on it, where a double-click on the waterfall puts Rx.
    let got = again(None);
    let said = notice(&got);
    assert_eq!(
        said.as_deref(),
        Some("10:15:00 decoded again at 1200 Hz: nothing new")
    );
    let got = again(Some(1500));
    let found: Vec<_> = got
        .iter()
        .filter_map(|e| match e {
            EngineEvent::Decode(d) => Some(d.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1, "{got:?}");
    let d = &found[0];
    assert_eq!(
        (d.text.as_str(), d.wave, d.rx_window, d.time.as_str()),
        ("CQ K1ABC FN42", Wave::Background, true, "101500")
    );
    assert_eq!(
        notice(&got).as_deref(),
        Some("10:15:00 decoded again at 1500 Hz: 1 new message")
    );
    assert_eq!(busy(&got), [true, false]);
    // Its SNR is the one the whole band gives, and not the one 40 Hz of it would.
    let whole = Ft8Session::new().decode(0, &audio);
    assert_eq!(whole.len(), 1);
    let snr = whole[0].snr_db.round() as i32;
    assert!((d.snr - snr).abs() <= 2, "{} dB, {snr} dB", d.snr);

    let got = again(None);
    let said = notice(&got);
    assert_eq!(
        said.as_deref(),
        Some("10:15:00 decoded again at 1500 Hz: nothing new")
    );
}

/// The decoder takes the station at the Rx frequency first, as WSJT-X's takes the one at
/// `nfqso` first: a fast wave that the reply deadline cuts short has the station the operator
/// works, whose frequency a double click puts Rx on.
#[test]
fn the_station_at_the_rx_frequency_is_decoded_first() {
    let rec = temp_dir("rx-first");
    let path = rec.join("261204_101500.wav");
    // A strong CQ at 1000 Hz and a weaker reply at 2000 Hz.
    let mut samples = vec![0i32; 180_000];
    for (text, hz, amplitude) in [
        ("CQ K1ABC FN42", 1000.0, 6000),
        ("UR3PKI W9XYZ RR73", 2000.0, 2000),
    ] {
        let e = encode(mfsk_core::Mode::Ft8, text).unwrap();
        let start = e.tx_buffer_start(12_000);
        for (i, s) in e
            .synthesize_i16(&TxAudio::new(12_000, hz), amplitude)
            .into_iter()
            .enumerate()
        {
            samples[start + i] += i32::from(s);
        }
    }
    write_wav(
        &path,
        &samples.into_iter().map(|s| s as i16).collect::<Vec<_>>(),
    );
    let fast = |rx_hz: u32| {
        let settings = Settings {
            rx_hz,
            ..Settings::default()
        };
        let dir = temp_dir(&format!("rx-first-{rx_hz}"));
        let (_engine, _events, got) = play(&dir, settings, &[], vec![path.clone()]);
        got.iter()
            .filter_map(|e| match e {
                EngineEvent::Decode(d) if d.wave == Wave::Fast => Some(d.text.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(fast(2000), ["UR3PKI W9XYZ RR73", "CQ K1ABC FN42"]);
    assert_eq!(fast(1000), ["CQ K1ABC FN42", "UR3PKI W9XYZ RR73"]);
}

/// WSJT-X's "Enable AP": with the QSO told, the partner's RR73 under the noise at Rx is found by
/// the fast wave, in time to answer it; with AP off it is not.
#[test]
fn the_partners_reply_is_found_under_the_noise() {
    let rec = temp_dir("ap");
    let path = rec.join("261204_101500.wav");
    // Noise of 1000 RMS, the same on every machine, and the RR73 at 1500 Hz, -22 dB in 2500 Hz.
    let mut state = 101u64;
    let mut uniform = move || {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u64 << 24) as f32
    };
    let mut samples: Vec<i16> = (0..180_000)
        .map(|_| (((0..12).map(|_| uniform()).sum::<f32>() - 6.0) * 1000.0) as i16)
        .collect();
    let e = encode(mfsk_core::Mode::Ft8, "UR3PKI W9XYZ RR73").unwrap();
    let start = e.tx_buffer_start(12_000);
    for (a, s) in samples[start..]
        .iter_mut()
        .zip(e.synthesize_i16(&TxAudio::new(12_000, 1500.0), 70))
    {
        *a = a.saturating_add(s);
    }
    write_wav(&path, &samples);
    let fast = |ap: bool| {
        let settings = Settings {
            my_call: "UR3PKI".into(),
            my_grid: "KN29".into(),
            rx_hz: 1500,
            decoding: settings::Decoding {
                ap,
                ..Default::default()
            },
            ..Settings::default()
        };
        let dir = temp_dir(&format!("ap-{ap}"));
        // The R-report goes to W9XYZ next: the QSO waits for the rogers.
        let before = [
            EngineCommand::DxCall("W9XYZ".into()),
            EngineCommand::Select(Tx::Tx3),
        ];
        let (_engine, _events, got) = play(&dir, settings, &before, vec![path.clone()]);
        got.iter()
            .filter_map(|e| match e {
                EngineEvent::Decode(d) if d.wave == Wave::Fast => Some(d.text.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(fast(true), ["UR3PKI W9XYZ RR73"]);
    assert_eq!(fast(false), [] as [String; 0]);
}

/// JTDX's "AGCc": a receiver with its AGC on holds its gain raised until the stations of a
/// period come up, and weak signals are lost to the loud start. Switched on, the start is evened
/// out before the period is decoded, and they are found.
#[test]
fn agcc_evens_out_the_start_of_a_period() {
    let rec = temp_dir("agcc");
    let path = rec.join("261204_101500.wav");
    // Noise of 1000 RMS, the same on every machine, and eight stations at -21 dB in 2500 Hz.
    let mut state = 8u64;
    let mut uniform = move || {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u64 << 24) as f32
    };
    let mut samples: Vec<i16> = (0..180_000)
        .map(|_| (((0..12).map(|_| uniform()).sum::<f32>() - 6.0) * 1000.0) as i16)
        .collect();
    let stations = [
        ("CQ K1ABC FN42", 420.0),
        ("CQ W9XYZ EN52", 760.0),
        ("CQ DL1ABC JO62", 1090.0),
        ("CQ G4ABC IO91", 1410.0),
        ("CQ JA1ABC PM95", 1750.0),
        ("CQ VK2ABC QF56", 2080.0),
        ("CQ PY2ABC GG66", 2400.0),
        ("CQ ZS6ABC KG33", 2730.0),
    ];
    for (text, hz) in stations {
        let e = encode(mfsk_core::Mode::Ft8, text).unwrap();
        let start = e.tx_buffer_start(12_000);
        for (a, s) in samples[start..]
            .iter_mut()
            .zip(e.synthesize_i16(&TxAudio::new(12_000, hz), 80))
        {
            *a = a.saturating_add(s);
        }
    }
    // The receiver's gain: 12 dB up over the pause, let go between 0.64 s and 0.88 s.
    for (i, s) in samples.iter_mut().enumerate().take(10_560) {
        let left = ((10_560 - i) as f32 / 2_880.0).min(1.0);
        let v = f32::from(*s) * 10f32.powf(12.0 * left / 20.0);
        *s = v.round().clamp(-32_768.0, 32_767.0) as i16;
    }
    write_wav(&path, &samples);
    let heard = |agcc: bool| {
        let settings = Settings {
            my_call: "UR3PKI".into(),
            my_grid: "KN29".into(),
            decoding: settings::Decoding {
                agcc,
                ..Default::default()
            },
            ..Settings::default()
        };
        let dir = temp_dir(&format!("agcc-{agcc}"));
        let (_engine, _events, got) = play(&dir, settings, &[], vec![path.clone()]);
        let mut texts: Vec<String> = got
            .iter()
            .filter_map(|e| match e {
                EngineEvent::Decode(d) => Some(d.text.clone()),
                _ => None,
            })
            .collect();
        texts.sort();
        texts.dedup();
        texts
    };
    let (off, on) = (heard(false), heard(true));
    // Measured: four of the eight as the receiver gave them, all eight evened out.
    assert!(off.len() + 2 <= on.len(), "{off:?} and {on:?}");
    assert!(off.iter().all(|t| on.contains(t)), "{off:?} and {on:?}");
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
    let (_engine, _rest, events) = play(&dir, settings, &[EngineCommand::EnableTx], files);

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

/// A `rigctld` that answers as the real one does, for each connection the engine makes, and
/// writes down what it was told but the frequency and the meters read out. It reads no meter.
fn rigctld() -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let log = Arc::new(Mutex::new(Vec::new()));
    let l = log.clone();
    std::thread::spawn(move || {
        let freq = Arc::new(Mutex::new(7_074_000u64));
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let (l, freq) = (l.clone(), freq.clone());
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut out = stream;
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 0 {
                    let cmd = line.trim().to_string();
                    line.clear();
                    let answer = match cmd.split_whitespace().collect::<Vec<_>>().as_slice() {
                        ["f"] => format!("{}\n", freq.lock().unwrap()),
                        ["F", hz] => {
                            *freq.lock().unwrap() = hz.parse().unwrap();
                            "RPRT 0\n".into()
                        }
                        _ => "RPRT 0\n".into(),
                    };
                    if cmd != "f" && !cmd.starts_with("l ") {
                        l.lock().unwrap().push(cmd);
                    }
                    if out.write_all(answer.as_bytes()).is_err() {
                        return;
                    }
                }
            });
        }
    });
    (port, log)
}

fn rig_status(events: &EngineEvents, f: impl Fn(&RigStatus) -> bool) -> RigStatus {
    match until(events, |e| matches!(e, EngineEvent::Rig(s) if f(s))).pop() {
        Some(EngineEvent::Rig(s)) => s,
        other => panic!("until() ends with the status awaited, not {other:?}"),
    }
}

/// WSJT-X's "Test CAT" and "Test PTT": the transceiver runs with settings not kept yet; PTT
/// goes on with nothing to transmit, and "Halt Tx" releases it; the end of the test puts the
/// settings' own transceiver back, here none.
#[test]
fn test_cat_and_test_ptt() {
    let dir = temp_dir("test-cat");
    let (engine, events) = start(&dir, Settings::default());
    let (port, log) = rigctld();
    let rig = settings::Rig {
        kind: RigKind::Rigctld,
        port,
        ptt: PttMethod::Cat,
        poll_ms: 100,
        ..settings::Rig::default()
    };
    engine.send(EngineCommand::TestCat(Some(Box::new(rig))));
    rig_status(&events, |s| s.connected && s.dial_hz == 7_074_000);
    engine.send(EngineCommand::TestPtt(true));
    rig_status(&events, |s| s.ptt);
    engine.send(EngineCommand::HaltTx);
    rig_status(&events, |s| s.connected && !s.ptt);
    engine.send(EngineCommand::TestCat(None));
    rig_status(&events, |s| *s == RigStatus::default());
    // PTT on once, and off from "Halt Tx" and from the end of the test, whatever the state.
    let told = log.lock().unwrap().clone();
    assert_eq!(told[0], "T 1");
    assert!(
        told.len() > 1 && told[1..].iter().all(|c| c == "T 0"),
        "{told:?}"
    );
    engine.send(EngineCommand::TestPtt(true));
    engine.send(EngineCommand::Shutdown);
    until(&events, |e| *e == EngineEvent::Stopped);
    assert_eq!(*log.lock().unwrap(), told, "no transceiver, no PTT");
    let kept = settings::load(&dir).settings;
    assert_eq!(kept.rig.kind, RigKind::None, "the test is not kept");
    assert_eq!(kept.dial_hz, 7_074_000, "the dial followed the transceiver");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Hamlib library, or `None` where there is none and the test is not required to have it:
/// `FTS_HAMLIB`, or the system's.
fn hamlib() -> Option<String> {
    let path = std::env::var("FTS_HAMLIB").unwrap_or_default();
    match fts_engine::hamlib::Hamlib::load(&path) {
        Ok(_) => Some(path),
        Err(e) if std::env::var_os("FTS_HAMLIB_REQUIRED").is_some() => panic!("{e}"),
        Err(_) => None,
    }
}

/// A transceiver through the Hamlib library, its "Dummy": the dial goes to it and comes back
/// from it, and PTT goes on and off.
#[test]
fn a_transceiver_through_the_hamlib_library() {
    let Some(path) = hamlib() else { return };
    let dir = temp_dir("hamlib");
    let rig = settings::Rig {
        kind: RigKind::Hamlib,
        model: 1,
        model_name: "Hamlib Dummy".into(),
        hamlib: path,
        ptt: PttMethod::Cat,
        poll_ms: 100,
        meters: true,
        ..settings::Rig::default()
    };
    let (engine, events) = start(
        &dir,
        Settings {
            rig,
            ..Settings::default()
        },
    );
    rig_status(&events, |s| s.connected && s.error.is_none());
    engine.send(EngineCommand::Dial(7_074_000));
    rig_status(&events, |s| s.dial_hz == 7_074_000);
    engine.send(EngineCommand::TestPtt(true));
    // The "Dummy" reads every meter.
    let s = rig_status(&events, |s| {
        s.ptt && !s.meters.is_empty() && s.meters.iter().all(|m| m.value.is_some())
    });
    let kinds: Vec<_> = s.meters.iter().map(|m| m.kind).collect();
    assert_eq!(kinds, MeterKind::ALL);
    engine.send(EngineCommand::HaltTx);
    let s = rig_status(&events, |s| s.connected && !s.ptt);
    assert!(s.meters.iter().all(|m| m.value.is_none()), "{s:?}");
    engine.send(EngineCommand::Shutdown);
    until(&events, |e| *e == EngineEvent::Stopped);
    let _ = std::fs::remove_dir_all(&dir);
}
