# FT Station

An FT8/FT4 station program in Rust for Windows, macOS and Linux, on x86_64 and ARM64. By UR3PKI.

**Status: early development, on Linux x86_64 first.** Both builds work on Linux x86_64. They decode the sound card or recordings, run the QSO automaton, filter countries and talk to the site: the web build from a page in the browser, the desktop build from a window laid out like WSJT-X's main window. Next: parity with WSJT-X on FT8 and FT4, then the other platforms.

```sh
sudo apt install libasound2-dev             # Linux: ALSA headers for the sound card
cargo run --release -p ft-station-web       # the station in a browser page
cargo run --release -p ft-station-desktop   # the station in a window (Rust 1.95 or newer)
```

The web build opens `http://127.0.0.1:7074/` and listens only there. Its settings (Reporting, Web Interface) open the page to the local network: the other devices then use the address the status line shows, and Windows may ask whether to let the program through its firewall. The window build has the same setting: while it is on, the window serves the same page to the local network beside itself, and with it off the window opens no port. `--listen ADDRESS:PORT` names another address or port. Whoever opens the page controls the station, transmitting included. `--help` lists each build's options. Both builds keep settings, the log and `cty.dat` in the same place, the system's configuration folder. Transmitting is off at every start.

- Decoder: built on [mfsk-core](https://github.com/jl1nie/mfsk-core), with a deeper decoding layer on top (two-phase decoding, hint memory, a-priori decoding with the QSO known, ensemble).
- Two builds over one engine: a web interface and a desktop window laid out like WSJT-X.
- For [uahamaward.com](https://uahamaward.com) operators: a country filter by DXCC entity and a direct link to the site's award log.

FT Station is not WSJT-X or JTDX and is not endorsed by their authors.

License: GPL-3.0-only, see [LICENSE](LICENSE).
