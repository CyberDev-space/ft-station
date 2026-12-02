// SPDX-License-Identifier: GPL-3.0-only
//! The decoding layer over `mfsk-core`, without I/O.
//!
//! At this stage it is a thin wrapper: one `mfsk-core` decoder per session, kept between periods
//! because it holds the callsign hash table and the a7 state. The two-phase decode, the hint
//! memory and the ensemble are built on top of it.

use mfsk_core::decoder::{ApMode, Decodable, DecodeParams, Decoder, Depth, SlotInput};
pub use mfsk_core::ft4::Ft4;
pub use mfsk_core::ft8::Ft8;

/// Audio sample rate every session expects, Hz.
pub const SAMPLE_RATE: u32 = 12_000;

/// The audio band searched when none is given, Hz: what `jt9 -L 200 -H 3000` searches.
pub const DEFAULT_BAND: (f32, f32) = (200.0, 3000.0);

/// One decoded message.
#[derive(Clone, Debug, PartialEq)]
pub struct Decode {
    /// Frequency of the lowest tone in the audio passband, Hz.
    pub freq_hz: f32,
    /// Start of the signal against the period's nominal start, seconds (positive is late).
    pub dt_sec: f32,
    /// SNR in WSJT-X's 2500 Hz reference bandwidth, dB.
    pub snr_db: f32,
    /// The message as text.
    pub text: String,
}

/// A decoder for one mode that lives across periods.
pub struct Session<P: Decodable> {
    decoder: Decoder<P>,
}

/// FT8: 15 s periods.
pub type Ft8Session = Session<Ft8>;
/// FT4: 7.5 s periods.
pub type Ft4Session = Session<Ft4>;

impl<P: Decodable> Session<P> {
    /// A session searching [`DEFAULT_BAND`] at full depth.
    pub fn new() -> Self {
        Self::with_band(DEFAULT_BAND)
    }

    /// A session searching `band` (low, high) in Hz at full depth, with a-priori decoding on.
    /// This is the request `jt9 -d 3` makes.
    pub fn with_band(band: (f32, f32)) -> Self {
        let params = DecodeParams::for_band(band)
            .depth(Depth::Deep)
            .ap(ApMode::Full);
        Self {
            decoder: Decoder::<P>::new(params),
        }
    }

    /// Decode one period of 12 kHz mono audio. Messages come in the order they were found, each
    /// text once.
    pub fn decode(&mut self, samples: &[i16]) -> Vec<Decode> {
        let mut out: Vec<Decode> = Vec::new();
        for row in self.decoder.decode(&SlotInput::i16(samples)).rows {
            let d = row.decoded;
            if out.iter().any(|o| o.text == d.text) {
                continue;
            }
            out.push(Decode {
                freq_hz: d.freq_hz,
                dt_sec: d.dt_sec,
                snr_db: d.snr_db,
                text: d.text,
            });
        }
        out
    }
}

impl<P: Decodable> Default for Session<P> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mfsk_core::prelude::{Mode, TxAudio, encode};

    /// One clean signal in an otherwise silent period.
    fn period(mode: Mode, text: &str, seconds: f32) -> Vec<i16> {
        let tx = encode(mode, text).unwrap();
        let frame = tx.synthesize_i16(&TxAudio::new(SAMPLE_RATE, 1500.0), 20_000);
        let mut audio = vec![0i16; (seconds * SAMPLE_RATE as f32) as usize];
        let start = tx.tx_buffer_start(SAMPLE_RATE);
        let end = (start + frame.len()).min(audio.len());
        audio[start..end].copy_from_slice(&frame[..end - start]);
        audio
    }

    #[test]
    fn ft8_decodes_what_was_encoded() {
        let found = Ft8Session::new().decode(&period(Mode::Ft8, "CQ UR3PKI KN29", 15.0));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].text, "CQ UR3PKI KN29");
        assert!((found[0].freq_hz - 1500.0).abs() < 2.0, "{found:?}");
    }

    #[test]
    fn ft4_decodes_what_was_encoded() {
        let found = Ft4Session::new().decode(&period(Mode::Ft4, "CQ UR3PKI KN29", 7.5));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].text, "CQ UR3PKI KN29");
    }

    #[test]
    fn a_session_survives_several_periods() {
        let mut session = Ft8Session::new();
        for text in ["CQ UR3PKI KN29", "UR3PKI K1ABC FN42", "K1ABC UR3PKI -07"] {
            let found = session.decode(&period(Mode::Ft8, text, 15.0));
            assert_eq!(found.len(), 1, "{text}: {found:?}");
            assert_eq!(found[0].text, text);
        }
    }
}
