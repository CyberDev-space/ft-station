// SPDX-License-Identifier: GPL-3.0-only
//! FT Station in a desktop window. Closing the window, Ctrl+C or the system ending the program
//! stops transmitting and releases PTT first. While the settings open it to the local network,
//! the web build's page is served beside the window, as a second interface of the same engine.

// No console window behind the program's own on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![forbid(unsafe_code)]
#![expect(
    clippy::print_stderr,
    reason = "the console is where the program says why it could not start"
)]

use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use eframe::egui;
use ft_station_desktop::{Lang, Station, Words};
use ft_station_web::{Access, DEFAULT_PORT, Hub, serve_to_network_by_setting};
use fts_engine::api::{Level, Notice};
use fts_engine::{Engine, EngineCommand, EngineEvent, EngineEvents, Options};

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
        cty_fallbacks: fts_engine::settings::cty_files(),
        speaker: true,
    }) {
        Ok(started) => started,
        Err(e) => {
            eprintln!("ft-station-desktop: the engine: {e}");
            return ExitCode::FAILURE;
        }
    };
    // Kept until the window closes: the server of the page runs on it.
    let (events, _web) = match web_page(&engine, events) {
        Ok(started) => started,
        Err(e) => {
            eprintln!("ft-station-desktop: the web page: {e}");
            return ExitCode::FAILURE;
        }
    };
    if args.monitor {
        engine.send(EngineCommand::Monitor(true));
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!(
                "FT Station {} by {}",
                fts_engine::VERSION,
                ft_station_desktop::AUTHOR
            ))
            .with_app_id("ft-station")
            .with_inner_size([1280.0, 860.0])
            .with_min_inner_size([980.0, 640.0])
            .with_icon(Arc::new(icon(128))),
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
            // The title bar's icon drawn at the very size Windows shows it, 16 px at 100 % and
            // 24 at 150 %: shrunk from 128 px it is out of focus. The taskbar, the desktop and
            // Explorer show the exe's own, `assets/ft-station.ico`.
            #[cfg(windows)]
            {
                let scale = cc.egui_ctx.input(|i| i.viewport().native_pixels_per_point);
                let small = (16.0 * scale.unwrap_or(1.0)).round() as usize;
                cc.egui_ctx
                    .send_viewport_cmd(egui::ViewportCommand::Icon(Some(Arc::new(icon(small)))));
            }
            Ok(Box::new(Station::new(engine, events, Lang::of_system())))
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

/// The web build's page beside the window (`ft_station_web`), served to the local network while
/// the settings open it to it ([`fts_engine::settings::Web::lan`]) and to no one otherwise. Every
/// event goes to the page's server first, then to the window it returns; what the server has to
/// tell the operator goes through the engine, to the window and the pages alike. The runtime it
/// returns runs the server.
fn web_page(
    engine: &Engine,
    events: EngineEvents,
) -> io::Result<(EngineEvents, tokio::runtime::Runtime)> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("web")
        .enable_all()
        .build()?;
    let hub = Hub::new({
        let sender = engine.sender();
        move |c| {
            sender.send(c);
        }
    });
    let (lan, lan_set) = tokio::sync::watch::channel(false);
    let events = events.tee({
        let hub = hub.clone();
        move |e| {
            if let EngineEvent::Started { settings, .. } | EngineEvent::Settings(settings) = e {
                let on = settings.web.lan;
                lan.send_if_modified(|was| std::mem::replace(was, on) != on);
            }
            hub.publish(e);
        }
    })?;
    let say = {
        let sender = engine.sender();
        move |level: Level, text: String| {
            sender.send(EngineCommand::Notice(Notice { level, text }));
        }
    };
    runtime.spawn(async move {
        let served =
            serve_to_network_by_setting(DEFAULT_PORT, hub, Access::default(), lan_set, say);
        if let Err(e) = served.await {
            eprintln!("ft-station-desktop: the web page: {e}");
        }
    });
    Ok((events, runtime))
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

/// The program's own icon, the window's: [`draw_icon`] at `n` px.
fn icon(n: usize) -> egui::IconData {
    egui::IconData {
        rgba: draw_icon(n),
        width: n as u32,
        height: n as u32,
    }
}

/// FT8's Costas array, the tones of its sync blocks: the heights of the bars under the letters.
const COSTAS: [u8; 7] = [3, 1, 4, 0, 6, 5, 2];
/// The square's blue at its top and at its bottom, `#1552c0` and `#051d52`.
const BLUE: [[f32; 3]; 2] = [[21.0, 82.0, 192.0], [5.0, 29.0, 82.0]];
/// The letters' and the bars' yellow, `#ffd500`, and their glow's, `#ffc800`.
const YELLOW: [f32; 3] = [255.0, 213.0, 0.0];
const GLOW: [f32; 3] = [255.0, 200.0, 0.0];

/// The icon at `n` px, RGBA: "FT" in yellow over a row of bars, the tones of FT8, on a square of
/// blue darkening downwards. It is drawn in units of 64 a side, its straight edges on whole
/// pixels: an edge across a pixel leaves it part yellow, part blue, and at the 16 to 48 px of
/// the title bar, the taskbar and the desktop the letters would look out of focus. So each stroke
/// keeps one width in whole pixels and the bars one pitch; below 64 px the corners of the letters
/// and the bars are square and nothing glows, and at 16 px, too small for seven bars apart, the
/// letters take the bars' place. The page's icon (`index.html`), `assets/ft-station.ico` and
/// `assets/ft-station.png` are the same drawing.
fn draw_icon(n: usize) -> Vec<u8> {
    let size = n as f32;
    let scale = size / 64.0;
    // A length or a place in units, in whole pixels.
    let px = |units: f32| (units * scale).round();
    let small = n < 64;
    let corner = |units: f32| if small { 0.0 } else { units * scale };
    let bars = n >= 20;
    // The letters, each stroke a box with rounded corners: (x0, y0, x1, y1, radius), in pixels.
    let stroke = px(7.0).max(1.0);
    let top = px(10.0);
    let bottom = if bars { px(40.0) } else { size - top };
    let (f, arm, t0, t1) = (px(11.0), px(29.0), px(32.0), px(54.0));
    // The F's middle bar, a little shorter and thinner than its top one.
    let middle = top + ((bottom - top) * 0.4).round();
    let (short, thin) = (px(26.0).min(arm - 1.0), px(6.3).max(1.0));
    let stem = t0 + ((t1 - t0 - stroke) / 2.0).floor();
    let r = corner(1.6);
    let mut boxes = vec![
        (f, top, f + stroke, bottom, r),
        (f, top, arm, top + stroke, r),
        (f, middle, short, middle + thin, r),
        (t0, top, t1, top + stroke, r),
        (stem, top, stem + stroke, bottom, r),
    ];
    if bars {
        // A whole pixel between the bars at least, the row of them under the letters.
        let gap = px(1.2).max(1.0);
        let pitch = px(43.0 / 7.0).max(gap + 1.0);
        let left = f + ((t1 - f - (7.0 * pitch - gap)) / 2.0).floor();
        let base = px(54.0);
        for (k, tone) in COSTAS.iter().enumerate() {
            let x0 = left + k as f32 * pitch;
            let height = px(2.2 + f32::from(*tone) * 1.05).max(1.0);
            boxes.push((x0, base - height, x0 + pitch - gap, base, corner(0.9)));
        }
    }
    let inset = px(2.0);
    let square = (inset, inset, size - inset, size - inset, 13.0 * scale);
    let shine = if small { 0.0 } else { 0.45 };
    let mut rgba = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let square = (0.5 - rounded_box(p, square)).clamp(0.0, 1.0);
            let d = boxes
                .iter()
                .map(|b| rounded_box(p, *b))
                .fold(f32::MAX, f32::min);
            let ink = (0.5 - d).clamp(0.0, 1.0);
            // The yellow glows around the letters and the bars.
            let glow = shine * (-(d.max(0.0) / scale / 1.6).powi(2)).exp();
            let color = |c: usize| {
                let blue = lerp(BLUE[0][c], BLUE[1][c], p.1 / size);
                lerp(lerp(blue, GLOW[c], glow), YELLOW[c], ink)
            };
            rgba.extend([color(0), color(1), color(2), square * 255.0].map(|v| v.round() as u8));
        }
    }
    rgba
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// From a point to a box with rounded corners, `(x0, y0, x1, y1, radius)`: negative inside.
fn rounded_box(p: (f32, f32), b: (f32, f32, f32, f32, f32)) -> f32 {
    let (x0, y0, x1, y1, r) = b;
    let qx = (p.0 - (x0 + x1) / 2.0).abs() - (x1 - x0) / 2.0 + r;
    let qy = (p.1 - (y0 + y1) / 2.0).abs() - (y1 - y0) / 2.0 + r;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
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
    fn the_icon_is_ft_in_yellow_over_the_tones_of_ft8_on_blue() {
        let icon = icon(128);
        assert_eq!(icon.rgba.len(), 128 * 128 * 4);
        // At a point in the drawing's units of 64.
        let at = |x: usize, y: usize| &icon.rgba[(y * 2 * 128 + x * 2) * 4..][..4];
        assert_eq!(at(0, 0)[3], 0, "the corner is rounded off");
        assert_eq!(at(14, 25), [255, 213, 0, 255], "the F");
        assert_eq!(at(43, 25), [255, 213, 0, 255], "the T");
        let sky = at(30, 34);
        assert!(
            sky[2] > 100 && sky[0] < 30 && sky[3] == 255,
            "blue: {sky:?}"
        );
        // The fifth bar is the highest tone, the fourth the lowest.
        assert_eq!(at(38, 47), [255, 213, 0, 255]);
        assert!(at(32, 47)[2] > 60, "{:?}", at(32, 47));
    }

    /// At the sizes of the title bar, the taskbar and the desktop no pixel is part yellow and
    /// part blue, and the seven bars stand apart: an edge across a pixel blurs it.
    #[test]
    fn the_small_icons_are_sharp() {
        const INK: [u8; 3] = [255, 213, 0];
        for n in [16, 20, 24, 32, 40, 48] {
            let rgba = draw_icon(n);
            let at = |x: usize, y: usize| &rgba[(y * n + x) * 4..][..4];
            let ink = |x: usize, y: usize| at(x, y)[..3] == INK;
            for y in 0..n {
                for x in 0..n {
                    // Inside the square, the yellow or the blue alone: no red in the blue.
                    let p = at(x, y);
                    assert!(
                        p[3] < 255 || ink(x, y) || p[0] <= 21,
                        "{n} px, ({x}, {y}): {p:?}"
                    );
                }
            }
            if n >= 20 {
                let row = (0..n).rev().find(|y| (0..n).any(|x| ink(x, *y))).unwrap();
                let bars = (0..n)
                    .filter(|x| ink(*x, row) && (*x == 0 || !ink(x - 1, row)))
                    .count();
                assert_eq!(bars, 7, "{n} px");
            }
        }
    }

    const ICO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/ft-station.ico");
    const PNG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/ft-station.png");
    /// The sizes Windows asks an exe's icon for.
    const ICO_SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

    fn encode(n: u32) -> Vec<u8> {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, n, n);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&draw_icon(n as usize)).unwrap();
        writer.finish().unwrap();
        png
    }

    fn decode(png: &[u8]) -> (u32, Vec<u8>) {
        let mut reader = png::Decoder::new(io::Cursor::new(png)).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut pixels).unwrap();
        assert_eq!(frame.color_type, png::ColorType::Rgba);
        pixels.truncate(frame.buffer_size());
        (frame.width, pixels)
    }

    /// `assets/ft-station.ico`, the exe's icon on Windows, and `assets/ft-station.png` are
    /// [`draw_icon`] at their sizes, but for a step of rounding: a change of the drawing is to be
    /// written into them by `draw_the_icon_files`.
    #[test]
    fn the_icon_files_are_the_drawing() {
        let same = |png: &[u8]| {
            let (n, pixels) = decode(png);
            let drawn = draw_icon(n as usize);
            assert!(
                pixels.len() == drawn.len()
                    && pixels.iter().zip(&drawn).all(|(a, b)| a.abs_diff(*b) <= 1),
                "{n} px: not the drawing; cargo test -p ft-station-desktop --bin ft-station-desktop -- --ignored draw_the_icon_files"
            );
            n
        };
        let ico = std::fs::read(ICO).unwrap();
        let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
        let sizes: Vec<u32> = (0..count)
            .map(|i| {
                let entry = &ico[6 + 16 * i..][..16];
                let length = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
                let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
                same(&ico[offset..][..length])
            })
            .collect();
        assert_eq!(sizes, ICO_SIZES);
        assert_eq!(same(&std::fs::read(PNG).unwrap()), 256);
    }

    #[test]
    #[ignore = "writes the icon's files in assets/: run it once the drawing changes"]
    fn draw_the_icon_files() {
        let images: Vec<Vec<u8>> = ICO_SIZES.iter().map(|n| encode(*n)).collect();
        let count = u16::try_from(images.len()).unwrap();
        let mut ico = [0, 0, 1, 0].to_vec();
        ico.extend(count.to_le_bytes());
        let mut offset = 6 + 16 * images.len();
        for (n, png) in ICO_SIZES.iter().zip(&images) {
            // 256 is written as 0.
            let side = u8::try_from(*n % 256).unwrap();
            ico.extend([side, side, 0, 0, 1, 0, 32, 0]);
            ico.extend(u32::try_from(png.len()).unwrap().to_le_bytes());
            ico.extend(u32::try_from(offset).unwrap().to_le_bytes());
            offset += png.len();
        }
        for png in &images {
            ico.extend(png);
        }
        std::fs::write(ICO, ico).unwrap();
        std::fs::write(PNG, encode(256)).unwrap();
    }
}
