// SPDX-License-Identifier: GPL-3.0-only
//! Spots to PSK Reporter (pskreporter.info) over UDP, in IPFIX.
//!
//! The packets are ported from the owner's fork of WSJT-X 3.0.2, `Network/PSKReporterIPFIX.cpp`;
//! when they go and which spots wait or are dropped, from `Network/PSKReporter.cpp`: a report
//! every 121 s, the templates in the first three and in three more after each hour, a station
//! spotted again only after 5 minutes (except above 49 MHz), at most 2048 spots waiting, and a
//! report with no spots every 125th time, so that the collector keeps the receiver. The eclipse
//! exception of that file (every spot through for HamSCI around an eclipse) is not ported.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, Hasher};

pub const HOST: &str = "report.pskreporter.info";
pub const PORT: u16 = 4739;
/// Seconds between reports: `MIN_SEND_INTERVAL + 1`.
pub const REPORT_SECONDS: u64 = 121;
/// Seconds between the hourly sends of the templates.
const DESCRIPTOR_SECONDS: u64 = 3600;
/// A datagram that fits a 1000-byte IPv6 packet.
const MAX_UDP_PAYLOAD: usize = 1000 - 40 - 8;
const FLUSH_INTERVAL: u32 = 120 + 5;
const MAX_PENDING_SPOTS: usize = 2048;
const CACHE_TIMEOUT: u64 = 300;
const CACHE_FORGET: u64 = 600;

const CALLSIGN_LIMIT: usize = 32;
const LOCATOR_LIMIT: usize = 16;
const MODE_LIMIT: usize = 16;
const PROGRAM_INFO_LIMIT: usize = 80;
const ANTENNA_LIMIT: usize = 128;
const RIG_INFORMATION_LIMIT: usize = 128;

/// PSK Reporter's enterprise number for its IPFIX elements.
const PEN: u32 = 30351;
const SENDER_TEMPLATE_ID: u16 = 0x50e3;
const RECEIVER_TEMPLATE_ID: u16 = 0x50e2;

/// The station that heard the spots.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Receiver {
    pub callsign: String,
    pub locator: String,
    pub program_info: String,
    pub antenna: String,
    pub rig_information: String,
}

/// A station heard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    pub callsign: String,
    pub locator: String,
    pub snr: i32,
    /// The dial frequency plus the audio frequency, Hz.
    pub frequency: u64,
    pub mode: String,
    /// When it was heard, seconds since 1970 UTC.
    pub time: u32,
}

fn pad(bytes: &mut Vec<u8>) {
    while !bytes.len().is_multiple_of(4) {
        bytes.push(0);
    }
}

/// Pad to four bytes and write the length, padding included, at `offset`.
fn set_length(bytes: &mut Vec<u8>) {
    pad(bytes);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a message is cut near MAX_UDP_PAYLOAD, 952 bytes, far below what a u16 holds"
    )]
    let len = bytes.len() as u16;
    bytes[2..4].copy_from_slice(&len.to_be_bytes());
}

fn padded(len: usize) -> usize {
    len.next_multiple_of(4)
}

/// At most `max` bytes of `s`, cut where a character starts.
fn bounded(s: &str, max: usize) -> &[u8] {
    let mut n = s.len().min(max);
    while n > 0 && !s.is_char_boundary(n) {
        n -= 1;
    }
    &s.as_bytes()[..n]
}

fn put_str(out: &mut Vec<u8>, s: &str, limit: usize) {
    let b = bounded(s, limit.min(255));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "bounded to 255 bytes just above"
    )]
    out.push(b.len() as u8);
    out.extend_from_slice(b);
}

fn put16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn put32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn descriptor_sets() -> Vec<u8> {
    let mut sets = Vec::new();
    // Sender information: callsign, frequency, SNR, mode, locator, information source, time.
    let mut d = Vec::new();
    for v in [2, 0, SENDER_TEMPLATE_ID, 7] {
        put16(&mut d, v);
    }
    for (id, len) in [
        (0x8000 + 1, 0xffff),  // senderCallsign
        (0x8000 + 5, 5),       // frequency, a 5-byte unsigned integer
        (0x8000 + 6, 1),       // sNR
        (0x8000 + 10, 0xffff), // mode
        (0x8000 + 3, 0xffff),  // senderLocator
        (0x8000 + 11, 1),      // informationSource
    ] {
        put16(&mut d, id);
        put16(&mut d, len);
        put32(&mut d, PEN);
    }
    put16(&mut d, 150); // dateTimeSeconds
    put16(&mut d, 4);
    set_length(&mut d);
    sets.extend_from_slice(&d);
    // Receiver information, an options template scoped by the receiver's callsign.
    let mut d = Vec::new();
    for v in [3, 0, RECEIVER_TEMPLATE_ID, 5, 1] {
        put16(&mut d, v);
    }
    for id in [
        0x8000 + 2,  // receiverCallsign, the scope
        0x8000 + 4,  // receiverLocator
        0x8000 + 8,  // decodingSoftware
        0x8000 + 9,  // antennaInformation
        0x8000 + 13, // rigInformation
    ] {
        put16(&mut d, id);
        put16(&mut d, 0xffff);
        put32(&mut d, PEN);
    }
    set_length(&mut d);
    sets.extend_from_slice(&d);
    sets
}

fn receiver_set(r: &Receiver) -> Vec<u8> {
    let mut d = Vec::new();
    put16(&mut d, RECEIVER_TEMPLATE_ID);
    put16(&mut d, 0);
    put_str(&mut d, &r.callsign, CALLSIGN_LIMIT);
    put_str(&mut d, &r.locator, LOCATOR_LIMIT);
    put_str(&mut d, &r.program_info, PROGRAM_INFO_LIMIT);
    put_str(&mut d, &r.antenna, ANTENNA_LIMIT);
    put_str(&mut d, &r.rig_information, RIG_INFORMATION_LIMIT);
    set_length(&mut d);
    d
}

fn spot_record(s: &Spot) -> Vec<u8> {
    let mut d = Vec::new();
    put_str(&mut d, &s.callsign, CALLSIGN_LIMIT);
    // Five bytes: the low 40 bits.
    d.extend_from_slice(&s.frequency.to_be_bytes()[3..]);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to what an i8 holds, and sent as its byte"
    )]
    d.push(s.snr.clamp(-128, 127) as i8 as u8);
    put_str(&mut d, &s.mode, MODE_LIMIT);
    put_str(&mut d, &s.locator, LOCATOR_LIMIT);
    d.push(1); // informationSource: automatic
    put32(&mut d, s.time);
    d
}

fn sender_set(records: &[Vec<u8>]) -> Vec<u8> {
    let mut d = Vec::new();
    put16(&mut d, SENDER_TEMPLATE_ID);
    put16(&mut d, 0);
    for r in records {
        d.extend_from_slice(r);
    }
    set_length(&mut d);
    d
}

fn message(sets: &[u8], sequence: u32, observation_id: u32, export_time: u32) -> Vec<u8> {
    let mut d = Vec::new();
    put16(&mut d, 10);
    put16(&mut d, 0);
    put32(&mut d, export_time);
    put32(&mut d, sequence);
    put32(&mut d, observation_id);
    d.extend_from_slice(sets);
    set_length(&mut d);
    d
}

/// The datagrams for `spots`, each with the number of spots it carries: as many spots in each as
/// fit, the templates (if asked for) in the first one only, the receiver in each.
pub fn build_packets(
    receiver: &Receiver,
    spots: &[Spot],
    include_descriptors: bool,
    mut sequence: u32,
    observation_id: u32,
    export_time: u32,
    max_payload: usize,
) -> Vec<(Vec<u8>, u32)> {
    let mut first_base = if include_descriptors {
        descriptor_sets()
    } else {
        Vec::new()
    };
    let receiver_set = receiver_set(receiver);
    first_base.extend_from_slice(&receiver_set);
    if spots.is_empty() {
        return vec![(
            message(&first_base, sequence, observation_id, export_time),
            0,
        )];
    }
    let mut packets = Vec::new();
    let mut base = first_base;
    let mut records: Vec<Vec<u8>> = Vec::new();
    let mut record_bytes = 0;
    for spot in spots {
        let record = spot_record(spot);
        let candidate = padded(16 + base.len() + padded(4 + record_bytes + record.len()));
        if !records.is_empty() && candidate > max_payload {
            let mut sets = base.clone();
            sets.extend_from_slice(&sender_set(&records));
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a packet holds a few dozen records, and IPFIX counts them modulo 2^32 anyway"
            )]
            let count = records.len() as u32;
            packets.push((message(&sets, sequence, observation_id, export_time), count));
            sequence = sequence.wrapping_add(count);
            records.clear();
            record_bytes = 0;
            base = receiver_set.clone();
        }
        record_bytes += record.len();
        records.push(record);
    }
    let mut sets = base;
    sets.extend_from_slice(&sender_set(&records));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a packet holds a few dozen records, and IPFIX counts them modulo 2^32 anyway"
    )]
    let count = records.len() as u32;
    packets.push((message(&sets, sequence, observation_id, export_time), count));
    packets
}

/// What to send and when: the spots waiting, the cache of stations spotted lately, the timers.
pub struct Reporter {
    observation_id: u32,
    sequence: u32,
    send_descriptors: u32,
    flush_counter: u32,
    spots: VecDeque<Spot>,
    cache: HashMap<String, u64>,
    next_report: u64,
    next_descriptors: u64,
}

impl Reporter {
    /// A reporter started at `now`, seconds since 1970.
    pub fn new(now: u64) -> Self {
        Reporter {
            observation_id: random_u32(),
            sequence: 0,
            send_descriptors: 3,
            flush_counter: 0,
            spots: VecDeque::new(),
            cache: HashMap::new(),
            next_report: now + REPORT_SECONDS,
            next_descriptors: now + DESCRIPTOR_SECONDS,
        }
    }

    /// Queue a spot, unless the station went out less than five minutes ago. `false` when the
    /// queue was full and the oldest spot was dropped.
    pub fn add(&mut self, spot: Spot, now: u64) -> bool {
        let fresh = match self.cache.get(&spot.callsign) {
            None => true,
            Some(&t) => now.saturating_sub(t) > CACHE_TIMEOUT,
        };
        if fresh || spot.frequency > 49_000_000 {
            self.cache.insert(spot.callsign.clone(), now);
            self.spots.push_back(spot);
        }
        let mut accepted = true;
        while self.spots.len() > MAX_PENDING_SPOTS {
            self.spots.pop_front();
            accepted = false;
        }
        self.cache
            .retain(|_, t| now.saturating_sub(*t) <= CACHE_FORGET);
        accepted
    }

    /// The seconds until something is due.
    pub fn next_due(&self) -> u64 {
        self.next_report.min(self.next_descriptors)
    }

    /// The datagrams due at `now`: none until the report timer runs out.
    pub fn poll(&mut self, receiver: &Receiver, now: u64) -> Vec<Vec<u8>> {
        if now >= self.next_descriptors {
            // The collector may have restarted and forgotten the templates.
            self.send_descriptors = 3;
            self.next_descriptors = now + DESCRIPTOR_SECONDS;
        }
        if now < self.next_report {
            return Vec::new();
        }
        self.next_report = now + REPORT_SECONDS;
        self.flush_counter = self.flush_counter.wrapping_add(1);
        let flush = self.flush_counter.is_multiple_of(FLUSH_INTERVAL);
        if self.spots.is_empty() && !flush && self.send_descriptors == 0 {
            return Vec::new();
        }
        let spots: Vec<Spot> = self.spots.drain(..).collect();
        let include_descriptors = self.send_descriptors > 0;
        if include_descriptors {
            self.send_descriptors -= 1;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "IPFIX's export time is the Unix time in 32 bits, as the protocol has it until 2106"
        )]
        let packets = build_packets(
            receiver,
            &spots,
            include_descriptors,
            self.sequence,
            self.observation_id,
            now as u32,
            MAX_UDP_PAYLOAD,
        );
        packets
            .into_iter()
            .map(|(payload, count)| {
                self.sequence = self.sequence.wrapping_add(count);
                payload
            })
            .collect()
    }
}

/// A random number from the standard library's per-process random keys.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the low 32 bits of a random hash are as random as the rest"
)]
fn random_u32() -> u32 {
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    );
    h.finish() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn receiver() -> Receiver {
        Receiver {
            callsign: "UR3PKI".into(),
            locator: "KN29".into(),
            program_info: "ft-station 0.1.0".into(),
            antenna: String::new(),
            rig_information: "No CAT control".into(),
        }
    }

    fn spot(call: &str) -> Spot {
        Spot {
            callsign: call.into(),
            locator: "FN42".into(),
            snr: -12,
            frequency: 14_075_234,
            mode: "FT8".into(),
            time: 1_796_379_330,
        }
    }

    fn be16(b: &[u8], at: usize) -> usize {
        u16::from_be_bytes([b[at], b[at + 1]]) as usize
    }

    #[test]
    fn a_packet_is_laid_out_as_the_templates_say() {
        let p = build_packets(
            &receiver(),
            &[spot("K1ABC")],
            true,
            7,
            0x1234_5678,
            1000,
            952,
        );
        assert_eq!(p.len(), 1);
        let (b, count) = &p[0];
        assert_eq!(*count, 1);
        // Message header: version 10, length, export time, sequence, observation id.
        assert_eq!(be16(b, 0), 10);
        assert_eq!(be16(b, 2), b.len());
        assert_eq!(
            &b[4..16],
            &[0, 0, 3, 0xe8, 0, 0, 0, 7, 0x12, 0x34, 0x56, 0x78]
        );
        // The sets follow, each a multiple of four long: the two templates, the receiver, the
        // sender.
        let mut at = 16;
        let mut ids = Vec::new();
        while at < b.len() {
            let len = be16(b, at + 2);
            assert_eq!(len % 4, 0);
            ids.push(be16(b, at));
            at += len;
        }
        assert_eq!(at, b.len());
        assert_eq!(ids, [2, 3, 0x50e2, 0x50e3]);
        // The sender template: 7 fields, the frequency 5 bytes.
        assert_eq!(&b[16 + 4..16 + 8], &[0x50, 0xe3, 0, 7]);
        // The spot: callsign, the frequency in 5 bytes, SNR, mode, locator, source, time.
        let tail = {
            let mut r = Vec::new();
            put_str(&mut r, "K1ABC", 32);
            r.extend_from_slice(&[0, 0x00, 0xd6, 0xc5, 0x62]);
            r.push(0xf4);
            put_str(&mut r, "FT8", 16);
            put_str(&mut r, "FN42", 16);
            r.push(1);
            r.extend_from_slice(&1_796_379_330_u32.to_be_bytes());
            r
        };
        let sender_at = b.windows(2).rposition(|w| w == [0x50, 0xe3]).unwrap();
        assert_eq!(&b[sender_at + 4..sender_at + 4 + tail.len()], &tail[..]);
    }

    #[test]
    fn spots_that_do_not_fit_go_in_more_packets_without_the_templates() {
        let spots: Vec<Spot> = (0..100).map(|i| spot(&format!("K{i}ABC"))).collect();
        let p = build_packets(&receiver(), &spots, true, 0, 1, 1000, 952);
        assert!(p.len() > 1);
        assert_eq!(p.iter().map(|(_, n)| n).sum::<u32>(), 100);
        let rs = receiver_set(&receiver());
        let mut sequence = 0u32;
        for (i, (b, n)) in p.iter().enumerate() {
            assert!(b.len() <= 952);
            assert_eq!(&b[8..12], &sequence.to_be_bytes());
            sequence += n;
            // Templates in the first only; the receiver in each.
            assert_eq!(be16(b, 16) == 2, i == 0);
            assert!(b.windows(rs.len()).any(|w| w == rs.as_slice()));
        }
    }

    #[test]
    fn a_station_goes_out_again_only_after_five_minutes() {
        let mut r = Reporter::new(0);
        assert!(r.add(spot("K1ABC"), 0));
        r.add(spot("K1ABC"), 100);
        assert_eq!(r.spots.len(), 1);
        r.add(spot("K1ABC"), 301);
        assert_eq!(r.spots.len(), 2);
        // Nothing before the report is due; then everything at once, the templates included.
        assert!(r.poll(&receiver(), 120).is_empty());
        let p = r.poll(&receiver(), 121);
        assert_eq!(p.len(), 1);
        assert_eq!(be16(&p[0], 16), 2);
        assert!(r.spots.is_empty());
        assert_eq!(r.sequence, 2);
    }

    #[test]
    fn a_string_is_cut_where_a_character_starts() {
        assert_eq!(bounded("Αθήνα", 3), "Α".as_bytes());
        assert_eq!(bounded("UR3PKI", 32), b"UR3PKI");
    }
}
