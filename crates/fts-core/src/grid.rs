// SPDX-License-Identifier: GPL-3.0-only
//! Maidenhead locators: where a station is, how far and in which direction.
//!
//! Ported from WSJT-X 3.0.2: `lib/grid2deg.f90` (the centre of a locator), `lib/geodist.f90`
//! (distance and azimuth on the Clarke 1866 ellipsoid, after P. D. Thomas, "Spheroidal geodesics,
//! reference systems & local geometry", U.S. Naval Oceanographic Office SP-138, 1970) and the
//! special cases of `lib/azdist.f90`. WSJT-X computes in single precision and rounds to whole
//! kilometres and degrees; this computes in double, which can differ from it by one in the last
//! place.

use std::fmt;

/// A Maidenhead locator of four or six characters: `KN29`, `KN29at`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Grid {
    /// Upper case for the field and square, lower case for the subsquare; `len` of them used.
    chars: [u8; 6],
    len: u8,
}

impl Grid {
    /// `text` as a locator: two letters `A`–`R`, two digits, and optionally two letters `A`–`X`,
    /// in either case. `RR73` reads as a locator here; whether a message means it as one is for
    /// the message to say.
    pub fn parse(text: &str) -> Option<Self> {
        let b = text.trim().as_bytes();
        if b.len() != 4 && b.len() != 6 {
            return None;
        }
        let field = |c: u8| matches!(c.to_ascii_uppercase(), b'A'..=b'R');
        let sub = |c: u8| matches!(c.to_ascii_lowercase(), b'a'..=b'x');
        if !(field(b[0]) && field(b[1]) && b[2].is_ascii_digit() && b[3].is_ascii_digit()) {
            return None;
        }
        if b.len() == 6 && !(sub(b[4]) && sub(b[5])) {
            return None;
        }
        let mut chars = [b'm'; 6];
        for (i, &c) in b.iter().enumerate() {
            chars[i] = if i < 4 {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            };
        }
        Some(Grid {
            chars,
            len: b.len() as u8,
        })
    }

    /// The four characters of the square: what the log and the "new locator" mark compare.
    #[expect(
        clippy::expect_used,
        reason = "only Grid::parse makes a Grid, of the ASCII letters and digits it has checked"
    )]
    pub fn square(&self) -> &str {
        std::str::from_utf8(&self.chars[..4]).expect("ASCII by construction")
    }

    /// The centre, in degrees: latitude north positive, longitude east positive. A square of four
    /// characters is taken at its subsquare `mm`, as WSJT-X takes it.
    pub fn position(self) -> (f64, f64) {
        let c = |i: usize| f64::from(self.chars[i]);
        let west = 180.0
            - 20.0 * (c(0) - f64::from(b'A'))
            - 2.0 * (c(2) - f64::from(b'0'))
            - 5.0 * (c(4) - f64::from(b'a') + 0.5) / 60.0;
        let north = -90.0
            + 10.0 * (c(1) - f64::from(b'A'))
            + (c(3) - f64::from(b'0'))
            + 2.5 * (c(5) - f64::from(b'a') + 0.5) / 60.0;
        (north, -west)
    }
}

impl fmt::Display for Grid {
    #[expect(
        clippy::expect_used,
        reason = "only Grid::parse makes a Grid, of the ASCII letters and digits it has checked"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = std::str::from_utf8(&self.chars[..self.len as usize]);
        f.write_str(text.expect("ASCII by construction"))
    }
}

/// A locator goes to JSON and comes back as its text: `"KN29"`.
impl serde::Serialize for Grid {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for Grid {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = <std::borrow::Cow<'de, str>>::deserialize(d)?;
        Grid::parse(&text)
            .ok_or_else(|| serde::de::Error::custom(format!("not a locator: {text:?}")))
    }
}

impl fmt::Debug for Grid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Grid({self})")
    }
}

/// How far `to` is from `from` and in which direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Path {
    /// Kilometres along the ellipsoid.
    pub km: f64,
    /// Degrees from true north, clockwise, the way to turn the antenna at `from`.
    pub azimuth: f64,
}

/// The path from one locator to another.
pub fn path(from: Grid, to: Grid) -> Path {
    if from == to {
        return Path {
            km: 0.0,
            azimuth: 0.0,
        };
    }
    let (lat1, lon1) = from.position();
    let (lat2, lon2) = to.position();
    // azdist.f90 takes antipodes as 20 400 km, where the azimuth means nothing.
    let difflong = (lon2 - lon1 + 720.0) % 360.0;
    if (lat1 + lat2).abs() < 1e-6 && (difflong - 180.0).abs() < 1e-6 {
        return Path {
            km: 20_400.0,
            azimuth: 0.0,
        };
    }
    geodist(lat1, lon1, lat2, lon2)
}

/// `geodist.f90`, with longitudes east positive as they come in here: from `(lat1, lon1)` to
/// `(lat2, lon2)`.
fn geodist(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> Path {
    if (lat1 - lat2).abs() < 0.02 && (lon1 - lon2).abs() < 0.02 {
        return Path {
            km: 0.0,
            azimuth: 0.0,
        };
    }
    // Clarke 1866.
    const AL: f64 = 6_378_206.4;
    const BL: f64 = 6_356_583.8;
    const D2R: f64 = std::f64::consts::PI / 180.0;
    const PI2: f64 = 2.0 * std::f64::consts::PI;
    let boa = BL / AL;
    let f = 1.0 - boa;
    // The Fortran takes longitudes west positive: its `L2R - L1R` is `lon1 - lon2` here.
    let (p1r, p2r) = (lat1 * D2R, lat2 * D2R);
    let dlr = (lon1 - lon2) * D2R;
    let t1r = (boa * p1r.tan()).atan();
    let t2r = (boa * p2r.tan()).atan();
    let tm = (t1r + t2r) / 2.0;
    let dtm = (t2r - t1r) / 2.0;
    let (stm, ctm) = (tm.sin(), tm.cos());
    let (sdtm, cdtm) = (dtm.sin(), dtm.cos());
    let kl = stm * cdtm;
    let kk = sdtm * ctm;
    let sdlmr = (dlr / 2.0).sin();
    let l = sdtm * sdtm + sdlmr * sdlmr * (cdtm * cdtm - stm * stm);
    let cd = 1.0 - 2.0 * l;
    let dl = cd.acos();
    let sd = dl.sin();
    let t = dl / sd;
    let u = 2.0 * kl * kl / (1.0 - l);
    let v = 2.0 * kk * kk / l;
    let d = 4.0 * t * t;
    let x = u + v;
    let e = -2.0 * cd;
    let y = u - v;
    let a = -d * e;
    let ff64 = f * f / 64.0;
    let km = AL
        * sd
        * (t - (f / 4.0) * (t * x - y)
            + ff64 * (x * (a + (t - (a + e) / 2.0) * x) + y * (-2.0 * d + e * y) + d * x * y))
        / 1000.0;
    let tdlpm = ((dlr
        + (-((e * (4.0 - x) + 2.0 * y)
            * ((f / 2.0) * t + ff64 * (32.0 * t + (a - 20.0 * t) * x - 2.0 * (d + 2.0) * y))
            / 4.0)
            * dlr.tan()))
        / 2.0)
        .tan();
    let hapbr = sdtm.atan2(ctm * tdlpm);
    let hambr = cdtm.atan2(stm * tdlpm);
    let a1m2 = (PI2 + hambr - hapbr).rem_euclid(PI2);
    // The Fortran's last step, "fix the mirrored coords".
    Path {
        km,
        azimuth: (360.0 - a1m2 / D2R).rem_euclid(360.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn grid(s: &str) -> Grid {
        Grid::parse(s).unwrap()
    }

    #[test]
    fn locators_read_in_either_case() {
        assert_eq!(grid("kn29").to_string(), "KN29");
        assert_eq!(grid("KN29AT").to_string(), "KN29at");
        assert_eq!(grid("KN29at").square(), "KN29");
        for bad in [
            "", "KN2", "KN29a", "SN29", "KN2X", "KN29ay", "KN29a1", "KN29 ",
        ] {
            assert!(Grid::parse(bad).is_none() || bad.trim() != bad, "{bad:?}");
        }
        assert!(Grid::parse("SN29").is_none());
        assert!(Grid::parse("KN29ay").is_none());
    }

    #[test]
    fn a_locator_is_its_text_in_json() {
        assert_eq!(
            serde_json::to_string(&grid("KN29at")).unwrap(),
            r#""KN29at""#
        );
        let back: Grid = serde_json::from_str(r#""kn29""#).unwrap();
        assert_eq!(back, grid("KN29"));
        assert!(serde_json::from_str::<Grid>(r#""RR73x""#).is_err());
    }

    #[test]
    fn the_centre_of_a_square_is_where_wsjtx_takes_it() {
        // grid2deg.f90: KN29, 24-26° E and 49-50° N, is taken at KN29mm.
        let (lat, lon) = grid("KN29").position();
        assert!((lat - (49.0 + 31.25 / 60.0)).abs() < 1e-9, "{lat}");
        assert!((lon - (24.0 + 62.5 / 60.0)).abs() < 1e-9, "{lon}");
        assert_eq!(grid("KN29").position(), grid("KN29mm").position());
        // FN42: Massachusetts, west of Greenwich.
        let (lat, lon) = grid("FN42").position();
        assert!(
            lat > 42.0 && lat < 43.0 && lon < -70.0 && lon > -72.0,
            "{lat} {lon}"
        );
    }

    /// What WSJT-X's own `azdist` gives for the same pairs: its Fortran, built in the WSJT-X fork
    /// (`libwsjt_fort.a`), called from a few lines of C.
    #[test]
    fn distance_and_azimuth_agree_with_wsjtx() {
        for (from, to, km, azimuth) in [
            ("KN29", "FN42", 6953.0, 304.0),
            ("FN42", "KN29", 6953.0, 47.0),
            ("KN29", "PM95", 8570.0, 50.0),
            ("KN29", "JN58", 1029.0, 269.0),
            ("KN29", "QF22", 15123.0, 98.0),
            ("KN29", "GG66", 10751.0, 242.0),
            ("KN29", "BL11", 12133.0, 2.0),
            ("KN29", "KN28", 111.0, 180.0),
            ("KN29", "KN29ma", 56.0, 180.0),
            ("KN29at", "KO50", 506.0, 78.0),
            ("AA00", "RR99", 19892.0, 359.0),
        ] {
            let p = path(grid(from), grid(to));
            assert!((p.km - km).abs() <= 1.0, "{from} {to}: {} km", p.km);
            let off = (p.azimuth - azimuth + 540.0) % 360.0 - 180.0;
            assert!(off.abs() <= 1.0, "{from} {to}: {}°", p.azimuth);
        }
    }

    #[test]
    fn the_same_square_is_no_distance() {
        assert_eq!(path(grid("KN29"), grid("KN29")).km, 0.0);
        assert_eq!(path(grid("KN29"), grid("KN29mm")).km, 0.0);
    }

    proptest! {
        /// A locator comes from the settings, a log, another program: any text is one or is
        /// none, and one that is reads back from what it writes.
        #[test]
        fn any_text_is_a_locator_or_none(text in prop_oneof!["[A-Ra-r]{2}[0-9]{2}([A-Xa-x]{2})?", "\\PC{0,8}"]) {
            if let Some(grid) = Grid::parse(&text) {
                prop_assert_eq!(Grid::parse(&grid.to_string()), Some(grid));
                prop_assert_eq!(grid.square().len(), 4);
                let _ = grid.position();
            }
        }
    }
}
