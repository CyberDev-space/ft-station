<p align="center"><img src="https://raw.githubusercontent.com/CyberDev-space/ft-station/main/assets/ft-station.png" width="128" height="128" alt="FT Station"></p>

<h1 align="center">FT Station</h1>

<p align="center">FT8 and FT4 for the radio amateur, with a decoder that hears more.<br>
Windows, Linux and macOS · a window or a page in the browser · free software under the GPL-3.0</p>

![The FT Station window on 40 m, in a QSO with a station in China, two more callers in the queue](https://raw.githubusercontent.com/CyberDev-space/ft-station/main/assets/screenshots/window.png)

## Why FT Station

- **It hears more.** On three hours of 40 m recorded at the author's station, its FT8 decoder found 10.6 % more messages than the standard decoder of WSJT-X and 1.9 % more than the decoder of JTDX, on the same recordings. In FT4 it decodes as much as WSJT-X, with fewer false decodes. [The measurements](https://github.com/CyberDev-space/ft-station/blob/main/docs/bench/own-recordings.md) say how this was counted.
- **It hears the band as it is.** Many sound cards run off their stated rate: the transceiver at the author's station sends its audio at 48,177 Hz, not 48,000. FT Station measures the true rate while it listens and corrects it. Live, beside WSJT-X, WSJT-Z and JTDX on the same receiver and the same computer, it wrote down 1.4 to 1.75 times as many messages as each of them: most of the difference came from the sample rate, the rest from the others falling behind on the same CPU.
- **It tells you which decodes to doubt.** A decode that most likely nobody sent gets a "?": a grid square outside the callsign's country, a callsign of no country, a form nobody sends on HF. The reason is in its tooltip, and the automation never starts a QSO with such a sender.
- **It never transmits on its own.** Transmitting is off at every start. Only the operator enables it; "Halt Tx" takes the permission away and releases PTT at once. A country on the exclude list is never shown and never worked, whoever names its station.
- **One station, two faces.** The same engine runs a desktop window and a page in the browser, with the same settings, log and `ALL.TXT`. The page also runs on a computer without a screen, and other devices of the local network can open it.
- **If you know WSJT-X, you know this window:** the same layout, names, menus and keys.

## Screenshots

| | |
|---|---|
| ![The page in the browser](https://raw.githubusercontent.com/CyberDev-space/ft-station/main/assets/screenshots/page.png) | ![The country filter](https://raw.githubusercontent.com/CyberDev-space/ft-station/main/assets/screenshots/countries.png) |
| The page in the browser | The country filter |
| ![The window in Ukrainian](https://raw.githubusercontent.com/CyberDev-space/ft-station/main/assets/screenshots/window-uk.png) | |
| The window in Ukrainian | |

## What it does

**Decoding**
- FT8 and FT4, in two waves: a fast one in time to answer in the next period, and a deeper one that goes on until the next period is decoded.
- Memory between periods: stations already heard are looked for again, and a message is decoded from what the QSO under way leads to expect ("Enable AP").
- "AGCc": makes up for the receiver's AGC at the start of each period (off until you turn it on).
- Recordings can be played back and decoded again.

**Operating**
- Tx1–Tx6 messages and auto-sequencing, as you know them.
- Automation: Auto CQ; Auto Call, which calls the station that matters most by your priorities (a new country, a new square, the farthest, the strongest, the last); Auto Queue, which works through a pile-up after each QSO; switching between Auto Call and Auto CQ.
- A queue of callers: needed countries first, then the stronger, then who called first, with limits on repeats.
- Hound mode for DXpeditions, Pounce, free Tx frequency search, ignore lists, macros, audio alerts.
- Watchdogs for Tx and Tune.

**Countries and marks**
- DXCC entities from `cty.dat`: two lists, excluded countries (a ban: never shown, never worked) and wanted countries ("Hunt"), and continents.
- Each decode shows the country with its flag, the distance and the bearing, and colours for a new country, a new square and "worked before".

**Radio**
- CAT through Hamlib, as a library or through `rigctld`, and OmniRig on Windows. PTT by CAT, DTR, RTS or VOX; split.
- On 64-bit Windows Hamlib comes with the program, and "Update Hamlib" downloads Hamlib's own release, checked by its SHA256 before it is used.
- A click on the waterfall sets the receive or transmit frequency.

**Log and network**
- ADIF log with "worked before", "Log QSO", `ALL.TXT`, and saving the periods heard as WAV.
- UDP messages in the WSJT-X protocol, for loggers and alert programs.
- PSK Reporter: spots, and who heard you ("Heard by").
- QRZ.com lookups.
- Its own clock, kept by SNTP, without touching the computer's.
- A link to the award log of [uahamaward.com](https://uahamaward.com).

**Interface**
- The waterfall with its spectrum graph, palettes and "Wide Graph" settings.
- English, Ukrainian, German, Spanish, French, Italian and Japanese; dark style.

## Download

Releases: [github.com/CyberDev-space/ft-station/releases](https://github.com/CyberDev-space/ft-station/releases).

**Windows:** the installer, `ft-station-windows-x86_64-setup.exe`, or `ft-station-windows-aarch64-setup.exe` for Windows on ARM. It asks for the folder, whether to install for you alone or for every user of the computer, and which builds: the window, the page or both. It puts them in the Start menu and, if you like, on the desktop. "Apps" in Windows' settings uninstalls them and leaves your settings and log. The installer is not signed, so Windows may warn of an unknown publisher: "More info" → "Run anyway".

**Every system**, Windows too if you would rather not install: an archive of one build for each of six targets. Unpack it and run the program.

| | x86_64 | ARM64 |
|---|---|---|
| Windows | `ft-station-desktop-windows-x86_64.zip`, `ft-station-web-windows-x86_64.zip` | `…-windows-aarch64.zip` |
| Linux | `ft-station-desktop-linux-x86_64.tar.gz`, `ft-station-web-linux-x86_64.tar.gz` | `…-linux-aarch64.tar.gz` |
| macOS | `ft-station-desktop-macos-x86_64.zip`, `ft-station-web-macos-x86_64.zip` | `…-macos-aarch64.zip` |

- The Linux builds need glibc 2.35 or newer: Ubuntu 22.04, Debian 12 and anything later.
- The macOS builds are not signed by Apple, and macOS may refuse to start them: `xattr -dr com.apple.quarantine` on the unpacked folder lets them start.

`SHA256SUMS` lists the SHA256 of every file of the release. Check what you downloaded before running it: `sha256sum -c --ignore-missing SHA256SUMS`, or `Get-FileHash` in PowerShell.

The program comes with what it needs: `cty.dat`, AD1C's list of countries, and on Windows x86_64 Hamlib's library. The `licenses` folder beside the program has their licences and those of the Rust crates built into it, and the release gives the sources of Hamlib and libusb beside the programs.

**Tried so far:** Windows 10 x86_64, receiving and transmitting at the author's station, and Linux x86_64, where it is developed. The workflow that makes a release runs the tests on all six targets, starts both programs there, and installs and uninstalls the Windows installers on x86_64 and ARM64; at a station nobody has tried the macOS and ARM64 builds yet.

### Which build?

| | `ft-station-desktop` | `ft-station-web` |
|---|---|---|
| What it is | a window | a server, and a page in the browser laid out like the window |
| Where it runs | a computer with a screen and a graphics adapter (Direct3D 12, Metal, Vulkan or OpenGL) | anywhere, a screen not needed: a small computer by the transceiver, a server |
| Other devices | can serve the same page to the local network | the page opens on a phone, a tablet or another computer of the local network |
| Size | about 35 MB | about 13 MB |

Both keep their settings and the log in the same place, the system's configuration folder, so you can run either on any day. A `cty.dat` put there, such as the newest from [country-files.com](https://www.country-files.com/), is read instead of the one beside the program; without one, an installed WSJT-X's is read when it is newer.

## First start

1. Run the program. The web build opens `http://127.0.0.1:7074/` in the browser and listens only there.
2. In "Settings", "General": your callsign and grid square. "Audio": the sound card of the transceiver, in and out. "Radio": the rig.
3. For CAT, the program needs Hamlib, which it loads when it runs:
   - **Windows x86_64:** Hamlib comes beside the program. "Settings" → "Radio" → "Hamlib library" can name another `libhamlib-4.dll`. OmniRig works without Hamlib.
   - **Windows on ARM:** Hamlib makes no library for it. OmniRig and `rigctld` work, and so does the x86_64 build, which Windows 11 on ARM runs.
   - **Linux:** Hamlib 4 from the distribution's packages (`libhamlib.so.4`).
   - **macOS:** `libhamlib.4.dylib` from Homebrew or MacPorts, or the one inside an installed WSJT-X.
   - Without Hamlib the program still has `rigctld` over the network and VOX.
4. Enable Tx when you are ready to transmit.

`--help` lists each build's options, `--listen ADDRESS:PORT` among them.

### The page on the local network

"Settings" → "Reporting" → "Web Interface" opens the page to the local network: other devices then use the address the status line shows, and Windows may ask to let the program through its firewall. The page is served only to private and link-local addresses. The desktop build has the same setting; with it off, the window opens no port.

**Whoever opens the page controls the station, transmitting included.** Open it only on a network you trust.

## Build from source

Rust is needed; `rustup` picks the version that `rust-toolchain.toml` names. On Linux, the ALSA headers too.

```sh
sudo apt install libasound2-dev             # Linux only
cargo run --release -p ft-station-web       # the station in a browser page
cargo run --release -p ft-station-desktop   # the station in a window
```

## Disclaimer

FT Station comes with no warranty. You use it at your own risk: its author is not liable for any damage its use may cause, to equipment or otherwise. As with any station, the licensed operator answers for every transmission. See sections 15 and 16 of the [GPL-3.0](LICENSE).

## Credits

FT Station stands on the work of others:

- [mfsk-core](https://github.com/jl1nie/mfsk-core) by JL1NIE (GPL-3.0): coding and decoding of FT8 and FT4, on which the decoder is built. FT Station uses [its own fork](https://github.com/CyberDev-space/mfsk-core).
- [WSJT-X](https://wsjt.sourceforge.io/wsjtx.html) by Joe Taylor, K1JT, and the WSJT Development Group (GPL-3.0): FT8 and FT4 themselves, the window the operator knows, its UDP protocol, the waterfall palettes and the Ukrainian names of the interface.
- [JTDX](http://www.jtdx.tech) by Igor Chernikov, UA3DJY, and Arvo Järve, ES1JA, and [JTDX_CONTEST](https://github.com/ce3tsk/jtdx_contest) by Tihomir Sokcevic, CE3TSK (GPL-3.0): the ideas of the deeper decoding, "AGCc", the colours of decodes and the grid squares of the DXCC entities.
- [WSJT-Z](https://github.com/sq9fve/wsjt-z) by SQ9FVE (GPL-3.0): the automation and the filters.
- [Hamlib](https://hamlib.github.io/), [OmniRig](https://www.dxatlas.com/OmniRig/) by VE3NEA, `cty.dat` by AD1C ([country-files.com](https://www.country-files.com/)).
- [ft8_lib](https://github.com/kgoba/ft8_lib) by YL3JG (MIT): the recordings the tests decode.
- Flags from the Noto Color Emoji font (SIL Open Font License 1.1), made from [region-flags](https://github.com/google/region-flags).
- The window's Japanese letters from the Noto Sans CJK JP font by Adobe and Google (SIL Open Font License 1.1).
- The Rust crates listed in `Cargo.lock`; their licences are in `licenses/rust-crates.txt` beside the program.

FT Station is not WSJT-X, JTDX or WSJT-Z, and their authors do not endorse it.

## License

GPL-3.0-only, see [LICENSE](LICENSE).

## Author

UR3PKI · [cyberdev.space](https://cyberdev.space)
