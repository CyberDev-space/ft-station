// SPDX-License-Identifier: GPL-3.0-only
//! WSJT-X's UDP messages, for GridTracker, JTAlert, Log4OM, N1MM Logger+ and the like.
//!
//! Ported from the owner's fork of WSJT-X 3.0.2: `Network/NetworkMessage.hpp` (the messages and
//! their fields) and `Network/MessageClient.cpp` (the client: an ephemeral port of its own, a
//! heartbeat every 15 s, no message twice in a row). Qt's `QDataStream` writes big-endian; a
//! string is the length of its UTF-8 as `u32` and the bytes, `0xffffffff` for a null one; a
//! `bool` is one byte; a `float` goes out as a `double`; a `QTime` is milliseconds since
//! midnight; a `QDateTime` is the Julian day as `i64`, the `QTime`, and the time spec, `1` for
//! UTC. Schemas 2 and 3 differ in nothing these messages carry.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs, UdpSocket};

pub const MAGIC: u32 = 0xadbc_cbda;
/// The newest schema this client knows: Qt 5.2's `QDataStream`, as WSJT-X 2.x and 3.x write.
pub const SCHEMA_MAX: u32 = 3;
/// The schema a client starts with until a server says it knows a newer one.
const SCHEMA_START: u32 = 2;
/// Seconds between heartbeats: `NetworkMessage::pulse`.
pub const PULSE_SECONDS: u64 = 15;

const HEARTBEAT: u32 = 0;
const STATUS: u32 = 1;
const DECODE: u32 = 2;
const CLEAR: u32 = 3;
const REPLY: u32 = 4;
const QSO_LOGGED: u32 = 5;
const CLOSE: u32 = 6;
const REPLAY: u32 = 7;
const HALT_TX: u32 = 8;
const FREE_TEXT: u32 = 9;
const LOCATION: u32 = 11;
const LOGGED_ADIF: u32 = 12;
const HIGHLIGHT_CALLSIGN: u32 = 13;
const CONFIGURE: u32 = 15;

/// What the program is doing, sent whenever any of it changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub dial_hz: u64,
    pub mode: String,
    pub dx_call: String,
    /// The report to send, as a number: `-10`, `5`.
    pub report: String,
    pub tx_mode: String,
    pub tx_enabled: bool,
    pub transmitting: bool,
    pub decoding: bool,
    pub rx_df: u32,
    pub tx_df: u32,
    pub de_call: String,
    pub de_grid: String,
    pub dx_grid: String,
    pub tx_watchdog: bool,
    pub sub_mode: String,
    pub fast_mode: bool,
    pub special_op: u8,
    /// `u32::MAX` when the mode has none.
    pub freq_tolerance: u32,
    /// `u32::MAX` for the modes whose period is fixed, which FT8 and FT4 are.
    pub tr_period: u32,
    pub config_name: String,
    pub tx_message: String,
}

/// One decode.
#[derive(Clone, Debug, PartialEq)]
pub struct Decode {
    /// `false` when the decode is sent again for a [`Incoming::Replay`].
    pub new: bool,
    /// The period's start, milliseconds since midnight UTC.
    pub time_ms: u32,
    pub snr: i32,
    pub dt: f64,
    pub df: u32,
    /// WSJT-X's mode character: `~` for FT8, `+` for FT4.
    pub mode: String,
    pub message: String,
    pub low_confidence: bool,
    pub off_air: bool,
}

/// A QSO the operator logged.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QsoLogged {
    /// Milliseconds since 1970 UTC.
    pub time_off_ms: i64,
    pub dx_call: String,
    pub dx_grid: String,
    /// The dial frequency plus the Tx audio frequency, as WSJT-X logs it, Hz.
    pub freq_hz: u64,
    pub mode: String,
    pub report_sent: String,
    pub report_rcvd: String,
    pub tx_power: String,
    pub comments: String,
    pub name: String,
    pub time_on_ms: i64,
    pub operator_call: String,
    pub my_call: String,
    pub my_grid: String,
    pub exchange_sent: String,
    pub exchange_rcvd: String,
    pub propagation_mode: String,
    pub satellite: String,
    pub satellite_mode: String,
    pub freq_rx: String,
}

/// What a server asks of the program.
#[derive(Clone, Debug, PartialEq)]
pub enum Incoming {
    /// The server is there and knows schemas up to `max_schema`.
    Heartbeat { max_schema: u32 },
    /// Clear the decodes: 0 the band activity, 1 the Rx frequency, 2 both.
    Clear { window: u8 },
    /// A double-click on a decode the server shows.
    Reply {
        time_ms: u32,
        snr: i32,
        dt: f64,
        df: u32,
        mode: String,
        message: String,
        low_confidence: bool,
        modifiers: u8,
    },
    /// Send every decode of the band activity again.
    Replay,
    /// Stop transmitting; with `auto_only`, only take the permission away.
    HaltTx { auto_only: bool },
    /// The server went away.
    Close,
    /// A free text message for Tx5, to be sent at once with `send`; an empty one without `send`
    /// clears it.
    FreeText { text: String, send: bool },
    /// The station's locator for this session: read and not acted on.
    Location(String),
    /// Colour a callsign in the band activity: `None` clears a colour.
    Highlight {
        call: String,
        background: Option<[u8; 3]>,
        foreground: Option<[u8; 3]>,
        last_only: bool,
    },
    /// Set the mode, the Rx frequency, DX Call and DX Grid, and press "Generate Std Msgs": an
    /// empty text or a missing frequency changes nothing. Frequency tolerance, submode, fast
    /// mode and T/R period, which FT8 and FT4 do not have here, are read and dropped.
    Configure {
        mode: String,
        rx_df: Option<u32>,
        dx_call: String,
        dx_grid: String,
        generate_messages: bool,
    },
}

struct Writer(Vec<u8>);

impl Writer {
    fn new(kind: u32, schema: u32, id: &str) -> Self {
        let mut w = Writer(Vec::with_capacity(128));
        w.u32(MAGIC).u32(schema).u32(kind).utf8(id);
        w
    }
    fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }
    fn bool(&mut self, v: bool) -> &mut Self {
        self.u8(u8::from(v))
    }
    fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn i32(&mut self, v: i32) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn u64(&mut self, v: u64) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn i64(&mut self, v: i64) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn f64(&mut self, v: f64) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn utf8(&mut self, s: &str) -> &mut Self {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a datagram holds no more than 64 KiB, far below what a u32 counts"
        )]
        self.u32(s.len() as u32);
        self.0.extend_from_slice(s.as_bytes());
        self
    }
    fn qtime(&mut self, ms: u32) -> &mut Self {
        self.u32(ms)
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the milliseconds of a day are below 86 400 000"
    )]
    fn qdatetime(&mut self, unix_ms: i64) -> &mut Self {
        // 1970-01-01 is Julian day 2440588.
        self.i64(unix_ms.div_euclid(86_400_000) + 2_440_588)
            .u32(unix_ms.rem_euclid(86_400_000) as u32)
            .u8(1)
    }
}

pub fn heartbeat(schema: u32, id: &str, version: &str, revision: &str) -> Vec<u8> {
    let mut w = Writer::new(HEARTBEAT, schema, id);
    w.u32(SCHEMA_MAX).utf8(version).utf8(revision);
    w.0
}

pub fn status(schema: u32, id: &str, s: &Status) -> Vec<u8> {
    let mut w = Writer::new(STATUS, schema, id);
    w.u64(s.dial_hz)
        .utf8(&s.mode)
        .utf8(&s.dx_call)
        .utf8(&s.report)
        .utf8(&s.tx_mode)
        .bool(s.tx_enabled)
        .bool(s.transmitting)
        .bool(s.decoding)
        .u32(s.rx_df)
        .u32(s.tx_df)
        .utf8(&s.de_call)
        .utf8(&s.de_grid)
        .utf8(&s.dx_grid)
        .bool(s.tx_watchdog)
        .utf8(&s.sub_mode)
        .bool(s.fast_mode)
        .u8(s.special_op)
        .u32(s.freq_tolerance)
        .u32(s.tr_period)
        .utf8(&s.config_name)
        .utf8(&s.tx_message);
    w.0
}

pub fn decode(schema: u32, id: &str, d: &Decode) -> Vec<u8> {
    let mut w = Writer::new(DECODE, schema, id);
    w.bool(d.new)
        .qtime(d.time_ms)
        .i32(d.snr)
        .f64(d.dt)
        .u32(d.df)
        .utf8(&d.mode)
        .utf8(&d.message)
        .bool(d.low_confidence)
        .bool(d.off_air);
    w.0
}

pub fn clear(schema: u32, id: &str) -> Vec<u8> {
    Writer::new(CLEAR, schema, id).0
}

pub fn qso_logged(schema: u32, id: &str, q: &QsoLogged) -> Vec<u8> {
    let mut w = Writer::new(QSO_LOGGED, schema, id);
    w.qdatetime(q.time_off_ms)
        .utf8(&q.dx_call)
        .utf8(&q.dx_grid)
        .u64(q.freq_hz)
        .utf8(&q.mode)
        .utf8(&q.report_sent)
        .utf8(&q.report_rcvd)
        .utf8(&q.tx_power)
        .utf8(&q.comments)
        .utf8(&q.name)
        .qdatetime(q.time_on_ms)
        .utf8(&q.operator_call)
        .utf8(&q.my_call)
        .utf8(&q.my_grid)
        .utf8(&q.exchange_sent)
        .utf8(&q.exchange_rcvd)
        .utf8(&q.propagation_mode)
        .utf8(&q.satellite)
        .utf8(&q.satellite_mode)
        .utf8(&q.freq_rx);
    w.0
}

pub fn close(schema: u32, id: &str) -> Vec<u8> {
    Writer::new(CLOSE, schema, id).0
}

/// The ADIF of a logged QSO: a header and the record, as `MainWindow::acceptQSO` builds it.
/// `record` is one record without its `<eor>`.
pub fn logged_adif(schema: u32, id: &str, program: &str, record: &str) -> Vec<u8> {
    let text = format!(
        "\n<adif_ver:5>3.1.0\n<programid:{}>{program}\n<EOH>\n{record} <EOR>",
        program.len()
    );
    let mut w = Writer::new(LOGGED_ADIF, schema, id);
    w.utf8(&text);
    w.0
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        if self.0.len() < n {
            return None;
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Some(head)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn bool(&mut self) -> Option<bool> {
        self.u8().map(|b| b != 0)
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn i32(&mut self) -> Option<i32> {
        self.u32().map(u32::cast_signed)
    }
    fn f64(&mut self) -> Option<f64> {
        self.take(8)
            .map(|b| f64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }
    fn utf8(&mut self) -> Option<String> {
        let len = self.u32()?;
        if len == u32::MAX {
            return Some(String::new());
        }
        let bytes = self.take(len as usize)?;
        Some(String::from_utf8_lossy(bytes).into_owned())
    }
    /// A `QColor`: its spec, then alpha, red, green, blue and padding as 16 bits each. Only an
    /// RGB colour reads as one; an invalid colour, which clears, or any other spec reads as none.
    #[expect(
        clippy::option_option,
        reason = "whether it was read, and then a colour or the lack of one"
    )]
    fn color(&mut self) -> Option<Option<[u8; 3]>> {
        let spec = self.u8()?;
        let mut v = [0u16; 5];
        for x in &mut v {
            *x = self.u16()?;
        }
        Some((spec == 1).then(|| [(v[1] >> 8) as u8, (v[2] >> 8) as u8, (v[3] >> 8) as u8]))
    }
}

/// A datagram from a server, or `None` for one this client does not act on or cannot read.
pub fn parse(datagram: &[u8]) -> Option<Incoming> {
    let mut r = Reader(datagram);
    if r.u32()? != MAGIC {
        return None;
    }
    let _schema = r.u32()?;
    let kind = r.u32()?;
    let _id = r.utf8()?;
    Some(match kind {
        HEARTBEAT => Incoming::Heartbeat {
            max_schema: r.u32()?,
        },
        CLEAR => Incoming::Clear {
            window: r.u8().unwrap_or(0),
        },
        REPLY => Incoming::Reply {
            time_ms: r.u32()?,
            snr: r.i32()?,
            dt: r.f64()?,
            df: r.u32()?,
            mode: r.utf8()?,
            message: r.utf8()?,
            low_confidence: r.bool()?,
            modifiers: r.u8().unwrap_or(0),
        },
        REPLAY => Incoming::Replay,
        HALT_TX => Incoming::HaltTx {
            auto_only: r.bool()?,
        },
        CLOSE => Incoming::Close,
        FREE_TEXT => Incoming::FreeText {
            text: r.utf8()?,
            send: r.bool().unwrap_or(true),
        },
        LOCATION => Incoming::Location(r.utf8()?),
        HIGHLIGHT_CALLSIGN => Incoming::Highlight {
            call: r.utf8()?,
            background: r.color()?,
            foreground: r.color()?,
            last_only: r.bool().unwrap_or(false),
        },
        // `MessageClient::impl::parse_message`: the maximum quint32 means "no change".
        CONFIGURE => {
            let mode = r.utf8()?;
            let _frequency_tolerance = r.u32()?;
            let _submode = r.utf8()?;
            let _fast_mode = r.bool()?;
            let _tr_period = r.u32()?;
            let rx_df = r.u32()?;
            Incoming::Configure {
                mode,
                rx_df: (rx_df != u32::MAX).then_some(rx_df),
                dx_call: r.utf8()?,
                dx_grid: r.utf8()?,
                generate_messages: r.bool()?,
            }
        }
        _ => return None,
    })
}

/// The client: one socket of its own, sending to the server and hearing its answers.
pub struct Client {
    socket: UdpSocket,
    server: SocketAddr,
    id: String,
    schema: u32,
    last: Vec<u8>,
}

impl Client {
    /// A client of the server at `host:port`. A multicast group is joined by sending to it; the
    /// loopback interface carries it to a server on this machine.
    pub fn new(host: &str, port: u16, id: &str) -> io::Result<Client> {
        let server = (host, port).to_socket_addrs()?.next().ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, format!("{host}: no address"))
        })?;
        let local: SocketAddr = if server.is_ipv4() {
            (Ipv4Addr::UNSPECIFIED, 0).into()
        } else {
            (Ipv6Addr::UNSPECIFIED, 0).into()
        };
        let socket = UdpSocket::bind(local)?;
        if let SocketAddr::V4(v4) = server
            && v4.ip().is_multicast()
        {
            socket.set_multicast_ttl_v4(1)?;
            socket.set_multicast_loop_v4(true)?;
        }
        Ok(Client {
            socket,
            server,
            id: id.to_string(),
            schema: SCHEMA_START,
            last: Vec::new(),
        })
    }

    /// A socket that hears what the server sends this client.
    pub fn receiver(&self) -> io::Result<UdpSocket> {
        self.socket.try_clone()
    }

    pub fn server(&self) -> SocketAddr {
        self.server
    }

    /// Take on the newest schema both sides know.
    pub fn server_schema(&mut self, max_schema: u32) {
        self.schema = max_schema.clamp(SCHEMA_START, SCHEMA_MAX);
    }

    pub fn heartbeat(&self, version: &str, revision: &str) {
        let m = heartbeat(self.schema, &self.id, version, revision);
        let _ = self.socket.send_to(&m, self.server);
    }

    pub fn status(&mut self, s: &Status) {
        self.send(status(self.schema, &self.id, s));
    }

    pub fn decode(&mut self, d: &Decode) {
        self.send(decode(self.schema, &self.id, d));
    }

    pub fn clear(&mut self) {
        self.send(clear(self.schema, &self.id));
    }

    pub fn qso_logged(&mut self, q: &QsoLogged) {
        self.send(qso_logged(self.schema, &self.id, q));
    }

    pub fn logged_adif(&mut self, program: &str, record: &str) {
        self.send(logged_adif(self.schema, &self.id, program, record));
    }

    pub fn close(&mut self) {
        self.send(close(self.schema, &self.id));
    }

    /// Send a message unless it is the one sent last: the same status twice in a row tells the
    /// server nothing.
    fn send(&mut self, message: Vec<u8>) {
        if message != self.last {
            let _ = self.socket.send_to(&message, self.server);
            self.last = message;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn a_heartbeat_is_what_wsjtx_sends() {
        let m = heartbeat(2, "WSJT-X", "3.0.2", "abc");
        assert_eq!(
            hex(&m),
            concat!(
                "adbccbda",
                "00000002",
                "00000000",
                "00000006",
                "57534a542d58", // header
                "00000003",
                "00000005",
                "332e302e32",
                "00000003",
                "616263"
            )
        );
    }

    #[test]
    fn a_decode_carries_its_float_as_a_double() {
        let d = Decode {
            new: true,
            time_ms: 45_015_000,
            snr: -12,
            dt: 0.25,
            df: 1234,
            mode: "~".into(),
            message: "CQ K1ABC FN42".into(),
            low_confidence: false,
            off_air: false,
        };
        let m = decode(2, "x", &d);
        assert_eq!(
            hex(&m),
            concat!(
                "adbccbda",
                "00000002",
                "00000002",
                "00000001",
                "78",               // header, id "x"
                "01",               // new
                "02aedfd8",         // 12:30:15.000
                "fffffff4",         // -12 dB
                "3fd0000000000000", // 0.25 s, a double
                "000004d2",         // 1234 Hz
                "00000001",
                "7e", // "~"
                "0000000d",
                "4351204b3141424320464e3432", // "CQ K1ABC FN42"
                "00",
                "00" // low confidence, off air
            )
        );
    }

    #[test]
    fn times_go_as_julian_days_and_milliseconds() {
        let mut w = Writer(Vec::new());
        // 2026-12-04 10:15:30.500 UTC: Julian day 2461379.
        w.qdatetime(1_796_379_330_500);
        assert_eq!(hex(&w.0), "0000000000258ec3023383c401");
        // 2000-01-01 00:00 UTC: Julian day 2451545.
        let mut w = Writer(Vec::new());
        w.qdatetime(946_684_800_000);
        assert_eq!(&w.0[..8], &2_451_545_i64.to_be_bytes());
    }

    #[test]
    fn requests_from_a_server_are_read() {
        let mut w = Writer::new(REPLY, 3, "GridTracker");
        w.qtime(1000)
            .i32(-5)
            .f64(0.1)
            .u32(900)
            .utf8("~")
            .utf8("CQ DX UR3PKI KN29")
            .bool(false)
            .u8(0);
        assert_eq!(
            parse(&w.0),
            Some(Incoming::Reply {
                time_ms: 1000,
                snr: -5,
                dt: 0.1,
                df: 900,
                mode: "~".into(),
                message: "CQ DX UR3PKI KN29".into(),
                low_confidence: false,
                modifiers: 0,
            })
        );
        let mut w = Writer::new(HALT_TX, 3, "JTAlert");
        w.bool(true);
        assert_eq!(parse(&w.0), Some(Incoming::HaltTx { auto_only: true }));
        let mut w = Writer::new(HIGHLIGHT_CALLSIGN, 3, "JTAlert");
        w.utf8("K1ABC");
        // Red background, invalid foreground.
        w.u8(1).u32(0xffff_ffff).u32(0x0000_0000).u16_pad();
        w.u8(0).u32(0).u32(0).u16_pad();
        w.bool(true);
        assert_eq!(
            parse(&w.0),
            Some(Incoming::Highlight {
                call: "K1ABC".into(),
                background: Some([255, 0, 0]),
                foreground: None,
                last_only: true,
            })
        );
        let configure = |rx_df| {
            let mut w = Writer::new(CONFIGURE, 3, "JTAlert");
            w.utf8("FT4")
                .u32(u32::MAX)
                .utf8("")
                .bool(false)
                .u32(u32::MAX);
            w.u32(rx_df).utf8("K1ABC").utf8("FN42").bool(true);
            parse(&w.0)
        };
        assert_eq!(
            configure(1200),
            Some(Incoming::Configure {
                mode: "FT4".into(),
                rx_df: Some(1200),
                dx_call: "K1ABC".into(),
                dx_grid: "FN42".into(),
                generate_messages: true,
            })
        );
        assert!(matches!(
            configure(u32::MAX),
            Some(Incoming::Configure { rx_df: None, .. })
        ));
        assert_eq!(parse(b"not a message"), None);
    }

    impl Writer {
        fn u16_pad(&mut self) -> &mut Self {
            self.0.extend_from_slice(&[0, 0]);
            self
        }
    }

    #[test]
    fn the_client_sends_a_status_once_until_it_changes() {
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        server
            .set_read_timeout(Some(std::time::Duration::from_secs(2)))
            .unwrap();
        let port = server.local_addr().unwrap().port();
        let mut client = Client::new("127.0.0.1", port, "ft-station").unwrap();
        let mut s = Status {
            dial_hz: 14_074_000,
            ..Status::default()
        };
        client.status(&s);
        client.status(&s);
        s.tx_enabled = true;
        client.status(&s);
        let mut buf = [0u8; 2048];
        let (n1, from) = server.recv_from(&mut buf).unwrap();
        let first = buf[..n1].to_vec();
        let (n2, _) = server.recv_from(&mut buf).unwrap();
        assert_ne!(first, buf[..n2].to_vec());
        // The server answers the client's own port.
        let mut w = Writer::new(HEARTBEAT, 3, "srv");
        w.u32(3).utf8("1").utf8("r");
        server.send_to(&w.0, from).unwrap();
        let rx = client.receiver().unwrap();
        rx.set_read_timeout(Some(std::time::Duration::from_secs(2)))
            .unwrap();
        let n = rx.recv(&mut buf).unwrap();
        assert_eq!(
            parse(&buf[..n]),
            Some(Incoming::Heartbeat { max_schema: 3 })
        );
    }

    /// A datagram that starts as one of the protocol does, of any kind, and goes on as it may.
    fn datagram_like() -> impl Strategy<Value = Vec<u8>> {
        let rest = prop::collection::vec(any::<u8>(), 0..64);
        (0u32..18, any::<bool>(), rest).prop_map(|(kind, named, rest)| {
            let mut d = MAGIC.to_be_bytes().to_vec();
            d.extend(2u32.to_be_bytes());
            d.extend(kind.to_be_bytes());
            if named {
                d.extend(6u32.to_be_bytes());
                d.extend(b"WSJT-X");
            }
            d.extend(rest);
            d
        })
    }

    proptest! {
        /// Whoever reaches the port sends what they like: a datagram is read or passed over.
        #[test]
        fn any_datagram_is_read_or_passed_over(
            datagram in prop_oneof![prop::collection::vec(any::<u8>(), 0..96), datagram_like()],
        ) {
            let _ = parse(&datagram);
        }
    }
}
