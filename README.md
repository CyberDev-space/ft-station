# FT Station

An FT8/FT4 station program in Rust for Windows, macOS and Linux, on x86_64 and ARM64. By UR3PKI.

**Status: early development.** The decoder wrapper and the benchmark exist; there is no station program yet.

- Decoder: built on [mfsk-core](https://github.com/jl1nie/mfsk-core), with a deeper decoding layer on top (two-phase decoding, hint memory, ensemble).
- Two builds over one engine: a web interface and a desktop window laid out like WSJT-X.
- For [uahamaward.com](https://uahamaward.com) operators: a country filter by DXCC entity and a direct link to the site's award log.

FT Station is not WSJT-X or JTDX and is not endorsed by their authors.

License: GPL-3.0-only, see [LICENSE](LICENSE).
