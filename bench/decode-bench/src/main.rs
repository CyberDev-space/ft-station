// SPDX-License-Identifier: GPL-3.0-only
//! Compares decoders on recorded periods: this project's, and WSJT-X's `jt9` in its file mode.
//!
//! ```text
//! decode-bench [--mode ft8|ft4] [--band LOW HIGH] [--fast quick|normal|deep] [--deadline SECONDS]
//!              [--cut SECONDS] [--false] [--jt9 PATH] [--threads N] [--csv FILE] [--times FILE]
//!              [--diff] DIR_OR_WAV...
//! ```
//!
//! For every 12 kHz WAV file found it prints, per decoder, how many distinct messages were
//! decoded and how long it took, then a summary against `jt9` (when `--jt9` is given) or alone.
//! For this project's decoder it also says what the fast phase alone found, how long that took
//! and in how many periods it was done within `--deadline` (1 s unless given); `--fast` sets the
//! depth of the fast phase. `--cut` stops the fast phase after that many seconds, as a station
//! on the air does when the deadline comes: what the phase had not found by then is left to the
//! background.
//!
//! `--band` is the audio band every decoder searches, in Hz: 200 to 3000 unless given.
//!
//! `--false` counts false decodes. Instead of each recording it decodes three versions of it
//! that hold no signal: reversed in time, mirrored in frequency, and both. The band is as busy
//! as it was, but nothing in it is a valid transmission, so every message is a false one.
//!
//! `--csv` writes one line per decoder, file and message; `--times` one line per decoder and file,
//! with the number of messages and the seconds it took. `--diff` lists the messages only one
//! side decoded. Two decodes are the same message when their texts agree apart from how a hashed
//! callsign is shown (`<...>` or `<9A9A>`).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use fts_decode::{DEFAULT_BAND, FastDepth, Ft4, Ft8, SAMPLE_RATE, Session, Wave, unlimited};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Ft8,
    Ft4,
}

struct Args {
    mode: Mode,
    band: (f32, f32),
    fast: FastDepth,
    deadline: f64,
    cut: Option<f64>,
    no_signal: bool,
    jt9: Option<PathBuf>,
    threads: u32,
    csv: Option<PathBuf>,
    times: Option<PathBuf>,
    diff: bool,
    inputs: Vec<PathBuf>,
}

fn usage() -> ! {
    eprintln!(
        "usage: decode-bench [--mode ft8|ft4] [--band LOW HIGH] [--fast quick|normal|deep] [--deadline SECONDS] [--cut SECONDS] [--false] [--jt9 PATH] [--threads N] [--csv FILE] [--times FILE] [--diff] DIR_OR_WAV..."
    );
    std::process::exit(2);
}

fn parse_args() -> Args {
    let mut args = Args {
        mode: Mode::Ft8,
        band: DEFAULT_BAND,
        fast: FastDepth::default(),
        deadline: 1.0,
        cut: None,
        no_signal: false,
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
            "--false" => args.no_signal = true,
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
    let (low, high, top) = (bin(100.0), bin(3100.0), bin(3200.0));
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
}

/// One decoder's result on one file.
struct FileResult {
    messages: Vec<Message>,
    seconds: f64,
    /// This project's decoder only: how long the fast phase took.
    fast_seconds: Option<f64>,
}

/// This project's decoder: the fast phase, then the background phase to its end.
///
/// A new session per file, as `jt9` run once per file starts fresh each time: single periods are
/// compared, with nothing remembered from one to the next. That is a choice: some of the
/// recordings are consecutive periods of one receiver.
fn run_fts<P: fts_decode::Mode>(
    band: (f32, f32),
    fast: FastDepth,
    cut: Option<f64>,
    audio: &[i16],
) -> FileResult {
    let mut session = Session::<P>::with_band(band);
    session.set_fast_depth(fast);
    let t = Instant::now();
    let mut decodes = match cut {
        Some(seconds) => session.decode_fast(audio, &|| t.elapsed().as_secs_f64() < seconds),
        None => session.decode_fast(audio, &unlimited),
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
            })
            .collect(),
        seconds,
        fast_seconds: Some(fast_seconds),
    }
}

/// `jt9` in its file mode, in a scratch directory (it writes `decoded.txt`, `timer.out` and FFTW
/// wisdom where it runs). `multithread` selects WSJT-X 3's multithreaded FT8 decoder.
fn run_jt9(
    jt9: &Path,
    scratch: &Path,
    mode: Mode,
    band: (f32, f32),
    multithread: Option<u32>,
    wav: &Path,
) -> FileResult {
    let mut cmd = Command::new(jt9);
    cmd.current_dir(scratch)
        .arg(match mode {
            Mode::Ft8 => "-8",
            Mode::Ft4 => "-5",
        })
        .args([
            "-d",
            "3",
            "-L",
            &band.0.to_string(),
            "-H",
            &band.1.to_string(),
        ]);
    if let Some(n) = multithread {
        cmd.arg("-M").arg("-N").arg(n.to_string());
    }
    let t = Instant::now();
    let out = cmd
        .arg(wav)
        .output()
        .unwrap_or_else(|e| panic!("{}: {e}", jt9.display()));
    let seconds = t.elapsed().as_secs_f64();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut messages: Vec<Message> = Vec::new();
    for line in stdout.lines() {
        if let Some(m) = parse_jt9_line(line)
            && !messages.iter().any(|o| o.text == m.text)
        {
            messages.push(m);
        }
    }
    FileResult {
        messages,
        seconds,
        fast_seconds: None,
    }
}

/// `110115  11  0.9 1234 ~  GJ0KYZ RK9AX MO05                     a1`: time, SNR, DT, frequency,
/// a mode marker (`~` FT8, `+` FT4), the message in a 37-character field, then AP markers.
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
    // The multithreaded decoder marks a low-confidence decode with `?` at the end of the field.
    let text = text.trim();
    let text = text
        .strip_suffix('?')
        .filter(|t| t.ends_with(' '))
        .map_or(text, str::trim);
    Some(Message {
        freq_hz,
        dt_sec,
        snr_db,
        text: text.to_string(),
        wave: None,
    })
}

fn main() {
    let args = parse_args();
    let mut wavs = Vec::new();
    for i in &args.inputs {
        find_wavs(i, &mut wavs);
    }

    let mut engines = vec!["fts".to_string()];
    if args.jt9.is_some() {
        engines.push("jt9".into());
        if args.mode == Mode::Ft8 {
            engines.push(format!("jt9-mt{}", args.threads));
        }
    }
    let scratch = std::env::temp_dir().join(format!("decode-bench-{}", std::process::id()));
    if args.jt9.is_some() {
        std::fs::create_dir_all(&scratch).unwrap();
    }

    // results[engine][period]
    let mut names: Vec<String> = Vec::new();
    let mut results: Vec<Vec<FileResult>> = engines.iter().map(|_| Vec::new()).collect();
    let mut recordings = 0;
    for wav in &wavs {
        let recorded = match load(wav) {
            Ok(a) => a,
            Err(why) => {
                eprintln!("skipped {}: {why}", wav.display());
                continue;
            }
        };
        recordings += 1;
        // The periods to decode: the recording, or the versions of it that hold no signal. `jt9`
        // reads a file, so those are written out for it.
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
                let r = match engine.as_str() {
                    "fts" => match args.mode {
                        Mode::Ft8 => run_fts::<Ft8>(args.band, args.fast, args.cut, &audio),
                        Mode::Ft4 => run_fts::<Ft4>(args.band, args.fast, args.cut, &audio),
                    },
                    "jt9" => run_jt9(
                        args.jt9.as_ref().unwrap(),
                        &scratch,
                        args.mode,
                        args.band,
                        None,
                        &path,
                    ),
                    _ => run_jt9(
                        args.jt9.as_ref().unwrap(),
                        &scratch,
                        args.mode,
                        args.band,
                        Some(args.threads),
                        &path,
                    ),
                };
                results[e].push(r);
            }
        }
    }
    if args.jt9.is_some() {
        let _ = std::fs::remove_dir_all(&scratch);
    }

    if let Some(path) = &args.csv {
        let mut csv = String::from("engine,file,freq_hz,dt_s,snr_db,message,wave\n");
        for (e, engine) in engines.iter().enumerate() {
            for (f, name) in names.iter().enumerate() {
                for m in &results[e][f].messages {
                    writeln!(
                        csv,
                        "{engine},\"{name}\",{:.1},{:.2},{:.0},\"{}\",{}",
                        m.freq_hz,
                        m.dt_sec,
                        m.snr_db,
                        m.text,
                        match m.wave {
                            Some(Wave::Fast) => "fast",
                            Some(Wave::Background) => "background",
                            None => "",
                        }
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
        "fts: fast phase {}{cut}, slowest {slowest_fast:.2} s; in time: periods whose fast phase took no more than {} s",
        match args.fast {
            FastDepth::Quick => "quick",
            FastDepth::Normal => "normal",
            FastDepth::Deep => "deep",
        },
        args.deadline
    );
    if reference.is_some() {
        println!("shared, only own and missed are against jt9");
    }

    if args.no_signal {
        for (e, engine) in engines.iter().enumerate() {
            println!("\n{engine} decoded:");
            for (f, name) in names.iter().enumerate() {
                for m in &results[e][f].messages {
                    println!(
                        "  {name}\t{:.0} Hz\t{:.0} dB\t{}",
                        m.freq_hz, m.snr_db, m.text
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

    #[test]
    fn a_jt9_line_is_read() {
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
