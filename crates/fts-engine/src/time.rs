// SPDX-License-Identifier: GPL-3.0-only
//! The computer's clock, which the periods follow: the station's clock is to be set to within a
//! second of UTC.

use std::time::{SystemTime, UNIX_EPOCH};

/// Milliseconds since 1970 UTC, with the fraction.
pub(crate) fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

/// Seconds since 1970 UTC.
pub(crate) fn now_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
