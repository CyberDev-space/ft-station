// SPDX-License-Identifier: GPL-3.0-only
//! The waterfall: the spectrum lines the engine sends, the newest at the top, over the audio band
//! the decoder searches, under a scale with the Rx and Tx frequencies marked as WSJT-X marks them.
//!
//! The lines go into a texture used as a ring: each new line overwrites the oldest row, one row is
//! sent to the graphics card, and the picture is drawn from two parts of the ring. It is what the
//! web page does by shifting its canvas a line down (rule 8), without moving the rest.

use std::collections::VecDeque;

use eframe::egui::{
    self, Align2, Color32, ColorImage, FontId, Rect, Sense, Stroke, TextureOptions, pos2, vec2,
};
use fts_engine::View;
use fts_engine::api::{Mode, SpectrumRow};

/// Lines shown: ten seconds and more at the engine's pace.
pub const ROWS: usize = 150;
/// The height of the scale above the lines.
pub const SCALE: f32 = 22.0;
/// Crisp bins, and no blending across the seam of the ring.
const OPTIONS: TextureOptions = TextureOptions::NEAREST;

const SCALE_BG: Color32 = Color32::from_rgb(0x0b, 0x10, 0x18);
const TICK: Color32 = Color32::from_rgb(0x6d, 0x7b, 0x8f);
const TICK_TEXT: Color32 = Color32::from_rgb(0xaa, 0xb6, 0xc6);
const RX_MARK: Color32 = Color32::from_rgb(0x2f, 0xbf, 0x5c);
const TX_MARK: Color32 = Color32::from_rgb(0xff, 0x5a, 0x4f);

/// A click on the waterfall: the frequency under it, and which of Rx and Tx it moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Click {
    pub hz: u32,
    pub rx: bool,
    pub tx: bool,
}

/// The bins shown for the band decoded: a hundred hertz beyond each edge, and 64 bins at least.
pub fn bins(hz_per_bin: f32, low_hz: u32, high_hz: u32) -> (usize, usize) {
    let lo = ((low_hz as f32 - 100.0) / hz_per_bin).floor().max(0.0) as usize;
    let hi = (((high_hz as f32 + 100.0) / hz_per_bin).ceil() as usize).max(lo + 64);
    (lo, hi)
}

/// Night blue to white through cyan, yellow and red, brightest where strongest: the web page's
/// own scale, so both builds show the band alike.
pub fn palette() -> [Color32; 256] {
    const STOPS: [[u8; 4]; 8] = [
        [0, 4, 6, 18],
        [60, 14, 34, 110],
        [110, 24, 112, 210],
        [150, 40, 200, 200],
        [190, 236, 232, 60],
        [225, 250, 120, 30],
        [245, 240, 40, 40],
        [255, 255, 255, 255],
    ];
    let mut p = [Color32::BLACK; 256];
    for (v, c) in p.iter_mut().enumerate() {
        let i = STOPS
            .windows(2)
            .position(|w| v <= w[1][0] as usize)
            .unwrap_or(STOPS.len() - 2);
        let (a, b) = (STOPS[i], STOPS[i + 1]);
        let f = ((v as f32 - a[0] as f32) / (b[0] as f32 - a[0] as f32)).clamp(0.0, 1.0);
        let ch = |k: usize| (a[k] as f32 + f * (b[k] as f32 - a[k] as f32)).round() as u8;
        *c = Color32::from_rgb(ch(1), ch(2), ch(3));
    }
    p
}

/// The frequency under `x` of a waterfall `width` wide showing `bins`.
pub fn hz_at(x: f32, width: f32, bins: (usize, usize), hz_per_bin: f32) -> u32 {
    let f = (x / width).clamp(0.0, 1.0);
    ((bins.0 as f32 + f * (bins.1 - bins.0) as f32) * hz_per_bin).round() as u32
}

pub struct Waterfall {
    palette: [Color32; 256],
    texture: Option<egui::TextureHandle>,
    bins: (usize, usize),
    /// The row of the texture the newest line is in.
    head: usize,
    /// Lines come in with the events and go into the texture when the window is drawn.
    pending: VecDeque<SpectrumRow>,
}

impl Default for Waterfall {
    fn default() -> Self {
        Waterfall {
            palette: palette(),
            texture: None,
            bins: (0, 0),
            head: 0,
            pending: VecDeque::new(),
        }
    }
}

impl Waterfall {
    /// A line from the engine.
    pub fn add(&mut self, row: &SpectrumRow) {
        self.pending.push_back(row.clone());
        if self.pending.len() > ROWS {
            self.pending.pop_front();
        }
    }

    /// Lines received and not yet drawn.
    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    /// The lines received into the texture. A new band starts it afresh.
    pub fn flush(&mut self, ctx: &egui::Context, view: &View) {
        let d = &view.settings.decoding;
        let bins = bins(view.hz_per_bin, d.low_hz, d.high_hz);
        let width = bins.1 - bins.0;
        if self.texture.is_none() || bins != self.bins {
            self.bins = bins;
            self.head = 0;
            let image = ColorImage::filled([width, ROWS], self.palette[0]);
            self.texture = Some(ctx.load_texture("waterfall", image, OPTIONS));
        }
        let Some(texture) = self.texture.as_mut() else {
            return;
        };
        for row in self.pending.drain(..) {
            let pixels = (bins.0..bins.1)
                .map(|b| self.palette[usize::from(row.bins.get(b).copied().unwrap_or(0))])
                .collect();
            self.head = (self.head + ROWS - 1) % ROWS;
            texture.set_partial([0, self.head], ColorImage::new([width, 1], pixels), OPTIONS);
        }
    }

    /// The scale and the lines under it, `height` high. A click picks the frequencies as on
    /// WSJT-X's waterfall: Rx; Tx with Shift or the right button; both with Ctrl.
    pub fn show(&self, ui: &mut egui::Ui, view: &View, name: &str, height: f32) -> Option<Click> {
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(vec2(width, SCALE + height), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, name));
        let painter = ui.painter_at(rect);
        let scale = Rect::from_min_size(rect.min, vec2(width, SCALE));
        let lines = Rect::from_min_max(pos2(rect.left(), scale.bottom()), rect.max);
        let (lo, hi) = self.bins;
        let hz0 = lo as f32 * view.hz_per_bin;
        let hz1 = hi as f32 * view.hz_per_bin;
        let x = |hz: f32| rect.left() + (hz - hz0) / (hz1 - hz0) * width;

        painter.rect_filled(scale, 0.0, SCALE_BG);
        let mut f = (hz0 / 100.0).ceil() * 100.0;
        while f <= hz1 {
            let big = (f as u32).is_multiple_of(500);
            let top = scale.bottom() - if big { 14.0 } else { 11.0 };
            painter.vline(x(f), top..=scale.bottom() - 8.0, Stroke::new(1.0, TICK));
            if big {
                painter.text(
                    pos2(x(f), scale.top() + 1.0),
                    Align2::CENTER_TOP,
                    format!("{f}"),
                    FontId::proportional(11.0),
                    TICK_TEXT,
                );
            }
            f += 100.0;
        }
        let s = &view.settings;
        let mark = if s.mode == Mode::Ft4 { 83.3 } else { 50.0 };
        for (hz, colour, bottom) in [(s.rx_hz, RX_MARK, 4.0), (s.tx_hz, TX_MARK, 1.0)] {
            let left = x(hz as f32);
            let right = x(hz as f32 + mark).max(left + 2.0);
            let y = scale.bottom() - bottom;
            painter.rect_filled(
                Rect::from_min_max(pos2(left, y - 3.0), pos2(right, y)),
                0.0,
                colour,
            );
        }

        match &self.texture {
            Some(texture) => {
                // Newest at the top: the rows from the head down, then those above it.
                let split = self.head as f32 / ROWS as f32;
                let y = lines.top() + lines.height() * (1.0 - split);
                let uv = |v0: f32, v1: f32| Rect::from_min_max(pos2(0.0, v0), pos2(1.0, v1));
                let top = Rect::from_min_max(lines.min, pos2(lines.right(), y));
                painter.image(texture.id(), top, uv(split, 1.0), Color32::WHITE);
                if self.head > 0 {
                    let bottom = Rect::from_min_max(pos2(lines.left(), y), lines.max);
                    painter.image(texture.id(), bottom, uv(0.0, split), Color32::WHITE);
                }
            }
            None => {
                painter.rect_filled(lines, 0.0, self.palette[0]);
            }
        }

        if let Some(p) = response.hover_pos() {
            let hz = hz_at(p.x - rect.left(), width, self.bins, view.hz_per_bin);
            painter.vline(
                p.x,
                lines.y_range(),
                Stroke::new(1.0, Color32::from_white_alpha(90)),
            );
            painter.text(
                pos2(p.x + 4.0, lines.top() + 2.0),
                Align2::LEFT_TOP,
                format!("{hz} Hz"),
                FontId::proportional(11.0),
                Color32::WHITE,
            );
        }

        let secondary = response.secondary_clicked();
        if !response.clicked() && !secondary {
            return None;
        }
        let pos = response.interact_pointer_pos()?;
        let m = ui.input(|i| i.modifiers);
        let tx = m.shift || secondary;
        Some(Click {
            hz: hz_at(pos.x - rect.left(), width, self.bins, view.hz_per_bin),
            rx: m.command || !tx,
            tx: m.command || tx,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_band_shown_is_the_band_decoded_and_a_little_more() {
        let hz = 12_000.0 / 4096.0;
        let (lo, hi) = bins(hz, 200, 3000);
        assert_eq!((lo, hi), (34, 1059));
        assert!(lo as f32 * hz <= 100.0 && hi as f32 * hz >= 3100.0);
        assert_eq!(
            bins(hz, 0, 0),
            (0, 64),
            "a band too narrow still shows 64 bins"
        );
    }

    #[test]
    fn the_palette_runs_from_night_to_white() {
        let p = palette();
        assert_eq!(p[0], Color32::from_rgb(4, 6, 18));
        assert_eq!(p[60], Color32::from_rgb(14, 34, 110));
        assert_eq!(p[255], Color32::WHITE);
        let brightness = |c: Color32| u32::from(c.r()) + u32::from(c.g()) + u32::from(c.b());
        assert!(brightness(p[200]) > brightness(p[100]));
    }

    #[test]
    fn a_click_reads_the_frequency_under_it() {
        let hz = 12_000.0 / 4096.0;
        let b = bins(hz, 200, 3000);
        assert_eq!(hz_at(0.0, 1000.0, b, hz), 100);
        assert_eq!(hz_at(1000.0, 1000.0, b, hz), 3103);
        assert_eq!(hz_at(-5.0, 1000.0, b, hz), 100, "outside is the edge");
        assert_eq!(hz_at(500.0, 1000.0, b, hz), 1601);
    }

    #[test]
    fn each_line_takes_the_row_above_the_last() {
        let ctx = egui::Context::default();
        let view = View::default();
        let mut w = Waterfall::default();
        let row = SpectrumRow {
            hz_per_bin: view.hz_per_bin,
            bins: vec![255; 2000],
        };
        w.flush(&ctx, &view);
        assert_eq!(w.head, 0);
        w.add(&row);
        w.add(&row);
        w.flush(&ctx, &view);
        assert_eq!(w.head, ROWS - 2);
        assert_eq!(w.pending(), 0);
        for _ in 0..ROWS + 10 {
            w.add(&row);
        }
        assert_eq!(
            w.pending(),
            ROWS,
            "a window long hidden keeps only what it can show"
        );
    }
}
