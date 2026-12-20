// SPDX-License-Identifier: GPL-3.0-only
//! The waterfall as WSJT-X's "Wide Graph" shows it: "Start" at the left edge, "Bins/Pixel" of
//! WSJT-X's bins to a column across the width of the window, the lines the engine sends in the
//! palette the settings name, the newest at the top, under a scale with the Rx and Tx
//! frequencies marked as WSJT-X marks them, with the start and band of each period stamped in it
//! and, when "Spec n %" gives it room, WSJT-X's spectrum under it. Under the picture, when its
//! "Controls" box is ticked, the rows of WSJT-X's controls.
//!
//! The lines go into a texture used as a ring: each new line overwrites the oldest row, one row is
//! sent to the graphics card, and the picture is drawn from two parts of the ring. It is what the
//! web page does by shifting its canvas a line down (rule 8), without moving the rest.
//! The lines are kept as they came, so a new start, compression, palette or width draws them all
//! again.

use std::collections::VecDeque;

use eframe::egui::{
    self, Align2, Color32, ColorImage, FontId, Rect, Sense, Stroke, TextureOptions, pos2, vec2,
};
use fts_engine::View;
use fts_engine::api::{Mode, SpectrumRow};
use fts_engine::palette;
use fts_engine::settings::{Spec, Stamp, Waterfall as Controls};

use crate::text::Text;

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
/// WSJT-X's colours of the spectrum: green, and yellow for "Linear Avg".
const SPEC_LINE: Color32 = Color32::from_rgb(0x00, 0xff, 0x00);
const SPEC_YELLOW: Color32 = Color32::from_rgb(0xff, 0xff, 0x00);
const SPEC_BG: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);

/// A click on the waterfall: the frequency under it, which of Rx and Tx it moves, and whether
/// it is the second of a double click, which decodes the last period again there as WSJT-X's
/// does (`CPlotter::mouseDoubleClickEvent`, `freezeDecode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Click {
    pub hz: u32,
    pub rx: bool,
    pub tx: bool,
    pub decode: bool,
}

/// What the columns of the picture show: `columns` of `hz_per_pixel` from `start_hz`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub columns: usize,
    pub start_hz: f32,
    pub hz_per_pixel: f32,
}

impl Span {
    pub fn of(controls: &Controls, columns: usize) -> Span {
        Span {
            columns: columns.max(1),
            start_hz: controls.start_hz as f32,
            hz_per_pixel: controls.hz_per_pixel(),
        }
    }

    pub fn end_hz(&self) -> f32 {
        self.start_hz + self.columns as f32 * self.hz_per_pixel
    }

    /// The frequency under `x` of a waterfall `width` wide.
    pub fn hz_at(&self, x: f32, width: f32) -> u32 {
        let f = (x / width).clamp(0.0, 1.0);
        (self.start_hz + f * (self.end_hz() - self.start_hz)).round() as u32
    }

    /// The brightness of each column of a line of bins `hz_per_bin` apart: the mean of the bins
    /// whose frequencies fall in it, or the nearest bin to a column narrower than a bin; dark past
    /// the last bin. WSJT-X adds up the bins under a pixel (`WideGraph::dataSink2`); a mean of
    /// brightness keeps the noise where it was at any compression.
    pub fn columns(&self, bins: &[u8], hz_per_bin: f32) -> Vec<u8> {
        (0..self.columns)
            .map(|x| {
                let a = self.start_hz + x as f32 * self.hz_per_pixel;
                let b = a + self.hz_per_pixel;
                let first = (a / hz_per_bin).ceil() as usize;
                let end = (b / hz_per_bin).ceil() as usize;
                if end <= first {
                    let nearest = ((a + b) / 2.0 / hz_per_bin).round() as usize;
                    return bins.get(nearest).copied().unwrap_or(0);
                }
                let under = &bins[first.min(bins.len())..end.min(bins.len())];
                if under.is_empty() {
                    return 0;
                }
                let sum: u32 = under.iter().map(|&v| u32::from(v)).sum();
                (sum as f32 / under.len() as f32).round() as u8
            })
            .collect()
    }
}

/// The scale's steps for `hz_per_pixel`: a tick at least 20 pixels from the next, a number at
/// least 120. The ticks are WSJT-X's 100 Hz and its numbers 500 Hz at its 4 bins a pixel.
pub fn ticks(hz_per_pixel: f32) -> (u32, u32) {
    let far = |hz: u32, px: f32| hz as f32 / hz_per_pixel >= px;
    let tick = [50, 100, 200, 500, 1000]
        .into_iter()
        .find(|&hz| far(hz, 20.0))
        .unwrap_or(1000);
    let number = [100, 200, 500, 1000, 2000, 5000]
        .into_iter()
        .find(|&hz| hz % tick == 0 && far(hz, 120.0))
        .unwrap_or(5000);
    (tick, number)
}

fn colours(name: &str) -> [Color32; 256] {
    palette::colours(name).map(|[r, g, b]| Color32::from_rgb(r, g, b))
}

/// The row of WSJT-X's controls while a number in it is dragged or typed into: sent once set.
#[derive(Default)]
struct Edits {
    start: Option<u32>,
    bins_per_pixel: Option<u32>,
    average: Option<u32>,
    gain: Option<i32>,
    zero: Option<i32>,
    spec_gain: Option<i32>,
    spec_zero: Option<i32>,
    spec_percent: Option<u32>,
    smooth: Option<u32>,
}

pub struct Waterfall {
    palette_name: String,
    palette: [Color32; 256],
    texture: Option<egui::TextureHandle>,
    /// What the texture shows, with the bins of its lines.
    drawn: Option<(Span, f32)>,
    /// The row of the texture the newest line is in.
    head: usize,
    /// The lines received, the newest last: those drawn, to draw again, and the last `pending`
    /// not drawn yet.
    lines: VecDeque<SpectrumRow>,
    pending: usize,
    edits: Edits,
}

impl Default for Waterfall {
    fn default() -> Self {
        Waterfall {
            palette_name: palette::DEFAULT.into(),
            palette: colours(palette::DEFAULT),
            texture: None,
            drawn: None,
            head: 0,
            lines: VecDeque::new(),
            pending: 0,
            edits: Edits::default(),
        }
    }
}

impl Waterfall {
    /// A line from the engine.
    pub fn add(&mut self, row: &SpectrumRow) {
        self.lines.push_back(row.clone());
        if self.lines.len() > ROWS {
            self.lines.pop_front();
        }
        self.pending = (self.pending + 1).min(ROWS);
    }

    /// Lines received and not yet drawn.
    pub fn pending(&self) -> usize {
        self.pending
    }

    /// The lines received into the texture, `columns` wide: all of them again when what the
    /// columns show, or the palette, is new.
    fn draw(&mut self, ctx: &egui::Context, view: &View, columns: usize) {
        let controls = &view.settings.waterfall;
        if controls.palette != self.palette_name {
            self.palette_name = controls.palette.clone();
            self.palette = colours(&self.palette_name);
            self.drawn = None;
        }
        let span = Span::of(controls, columns);
        let shown = (span, view.hz_per_bin);
        if self.texture.is_none() || self.drawn != Some(shown) {
            self.drawn = Some(shown);
            self.head = 0;
            self.pending = self.lines.len();
            let image = ColorImage::filled([span.columns, ROWS], self.palette[0]);
            self.texture = Some(ctx.load_texture("waterfall", image, OPTIONS));
        }
        let Some(texture) = self.texture.as_mut() else {
            return;
        };
        let first = self.lines.len() - self.pending;
        for row in self.lines.range(first..) {
            let pixels = span
                .columns(&row.bins, row.hz_per_bin)
                .into_iter()
                .map(|v| self.palette[usize::from(v)])
                .collect();
            self.head = (self.head + ROWS - 1) % ROWS;
            let line = ColorImage::new([span.columns, 1], pixels);
            texture.set_partial([0, self.head], line, OPTIONS);
        }
        self.pending = 0;
    }

    /// The scale and the lines under it, `height` high, with WSJT-X's "Controls" box in the
    /// corner. A click picks the frequencies as on WSJT-X's waterfall: Rx; Tx with Shift or the
    /// right button; both with Ctrl. A double click with the left button decodes too.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        view: &View,
        t: &Text,
        height: f32,
        controls: &mut bool,
    ) -> Option<Click> {
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(vec2(width, SCALE + height), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, t.waterfall));
        self.draw(ui.ctx(), view, width.round().max(1.0) as usize);
        let painter = ui.painter_at(rect);
        let scale = Rect::from_min_size(rect.min, vec2(width, SCALE));
        let lines = Rect::from_min_max(pos2(rect.left(), scale.bottom()), rect.max);
        let span = Span::of(&view.settings.waterfall, width.round().max(1.0) as usize);
        let (hz0, hz1) = (span.start_hz, span.end_hz());
        let x = |hz: f32| rect.left() + (hz - hz0) / (hz1 - hz0) * width;

        painter.rect_filled(scale, 0.0, SCALE_BG);
        let (tick, number) = ticks(span.hz_per_pixel);
        let mut f = (hz0 / tick as f32).ceil() as u32 * tick;
        while f as f32 <= hz1 {
            let big = f.is_multiple_of(number);
            let top = scale.bottom() - if big { 14.0 } else { 11.0 };
            painter.vline(
                x(f as f32),
                top..=scale.bottom() - 8.0,
                Stroke::new(1.0, TICK),
            );
            if big {
                painter.text(
                    pos2(x(f as f32), scale.top() + 1.0),
                    Align2::CENTER_TOP,
                    format!("{f}"),
                    FontId::proportional(11.0),
                    TICK_TEXT,
                );
            }
            f += tick;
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

        // "Spec n %" of the picture for the spectrum under the waterfall, as WSJT-X shares it.
        let w = &view.settings.waterfall;
        let graph_h = (lines.height() * w.spec_percent.min(100) as f32 / 100.0).round();
        let shown = ((lines.height() - graph_h) / lines.height() * ROWS as f32).round() as usize;
        let row_h = lines.height() / ROWS as f32;
        let falls = Rect::from_min_max(
            lines.min,
            pos2(lines.right(), lines.top() + shown as f32 * row_h),
        );
        match &self.texture {
            Some(texture) => {
                // Newest at the top: the rows from the head down, then those above it, as many as
                // the waterfall has room for.
                let uv = |r0: usize, r1: usize| {
                    let v = |r: usize| r as f32 / ROWS as f32;
                    Rect::from_min_max(pos2(0.0, v(r0)), pos2(1.0, v(r1)))
                };
                let first = shown.min(ROWS - self.head);
                let y = falls.top() + first as f32 * row_h;
                let top = Rect::from_min_max(falls.min, pos2(falls.right(), y));
                painter.image(
                    texture.id(),
                    top,
                    uv(self.head, self.head + first),
                    Color32::WHITE,
                );
                if shown > first {
                    let bottom = Rect::from_min_max(pos2(falls.left(), y), falls.max);
                    painter.image(texture.id(), bottom, uv(0, shown - first), Color32::WHITE);
                }
            }
            None => {
                painter.rect_filled(falls, 0.0, self.palette[0]);
            }
        }
        // WSJT-X's "Time stamp": the start and band of each period over its first line.
        if w.timestamp != Stamp::Off {
            let painter = painter.with_clip_rect(falls);
            for (age, row) in self.lines.iter().rev().take(shown).enumerate() {
                let Some(stamp) = &row.stamp else { continue };
                let y = falls.top() + age as f32 * row_h;
                let (x, align) = match w.timestamp {
                    Stamp::Right => (falls.right() - 5.0, Align2::RIGHT_BOTTOM),
                    _ => (falls.left() + 5.0, Align2::LEFT_BOTTOM),
                };
                painter.text(
                    pos2(x, y),
                    align,
                    stamp,
                    FontId::proportional(11.0),
                    Color32::WHITE,
                );
            }
        }
        if graph_h > 0.0 {
            let graph = Rect::from_min_max(pos2(lines.left(), falls.bottom()), lines.max);
            painter.rect_filled(graph, 0.0, SPEC_BG);
            if let Some(row) = self.lines.back().filter(|r| !r.graph.is_empty()) {
                let colour = match w.spec {
                    Spec::LinearAvg => SPEC_YELLOW,
                    _ => SPEC_LINE,
                };
                let heights = span.columns(&row.graph, row.hz_per_bin);
                let points = heights
                    .iter()
                    .enumerate()
                    .map(|(x, v)| {
                        let y = graph.bottom() - f32::from(*v) / 255.0 * graph.height();
                        pos2(rect.left() + x as f32 + 0.5, y.max(graph.top()))
                    })
                    .collect();
                painter
                    .with_clip_rect(graph)
                    .add(egui::Shape::line(points, Stroke::new(1.0, colour)));
            }
        }
        // WSJT-X's "Bars": the Rx and Tx frequencies, their signal wide, down the picture.
        let bars = |painter: &egui::Painter, hz: f32, colour: Color32| {
            for edge in [hz, hz + mark] {
                painter.vline(x(edge), lines.y_range(), Stroke::new(1.0, colour));
            }
        };
        if w.bars {
            bars(&painter, s.rx_hz as f32, RX_MARK);
            bars(&painter, s.tx_hz as f32, TX_MARK);
        }

        if let Some(p) = response.hover_pos() {
            let hz = span.hz_at(p.x - rect.left(), width);
            // With "Bars", a signal's width at the mouse; with "Freq", the frequency under it.
            if w.bars {
                let hover = Color32::from_white_alpha(120);
                for edge in [p.x, p.x + (x(hz as f32 + mark) - x(hz as f32))] {
                    painter.vline(edge, lines.y_range(), Stroke::new(1.0, hover));
                }
            }
            if w.freq {
                painter.text(
                    pos2(p.x + 4.0, lines.top() + 2.0),
                    Align2::LEFT_TOP,
                    format!("{hz} Hz"),
                    FontId::proportional(11.0),
                    Color32::WHITE,
                );
            }
        }

        // WSJT-X's "Controls" box, in the corner of the picture: the row of controls shown. In a
        // Ui of its own, which takes no room from the rows under the picture.
        let corner = Rect::from_min_size(rect.min + vec2(2.0, 2.0), vec2(18.0, 18.0));
        let on = *controls;
        ui.new_child(egui::UiBuilder::new().max_rect(corner))
            .add(egui::Checkbox::without_text(controls))
            .on_hover_text(t.controls)
            .widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, t.controls));

        let secondary = response.secondary_clicked();
        if !response.clicked() && !secondary {
            return None;
        }
        let pos = response.interact_pointer_pos()?;
        let m = ui.input(|i| i.modifiers);
        let tx = m.shift || secondary;
        Some(Click {
            hz: span.hz_at(pos.x - rect.left(), width),
            rx: m.command || !tx,
            tx: m.command || tx,
            decode: response.double_clicked(),
        })
    }

    /// WSJT-X's controls under the waterfall, in two rows as its: "Start", "Bins/Pixel", "N Avg",
    /// "Palette", "Flatten", and the waterfall's "Gain" and "Zero"; then "Time stamp", "Bars",
    /// "Freq", what the spectrum shows, "Smooth", "Spec n %", and the spectrum's gain and zero.
    /// What is set comes back to be sent.
    pub fn controls(
        &mut self,
        ui: &mut egui::Ui,
        current: &Controls,
        t: &Text,
    ) -> Option<Controls> {
        let mut new = current.clone();
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let e = &mut self.edits;
            let label = ui.label(t.start).on_hover_text(t.start_tip);
            if let Some(v) =
                crate::drag_field(ui, label.id, &mut e.start, current.start_hz, 0..=4900, "Hz")
            {
                new.start_hz = v;
            }
            ui.separator();
            let label = ui
                .label(t.bins_per_pixel)
                .on_hover_text(t.bins_per_pixel_tip);
            if let Some(v) = crate::drag_field(
                ui,
                label.id,
                &mut e.bins_per_pixel,
                current.bins_per_pixel,
                1..=1000,
                "",
            ) {
                new.bins_per_pixel = v;
            }
            ui.separator();
            let label = ui.label(t.n_avg).on_hover_text(t.n_avg_tip);
            if let Some(v) =
                crate::drag_field(ui, label.id, &mut e.average, current.average, 1..=500, "")
            {
                new.average = v;
            }
            ui.separator();
            let label = ui.label(t.palette);
            // As many of the thirty as the room under it takes, not egui's eight.
            egui::ComboBox::from_id_salt("palette")
                .selected_text(&current.palette)
                .height(640.0)
                .show_ui(ui, |ui| {
                    for name in palette::names() {
                        ui.selectable_value(&mut new.palette, name.to_string(), name);
                    }
                })
                .response
                .labelled_by(label.id)
                .on_hover_text(t.palette_tip);
            ui.separator();
            ui.checkbox(&mut new.flatten, t.flatten)
                .on_hover_text(t.flatten_tip);
            ui.separator();
            if let Some(v) = slider(ui, &mut e.gain, current.gain, t.gain, t.gain_tip) {
                new.gain = v;
            }
            if let Some(v) = slider(ui, &mut e.zero, current.zero, t.zero, t.zero_tip) {
                new.zero = v;
            }
        });
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let e = &mut self.edits;
            let label = ui.label(t.time_stamp).on_hover_text(t.time_stamp_tip);
            let [off, left, right] = t.stamps;
            let options = [
                (Stamp::Off, off),
                (Stamp::Left, left),
                (Stamp::Right, right),
            ];
            crate::choice(ui, "time-stamp", &mut new.timestamp, &options)
                .labelled_by(label.id)
                .on_hover_text(t.time_stamp_tip);
            ui.separator();
            ui.checkbox(&mut new.bars, t.bars);
            ui.checkbox(&mut new.freq, t.freq);
            ui.separator();
            let [now, cumulative, linear] = t.specs;
            let options = [
                (Spec::Current, now),
                (Spec::Cumulative, cumulative),
                (Spec::LinearAvg, linear),
            ];
            crate::choice(ui, "spec", &mut new.spec, &options).on_hover_text(t.spec_tip);
            let label = ui.label(t.smooth).on_hover_text(t.smooth_tip);
            if let Some(v) =
                crate::drag_field(ui, label.id, &mut e.smooth, current.smooth, 1..=7, "")
            {
                new.smooth = v;
            }
            let label = ui.label(t.spec_percent).on_hover_text(t.spec_percent_tip);
            if let Some(v) = crate::drag_field(
                ui,
                label.id,
                &mut e.spec_percent,
                current.spec_percent,
                0..=100,
                "%",
            ) {
                new.spec_percent = v;
            }
            ui.separator();
            let (gain, zero) = (current.spec_gain, current.spec_zero);
            if let Some(v) = slider(ui, &mut e.spec_gain, gain, t.spec_gain, t.spec_gain) {
                new.spec_gain = v;
            }
            if let Some(v) = slider(ui, &mut e.spec_zero, zero, t.spec_zero, t.spec_zero) {
                new.spec_zero = v;
            }
        });
        (new != *current).then_some(new)
    }
}

/// A slider of −50 to 50 as WSJT-X's "Gain" and "Zero", with no number beside it, as WSJT-X's has
/// none: the number is in its tip. Sent once set: at the end of a drag, or at a key.
fn slider(
    ui: &mut egui::Ui,
    edit: &mut Option<i32>,
    current: i32,
    name: &str,
    tip: &str,
) -> Option<i32> {
    let mut value = edit.unwrap_or(current);
    let tip = format!("{tip}: {value}");
    let label = ui.label(name).on_hover_text(&tip);
    ui.spacing_mut().slider_width = 90.0;
    let r = ui
        .add(egui::Slider::new(&mut value, -50..=50).show_value(false))
        .labelled_by(label.id)
        .on_hover_text(tip);
    if r.dragged() {
        *edit = Some(value);
        return None;
    }
    let set = edit.take().is_some() || r.changed();
    (set && value != current).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BIN: f32 = 12_000.0 / 4096.0;

    #[test]
    fn four_of_wsjtxs_bins_a_pixel_is_a_bin_a_column() {
        let controls = Controls::default();
        assert_eq!((controls.start_hz, controls.bins_per_pixel), (0, 4));
        let span = Span::of(&controls, 1000);
        assert!((span.hz_per_pixel - BIN).abs() < 1e-4);
        assert!((span.end_hz() - 2929.7).abs() < 0.1);
        let bins: Vec<u8> = (0..=255).cycle().take(2048).collect();
        let columns = span.columns(&bins, BIN);
        assert_eq!(columns.len(), 1000);
        assert_eq!(&columns[..4], &bins[..4]);
        // Past the last bin, dark.
        let far = Span {
            start_hz: 5900.0,
            ..span
        };
        assert_eq!(far.columns(&bins, BIN)[500], 0);
    }

    #[test]
    fn a_compressed_column_is_the_mean_of_its_bins_and_a_wide_one_repeats_a_bin() {
        let bins = [0, 10, 20, 30, 40, 50, 60, 70];
        // Eight of WSJT-X's bins a pixel: two of the engine's.
        let two = Span {
            columns: 3,
            start_hz: 0.0,
            hz_per_pixel: 2.0 * BIN,
        };
        assert_eq!(two.columns(&bins, BIN), [5, 25, 45]);
        // One a pixel: each bin of the engine's for four columns, the nearest.
        let quarter = Span {
            columns: 8,
            start_hz: 0.0,
            hz_per_pixel: BIN / 4.0,
        };
        assert_eq!(quarter.columns(&bins, BIN), [0, 0, 10, 10, 10, 10, 20, 20]);
    }

    #[test]
    fn the_scale_has_wsjtxs_steps_and_fewer_as_it_is_compressed() {
        assert_eq!(ticks(BIN), (100, 500));
        assert_eq!(ticks(BIN / 4.0), (50, 100));
        assert_eq!(ticks(BIN * 5.0), (500, 2000));
        assert_eq!(ticks(BIN * 250.0), (1000, 5000));
    }

    #[test]
    fn a_click_reads_the_frequency_under_it() {
        let span = Span {
            columns: 1000,
            start_hz: 100.0,
            hz_per_pixel: BIN,
        };
        assert_eq!(span.hz_at(0.0, 1000.0), 100);
        assert_eq!(span.hz_at(1000.0, 1000.0), 3030);
        assert_eq!(span.hz_at(-5.0, 1000.0), 100, "outside is the edge");
        assert_eq!(span.hz_at(500.0, 1000.0), 1565);
        // A window drawn at another scale reads the same.
        assert_eq!(span.hz_at(250.0, 500.0), 1565);
    }

    #[test]
    fn the_palette_is_wsjtxs() {
        let p = colours("Default");
        assert_eq!(p[0], Color32::BLACK);
        assert_eq!(p[32], Color32::from_rgb(0, 6, 136));
        assert_eq!(colours("Fldigi")[32], Color32::from_rgb(0, 0, 177));
    }

    #[test]
    fn each_line_takes_the_row_above_the_last_and_a_new_span_draws_them_again() {
        let ctx = egui::Context::default();
        let mut view = View::default();
        let mut w = Waterfall::default();
        let row = SpectrumRow {
            hz_per_bin: view.hz_per_bin,
            bins: vec![255; 2048],
            ..SpectrumRow::default()
        };
        w.draw(&ctx, &view, 800);
        assert_eq!(w.head, 0);
        w.add(&row);
        w.add(&row);
        w.draw(&ctx, &view, 800);
        assert_eq!(w.head, ROWS - 2);
        assert_eq!(w.pending(), 0);
        // A new start: the two lines again, from the top.
        view.settings.waterfall.start_hz = 200;
        w.draw(&ctx, &view, 800);
        assert_eq!(w.head, ROWS - 2);
        // So does a new width, and a new palette.
        w.draw(&ctx, &view, 640);
        assert_eq!(
            w.texture.as_ref().map(|t| t.resolution()),
            Some([640, ROWS])
        );
        view.settings.waterfall.palette = "Linrad".into();
        w.draw(&ctx, &view, 640);
        assert_eq!(w.head, ROWS - 2);
        assert_eq!(w.palette, colours("Linrad"));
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
