// SPDX-License-Identifier: GPL-3.0-only
//! FT Station with a web interface. It serves its page on `127.0.0.1` only, unless the operator
//! opens it to the local network in the settings or names another address, and opens it in the
//! browser. Ctrl+C, or closing the window it runs in, ends it with the transmitter released.

#![forbid(unsafe_code)]
#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the console is where the program speaks to whoever started it"
)]

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::process::ExitCode;

use ft_station_web::{Access, DEFAULT_PORT, Hub, Reach, serve, serve_by_setting};
use fts_engine::api::{Level, Notice};
use fts_engine::{Engine, EngineCommand, EngineEvent, Options};

const USAGE: &str = "\
usage: ft-station-web [--listen ADDRESS:PORT] [--allow-host NAME]... [--config DIR]
                      [--no-browser] [--no-monitor]

  --listen ADDRESS:PORT  where to serve the page. Unless given it is 127.0.0.1:7074, and
                         every address of the machine while the settings open the page
                         to the local network. Another address lets other machines in:
                         whoever reaches it controls the station.
  --allow-host NAME      a name the page may be opened by besides an IP address and
                         localhost, such as the name of a Raspberry Pi on the home network
  --config DIR           settings, log and cty.dat in DIR instead of the system's
                         configuration folder
  --no-browser           do not open the page in a browser
  --no-monitor           do not listen to the sound card at start";

struct Args {
    /// `--listen`; without it the settings say where the page is served.
    listen: Option<SocketAddr>,
    access: Access,
    config_dir: Option<PathBuf>,
    browser: bool,
    monitor: bool,
}

impl Args {
    /// The address the page is served on first: the one `--listen` names, or this machine's
    /// own, where no other machine reaches it.
    fn first(&self) -> SocketAddr {
        let own = SocketAddr::from((Ipv4Addr::LOCALHOST, DEFAULT_PORT));
        self.listen.unwrap_or(own)
    }
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut a = Args {
        listen: None,
        access: Access::default(),
        config_dir: None,
        browser: true,
        monitor: true,
    };
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--listen" => {
                let v = value("--listen")?;
                a.listen = Some(
                    v.parse()
                        .map_err(|_| format!("--listen {v}: not an ADDRESS:PORT"))?,
                );
            }
            "--allow-host" => a.access.names.push(value("--allow-host")?),
            "--config" => a.config_dir = Some(PathBuf::from(value("--config")?)),
            "--no-browser" => a.browser = false,
            "--no-monitor" => a.monitor = false,
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(a)
}

fn main() -> ExitCode {
    let args = match parse(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(why) => {
            if !why.is_empty() {
                eprintln!("ft-station-web: {why}");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("ft-station-web: {e}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(run(args)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("ft-station-web: {why}");
            ExitCode::FAILURE
        }
    }
}

async fn run(args: Args) -> Result<(), String> {
    // The address first: if it is taken, the program is most likely running already, and a
    // second engine would fight the first for the sound card.
    let first = args.first();
    let listener = tokio::net::TcpListener::bind(first).await.map_err(|e| {
        format!("{first}: {e}; is ft-station already running? --listen picks another address")
    })?;
    let (engine, events) = Engine::start(Options {
        config_dir: args.config_dir,
        cty_fallbacks: fts_engine::settings::cty_files(),
        speaker: true,
    })
    .map_err(|e| format!("the engine: {e}"))?;
    let hub = Hub::new({
        let sender = engine.sender();
        move |c| {
            sender.send(c);
        }
    });
    let (ended, engine_ended) = tokio::sync::oneshot::channel::<()>();
    // The setting that opens the page to the local network, as the engine last told it.
    let (lan, mut lan_set) = tokio::sync::watch::channel(false);
    let pump = std::thread::Builder::new()
        .name("events".into())
        .spawn({
            let hub = hub.clone();
            move || {
                while let Some(e) = events.recv() {
                    let stopped = e == EngineEvent::Stopped;
                    if let EngineEvent::Started { settings, .. } | EngineEvent::Settings(settings) =
                        &e
                    {
                        let on = settings.web.lan;
                        lan.send_if_modified(|was| std::mem::replace(was, on) != on);
                    }
                    hub.publish(&e);
                    if stopped {
                        break;
                    }
                }
                let _ = ended.send(());
            }
        })
        .map_err(|e| e.to_string())?;
    if args.monitor {
        engine.send(EngineCommand::Monitor(true));
    }

    let here = listener.local_addr().map_err(|e| e.to_string())?;
    let url = format!("http://{}/", local_address(here));
    println!(
        "ft-station-web {}: {url} (Ctrl+C ends it)",
        fts_engine::VERSION
    );
    if !here.ip().is_loopback() {
        println!(
            "listening on {here}: whoever can reach it controls the station; \
             --listen 127.0.0.1:{} keeps it to this machine",
            here.port()
        );
    }
    if args.browser {
        open_browser(&url);
    }

    // What the server has to tell the operator: on the console, for a machine with no screen,
    // and on every page.
    let say = {
        let hub = hub.clone();
        move |level: Level, text: String| {
            println!("{text}");
            hub.publish(&EngineEvent::Notice(Notice { level, text }));
        }
    };
    let server = async {
        if args.listen.is_none() {
            serve_by_setting(listener, hub.clone(), args.access, lan_set, say).await
        } else {
            // The operator named the address: it is served to whoever reaches it, as before,
            // and the setting has nothing to move.
            hub.set_reach(Reach::Anywhere);
            tokio::spawn(async move {
                while lan_set.changed().await.is_ok() {
                    if *lan_set.borrow_and_update() {
                        say(
                            Level::Warning,
                            format!(
                                "The page is served on {here}, as --listen says: the \
                                 setting that opens it to the local network changes nothing"
                            ),
                        );
                    }
                }
            });
            serve(listener, hub.clone(), args.access).await
        }
    };
    let result = tokio::select! {
        r = server => r.map_err(|e| e.to_string()),
        () = stop_signal() => Ok(()),
        _ = engine_ended => Err("the engine stopped".to_string()),
    };
    // Transmitting stopped, PTT released, the sound card closed: then the end.
    drop(engine);
    let _ = pump.join();
    result
}

/// The address a browser on this machine opens: a server on every address is on this one too.
fn local_address(addr: SocketAddr) -> SocketAddr {
    match addr {
        SocketAddr::V4(a) if a.ip().is_unspecified() => {
            SocketAddr::from(([127, 0, 0, 1], a.port()))
        }
        SocketAddr::V6(a) if a.ip().is_unspecified() => {
            SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, a.port()))
        }
        a => a,
    }
}

/// Ctrl+C, or the system asking the program to end: a terminal closed, a service stopped, the
/// console window closed.
async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let (Ok(mut term), Ok(mut hup)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::hangup()),
        ) else {
            let _ = tokio::signal::ctrl_c().await;
            return;
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
            _ = hup.recv() => {}
        }
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_break, ctrl_close};
        let (Ok(mut close), Ok(mut brk)) = (ctrl_close(), ctrl_break()) else {
            let _ = tokio::signal::ctrl_c().await;
            return;
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = close.recv() => {}
            _ = brk.recv() => {}
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// The page in the system's browser. A machine with no screen has none: the address printed is
/// for a browser elsewhere.
fn open_browser(url: &str) {
    use std::process::{Command, Stdio};
    #[cfg(target_os = "windows")]
    let command = {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", "", url]);
        Some(c)
    };
    #[cfg(target_os = "macos")]
    let command = {
        let mut c = Command::new("open");
        c.arg(url);
        Some(c)
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let command =
        if std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some() {
            let mut c = Command::new("xdg-open");
            c.arg(url);
            Some(c)
        } else {
            None
        };
    let Some(mut command) = command else { return };
    match command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => eprintln!("no browser opened ({e}): open {url}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Result<Args, String> {
        parse(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn the_page_stays_on_this_machine_unless_told_otherwise() {
        let a = args(&[]).unwrap();
        assert_eq!(a.listen, None, "the settings say where");
        assert!(a.first().ip().is_loopback(), "{}", a.first());
        assert!(a.browser && a.monitor);
        let a = args(&[
            "--listen",
            "0.0.0.0:8000",
            "--allow-host",
            "shack-pi",
            "--no-browser",
        ])
        .unwrap();
        let listen = a.listen.unwrap();
        assert_eq!(a.first(), listen);
        assert_eq!(listen.port(), 8000);
        assert_eq!(a.access.names, ["shack-pi"]);
        assert_eq!(local_address(listen).to_string(), "127.0.0.1:8000");
        assert!(args(&["--listen", "nowhere"]).is_err());
        assert!(args(&["--listen"]).is_err());
        assert!(args(&["--transmit"]).is_err());
    }
}
