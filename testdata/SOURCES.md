# Test recordings: where they come from and their licenses

All files are WAV, mono, 16 bit. Their checksums are in `SHA256SUMS` (to check: `cd testdata && sha256sum -c SHA256SUMS`).

| Folder | Files | What it is | From | License |
|---|---|---|---|---|
| `ft8/ft8_lib/` | 31 WAV, 22 TXT | FT8 off the air, periods of 15 s: `websdr_test1..20`, `191111_*` and others | `kgoba/ft8_lib`, `test/wav/`, commit `9fec6ca39886edbf96f4f5e71edc76da5074e871` | MIT (`ft8/ft8_lib/LICENSE`) |
| `ft8/ft8_lib/20m_busy/` | 38 WAV, 38 TXT | FT8 off the air, a busy 20 m band | the same repository, `test/wav/20m_busy/` | MIT |
| `ft8/ft8_lib/ft8_lib_jt9_beta6.tsv` | 1 | the decodes of `jt9 -8 -d 3` (WSJT-X 3.3.0-beta6) of the 22 recordings that have a TXT | `jl1nie/mfsk-core`, `mfsk-core/tests/fixtures/`, commit `ca2e0c175a972d618858cb05d0862c4c9290bfee` | GPL-3.0-only |
| `ft8/misc/210703_133430.wav` | 1 | FT8 off the air, a sample of WSJT-X | `WSJTX/wsjtx`, `samples/FT8/` | GPL-3.0 |
| `ft4/000000_000002.wav` | 1 | FT4, a sample of WSJT-X, 6 s | `WSJTX/wsjtx`, `samples/FT4/` | GPL-3.0 |
| `synthetic/` | 2 WAV | **not off the air**: `ft8_000001.wav` was made by `ft8sim` (one `CQ K1ABC FN20`, see `README.txt`); `superfox_000000.wav` is beside it in the same tests, which do not say how it was made | `Northeast-Monsoon-Project/JTDX-F`, `jtdx-master/tests/data/`, commit `ad187be` | GPL-3.0 |

## Worth knowing

- **Off the air in all:** 70 periods of FT8 and one of FT4.
- **Seven recordings are at 6400 Hz** rather than 12000: `websdr_test14..20.wav`. They are resampled before they are decoded; they have no TXT lists.
- **The recordings come in runs of consecutive periods of one receiver:** `20m_busy/test_01..38`, 38 in a row; `websdr_test1..13`, 13; `191111_110115..110215`, 5; and `191111_110615..110700`, 4. The `ft8_lib` repository does not say so; the decodes show it: the same station on the same frequency comes again two files later and never one. So what remembers the periods before can be tested on them.
- **The TXT files of `ft8_lib`** are lists of decodes by the authors of `ft8_lib` in WSJT-X's format (time, SNR, dt, frequency, message): 362 lines for the 22 recordings at the top, 936 for `20m_busy`. The repository does not say which decoder made them, or with what settings, so they are a guide, not a reference.
- **The reference of the regression test** is `ft8_lib_jt9_beta6.tsv`: its head has the exact command and the version of `jt9`.
- **Left out on purpose:** `qso1.wav`, `qso2.wav` and `qso3_busy.wav` of `mfsk-core` are copies of `191111_110130.wav`, `191111_110200.wav` and `210703_133430.wav` (the same SHA256).
