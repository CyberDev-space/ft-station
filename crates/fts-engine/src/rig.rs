// SPDX-License-Identifier: GPL-3.0-only
//! The transceiver: frequency, mode and PTT, through Hamlib's `rigctld` over TCP, never through
//! a linked Hamlib (rule 9).
//!
//! `rigctld` takes one command a line and answers each: a value a line for a query, `RPRT 0` for
//! a command done, `RPRT -n` for an error.

use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::api::RigStatus;
use crate::settings::{Rig, RigKind, RigMode};

/// What the engine needs of a transceiver.
pub trait RigController: Send {
    /// The dial frequency, Hz.
    fn frequency(&mut self) -> io::Result<u64>;
    fn set_frequency(&mut self, hz: u64) -> io::Result<()>;
    /// A Hamlib mode: `USB`, `PKTUSB`.
    fn set_mode(&mut self, mode: &str) -> io::Result<()>;
    fn ptt(&mut self, on: bool) -> io::Result<()>;
}

/// A `rigctld` on the network.
pub struct Rigctld {
    reader: BufReader<TcpStream>,
}

impl Rigctld {
    pub fn connect(host: &str, port: u16, timeout: Duration) -> io::Result<Rigctld> {
        let addr = (host, port).to_socket_addrs()?.next().ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, format!("{host}: no address"))
        })?;
        let stream = TcpStream::connect_timeout(&addr, timeout)?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;
        stream.set_nodelay(true)?;
        Ok(Rigctld {
            reader: BufReader::new(stream),
        })
    }

    /// Send a command and read the first line of the answer.
    fn command(&mut self, command: &str) -> io::Result<String> {
        let stream = self.reader.get_mut();
        stream.write_all(command.as_bytes())?;
        stream.write_all(b"\n")?;
        let mut line = String::new();
        if self.reader.read_line(&mut line)? == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "rigctld closed the connection",
            ));
        }
        let line = line.trim().to_string();
        if let Some(code) = line.strip_prefix("RPRT ")
            && code.trim() != "0"
        {
            return Err(io::Error::other(format!("rigctld: {command}: RPRT {code}")));
        }
        Ok(line)
    }
}

impl RigController for Rigctld {
    fn frequency(&mut self) -> io::Result<u64> {
        let line = self.command("f")?;
        line.parse::<f64>()
            .map(|f| f.round() as u64)
            .map_err(|_| io::Error::other(format!("rigctld: frequency {line:?}")))
    }

    fn set_frequency(&mut self, hz: u64) -> io::Result<()> {
        self.command(&format!("F {hz}")).map(|_| ())
    }

    fn set_mode(&mut self, mode: &str) -> io::Result<()> {
        // A passband of 0 is the transceiver's usual one for the mode.
        self.command(&format!("M {mode} 0")).map(|_| ())
    }

    fn ptt(&mut self, on: bool) -> io::Result<()> {
        self.command(if on { "T 1" } else { "T 0" }).map(|_| ())
    }
}

pub fn hamlib_mode(mode: RigMode) -> Option<&'static str> {
    match mode {
        RigMode::None => None,
        RigMode::Usb => Some("USB"),
        RigMode::Data => Some("PKTUSB"),
    }
}

enum Request {
    Frequency(u64),
    Ptt(bool),
}

/// The transceiver's own thread: it connects, keeps the frequency read, and carries out what the
/// engine asks, PTT before anything else waiting.
pub struct RigThread {
    requests: Option<mpsc::Sender<Request>>,
    thread: Option<JoinHandle<()>>,
}

impl RigThread {
    /// `None` when the settings say there is no CAT.
    pub fn start(settings: &Rig, on_status: impl Fn(RigStatus) + Send + 'static) -> Option<Self> {
        if settings.kind == RigKind::None {
            return None;
        }
        let settings = settings.clone();
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("rig".into())
            .spawn(move || run(settings, rx, on_status))
            .expect("a thread for the transceiver");
        Some(RigThread {
            requests: Some(tx),
            thread: Some(thread),
        })
    }

    pub fn set_frequency(&self, hz: u64) {
        self.send(Request::Frequency(hz));
    }

    pub fn ptt(&self, on: bool) {
        self.send(Request::Ptt(on));
    }

    fn send(&self, r: Request) {
        if let Some(tx) = &self.requests {
            let _ = tx.send(r);
        }
    }
}

impl Drop for RigThread {
    fn drop(&mut self) {
        // PTT off on the way out, whatever the state.
        self.send(Request::Ptt(false));
        self.requests = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(settings: Rig, requests: mpsc::Receiver<Request>, on_status: impl Fn(RigStatus)) {
    let timeout = Duration::from_secs(2);
    let poll = Duration::from_millis(settings.poll_ms.max(100));
    let mut rig: Option<Rigctld> = None;
    let mut status = RigStatus::default();
    let mut next_poll = Instant::now();
    let mut next_connect = Instant::now();
    let report = |s: &RigStatus, last: &mut Option<RigStatus>| {
        if last.as_ref() != Some(s) {
            on_status(s.clone());
            *last = Some(s.clone());
        }
    };
    let mut last = None;
    loop {
        if rig.is_none() && Instant::now() >= next_connect {
            match Rigctld::connect(&settings.host, settings.port, timeout) {
                Ok(mut r) => {
                    if let Some(mode) = hamlib_mode(settings.mode) {
                        let _ = r.set_mode(mode);
                    }
                    status.connected = true;
                    status.error = None;
                    rig = Some(r);
                }
                Err(e) => {
                    status.connected = false;
                    status.error =
                        Some(format!("rigctld {}:{}: {e}", settings.host, settings.port));
                    next_connect = Instant::now() + Duration::from_secs(5);
                }
            }
            report(&status, &mut last);
        }
        let wait = next_poll.saturating_duration_since(Instant::now());
        let request = match requests.recv_timeout(wait) {
            Ok(r) => Some(r),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        let result = match (&mut rig, request) {
            (Some(r), Some(Request::Ptt(on))) => r.ptt(on).map(|_| status.ptt = on),
            (Some(r), Some(Request::Frequency(hz))) => {
                r.set_frequency(hz).map(|_| status.dial_hz = hz)
            }
            (Some(r), None) => {
                next_poll = Instant::now() + poll;
                r.frequency().map(|hz| status.dial_hz = hz)
            }
            (None, Some(Request::Ptt(true))) => {
                status.error = Some("PTT: no connection to rigctld".into());
                Ok(())
            }
            (None, _) => {
                next_poll = Instant::now() + poll;
                Ok(())
            }
        };
        if let Err(e) = result {
            rig = None;
            status.connected = false;
            status.ptt = false;
            status.error = Some(e.to_string());
            next_connect = Instant::now() + Duration::from_secs(1);
        }
        report(&status, &mut last);
    }
    if let Some(r) = &mut rig {
        let _ = r.ptt(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// A rigctld that answers like the real one and writes down what it was told.
    fn fake_rigctld() -> (u16, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let log = Arc::new(Mutex::new(Vec::new()));
        let l = log.clone();
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut out = stream;
            let mut freq = 14_074_000u64;
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                let cmd = line.trim().to_string();
                l.lock().unwrap().push(cmd.clone());
                let answer = match cmd.split_whitespace().collect::<Vec<_>>().as_slice() {
                    ["f"] => format!("{freq}\n"),
                    ["F", hz] => {
                        freq = hz.parse().unwrap();
                        "RPRT 0\n".into()
                    }
                    ["M", "PKTUSB", _] | ["T", "0" | "1"] => "RPRT 0\n".into(),
                    _ => "RPRT -1\n".into(),
                };
                out.write_all(answer.as_bytes()).unwrap();
                line.clear();
            }
        });
        (port, log)
    }

    #[test]
    fn rigctld_is_spoken_to_as_hamlib_does() {
        let (port, log) = fake_rigctld();
        let mut r = Rigctld::connect("127.0.0.1", port, Duration::from_secs(2)).unwrap();
        assert_eq!(r.frequency().unwrap(), 14_074_000);
        r.set_frequency(7_074_000).unwrap();
        assert_eq!(r.frequency().unwrap(), 7_074_000);
        r.set_mode("PKTUSB").unwrap();
        r.ptt(true).unwrap();
        r.ptt(false).unwrap();
        assert!(r.set_mode("NOPE").is_err());
        assert_eq!(
            log.lock().unwrap().as_slice(),
            [
                "f",
                "F 7074000",
                "f",
                "M PKTUSB 0",
                "T 1",
                "T 0",
                "M NOPE 0"
            ]
        );
    }

    #[test]
    fn the_thread_keeps_the_frequency_and_keys_ptt() {
        let (port, log) = fake_rigctld();
        let settings = Rig {
            kind: RigKind::Rigctld,
            host: "127.0.0.1".into(),
            port,
            poll_ms: 100,
            mode: RigMode::Data,
        };
        let (tx, rx) = mpsc::channel();
        let rig = RigThread::start(&settings, move |s| {
            let _ = tx.send(s);
        })
        .unwrap();
        let wait_for = |f: &dyn Fn(&RigStatus) -> bool| loop {
            let s = rx.recv_timeout(Duration::from_secs(3)).expect("a status");
            if f(&s) {
                break s;
            }
        };
        wait_for(&|s| s.connected && s.dial_hz == 14_074_000);
        rig.ptt(true);
        wait_for(&|s| s.ptt);
        drop(rig);
        let log = log.lock().unwrap();
        assert_eq!(log[0], "M PKTUSB 0");
        assert!(log.contains(&"T 1".to_string()));
        assert_eq!(log.last().unwrap(), "T 0");
    }
}
