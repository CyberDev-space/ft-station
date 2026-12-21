// SPDX-License-Identifier: GPL-3.0-only
//! The engine with no interface: what it hears, printed as WSJT-X's band activity.
//!
//! ```text
//! cargo run --release -p fts-engine --example headless                 # the sound card
//! cargo run --release -p fts-engine --example headless -- a.wav b.wav  # recordings
//! cargo run --release -p fts-engine --example headless -- --realtime a.wav b.wav
//! cargo run --release -p fts-engine --example headless -- --config DIR --seconds 60
//! ```
//!
//! It never transmits: nothing here gives the permission.

#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "an example that prints what the engine says"
)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use fts_engine::api::Level;
use fts_engine::{Engine, EngineCommand, EngineEvent, Options};

fn main() -> std::io::Result<()> {
    let mut files = Vec::new();
    let mut realtime = false;
    let mut config_dir = None;
    let mut seconds = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--realtime" => realtime = true,
            "--config" => config_dir = args.next().map(PathBuf::from),
            "--seconds" => seconds = args.next().and_then(|s| s.parse::<u64>().ok()),
            _ => files.push(PathBuf::from(a)),
        }
    }
    let cty_fallbacks = fts_engine::settings::cty_files();
    let (engine, events) = Engine::start(Options {
        config_dir,
        cty_fallbacks,
        speaker: false,
    })?;
    if files.is_empty() {
        engine.send(EngineCommand::Monitor(true));
    } else {
        engine.send(EngineCommand::Playback { files, realtime });
    }
    let until = seconds.map(|s| Instant::now() + Duration::from_secs(s));
    let mut last_level = Instant::now();
    loop {
        if until.is_some_and(|u| Instant::now() >= u) {
            break;
        }
        let Some(event) = events.recv_timeout(Duration::from_millis(200)) else {
            continue;
        };
        match event {
            EngineEvent::Started {
                version,
                config_dir,
                settings,
            } => println!(
                "ft-station {version}, {} {} Hz, settings in {}",
                settings.mode.name(),
                settings.dial_hz,
                config_dir.display()
            ),
            EngineEvent::Decode(d) => println!(
                "{} {:>3} {:>4.1} {:>4} {} {}{}",
                d.time,
                d.snr,
                d.dt,
                d.freq,
                if d.mode == fts_engine::api::Mode::Ft8 {
                    "~"
                } else {
                    "+"
                },
                d.text,
                d.apriori.map(|a| format!("  a{a}")).unwrap_or_default()
            ),
            EngineEvent::Period(p) => {
                let s = p.start_ms.div_euclid(1000) % 86_400;
                let tx = if p.transmitted {
                    "  transmitted in"
                } else {
                    ""
                };
                println!("------ {:02}{:02}{:02}{tx}", s / 3600, s / 60 % 60, s % 60);
            }
            EngineEvent::Level(l) if last_level.elapsed() >= Duration::from_secs(5) => {
                last_level = Instant::now();
                println!(
                    "-- level: rms {:.1} dBFS, peak {:.1} dBFS, clipped {:.3} %",
                    l.rms_db,
                    l.peak_db,
                    100.0 * l.clipped
                );
            }
            EngineEvent::Notice(n) => {
                let level = match n.level {
                    Level::Info => "info",
                    Level::Warning => "warning",
                    Level::Error => "error",
                };
                eprintln!("{level}: {}", n.text);
            }
            EngineEvent::PlaybackDone => break,
            _ => {}
        }
    }
    Ok(())
}
