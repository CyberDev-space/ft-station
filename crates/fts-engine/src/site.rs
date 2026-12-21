// SPDX-License-Identifier: GPL-3.0-only
//! The WebSocket endpoint uahamaward.com's log pages connect to, and the JSON of a QSO for it.
//!
//! Ported from the owner's fork of WSJT-X 3.0.2: `UaHam/SiteServer.cpp` (127.0.0.1 only; the
//! port asked for or the first free one of the 20 from it; a greeting to each page as it
//! connects, before it hears anything else; a QSO to every page connected) and
//! `UaHam/QsoPayload.cpp` (the JSON of an ADIF record). The site reads them in
//! `frontend/src/hooks/useLocalBridge.ts` of UaHamAward. Objects go out with their keys in
//! alphabetical order, as `QJsonObject` writes them.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::{Map, Value, json};
use tungstenite::Message;

/// Ports tried, the one asked for included: `SiteServer::PORT_SCAN_SPAN`.
pub const PORT_SCAN_SPAN: u16 = 20;
/// What the greeting calls this program. Not a bare number, on purpose: the site compares a bare
/// number with the latest bridge's and would ask the operator to update a program that is not
/// the bridge.
pub const VERSION: &str = concat!("ft-station ", env!("CARGO_PKG_VERSION"));

type Clients = Arc<Mutex<Vec<(u64, mpsc::Sender<String>)>>>;

/// The pages connected, under their lock.
#[expect(
    clippy::expect_used,
    reason = "the lock is poisoned only by a thread that panicked holding it, and the pages are not served past that"
)]
fn pages(clients: &Clients) -> MutexGuard<'_, Vec<(u64, mpsc::Sender<String>)>> {
    clients.lock().expect("no thread panics holding the pages")
}

/// The endpoint, listening until dropped.
pub struct SiteServer {
    addr: SocketAddr,
    clients: Clients,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl SiteServer {
    /// Listen on 127.0.0.1 at `preferred` or the first free port of the [`PORT_SCAN_SPAN`] from
    /// it; port 0 takes whatever the system has spare. `on_clients` hears the number of pages
    /// connected whenever it changes.
    pub fn start(
        preferred: u16,
        on_clients: impl Fn(usize) + Send + Sync + 'static,
    ) -> io::Result<SiteServer> {
        let last = if preferred == 0 {
            0
        } else {
            preferred.saturating_add(PORT_SCAN_SPAN - 1)
        };
        let mut error = None;
        let mut listener = None;
        for port in preferred..=last {
            match TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
                Ok(l) => {
                    listener = Some(l);
                    break;
                }
                Err(e) => error = Some(e),
            }
        }
        let Some(listener) = listener else {
            return Err(error.unwrap_or_else(|| io::Error::other("no port")));
        };
        let addr = listener.local_addr()?;
        let clients: Clients = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let on_clients: Arc<dyn Fn(usize) + Send + Sync> = Arc::new(on_clients);
        let (c, s) = (clients.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name("site".into())
            .spawn(move || accept(listener, addr.port(), c, s, on_clients))?;
        Ok(SiteServer {
            addr,
            clients,
            stop,
            thread: Some(thread),
        })
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    pub fn clients(&self) -> usize {
        pages(&self.clients).len()
    }

    /// Send a QSO to every page connected: how many it went to.
    pub fn publish_qso(&self, payload: &Map<String, Value>, now_iso: &str) -> usize {
        if payload.is_empty() {
            return 0;
        }
        let message = json!({"type": "qso_logged", "payload": payload, "timestamp": now_iso});
        let text = message.to_string();
        let clients = pages(&self.clients);
        for (_, c) in clients.iter() {
            let _ = c.send(text.clone());
        }
        clients.len()
    }
}

impl Drop for SiteServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wake the accept.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(200));
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "a thread's body: what it is given is its own, and goes when it ends"
)]
fn accept(
    listener: TcpListener,
    port: u16,
    clients: Clients,
    stop: Arc<AtomicBool>,
    on_clients: Arc<dyn Fn(usize) + Send + Sync>,
) {
    let ids = AtomicU64::new(0);
    let mut threads = Vec::new();
    for stream in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = stream else { continue };
        let id = ids.fetch_add(1, Ordering::Relaxed);
        let (clients, stop, on_clients) = (clients.clone(), stop.clone(), on_clients.clone());
        threads.retain(|t: &JoinHandle<()>| !t.is_finished());
        if let Ok(t) = std::thread::Builder::new()
            .name("site-client".into())
            .spawn(move || serve(stream, id, port, clients, stop, on_clients))
        {
            threads.push(t);
        }
    }
    for t in threads {
        let _ = t.join();
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "a thread's body: what it is given is its own, and goes when it ends"
)]
fn serve(
    stream: TcpStream,
    id: u64,
    port: u16,
    clients: Clients,
    stop: Arc<AtomicBool>,
    on_clients: Arc<dyn Fn(usize) + Send + Sync>,
) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let Ok(mut ws) = tungstenite::accept(stream) else {
        return;
    };
    let _ = ws
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(50)));
    // The greeting goes first, before the page can be sent a QSO.
    if ws.send(Message::text(greeting(port, &now_iso()))).is_err() {
        return;
    }
    let (tx, rx) = mpsc::channel();
    let count = {
        let mut c = pages(&clients);
        c.push((id, tx));
        c.len()
    };
    on_clients(count);
    loop {
        if stop.load(Ordering::SeqCst) {
            let _ = ws.close(None);
            let _ = ws.flush();
            break;
        }
        let mut gone = false;
        while let Ok(text) = rx.try_recv() {
            if ws.send(Message::text(text)).is_err() {
                gone = true;
                break;
            }
        }
        if gone {
            break;
        }
        match ws.read() {
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(_) => break,
        }
    }
    let count = {
        let mut c = pages(&clients);
        c.retain(|(i, _)| *i != id);
        c.len()
    };
    on_clients(count);
}

/// The greeting: what the page shows as the bridge's version and ports.
pub fn greeting(ws_port: u16, now_iso: &str) -> String {
    json!({
        "type": "hello",
        "info": {
            "version": VERSION,
            // The bridge's own UDP port; this program has none for the site.
            "udpPort": 0,
            "wsPort": ws_port,
            "source": "ft-station",
        },
        "timestamp": now_iso,
    })
    .to_string()
}

/// Now, as `QDateTime::toString(Qt::ISODate)` writes UTC: `2026-12-04T10:15:30Z`.
pub fn now_iso() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0);
    iso(ms.div_euclid(1000))
}

pub fn iso(unix_seconds: i64) -> String {
    let t = fts_core::adif::UtcTime::from_unix(unix_seconds);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        t.year, t.month, t.day, t.hour, t.minute, t.second
    )
}

/// The JSON of one ADIF record (without its `<eor>`) for the site: `qso_payload_from_adif`. An
/// empty object when the record has no callsign. `now_iso` is the time of a record that does not
/// say when the QSO was.
pub fn qso_payload(record: &str, now_iso: &str) -> Map<String, Value> {
    let mut call = String::new();
    let mut band = String::new();
    let mut frequency = String::new();
    let mut mode = String::new();
    let mut submode = String::new();
    let mut rst_sent = String::new();
    let mut rst_rcvd = String::new();
    let mut grid = String::new();
    let mut station_callsign = String::new();
    let mut qso_date = String::new();
    let mut time_on = String::new();
    for (tag, value) in fields(record) {
        match tag.to_uppercase().as_str() {
            "CALL" => call = value,
            "BAND" => band = value.to_lowercase(),
            "FREQ" => frequency = mhz_to_khz(&value),
            "MODE" => mode = value.to_uppercase(),
            "SUBMODE" => submode = value.to_uppercase(),
            "RST_SENT" => rst_sent = value,
            "RST_RCVD" => rst_rcvd = value,
            "GRIDSQUARE" => grid = value,
            "STATION_CALLSIGN" => station_callsign = value,
            "QSO_DATE" => qso_date = value,
            "TIME_ON" => time_on = value,
            _ => {}
        }
    }
    let mut payload = Map::new();
    if call.is_empty() {
        return payload;
    }
    if !submode.is_empty() && mode == "MFSK" {
        mode = submode;
    }
    let worked_at = worked_at(&qso_date, &time_on).unwrap_or_else(|| now_iso.to_string());
    payload.insert("workedCallsign".into(), call.into());
    payload.insert("band".into(), band.into());
    if !frequency.is_empty() {
        payload.insert("frequency".into(), frequency.into());
    }
    payload.insert("mode".into(), mode.into());
    payload.insert("rstSent".into(), rst_sent.into());
    payload.insert("rstRecv".into(), rst_rcvd.into());
    payload.insert("workedGrid".into(), grid.into());
    payload.insert("workedAt".into(), worked_at.into());
    payload.insert("activatorCallsign".into(), station_callsign.into());
    payload.insert("rawAdif".into(), record.into());
    payload
}

/// The fields of a record as `<([^:>]+):(\d+)(?::[^>]+)?>([^<]*)` finds them, each value cut to
/// its declared length and trimmed.
fn fields(record: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let b = record.as_bytes();
    let mut i = 0;
    while let Some(off) = record[i..].find('<') {
        let start = i + off;
        i = start + 1;
        // The tag: one or more of anything but ':' and '>'.
        let mut j = start + 1;
        while j < b.len() && b[j] != b':' && b[j] != b'>' {
            j += 1;
        }
        if j == start + 1 || j >= b.len() || b[j] != b':' {
            continue;
        }
        let tag = &record[start + 1..j];
        // The length: one or more digits.
        let mut k = j + 1;
        while k < b.len() && b[k].is_ascii_digit() {
            k += 1;
        }
        if k == j + 1 || k >= b.len() {
            continue;
        }
        let declared: usize = record[j + 1..k].parse().unwrap_or(0);
        // An optional type: ':' and one or more of anything but '>'.
        if b[k] == b':' {
            let mut m = k + 1;
            while m < b.len() && b[m] != b'>' {
                m += 1;
            }
            if m == k + 1 || m >= b.len() {
                continue;
            }
            k = m;
        }
        if b[k] != b'>' {
            continue;
        }
        let value_start = k + 1;
        let value_end = record[value_start..]
            .find('<')
            .map_or(record.len(), |e| value_start + e);
        let value: String = record[value_start..value_end]
            .chars()
            .take(declared)
            .collect();
        out.push((tag.to_string(), value.trim().to_string()));
        i = value_end;
    }
    out
}

/// Megahertz to kilohertz by moving the decimal point: `14.074000` is `14074`, `14.0755` is
/// `14075.5`. Empty for what is not a positive number.
fn mhz_to_khz(value: &str) -> String {
    let Ok(mhz) = value.trim().parse::<f64>() else {
        return String::new();
    };
    if !(mhz > 0.0 && mhz.is_finite()) {
        return String::new();
    }
    let khz = format!("{:.3}", mhz * 1000.0);
    let khz = khz.trim_end_matches('0');
    khz.strip_suffix('.').unwrap_or(khz).to_string()
}

/// `QSO_DATE` and `TIME_ON` as an ISO time, if they make one.
fn worked_at(date: &str, time: &str) -> Option<String> {
    if date.len() != 8 || time.len() < 4 {
        return None;
    }
    let time: String = if time.len() == 4 {
        format!("{time}00")
    } else {
        time.chars().take(6).collect()
    };
    let s = format!("{date}{time}");
    if s.len() != 14 || !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let n = |a: usize, b: usize| s[a..b].parse::<u32>().ok();
    let (year, month, day) = (n(0, 4)?, n(4, 6)?, n(6, 8)?);
    let (hour, minute, second) = (n(8, 10)?, n(10, 12)?, n(12, 14)?);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1..=12).contains(&month)
        || day == 0
        || day > days[month as usize - 1]
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const NOW: &str = "2026-12-04T10:20:00Z";

    #[test]
    fn a_record_of_wsjtx_goes_as_qso_payload_cpp_makes_it() {
        // A record as WSJT-X writes it, with the type of a field and a padded value.
        let record = "<call:5>K1ABC <gridsquare:4>FN42 <mode:4>MFSK <submode:3>FT4 \
                      <rst_sent:3>-10 <rst_rcvd:3>+05 <qso_date:8:D>20261204 <time_on:4>1015 \
                      <qso_date_off:8>20261204 <time_off:6>101645 <band:3>20M \
                      <freq:9>14.081750 <station_callsign:6>UR3PKI <my_gridsquare:4>KN29 ";
        let payload = Value::Object(qso_payload(record, NOW));
        assert_eq!(
            payload.to_string(),
            json!({
                "activatorCallsign": "UR3PKI",
                "band": "20m",
                "frequency": "14081.75",
                "mode": "FT4",
                "rawAdif": record,
                "rstRecv": "+05",
                "rstSent": "-10",
                "workedAt": "2026-12-04T10:15:00Z",
                "workedCallsign": "K1ABC",
                "workedGrid": "FN42",
            })
            .to_string()
        );
        // Keys in alphabetical order, as QJsonDocument writes them.
        assert!(
            payload
                .to_string()
                .starts_with(r#"{"activatorCallsign":"UR3PKI","band":"20m""#)
        );
    }

    #[test]
    fn the_edges_of_qso_payload_cpp() {
        // A value longer than declared is cut; MODE stays when it is not MFSK; six digits of
        // time; a frequency of whole kilohertz.
        let p = qso_payload(
            "<CALL:3>UR3PKI<MODE:3>ft8<SUBMODE:3>FT4<TIME_ON:6>101530<QSO_DATE:8>20261204<FREQ:6>14.074",
            NOW,
        );
        assert_eq!(p["workedCallsign"], "UR3");
        assert_eq!(p["mode"], "FT8");
        assert_eq!(p["workedAt"], "2026-12-04T10:15:30Z");
        assert_eq!(p["frequency"], "14074");
        // No date: now. A frequency that is no number: no field.
        let p = qso_payload("<call:5>K1ABC<freq:3>abc", NOW);
        assert_eq!(p["workedAt"], NOW);
        assert!(!p.contains_key("frequency"));
        assert_eq!(p["band"], "");
        // A date that is no date: now.
        let p = qso_payload("<call:5>K1ABC<qso_date:8>20261332<time_on:4>1015", NOW);
        assert_eq!(p["workedAt"], NOW);
        // No callsign: nothing.
        assert!(qso_payload("<band:3>20m <mode:3>FT8", NOW).is_empty());
        assert_eq!(mhz_to_khz("7.0745"), "7074.5");
        assert_eq!(mhz_to_khz("0"), "");
    }

    #[test]
    fn a_page_is_greeted_and_then_hears_the_qsos() {
        let changes = Arc::new(Mutex::new(Vec::new()));
        let c = changes.clone();
        let server = SiteServer::start(0, move |n| c.lock().unwrap().push(n)).unwrap();
        // Rule 7: this machine alone, as `SiteServer.cpp` listens (`QHostAddress::LocalHost`).
        assert!(server.addr.ip().is_loopback());
        let port = server.port();
        let (mut ws, _) =
            tungstenite::connect(format!("ws://127.0.0.1:{port}/ws")).expect("connect");
        let hello: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(hello["type"], "hello");
        assert_eq!(hello["info"]["wsPort"], port);
        assert_eq!(hello["info"]["udpPort"], 0);
        assert_eq!(hello["info"]["version"], VERSION);
        for _ in 0..100 {
            if server.clients() == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(server.clients(), 1);
        let sent = server.publish_qso(&qso_payload("<call:5>K1ABC", NOW), NOW);
        assert_eq!(sent, 1);
        let qso: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(qso["type"], "qso_logged");
        assert_eq!(qso["payload"]["workedCallsign"], "K1ABC");
        assert_eq!(qso["timestamp"], NOW);
        ws.close(None).unwrap();
        for _ in 0..200 {
            if server.clients() == 0 {
                break;
            }
            let _ = ws.read();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(server.clients(), 0);
        drop(server);
        assert_eq!(changes.lock().unwrap().as_slice(), &[1, 0]);
    }

    /// Rule 7: the port asked for from the start is the one the site tries first, 8080
    /// (`UaHamSitePort` of the fork's `Configuration.cpp`).
    #[test]
    fn the_port_is_the_one_the_site_tries_first() {
        assert_eq!(crate::settings::Site::default().port, 8080);
    }

    #[test]
    fn a_busy_port_is_passed_over() {
        let busy = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = busy.local_addr().unwrap().port();
        let server = SiteServer::start(port, |_| {}).unwrap();
        assert!(server.port() > port && server.port() < port + PORT_SCAN_SPAN);
    }

    /// Something like a record of the log: fields of any length, and what else it may hold.
    fn record_like() -> impl Strategy<Value = String> {
        let piece = prop_oneof![
            "<(call|band|freq|mode|submode|qso_date|time_on|gridsquare|[A-Za-z_]{1,8}):[0-9]{0,20}(:[A-Za-z])?>[^<]{0,10}",
            "\\PC{0,10}",
            "[<>:0-9. ]{0,8}",
        ];
        prop::collection::vec(piece, 0..10).prop_map(|pieces| pieces.concat())
    }

    proptest! {
        /// A record holds what came off the air and what the operator typed: whatever it is, it
        /// makes a payload that carries it, or none.
        #[test]
        fn any_record_makes_a_payload_or_none(record in record_like()) {
            let payload = qso_payload(&record, NOW);
            prop_assert!(payload.is_empty() || payload["rawAdif"] == record.as_str());
        }
    }
}
