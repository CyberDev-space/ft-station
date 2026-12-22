// SPDX-License-Identifier: GPL-3.0-only
//! Algorithm from WSJT-X `Transceiver/TransceiverBase.cpp`, `Transceiver/PollingTransceiver.cpp`
//! and `Transceiver/EmulateSplitTransceiver.cpp` (GPL-3.0).
//!
//! The transceiver: frequency, mode and PTT, through Hamlib, which the program does not
//! rewrite: its `rigctld` over TCP, spoken to by the program itself, or
//! the library, loaded while the program runs ([`crate::hamlib`]). On Windows, through OmniRig
//! too, as "OmniRig Rig 1" and "OmniRig Rig 2" (`crate::omnirig`).
//!
//! `rigctld` takes one command a line and answers each: a value a line for a query, `RPRT 0` for
//! a command done, `RPRT -n` for an error.
//!
//! PTT is the settings' "PTT Method": VOX keys nothing; CAT is the transceiver's command; DTR and
//! RTS are lines of a serial port, which Hamlib keys. With no CAT ("None") Hamlib's "Dummy" keys
//! them, and the dial stays what the operator says.
//!
//! Split: "Rig" has the second VFO on the Tx dial, set again before each PTT; "Fake It" moves the
//! one VFO to the Tx dial before PTT and back after it. A transceiver that refuses a command
//! keeps its connection, and PTT does not go on if split could not be set.
//!
//! The meters, "Read and display PWR and SWR" with ALC besides: output power, SWR and ALC,
//! Hamlib's levels. Each is tried once a connection is made, while the transceiver receives, as
//! one that cannot read it may take long to say so. One it could not read is not asked for again,
//! and has no panel; the others are read while PTT is on, at the poll interval, one at a time
//! between whatever the engine asks, so that PTT off waits for one read at most. A meter that
//! fails never stops a transmission: only a connection that is gone does.
//!
//! Each status is told with how many of the engine's requests were carried out before it: one
//! told before the latest request was carried out is no longer the transceiver's word on what it
//! was asked. A transceiver may also read out its old dial a while after a command: another dial
//! is believed once it has had 1.5 s, three polls of half a second.

// The narrowing casts, allowed in the DSP, are watched where numbers come from outside.
#![warn(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::cell::Cell;
use std::fmt;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::api::{Meter, MeterKind, RigStatus};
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
    /// A meter, read now: Hamlib's `get_level`. One the transceiver cannot read is refused.
    fn meter(&mut self, kind: MeterKind) -> io::Result<f32> {
        Err(io::Error::other(Refused(format!(
            "no {} meter",
            kind.hamlib()
        ))))
    }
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
        let hz = line
            .parse::<f64>()
            .map_err(|_| io::Error::other(format!("rigctld: frequency {line:?}")))?;
        // A number, over a connection that is fine, though no frequency.
        fts_core::adif::whole_hz(hz)
            .ok_or_else(|| io::Error::other(Refused(format!("rigctld: frequency {line:?}"))))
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

    fn meter(&mut self, kind: MeterKind) -> io::Result<f32> {
        let command = format!("l {}", kind.hamlib());
        let line = self.command(&command)?;
        line.parse()
            .map_err(|_| io::Error::other(Refused(format!("rigctld: {command}: {line:?}"))))
    }
}

/// The transceiver of the settings, connected: `rigctld` spoken to by the program, or the
/// library's, which keys DTR and RTS too ("Hamlib NET rigctl" is a model of the library); or
/// OmniRig's rig.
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

/// How long after a command a transceiver may still read out the dial it had: one it reads out
/// otherwise is believed after this. Three polls, half a second each, whatever the
/// "Poll Interval".
const SETTLE: Duration = Duration::from_millis(1500);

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
    /// The requests sent so far.
    sent: Cell<u64>,
    thread: Option<JoinHandle<()>>,
}

impl RigThread {
    /// `None` when the settings say there is no CAT and the transceiver's VOX keys it. `hamlib`
    /// is the library, or why there is none, for the settings that need it. `on_status` hears
    /// each status with the number of requests carried out before it.
    pub fn start(
        settings: &Rig,
        hamlib: Result<Arc<Hamlib>, String>,
        on_status: impl Fn(RigStatus, u64) + Send + 'static,
    ) -> Option<Self> {
        if settings.kind == RigKind::None && !settings.keys_ptt() {
            return None;
        }
        let settings = settings.clone();
        let (tx, rx) = mpsc::channel();
        #[expect(
            clippy::expect_used,
            reason = "the system refuses a thread only when out of threads or memory: the engine stops then, and unwinding releases PTT"
        )]
        let thread = std::thread::Builder::new()
            .name("rig".into())
            .spawn(move || run(settings, hamlib, rx, on_status))
            .expect("a thread for the transceiver");
        Some(RigThread {
            requests: Some(tx),
            sent: Cell::new(0),
            thread: Some(thread),
        })
    }

    /// How many requests were sent: a status told with as many carried out is the transceiver's
    /// state after all of them.
    pub fn sent(&self) -> u64 {
        self.sent.get()
    }

    pub fn set_frequency(&self, hz: u64) {
        self.send(Request::Frequency(hz));
    }

    /// The dial, of which the transceiver is to hear with PTT off: while PTT is on it waits, and
    /// the transceiver goes there when PTT is released. No frequency is sent while transmitting
    /// unless the settings allow it, for the transceivers that take no CAT command then.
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
        if let Some(tx) = &self.requests
            && tx.send(r).is_ok()
        {
            self.sent.set(self.sent.get() + 1);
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

#[expect(
    clippy::needless_pass_by_value,
    reason = "a thread's body: what it is given is its own, and goes when it ends"
)]
fn run(
    settings: Rig,
    hamlib: Result<Arc<Hamlib>, String>,
    requests: mpsc::Receiver<Request>,
    on_status: impl Fn(RigStatus, u64),
) {
    let timeout = Duration::from_secs(2);
    let poll = Duration::from_millis(settings.poll_ms.max(100));
    // No CAT: Hamlib's "Dummy" keys PTT, and the dial is the operator's.
    let ptt_only = settings.kind == RigKind::None;
    let mut meters = Meters::new(&settings);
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
    // The engine's requests carried out. A status is told again with each, though nothing else
    // in it changed: the engine knows then that it is the state after its latest request.
    let mut done = 0;
    // Until when the transceiver may still be on its way where it was asked.
    let mut settling = Instant::now();
    let report = |s: &RigStatus, done: u64, last: &mut Option<(RigStatus, u64)>| {
        if last.as_ref().is_none_or(|(l, d)| (l, *d) != (s, done)) {
            on_status(s.clone(), done);
            *last = Some((s.clone(), done));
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
                    // Its dial, if it was not read yet, for what it reads out after the first
                    // commands to be weighed against; one it cannot read out now, the next poll
                    // finds out about.
                    if !ptt_only
                        && status.dial_hz == 0
                        && let Ok(hz) = r.frequency()
                    {
                        status.dial_hz = hz;
                    }
                    status.connected = true;
                    status.error = None;
                    resplit = split.tx.is_some();
                    meters.connected();
                    rig = Some(r);
                }
                Err(e) => {
                    status.connected = false;
                    status.error = Some(e);
                    next_connect = Instant::now() + Duration::from_secs(5);
                }
            }
            report(&status, done, &mut last);
        }
        let request = if std::mem::take(&mut resplit) {
            Some(Request::Split(split.tx))
        } else {
            // A meter due is read at once, after what the engine asks.
            let wait = if meters.due.is_empty() {
                next_poll.saturating_duration_since(Instant::now())
            } else {
                Duration::ZERO
            };
            match requests.recv_timeout(wait) {
                // Carried out below, before anything is told.
                Ok(r) => {
                    done += 1;
                    Some(r)
                }
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        };
        // PTT on or off: the meters due were for the other side of it.
        if let Some(Request::Ptt(_)) = request {
            meters.due.clear();
        }
        let asked = request.is_some();
        let result = match (&mut rig, request) {
            (Some(r), Some(Request::Ptt(true))) => meters
                .try_rest(&mut **r, &mut status)
                .and_then(|()| split.key(&mut **r, true, &mut status)),
            (Some(r), Some(Request::Ptt(false))) => split.key(&mut **r, false, &mut status),
            // The "Dummy" has no dial to keep.
            (Some(_), Some(Request::Frequency(_) | Request::FrequencyAfterPtt(_))) if ptt_only => {
                Ok(())
            }
            (Some(_), None) if ptt_only => {
                next_poll = Instant::now() + poll;
                Ok(())
            }
            (Some(r), None) if !meters.due.is_empty() => meters.read(&mut **r, &mut status),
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
                r.set_frequency(hz).map(|()| status.dial_hz = hz)
            }
            (Some(r), Some(Request::Split(tx))) => split.set(&mut **r, tx, &mut status),
            (Some(r), None) => {
                next_poll = Instant::now() + poll;
                meters.poll(&status);
                // Transmitting with split, the transceiver may read out the Tx VFO: the dial
                // stays. So does one that waits for PTT to go off.
                if status.ptt && (status.split || split.dial_waits) {
                    Ok(())
                } else {
                    r.frequency().map(|hz| {
                        // A transceiver may read out where it was a while after a command: another
                        // dial is believed once it has had the time to get where it was asked.
                        if hz == status.dial_hz || Instant::now() >= settling {
                            status.dial_hz = hz;
                        }
                    })
                }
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
            // Done as asked: what was refused before is past, and the transceiver has a while to
            // get where it was asked.
            Ok(()) if asked && rig.is_some() => {
                status.error = None;
                settling = Instant::now() + SETTLE;
            }
            Ok(()) => {}
            Err(e) if refused(&e) => status.error = Some(e.to_string()),
            Err(e) => {
                unkey |= status.ptt || split.faking;
                rig = None;
                status.connected = false;
                status.ptt = false;
                status.split = false;
                status.error = Some(e.to_string());
                status.meters.clear();
                meters.due.clear();
                next_connect = Instant::now() + Duration::from_secs(1);
            }
        }
        // The meters read while PTT is on, and told together.
        if !status.ptt {
            status.meters.iter_mut().for_each(|m| m.value = None);
        }
        if meters.due.is_empty() {
            report(&status, done, &mut last);
        }
    }
    // PTT off, the VFO back from the Tx dial, split off: the thread does not leave the transceiver
    // in split when it ends.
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
    /// "Fake It" has nothing to set before PTT; it is split, as the status shows, while the engine
    /// asks for it. On the air its VFO is the Tx dial, and follows a new one.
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

    /// PTT with split: "Rig" has the second VFO set again first, as some transceivers lose it;
    /// "Fake It" moves the VFO to the Tx dial first, and back after PTT off and a pause, for
    /// transceivers that take no command while they switch. If split cannot be set, PTT stays off.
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

/// The meters as the thread reads them; the status lists the ones the transceiver reads.
struct Meters {
    /// The ones the settings ask for: none without Hamlib, as OmniRig reads none.
    wanted: Vec<MeterKind>,
    /// The ones this connection has not tried yet.
    untried: Vec<MeterKind>,
    /// The ones the transceiver could not read, which are not asked for again.
    failed: Vec<MeterKind>,
    /// The ones this poll reads, first first.
    due: Vec<MeterKind>,
}

impl Meters {
    fn new(settings: &Rig) -> Meters {
        let hamlib = matches!(settings.kind, RigKind::Rigctld | RigKind::Hamlib);
        let wanted = if settings.meters && hamlib {
            MeterKind::ALL.to_vec()
        } else {
            Vec::new()
        };
        Meters {
            wanted,
            untried: Vec::new(),
            failed: Vec::new(),
            due: Vec::new(),
        }
    }

    /// A new connection: each meter is tried again, but the ones that failed.
    fn connected(&mut self) {
        let failed = &self.failed;
        self.untried = self
            .wanted
            .iter()
            .filter(|k| !failed.contains(k))
            .copied()
            .collect();
        self.due.clear();
    }

    /// What a poll reads: the meters' values while PTT is on, the meters not tried yet while it
    /// is off.
    fn poll(&mut self, status: &RigStatus) {
        self.due = if status.ptt {
            status.meters.iter().map(|m| m.kind).collect()
        } else {
            self.untried.clone()
        };
    }

    /// The meters not tried yet, tried before PTT goes on: "Halt Tx when SWR > 2.5" needs them
    /// from the first transmission, and one the transceiver is slow to refuse is not waited for
    /// on the air.
    fn try_rest(&mut self, r: &mut dyn RigController, status: &mut RigStatus) -> io::Result<()> {
        self.due.clone_from(&self.untried);
        while !self.due.is_empty() {
            self.read(r, status)?;
        }
        Ok(())
    }

    /// The next meter due, read. One the transceiver cannot read is gone from the status; only
    /// a connection that is gone is an error.
    fn read(&mut self, r: &mut dyn RigController, status: &mut RigStatus) -> io::Result<()> {
        let kind = self.due.remove(0);
        self.untried.retain(|k| *k != kind);
        match r.meter(kind) {
            Ok(value) => {
                if let Some(m) = status.meters.iter_mut().find(|m| m.kind == kind) {
                    m.value = status.ptt.then_some(value);
                } else {
                    status.meters.push(Meter { kind, value: None });
                    status.meters.sort_by_key(|m| m.kind);
                }
                Ok(())
            }
            Err(e) => {
                self.failed.push(kind);
                status.meters.retain(|m| m.kind != kind);
                if refused(&e) { Ok(()) } else { Err(e) }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::net::TcpListener;
    use std::sync::Mutex;

    /// A rigctld that answers like the real one and writes down what it was told; one that cannot
    /// split refuses it as Hamlib does (`RIG_ENAVAIL`). It reads output power and SWR, and no
    /// ALC.
    pub(crate) fn fake_rigctld(can_split: bool) -> (u16, Arc<Mutex<Vec<String>>>) {
        fake_rigctld_lagging(can_split, 0)
    }

    /// The same, but given a dial it reads out the one it had for `lag` reads more, as a
    /// transceiver still on its way there.
    fn fake_rigctld_lagging(can_split: bool, lag: usize) -> (u16, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let log = Arc::new(Mutex::new(Vec::new()));
        let l = log.clone();
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut out = stream;
            let mut freq = 14_074_000u64;
            let (mut was, mut lagging) = (freq, 0);
            let mut ptt = false;
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                let cmd = line.trim().to_string();
                l.lock().unwrap().push(cmd.clone());
                let answer = match cmd.split_whitespace().collect::<Vec<_>>().as_slice() {
                    ["f"] if lagging > 0 => {
                        lagging -= 1;
                        format!("{was}\n")
                    }
                    ["f"] => format!("{freq}\n"),
                    ["F", hz] => {
                        was = freq;
                        freq = hz.parse().unwrap();
                        lagging = lag;
                        "RPRT 0\n".into()
                    }
                    ["T", on @ ("0" | "1")] => {
                        ptt = *on == "1";
                        "RPRT 0\n".into()
                    }
                    ["l", "RFPOWER_METER"] if ptt => "0.420000\n".into(),
                    ["l", "SWR"] if ptt => "1.500000\n".into(),
                    ["l", "RFPOWER_METER"] => "0.000000\n".into(),
                    ["l", "SWR"] => "1.000000\n".into(),
                    ["M", "PKTUSB", _] => "RPRT 0\n".into(),
                    ["I", _] | ["X", "PKTUSB", _] | ["S", "0" | "1", _] if can_split => {
                        "RPRT 0\n".into()
                    }
                    ["I", _] | ["X" | "S", ..] => "RPRT -11\n".into(),
                    _ => "RPRT -1\n".into(),
                };
                out.write_all(answer.as_bytes()).unwrap();
                line.clear();
            }
        });
        (port, log)
    }

    /// A rigctld for one connection after another: each gets the next script sent here, and in it
    /// every command is answered with the next of the script's answers, byte for byte. When a
    /// script has no more it hangs up.
    fn scripted_rigctld() -> (u16, mpsc::Sender<Vec<Vec<u8>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (scripts, next) = mpsc::channel::<Vec<Vec<u8>>>();
        std::thread::spawn(move || {
            for answers in next {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut out = stream;
                let mut line = String::new();
                for answer in answers {
                    line.clear();
                    if reader.read_line(&mut line).unwrap_or(0) == 0
                        || out.write_all(&answer).is_err()
                    {
                        break;
                    }
                }
            }
        });
        (port, scripts)
    }

    thread_local! {
        /// One for all the cases of a property: a listener for each would use up the ports.
        static SCRIPTED: (u16, mpsc::Sender<Vec<Vec<u8>>>) = scripted_rigctld();
    }

    /// A connection to a rigctld that will answer with `answers` and then hang up.
    fn answered_with(answers: Vec<Vec<u8>>) -> Rigctld {
        let port = SCRIPTED.with(|(port, scripts)| {
            scripts.send(answers).unwrap();
            *port
        });
        Rigctld::connect("127.0.0.1", port, Duration::from_secs(2)).unwrap()
    }

    /// Something like a line of rigctld's answer: a report, a number in any of the ways one is
    /// written, text, bytes that are no text at all.
    fn answer_like() -> impl Strategy<Value = Vec<u8>> {
        let number = "(RPRT)? ?[-+]?[0-9]{0,24}(\\.[0-9]{0,8})?(e[-+]?[0-9]{1,4})?";
        let line = prop_oneof![
            (-40i32..2).prop_map(|code| format!("RPRT {code}").into_bytes()),
            any::<u64>().prop_map(|hz| hz.to_string().into_bytes()),
            any::<f64>().prop_map(|x| x.to_string().into_bytes()),
            number.prop_map(String::into_bytes),
            "(inf|-inf|NaN|nan|infinity)?".prop_map(String::into_bytes),
            "\\PC{0,24}".prop_map(String::into_bytes),
            prop::collection::vec(any::<u8>(), 0..24),
        ];
        line.prop_map(|mut bytes| {
            bytes.push(b'\n');
            bytes
        })
    }

    /// The thread on a fake rigctld, and what it tells.
    fn thread(port: u16, split: Split) -> (RigThread, mpsc::Receiver<RigStatus>) {
        start(
            &on_rigctld(port, split),
            Err("no Hamlib in this test".into()),
        )
    }

    fn on_rigctld(port: u16, split: Split) -> Rig {
        Rig {
            kind: RigKind::Rigctld,
            host: "127.0.0.1".into(),
            port,
            ptt: PttMethod::Cat,
            poll_ms: 100,
            meters: true,
            mode: RigMode::Data,
            split,
            ..Rig::default()
        }
    }

    fn start(
        settings: &Rig,
        hamlib: Result<Arc<Hamlib>, String>,
    ) -> (RigThread, mpsc::Receiver<RigStatus>) {
        let (tx, rx) = mpsc::channel();
        let rig = RigThread::start(settings, hamlib, move |s, _| {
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

    /// What the thread told the transceiver to do: the log without the frequency and the meters
    /// read out.
    pub(crate) fn commands(log: &Mutex<Vec<String>>) -> Vec<String> {
        let log = log.lock().unwrap();
        log.iter()
            .filter(|c| *c != "f" && !c.starts_with("l "))
            .cloned()
            .collect()
    }

    fn meter(kind: MeterKind, value: Option<f32>) -> Meter {
        Meter { kind, value }
    }

    /// The meters the transceiver reads have panels, and are read while it transmits; the one it
    /// cannot read has none, and is asked for once.
    #[test]
    fn the_meters_it_reads_are_read_while_it_transmits() {
        let (port, log) = fake_rigctld(true);
        let (rig, rx) = thread(port, Split::None);
        let s = wait_for(&rx, |s| !s.meters.is_empty());
        assert_eq!(
            s.meters,
            [meter(MeterKind::Power, None), meter(MeterKind::Swr, None)]
        );
        rig.ptt(true);
        let s = wait_for(&rx, |s| s.ptt && s.meters.iter().all(|m| m.value.is_some()));
        assert_eq!(
            s.meters,
            [
                meter(MeterKind::Power, Some(0.42)),
                meter(MeterKind::Swr, Some(1.5))
            ]
        );
        assert_eq!(s.error, None);
        rig.ptt(false);
        let s = wait_for(&rx, |s| !s.ptt);
        assert!(s.meters.iter().all(|m| m.value.is_none()), "{s:?}");
        // Some polls' worth of receiving.
        std::thread::sleep(Duration::from_millis(350));
        drop(rig);
        let log = log.lock().unwrap();
        let read = |c: &str| log.iter().filter(|l| *l == c).count();
        assert_eq!(read("l ALC"), 1);
        // Tried while receiving, and read while transmitting only.
        let on = log.iter().position(|c| c == "T 1").unwrap();
        let off = log.iter().position(|c| c == "T 0").unwrap();
        assert_eq!(
            read("l SWR"),
            1 + log[on..off].iter().filter(|c| *c == "l SWR").count()
        );
        assert_eq!(log[..on].iter().filter(|c| c.starts_with("l ")).count(), 3);
    }

    /// PTT asked for before the meters were tried, as right after connecting: they are tried
    /// first, with PTT still off, and read while it transmits.
    #[test]
    fn meters_not_tried_yet_are_tried_before_ptt() {
        let (port, log) = fake_rigctld(true);
        let (rig, rx) = thread(port, Split::None);
        rig.ptt(true);
        let s = wait_for(&rx, |s| s.ptt && s.meters.iter().any(|m| m.value.is_some()));
        assert_eq!(
            s.meters,
            [
                meter(MeterKind::Power, Some(0.42)),
                meter(MeterKind::Swr, Some(1.5))
            ]
        );
        drop(rig);
        let log = log.lock().unwrap();
        let on = log.iter().position(|c| c == "T 1").unwrap();
        assert_eq!(log[..on].iter().filter(|c| c.starts_with("l ")).count(), 3);
    }

    /// A transceiver that hangs up on the first try of a meter is not left transmitting: PTT was
    /// not on yet.
    #[test]
    fn ptt_stays_off_when_a_meter_loses_the_connection() {
        let mut r = Metered {
            answer: Box::new(|_| Err(io::Error::other("rigctld closed"))),
            asked: Vec::new(),
        };
        let mut meters = Meters::new(&on_rigctld(0, Split::None));
        meters.connected();
        let mut status = RigStatus::default();
        assert!(meters.try_rest(&mut r, &mut status).is_err());
        assert_eq!(r.asked.len(), 1);
    }

    /// With the settings' "Read and display PWR and SWR" off nothing is asked, and there are no
    /// panels.
    #[test]
    fn meters_are_not_read_when_the_settings_say_so() {
        let (port, log) = fake_rigctld(true);
        let settings = Rig {
            meters: false,
            ..on_rigctld(port, Split::None)
        };
        let (rig, rx) = start(&settings, Err(String::new()));
        wait_for(&rx, |s| s.connected);
        rig.ptt(true);
        wait_for(&rx, |s| s.ptt);
        std::thread::sleep(Duration::from_millis(350));
        rig.ptt(false);
        wait_for(&rx, |s| !s.ptt);
        drop(rig);
        assert!(rx.try_iter().all(|s| s.meters.is_empty()));
        assert!(!log.lock().unwrap().iter().any(|c| c.starts_with("l ")));
    }

    /// Meters that answer as told, and what they were asked.
    struct Metered {
        answer: Box<dyn FnMut(MeterKind) -> io::Result<f32> + Send>,
        asked: Vec<MeterKind>,
    }

    impl RigController for Metered {
        fn frequency(&mut self) -> io::Result<u64> {
            Ok(14_074_000)
        }
        fn set_frequency(&mut self, _: u64) -> io::Result<()> {
            Ok(())
        }
        fn set_mode(&mut self, _: &str) -> io::Result<()> {
            Ok(())
        }
        fn ptt(&mut self, _: bool) -> io::Result<()> {
            Ok(())
        }
        fn set_split(&mut self, _: Option<u64>, _: Option<&str>) -> io::Result<()> {
            Ok(())
        }
        fn meter(&mut self, kind: MeterKind) -> io::Result<f32> {
            self.asked.push(kind);
            (self.answer)(kind)
        }
    }

    /// A poll's meters, read.
    fn read_poll(meters: &mut Meters, r: &mut Metered, status: &mut RigStatus) -> io::Result<()> {
        meters.poll(status);
        while !meters.due.is_empty() {
            meters.read(r, status)?;
        }
        Ok(())
    }

    /// A meter that fails while transmitting loses its panel and the transmission goes on; a
    /// connection that goes is an error, and the meter it went on is not asked for again.
    #[test]
    fn a_meter_that_fails_is_gone() {
        let mut reads = 0;
        let mut r = Metered {
            answer: Box::new(move |kind| {
                reads += 1;
                match kind {
                    MeterKind::Power if reads > 7 => Err(io::Error::other("rigctld closed")),
                    MeterKind::Power => Ok(0.5),
                    MeterKind::Swr if reads > 3 => Err(io::Error::other(Refused("RPRT -8".into()))),
                    MeterKind::Swr => Ok(1.2),
                    MeterKind::Alc => Ok(0.1),
                }
            }),
            asked: Vec::new(),
        };
        let mut meters = Meters::new(&on_rigctld(0, Split::None));
        meters.connected();
        let mut status = RigStatus::default();
        read_poll(&mut meters, &mut r, &mut status).unwrap();
        let kinds = |s: &RigStatus| s.meters.iter().map(|m| m.kind).collect::<Vec<_>>();
        assert_eq!(kinds(&status), MeterKind::ALL);
        assert!(status.meters.iter().all(|m| m.value.is_none()));
        // Tried once while receiving.
        read_poll(&mut meters, &mut r, &mut status).unwrap();
        assert_eq!(r.asked.len(), 3);
        status.ptt = true;
        read_poll(&mut meters, &mut r, &mut status).unwrap();
        assert_eq!(
            status.meters,
            [
                meter(MeterKind::Power, Some(0.5)),
                meter(MeterKind::Alc, Some(0.1))
            ]
        );
        read_poll(&mut meters, &mut r, &mut status).unwrap();
        assert!(read_poll(&mut meters, &mut r, &mut status).is_err());
        assert_eq!(kinds(&status), [MeterKind::Alc]);
        meters.connected();
        assert_eq!(meters.untried, [MeterKind::Alc]);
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

    proptest! {
        // A command that waits for what was not sent costs its case two seconds, and a failing
        // case is run again and again to make it smaller: not for longer than this.
        #![proptest_config(ProptestConfig { max_shrink_time: 10_000, ..ProptestConfig::default() })]

        /// rigctld is another program, on this computer or on the network: whatever it answers,
        /// each command ends with what it said or with an error, and none waits for more than
        /// was sent.
        #[test]
        fn any_answer_of_rigctld_is_read_or_refused(
            answers in prop::collection::vec(answer_like(), 0..16),
        ) {
            let mut r = answered_with(answers);
            let asked = Instant::now();
            let _ = r.frequency();
            let _ = r.set_frequency(7_074_000);
            let _ = r.set_mode("PKTUSB");
            let _ = r.ptt(true);
            for kind in MeterKind::ALL {
                let _ = r.meter(kind);
            }
            let _ = r.set_split(Some(7_074_500), Some("PKTUSB"));
            let _ = r.set_split(None, None);
            let _ = r.ptt(false);
            prop_assert!(asked.elapsed() < Duration::from_secs(1), "a command waited");
        }

        /// A frequency rigctld gives in hertz is the one read.
        #[test]
        fn a_frequency_of_rigctld_is_read_as_it_is(hz in 0u64..(1 << 53)) {
            let mut r = answered_with(vec![format!("{hz}\n").into_bytes()]);
            prop_assert_eq!(r.frequency().ok(), Some(hz));
        }
    }

    /// A number that is no frequency is refused, not read as the most or the least a `u64`
    /// holds, as `inf` and `NaN` were. It came over a connection that is fine, which stays.
    #[test]
    fn a_frequency_no_transceiver_can_be_on_is_refused() {
        for answer in ["inf", "-inf", "NaN", "1e30", "-14074000"] {
            let mut r = answered_with(vec![format!("{answer}\n").into_bytes()]);
            let e = r.frequency().expect_err(answer);
            assert_eq!(e.to_string(), format!("rigctld: frequency {answer:?}"));
            assert!(refused(&e), "{answer}: taken for a lost connection");
        }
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
        // The meters are read meanwhile, the frequency is not.
        let log = log.lock().unwrap();
        let log: Vec<_> = log.iter().filter(|c| !c.starts_with("l ")).collect();
        let on = log.iter().position(|c| *c == "T 1").unwrap();
        assert_eq!(log[on - 1], "F 14074500");
        assert_eq!(&log[on + 1..on + 3], ["T 0", "F 14074000"]);
        assert!(!log.iter().any(|c| c.starts_with(['I', 'S'])));
    }

    /// With "Allow Tx frequency changes while transmitting" off, a dial that comes while PTT is on
    /// is the status's at once and the transceiver's when PTT goes off. The frequency is not read
    /// out meanwhile, so the dial does not go back.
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
        assert!(
            rx.try_iter().all(|s| s.dial_hz == 14_076_000),
            "the dial stays"
        );
        rig.ptt(false);
        assert_eq!(wait_for(&rx, |s| !s.ptt).dial_hz, 14_076_000);
        drop(rig);
        assert_eq!(
            commands(&log)[1..],
            ["F 14075000", "T 1", "T 0", "F 14076000", "T 0", "T 0"]
        );
    }

    /// A transceiver that reads out its old dial a poll longer after it was given a new one is not
    /// believed then: the state asked for is waited for. One still elsewhere is, but only after
    /// `SETTLE`, however often it is polled.
    #[test]
    fn a_dial_asked_for_is_waited_for() {
        let (port, _log) = fake_rigctld_lagging(false, 1);
        let (rig, rx) = thread(port, Split::None);
        wait_for(&rx, |s| s.connected && s.dial_hz == 14_074_000);
        rig.set_frequency(7_074_000);
        wait_for(&rx, |s| s.dial_hz == 7_074_000);
        // Told until it has nothing more to tell for several polls.
        let wait = Duration::from_millis(600);
        let told: Vec<_> = std::iter::from_fn(|| rx.recv_timeout(wait).ok())
            .map(|s| s.dial_hz)
            .collect();
        assert!(!told.contains(&14_074_000), "{told:?}");

        // Elsewhere for longer than the wait, read out every tenth of a second.
        let (port, _log) = fake_rigctld_lagging(false, 30);
        let (rig, rx) = thread(port, Split::None);
        wait_for(&rx, |s| s.connected && s.dial_hz == 14_074_000);
        rig.set_frequency(7_074_000);
        wait_for(&rx, |s| s.dial_hz == 7_074_000);
        let asked = Instant::now();
        wait_for(&rx, |s| s.dial_hz == 14_074_000);
        assert!(asked.elapsed() + Duration::from_millis(50) >= SETTLE);
    }

    /// The dial is read as the transceiver connects: what it reads out after the engine's first
    /// requests is weighed against its own dial, not against none.
    #[test]
    fn the_dial_is_known_as_the_transceiver_connects() {
        let (port, _log) = fake_rigctld(true);
        let (rig, rx) = thread(port, Split::Rig);
        rig.split(Some(14_074_500));
        assert_eq!(wait_for(&rx, |s| s.connected).dial_hz, 14_074_000);
    }

    /// "Fake It" on the air has the VFO on the Tx dial, and a new Tx dial moves it; a new dial is
    /// for after the transmission.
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
            run(settings, Ok(hamlib), r, move |s, _| {
                let _ = tx.send(s);
            });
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
