// SPDX-License-Identifier: GPL-3.0-only
//! Compares decoders on recorded periods: this project's, and a reference decoder in its file
//! mode (`--jt9`).
//!
//! ```text
//! decode-bench [--mode ft8|ft4] [--band LOW HIGH] [--fast quick|normal|deep]
//!              [--preset economy|recommended|maximum] [--deadline SECONDS] [--cut SECONDS]
//!              [--rx HZ] [--tx HZ] [--qso MYCALL MYGRID DXCALL DXGRID PROGRESS] [--no-ap]
//!              [--cq-only] [--dx-search] [--agcc] [--series] [--false] [--jt9 PATH] [--threads N] [--csv FILE]
//!              [--times FILE] [--diff] DIR_OR_WAV...
//! ```
//!
//! For every 12 kHz WAV file found it prints, per decoder, how many distinct messages were
//! decoded and how long it took, then a summary against the reference decoder (when `--jt9` is
//! given) or alone. For this project's decoder it also says what the fast phase alone found, how
//! long that took and in how many periods it was done within `--deadline` (1 s unless given);
//! `--fast` sets the depth of the fast phase and `--preset` how much the background phase does.
//! `--cut` stops the fast phase after that many seconds, as a station on the air does when the
//! deadline comes (its search `fts_decode::TAIL_TIME` earlier, the look in the list at the
//! deadline itself): what the phase had not found by then is left to the background. `--rx` is
//! the operator's Rx frequency, as the station gives it to the decoder: the one there is decoded
//! first. `--tx` is the Tx frequency and `--qso` the QSO, as the station gives them for a-priori
//! decoding: the operator's callsign and square, the partner's (`-` for none), and where the QSO
//! stands, one of `calling`, `replying`, `report`, `roger-report`, `rogers`, `signoff`. `--no-ap`
//! is "Enable AP" switched off, `--cq-only` says the operator has not been transmitting for five
//! minutes, `--dx-search` turns on the search for DX Call (the operator has one and is not in a
//! QSO with it: `fts_decode::Session::set_dx_search`), and `--agcc` is "AGCc" switched on: the
//! receiver's gain at the start of each period is evened out before the period is decoded.
//!
//! `--band` is the audio band every decoder searches, in Hz: 200 to 3000 unless given.
//!
//! `--series` takes the recordings for consecutive periods of one receiver: one session of
//! this project's decoder and one process of the reference decoder decode them all, so what a
//! decoder remembers from one period it has in the next. The number of a period is the time in
//! the name of its file (`261203_072115.wav`), or, when no name carries one, the place of the
//! file in the order given. Without it every recording gets a new session and a new process, and
//! nothing is remembered.
//!
//! `--false` counts false decodes. Instead of each recording it decodes three versions of it
//! that hold no signal: reversed in time, mirrored in frequency, and both. The band is as busy
//! as it was, but nothing in it is a valid transmission, so every message is a false one. With
//! `--series` it counts what the decoder makes up from what it remembers: the series is decoded
//! six times by this project's decoder alone, each time with every second period of either
//! sequence replaced by one of its versions without a signal, so that the session comes to
//! such a period having heard real stations one and three cycles earlier, and only those
//! periods are counted. One decode of such a period is not a false one and is not counted: a
//! message the recording itself holds, read where the version put the station that sent it,
//! from its image or its reversal (`read_from_its_version`).
//!
//! `--csv` writes one line per decoder, file and message (`low` is `?`, the mark of a
//! message found with something assumed that fits the signal poorly); `--times` one line per
//! decoder and file, with the number of messages and the seconds it took. `--diff` lists the
//! messages only one side decoded. Two decodes are the same message when their texts agree apart
//! from how a hashed callsign is shown (`<...>` or `<9A9A>`).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use fts_decode::{
    DEFAULT_BAND, FastDepth, Ft4, Ft8, Preset, QsoProgress, SAMPLE_RATE, Session, Wave, unlimited,
};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Ft8,
    Ft4,
}

struct Args {
    mode: Mode,
    band: (f32, f32),
    fast: FastDepth,
    preset: Preset,
    deadline: f64,
    cut: Option<f64>,
    rx: Option<f32>,
    tx: Option<f32>,
    qso: Option<Qso>,
    no_ap: bool,
    cq_only: bool,
    dx_search: bool,
    agcc: bool,
    no_signal: bool,
    series: bool,
    jt9: Option<PathBuf>,
    threads: u32,
    csv: Option<PathBuf>,
    times: Option<PathBuf>,
    diff: bool,
    inputs: Vec<PathBuf>,
}

/// What `--qso` gives the decoder.
struct Qso {
    my_call: String,
    my_grid: String,
    dx_call: String,
    dx_grid: String,
    progress: QsoProgress,
}

fn usage() -> ! {
    eprintln!(
        "usage: decode-bench [--mode ft8|ft4] [--band LOW HIGH] [--fast quick|normal|deep] [--preset economy|recommended|maximum] [--deadline SECONDS] [--cut SECONDS] [--rx HZ] [--tx HZ] [--qso MYCALL MYGRID DXCALL DXGRID PROGRESS] [--no-ap] [--cq-only] [--dx-search] [--agcc] [--series] [--false] [--jt9 PATH] [--threads N] [--csv FILE] [--times FILE] [--diff] DIR_OR_WAV..."
    );
    std::process::exit(2);
}

fn parse_args() -> Args {
    let mut args = Args {
        mode: Mode::Ft8,
        band: DEFAULT_BAND,
        fast: FastDepth::default(),
        preset: Preset::default(),
        deadline: 1.0,
        cut: None,
        rx: None,
        tx: None,
        qso: None,
        no_ap: false,
        cq_only: false,
        dx_search: false,
        agcc: false,
        no_signal: false,
        series: false,
        jt9: None,
        threads: 4,
        csv: None,
        times: None,
        diff: false,
        inputs: Vec::new(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--mode" => {
                args.mode = match it.next().as_deref() {
                    Some("ft8") => Mode::Ft8,
                    Some("ft4") => Mode::Ft4,
                    _ => usage(),
                }
            }
            "--band" => {
                let mut hz = || {
                    it.next()
                        .and_then(|n| n.parse().ok())
                        .unwrap_or_else(|| usage())
                };
                args.band = (hz(), hz());
            }
            "--fast" => {
                args.fast = match it.next().as_deref() {
                    Some("quick") => FastDepth::Quick,
                    Some("normal") => FastDepth::Normal,
                    Some("deep") => FastDepth::Deep,
                    _ => usage(),
                }
            }
            "--preset" => {
                args.preset = match it.next().as_deref() {
                    Some("economy") => Preset::ECONOMY,
                    Some("recommended") => Preset::RECOMMENDED,
                    Some("maximum") => Preset::MAXIMUM,
                    _ => usage(),
                }
            }
            "--deadline" => {
                args.deadline = it
                    .next()
                    .and_then(|n| n.parse().ok())
                    .unwrap_or_else(|| usage())
            }
            "--cut" => {
                args.cut = Some(
                    it.next()
                        .and_then(|n| n.parse().ok())
                        .unwrap_or_else(|| usage()),
                )
            }
            "--rx" => {
                args.rx = Some(
                    it.next()
                        .and_then(|n| n.parse().ok())
                        .unwrap_or_else(|| usage()),
                )
            }
            "--tx" => {
                args.tx = Some(
                    it.next()
                        .and_then(|n| n.parse().ok())
                        .unwrap_or_else(|| usage()),
                )
            }
            "--qso" => {
                let mut word = || {
                    let w = it.next().unwrap_or_else(|| usage());
                    if w == "-" { String::new() } else { w }
                };
                let (my_call, my_grid, dx_call, dx_grid) = (word(), word(), word(), word());
                let progress = match word().as_str() {
                    "calling" => QsoProgress::Calling,
                    "replying" => QsoProgress::Replying,
                    "report" => QsoProgress::Report,
                    "roger-report" => QsoProgress::RogerReport,
                    "rogers" => QsoProgress::Rogers,
                    "signoff" => QsoProgress::Signoff,
                    _ => usage(),
                };
                args.qso = Some(Qso {
                    my_call,
                    my_grid,
                    dx_call,
                    dx_grid,
                    progress,
                });
            }
            "--no-ap" => args.no_ap = true,
            "--cq-only" => args.cq_only = true,
            "--dx-search" => args.dx_search = true,
            "--agcc" => args.agcc = true,
            "--false" => args.no_signal = true,
            "--series" => args.series = true,
            "--jt9" => args.jt9 = Some(it.next().unwrap_or_else(|| usage()).into()),
            "--threads" => {
                args.threads = it
                    .next()
                    .and_then(|n| n.parse().ok())
                    .unwrap_or_else(|| usage())
            }
            "--csv" => args.csv = Some(it.next().unwrap_or_else(|| usage()).into()),
            "--times" => args.times = Some(it.next().unwrap_or_else(|| usage()).into()),
            "--diff" => args.diff = true,
            s if s.starts_with("--") => usage(),
            _ => args.inputs.push(a.into()),
        }
    }
    if args.inputs.is_empty() {
        usage();
    }
    args
}

/// Every `.wav` under `path`, sorted.
fn find_wavs(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            .map(|e| e.unwrap().path())
            .collect();
        entries.sort();
        for e in entries {
            find_wavs(&e, out);
        }
    } else if path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("wav"))
    {
        out.push(path.to_path_buf());
    }
}

/// The samples of a 12 kHz mono 16-bit file, or why it cannot be used.
fn load(path: &Path) -> Result<Vec<i16>, String> {
    let mut r = hound::WavReader::open(path).map_err(|e| e.to_string())?;
    let spec = r.spec();
    if spec.sample_rate != SAMPLE_RATE || spec.channels != 1 || spec.bits_per_sample != 16 {
        return Err(format!(
            "{} Hz, {} channel(s), {} bit: only {SAMPLE_RATE} Hz mono 16 bit is read",
            spec.sample_rate, spec.channels, spec.bits_per_sample
        ));
    }
    r.samples::<i16>()
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())
}

fn save(path: &Path, audio: &[i16]) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for &s in audio {
        w.write_sample(s).unwrap();
    }
    w.finalize().unwrap();
}

/// The recording played backwards. An FT8 or FT4 signal keeps its tones and its place in the
/// band, but its symbols, the sync arrays among them, come in the opposite order.
fn reversed(audio: &[i16]) -> Vec<i16> {
    audio.iter().rev().copied().collect()
}

/// The frequency [`mirrored`] turns the band around, Hz.
const MIRROR_HZ: f32 = 1600.0;

/// The recording with its band mirrored around 1600 Hz: what was at `f` is at `3200 - f`, for
/// 100 to 3100 Hz. A signal keeps its timing, but its tones come out in the opposite order.
fn mirrored(audio: &[i16]) -> Vec<i16> {
    use rustfft::FftPlanner;
    use rustfft::num_complex::Complex;

    let n = audio.len();
    let mut planner = FftPlanner::<f32>::new();
    let mut x: Vec<Complex<f32>> = audio.iter().map(|&s| Complex::new(s as f32, 0.0)).collect();
    planner.plan_fft_forward(n).process(&mut x);
    let bin = |hz: f32| (hz * n as f32 / SAMPLE_RATE as f32).round() as usize;
    let mut y = vec![Complex::new(0.0, 0.0); n];
    let (low, high, top) = (bin(100.0), bin(3100.0), bin(2.0 * MIRROR_HZ));
    for (k, &v) in x.iter().enumerate().take(high).skip(low) {
        // Mixing with 3200 Hz puts the conjugate of bin `k` at `3200 - k`; the bin at the
        // negative frequency keeps the signal real.
        let m = top - k;
        y[m] = v.conj();
        y[n - m] = v;
    }
    planner.plan_fft_inverse(n).process(&mut y);
    y.iter()
        .map(|c| (c.re / n as f32).round().clamp(-32_768.0, 32_767.0) as i16)
        .collect()
}

fn mirrored_and_reversed(audio: &[i16]) -> Vec<i16> {
    reversed(&mirrored(audio))
}

/// A recording made into one that holds no signal.
type Transform = fn(&[i16]) -> Vec<i16>;

/// What `--false` decodes in place of a recording.
const NO_SIGNAL: [(&str, Transform); 3] = [
    ("reversed", reversed),
    ("mirrored", mirrored),
    ("mirrored, reversed", mirrored_and_reversed),
];

/// Whether `message`, decoded in the version `what` of a recording (one of [`NO_SIGNAL`]), is a
/// message the recording itself holds, read where that version put the station that sent it.
/// `held` is what the recording has in that period, as the key of each text and its frequency.
fn read_from_its_version(
    mode: Mode,
    what: &str,
    message: &Message,
    held: &[(String, f32)],
) -> bool {
    if what == "reversed" {
        read_from_its_reversal(mode, message, held)
    } else {
        read_from_its_image(mode, message, held)
    }
}

/// The width of a signal and the spacing of its tones, Hz.
fn width_and_tone(mode: Mode) -> (f32, f32) {
    match mode {
        Mode::Ft8 => (50.0, 6.25),
        Mode::Ft4 => (83.3, 20.8),
    }
}

/// Whether `message`, decoded in a mirrored version of a recording, is a message the recording
/// itself holds, read from its image.
///
/// Mirroring moves a signal that lies from `f` to `f + width` to between `3200 - f - width`
/// and `3200 - f`, its timing kept and its tones in the opposite order. For a station within
/// a signal's width of 1600 Hz the image lies on the station's own place or beside it; where
/// it lies just below, the tone of the image is the nearer to the place the lower the tone
/// that was sent, so what leaks into the place rises and falls with the message. A decoder
/// that looks there for what the station sent a cycle earlier, laying that message against
/// the signal, finds it when the station sends it again. The message is in the recording, so
/// this is no false decode: 15 m of 2026-12-03 has one, of a station at 1602 Hz, 7 dB strong,
/// read at 1600 Hz and -8 dB, which is gone with the axis at 1595, 1590 or 1650 Hz.
///
/// A station that has moved since does the same to where it was: the decoder looks for its
/// message there, and the image of the station, sending it where it is now, may lie over that
/// place. One of its tones on one of the place's is enough, as that tone comes and goes with
/// the message. FT4 of 2026-12-03 has three, all found by the repeat: a station moved from 1530
/// to 1669 Hz, whose image reaches 1531 Hz, read at 1528 Hz; one from 1500 to 1718 Hz, read
/// at 1497 Hz; one from 2722 to 349 Hz, read at 2725 Hz.
fn read_from_its_image(mode: Mode, message: &Message, held: &[(String, f32)]) -> bool {
    let (width, tone) = width_and_tone(mode);
    let text = key(&message.text);
    held.iter().any(|(held, hz)| {
        *held == text
            // The decoder looked where the station is, and the image lies on that place or
            // within two tones of it;
            && (((hz - message.freq_hz).abs() <= 2.0 * tone
                && (2.0 * hz + width - 2.0 * MIRROR_HZ).abs() <= width + 2.0 * tone)
                // or it looked where the image is: a tone of it within a tone of one of the
                // place's. The image's tones lie from `3200 - hz` down, the place's from its
                // frequency up.
                || (-tone..=2.0 * width - tone).contains(&(2.0 * MIRROR_HZ - hz - message.freq_hz)))
    })
}

/// Whether `message`, decoded in the time-reversed version of a recording, is a message the
/// recording itself holds, read from its reversal where the station is.
///
/// Reversal leaves a station where it was, its sync arrays where they were and its data symbols
/// in the opposite order: symbol `k` where symbol `86 - k` was (`57 - k` in FT8). Laid against
/// its own message, the reversal agrees in each symbol that equals the one it swaps with. The
/// test FT4's repeat puts wants the message bits and the check bits to agree each on its own,
/// but as the message bits are the first half of the frame and the check bits the second, it
/// finds the same pairs from either end, and for some messages both agree together, well past
/// chance: a frame of `SV1EAG M1DBB IO94` in noise, reversed, gives the check bits 3.1 and the
/// message bits 3.9, where chance gives about 0 and the repeat asks for 3.75 and 2.0. The
/// message is in the recording, so this is no false decode: FT4 of 2026-12-03 has three, of two
/// stations, all found by the repeat.
fn read_from_its_reversal(mode: Mode, message: &Message, held: &[(String, f32)]) -> bool {
    let (_, tone) = width_and_tone(mode);
    let text = key(&message.text);
    held.iter()
        .any(|(held, hz)| *held == text && (hz - message.freq_hz).abs() <= tone)
}

/// What two decoders must agree on to have decoded the same message: the text, with a hashed
/// callsign reduced to `<>`. Whether `<...>` is shown as `<9A9A>` depends on which calls the
/// decoder had already heard in full, not on whether it decoded the signal.
fn key(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut hashed = false;
    for c in text.chars() {
        match c {
            '<' => {
                hashed = true;
                out.push_str("<>");
            }
            '>' => hashed = false,
            _ if !hashed => out.push(c),
            _ => {}
        }
    }
    out
}

/// One message a decoder found in one file.
struct Message {
    freq_hz: f32,
    dt_sec: f32,
    snr_db: f32,
    text: String,
    /// This project's decoder only: which phase found it.
    wave: Option<Wave>,
    /// What the decoder assumed about the message to arrive at it: the number printed after the
    /// text as `a1` or `a7`.
    apriori: Option<u8>,
    /// The `?` before that number: such a message fits the signal poorly.
    low_confidence: bool,
}

/// One decoder's result on one file.
struct FileResult {
    messages: Vec<Message>,
    seconds: f64,
    /// This project's decoder only: how long the fast phase took.
    fast_seconds: Option<f64>,
}

/// The number of the period a recording holds, from the time in its name
/// (`261203_072115.wav`): the index of the period in the day. FT4's names carry the time rounded
/// down to a second, 7 for 7.5.
fn period_of(path: &Path, mode: Mode) -> Option<i64> {
    let time = path.file_stem()?.to_str()?.rsplit('_').next()?;
    if time.len() != 6 || !time.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let field = |i: usize| time[i..i + 2].parse::<i64>().unwrap();
    let seconds = field(0) * 3600 + field(2) * 60 + field(4);
    Some(match mode {
        Mode::Ft8 => seconds / 15,
        Mode::Ft4 => (2 * seconds + 7) / 15,
    })
}

/// This project's decoder for the mode in hand.
enum Fts {
    Ft8(Session<Ft8>),
    Ft4(Session<Ft4>),
}

impl Fts {
    fn new(args: &Args) -> Self {
        fn session<P: fts_decode::Mode>(args: &Args) -> Session<P> {
            let mut session = Session::with_band(args.band);
            session.set_fast_depth(args.fast);
            session.set_preset(args.preset);
            session.set_rx_freq(args.rx);
            session.set_tx_freq(args.tx);
            if let Some(q) = &args.qso {
                session.set_qso(&q.my_call, &q.my_grid, &q.dx_call, &q.dx_grid, q.progress);
            }
            session.set_ap(!args.no_ap);
            session.set_cq_only(args.cq_only);
            session.set_dx_search(args.dx_search);
            session.set_agc_compensation(args.agcc);
            session
        }
        match args.mode {
            Mode::Ft8 => Fts::Ft8(session(args)),
            Mode::Ft4 => Fts::Ft4(session(args)),
        }
    }

    fn run(&mut self, period: i64, cut: Option<f64>, audio: &[i16]) -> FileResult {
        match self {
            Fts::Ft8(session) => run_fts(session, period, cut, audio),
            Fts::Ft4(session) => run_fts(session, period, cut, audio),
        }
    }
}

/// This project's decoder: the fast phase, then the background phase to its end.
fn run_fts<P: fts_decode::Mode>(
    session: &mut Session<P>,
    period: i64,
    cut: Option<f64>,
    audio: &[i16],
) -> FileResult {
    let t = Instant::now();
    let mut decodes = match cut {
        // As the engine stops it: the search `TAIL_TIME` before the deadline, the look in the
        // list at it.
        Some(seconds) => {
            let candidates = seconds - fts_decode::TAIL_TIME.as_secs_f64();
            session.decode_fast_in(
                period,
                audio,
                &|| t.elapsed().as_secs_f64() < candidates,
                &|| t.elapsed().as_secs_f64() < seconds,
            )
        }
        None => session.decode_fast(period, audio, &unlimited),
    };
    let fast_seconds = t.elapsed().as_secs_f64();
    session.decode_background(&unlimited, &mut |d| decodes.push(d));
    let seconds = t.elapsed().as_secs_f64();
    FileResult {
        messages: decodes
            .into_iter()
            .map(|d| Message {
                freq_hz: d.freq_hz,
                dt_sec: d.dt_sec,
                snr_db: d.snr_db,
                text: d.text,
                wave: Some(d.wave),
                apriori: d.apriori,
                low_confidence: d.low_confidence,
            })
            .collect(),
        seconds,
        fast_seconds: Some(fast_seconds),
    }
}

/// The reference decoder in its file mode, about to be given its files. It runs in a scratch
/// directory: it writes `decoded.txt`, `timer.out` and FFTW wisdom where it runs. `multithread`
/// selects its multithreaded FT8 decoder.
fn jt9_command(args: &Args, scratch: &Path, multithread: bool) -> Command {
    let jt9 = args.jt9.as_ref().unwrap();
    let mut cmd = Command::new(jt9);
    cmd.current_dir(scratch)
        .arg(match args.mode {
            Mode::Ft8 => "-8",
            Mode::Ft4 => "-5",
        })
        .args([
            "-d",
            "3",
            "-L",
            &args.band.0.to_string(),
            "-H",
            &args.band.1.to_string(),
        ]);
    if multithread {
        cmd.arg("-M").arg("-N").arg(args.threads.to_string());
    }
    cmd
}

/// What the reference decoder printed, with its files run, and how long it took.
fn jt9_output(args: &Args, mut cmd: Command) -> (String, f64) {
    let t = Instant::now();
    let out = cmd
        .output()
        .unwrap_or_else(|e| panic!("{}: {e}", args.jt9.as_ref().unwrap().display()));
    let seconds = t.elapsed().as_secs_f64();
    (String::from_utf8_lossy(&out.stdout).into_owned(), seconds)
}

/// The messages among the lines the reference decoder printed for one file, each text once.
fn jt9_messages(lines: &str) -> Vec<Message> {
    let mut messages: Vec<Message> = Vec::new();
    for line in lines.lines() {
        if let Some(m) = parse_jt9_line(line)
            && !messages.iter().any(|o| o.text == m.text)
        {
            messages.push(m);
        }
    }
    messages
}

/// The reference decoder on one file.
fn run_jt9(args: &Args, scratch: &Path, multithread: bool, wav: &Path) -> FileResult {
    let mut cmd = jt9_command(args, scratch, multithread);
    cmd.arg(wav);
    let (stdout, seconds) = jt9_output(args, cmd);
    FileResult {
        messages: jt9_messages(&stdout),
        seconds,
        fast_seconds: None,
    }
}

/// The reference decoder on a series of files in one process, where it keeps from one file to
/// the next what it keeps from one period to the next on the air. It prints `<DecodeFinished>`
/// after each file. The time is the mean of the run.
fn run_jt9_series(
    args: &Args,
    scratch: &Path,
    multithread: bool,
    wavs: &[PathBuf],
) -> Vec<FileResult> {
    let mut cmd = jt9_command(args, scratch, multithread);
    cmd.args(wavs);
    let (stdout, seconds) = jt9_output(args, cmd);
    let files: Vec<FileResult> = stdout
        .split("<DecodeFinished>")
        .take(wavs.len())
        .map(|lines| FileResult {
            messages: jt9_messages(lines),
            seconds: seconds / wavs.len() as f64,
            fast_seconds: None,
        })
        .collect();
    assert!(
        stdout.matches("<DecodeFinished>").count() == wavs.len(),
        "jt9 did not finish every one of {} files",
        wavs.len()
    );
    files
}

/// `110115  11  0.9 1234 ~  GJ0KYZ RK9AX MO05                     a1`: time, SNR, DT, frequency,
/// a mode marker (`~` FT8, `+` FT4), the message in a 37-character field, then the AP marker.
fn parse_jt9_line(line: &str) -> Option<Message> {
    let (head, tail) = line
        .split_once(" ~  ")
        .or_else(|| line.split_once(" +  "))?;
    let mut f = head.split_whitespace();
    let _time = f.next()?;
    let snr_db = f.next()?.parse().ok()?;
    let dt_sec = f.next()?.parse().ok()?;
    let freq_hz = f.next()?.parse().ok()?;
    let text: String = tail.chars().take(37).collect();
    let marker: String = tail.chars().skip(37).collect();
    // A low-confidence decode has `?` at the end of the field.
    let text = text.trim();
    let marked = text.strip_suffix('?').filter(|t| t.ends_with(' '));
    let text = marked.map_or(text, str::trim);
    Some(Message {
        freq_hz,
        dt_sec,
        snr_db,
        text: text.to_string(),
        wave: None,
        apriori: marker.trim().strip_prefix('a').and_then(|n| n.parse().ok()),
        low_confidence: marked.is_some(),
    })
}

/// What the decoders found: `results[engine][period]`, the periods as `names` has them.
struct Found {
    names: Vec<String>,
    results: Vec<Vec<FileResult>>,
    /// How many recordings the periods were made from.
    recordings: usize,
}

/// Every recording on its own, or the versions of it that hold no signal: a new session of this
/// project's decoder and a new process of the reference decoder for each, with nothing
/// remembered from one to the next.
fn each_alone(args: &Args, wavs: &[PathBuf], engines: &[String], scratch: &Path) -> Found {
    let mut names: Vec<String> = Vec::new();
    let mut results: Vec<Vec<FileResult>> = engines.iter().map(|_| Vec::new()).collect();
    let mut recordings = 0;
    for wav in wavs {
        let recorded = match load(wav) {
            Ok(a) => a,
            Err(why) => {
                eprintln!("skipped {}: {why}", wav.display());
                continue;
            }
        };
        recordings += 1;
        // The periods to decode: the recording, or the versions of it that hold no signal. The
        // reference decoder reads a file, so those are written out for it.
        let mut periods: Vec<(String, Vec<i16>, PathBuf)> = Vec::new();
        if args.no_signal {
            for (what, make) in NO_SIGNAL {
                let name = format!("{} [{what}]", wav.display());
                periods.push((name, make(&recorded), scratch.join("no-signal.wav")));
            }
        } else {
            let path = std::fs::canonicalize(wav).unwrap();
            periods.push((wav.display().to_string(), recorded, path));
        }
        for (name, audio, path) in periods {
            names.push(name);
            if args.no_signal && args.jt9.is_some() {
                save(&path, &audio);
            }
            for (e, engine) in engines.iter().enumerate() {
                results[e].push(match engine.as_str() {
                    "fts" => Fts::new(args).run(0, args.cut, &audio),
                    "jt9" => run_jt9(args, scratch, false, &path),
                    _ => run_jt9(args, scratch, true, &path),
                });
            }
        }
    }
    Found {
        names,
        results,
        recordings,
    }
}

/// The recordings that can be read, each with the number of its period: from the time in its
/// name, or, when no name carries one (`test_01.wav`), from its place in the order given.
fn series_of(args: &Args, wavs: &[PathBuf]) -> Vec<(PathBuf, i64, Vec<i16>)> {
    let timed: Vec<Option<i64>> = wavs.iter().map(|w| period_of(w, args.mode)).collect();
    let in_order = timed.iter().all(Option::is_none);
    let mut series = Vec::new();
    for (place, (wav, time)) in wavs.iter().zip(timed).enumerate() {
        let period = match time {
            Some(period) => period,
            None if in_order => place as i64,
            None => {
                eprintln!(
                    "{}: --series takes the period from the time in the name, as in 261203_072115.wav, and the other names have one",
                    wav.display()
                );
                std::process::exit(2);
            }
        };
        match load(wav) {
            Ok(audio) => series.push((wav.clone(), period, audio)),
            Err(why) => eprintln!("skipped {}: {why}", wav.display()),
        }
    }
    series
}

/// The recordings as the periods of one receiver, in the order given: one session of this
/// project's decoder and one process of the reference decoder for all of them.
fn in_series(args: &Args, wavs: &[PathBuf], engines: &[String], scratch: &Path) -> Found {
    let series = series_of(args, wavs);
    let mut fts = Fts::new(args);
    let mut results = vec![
        series
            .iter()
            .map(|(_, period, audio)| fts.run(*period, args.cut, audio))
            .collect::<Vec<_>>(),
    ];
    let paths: Vec<PathBuf> = series
        .iter()
        .map(|(wav, ..)| std::fs::canonicalize(wav).unwrap())
        .collect();
    for engine in &engines[1..] {
        results.push(run_jt9_series(args, scratch, engine != "jt9", &paths));
    }
    Found {
        names: series
            .iter()
            .map(|(wav, ..)| wav.display().to_string())
            .collect(),
        results,
        recordings: series.len(),
    }
}

/// What this project's decoder makes up from what it remembers. The series is decoded six
/// times, each time with every second period of either sequence replaced by one of its versions
/// that hold no signal: the session comes to such a period remembering what the stations sent
/// one cycle earlier, and none of them is there.
///
/// One thing is not made up and is not counted: a message the recording itself holds, read
/// where a version put the station that sent it, from its image or its reversal
/// ([`read_from_its_version`]). Each such decode is named on the standard error.
///
/// The six passes run side by side, so the times are not those of a free machine.
fn no_signal_in_series(args: &Args, wavs: &[PathBuf]) -> Found {
    let series = series_of(args, wavs);
    let passes: Vec<(i64, usize)> = (0..2)
        .flat_map(|phase| (0..NO_SIGNAL.len()).map(move |version| (phase, version)))
        .collect();
    let (series, passes) = (&series, &passes);
    // found[pass]: the periods without a signal in that pass and the ones decoded as they were
    // recorded, each as (place in the series, result).
    type Periods = Vec<(usize, FileResult)>;
    let found: Vec<(Periods, Periods)> = std::thread::scope(|scope| {
        let workers: Vec<_> = passes
            .iter()
            .map(|&(phase, version)| {
                scope.spawn(move || {
                    let mut fts = Fts::new(args);
                    let (mut out, mut held) = (Vec::new(), Vec::new());
                    for (place, (_, period, recorded)) in series.iter().enumerate() {
                        if (period / 2) % 2 == phase {
                            let audio = NO_SIGNAL[version].1(recorded);
                            out.push((place, fts.run(*period, args.cut, &audio)));
                        } else {
                            held.push((place, fts.run(*period, args.cut, recorded)));
                        }
                    }
                    (out, held)
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().unwrap()).collect()
    });
    // What each recording itself holds: the passes that did not replace it decoded it.
    let mut held: Vec<Vec<(String, f32)>> = vec![Vec::new(); series.len()];
    let mut all: Vec<(usize, usize, FileResult)> = Vec::new();
    for (&(_, version), (periods, recorded)) in passes.iter().zip(found) {
        for (place, result) in periods {
            all.push((place, version, result));
        }
        for (place, result) in recorded {
            held[place].extend(result.messages.iter().map(|m| (key(&m.text), m.freq_hz)));
        }
    }
    all.sort_by_key(|&(place, version, _)| (place, version));
    let (mut names, mut own) = (Vec::new(), Vec::new());
    for (place, version, mut result) in all {
        let what = NO_SIGNAL[version].0;
        let name = format!("{} [{what}]", series[place].0.display());
        result.messages.retain(|m| {
            let read = read_from_its_version(args.mode, what, m, &held[place]);
            if read {
                eprintln!(
                    "not counted, in the recording and read where this version put it: {name}\t{:.0} Hz\t{:.0} dB\t{}",
                    m.freq_hz, m.snr_db, m.text
                );
            }
            !read
        });
        names.push(name);
        own.push(result);
    }
    Found {
        names,
        results: vec![own],
        recordings: series.len(),
    }
}

/// `a7`, or nothing.
fn marker(apriori: Option<u8>) -> String {
    apriori.map_or(String::new(), |n| format!("a{n}"))
}

fn main() {
    let args = parse_args();
    let mut wavs = Vec::new();
    for i in &args.inputs {
        find_wavs(i, &mut wavs);
    }

    let mut engines = vec!["fts".to_string()];
    if args.series && args.no_signal {
        if args.jt9.is_some() {
            eprintln!("--series --false runs this project's decoder alone");
        }
    } else if args.jt9.is_some() {
        engines.push("jt9".into());
        if args.mode == Mode::Ft8 {
            engines.push(format!("jt9-mt{}", args.threads));
        }
    }
    let scratch = std::env::temp_dir().join(format!("decode-bench-{}", std::process::id()));
    if engines.len() > 1 {
        std::fs::create_dir_all(&scratch).unwrap();
    }
    let Found {
        names,
        results,
        recordings,
    } = match (args.series, args.no_signal) {
        (false, _) => each_alone(&args, &wavs, &engines, &scratch),
        (true, false) => in_series(&args, &wavs, &engines, &scratch),
        (true, true) => no_signal_in_series(&args, &wavs),
    };
    if engines.len() > 1 {
        let _ = std::fs::remove_dir_all(&scratch);
    }

    if let Some(path) = &args.csv {
        let mut csv = String::from("engine,file,freq_hz,dt_s,snr_db,message,wave,ap,low\n");
        for (e, engine) in engines.iter().enumerate() {
            for (f, name) in names.iter().enumerate() {
                for m in &results[e][f].messages {
                    writeln!(
                        csv,
                        "{engine},\"{name}\",{:.1},{:.2},{:.0},\"{}\",{},{},{}",
                        m.freq_hz,
                        m.dt_sec,
                        m.snr_db,
                        m.text,
                        match m.wave {
                            Some(Wave::Fast) => "fast",
                            Some(Wave::Background) => "background",
                            None => "",
                        },
                        marker(m.apriori),
                        if m.low_confidence { "?" } else { "" }
                    )
                    .unwrap();
                }
            }
        }
        std::fs::write(path, csv).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }

    if let Some(path) = &args.times {
        let mut csv = String::from("engine,file,messages,seconds,fast_messages,fast_seconds\n");
        for (e, engine) in engines.iter().enumerate() {
            for (f, name) in names.iter().enumerate() {
                let r = &results[e][f];
                write!(
                    csv,
                    "{engine},\"{name}\",{},{:.3}",
                    r.messages.len(),
                    r.seconds
                )
                .unwrap();
                match r.fast_seconds {
                    Some(s) => {
                        let fast = r.messages.iter().filter(|m| m.wave == Some(Wave::Fast));
                        writeln!(csv, ",{},{s:.3}", fast.count()).unwrap();
                    }
                    None => writeln!(csv, ",,").unwrap(),
                }
            }
        }
        std::fs::write(path, csv).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }

    // (period index, message key) pairs per engine.
    let sets: Vec<BTreeSet<(usize, String)>> = results
        .iter()
        .map(|per_file| {
            per_file
                .iter()
                .enumerate()
                .flat_map(|(f, r)| r.messages.iter().map(move |m| (f, key(&m.text))))
                .collect()
        })
        .collect();
    let reference = engines.iter().position(|e| e == "jt9");
    let periods = names.len().max(1) as f64;

    if args.no_signal {
        println!(
            "{} periods without a signal, from {recordings} recordings: every message is a false decode",
            names.len()
        );
    } else {
        println!("{} files", names.len());
    }
    if args.series {
        println!("the recordings are one series: what a decoder remembers, it remembers");
    }
    println!(
        "{:<10} {:>9} {:>9} {:>9} {:>9} {:>9} {:>8} {:>9} {:>8}",
        "decoder",
        "fast msgs",
        "messages",
        "shared",
        "only own",
        "missed",
        "fast s",
        "s / file",
        "in time"
    );
    let mut slowest_fast = 0f64;
    for (e, engine) in engines.iter().enumerate() {
        let per_file = results[e].iter().map(|r| r.seconds).sum::<f64>() / periods;
        // The fast phase: its messages, its mean time, and the periods it was done in time.
        let fast: Vec<f64> = results[e].iter().filter_map(|r| r.fast_seconds).collect();
        let (fast_msgs, fast_s, in_time) = if fast.is_empty() {
            ("-".to_string(), "-".to_string(), "-".to_string())
        } else {
            let msgs: usize = results[e]
                .iter()
                .map(|r| {
                    r.messages
                        .iter()
                        .filter(|m| m.wave == Some(Wave::Fast))
                        .count()
                })
                .sum();
            slowest_fast = fast.iter().copied().fold(slowest_fast, f64::max);
            let within = fast.iter().filter(|&&s| s <= args.deadline).count();
            (
                msgs.to_string(),
                format!("{:.2}", fast.iter().sum::<f64>() / periods),
                format!("{:.0} %", 100.0 * within as f64 / periods),
            )
        };
        let against = |f: &dyn Fn(usize) -> usize| match reference {
            Some(r) => f(r).to_string(),
            None => "-".to_string(),
        };
        println!(
            "{:<10} {:>9} {:>9} {:>9} {:>9} {:>9} {:>8} {:>9.2} {:>8}",
            engine,
            fast_msgs,
            sets[e].len(),
            against(&|r| sets[e].intersection(&sets[r]).count()),
            against(&|r| sets[e].difference(&sets[r]).count()),
            against(&|r| sets[r].difference(&sets[e]).count()),
            fast_s,
            per_file,
            in_time
        );
    }
    let cut = args
        .cut
        .map_or(String::new(), |s| format!(", stopped after {s} s"));
    println!(
        "fts: fast phase {}{cut}, slowest {slowest_fast:.2} s; in time: periods whose fast phase took no more than {} s; preset {}",
        match args.fast {
            FastDepth::Quick => "quick",
            FastDepth::Normal => "normal",
            FastDepth::Deep => "deep",
        },
        args.deadline,
        if args.preset == Preset::ECONOMY {
            "economy"
        } else if args.preset == Preset::RECOMMENDED {
            "recommended"
        } else {
            "maximum"
        }
    );
    if args.series && args.no_signal {
        println!("six passes ran side by side: the times are not those of a free machine");
    }
    if reference.is_some() {
        println!("shared, only own and missed are against jt9");
    }
    // How many messages each decoder arrived at with something assumed about them, and how many
    // of those it marked `?`.
    for (e, engine) in engines.iter().enumerate() {
        let mut assumed = std::collections::BTreeMap::<u8, (usize, usize)>::new();
        for m in results[e].iter().flat_map(|r| &r.messages) {
            if let Some(n) = m.apriori {
                let (all, marked) = assumed.entry(n).or_default();
                *all += 1;
                *marked += usize::from(m.low_confidence);
            }
        }
        if !assumed.is_empty() {
            let counts: Vec<String> = assumed
                .iter()
                .map(|(n, (all, marked))| match marked {
                    0 => format!("a{n} {all}"),
                    _ => format!("a{n} {all} ({marked} ?)"),
                })
                .collect();
            println!("{engine}: {}", counts.join(", "));
        }
    }

    if args.no_signal {
        for (e, engine) in engines.iter().enumerate() {
            println!("\n{engine} decoded:");
            for (f, name) in names.iter().enumerate() {
                for m in &results[e][f].messages {
                    println!(
                        "  {name}\t{:.0} Hz\t{:.0} dB\t{}\t{}{}",
                        m.freq_hz,
                        m.snr_db,
                        m.text,
                        if m.low_confidence { "? " } else { "" },
                        marker(m.apriori)
                    );
                }
            }
        }
    } else if args.diff
        && let Some(r) = reference
    {
        for (e, engine) in engines.iter().enumerate() {
            if e == r {
                continue;
            }
            println!("\n{engine} decoded, jt9 did not:");
            for (f, text) in sets[e].difference(&sets[r]) {
                println!("  {}\t{text}", names[*f]);
            }
            println!("jt9 decoded, {engine} did not:");
            for (f, text) in sets[r].difference(&sets[e]) {
                println!("  {}\t{text}", names[*f]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // `fts-core` is here for the examples, and Cargo gives it to these tests too. Cargo 1.100
    // counts the tests of a binary with its normal build (`dep_kind_of` in its
    // `compiler/unused_deps.rs`), finds no use of the crate there and calls the dependency
    // unused (`cargo::unused_dependencies`), which the gate takes for an error. This is the use.
    use fts_core as _;

    #[test]
    fn an_ft8_line_is_read() {
        let d = parse_jt9_line("110115  11  0.9 1234 ~  GJ0KYZ RK9AX MO05                       ")
            .unwrap();
        assert_eq!(d.text, "GJ0KYZ RK9AX MO05");
        assert_eq!((d.snr_db, d.dt_sec, d.freq_hz), (11.0, 0.9, 1234.0));
    }

    #[test]
    fn the_ap_marker_is_not_part_of_the_message() {
        let d = parse_jt9_line("000000  -5  0.6 1481 ~  CQ DO6AZ JO50                         a1")
            .unwrap();
        assert_eq!(d.text, "CQ DO6AZ JO50");
        assert_eq!(d.apriori, Some(1));
        let d = parse_jt9_line("072315 -22  0.2  333 ~  CQ US3EW KN78                         a7")
            .unwrap();
        assert_eq!((d.apriori, d.low_confidence), (Some(7), false));
        let d = parse_jt9_line("000000 -20  0.1 1591 ~  CQ F4GWY JN25                       ? a1")
            .unwrap();
        assert_eq!(d.text, "CQ F4GWY JN25");
        assert_eq!((d.apriori, d.low_confidence), (Some(1), true));
        let d = parse_jt9_line("110115  11  0.9 1234 ~  GJ0KYZ RK9AX MO05                       ")
            .unwrap();
        assert_eq!(d.apriori, None);
    }

    #[test]
    fn the_period_is_numbered_from_the_time_in_the_name() {
        let ft8 = |name: &str| period_of(Path::new(name), Mode::Ft8);
        assert_eq!(ft8("save/261203_072115.wav"), Some(1765));
        assert_eq!(ft8("save/261203_072130.wav"), Some(1766));
        assert_eq!(ft8("20m_busy/test_01.wav"), None);
        assert_eq!(ft8("websdr_test1.wav"), None);
        // FT4's names round 7.5 s down to 7.
        let ft4 = |name: &str| period_of(Path::new(name), Mode::Ft4);
        assert_eq!(ft4("261203_085200.wav"), Some(4256));
        assert_eq!(ft4("261203_085207.wav"), Some(4257));
        assert_eq!(ft4("261203_085215.wav"), Some(4258));
        assert_eq!(ft4("261203_085222.wav"), Some(4259));
    }

    #[test]
    fn an_ft4_line_is_read() {
        let d = parse_jt9_line("000002 -13 -0.3 2560 +  CQ RU W0FRC DM79                        ")
            .unwrap();
        assert_eq!(d.text, "CQ RU W0FRC DM79");
        assert_eq!(d.dt_sec, -0.3);
    }

    #[test]
    fn the_low_confidence_marker_is_not_part_of_the_message() {
        let d = parse_jt9_line("000000 -21  0.3  590 ~  CQ IZ8IQO JM89                      ?  ")
            .unwrap();
        assert_eq!(d.text, "CQ IZ8IQO JM89");
    }

    #[test]
    fn a_hashed_call_compares_equal_resolved_or_not() {
        assert_eq!(key("<...> F6DEO/QRP"), key("<9A9A> F6DEO/QRP"));
        assert_ne!(key("<...> F6DEO/QRP"), key("9A9A F6DEO/QRP"));
        assert_eq!(key("CQ UR3PKI KN29"), "CQ UR3PKI KN29");
    }

    #[test]
    fn other_lines_are_not_messages() {
        assert!(parse_jt9_line("<DecodeFinished>   0  30        0").is_none());
    }

    /// How much of `audio` is a tone at `hz`.
    fn power_at(audio: &[i16], hz: f32) -> f32 {
        let w = std::f32::consts::TAU * hz / SAMPLE_RATE as f32;
        let (mut re, mut im) = (0f32, 0f32);
        for (i, &s) in audio.iter().enumerate() {
            re += s as f32 * (w * i as f32).cos();
            im += s as f32 * (w * i as f32).sin();
        }
        (re * re + im * im).sqrt() / audio.len() as f32
    }

    fn tone(hz: f32) -> Vec<i16> {
        let w = std::f32::consts::TAU * hz / SAMPLE_RATE as f32;
        (0..SAMPLE_RATE as usize)
            .map(|i| (10_000.0 * (w * i as f32).sin()) as i16)
            .collect()
    }

    #[test]
    fn mirroring_moves_a_tone_to_the_other_side_of_1600_hz() {
        let out = mirrored(&tone(1000.0));
        assert!(
            power_at(&out, 2200.0) > 4000.0,
            "{}",
            power_at(&out, 2200.0)
        );
        assert!(power_at(&out, 1000.0) < 50.0, "{}", power_at(&out, 1000.0));
    }

    #[test]
    fn a_message_of_the_recording_read_from_its_image_is_told_apart() {
        let decode = |text: &str, freq_hz: f32| Message {
            freq_hz,
            dt_sec: 0.1,
            snr_db: -8.0,
            text: text.into(),
            wave: None,
            apriori: Some(7),
            low_confidence: false,
        };
        let held = [
            ("K1ABC W9XYZ EN37".to_string(), 1602.1),
            ("CQ <> FN42".to_string(), 1560.0),
            ("K1ABC JA1ABC PM95".to_string(), 1700.0),
        ];
        let image = |text: &str, hz: f32| read_from_its_image(Mode::Ft8, &decode(text, hz), &held);
        // The station is at 1602 Hz, its image from 1548 to 1598 Hz: just below its place.
        assert!(image("K1ABC W9XYZ EN37", 1600.0));
        // On its own place, and with a hashed callsign shown in full.
        assert!(image("CQ <PJ4/K1ABC> FN42", 1561.0));
        // Another message at that place is a false decode like any other,
        assert!(!image("K1ABC W9XYZ -10", 1600.0));
        // and so is the same message away from where the recording has it,
        assert!(!image("K1ABC W9XYZ EN37", 1640.0));
        // or where the image lies far from the station: here from 1450 to 1500 Hz.
        assert!(!image("K1ABC JA1ABC PM95", 1700.0));
        // FT4's signal is wider: one at 1530 Hz has its image from 1587 to 1670 Hz, over its
        // upper third, where FT8's, from 1620 to 1670 Hz, is far from the signal.
        let held = [("K1ABC W9XYZ EN37".to_string(), 1530.0)];
        assert!(read_from_its_image(
            Mode::Ft4,
            &decode("K1ABC W9XYZ EN37", 1530.0),
            &held
        ));
        assert!(!read_from_its_image(
            Mode::Ft8,
            &decode("K1ABC W9XYZ EN37", 1530.0),
            &held
        ));
    }

    #[test]
    fn a_message_of_the_recording_read_where_its_version_put_it_is_told_apart() {
        let decode = |text: &str, freq_hz: f32| Message {
            freq_hz,
            dt_sec: 0.0,
            snr_db: 0.0,
            text: text.into(),
            wave: None,
            apriori: Some(7),
            low_confidence: false,
        };
        // A station of FT4 now at 1669 Hz: mirrored, its tones lie from 1468.5 to 1531 Hz.
        let held = [("TO9W F5OHS JN19".to_string(), 1669.0)];
        let read = |what: &str, text: &str, hz: f32| {
            read_from_its_version(Mode::Ft4, what, &decode(text, hz), &held)
        };
        // Its message read where it was a cycle earlier, the image's top tone on the place's
        // lowest, and the same in the version that is reversed too;
        assert!(read("mirrored", "TO9W F5OHS JN19", 1528.0));
        assert!(read("mirrored, reversed", "TO9W F5OHS JN19", 1528.0));
        // with the image's lowest tone a tone above the place's top one, or a tone below it,
        assert!(read("mirrored", "TO9W F5OHS JN19", 1386.0));
        assert!(read("mirrored", "TO9W F5OHS JN19", 1551.0));
        // but not further off,
        assert!(!read("mirrored", "TO9W F5OHS JN19", 1380.0));
        assert!(!read("mirrored", "TO9W F5OHS JN19", 1560.0));
        // nor where the station is now, its image far from it.
        assert!(!read("mirrored", "TO9W F5OHS JN19", 1669.0));
        // Reversed, the station is where it was, and its message is read there,
        assert!(read("reversed", "TO9W F5OHS JN19", 1670.0));
        // and nowhere else;
        assert!(!read("reversed", "TO9W F5OHS JN19", 1528.0));
        assert!(!read("reversed", "TO9W F5OHS JN19", 1700.0));
        // another message at that place is a false decode like any other.
        assert!(!read("reversed", "TO9W F5OHS R-10", 1670.0));
        assert!(!read("mirrored", "TO9W F5OHS R-10", 1528.0));
    }

    #[test]
    fn mirroring_drops_what_is_outside_the_band() {
        // What is left of a tone of 10 000 is the rounding of a single-precision transform.
        let out = mirrored(&tone(4000.0));
        assert!(out.iter().all(|s| s.abs() < 10), "{:?}", &out[..8]);
    }

    #[test]
    fn reversing_keeps_a_tone_where_it_was() {
        let audio = tone(1000.0);
        let out = reversed(&audio);
        assert_eq!(out[0], *audio.last().unwrap());
        assert!(power_at(&out, 1000.0) > 4000.0);
    }
}
