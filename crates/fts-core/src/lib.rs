// SPDX-License-Identifier: GPL-3.0-only
//! QSO logic without I/O: the DXCC country filter, grid distance, the ADIF log, the QSO state
//! machine.

#![forbid(unsafe_code)]

pub mod adif;
pub mod alerts;
pub mod cty;
pub mod filter;
pub mod filtering;
pub mod flags;
pub mod grid;
pub mod highlight;
pub mod ignore;
pub mod marks;
pub mod message;
pub mod qso;
pub mod slots;
pub mod squares;

/// The two modes the station works.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Mode {
    Ft8,
    Ft4,
}

impl Mode {
    /// `FT8`, `FT4`.
    pub fn name(self) -> &'static str {
        match self {
            Mode::Ft8 => "FT8",
            Mode::Ft4 => "FT4",
        }
    }

    /// The mode and submode ADIF files it under: FT4 is a submode of MFSK.
    pub fn adif(self) -> (&'static str, Option<&'static str>) {
        match self {
            Mode::Ft8 => ("FT8", None),
            Mode::Ft4 => ("MFSK", Some("FT4")),
        }
    }
}
