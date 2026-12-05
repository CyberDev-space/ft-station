// SPDX-License-Identifier: GPL-3.0-only
//! The transceiver: frequency, mode and PTT, through Hamlib, which the program does not
//! rewrite (rule 9): its `rigctld` over TCP, spoken to by the program itself, or
//! the library, loaded while the program runs ([`crate::hamlib`]). On Windows, through OmniRig
//! too, as WSJT-X's "OmniRig Rig 1" and "OmniRig Rig 2" (`crate::omnirig`).
//!
//! `rigctld` takes one command a line and answers each: a value a line for a query, `RPRT 0` for
//! a command done, `RPRT -n` for an error.
//!
//! PTT is WSJT-X's "PTT Method": VOX keys nothing; CAT is the transceiver's command; DTR and RTS
//! are lines of a serial port, which Hamlib keys. With no CAT ("None") Hamlib's "Dummy" keys
//! them, and the dial stays what the operator says, as in WSJT-X.
//!
//! Split is WSJT-X's (`TransceiverBase::set`, `HamlibTransceiver::do_tx_frequency`,
//! `EmulateSplitTransceiver`): "Rig" has the second VFO on the Tx dial, set again before each
//! PTT; "Fake It" moves the one VFO to the Tx dial before PTT and back after it. A transceiver
//! that refuses a command keeps its connection, and PTT does not go on if split could not be set.

use std::fmt;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::api::RigStatus;
use crate::hamlib::{Hamlib, HamlibRig};
use crate::settings::{AudioSource, PttMethod, Rig, RigKind, RigMode, Split};

/// What the engine needs of a transceiver.
pub trait RigController: Send {
    /// The dial frequency, Hz.
    fn frequency(&mut self) -> io::Result<u64>;
    fn set_frequency(&mut self, hz: u64) -> io::Result<()>;
    /// A Hamlib mode: `USB`, `PKTUSB`.
    fn set_mode(&mut self, mode: &str) -> io::Result<()>;
    fn ptt(&mut self, on: bool) -> io::Result<()>;
    /// Split with the second VFO transmitting at `tx`, in `mode` if one is given, or split off:
    /// Hamlib's `set_split_freq`, `set_split_mode` and `set_split_vfo`.
    fn set_split(&mut self, tx: Option<u64>, mode: Option<&str>) -> io::Result<()>;
}

/// `RPRT -n`, or a soft error of the Hamlib library: the transceiver did not do what it was
/// told, over a connection that is fine.
#[derive(Debug)]
pub(crate) struct Refused(pub(crate) String);

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

pub(crate) fn refused(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|e| e.is::<Refused>())
}

/// A `rigctld` on the network.
pub struct Rigctld {
    reader: BufReader<TcpStream>,
    /// The command for PTT on: `T 1`, `T 3` for the data input; none when the transceiver's VOX
    /// keys it.
    ptt_on: Option<&'static str>,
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
            ptt_on: Some("T 1"),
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
            return Err(io::Error::other(Refused(format!(
                "rigctld: {command}: RPRT {code}"
            ))));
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
        match self.ptt_on {
            None => Ok(()),
            Some(command) => self.command(if on { command } else { "T 0" }).map(|_| ()),
        }
    }

    fn set_split(&mut self, tx: Option<u64>, mode: Option<&str>) -> io::Result<()> {
        match tx {
            // The second VFO first and split last: some transceivers leave split when a VFO
            // changes.
            Some(hz) => {
                self.command(&format!("I {hz}"))?;
                if let Some(mode) = mode {
                    self.command(&format!("X {mode} 0"))?;
                }
                self.command("S 1 VFOB").map(|_| ())
            }
            None => self.command("S 0 VFOA").map(|_| ()),
        }
    }
}

/// The transceiver of the settings, connected: `rigctld` spoken to by the program, or the
/// library's, which keys DTR and RTS too (WSJT-X's "Hamlib NET rigctl" is a model of the
/// library); or OmniRig's rig.
fn connect(
    settings: &Rig,
    hamlib: &Result<Arc<Hamlib>, String>,
    timeout: Duration,
) -> Result<Box<dyn RigController>, String> {
    if let Some(n) = settings.kind.omnirig() {
        let rig = crate::omnirig::connect(n, settings, hamlib)?;
        return Ok(Box::new(rig));
    }
    let serial_ptt = matches!(settings.ptt, PttMethod::Dtr | PttMethod::Rts);
    if settings.kind == RigKind::Rigctld && !serial_ptt {
        let mut r = Rigctld::connect(&settings.host, settings.port, timeout)
            .map_err(|e| format!("rigctld {}:{}: {e}", settings.host, settings.port))?;
        r.ptt_on = match (settings.ptt, settings.audio_source) {
            (PttMethod::Cat, AudioSource::Rear) => Some("T 3"),
            (PttMethod::Cat, AudioSource::Front) => Some("T 1"),
            _ => None,
        };
        return Ok(Box::new(r));
    }
    let hamlib = hamlib.clone()?;
    HamlibRig::open(hamlib, settings)
        .map(|r| Box::new(r) as Box<dyn RigController>)
        .map_err(|e| e.to_string())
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
    /// The dial for when PTT is off: while it is on, the transceiver hears of no frequency.
    FrequencyAfterPtt(u64),
    Ptt(bool),
    /// The Tx dial with split, or none for no split.
    Split(Option<u64>),
}

/// The transceiver's own thread: it connects, keeps the frequency read, and carries out what the
/// engine asks, PTT before anything else waiting.
pub struct RigThread {
    requests: Option<mpsc::Sender<Request>>,
    thread: Option<JoinHandle<()>>,
}

impl RigThread {
    /// `None` when the settings say there is no CAT and the transceiver's VOX keys it. `hamlib`
    /// is the library, or why there is none, for the settings that need it.
    pub fn start(
        settings: &Rig,
        hamlib: Result<Arc<Hamlib>, String>,
        on_status: impl Fn(RigStatus) + Send + 'static,
    ) -> Option<Self> {
        if settings.kind == RigKind::None && !settings.keys_ptt() {
            return None;
        }
        let settings = settings.clone();
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("rig".into())
            .spawn(move || run(settings, hamlib, rx, on_status))
            .expect("a thread for the transceiver");
        Some(RigThread {
            requests: Some(tx),
            thread: Some(thread),
        })
    }

    pub fn set_frequency(&self, hz: u64) {
        self.send(Request::Frequency(hz));
    }

    /// The dial, of which the transceiver is to hear with PTT off: while PTT is on it waits, and
    /// the transceiver goes there when PTT is released. WSJT-X's `setRig` sends no frequency
    /// while transmitting unless its settings allow it, for the transceivers that take no CAT
    /// command then.
    pub fn set_frequency_after_ptt(&self, hz: u64) {
        self.send(Request::FrequencyAfterPtt(hz));
    }

    pub fn ptt(&self, on: bool) {
        self.send(Request::Ptt(on));
    }

    /// The Tx dial with split, or none for no split; nothing without the settings' split.
    pub fn split(&self, tx: Option<u64>) {
        self.send(Request::Split(tx));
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

fn run(
    settings: Rig,
    hamlib: Result<Arc<Hamlib>, String>,
    requests: mpsc::Receiver<Request>,
    on_status: impl Fn(RigStatus),
) {
    let timeout = Duration::from_secs(2);
    let poll = Duration::from_millis(settings.poll_ms.max(100));
    // No CAT: Hamlib's "Dummy" keys PTT, and the dial is the operator's.
    let ptt_only = settings.kind == RigKind::None;
    let mut rig: Option<Box<dyn RigController>> = None;
    let mut status = RigStatus::default();
    let mut split = SplitState {
        mode: settings.split,
        rig_mode: hamlib_mode(settings.mode),
        tx: None,
        faking: false,
        dial_waits: false,
    };
    // Split is set afresh on a new connection, before anything else waiting.
    let mut resplit = false;
    // The connection went with PTT on or the VFO on the Tx dial: put right when it is back.
    let mut unkey = false;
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
            match connect(&settings, &hamlib, timeout) {
                Ok(mut r) => {
                    if std::mem::take(&mut unkey) {
                        let _ = split.key(&mut *r, false, &mut status);
                    }
                    if let Some(mode) = hamlib_mode(settings.mode)
                        && !ptt_only
                    {
                        let _ = r.set_mode(mode);
                    }
                    status.connected = true;
                    status.error = None;
                    resplit = split.tx.is_some();
                    rig = Some(r);
                }
                Err(e) => {
                    status.connected = false;
                    status.error = Some(e);
                    next_connect = Instant::now() + Duration::from_secs(5);
                }
            }
            report(&status, &mut last);
        }
        let request = if std::mem::take(&mut resplit) {
            Some(Request::Split(split.tx))
        } else {
            let wait = next_poll.saturating_duration_since(Instant::now());
            match requests.recv_timeout(wait) {
                Ok(r) => Some(r),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        };
        let asked = request.is_some();
        let result = match (&mut rig, request) {
            (Some(r), Some(Request::Ptt(on))) => split.key(&mut **r, on, &mut status),
            // The "Dummy" has no dial to keep.
            (Some(_), Some(Request::Frequency(_) | Request::FrequencyAfterPtt(_))) if ptt_only => {
                Ok(())
            }
            (Some(_), None) if ptt_only => {
                next_poll = Instant::now() + poll;
                Ok(())
            }
            // The VFO is on the Tx dial for "Fake It": the new dial is for after the transmission.
            (Some(_), Some(Request::Frequency(hz) | Request::FrequencyAfterPtt(hz)))
                if split.faking =>
            {
                status.dial_hz = hz;
                Ok(())
            }
            // PTT is on: so is this one.
            (Some(_), Some(Request::FrequencyAfterPtt(hz))) if status.ptt => {
                status.dial_hz = hz;
                split.dial_waits = true;
                Ok(())
            }
            (Some(r), Some(Request::Frequency(hz) | Request::FrequencyAfterPtt(hz))) => {
                r.set_frequency(hz).map(|_| status.dial_hz = hz)
            }
            (Some(r), Some(Request::Split(tx))) => split.set(&mut **r, tx, &mut status),
            // Transmitting with split, the transceiver may read out the Tx VFO: the dial stays.
            // So does one that waits for PTT to go off.
            (Some(_), None) if status.ptt && (status.split || split.dial_waits) => {
                next_poll = Instant::now() + poll;
                Ok(())
            }
            (Some(r), None) => {
                next_poll = Instant::now() + poll;
                r.frequency().map(|hz| status.dial_hz = hz)
            }
            (None, Some(Request::Split(tx))) => {
                split.tx = tx;
                Ok(())
            }
            (None, Some(Request::Ptt(true))) => {
                let error = status
                    .error
                    .take()
                    .unwrap_or_else(|| "no connection".into());
                status.error = Some(if error.starts_with("PTT: ") {
                    error
                } else {
                    format!("PTT: {error}")
                });
                Ok(())
            }
            (None, _) => {
                next_poll = Instant::now() + poll;
                Ok(())
            }
        };
        match result {
            // Done as asked: what was refused before is past.
            Ok(()) if asked && rig.is_some() => status.error = None,
            Ok(()) => {}
            Err(e) if refused(&e) => status.error = Some(e.to_string()),
            Err(e) => {
                unkey |= status.ptt || split.faking;
                rig = None;
                status.connected = false;
                status.ptt = false;
                status.split = false;
                status.error = Some(e.to_string());
                next_connect = Instant::now() + Duration::from_secs(1);
            }
        }
        report(&status, &mut last);
    }
    // PTT off, the VFO back from the Tx dial, split off: WSJT-X takes the transceiver out of split
    // when monitoring stops (`Configuration::sync_transceiver`).
    if let Some(r) = &mut rig {
        let _ = split.key(&mut **r, false, &mut status);
        let _ = split.set(&mut **r, None, &mut status);
    }
}

/// Split as the thread keeps it.
struct SplitState {
    mode: Split,
    /// The mode of the second VFO for "Rig", as the settings put the transceiver in.
    rig_mode: Option<&'static str>,
    /// The Tx dial the engine asks for.
    tx: Option<u64>,
    /// "Fake It" has the VFO on the Tx dial: it goes back to the dial when PTT goes off.
    faking: bool,
    /// The dial of the status is one the transceiver has not heard of: it goes there when PTT
    /// goes off.
    dial_waits: bool,
}

impl SplitState {
    /// A new Tx dial, or none: "Rig" has the second VFO set there, or split off if it was on.
    /// "Fake It" has nothing to set before PTT; it is split while the engine asks for it, as
    /// WSJT-X shows it. On the air its VFO is the Tx dial, and follows a new one
    /// (`EmulateSplitTransceiver::set`).
    fn set(
        &mut self,
        r: &mut dyn RigController,
        tx: Option<u64>,
        status: &mut RigStatus,
    ) -> io::Result<()> {
        let moved = tx != self.tx;
        self.tx = tx;
        match self.mode {
            Split::Rig if tx.is_some() || status.split => {
                status.split = false;
                r.set_split(tx, self.rig_mode)?;
                status.split = tx.is_some();
            }
            mode => {
                if self.faking
                    && moved
                    && let Some(hz) = tx
                {
                    r.set_frequency(hz)?;
                }
                status.split = mode == Split::FakeIt && tx.is_some();
            }
        }
        Ok(())
    }

    /// PTT with split, as WSJT-X keys it (`TransceiverBase::set`): "Rig" has the second VFO set
    /// again first, as some transceivers lose it; "Fake It" moves the VFO to the Tx dial first, and
    /// back after PTT off and a pause, for transceivers that take no command while they switch.
    /// If split cannot be set, PTT stays off.
    fn key(
        &mut self,
        r: &mut dyn RigController,
        on: bool,
        status: &mut RigStatus,
    ) -> io::Result<()> {
        if on {
            match (self.mode, self.tx) {
                (Split::Rig, Some(_)) => self.set(r, self.tx, status)?,
                (Split::FakeIt, Some(hz)) => {
                    // The dial to come back to, if it was not read yet.
                    if status.dial_hz == 0 {
                        status.dial_hz = r.frequency()?;
                    }
                    r.set_frequency(hz)?;
                    self.faking = true;
                }
                _ => {}
            }
            r.ptt(true)?;
            status.ptt = true;
        } else {
            r.ptt(false)?;
            status.ptt = false;
            if self.faking {
                std::thread::sleep(Duration::from_millis(100));
                r.set_frequency(status.dial_hz)?;
                self.faking = false;
            } else if self.dial_waits {
                r.set_frequency(status.dial_hz)?;
            }
            self.dial_waits = false;
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// A rigctld that answers like the real one and writes down what it was told; one that cannot
    /// split refuses it as Hamlib does (`RIG_ENAVAIL`).
    pub(crate) fn fake_rigctld(can_split: bool) -> (u16, Arc<Mutex<Vec<String>>>) {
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
                    ["I", _] | ["X", "PKTUSB", _] | ["S", "0" | "1", _] if can_split => {
                        "RPRT 0\n".into()
                    }
                    ["I", _] | ["X", ..] | ["S", ..] => "RPRT -11\n".into(),
                    _ => "RPRT -1\n".into(),
                };
                out.write_all(answer.as_bytes()).unwrap();
                line.clear();
            }
        });
        (port, log)
    }

    /// The thread on a fake rigctld, and what it tells.
    fn thread(port: u16, split: Split) -> (RigThread, mpsc::Receiver<RigStatus>) {
        let settings = Rig {
            kind: RigKind::Rigctld,
            host: "127.0.0.1".into(),
            port,
            ptt: PttMethod::Cat,
            poll_ms: 100,
            mode: RigMode::Data,
            split,
            ..Rig::default()
        };
        start(&settings, Err("no Hamlib in this test".into()))
    }

    fn start(
        settings: &Rig,
        hamlib: Result<Arc<Hamlib>, String>,
    ) -> (RigThread, mpsc::Receiver<RigStatus>) {
        let (tx, rx) = mpsc::channel();
        let rig = RigThread::start(settings, hamlib, move |s| {
            let _ = tx.send(s);
        })
        .unwrap();
        (rig, rx)
    }

    fn wait_for(rx: &mpsc::Receiver<RigStatus>, f: impl Fn(&RigStatus) -> bool) -> RigStatus {
        loop {
            let s = rx.recv_timeout(Duration::from_secs(3)).expect("a status");
            if f(&s) {
                break s;
            }
        }
    }

    /// What the thread told the transceiver to do: the log without the frequency read out.
    pub(crate) fn commands(log: &Mutex<Vec<String>>) -> Vec<String> {
        let log = log.lock().unwrap();
        log.iter().filter(|c| *c != "f").cloned().collect()
    }

    #[test]
    fn rigctld_is_spoken_to_as_hamlib_does() {
        let (port, log) = fake_rigctld(true);
        let mut r = Rigctld::connect("127.0.0.1", port, Duration::from_secs(2)).unwrap();
        assert_eq!(r.frequency().unwrap(), 14_074_000);
        r.set_frequency(7_074_000).unwrap();
        assert_eq!(r.frequency().unwrap(), 7_074_000);
        r.set_mode("PKTUSB").unwrap();
        r.ptt(true).unwrap();
        r.ptt(false).unwrap();
        r.set_split(Some(7_074_500), Some("PKTUSB")).unwrap();
        r.set_split(None, Some("PKTUSB")).unwrap();
        let e = r.set_mode("NOPE").unwrap_err();
        assert!(refused(&e), "{e}");
        assert_eq!(
            log.lock().unwrap().as_slice(),
            [
                "f",
                "F 7074000",
                "f",
                "M PKTUSB 0",
                "T 1",
                "T 0",
                "I 7074500",
                "X PKTUSB 0",
                "S 1 VFOB",
                "S 0 VFOA",
                "M NOPE 0"
            ]
        );
    }

    #[test]
    fn the_thread_keeps_the_frequency_and_keys_ptt() {
        let (port, log) = fake_rigctld(true);
        let (rig, rx) = thread(port, Split::None);
        wait_for(&rx, |s| s.connected && s.dial_hz == 14_074_000);
        rig.ptt(true);
        wait_for(&rx, |s| s.ptt);
        drop(rig);
        let log = log.lock().unwrap();
        assert_eq!(log[0], "M PKTUSB 0");
        assert!(log.contains(&"T 1".to_string()));
        assert_eq!(log.last().unwrap(), "T 0");
    }

    /// "Rig": the second VFO on the Tx dial, set again before PTT; split off on the way out.
    #[test]
    fn split_on_the_rig_has_the_second_vfo_on_the_tx_dial() {
        let (port, log) = fake_rigctld(true);
        let (rig, rx) = thread(port, Split::Rig);
        wait_for(&rx, |s| s.connected);
        rig.split(Some(14_074_500));
        wait_for(&rx, |s| s.split);
        rig.ptt(true);
        wait_for(&rx, |s| s.ptt);
        rig.ptt(false);
        wait_for(&rx, |s| !s.ptt);
        drop(rig);
        assert_eq!(
            commands(&log),
            [
                "M PKTUSB 0",
                "I 14074500",
                "X PKTUSB 0",
                "S 1 VFOB",
                "I 14074500",
                "X PKTUSB 0",
                "S 1 VFOB",
                "T 1",
                "T 0",
                "T 0",
                "T 0",
                "S 0 VFOA"
            ]
        );
    }

    /// "Fake It": the VFO goes to the Tx dial for the transmission and comes back after it; the
    /// frequency is not read out meanwhile, so the dial stays.
    #[test]
    fn fake_it_moves_the_vfo_for_the_transmission() {
        let (port, log) = fake_rigctld(true);
        let (rig, rx) = thread(port, Split::FakeIt);
        wait_for(&rx, |s| s.connected && s.dial_hz == 14_074_000);
        rig.split(Some(14_074_500));
        wait_for(&rx, |s| s.split);
        rig.ptt(true);
        wait_for(&rx, |s| s.ptt);
        std::thread::sleep(Duration::from_millis(350));
        rig.ptt(false);
        let s = wait_for(&rx, |s| !s.ptt);
        assert_eq!(s.dial_hz, 14_074_000);
        drop(rig);
        let log = log.lock().unwrap();
        let on = log.iter().position(|c| c == "T 1").unwrap();
        assert_eq!(log[on - 1], "F 14074500");
        assert_eq!(&log[on + 1..on + 3], ["T 0", "F 14074000"]);
        assert!(!log.iter().any(|c| c.starts_with(['I', 'S'])));
    }

    /// WSJT-X's `setRig` with "Allow Tx frequency changes while transmitting" off: a dial that
    /// comes while PTT is on is the status's at once and the transceiver's when PTT goes off. The
    /// frequency is not read out meanwhile, so the dial does not go back.
    #[test]
    fn a_dial_for_after_ptt_waits_for_it_to_go_off() {
        let (port, log) = fake_rigctld(true);
        let (rig, rx) = thread(port, Split::None);
        wait_for(&rx, |s| s.connected && s.dial_hz == 14_074_000);
        // With PTT off there is nothing to wait for.
        rig.set_frequency_after_ptt(14_075_000);
        wait_for(&rx, |s| s.dial_hz == 14_075_000);
        rig.ptt(true);
        wait_for(&rx, |s| s.ptt);
        rig.set_frequency_after_ptt(14_076_000);
        assert!(wait_for(&rx, |s| s.dial_hz == 14_076_000).ptt);
        // Longer than the frequency is read out at.
        std::thread::sleep(Duration::from_millis(350));
        assert!(rx.try_recv().is_err(), "the dial stays");
        rig.ptt(false);
        assert_eq!(wait_for(&rx, |s| !s.ptt).dial_hz, 14_076_000);
        drop(rig);
        assert_eq!(
            commands(&log)[1..],
            ["F 14075000", "T 1", "T 0", "F 14076000", "T 0", "T 0"]
        );
    }

    /// "Fake It" on the air has the VFO on the Tx dial, and a new Tx dial moves it, as WSJT-X's
    /// `EmulateSplitTransceiver::set` does; a new dial is for after the transmission.
    #[test]
    fn fake_it_follows_a_new_tx_dial_on_the_air() {
        let (port, log) = fake_rigctld(true);
        let (rig, rx) = thread(port, Split::FakeIt);
        wait_for(&rx, |s| s.connected && s.dial_hz == 14_074_000);
        rig.split(Some(14_074_500));
        wait_for(&rx, |s| s.split);
        rig.ptt(true);
        wait_for(&rx, |s| s.ptt);
        rig.set_frequency_after_ptt(14_076_000);
        rig.split(Some(14_076_500));
        wait_for(&rx, |s| s.dial_hz == 14_076_000);
        rig.ptt(false);
        assert_eq!(wait_for(&rx, |s| !s.ptt).dial_hz, 14_076_000);
        drop(rig);
        assert_eq!(
            commands(&log)[1..],
            [
                "F 14074500",
                "T 1",
                "F 14076500",
                "T 0",
                "F 14076000",
                "T 0",
                "T 0"
            ]
        );
    }

    /// A transceiver that cannot split refuses it: the connection stays, the refusal is told, and
    /// PTT stays off rather than transmit off the frequency.
    #[test]
    fn a_transceiver_that_cannot_split_keeps_ptt_off() {
        let (port, log) = fake_rigctld(false);
        let (rig, rx) = thread(port, Split::Rig);
        wait_for(&rx, |s| s.connected);
        rig.split(Some(14_074_500));
        let s = wait_for(&rx, |s| s.error.is_some());
        assert!(s.connected && !s.split, "{s:?}");
        assert_eq!(s.error.unwrap(), "rigctld: I 14074500: RPRT -11");
        rig.ptt(true);
        rig.ptt(false);
        let s = wait_for(&rx, |s| s.error.is_none());
        assert!(s.connected && !s.ptt);
        drop(rig);
        assert_eq!(
            commands(&log),
            [
                "M PKTUSB 0",
                "I 14074500",
                "I 14074500",
                "T 0",
                "T 0",
                "T 0"
            ]
        );
    }

    /// OmniRig is Windows' alone: elsewhere its rigs say so, and the thread tries again.
    #[cfg(not(windows))]
    #[test]
    fn omnirig_is_there_on_windows_only() {
        let settings = Rig {
            kind: RigKind::OmniRig2,
            ptt: PttMethod::Cat,
            ..Rig::default()
        };
        let (_rig, rx) = start(&settings, Err(String::new()));
        let s = wait_for(&rx, |s| s.error.is_some());
        assert!(!s.connected);
        assert_eq!(s.error.unwrap(), "OmniRig is there on Windows only");
    }

    /// With no CAT Hamlib's "Dummy" keys PTT and nothing more: the dial stays the operator's,
    /// neither read from the "Dummy" nor sent to it.
    #[test]
    fn with_no_cat_the_dummy_only_keys_ptt() {
        let Some(hamlib) = crate::hamlib::tests::hamlib() else {
            return;
        };
        // "None" keys DTR or RTS through it; its own PTT here, as a serial line needs a port.
        let settings = Rig {
            ptt: PttMethod::Cat,
            poll_ms: 100,
            ..Rig::default()
        };
        let (tx, rx) = mpsc::channel();
        let (requests, r) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            run(settings, Ok(hamlib), r, move |s| {
                let _ = tx.send(s);
            })
        });
        wait_for(&rx, |s| s.connected);
        requests.send(Request::Frequency(14_074_000)).unwrap();
        requests.send(Request::Ptt(true)).unwrap();
        wait_for(&rx, |s| s.ptt);
        requests.send(Request::Ptt(false)).unwrap();
        wait_for(&rx, |s| !s.ptt);
        // Some polls' worth.
        std::thread::sleep(Duration::from_millis(350));
        drop(requests);
        thread.join().unwrap();
        assert!(rx.try_iter().all(|s| s.dial_hz == 0));
    }

    /// A transceiver that writes down what it is told.
    struct Logged {
        dial: u64,
        log: Vec<String>,
    }

    impl RigController for Logged {
        fn frequency(&mut self) -> io::Result<u64> {
            self.log.push("f".into());
            Ok(self.dial)
        }
        fn set_frequency(&mut self, hz: u64) -> io::Result<()> {
            self.log.push(format!("F {hz}"));
            self.dial = hz;
            Ok(())
        }
        fn set_mode(&mut self, mode: &str) -> io::Result<()> {
            self.log.push(format!("M {mode}"));
            Ok(())
        }
        fn ptt(&mut self, on: bool) -> io::Result<()> {
            self.log.push(format!("T {}", u8::from(on)));
            Ok(())
        }
        fn set_split(&mut self, tx: Option<u64>, mode: Option<&str>) -> io::Result<()> {
            self.log.push(format!("split {tx:?} {mode:?}"));
            Ok(())
        }
    }

    /// "Fake It" keyed before the dial was ever read comes back to the dial, not to 0 Hz.
    #[test]
    fn fake_it_comes_back_to_a_dial_not_read_yet() {
        let mut r = Logged {
            dial: 14_074_000,
            log: Vec::new(),
        };
        let mut split = SplitState {
            mode: Split::FakeIt,
            rig_mode: None,
            tx: Some(14_074_500),
            faking: false,
            dial_waits: false,
        };
        let mut status = RigStatus::default();
        split.key(&mut r, true, &mut status).unwrap();
        split.key(&mut r, false, &mut status).unwrap();
        assert_eq!(r.log, ["f", "F 14074500", "T 1", "T 0", "F 14074000"]);
        assert_eq!((r.dial, status.dial_hz), (14_074_000, 14_074_000));
    }

    /// rigctld goes with PTT on and the VFO on the Tx dial: once it is back, PTT goes off and the
    /// VFO back to the dial, before anything else.
    #[test]
    fn a_connection_lost_while_transmitting_is_put_right() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let log = Arc::new(Mutex::new(Vec::new()));
        let l = log.clone();
        std::thread::spawn(move || {
            let mut freq = 14_074_000u64;
            for _ in 0..2 {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut out = stream;
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 0 {
                    let cmd = line.trim().to_string();
                    l.lock().unwrap().push(cmd.clone());
                    if cmd == "T 1" {
                        break;
                    }
                    let answer = match cmd.split_whitespace().collect::<Vec<_>>().as_slice() {
                        ["f"] => format!("{freq}\n"),
                        ["F", hz] => {
                            freq = hz.parse().unwrap();
                            "RPRT 0\n".into()
                        }
                        _ => "RPRT 0\n".into(),
                    };
                    out.write_all(answer.as_bytes()).unwrap();
                    line.clear();
                }
            }
        });
        let (rig, rx) = thread(port, Split::FakeIt);
        wait_for(&rx, |s| s.connected && s.dial_hz == 14_074_000);
        rig.split(Some(14_074_500));
        rig.ptt(true);
        wait_for(&rx, |s| !s.connected);
        wait_for(&rx, |s| s.connected);
        drop(rig);
        let log = commands(&log);
        let back = log.iter().position(|c| c == "T 1").unwrap() + 1;
        assert_eq!(log[back - 2..back], ["F 14074500", "T 1"]);
        assert_eq!(log[back..back + 3], ["T 0", "F 14074000", "M PKTUSB 0"]);
    }
}
