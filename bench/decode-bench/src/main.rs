// SPDX-License-Identifier: GPL-3.0-only
//! Compares decoders on recorded periods: this project's, and WSJT-X's `jt9` in its file mode.
//!
//! ```text
//! decode-bench [--mode ft8|ft4] [--jt9 PATH] [--threads N] [--csv FILE] [--times FILE] [--diff] DIR_OR_WAV...
//! ```
//!
//! For every 12 kHz WAV file found it prints, per decoder, how many distinct messages were
//! decoded and how long it took, then a summary against `jt9` (when `--jt9` is given) or alone.
//! `--csv` writes one line per decoder, file and message; `--times` one line per decoder and file,
//! with the number of messages and the seconds it took. `--diff` lists the messages only one
//! side decoded. Two decodes are the same message when their texts agree apart from how a hashed
//! callsign is shown (`<...>` or `<9A9A>`).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use fts_decode::{Decode, Ft4Session, Ft8Session, SAMPLE_RATE};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Ft8,
    Ft4,
}

struct Args {
    mode: Mode,
    jt9: Option<PathBuf>,
    threads: u32,
    csv: Option<PathBuf>,
    times: Option<PathBuf>,
    diff: bool,
    inputs: Vec<PathBuf>,
}

fn usage() -> ! {
    eprintln!(
        "usage: decode-bench [--mode ft8|ft4] [--jt9 PATH] [--threads N] [--csv FILE] [--times FILE] [--diff] DIR_OR_WAV..."
    );
    std::process::exit(2);
}

fn parse_args() -> Args {
    let mut args = Args {
        mode: Mode::Ft8,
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

/// One decoder's result on one file.
struct FileResult {
    messages: Vec<Decode>,
    seconds: f64,
}

/// `jt9` in its file mode, in a scratch directory (it writes `decoded.txt`, `timer.out` and FFTW
/// wisdom where it runs). `multithread` selects WSJT-X 3's multithreaded FT8 decoder.
fn run_jt9(
    jt9: &Path,
    scratch: &Path,
    mode: Mode,
    multithread: Option<u32>,
    wav: &Path,
) -> FileResult {
    let mut cmd = Command::new(jt9);
    cmd.current_dir(scratch)
        .arg(match mode {
            Mode::Ft8 => "-8",
            Mode::Ft4 => "-5",
        })
        .args(["-d", "3", "-L", "200", "-H", "3000"]);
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
    let mut messages: Vec<Decode> = Vec::new();
    for line in stdout.lines() {
        if let Some(d) = parse_jt9_line(line)
            && !messages.iter().any(|m| m.text == d.text)
        {
            messages.push(d);
        }
    }
    FileResult { messages, seconds }
}

/// `110115  11  0.9 1234 ~  GJ0KYZ RK9AX MO05                     a1`: time, SNR, DT, frequency,
/// a mode marker (`~` FT8, `+` FT4), the message in a 37-character field, then AP markers.
fn parse_jt9_line(line: &str) -> Option<Decode> {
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
    Some(Decode {
        freq_hz,
        dt_sec,
        snr_db,
        text: text.to_string(),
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

    // results[engine][file]
    let mut names: Vec<String> = Vec::new();
    let mut results: Vec<Vec<FileResult>> = engines.iter().map(|_| Vec::new()).collect();
    for wav in &wavs {
        let audio = match load(wav) {
            Ok(a) => a,
            Err(why) => {
                eprintln!("skipped {}: {why}", wav.display());
                continue;
            }
        };
        let wav_abs = std::fs::canonicalize(wav).unwrap();
        names.push(wav.display().to_string());
        for (e, engine) in engines.iter().enumerate() {
            let r = match engine.as_str() {
                // A new session per file, as `jt9` run once per file starts fresh each time: single
                // periods are compared, with nothing remembered from one to the next. That is a
                // choice: some of the recordings are consecutive periods of one receiver.
                "fts" => {
                    let t = Instant::now();
                    let messages = match args.mode {
                        Mode::Ft8 => Ft8Session::new().decode(&audio),
                        Mode::Ft4 => Ft4Session::new().decode(&audio),
                    };
                    FileResult {
                        messages,
                        seconds: t.elapsed().as_secs_f64(),
                    }
                }
                "jt9" => run_jt9(
                    args.jt9.as_ref().unwrap(),
                    &scratch,
                    args.mode,
                    None,
                    &wav_abs,
                ),
                _ => run_jt9(
                    args.jt9.as_ref().unwrap(),
                    &scratch,
                    args.mode,
                    Some(args.threads),
                    &wav_abs,
                ),
            };
            results[e].push(r);
        }
    }
    if args.jt9.is_some() {
        let _ = std::fs::remove_dir_all(&scratch);
    }

    if let Some(path) = &args.csv {
        let mut csv = String::from("engine,file,freq_hz,dt_s,snr_db,message\n");
        for (e, engine) in engines.iter().enumerate() {
            for (f, name) in names.iter().enumerate() {
                for m in &results[e][f].messages {
                    writeln!(
                        csv,
                        "{engine},\"{name}\",{:.1},{:.2},{:.0},\"{}\"",
                        m.freq_hz, m.dt_sec, m.snr_db, m.text
                    )
                    .unwrap();
                }
            }
        }
        std::fs::write(path, csv).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }

    if let Some(path) = &args.times {
        let mut csv = String::from("engine,file,messages,seconds\n");
        for (e, engine) in engines.iter().enumerate() {
            for (f, name) in names.iter().enumerate() {
                let r = &results[e][f];
                writeln!(
                    csv,
                    "{engine},\"{name}\",{},{:.3}",
                    r.messages.len(),
                    r.seconds
                )
                .unwrap();
            }
        }
        std::fs::write(path, csv).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }

    // (file index, message key) pairs per engine.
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

    println!("{} files", names.len());
    println!(
        "{:<10} {:>9} {:>9} {:>9} {:>9} {:>10}",
        "decoder", "messages", "shared", "only own", "missed", "s / file"
    );
    for (e, engine) in engines.iter().enumerate() {
        let seconds: f64 = results[e].iter().map(|r| r.seconds).sum();
        let per_file = seconds / names.len().max(1) as f64;
        match reference {
            Some(r) => println!(
                "{:<10} {:>9} {:>9} {:>9} {:>9} {:>10.2}",
                engine,
                sets[e].len(),
                sets[e].intersection(&sets[r]).count(),
                sets[e].difference(&sets[r]).count(),
                sets[r].difference(&sets[e]).count(),
                per_file
            ),
            None => println!(
                "{:<10} {:>9} {:>9} {:>9} {:>9} {:>10.2}",
                engine,
                sets[e].len(),
                "-",
                "-",
                "-",
                per_file
            ),
        }
    }
    if reference.is_some() {
        println!("shared, only own and missed are against jt9");
    }

    if args.diff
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
}
