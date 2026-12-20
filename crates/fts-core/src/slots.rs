// SPDX-License-Identifier: GPL-3.0-only
//! WSJT-Z's finder of a free Tx frequency, its "Auto" by "Tx" (`setFreeFreq`, `isSlotFree`,
//! `widgets/mainwindow.cpp` of WSJT-Z): a frequency that no station heard in the last periods is
//! near. And the program's own: the quietest place in the spectrum of the half-minute the station
//! transmits in, which a receiver decodes more often.

use crate::Mode;

/// How near another signal a Tx frequency is busy, Hz: FT8's signal is 50 Hz wide, FT4's 80.
fn width(mode: Mode) -> u32 {
    match mode {
        Mode::Ft8 => 50,
        Mode::Ft4 => 80,
    }
}

/// Where the finder looks: 500–2000 Hz, or "Wide" 200–3000 Hz.
pub fn range(wide: bool) -> (u32, u32) {
    if wide { (200, 3000) } else { (500, 2000) }
}

/// The Tx frequency nearest `current` that no frequency in `busy` comes within a signal's width
/// of: `current` itself when it is free and in the range, else the nearest in 10 Hz steps below
/// or above, going round within the range as WSJT-Z does. None when every one is busy.
pub fn free(busy: &[u32], current: u32, mode: Mode, wide: bool) -> Option<u32> {
    let (min, max) = range(wide);
    let width = width(mode);
    let is_free = |f: i64| {
        busy.iter()
            .all(|&b| (i64::from(b) - f).abs() > i64::from(width))
    };
    let (min, max, current) = (i64::from(min), i64::from(max), i64::from(current));
    if (min..=max).contains(&current) && is_free(current) {
        return Some(current as u32);
    }
    let span = max - min + 10;
    let wrap = |mut f: i64| {
        while f < min {
            f += span;
        }
        while f > max {
            f -= span;
        }
        f
    };
    (10..=max - min).step_by(10).find_map(|delta| {
        let below = wrap(current - delta);
        let above = wrap(current + delta);
        if is_free(below) {
            Some(below as u32)
        } else if above != below && is_free(above) {
            Some(above as u32)
        } else {
            None
        }
    })
}

/// The quietest Tx frequency in the range, in 10 Hz steps: the one whose signal and 10 Hz either
/// side have the least mean power in `spectra`, each the mean power of a bin over a period heard in
/// the half-minute the station transmits in, `hz_per_bin` apart from 0 Hz. Each spectrum counts
/// in its own noise, so a louder period weighs no more than a quieter one. Undecoded signals and
/// splatter count as well as the stations decoded. `current` stays while its place has no more
/// than `hold_db` more power than the quietest; of equals, the nearest to it. None with no
/// spectrum.
pub fn quietest(
    spectra: &[&[f32]],
    hz_per_bin: f32,
    current: u32,
    mode: Mode,
    wide: bool,
    hold_db: f32,
) -> Option<u32> {
    if spectra.is_empty() || hz_per_bin <= 0.0 {
        return None;
    }
    let noises: Vec<f32> = spectra.iter().map(|p| noise(p, hz_per_bin)).collect();
    let width = width(mode) as f32;
    let around = (200.0 / hz_per_bin) as usize;
    // The mean of the bins, as their number changes by one with where the edges fall. The noise
    // is the band's, or lower where the receiver's filter takes it down, so that the edges of
    // the passband do not look quiet for being quieter.
    let load = |f: u32| -> f32 {
        let lo = ((f as f32 - 10.0) / hz_per_bin).floor().max(0.0) as usize;
        let hi = ((f as f32 + width + 10.0) / hz_per_bin).ceil() as usize;
        spectra
            .iter()
            .zip(&noises)
            .map(|(p, &n)| {
                let bins = &p[lo.min(p.len())..(hi + 1).min(p.len())];
                let middle = (lo + hi) / 2;
                let near = &p[middle.saturating_sub(around).min(p.len())
                    ..(middle + around + 1).min(p.len())];
                let n = fifth(near).map_or(n, |local| local.min(n));
                bins.iter().sum::<f32>() / (bins.len().max(1) as f32 * n)
            })
            .sum()
    };
    let (min, max) = range(wide);
    let distance = |f: u32| f.abs_diff(current);
    let best = (min..=max)
        .step_by(10)
        .map(|f| (load(f), f))
        .min_by(|a, b| a.0.total_cmp(&b.0).then(distance(a.1).cmp(&distance(b.1))))?;
    let hold = 10f32.powf(hold_db / 10.0);
    let stays = (min..=max).contains(&current) && load(current) <= hold * best.0;
    Some(if stays { current } else { best.1 })
}

/// A spectrum's noise: the bin of 200–3000 Hz that a fifth of them are below, so that a busy
/// band's stations do not raise it.
fn noise(power: &[f32], hz_per_bin: f32) -> f32 {
    let lo = ((200.0 / hz_per_bin) as usize).min(power.len());
    let hi = ((3000.0 / hz_per_bin) as usize).clamp(lo, power.len());
    fifth(&power[lo..hi]).unwrap_or(1.0)
}

/// The value a fifth of `bins` are below; none of none.
fn fifth(bins: &[f32]) -> Option<f32> {
    let mut sorted = bins.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted
        .get(sorted.len() / 5)
        .map(|v| v.max(f32::MIN_POSITIVE))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A spectrum of 0–3200 Hz in 5 Hz bins, noise 1, with `signals` of power 100 at their
    /// frequency and the 50 Hz above it.
    fn heard(signals: &[u32]) -> Vec<f32> {
        (0..640)
            .map(|b| {
                let hz = b * 5;
                if signals.iter().any(|&f| (f..f + 50).contains(&hz)) {
                    100.0
                } else {
                    1.0
                }
            })
            .collect()
    }

    /// The quietest place: where nothing is, the current one while it is quiet enough, of equals
    /// the nearest; both periods count; none with nothing heard.
    #[test]
    fn the_quietest_frequency_is_found() {
        let busy: Vec<u32> = (500..=2000).step_by(100).filter(|&f| f != 1200).collect();
        let one = heard(&busy);
        // Every place but between 1150 and 1300 Hz has a signal within it: 1160–1230 is clear,
        // and of those the nearest.
        assert_eq!(
            quietest(&[&one], 5.0, 1500, Mode::Ft8, false, 0.0),
            Some(1230)
        );
        assert_eq!(
            quietest(&[&one], 5.0, 1000, Mode::Ft8, false, 0.0),
            Some(1160)
        );
        // Quiet where it is: it stays.
        let quiet = heard(&[1000]);
        assert_eq!(
            quietest(&[&quiet], 5.0, 1500, Mode::Ft8, false, 3.0),
            Some(1500)
        );
        // A signal in one period of the two counts.
        let other = heard(&[1500]);
        let got = quietest(&[&quiet, &other], 5.0, 1500, Mode::Ft8, false, 3.0).unwrap();
        assert!(!(1440..1560).contains(&got), "{got}");
        // A place a little louder than the quietest is held only with room for it.
        let mut little = heard(&[]);
        little[300] = 20.0; // 1500 Hz
        assert_eq!(
            quietest(&[&little], 5.0, 1500, Mode::Ft8, false, 10.0),
            Some(1500)
        );
        assert_ne!(
            quietest(&[&little], 5.0, 1500, Mode::Ft8, false, 0.0),
            Some(1500)
        );
        // The edge of the receiver's passband, 10 dB down, is no quieter for it.
        let mut edge = heard(&[1500]);
        for (b, p) in edge.iter_mut().enumerate() {
            if b * 5 >= 2700 {
                *p /= 10.0;
            }
        }
        let got = quietest(&[&edge], 5.0, 1500, Mode::Ft8, true, 3.0).unwrap();
        assert!((1430..1600).contains(&got), "{got}");
        // Outside the range it moves in.
        assert_eq!(
            quietest(&[&quiet], 5.0, 2500, Mode::Ft8, false, 10.0),
            Some(2000)
        );
        assert_eq!(quietest(&[], 5.0, 1500, Mode::Ft8, false, 3.0), None);
    }

    #[test]
    fn the_nearest_free_frequency_is_found() {
        // Free where it is.
        assert_eq!(free(&[1000, 1600], 1300, Mode::Ft8, false), Some(1300));
        // Busy within 50 Hz: 10 Hz steps below first, then above.
        assert_eq!(free(&[1300], 1300, Mode::Ft8, false), Some(1240));
        assert_eq!(free(&[1300, 1240], 1300, Mode::Ft8, false), Some(1360));
        // FT4's signal is wider.
        assert_eq!(free(&[1300], 1300, Mode::Ft4, false), Some(1210));
        // Out of the range: 10 Hz below, gone round into it from the other end (2490 is 980).
        assert_eq!(free(&[], 2500, Mode::Ft8, false), Some(980));
        assert_eq!(free(&[], 2500, Mode::Ft8, true), Some(2500));
        // All busy.
        let all: Vec<u32> = (500..=2000).step_by(50).collect();
        assert_eq!(free(&all, 1300, Mode::Ft8, false), None);
    }
}
