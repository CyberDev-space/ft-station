// SPDX-License-Identifier: GPL-3.0-only
//! The decoder's own thread: a session of `fts-decode` that lives across periods, the fast phase
//! against the reply deadline, the background phase until the next period is to be decoded.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::thread::JoinHandle;
use std::time::Instant;

use fts_decode::{Decode, FastDepth, Ft4Session, Ft8Session, Preset, QsoProgress};

use crate::api::Mode;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Config {
    pub mode: Mode,
    pub band: (f32, f32),
    pub depth: FastDepth,
    pub preset: Preset,
}

/// What WSJT-X tells its decoder of the station and the QSO each time it decodes, as the window
/// has them then (`decode()`, `mainwindow.cpp`): Rx (`nfqso`) and Tx (`nftx`), the operator's
/// callsign and square (`mycall`, `mygrid`), DX Call and DX Grid (`hiscall`, `hisgrid`), where
/// the QSO stands (`nQSOProgress`), "Enable AP" (`lft8apon`) and whether the operator only
/// listens (`lapcqonly`), and JTDX its "AGCc" as well (`nagcc`). The station at Rx is decoded
/// first, and a-priori decoding looks for the messages the QSO waits for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Context {
    pub rx_hz: u32,
    pub tx_hz: u32,
    pub my_call: String,
    pub my_grid: String,
    pub dx_call: String,
    pub dx_grid: String,
    pub progress: QsoProgress,
    pub ap: bool,
    pub cq_only: bool,
    /// JTDX's search for the DX call: `fts_decode::Session::set_dx_search`.
    pub dx_search: bool,
    pub agcc: bool,
}

pub(crate) enum Job {
    /// A new session: a new mode, band or depth. What the old one remembered goes.
    Configure(Config),
    /// Decode a period: the fast phase until `fast_until`, then the background phase until
    /// `background_until` or the next job. `None` is no limit.
    Decode {
        generation: u64,
        period: i64,
        samples: Vec<i16>,
        fast_until: Option<Instant>,
        background_until: Option<Instant>,
        context: Context,
    },
    /// The band or frequency changed: drop the period in hand and what was heard.
    Discard,
    /// A callsign the station sends hashed.
    Learn(String),
    /// WSJT-X's "Decode": the period in hand again around Rx, until the next job. A background
    /// phase it comes in goes on after it.
    Again { generation: u64, context: Context },
}

pub(crate) enum Output {
    /// The fast phase of a period.
    Fast {
        generation: u64,
        period: i64,
        decodes: Vec<Decode>,
    },
    /// One message of the background phase.
    Background {
        generation: u64,
        period: i64,
        decode: Decode,
    },
    /// The background phase of a period of `generation` is over, run to the end or stopped.
    Idle { generation: u64 },
    /// [`Job::Again`] is over: the period it decoded, `None` when there was none in hand, how
    /// many messages it found, each sent before as [`Output::Background`], and whether it ran
    /// to the end rather than give way to the next job.
    Again {
        generation: u64,
        rx_hz: u32,
        period: Option<i64>,
        found: usize,
        finished: bool,
    },
}

enum Session {
    Ft8(Box<Ft8Session>),
    Ft4(Box<Ft4Session>),
}

macro_rules! each {
    ($s:expr, $x:ident => $e:expr) => {
        match $s {
            Session::Ft8($x) => $e,
            Session::Ft4($x) => $e,
        }
    };
}

impl Session {
    fn new(c: &Config) -> Session {
        let mut s = match c.mode {
            Mode::Ft8 => Session::Ft8(Box::new(Ft8Session::with_band(c.band))),
            Mode::Ft4 => Session::Ft4(Box::new(Ft4Session::with_band(c.band))),
        };
        each!(&mut s, x => { x.set_fast_depth(c.depth); x.set_preset(c.preset); });
        s
    }

    /// What is decoded from now on is decoded with `c` known.
    fn tell(&mut self, c: &Context) {
        each!(self, s => {
            s.set_rx_freq(Some(c.rx_hz as f32));
            s.set_tx_freq(Some(c.tx_hz as f32));
            s.set_qso(&c.my_call, &c.my_grid, &c.dx_call, &c.dx_grid, c.progress);
            s.set_ap(c.ap);
            s.set_cq_only(c.cq_only);
            s.set_dx_search(c.dx_search);
            s.set_agc_compensation(c.agcc);
        });
    }
}

/// The decoder thread. Dropping it stops the work in hand and ends the thread.
pub(crate) struct Decoder {
    jobs: Option<mpsc::Sender<Job>>,
    pending: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

struct Background {
    generation: u64,
    period: i64,
    until: Option<Instant>,
}

impl Decoder {
    pub(crate) fn start(config: Config, out: impl Fn(Output) + Send + 'static) -> Decoder {
        let (tx, rx) = mpsc::channel::<Job>();
        let pending = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (p, s) = (pending.clone(), stop.clone());
        #[expect(
            clippy::expect_used,
            reason = "the system refuses a thread only when out of threads or memory: the engine stops then, and unwinding releases PTT"
        )]
        let thread = std::thread::Builder::new()
            .name("decoder".into())
            .spawn(move || run(config, rx, p, s, out))
            .expect("a thread for the decoder");
        Decoder {
            jobs: Some(tx),
            pending,
            stop,
            thread: Some(thread),
        }
    }

    /// A decoder that decodes nothing: the jobs it is sent are the test's to read.
    #[cfg(test)]
    pub(crate) fn watched() -> (Decoder, mpsc::Receiver<Job>) {
        let (tx, rx) = mpsc::channel();
        let decoder = Decoder {
            jobs: Some(tx),
            pending: Arc::default(),
            stop: Arc::default(),
            thread: None,
        };
        (decoder, rx)
    }

    pub(crate) fn send(&self, job: Job) {
        self.pending.fetch_add(1, Ordering::SeqCst);
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.jobs = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn before(until: Option<Instant>) -> bool {
    until.is_none_or(|u| Instant::now() < u)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "a thread's body: what it is given is its own, and goes when it ends"
)]
fn run(
    config: Config,
    jobs: mpsc::Receiver<Job>,
    pending: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    out: impl Fn(Output),
) {
    let mut session = Session::new(&config);
    let mut background: Option<Background> = None;
    loop {
        let job = if background.is_some() {
            match jobs.try_recv() {
                Ok(job) => Some(job),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => return,
            }
        } else {
            match jobs.recv() {
                Ok(job) => Some(job),
                Err(_) => return,
            }
        };
        if let Some(job) = job {
            pending.fetch_sub(1, Ordering::SeqCst);
            let end_background = |b: Option<Background>| {
                if let Some(b) = b {
                    out(Output::Idle {
                        generation: b.generation,
                    });
                }
            };
            match job {
                Job::Configure(c) => {
                    end_background(background.take());
                    session = Session::new(&c);
                }
                Job::Discard => {
                    end_background(background.take());
                    each!(&mut session, s => s.discard_period());
                }
                Job::Learn(call) => {
                    each!(&mut session, s => s.learn_callsign(&call));
                }
                // Like a callsign to learn, it leaves the period in hand: a background phase it
                // stopped is taken up again after it.
                Job::Again {
                    generation,
                    context,
                } => {
                    let rx_hz = context.rx_hz;
                    session.tell(&context);
                    let keep_going =
                        || pending.load(Ordering::SeqCst) == 0 && !stop.load(Ordering::Relaxed);
                    let period = each!(&session, s => s.period_in_hand());
                    let mut found = 0;
                    let mut finished = true;
                    if let Some(period) = period {
                        finished = each!(&mut session, s => s.decode_again(rx_hz as f32, &keep_going, &mut |decode| {
                            found += 1;
                            out(Output::Background { generation, period, decode });
                        }));
                    }
                    out(Output::Again {
                        generation,
                        rx_hz,
                        period,
                        found,
                        finished,
                    });
                }
                Job::Decode {
                    generation,
                    period,
                    samples,
                    fast_until,
                    background_until,
                    context,
                } => {
                    end_background(background.take());
                    session.tell(&context);
                    let stop = &stop;
                    let keep_going = move || !stop.load(Ordering::Relaxed) && before(fast_until);
                    // The search is told to stop this much before the reply deadline: the
                    // candidates in hand and the look in the list (a7) are what follows the
                    // word, and the deadline stops the list.
                    let candidates_until =
                        fast_until.map(|t| t.checked_sub(fts_decode::TAIL_TIME).unwrap_or(t));
                    let candidates =
                        move || !stop.load(Ordering::Relaxed) && before(candidates_until);
                    let decodes = each!(&mut session, s => {
                        s.decode_fast_in(period, &samples, &candidates, &keep_going)
                    });
                    out(Output::Fast {
                        generation,
                        period,
                        decodes,
                    });
                    background = Some(Background {
                        generation,
                        period,
                        until: background_until,
                    });
                }
            }
            continue;
        }
        // Background work, given way to any job that comes; taken up again after one that leaves
        // the period in hand, such as a callsign to learn.
        #[expect(
            clippy::expect_used,
            reason = "the loop comes here without waiting for a job only while a period is in hand"
        )]
        let b = background
            .as_ref()
            .expect("a period in hand: only then is no job waited for");
        let (generation, period, until) = (b.generation, b.period, b.until);
        let keep_going = || {
            pending.load(Ordering::SeqCst) == 0 && !stop.load(Ordering::Relaxed) && before(until)
        };
        let finished = each!(&mut session, s => s.decode_background(&keep_going, &mut |decode| {
            out(Output::Background { generation, period, decode });
        }));
        if finished || !before(until) || stop.load(Ordering::Relaxed) {
            background = None;
            out(Output::Idle { generation });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use super::*;

    /// One of three consecutive periods of one receiver on a busy band.
    fn recording(n: i64) -> Vec<i16> {
        let file = format!("../../testdata/ft8/ft8_lib/20m_busy/test_{n:02}.wav");
        crate::playback::read_wav(Path::new(&file)).expect("a recording of testdata")
    }

    /// A decoder whose fast phase is as deep as `depth`, and what it gives out. The shallowest
    /// leaves the background its work; the deepest looks in the list of what was heard too.
    fn decoder(depth: FastDepth) -> (Decoder, mpsc::Receiver<Output>) {
        let config = Config {
            mode: Mode::Ft8,
            band: fts_decode::DEFAULT_BAND,
            depth,
            preset: Preset::default(),
        };
        let (tx, rx) = mpsc::channel();
        let decoder = Decoder::start(config, move |out| {
            let _ = tx.send(out);
        });
        (decoder, rx)
    }

    fn context() -> Context {
        Context {
            rx_hz: 1500,
            tx_hz: 1500,
            my_call: "UR3PKI".into(),
            my_grid: "KN29".into(),
            dx_call: String::new(),
            dx_grid: String::new(),
            progress: QsoProgress::Calling,
            ap: true,
            cq_only: false,
            dx_search: false,
            agcc: false,
        }
    }

    fn period(n: i64, fast_until: Option<Instant>, background_until: Option<Instant>) -> Job {
        Job::Decode {
            generation: 1,
            period: n,
            samples: recording(n),
            fast_until,
            background_until,
            context: context(),
        }
    }

    fn next(out: &mpsc::Receiver<Output>) -> Output {
        out.recv_timeout(Duration::from_secs(120))
            .expect("the decoder answers")
    }

    /// The messages of the fast wave of the period under way.
    fn fast(out: &mpsc::Receiver<Output>) -> usize {
        loop {
            if let Output::Fast { decodes, .. } = next(out) {
                return decodes.len();
            }
        }
    }

    /// The messages the background gives until it is over.
    fn background(out: &mpsc::Receiver<Output>) -> usize {
        let mut found = 0;
        loop {
            match next(out) {
                Output::Background { .. } => found += 1,
                Output::Idle { .. } => return found,
                Output::Fast { .. } | Output::Again { .. } => {}
            }
        }
    }

    /// Rule 3: the fast wave ends at the reply deadline. A period that comes with the deadline
    /// gone has nothing in its fast wave, from the search or from the list of what was heard two
    /// periods before, and the background finds what the wave would have held.
    #[test]
    fn the_fast_wave_ends_at_the_reply_deadline() {
        let (decoder, out) = decoder(FastDepth::Deep);
        // Two periods heard whole: the list has what to look for in the third.
        for n in 1..=2 {
            decoder.send(period(n, None, None));
            assert!(fast(&out) > 0, "period {n}");
            background(&out);
        }
        decoder.send(period(3, Some(Instant::now()), None));
        assert_eq!(fast(&out), 0, "the deadline had gone");
        assert!(background(&out) > 0, "left to the background");
    }

    /// Rule 3: the background ends when the next period is to be decoded. A period that comes
    /// with that moment gone is given its fast wave and nothing after it.
    #[test]
    fn the_background_ends_when_the_next_period_is_due() {
        let (decoder, out) = decoder(FastDepth::Quick);
        decoder.send(period(1, None, None));
        assert!(fast(&out) > 0);
        assert!(background(&out) > 0, "this recording leaves it work");
        let (decoder, out) = self::decoder(FastDepth::Quick);
        decoder.send(period(1, None, Some(Instant::now())));
        assert!(fast(&out) > 0);
        assert_eq!(background(&out), 0);
    }

    /// Rule 3: the background gives way to what is asked of the decoder next, and a band left
    /// takes the period in hand with it: the background of a period is cut short by the word
    /// that the band changed, and "Decode" has no period to decode again. The word comes as
    /// the background begins its decode at full depth, which the shallowest fast phase leaves
    /// it: the test has the time of that decode, most of a second, to give it, and gives it at
    /// once.
    #[test]
    fn the_background_gives_way_and_a_band_left_drops_the_period() {
        let (decoder, out) = decoder(FastDepth::Quick);
        decoder.send(period(1, None, None));
        fast(&out);
        let whole = background(&out);
        let (decoder, out) = self::decoder(FastDepth::Quick);
        decoder.send(period(1, None, None));
        fast(&out);
        decoder.send(Job::Discard);
        decoder.send(Job::Again {
            generation: 1,
            context: context(),
        });
        let mut found = 0;
        let again = loop {
            match next(&out) {
                Output::Background { .. } => found += 1,
                Output::Again { period, found, .. } => break (period, found),
                Output::Fast { .. } | Output::Idle { .. } => {}
            }
        };
        assert!(found < whole, "{found} of {whole}");
        assert_eq!(again, (None, 0), "the period went with the band");
    }
}
