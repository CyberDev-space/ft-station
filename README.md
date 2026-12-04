# FT Station

An FT8/FT4 station program in Rust for Windows, macOS and Linux, on x86_64 and ARM64. By UR3PKI.

**Status: early development, on Linux x86_64 first.** The web build works: it decodes the sound card or recordings, runs the QSO automaton, filters countries and talks to the site, all from a page in the browser. The desktop build is next.

```sh
sudo apt install libasound2-dev      # Linux: ALSA headers for the sound card
cargo run --release -p ft-station-web
```

It opens `http://127.0.0.1:7074/` and listens only there. `--listen ADDRESS:PORT` lets other machines in, and whoever reaches that address controls the station. `--help` lists the rest. Settings, the log and `cty.dat` live in the system's configuration folder. Transmitting is off at every start.

- Decoder: built on [mfsk-core](https://github.com/jl1nie/mfsk-core), with a deeper decoding layer on top (two-phase decoding, hint memory, ensemble).
- Two builds over one engine: a web interface and a desktop window laid out like WSJT-X.
- For [uahamaward.com](https://uahamaward.com) operators: a country filter by DXCC entity and a direct link to the site's award log.

FT Station is not WSJT-X or JTDX and is not endorsed by their authors.

License: GPL-3.0-only, see [LICENSE](LICENSE).
