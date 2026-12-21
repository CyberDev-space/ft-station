//! WSJT-X's `ALL.TXT`: a line for each message decoded and each transmission begun, at the end
//! of the file in the folder of the settings, as `MainWindow::write_all` writes them (WSJT-X
//! 3.0.2, `widgets/mainwindow.cpp`). With the same lines the file reads next to those of WSJT-X,
//! WSJT-Z and JTDX, period by period.
//!
//! Every decode goes in, those the window hides too, as WSJT-X writes its own before its filters:
//! the country filter, a hunt and the ignore list decide what the operator sees and works, and
//! this file is the record of what the decoder heard. A recording played back adds nothing, as
//! it adds no QSO to the log.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use fts_core::Mode;
use fts_core::adif::UtcTime;

use crate::settings::AllTxt;

pub(crate) const FILE: &str = "ALL.TXT";

/// The file a line at `ms` goes to: `ALL.TXT`, or split by the year or the month of the line as
/// WSJT-X splits it (`2026-ALL.TXT`, `2026-12-ALL.TXT`); none when writing is off.
pub(crate) fn file(split: AllTxt, ms: i64) -> Option<String> {
    let t = UtcTime::from_unix(ms.div_euclid(1000));
    match split {
        AllTxt::One => Some(FILE.to_string()),
        AllTxt::Yearly => Some(format!("{:04}-{FILE}", t.year)),
        AllTxt::Monthly => Some(format!("{:04}-{:02}-{FILE}", t.year, t.month)),
        AllTxt::Off => None,
    }
}

/// A decode: the period's start and the dial, then the message as WSJT-X's decoder prints it
/// (`ft8_decoded` of `lib/decoder.f90`: `i4,f5.1,i5`, the message in 37 columns with `?` in the
/// last of them, and the a-priori number), the spaces at the end cut off.
#[expect(
    clippy::too_many_arguments,
    reason = "a line of ALL.TXT has this many fields"
)]
pub(crate) fn rx(
    start_ms: i64,
    dial_hz: u64,
    mode: Mode,
    snr: i32,
    dt: f32,
    freq: u32,
    text: &str,
    question: bool,
    apriori: Option<u8>,
) -> String {
    let mut message: Vec<char> = text.chars().collect();
    message.resize(message.len().max(37), ' ');
    if question {
        message[36] = '?';
    }
    let message: String = message.into_iter().collect();
    let apriori = apriori.map(|n| format!("a{n}")).unwrap_or_default();
    let head = head(start_ms, dial_hz, "Rx", mode);
    let line = format!("{head}{snr:4}{dt:5.1}{freq:5} {message} {apriori}");
    line.trim_end().to_string()
}

/// A transmission, at the second it began: the zeros WSJT-X writes for the SNR and DT, the Tx
/// frequency and the message.
pub(crate) fn tx(at_ms: i64, dial_hz: u64, mode: Mode, freq: u32, text: &str) -> String {
    let head = head(at_ms, dial_hz, "Tx", mode);
    format!("{head}   0  0.0{freq:5} {text}")
        .trim_end()
        .to_string()
}

/// `yyMMdd_hhmmss`, the dial in MHz, `Rx` or `Tx`, the mode in six columns.
fn head(ms: i64, dial_hz: u64, what: &str, mode: Mode) -> String {
    let t = UtcTime::from_unix(ms.div_euclid(1000));
    let mode = match mode {
        Mode::Ft8 => "FT8",
        Mode::Ft4 => "FT4",
    };
    format!(
        "{:02}{:02}{:02}_{:02}{:02}{:02}{:10.3} {what} {mode:<6}",
        t.year.rem_euclid(100),
        t.month,
        t.day,
        t.hour,
        t.minute,
        t.second,
        dial_hz as f64 / 1e6
    )
}

/// Put the lines at the end of `file` in `dir`.
pub(crate) fn append(dir: &Path, file: &str, lines: &[String]) -> io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(file))?;
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    f.write_all(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(year: i32, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> i64 {
        let t = UtcTime {
            year,
            month,
            day,
            hour,
            minute,
            second,
        };
        t.to_unix() * 1000
    }

    /// Lines WSJT-X 3.0.2 wrote into `ALL.TXT` at the lab, 4 and 17 December 2026, come out the
    /// same to the byte: an AP decode that fits poorly, FT4's period that starts half a second
    /// into one, a dial that rounds, and a transmission begun three seconds into its period.
    #[test]
    fn the_lines_are_those_wsjtx_writes() {
        assert_eq!(
            rx(
                ms(2026, 12, 17, 8, 25, 0),
                7_074_000,
                Mode::Ft8,
                -9,
                0.4,
                277,
                "CQ IK1WGX JN44",
                false,
                None
            ),
            "261217_082500     7.074 Rx FT8     -9  0.4  277 CQ IK1WGX JN44"
        );
        assert_eq!(
            rx(
                ms(2026, 12, 17, 8, 25, 15),
                7_074_000,
                Mode::Ft8,
                -16,
                0.2,
                1174,
                "TA3XEE LZ4VR RR73",
                true,
                Some(9)
            ),
            "261217_082515     7.074 Rx FT8    -16  0.2 1174 TA3XEE LZ4VR RR73                   ? a9"
        );
        assert_eq!(
            rx(
                ms(2026, 12, 4, 15, 37, 52) + 500,
                14_080_000,
                Mode::Ft4,
                -7,
                0.1,
                2026,
                "CQ SV1BHF KM18",
                false,
                None
            ),
            "261204_153752    14.080 Rx FT4     -7  0.1 2026 CQ SV1BHF KM18"
        );
        assert_eq!(
            rx(
                ms(2026, 12, 4, 15, 37, 45),
                7_047_500,
                Mode::Ft4,
                -11,
                0.1,
                1964,
                "CQ EK/RX3DPK",
                false,
                None
            ),
            "261204_153745     7.048 Rx FT4    -11  0.1 1964 CQ EK/RX3DPK"
        );
        assert_eq!(
            tx(
                ms(2026, 12, 4, 18, 57, 3) + 400,
                7_074_000,
                Mode::Ft8,
                2541,
                "JF3VAX UR3PKI KO21"
            ),
            "261204_185703     7.074 Tx FT8      0  0.0 2541 JF3VAX UR3PKI KO21"
        );
    }

    /// WSJT-X's names: `yyyy-ALL.TXT` and `yyyy-MM-ALL.TXT` by the time of the line.
    #[test]
    fn the_file_is_split_by_the_year_or_the_month() {
        let at = ms(2026, 1, 31, 23, 59, 59);
        assert_eq!(file(AllTxt::One, at).as_deref(), Some("ALL.TXT"));
        assert_eq!(file(AllTxt::Yearly, at).as_deref(), Some("2026-ALL.TXT"));
        assert_eq!(
            file(AllTxt::Monthly, at).as_deref(),
            Some("2026-01-ALL.TXT")
        );
        assert_eq!(
            file(AllTxt::Monthly, at + 1000).as_deref(),
            Some("2026-02-ALL.TXT")
        );
        assert_eq!(file(AllTxt::Off, at), None);
    }
}
