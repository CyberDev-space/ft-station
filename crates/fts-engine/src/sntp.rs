// SPDX-License-Identifier: GPL-3.0-only
//! The time of time servers, by SNTP (RFC 4330): how far the computer's clock is from UTC.
//!
//! FT8 and FT4 need the station's clock within a second of UTC, and a decode's DT grows with
//! every tenth of a second it is off. The program keeps its own time by what the servers say
//! (`Settings::clock`) and leaves the computer's clock alone: setting that needs the
//! administrator, and other programs read it.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

use crate::time::now_ms;

/// The port of a time server, where a server's name gives none.
pub const PORT: u16 = 123;
/// How long an answer is waited for.
const TIMEOUT: Duration = Duration::from_millis(1500);
/// The questions asked of each server: the answer that came back fastest is taken.
const TRIES: usize = 2;
/// Seconds from 1900, NTP's era 0, to 1970.
const NTP_TO_UNIX_S: f64 = 2_208_988_800.0;
/// Seconds in an NTP era: its seconds wrap in 2036.
const ERA_S: f64 = 4_294_967_296.0;

/// What one exchange with a server found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// What UTC is ahead of the computer's clock by, ms.
    pub offset_ms: f64,
    /// The time there and back, the server's own time left out, ms: the offset is good to half
    /// of it.
    pub delay_ms: f64,
}

/// The best of what the servers said.
#[derive(Clone, Debug, PartialEq)]
pub struct Measured {
    pub server: String,
    pub sample: Sample,
}

/// The question: an SNTP version 4 client's packet, its transmit time `t1_ms` (ms since 1970,
/// the computer's clock). The server sends the same eight bytes back as the originate time, by
/// which its answer is known.
pub fn request(t1_ms: f64) -> [u8; 48] {
    let mut p = [0u8; 48];
    // LI 0, version 4, mode 3 (client).
    p[0] = (4 << 3) | 3;
    p[40..48].copy_from_slice(&timestamp(t1_ms));
    p
}

/// The answer `p` to the question `sent`, taken at `t4_ms` (the computer's clock), as the offset
/// and delay of RFC 4330 section 5. An answer to another question, from a server that says it
/// has no time or one that asks not to be asked ("kiss of death": stratum 0) is refused.
pub fn reply(p: &[u8], sent: &[u8; 48], t4_ms: f64) -> Result<Sample, String> {
    if p.len() < 48 {
        return Err("a short answer".into());
    }
    let leap = p[0] >> 6;
    let version = (p[0] >> 3) & 7;
    let mode = p[0] & 7;
    let stratum = p[1];
    if mode != 4 || !(3..=4).contains(&version) {
        return Err("not a time server's answer".into());
    }
    if p[24..32] != sent[40..48] {
        return Err("an answer to another question".into());
    }
    if stratum == 0 {
        let code = String::from_utf8_lossy(&p[12..16])
            .trim_end_matches('\0')
            .to_string();
        return Err(format!("the server refused ({code})"));
    }
    if leap == 3 || stratum > 15 {
        return Err("the server has no time itself".into());
    }
    let t1 = from_timestamp(&sent[40..48]);
    let t2 = from_timestamp(&p[32..40]);
    let t3 = from_timestamp(&p[40..48]);
    if p[40..48] == [0; 8] {
        return Err("an answer with no time".into());
    }
    Ok(Sample {
        offset_ms: ((t2 - t1) + (t3 - t4_ms)) / 2.0,
        delay_ms: ((t4_ms - t1) - (t3 - t2)).max(0.0),
    })
}

/// Ask each of `servers` ("name" or "name:port"), and take the answer that came back fastest:
/// the one the way there and back weighs least on.
pub fn measure(servers: &[String]) -> Result<Measured, String> {
    let mut best: Option<Measured> = None;
    let mut errors = Vec::new();
    for server in servers.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        match ask(server) {
            Ok(sample) => {
                if best
                    .as_ref()
                    .is_none_or(|b| sample.delay_ms < b.sample.delay_ms)
                {
                    best = Some(Measured {
                        server: server.to_string(),
                        sample,
                    });
                }
            }
            Err(e) => errors.push(format!("{server}: {e}")),
        }
    }
    best.ok_or_else(|| {
        if errors.is_empty() {
            "no time server is given".into()
        } else {
            errors.join("; ")
        }
    })
}

/// The best of [`TRIES`] exchanges with one server.
fn ask(server: &str) -> Result<Sample, String> {
    let addr = address(server)?;
    let local: SocketAddr = if addr.is_ipv4() {
        (Ipv4Addr::UNSPECIFIED, 0).into()
    } else {
        (Ipv6Addr::UNSPECIFIED, 0).into()
    };
    let socket = UdpSocket::bind(local).map_err(|e| e.to_string())?;
    socket.connect(addr).map_err(|e| e.to_string())?;
    socket
        .set_read_timeout(Some(TIMEOUT))
        .map_err(|e| e.to_string())?;
    let mut best: Option<Sample> = None;
    let mut error = String::new();
    for _ in 0..TRIES {
        let sent = request(now_ms());
        if let Err(e) = socket.send(&sent) {
            error = e.to_string();
            continue;
        }
        let asked = Instant::now();
        let mut buf = [0u8; 64];
        // Answers to an earlier question that came too late are passed over.
        while asked.elapsed() < TIMEOUT {
            match socket.recv(&mut buf) {
                Ok(n) => {
                    let t4 = now_ms();
                    match reply(&buf[..n], &sent, t4) {
                        Ok(s) => {
                            if best.is_none_or(|b| s.delay_ms < b.delay_ms) {
                                best = Some(s);
                            }
                            break;
                        }
                        Err(e) => error = e,
                    }
                }
                Err(e) => {
                    error = if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) {
                        "no answer".into()
                    } else {
                        e.to_string()
                    };
                    break;
                }
            }
        }
    }
    best.ok_or(error)
}

/// Where `server` is: its own port, or [`PORT`].
fn address(server: &str) -> Result<SocketAddr, String> {
    let found = match server.to_socket_addrs() {
        Ok(a) => Ok(a),
        Err(_) => (server, PORT).to_socket_addrs(),
    };
    found
        .map_err(|e| e.to_string())?
        .next()
        .ok_or_else(|| "no address".into())
}

/// NTP's 64-bit timestamp of `ms` since 1970: seconds since 1900 and their fraction, the
/// seconds of the era it is in.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the seconds are taken into the era, below 2^32, and their fraction is below one"
)]
fn timestamp(ms: f64) -> [u8; 8] {
    let s = ms / 1000.0 + NTP_TO_UNIX_S;
    let s = s.rem_euclid(ERA_S);
    let whole = s.floor();
    let fraction = ((s - whole) * ERA_S) as u64;
    let mut out = [0u8; 8];
    out[..4].copy_from_slice(&(whole as u32).to_be_bytes());
    out[4..].copy_from_slice(&(fraction.min(u64::from(u32::MAX)) as u32).to_be_bytes());
    out
}

/// Milliseconds since 1970 of an NTP timestamp. Its seconds with the top bit clear are of era 1,
/// from 2036 on (RFC 4330 section 3).
fn from_timestamp(b: &[u8]) -> f64 {
    let whole = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
    let fraction = u32::from_be_bytes([b[4], b[5], b[6], b[7]]);
    let era = if whole & 0x8000_0000 == 0 { ERA_S } else { 0.0 };
    (era + f64::from(whole) + f64::from(fraction) / ERA_S - NTP_TO_UNIX_S) * 1000.0
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use proptest::prelude::*;

    /// A server's answer to `asked`: received at `t2_ms`, sent at `t3_ms`.
    fn answer(asked: &[u8; 48], t2_ms: f64, t3_ms: f64) -> [u8; 48] {
        let mut p = [0u8; 48];
        p[0] = (4 << 3) | 4;
        p[1] = 2;
        p[24..32].copy_from_slice(&asked[40..48]);
        p[32..40].copy_from_slice(&timestamp(t2_ms));
        p[40..48].copy_from_slice(&timestamp(t3_ms));
        p
    }

    #[test]
    fn timestamps_go_there_and_back_within_a_microsecond() {
        for ms in [
            0.0,
            1_797_552_000_123.25,
            // Past 2036-02-07, in NTP's era 1.
            2_085_978_496_000.0 + 5_000.5,
        ] {
            assert!((from_timestamp(&timestamp(ms)) - ms).abs() < 0.001, "{ms}");
        }
    }

    #[test]
    fn the_offset_and_delay_are_rfc_4330s() {
        // The computer is 1.5 s behind; 20 ms each way, 2 ms at the server.
        let t1 = 1_797_552_000_000.0;
        let asked = request(t1);
        assert_eq!(asked[0], 0b00_100_011);
        let p = answer(&asked, t1 + 1500.0 + 20.0, t1 + 1500.0 + 22.0);
        let s = reply(&p, &asked, t1 + 42.0).unwrap();
        assert!((s.offset_ms - 1500.0).abs() < 0.01, "{s:?}");
        assert!((s.delay_ms - 40.0).abs() < 0.01, "{s:?}");
    }

    #[test]
    fn what_is_no_answer_to_the_question_is_refused() {
        let t1 = 1_797_552_000_000.0;
        let asked = request(t1);
        let good = answer(&asked, t1, t1);
        let other = answer(&request(t1 + 1.0), t1, t1);
        assert!(reply(&other, &asked, t1).is_err());
        let mut kiss = good;
        kiss[1] = 0;
        kiss[12..16].copy_from_slice(b"RATE");
        assert_eq!(
            reply(&kiss, &asked, t1),
            Err("the server refused (RATE)".into())
        );
        let mut unsynchronised = good;
        unsynchronised[0] |= 3 << 6;
        assert!(reply(&unsynchronised, &asked, t1).is_err());
        let mut client = good;
        client[0] = (4 << 3) | 3;
        assert!(reply(&client, &asked, t1).is_err());
        assert!(reply(&good[..40], &asked, t1).is_err());
        assert!(reply(&good, &asked, t1).is_ok());
    }

    /// A time server on this machine that is `ahead_ms` ahead of its clock, answering `answers`
    /// questions.
    pub(crate) fn server(ahead_ms: f64, answers: usize) -> String {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = socket.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut buf = [0u8; 64];
            for _ in 0..answers {
                let Ok((n, from)) = socket.recv_from(&mut buf) else {
                    return;
                };
                let asked: [u8; 48] = buf[..n].try_into().unwrap();
                let t = now_ms() + ahead_ms;
                let _ = socket.send_to(&answer(&asked, t, t), from);
            }
        });
        addr.to_string()
    }

    #[test]
    fn the_server_that_answers_is_taken() {
        let good = server(2500.0, TRIES);
        // Nobody listens there: a port of a socket just closed.
        let silent = UdpSocket::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .to_string();
        let m = measure(&[silent.clone(), good.clone()]).unwrap();
        assert_eq!(m.server, good);
        assert!((m.sample.offset_ms - 2500.0).abs() < 50.0, "{m:?}");
        let e = measure(std::slice::from_ref(&silent)).unwrap_err();
        assert!(e.starts_with(&silent), "{e}");
        assert_eq!(
            measure(&[" ".into()]),
            Err("no time server is given".into())
        );
    }

    proptest! {
        /// A time server's answer is whatever came to the port, an answer to our question or
        /// not: it is a measurement or it is refused.
        #[test]
        fn any_answer_is_a_measurement_or_is_refused(
            mut answer in prop::collection::vec(any::<u8>(), 0..64),
            to_us in any::<bool>(),
            t1_ms in 0f64..4e12,
            t4_ms in 0f64..4e12,
        ) {
            let sent = request(t1_ms);
            if to_us && answer.len() >= 48 {
                answer[0] = (4 << 3) | 4;
                answer[24..32].copy_from_slice(&sent[40..48]);
            }
            if let Ok(sample) = reply(&answer, &sent, t4_ms) {
                prop_assert!(sample.delay_ms >= 0.0 && sample.offset_ms.is_finite());
            }
        }
    }
}
