// SPDX-License-Identifier: GPL-3.0-only
//! WSJT-Z's finder of a free Tx frequency, its "Auto" by "Tx" (`setFreeFreq`, `isSlotFree`,
//! `widgets/mainwindow.cpp` of WSJT-Z): a frequency that no station heard in the last periods is
//! near.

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

#[cfg(test)]
mod tests {
    use super::*;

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
