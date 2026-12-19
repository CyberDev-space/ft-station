# FT Station

An FT8/FT4 station program in Rust for Windows, macOS and Linux, on x86_64 and ARM64. By UR3PKI.

**Status: early development, on Linux x86_64 first.** Both builds work on Linux x86_64. They decode the sound card or recordings, run the QSO automaton, filter countries and talk to the site: the web build from a page in the browser, the desktop build from a window laid out like WSJT-X's main window. Next: parity with WSJT-X on FT8 and FT4, then the other platforms.

```sh
sudo apt install libasound2-dev             # Linux: ALSA headers for the sound card
cargo run --release -p ft-station-web       # the station in a browser page
cargo run --release -p ft-station-desktop   # the station in a window (Rust 1.95 or newer)
```

The web build opens `http://127.0.0.1:7074/` and listens only there. Its settings (Reporting, Web Interface) open the page to the local network: the other devices then use the address the status line shows, and Windows may ask whether to let the program through its firewall. The window build has the same setting: while it is on, the window serves the same page to the local network beside itself, and with it off the window opens no port. `--listen ADDRESS:PORT` names another address or port. Whoever opens the page controls the station, transmitting included. `--help` lists each build's options. Both builds keep settings, the log and `cty.dat` in the same place, the system's configuration folder. Transmitting is off at every start.

## Two builds: which one?

Both are the same station: one engine, the same settings, log, `ALL.TXT` and `cty.dat`, so either can be run on any day and the other the next.

| | `ft-station-desktop` | `ft-station-web` |
|---|---|---|
| What it is | a window laid out like WSJT-X's main window, its names, menus and keys | a server and a page in the browser, laid out like the window |
| Where it runs | a computer with a screen and a graphics adapter (Direct3D 12, Metal, Vulkan or OpenGL) | anywhere, a screen not needed: a Raspberry Pi by the transceiver, a server |
| Other devices | serve the same page to the local network while the setting is on | the page opens on a phone, a tablet or another computer of the local network once the setting is on |
| Size | 30–35 MB | 10–13 MB |

**Testers:** please tell UR3PKI which build suits you better and why, and what you missed in it.

## Downloads

A release has twelve archives, the two builds for each of six targets: `ft-station-<build>-<system>-<arch>`, for example `ft-station-web-linux-aarch64.tar.gz` and `ft-station-desktop-windows-x86_64.zip`. Each has a `.sha256` beside it, and `SHA256SUMS` lists them all: check the archive before running it (`sha256sum -c ft-station-web-linux-x86_64.tar.gz.sha256`). The archive holds the program, this README and the license; nothing is installed.

CAT goes through Hamlib, which the program loads when it runs: `libhamlib.so.4` on Linux (the `libhamlib4` package), `libhamlib.4.dylib` on macOS (Homebrew, MacPorts or WSJT-X's own), `libhamlib-4.dll` on Windows beside the program (or WSJT-X's, in `C:\WSJT\wsjtx\bin`). Without it the program still has `rigctld` and VOX, and on Windows OmniRig.

- Decoder: built on [mfsk-core](https://github.com/jl1nie/mfsk-core), with a deeper decoding layer on top (two-phase decoding, hint memory, a-priori decoding with the QSO known, ensemble).
- Two builds over one engine: a web interface and a desktop window laid out like WSJT-X.
- For [uahamaward.com](https://uahamaward.com) operators: a country filter by DXCC entity and a direct link to the site's award log.

FT Station is not WSJT-X or JTDX and is not endorsed by their authors.

License: GPL-3.0-only, see [LICENSE](LICENSE).
