// SPDX-License-Identifier: GPL-3.0-only
//! FT Station in a desktop window laid out like WSJT-X's main window. Closing the window, Ctrl+C
//! or the system ending the program stops transmitting and releases PTT first.

// No console window behind the program's own on Windows, as WSJT-X has none.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use eframe::egui;
use ft_station_desktop::{PREFS_KEY, Prefs, Station};
use fts_engine::{Engine, EngineCommand, Options};

const USAGE: &str = "\
usage: ft-station-desktop [--config DIR] [--no-monitor]

  --config DIR   settings, log and cty.dat in DIR instead of the system's configuration folder
  --no-monitor   do not listen to the sound card at start";

struct Args {
    config_dir: Option<PathBuf>,
    monitor: bool,
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut a = Args {
        config_dir: None,
        monitor: true,
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => {
                let dir = args.next().ok_or("--config needs a value")?;
                a.config_dir = Some(PathBuf::from(dir));
            }
            "--no-monitor" => a.monitor = false,
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(a)
}

fn main() -> ExitCode {
    let args = match parse(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(why) => {
            if !why.is_empty() {
                eprintln!("ft-station-desktop: {why}");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let (engine, events) = match Engine::start(Options {
        config_dir: args.config_dir,
        cty_fallbacks: fts_engine::settings::wsjtx_cty_files(),
    }) {
        Ok(started) => started,
        Err(e) => {
            eprintln!("ft-station-desktop: the engine: {e}");
            return ExitCode::FAILURE;
        }
    };
    if args.monitor {
        engine.send(EngineCommand::Monitor(true));
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("FT Station {}", fts_engine::VERSION))
            .with_app_id("ft-station")
            .with_inner_size([1280.0, 860.0])
            .with_min_inner_size([980.0, 640.0])
            .with_icon(Arc::new(icon())),
        #[cfg(windows)]
        wgpu_options: direct3d(),
        ..Default::default()
    };
    let run = eframe::run_native(
        "ft-station",
        options,
        Box::new(move |cc| {
            // Ctrl+C, or the system ending the program: PTT released at once, then the window
            // closes as by its own button and the engine goes with it.
            let ctx = cc.egui_ctx.clone();
            let halt = engine.sender();
            let _ = ctrlc::set_handler(move || {
                halt.send(EngineCommand::HaltTx);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                ctx.request_repaint();
            });
            let prefs: Prefs = cc
                .storage
                .and_then(|s| eframe::get_value(s, PREFS_KEY))
                .unwrap_or_default();
            Ok(Box::new(Station::new(engine, events, prefs)))
        }),
    );
    match run {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ft-station-desktop: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Windows: the window drawn with Direct3D 12, and OpenGL behind it, rather than with wgpu's
/// first choice, Vulkan. The Vulkan driver of the lab machine's Intel UHD 630 (31.0.101.2140)
/// crashed the program at its start in a remote desktop session. `WGPU_BACKEND` still chooses.
#[cfg(windows)]
fn direct3d() -> eframe::WgpuConfiguration {
    use eframe::egui_wgpu::WgpuSetup;
    use eframe::wgpu::Backends;
    let mut options = eframe::WgpuConfiguration::default();
    if Backends::from_env().is_none()
        && let WgpuSetup::CreateNew(setup) = &mut options.wgpu_setup
    {
        setup.instance_descriptor.backends = Backends::DX12 | Backends::GL;
    }
    options
}

/// The program's own icon, the web page's: a trace across a dark square.
fn icon() -> egui::IconData {
    const N: usize = 64;
    // The web icon's path, in its 32 units.
    const TRACE: [(f32, f32); 7] = [
        (5.0, 22.0),
        (9.0, 22.0),
        (12.0, 10.0),
        (16.0, 26.0),
        (19.0, 16.0),
        (21.0, 22.0),
        (27.0, 22.0),
    ];
    let scale = N as f32 / 32.0;
    let mut rgba = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        for x in 0..N {
            let (px, py) = ((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale);
            // The square, its corners rounded by 6.
            let (qx, qy) = ((px - 16.0).abs() - 10.0, (py - 16.0).abs() - 10.0);
            let outside = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - 6.0;
            let square = (0.5 - outside * scale).clamp(0.0, 1.0);
            // The trace, 2.4 wide.
            let d = TRACE
                .windows(2)
                .map(|w| distance((px, py), w[0], w[1]))
                .fold(f32::MAX, f32::min);
            let trace = (0.5 - (d - 1.2) * scale).clamp(0.0, 1.0);
            let mix =
                |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * trace).round() as u8;
            rgba.extend([
                mix(0x10, 0x46),
                mix(0x18, 0xd3),
                mix(0x26, 0x9a),
                (square * 255.0).round() as u8,
            ]);
        }
    }
    egui::IconData {
        rgba,
        width: N as u32,
        height: N as u32,
    }
}

/// From a point to a segment.
fn distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arguments_are_the_web_builds_own() {
        let args = |list: &[&str]| parse(list.iter().map(|s| s.to_string()));
        let a = args(&[]).unwrap();
        assert!(a.monitor && a.config_dir.is_none());
        let a = args(&["--config", "/tmp/fts", "--no-monitor"]).unwrap();
        assert_eq!(a.config_dir, Some(PathBuf::from("/tmp/fts")));
        assert!(!a.monitor);
        assert!(args(&["--config"]).is_err());
        assert!(args(&["--listen", "0.0.0.0:1"]).is_err());
    }

    #[test]
    fn the_icon_is_a_dark_square_with_a_green_trace() {
        let icon = icon();
        assert_eq!(icon.rgba.len(), 64 * 64 * 4);
        let at = |x: usize, y: usize| &icon.rgba[(y * 64 + x) * 4..][..4];
        assert_eq!(at(0, 0)[3], 0, "the corner is rounded off");
        assert_eq!(at(32, 4), [0x10, 0x18, 0x26, 255]);
        assert_eq!(at(10, 44)[1], 0xd3, "on the trace");
    }
}
