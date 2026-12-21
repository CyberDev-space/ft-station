# The operator's own recordings

Off-air recordings that the operator makes with their fork of WSJT-X ("Save" → "Save all", receive only). They lie in `bench-data/`, outside git; the checksums are in the `SHA256SUMS` file of each series. Together with the recordings comes the `ALL.TXT` of the same session: what the program decoded live.

The machine and the decoders, unless a section says otherwise: `fts`, the decoder of this repository, with the fast phase `deep`, `jt9 -d 3` and `jt9 -M -N 4` from the WSJT-X 3.0.2 fork, `mfsk-core` `ca2e0c1`. `jt9 -M` had no callsign database. The scripts that measured the levels and compared the decoders lie next to the recordings, in `bench-data/scripts/`, outside git.

The first two series, 40 m and 80 m, were spoiled by the station's sound path, each in its own way. Everything recorded on 3 December, after changes at the station, is clean: an hour and a half of FT8 and four and a half hours of FT4 on 20 m, an hour of FT8 on 15 m, and two short evening tests on 40 and 80 m. First the sound path, then the series.

**All series were recorded stretched by 0.368 %** (found 5 December 2026): the transceiver's audio runs at 48,177 Hz instead of the declared 48,000. The numbers in the sections on the series were taken on the recordings as they are. Comparisons of the decoders with each other do not suffer from this: all of them listened to the same thing. What the true rate gives is in the section "Sample rate of the transceiver's audio".

## The station's sound path

The SDR transceiver "Malamute", audio only over USB (the transceiver itself is a sound device), Windows, the WSJT-X fork. WSJT-X takes 48 kHz at 16 bits from the device and downsamples it to 12 kHz. This path has two level faults; the third, the sample rate, was found later, and it is at the end of the section.

**1. The transceiver's stream saturates.** When the band is loud, the samples sit at the 16-bit limit: the signal peaks are clipped already in the transceiver. The "Microphone level" slider in Windows comes after this point and only scales the already clipped signal.

**2. WSJT-X overflows on such a stream.** `lib/fil4.f90` downsamples 48 kHz to 12 kHz with a 49-coefficient filter and puts the result into `integer*2` without a check: `id2(i)=nint(dot_product(w,t))`. The filter removes the harmonics of the clipped signal, and without them the signal is higher than the limit at which it was clipped: the first harmonic of a square wave is 4/π times its height. A sample that goes past 32767 changes sign.

On 40 m the Windows slider was at the top, and both faults acted. On 80 m it was lowered by about 38 dB: there are no overflows, the saturation remained.

### Why this is saturation and not AGC

A clipped signal is cos φ − cos 3φ/3 + cos 5φ/5 − …, where φ is the phase of the signal in the receiver's passband. A gain that follows the envelope (fast AGC) gives cos φ alone, without harmonics. The phase was taken from the recording (200–3000 Hz), cos 3φ was rebuilt from it and compared with what the recording has at 3.3–5.5 kHz (`series_limiter.py`):

| Recordings | μ₄/σ⁴ | Correlation with cos 3φ |
|---|---:|---:|
| 80 m series, 151 recordings | 1.50 | 0.58 (per file from 0.13 to 0.93) |
| 51 clean recordings from `testdata/` | 2.49 (from 1.51) | 0.005 (up to 0.04) |
| The six cleanest 40 m recordings | 2.91 | 0.00 |
| The same, stream saturated: mean level 2 dB above the limit | 1.56 | 0.53 |
| The same, mean level 4 dB above the limit | 1.48 | 0.55 |
| The same, gain following the envelope | 1.52 | 0.02 |

μ₄/σ⁴ is the fourth moment of the distribution of samples during transmissions (2–12 s of the period): 3 for Gaussian noise, 1.5 for a sine wave, 1 for a square wave. By itself it does not prove clipping: in a clean recording where one station holds over 90 % of the band's power, it is also 1.5–1.8. Two things prove it:

- **The third harmonic.** Clean recordings do not have it, whatever the distribution.
- **The same measure together with the share of the strongest station** (`series_share.py`). A sum of stations and noise is never below 1.5, and when the strongest station holds a share s of the band's power, it gives about 3 − 1.5·s²: the 51 clean recordings deviate from this by −0.33…+0.30. On 80 m the strongest station holds 29 % (median); clean recordings with such a share give 2.7, the series 1.50, a deviation of −1.33. In 53 recordings out of 151 the measure is below 1.45 and goes down to 1.15: less than for a sine wave.

The rows with saturation in the table were made with the model of the sound path; it is described below.

So the samples saturate, and the mean signal level on 80 m was 2–4 dB above the limit of the stream. For the peaks not to be clipped, it must be at least 12 dB below the limit: the level in the transceiver has to be reduced by 15 dB, with a margin by 20–25.

### Model of the sound path

`series_overload.py` passes a clean recording along the same path: upsample it to 48 kHz, saturate it at the 16-bit limit at a given mean level, reduce it with the "slider", downsample it to 12 kHz with the coefficients from `fil4.f90` and put it into 16 bits with overflow. The input is 51 recordings from `testdata/` (`20m_busy` and `websdr_test1..13`).

| | RMS, dBFS | μ₄/σ⁴ | At 3.6–5.4 kHz relative to the band, dB | Jumps over 40,000 |
|---|---:|---:|---:|---:|
| Model: level 3 dB above the limit, slider −35 dB | −37.0 | 1.49 | −17.3 | none |
| 80 m series | −40.6 | 1.50 | −17.2 | none |
| Model: level 6 dB below the limit, slider at the top | −6.5 | 2.25 | −9.8 | 2.6 % |
| 40 m series, 53 periods with RMS −9…−6.5 | −7.8 | 2.45 | −9.4 | 2.2 % |
| Model: level 3 dB above the limit, slider at the top | −2.9 | 1.38 | −1.2 | 40 % |
| 40 m series, the 24 loudest periods | −3.9 | 1.47 | +1.4 | 31 % |

Median over files everywhere. "At 3.6–5.4 kHz" is the power during transmissions where the receiver's filter passes nothing, relative to the 0.3–2.7 kHz band. "Jumps" is the share of samples that differ from the previous one by more than 40,000 counts: a signal with a 3 kHz bandwidth does not make such jumps; it is a trace of overflow.

One and the same behaviour of the transceiver gives both series; the difference between them is the Windows slider and the strength of the signals.

### What it costs

The same 51 recordings in five variants of the model, the bench on each (`overload_cost.py`):

| Variant | `fts` | `jt9` | `jt9-mt4` | Weak ones left | Strongest decode of the period |
|---|---:|---:|---:|---:|---:|
| Clean recording | 1390 | 1363 | 1397 | 213 | +21 dB |
| Only the peaks clipped: level 6 dB below the limit | 1285 | 1287 | 1320 | 136 | +18 dB |
| As on 80 m: level 3 dB above the limit | 888 | 866 | 872 | 44 | +8 dB |
| As the average 40 m periods: 6 dB below the limit and overflow | 925 | 737 | 741 | 66 | +4 dB |
| As the worst 40 m periods: 3 dB above the limit and overflow | 160 | 151 | 154 | 1 | −6 dB |

"Weak" are the messages that `fts` decoded in the clean recording with an SNR of −15 dB and below. The last column is the median over periods, as estimated by `jt9`.

- **Saturation as on 80 m takes away 36–38 % of the decodes** in all three decoders and four fifths of the weak signals. The SNR estimate of strong signals drops by 14 dB: on the series itself the strongest decode of the period has +4 dB in `jt9`.
- **Even clipped peaks cost 6–8 % of the decodes** and a third of the weak ones.
- **Overflow is worse than saturation.** At the same level it takes away a third of the decodes in `fts` and almost half in `jt9`; at the level of the 80 m series a ninth is left.
- **`fts` is more robust specifically to overflow:** 925 against 737 and 741, while on clean and on clipped audio the three decoders differ within 3 %. Hence its advantage on the 40 m series.

This is a model on other people's 20 m recordings, not a measurement at the station: only a new recording will show how many decodes come back on 80 m.

### The transceiver's AGC and the level on USB

The harmonics of the clipped signal lie above the cutoff of the receiver's filter (0.12–2.9 kHz), so the clipping happens in a stage after the filter: the output to USB, not the input circuits. The level at this output is set by the AGC.

The station has firmware 12.9 (R3DI, 9 September 2023); a description of the menu was found only for 4.9 (`https://ur4qbp.ucoz.ua/_fr/2/Manual_4.9.pdf`). A long press of MENU opens the engineering menu. During both spoiled series the defaults were set: AGC mode `AGC1` (the slowest), `AGC Limit` 62 % (in the description, "AGC level"; the firmware author advises no more than 66 % on the CQHAM forum), `RX Gain` 650 ("receiver gain"; according to the author's answers, the maximum AGC gain), `Usb Mode` AF, `PRE` and `ATT` off.

On 3 December the operator reduced `AGC Limit` to 33 % (the menu allows no lower) and tried `ATT`: in the morning on 30 m, where the transceiver's screen showed "ATT16", and in the evening on 40 and 80 m, where it showed "ATT24". The Windows slider was at 100, so the WSJT-X indicator showed the level of the transceiver's stream itself:

| Time, UTC | Band | Transceiver's S-meter | `AGC Limit` | `ATT` | WSJT-X indicator |
|---|---|---:|---:|---|---:|
| 07:00 | 30 m | −79…−81 dBm | 62 % | off | 75 dB |
| 07:03 | 30 m | −79 dBm | 33 % | off | 72 dB |
| 07:14 | 30 m | −75 dBm | 33 % | 16 dB | 67 dB |
| 07:21–08:51 | 20 m | −68 dBm at the start | 33 % | off | 69–74 dB, series `14074` |
| 08:52–13:23 | 20 m, FT4 | | 33 % | off | 60–76 dB, series `14080` |
| 13:26–14:33 | 15 m | | 33 % | off | 62–73 dB, series `21074` |
| 14:35–14:40 | 40 m | −56 dBm | 33 % | off | 70–71 dB |
| 14:41–14:44 | 40 m | −52 dBm | 33 % | 24 dB | 69–72 dB |
| 14:45–14:49 | 80 m | −58…−64 dBm | 33 % | off | 70–73 dB |
| 14:50–14:53 | 80 m | −57 dBm | 33 % | 24 dB | 62–71 dB |

- **`AGC Limit` is the level at which the AGC holds the signal peaks on USB, as a fraction of full scale.** In series `14074`, recorded at 33 %, the 99.9th percentile of the sample magnitude during transmissions lies at 29–34 % of full scale in each of the 362 files, for the whole hour and a half, and the largest sample of a file at 34–48 %, although the RMS changes by 4 dB from file to file. A band 11 dB louder on the S-meter gave the same level, and the evening 40 m, louder by another 12 dB, again the same: peaks at 31–33 % of full scale in every file without `ATT`. That leaves 6 dB to the end of the scale.
- **The AGC gain has an upper limit.** The level on USB is full while the signal in the passband after `ATT` is stronger than −82…−86 dBm; a weaker signal the AGC can no longer pull up, and the level follows it decibel for decibel. On 40 m with `ATT` (−52 − 24 = −76 dBm) the level is the same as without it, and after the switch-on the AGC restored the level within two seconds, so its slowness is not the cause. On 80 m (−57 − 24 = −81 dBm) the level is 1–2 dB lower, and in quieter periods 8 dB lower; on 30 m in the morning (−75 − 16 = −91 dBm), 5 dB lower. The same without `ATT` on a quiet band: on 15 m the level followed the band, 62–73 dB. The recording is simply quieter because of this.
- **On the evening of 2 December the AGC did not hold the level,** although, according to the operator, the same `AGC1` was set. At 62 % the peaks should have stayed at 62 % of full scale, and the RMS near −14 dBFS. Instead, the three files of the 40 m series that escaped clipping have the 99.9th percentile at 68–76 % of full scale and the largest sample at 96–99 %, and in the loudest periods of both series the mean level is 2–4 dB above the limit, that is 16–18 dB above the level the AGC should have held. Why is not established. The simplest explanation is that the AGC gain also has a lower limit, and the signals of the evening 40 and 80 m are stronger than it can compensate; there are no S-meter readings from that evening, so this is an assumption. The evening test of 3 December neither confirmed nor refuted it: at 14:35–14:53 UTC, at −56 dBm on 40 m, the AGC holds the level. For the same lower limit to produce the excess of 2 December, the band would have had to be louder by at least another 22 dB, −34 dBm on the S-meter. The spoiled series were recorded four to five hours later, at 18:25–20:12 UTC; the test does not cover that time of day.

Rule for the station: with the Windows slider at 100 and `AGC Limit` at 33 %, the WSJT-X indicator on a busy band stays at 69–74 dB while the AGC controls the level. If it is steadily above 75 dB, the AGC no longer holds, and `ATT` reduces the level: its 24 dB cover the excess of 2 December with a margin. Do not switch `ATT` on without need: the audio is clean without it, and on 40 m it seems to cost about 2 dB of sensitivity ("Evening test").

On a sparse or quiet band the reading moves more widely, 60–76 dB in the FT4 series and 62–73 dB on 15 m: lower when the passband holds only weak stations, and higher when it holds one loud one. A signal with a constant envelope has an RMS only 3 dB below the peak, so with peaks at 33 % of full scale the indicator reaches 78 dB without any clipping. Above 78 dB, it is no longer the AGC that holds the level.

The number on the indicator means something only with the slider at 100: on the clipped signal with the slider lowered it was "correct", 50 dB. The final check of a new series is `series_level.py`: there must be no jumps over 40,000 between adjacent samples (overflow), the correlation with the third harmonic must be no higher than 0.04 (saturation), and μ₄/σ⁴ must not be below 1.45. The third harmonic is read only where the strongest station holds less than 80 % of the band's power: in a period with one station there is nothing to compare.

### Sample rate of the transceiver's audio

The third fault of the sound path, and the most expensive: **the "Radio Receiver" input calls itself 48,000 Hz but delivers 48,177 samples per second (+0.368 %).** The "Radio Transmitter" output is honest: exactly 48,000. Windows sees both devices as 48 kHz, 2 channels, 16 bits. Found on 5 December 2026 at the lab, when `ft-station` listened to 40 m for 16 minutes (68 periods, 15:39:30–15:56:15 UTC) and all this time showed "some received audio was lost". The recordings of this test were made by `ft-station` itself ("Save all"); they lie in `bench-data/7074-fts-261205/` together with the live decodes and the times of events.

Four independent measurements:
- **Waterfall rows.** A row is made from every 750 samples after downsampling to 12 kHz: nominally 16 per second. In 938 s, 15,063 of them arrived, not 15,007: +0.371 %. The time was counted by the development machine's clock.
- **Windows flags.** WASAPI flagged a "discontinuity" in the input (`AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY`) in bursts of 13–17 packets exactly every 2.71 s (alternately 2.68 and 2.74 s), 345 times a minute. In 2.71 s one extra 10 ms packet accumulates: 10 ms / 2.71 s = 0.369 %. No audio was lost in the process: the recorded periods do not have a single gap.
- **The time it takes to fill a period.** 14.4 s of samples arrived in 14.359 s of the lab's clock, four periods in a row, to the millisecond.
- **Frame counter.** A separate program without a decoder opened both devices and for 150 s counted frames by the lab's clock: input 48,176.8 Hz (after the first minute it stays within 0.2 Hz), output 48,000.0 Hz. In this time there were 791 discontinuity flags on the input and none on the output.

Such a deviation comes from a codec clocked at 12.3333 MHz instead of 12.288 MHz: 12.3333 MHz / 256 = 48,176.95 Hz. This is a guess; only the rate was measured. The rate does not depend on the band, the day or the program: the WSJT-X recordings of 3 December on 20 m gain from the same correction in the same way (table below).

A second of the recording actually lasts 0.99633 s. An FT8 signal in the recording is 0.368 % longer and lower in frequency by the same amount: over the 12.64 s of a transmission 47 ms accumulate, almost a third of a symbol, and a decoder that found the start of the signal no longer hits the symbols by its end. This is how any program hears this station. Transmission is not affected: the transceiver takes the output at 48,000 Hz, and the station's own signal goes on the air correct.

What it costs is shown by the 68 lab periods, reread at different rates (`bench-data/scripts/true_rate.sh`; `fts`, series with memory):

| Copy samples per 12,000 of the recording | Remaining rate error | Fast wave | Both waves |
|---:|---:|---:|---:|
| 12,044 | +0.74 % | 2044 | 2146 |
| 12,022 | +0.55 % | 2268 | 2389 |
| 12,000, as recorded | +0.37 % | 2545 | 2679 |
| 11,978 | +0.18 % | 2908 | 3057 |
| 11,956 | 0 | 3406 | 3540 |
| 11,934 | −0.18 % | 2917 | 3067 |

The most decodes are exactly at the measured correction, and the peak is sharp: +32 % against the recording as is, and an error of 0.18 % in either direction already costs 13–14 %. So the rate has to be known to hundredths of a percent.

The same on the operator's WSJT-X recordings, series `14074`:

| | As recorded | With the true rate | |
|---|---:|---:|---:|
| `fts`, first 90 periods | 2939 | 3685 | +25 % |
| `fts`, all 362 periods | 12,383 | 16,373 | +32 % |
| `fts`, fast wave, 362 periods | 11,816 | 15,709 | +33 % |
| WSJT-X live (`ALL.TXT`) | 13,217 | | |
| `jt9 -M -N 4`, one process | 12,883 | | |

`jt9` and the JTDX decoder were measured on the reread recordings on 15 December 2026.

The peak on the WSJT-X recordings is in the same place as on the lab recordings. The first 90 periods of the series with different corrections: 12,000 (as recorded) — 2939, 11,978 — 3213, 11,956 — 3685, 11,934 — 3206.

FT4 gains less: 200 periods of series `14080` give 1124 messages as recorded and 1294 with the true rate (+15 %). Why less is not established: over a transmission 19 ms accumulate there, with a 48 ms symbol, that is, relatively no less than in FT8.

The fast phase does not get longer from this. On an idle machine, 90 periods of 20 m: on average 0.71 s and the longest 0.83 s as recorded, 0.70 and 0.87 s with the true rate; 68 lab periods: 0.77 and 0.87 s against 0.77 and 0.90 s.

False decodes (`decode-bench --false`, the same recordings reversed and mirrored):

| | Periods without signals | As recorded | With the true rate |
|---|---:|---:|---:|
| 20 m, series `14074` | 1086 | 25 | 28 |
| 40 m, lab recordings | 204 | 2 | 8 |
| FT4, 200 periods of `14080` | 600 | 0 | 0 |

On 20 m both lists contain the same three real messages (`UA6AUA R9SCJ LO63`, `M0MLS R9SCJ LO63`, `2E0XCC I3QDK JN65`): these transmitters produce a mirror copy of their own signal. In total, false decodes in FT8 go 27 → 36: a third more, as with the real messages, so relative to them the same, 0.18 %. The decoder is the same; only the audio is different.

The lab recordings with each correction from the table above, false decodes in 204 periods without signals: 12,044 — 3, 12,022 — 4, 12,000 — 2, 11,978 — 4, 11,956 — 8, 11,934 — 5. At the true rate there are the most of them, but the numbers are small, and on 20 m the difference (25 and 28) is within the spread. A guess, not measured separately: a reversed signal on audio with the true rate has the right tone spacing and symbol length, so more candidates reach the decoder. The decoder works on such audio at any station with an honest sound card, so for further changes the baseline is the numbers in the right column.

Since 5 December 2026 `ft-station` measures the card's rate itself, on the input and on the output, and works at it. Its own converter at 48,177 Hz gives 3538 messages on the lab recordings, at the nominal 48,000 Hz 2687. WSJT-X and JTDX do not measure the card's rate.

The same evening a new build listened to 40 m at the lab for five minutes: within 21 s it named the input ("48179 Hz"), and the 16 periods it recorded after that give on the bench 880 messages as they are, 677 with the correction applied once more and 686 with the correction in the opposite direction. These recordings already have the true rate; they are in `bench-data/7074-fts-261205-true-rate/` (18 periods, the first two recorded before the correction).

For the bench, the series are reread by `bench-data/scripts/true_rate.sh SAVE_DIR COPY_DIR`: copies of the same length, 11,956 samples for every 12,000 of the recording.

Live, next to WSJT-X, the same is seen. On 17 December on 40 m each decoder finds 29–32 % more on the `ft-station` recording than on the WSJT-X recording of the same 32 periods ("Live next to WSJT-X: 40 m, lab, 17 December 2026").

## Series `7074`: FT8, 40 m, 2 December 2026

170 consecutive periods without gaps, 18:25:30–19:07:45 UTC, 7.074 MHz, 180,000 samples at 12 kHz each. The clock is synchronized: the median DT of the decodes is 0.2 s. `ALL.TXT` has 2672 messages for these periods.

Live, the fork's multithreaded decoder was running, that is, the JTDX decoder (`lib/ft8var`): the same decoder run over the recordings as one process gives 2573 of these 2672 messages.

The file `261202_182615.wav` is corrupt: audio only in the first second, then zeros, although 13 messages were decoded live in this period.

### The audio input is overloaded

The median RMS of the recordings is −7.0 dBFS, which is 83 dB on the WSJT-X indicator. The Windows slider was at the top, so both faults of the sound path acted: the transceiver's stream saturated, and WSJT-X overflowed on it. Overflowed samples are in 166 files out of 169. The louder the period, the more of them and the fewer decodes in it, equally for all decoders:

| RMS, dBFS | Periods | Of them even | μ₄/σ⁴ | At 3.6–5.4 kHz relative to the band, dB | Jumps over 40,000 | `fts` | `jt9` | `jt9-mt4` | Live |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| −13.9…−12 | 6 | 2 | 2.9 | −44 | 0–2 per file | 24.2 | 23.3 | 24.3 | 29.7 |
| −12…−9 | 33 | 11 | 2.8 | −18 | 0.2 % | 24.0 | 22.2 | 23.2 | 27.6 |
| −9…−6.5 | 53 | 22 | 2.5 | −9 | 2.2 % | 19.5 | 15.5 | 15.6 | 18.7 |
| −6.5…−4.5 | 53 | 26 | 2.0 | −4 | 9.6 % | 8.9 | 6.5 | 6.6 | 8.9 |
| −4.5…−3.2 | 24 | 24 | 1.5 | +1 | 31 % | 3.7 | 3.2 | 3.2 | 4.5 |

Decodes are the average per period. The three level columns are the median over the files of the group, the same quantities as in the table of the sound path model.

In the quietest periods the audio is clean: the distribution is Gaussian, and outside the passband it is empty. In the loudest, every third sample overflowed, and there is more power outside the passband than in it; the same garbage lies on the signals too. All 24 worst periods are even (:00 and :30): live, 11.0 messages on average were decoded in even periods against 20.5 in odd ones. Three periods (`184100`, `184430`, `185530`) were not made out by any of the decoders run on the files.

So the series measures above all the work on an overflowed input. Considered clean here are the 39 periods with RMS below −9 dBFS, where no more than 1.4 % of the samples overflowed; the numbers below are given both for the whole series and for them. Only three files have no overflows at all: `185845`, `185915`, `190015`.

### Decoders

| Decoder | 170 periods | 39 clean | Distinct texts | Stations |
|---|---:|---:|---:|---:|
| `fts`, fast wave | 2463 | 916 | | |
| `fts`, both waves | 2530 | 936 | 1198 | 256 |
| `jt9 -d 3` | 2116 | 874 | 1045 | 244 |
| `jt9 -M -N 4`, each file in a separate process | 2163 | 913 | 1044 | 242 |
| `jt9 -M -N 4`, all files in one process | 2603 | 1059 | 1124 | 244 |
| WSJT-X live (`ALL.TXT`) | 2672 | 1089 | 1131 | 244 |

"Stations" are the distinct sender callsigns heard by this decoder in at least two periods or also by another decoder. A callsign that occurred once and nowhere else is not counted: false decodes hide among such. The three rows with `jt9 -M` and live decoding are one and the same decoder, so they do not confirm one another.

The fast wave of `fts` takes 0.54 s on average, the longest 0.78 s: all 170 periods fit within the 1 s deadline.

- **`fts` against decoders without memory.** On the whole series `fts` gives 20 % more than `jt9` and 17 % more than `jt9 -M` file by file, on clean periods 7 % and 2.5 %. The advantage grows with the share of overflowed samples (the third and fourth rows of the level table), and the model of the sound path reproduces it ("What it costs"). On `testdata/` and on the 80 m series, where there are no overflows, the same decoders differ within 2 %. Why `fts` is more robust to such garbage is not established; for a station in working order it does not matter.
- **`fts` against the JTDX decoder with memory.** Fewer decodes: 2530 against 2603, on clean periods 936 against 1059. More stations: 256 against 244; twelve confirmed stations are heard only by `fts`, one only by JTDX.

### What memory between periods gives

The bench runs `jt9` as a separate process for each file. If it is given all files of the series in one run, the JTDX decoder keeps between them the same as in live operation: the decodes of the previous periods of each parity and the accumulated symbols (`lib/ft8var/ft8_mod1.f90`). The difference between the two runs is the contribution of memory, measured on the same decoder and the same audio.

2163 messages without memory, 2603 with it: 442 added, 2 disappeared. That is +20 %, on clean periods +16 %.

Almost only repeats are added. The same text on the same frequency in two neighbouring periods of the same parity was decoded 734 times without memory, 1165 times with it. Distinct texts increased by 80, stations by two. Memory does not find new stations; it holds the ones already heard for longer.

Whether these repeats are real was checked with a control run. Every second period of each parity was shifted up in frequency by 100 Hz, and the sequence was decoded in one process. Memory then points to a frequency where this signal no longer is: if the decoder "repeats" a text there, it made it up. Of the 2154 texts the decoder remembered from the previous period, one was repeated at the old frequency; at the true one, shifted together with the signal, 731, as many as without memory. That is, memory by itself does not produce decodes: for a repeat to appear, the signal has to be on the air.

### Decodes marked `a9` make mistakes

The multithreaded decoder prints after the text the number of the a priori type with which the decode was found: nothing for zero, `a1`–`a8`, and for everything from 9 up `a9`, including 99, "type not set" (`decoder.f90`, `ft8_decodedvar`; `ft8bvar.f90:83`). Which path of the decoder leaves `a9` was not traced in the code. By their behaviour, these are decodes assembled from what was on this frequency in the previous period of the same parity: in 104 of 156 the same text, in 40 the same two callsigns with a different ending. Without memory they are 1 % (20 of 1553 on `testdata/`), with memory on this series 6 %. The contribution of memory splits by marks as follows:

| Mark | Decodes | Of them added by memory | A decoder without memory has the same text | From the same sender it has a different text | The sender is not heard there |
|---|---:|---:|---:|---:|---:|
| none | 2393 | 296 | 2199 | 0 | 194 |
| `a1` | 54 | 7 | 53 | 0 | 1 |
| `a9` | 156 | 139 | 31 | 13 | 112 |

"A decoder without memory" is `fts`, `jt9` or `jt9 -M` file by file on the same period and the same frequency.

Among the decodes without a mark, not one is refuted. Among the `a9` decodes, 13 of the 44 that could be checked against something are refuted, that is 30 %; the other 112 there is nothing to check against. The only false repeat of the control run also has the `a9` mark. The same in `ALL.TXT`: 159 `a9` decodes, 11 of the 41 checked are refuted.

The errors look plausible, because they are made up of callsigns that were heard:

```
190215  1588 Hz  HA1BF EI3KE IO63     all decoders
190215  1589 Hz  CQ EI3KE IO63        a9: EI3KE is already answering HA1BF
190315  1588 Hz  HA1BF EI3KE R+03     fts
190315  1588 Hz  CQ EI3KE IO63        a9
190345  1588 Hz  HA1BF EI3KE 73       all decoders

190230  2688 Hz  IZ1HJU G7RAU -04     all decoders
190300  2688 Hz  UZ5CA G7RAU +00      all decoders
190300  2688 Hz  IZ1HJU G7RAU -23     a9: G7RAU is already working UZ5CA

185315   488 Hz  EP2AES UR3HC R-12    all decoders
185415   488 Hz  YT2TW UR3HC R-15     fts
185415   488 Hz  EP2AES UR3HC R-15    a9: the right report, the wrong partner
```

### False decodes of `fts`

`decode-bench --false` makes 510 periods without signals out of the series and finds 13 false decodes in them: 5 on the reversed recordings, 1 on the mirrored ones, 7 on the reversed and mirrored ones; 11 came from the fast phase, 2 from the pass over the residual. That is 2.5 per hundred periods; on `testdata/` it was 4 in 189, that is 2.1. The longest fast phase on these periods is 0.92 s.

```
CQ R72ODH JR57                     CQ FV1KLC MJ25
RC7MOB O44YVK R IO08               ZE9YNA 2B3HEN/P JF80
UI0SYI <...> OE34                  WV5OY/P U09ZKY/P R ME12
7O0ZTK C19FDP/P R AI69             LF7OPE DF4KEW R 599 5556
M91EMG/P GY4DAZ MM55               9Z5TBU 3D8DHG 539 3957
CQ TI3UVG JM95                     XM7NWO RR73; V66NFL <...> -30
3J8PYG/P I97LWT R LR76
```

In ten of the thirteen, the locator lies in the ocean, in the Arctic or far from the prefix's country; the remaining three are RTTY contest exchanges and a DXpedition `RR73;`. Noticing this does not need a callsign database.

On the real recordings the same is seen in the callsigns that occurred once and nowhere else: `fts` has 28 such senders, `jt9` 3, the JTDX decoder 5–7. Not all of them are false (`CQ F4LZK JN05`, `CQ EA5OL IM99` look like real weak signals), but `FJ3RKQ SV6QVY R RQ76`, `CQ WV9WLW AA02`, `AG1QLU 3A3ZEO IN94` and `7U0PQZ S52AX 549 1687` are of the same kind as those in the list above. Of the 251 `fts` decodes that no other source has, 79 are confirmed by the same text in a neighbouring period in another decoder, in 134 all callsigns are known from other decoders' decodes, in 15 some of them, in 21 none; two more are `YT2TW UR3HC R-15` and `HA1BF EI3KE R+03` from the examples above.

### How it was measured

```sh
B=./target/release/decode-bench
J=~/Documents/Projects/wsjtx/build/linux/jt9
D=$PWD/bench-data/7074

(cd $D && sha256sum -c SHA256SUMS)
$B --jt9 $J --csv own.csv $D/save                 # three decoders, each file separately
$B --false $D/save                                # fts false decodes
(cd "$(mktemp -d)" && $J -8 -d 3 -L 200 -H 3000 -M -N 4 $D/save/*.wav)   # JTDX with memory
```

Messages are compared as text: hashed callsigns `<...>` are reduced to `<>`, AP marks are dropped. The comparison with `ALL.TXT`, the breakdown by marks, the audio levels and the control run were done with scripts from `bench-data/scripts/`; they are not in the repository. The 100 Hz shift in the control run is a cyclic shift of the spectrum of the whole recording by 1500 bins, with the amplitude halved; 84 files out of 170 were shifted. `jt9 -M` is not deterministic (on `testdata/` runs differ by 1–3 messages), and each one-process run was done once.

There is no ground truth for these recordings. `ALL.TXT` and the run with memory are not a reference: they contain false `a9` decodes.

## Series `3573`: FT8, 80 m, 2 December 2026

151 consecutive periods without gaps, 19:35:15–20:12:45 UTC, 3.573 MHz. The clock is synchronized: the median DT of the decodes is 0.2 s. `ALL.TXT` has 3946 messages for these periods, 26 per period. Live, the same JTDX decoder was running: a run over the recordings in one process gives 3855 of them.

### The level is right, the signal is clipped

Before the series the level was reduced with the "Microphone level" slider in Windows. The RMS of the recordings is −40.6 dBFS, which is 50 dB on the WSJT-X indicator; the largest sample of the series is 30 dB below full scale, there are no overflows. The first five files, up to 19:36:30, are 4–5 dB louder: the slider was still being moved.

The signal, however, was clipped before the slider, in each of the 151 recordings:

- **The signal's third harmonic is in place:** correlation 0.58, 0.13 in the cleanest file of the series, while in clean recordings it is no more than 0.04. The mean level is 2–4 dB above the limit of the transceiver's stream ("The station's sound path").
- **The products are there only together with the signals.** At 3.6–5.4 kHz, −17 dB relative to the band during transmissions, −42 dB in the pause at the end of the period; in clean recordings it is −44…−52 dB there even during transmissions.
- **The distribution of samples is flatter than happens on the air:** μ₄/σ⁴ 1.50, although the strongest station holds only 29 % of the band's power; clean recordings with such a share give 2.7. In 53 recordings the measure is lower than for a sine wave, down to 1.15: the waveform is clipped almost to a square wave.
- **The clipping ceiling moved together with the slider** at 19:36:30, by 4.8 dB: the clipping is done by what comes before the slider.

In the pause (13.6–14.6 s) the band is 24 dB quieter than during transmissions, and the distribution there is not clipped.

### Decoders

| Decoder | 151 periods | Distinct texts | Stations |
|---|---:|---:|---:|
| `fts`, fast wave | 3298 | | |
| `fts`, both waves | 3352 | 1674 | 233 |
| `jt9 -d 3` | 3346 | 1660 | 233 |
| `jt9 -M -N 4`, each file in a separate process | 3378 | 1651 | 231 |
| `jt9 -M -N 4`, all files in one process | 3914 | 1780 | 231 |
| WSJT-X live (`ALL.TXT`) | 3946 | 1791 | 232 |

The fast wave of `fts` takes 0.66 s on average, the longest 0.83 s: all periods fit within the 1 s deadline.

- **The three decoders without memory give the same:** 3352, 3346 and 3378, a difference within 1 %. The 17–20 % advantage of `fts` seen on the 40 m series is not here. After the change described in the section "Callsigns with four digits", `fts` has 3429 here.
- **`fts` against the JTDX decoder with memory.** Fewer decodes: 3352 against 3914. As many stations: 233 against 231; four confirmed stations are heard only by `fts`, three only by JTDX.

### What memory between periods gives

3378 messages without memory, 3914 with it: 549 added, 13 disappeared. That is +16 %. As on 40 m, repeats are added: the same text on the same frequency with one period in between was decoded 1194 times without memory and 1681 times with it. There are 129 more distinct texts; no stations were added.

| Mark | Decodes | Of them added by memory | A decoder without memory has the same text | From the same sender it has a different text | The sender is not heard there |
|---|---:|---:|---:|---:|---:|
| none | 3606 | 381 | 3294 | 2 | 310 |
| `a1` | 126 | 17 | 113 | 0 | 13 |
| `a9` | 182 | 151 | 35 | 18 | 129 |

Among the `a9` decodes, 18 of the 53 checked are refuted, 34 %; in `ALL.TXT`, 24 of 52. In 16 cases of 18 it is the `CQ` of the previous period from a station that is already answering someone, and the decoder prints the real message right there:

```
194615  1747 Hz   +2 dB  4Z5AV YL2SW -16       all decoders
194615  1747 Hz   −5 dB  CQ YL2SW KO27         a9
195430  2595 Hz   +4 dB  E70SZ SQ8AA KN19      all decoders
195430  2595 Hz  −18 dB  CQ SQ8AA KN19         a9
```

The decoder printed `CQ SQ8AA KN19` this way four periods in a row while SQ8AA was calling E70SZ.

On this series decodes without a mark are wrong too: these are the first two examples below; the third is an `a9` of the live decoding. In all three, the memory is contradicted by a decoder without it, and by the course of the QSO that decoder is right:

```
200045  1528 Hz  CQ SP6LHT JO80          all decoders
200115  1527 Hz  SP9UH SP6LHT JO80       fts, jt9
200115  1528 Hz  CQ SP6LHT JO80          JTDX with memory, no mark
200145  1529 Hz  SP9UH SP6LHT R-15       all decoders

200115  2386 Hz  R3DCA YL3CW R-08        all decoders
200145  2385 Hz  R3DCA YL3CW 73          fts
200145  2385 Hz  R3DCA YL3CW RR73        JTDX with memory, no mark: after R-08 stations send 73

195330  1960 Hz  OK2UPG OK2ZUZ 73        all decoders
195400  1958 Hz  SP6LHT OK2ZUZ JN89      fts
195400  1960 Hz  OK2UPG OK2ZUZ RR73      live, a9
195430  1960 Hz  SP6LHT OK2ZUZ R+00      all decoders
```

In the first example the JTDX decoder without memory did not make out the −6 dB signal at all, and with memory it printed the text of the previous period in its place.

### False decodes of `fts`

`decode-bench --false` makes 453 periods without signals out of the series and finds 14 false decodes in them: 4 on the reversed recordings, 1 on the mirrored ones, 9 on the reversed and mirrored ones; 13 came from the fast phase, 1 from the pass over the residual. That is 3.1 per hundred periods against 2.5 on the 40 m series. The longest fast phase on these periods is 0.77 s in two runs on an idle machine. In two other runs unrelated computations were running alongside, and it reached 1.18 and 1.24 s: the margin to the deadline here is about a quarter of a second, and a neighbouring load eats it up.

```
LS3BCJ 1D4EJN/P ER62               SN2ELI <...> BH91
CQ HM4WGU MM16                     GF6JYD O00RMZ R MQ27
CQ 0T9YUX LG48                     CQ EZ6CJP JB84
CQ B94UNA JI41                     <...> ZQ6YDF BF57
CQ J29DJF DI14                     CQ CG4VMR DN07
AJ4BAC MR9VQR 8D ONE               84Y/6D7VMA 43
R6PMK?ANCR6KG                      20AA38E20020E5824C
```

In nine, the locator lies in the ocean, in the Arctic or Antarctica, or far from the prefix's country. Four more are two free texts, telemetry and a Field Day exchange, which are almost never seen on 80 m. One does not give itself away by its locator: `CQ CG4VMR DN07`, a Canadian prefix and a square near the border.

On the real recordings, the senders that occurred once and nowhere else number 5 in `fts`, 4 in `jt9`, 3–5 in the JTDX decoder. There are 24 `fts` decodes that no other source has: five are confirmed by the same text in a neighbouring period in another decoder, in twelve all callsigns are known from other decoders' decodes, two are `R3DCA YL3CW 73` and `SP6LHT OK2ZUZ JN89` from the examples above, where the memory of JTDX is wrong. The remaining five look false: `CQ 5A9CYL LG83`, `CQ XG0TIO EF00`, `CQ 6T1EPN CN08`, `<...> S29ZLC R RM62`, `<...> CY7RTX RC56`, all with locators in the ocean.

### How it was measured

The same way as the 40 m series, with `D=$PWD/bench-data/3573`. There was no control run with a frequency shift here. Scripts from `bench-data/scripts/`:

```sh
P=bench-data/scripts
python3 $P/series_summary.py $D own.csv seq.txt        # decoders, memory, marks; seq.txt is the output of jt9 -M in one process
python3 $P/series_limiter.py "80 m=$(echo $D/save/*.wav | tr ' ' ,)"            # kind of limiting
python3 $P/series_share.py "80 m=$(echo $D/save/*.wav | tr ' ' ,)"              # sample distribution and the share of the strongest station
python3 $P/series_overload.py ~/Documents/Projects/wsjtx/lib/fil4.f90 out 3 35 testdata/ft8/ft8_lib/20m_busy/*.wav   # model of the sound path
python3 $P/overload_cost.py dir lin sat+3 wrap+3       # cost of limiting: the bench on the model variants
```

## Series `14074`: FT8, 20 m, 3 December 2026

362 consecutive periods without gaps, 07:21:00–08:51:15 UTC, 14.074 MHz: an hour and a half of the daytime band. The clock is synchronized: the median DT of the decodes is 0.2 s. `ALL.TXT` has 13,217 messages for these periods, 36.5 per period, from 19 to 55. Live, the same JTDX decoder was running: a run over the recordings in one process gives 12,760 of them.

This is the first recording after the changes at the station: `AGC Limit` 33 %, `AGC1`, `PRE` and `ATT` off, the Windows slider at 100. The transceiver's S-meter showed −68 dBm at the start of the recording.

At first only the first 34 periods of the series existed, up to 07:29:15: the variants of the sound path model in the section on memory were made on them. The `fts` numbers here were taken after the change from the section "Callsigns with four digits".

### The audio is clean

- **No overflows:** not a single jump over 40,000 between adjacent samples in any of the 362 files.
- **No third harmonic:** correlation 0.01, per file from 0.00 to 0.03; in clean recordings no more than 0.04, on the 80 m series it was 0.58.
- **The distribution of samples is that of a clean sum:** μ₄/σ⁴ 2.62, the strongest station holds 42 % of the band's power, the deviation from 3 − 1.5·s² is −0.08. The measure does not drop below 1.45 in any file.
- **Outside the receiver's passband it is empty:** at 3.6–5.4 kHz during transmissions −72 dB relative to the band, per file from −83 to −60; on the 80 m series it was −17 dB.
- **The SNR estimate of strong signals is back:** the strongest decode of the period in `jt9` has +18 dB (median) against +4 dB on 80 m.

The RMS during transmissions is −19.1 dBFS, per file from −20.5 to −16.2: on the WSJT-X indicator this is 69–74 dB. The largest sample of the series is 48 % of full scale. Over the hour and a half the level did not move: the signal peaks sit at 29–34 % of full scale in every file.

### Decoders

| Decoder | 362 periods | Distinct texts | Stations |
|---|---:|---:|---:|
| `fts`, fast wave | 11,026 | | |
| `fts`, both waves | 11,286 | 4653 | 649 |
| `jt9 -d 3` | 10,944 | 4558 | 648 |
| `jt9 -M -N 4`, each file in a separate process | 11,572 | 4670 | 635 |
| `jt9 -M -N 4`, all files in one process | 12,883 | 4896 | 637 |
| WSJT-X live (`ALL.TXT`) | 13,217 | 4988 | 644 |

The fast wave of `fts` takes 0.71 s on average, no more than 0.82 s in 95 % of periods, the longest 0.90 s. All periods fit within the 1 s deadline, but on the busiest ones the margin is only 0.1 s.

- **`fts` is steadily ahead of `jt9`:** +3.1 % on the series, and in each of the ten windows of 36 periods from +1.9 to +4.2 %. The JTDX decoder without memory gives another 2.5 % more than `fts`, but unevenly: by window from −1.1 to +6.4 %. Of the union of the three decoders without memory, 12,086 messages, `fts` has 93.4 %, `jt9` 90.6 %, the JTDX decoder 95.7 %.
- **`fts` against the JTDX decoder with memory.** 12 % fewer decodes: 11,286 against 12,883. No fewer stations: 649 against 637; twelve confirmed stations are heard only by `fts`, four only by JTDX.
- **Two stations with a year in the callsign,** `R1941MB` and `R1941OM`, gave 131 decodes in the hour and a half, and all of them appeared in `fts` only after the change from the section "Callsigns with four digits"; before it there were 11,115 decodes on this series.

### What memory between periods gives

11,572 messages without memory, 12,883 with it: 1370 added, 59 disappeared. That is +11 %, by windows of 36 periods from +8 to +14 %. Live decoding, where memory is filled even before the recording starts, gives 13,217, that is +14 %. What is added, as before, are repeats: the same text on the same frequency with one period in between was decoded 4908 times without memory and 6234 times with it; there are 226 more distinct texts, two more stations.

The first 34 periods, with which the series began, gave +8 %: this is the smallest gain among the ten windows, so the first estimate was too low. The warm-up of memory has nothing to do with it. Started from an empty state on two windows from the middle of the series, the decoder falls short only in the first 12 periods, by 10 and 19 decodes, and after that gives the same as in the run over the whole series: +10.3 % against +11.1 % on one window and +12.3 % against +13.8 % on the other.

Someone else's clean series fits within the same limits: on the 38 consecutive periods of `20m_busy` from `testdata/` the same decoder has 1095 messages without memory and 1176 with it, +7 %.

Part of the difference between the series is explained by the spoiled audio itself. The first 34 recordings were passed through the model of the sound path, and on each variant the bench and the one-process run were repeated; `fts` here is still from before the change about callsigns with four digits:

| Variant | `fts` | `jt9` | JTDX, each file separately | JTDX, in one process | Contribution of memory |
|---|---:|---:|---:|---:|---:|
| Clean recording | 976 | 969 | 1004 | 1081 | +8 % |
| As the average 40 m periods: level 6 dB below the limit and overflow | 656 | 558 | 563 | 614 | +9 % |
| As on 80 m: level 3 dB above the limit | 515 | 512 | 519 | 585 | +13 % |

Clipped and overflowed audio takes from a third to a half of the decodes away from the decoders without memory, as on other people's recordings ("What it costs"), and memory returns about as many messages as on the clean audio: 52–66 against 80. Its share grows because what it is compared with shrinks. The evening series gave +16 % and +20 %: this is more than any window of the clean series, but the difference is not twofold, and part of it comes from the spoiled audio itself.

| Mark | Decodes | Of them added by memory | A decoder without memory has the same text | From the same sender it has a different text | The sender is not heard there |
|---|---:|---:|---:|---:|---:|
| none | 12,046 | 986 | 11,180 | 8 | 858 |
| `a1` | 291 | 34 | 266 | 0 | 25 |
| `a9` | 546 | 350 | 213 | 55 | 278 |

Among the `a9` decodes, 55 of the 268 checked are refuted, one in five; in `ALL.TXT`, 57 of 240. Without a mark, eight are refuted. Of these 63 errors, 47 are a text of the same sender from one of the three previous periods of the same parity on the same frequency. By content:

- 35 — the `CQ` of a station that is already answering someone;
- 13 — a reply or report of a station that is already calling `CQ` again;
- 13 — the previous partner, when the station is already working another;
- 2 — a different report or stage of the same QSO.

Three examples from the start of the series:

```
072230   860 Hz   −9 dB  CQ RU3FM KO85            fts and JTDX
072300   860 Hz   −8 dB  YO5OHT RU3FM KO85        JTDX without memory
072300   860 Hz  −10 dB  CQ RU3FM KO85            a9
072330   860 Hz   −2 dB  YO5OHT RU3FM KO85        all decoders

072715  2210 Hz   −5 dB  CQ 4X1UF KM72            all decoders
072745  2210 Hz   −3 dB  SQ1DOZ 4X1UF -07         all decoders
072745  2210 Hz  −22 dB  CQ 4X1UF KM72            a9

072615   572 Hz  −16 dB  BA5AG EA5ET -04          all decoders
072645   572 Hz  −16 dB  BA5AG EA5ET -05          fts, jt9, JTDX without memory
072645   572 Hz  −18 dB  BA5AG EA5ET RRR          JTDX with memory, no mark
```

In the first example memory not only added a false decode but also took away a real one: without it the same decoder made out `YO5OHT RU3FM KO85`. The third error has no mark, and it is not a repeat: the decoder printed the message that comes next in the course of the QSO, which the station did not transmit.

### False decodes of `fts`

`decode-bench --false` makes 1086 periods without signals out of the series and finds 25 decodes in them: 7 on the reversed recordings, 10 on the mirrored ones, 8 on the reversed and mirrored ones; 22 came from the fast phase, 3 from the pass over the residual. The longest fast phase on these periods is 0.78 s.

Three of the 25 are not false: `UA6AUA R9SCJ LO63`, `M0MLS R9SCJ LO63` and `2E0XCC I3QDK JN65`, all on the mirrored recordings. These are real transmissions, received as a frequency-inverted copy of the signal. `I3QDK` in the same period is also decoded the ordinary way, at 635 Hz with +15 dB, while its copy lies at 308–352 Hz and, by the decoder's estimate, is 34 dB weaker. `R9SCJ` is not in the receiver's passband at all, but `M0MLS`, which it answers, had called `CQ` twice before that. The copies are made not by the receiver but by the transmitters of individual stations. There is no copy offset common to the strong signals of the series. With `I3QDK` and `RZ7KR` the copy accompanies their own transmissions with different texts, while the stations answering them on the same frequency do not have it. So the mirrored variant of `--false` is not entirely free of signals: a transmitter with such a copy gives a real decode in it.

The remaining 22 are 2.0 per hundred periods against 2.5 on 40 m and 3.1 on 80 m. Ten can be seen by the message type: telemetry, free text, RTTY contest and Field Day exchanges, the DXpedition `RR73;`. In twelve the locator lies in the ocean, in the Arctic or Antarctica, or far from the prefix's country: `CQ 0U3UTD JH21` (Atlantic), `CQ MY0FEO CB51` (Antarctica), `CQ 7X1RSO LH40` (Algerian prefix, square in Madagascar), `CQ YN2MB DO16` (Nicaragua, square in Alberta).

On the real recordings, the senders that occurred once and nowhere else number 14 in `fts`, 10 in `jt9`, 15–19 in the JTDX decoder. There are 105 `fts` decodes that no other source has: 46 are confirmed by the same text in a neighbouring period in another decoder, in 42 all callsigns are known from other decoders' decodes, in three some of them, in one the other decoders hear a different text from this sender. The remaining 13 look false, and all are given away by the same signs: `CQ 6E1UPJ FG26`, `CQ SV1ZDA HR78`, `KW6ZXB BE1DQT 529 1735`, `5Q5QCU <...> 2H ONN`.

### How it was measured

The same way as the 80 m series, with `D=$PWD/bench-data/14074`; there was no control run with a frequency shift. The audio check, the analysis and the model variants:

```sh
python3 $P/series_level.py $D                              # overflow, third harmonic, sample distribution
python3 $P/series_windows.py $D own.csv seq.txt            # decoders and the contribution of memory by windows of 36 periods
python3 $P/series_refuted.py $D own.csv seq.txt            # what memory prints when it is wrong
python3 $P/series_image.py $D own.csv                      # inverted copies of strong signals: receiver or transmitters
python3 $P/series_overload.py ~/Documents/Projects/wsjtx/lib/fil4.f90 wrap-6 -6 0 $D/save/*.wav  # as the average 40 m periods
python3 $P/series_overload.py ~/Documents/Projects/wsjtx/lib/fil4.f90 sat+3 3 35 $D/save/*.wav   # as on 80 m
```

The model variants were made from the first 34 recordings. The memory warm-up is the same one-process run on 36 files from the middle of the series: 07:48:00–07:56:45 and 08:15:00–08:23:45. On each variant and on `20m_busy`, the same bench and the same one-process run. For this the `20m_busy` recordings were copied under names with a time, in steps of 15 s (`000000_120000.wav`, `000000_120015.wav`, …): `jt9` takes the period's time, and with it the parity, from the file name.

## Series `14080`: FT4, 20 m, 3 December 2026

2175 consecutive periods without gaps, 08:52:07.5–13:23:52.5 UTC, 14.080 MHz: four and a half hours of the daytime band, 72,576 samples per file. The clock is synchronized: the median DT of the decodes is 0.1 s. `ALL.TXT` has 15,317 messages for these periods, 7.0 per period, from 1 to 17. The station is set up the same as for series `14074`: `AGC Limit` 33 %, `ATT` off, the Windows slider at 100.

Live, the standard FT4 decoder from WSJT-X was running: the fork has the JTDX decoder only for FT8 (`lib/decoder.f90`, the condition `lmultift8 .and. nmode.eq.8`). Between periods it remembers only the table of callsign hashes, so `jt9` run over the whole series in one process gives the same 15,504 messages as with a separate process for each file. The live decoder takes its search band from the Wide Graph; at the station it is 200–5000 Hz: `jt9 -5 -d 3 -L 200 -H 5000` reproduces all 15,317 live messages and adds nine more. What such a band costs is described below.

FT4 periods start on the half second. WSJT-X names the file with the time rounded (`085208`) and writes it to `ALL.TXT` truncated (`085207`); here everything is matched by the number of the period in the day. The `fts` numbers were taken after the change from the section "Callsigns with four digits".

### The audio is clean

- **No overflows:** not a single jump over 40,000 between adjacent samples in any of the 2175 files.
- **The AGC holds the peaks at the same place as on FT8:** the 99.9th percentile of the sample magnitude is not above 34 % of full scale in any file; in periods with only weak stations it drops to 10 %. The largest sample of the series is 65 % of full scale.
- **The distribution of samples is that of a clean sum:** μ₄/σ⁴ 2.39, the deviation from 3 − 1.5·s² is +0.01. The smallest value is 1.51, as for a sine wave: in such a period there is one station in the passband.
- **Outside the receiver's passband it is empty:** −76 dB relative to the band, per file from −87 to −51.
- **There is no third harmonic where it can be looked for.** The FT4 band is sparse: the strongest station holds 64 % of the band's power (median), and in 397 files over 90 %. In the 1492 files where its share is below 80 %, the correlation is 0.01 and no higher than 0.04. It is higher, up to 0.12, only in 31 files, and in each of them one station holds 84 % of the power or more: its third harmonic lies outside the 3.3–5.5 kHz stretch where the check compares the recording with the rebuilt cos 3φ. In four such files the station sits at 660–780 Hz, and the harmonic falls into the receiver's passband: there it is no stronger than −51 dB relative to the signal.

Over these hours the WSJT-X indicator showed 60–76 dB. It is above 75 dB in 74 files, and in each of them one station holds at least 95 % of the band's power, while the peaks sit at the same 34 % of full scale: this is a signal with a constant envelope, not clipping.

### Decoders

| Decoder | 2175 periods | Distinct texts | Stations |
|---|---:|---:|---:|
| `fts`, fast wave | 15,390 | | |
| `fts`, both waves | 15,507 | 6652 | 498 |
| `jt9 -d 3`, band 200–3000 Hz | 15,504 | 6702 | 496 |
| WSJT-X live (`ALL.TXT`), band 200–5000 Hz | 15,317 | 6626 | 492 |

The fast wave of `fts` takes 0.05 s on average, no more than 0.08 s in 95 % of periods, the longest 0.10 s; both phases together take no longer than 0.13 s. That is a tenth of the 1 s deadline.

- **`fts` and `jt9` give the same:** 15,507 and 15,504 messages, by windows of 240 periods (half an hour) from −1.6 to +1.3 %. 15,178 in common; each has its own 2 %, 329 and 326. Stations: 498 and 496, and not one confirmed station that only one of the two hears.
- **The pass over the residual adds 117 messages,** 0.8 %: this is the difference between the fast wave and both waves.
- **The live decoder has 1.2 % fewer,** because it searched in a wider band; the next subsection is about this.
- **None of the decoders has memory between periods for FT4,** so there is nothing to measure its contribution with here.
- **Station `R1941MB` also worked in FT4:** `CQ R1941MB` was decoded twice, by both decoders.

### The search band and the receiver's filter

The receiver's filter ends at 2.9 kHz, while the WSJT-X Wide Graph at the station shows up to 5 kHz, and the decoder searches in everything it shows: `nfb = min(5000, right edge of the Wide Graph)` (`widgets/mainwindow.cpp:5522`, `widgets/widegraph.cpp:290`; "F Low" and "F High" apply only to FST4). The same series with different upper edges of the band, the lower edge 200 Hz:

| Upper edge, Hz | `fts` | `jt9` |
|---:|---:|---:|
| 3000 | 15,507 | 15,504 |
| 3500 | 15,321 | 15,234 |
| 4000 | 14,511 | 14,383 |
| 4500 | 15,145 | 15,080 |
| 5000 | 15,409 | 15,326 |

Both decoders behave the same, because `mfsk-core` follows WSJT-X here. The FT4 decoder divides the spectrum by a noise baseline and takes candidates where the ratio exceeds 1.18. The baseline is a single fourth-degree polynomial fitted in decibels to the lower envelope of the whole search band (`lib/ft4/ft4_baseline.f90`, in the library `engine/ft4_coarse.rs`). Beyond the receiver's filter the spectrum drops by 76 dB, and the polynomial, drawn through this cliff, bends within the passband:

- **An upper edge at 4000 Hz takes away 6–7 % of the decodes,** most at 1.4–2.2 kHz: there the baseline is too high, 8–14 % of the messages disappear, and the SNR estimate drops by 4–6 dB.
- **An upper edge at 5000 Hz, as at the station, takes away about 1 %** and distorts the SNR estimate in the upper part of the band: above 2.2 kHz it is too high by 11–12 dB (median), in individual decodes by 30 dB. `TO9W F2VX IN94` at 2730 Hz has +35 dB in `ALL.TXT`. The program sends this estimate to the QSO partner as the report.

In FT8 it is different. There the candidates are normalized by the 40th percentile of the sync metric across the band (`lib/ft8/sync8.f90:100–110`), and with an empty stretch beyond the filter there are slightly more decodes, not fewer. On series `14074` `fts` gives 11,286 messages with the band up to 3000 Hz, 11,355 up to 4000 and 11,418 up to 5000; on 36 periods from the middle of the series the standard decoder gives 1082, 1091 and 1089, the JTDX decoder 1178, 1189 and 1191. The price is time: the fast phase of `fts` on the same 36 periods takes 1.17 s on average instead of 0.69, the longest 1.41 s instead of 0.82, and not a single period fits within the 1 s deadline.

So the search band should end where the receiver's filter ends. At the station it is worth narrowing the Wide Graph to 3000 Hz for FT4; in FT8 a wider Wide Graph range costs the live decoder no decodes.

### Thresholds: no reserve left

The pass over the residual for FT4 ran in `fts-decode` with the library's threshold, because one recording in `testdata/` was not enough to choose another. Now it has been measured:

| Variant | Decodes | False ones in 6525 periods without signals |
|---|---:|---:|
| Sync threshold 1.18, as in the library and WSJT-X | 15,507 | 4 |
| 1.10 in the pass over the residual | 15,512 | 4 |
| 1.00 in the pass over the residual | 15,514 | 4 |
| 0.90 in the pass over the residual | 15,516 | 4 |
| 0.80, 0.70 or 0.50 in the pass over the residual | 15,516 | 5 |
| 0.90 in both passes | 15,517 | 4 |
| 0.70 in both passes | 15,517 | 5 |
| Six rounds of subtraction in the first pass instead of three | 15,507 | 4 |

The most a threshold gives is nine messages out of 15,507: seven of them are in `jt9` or in `ALL.TXT`, two are confirmed by the same text in a neighbouring period. The tenth, with a lower threshold in the first pass, is `CQ CY1NGU MI90` at −21 dB: a Canadian prefix with a square in the Indian Ocean. Below 0.90 there are no more new messages. The threshold was left as in the library.

The FT4 decoder is held back neither by the threshold nor by time: the fast wave takes a twentieth of the deadline.

### False decodes

`decode-bench --false --jt9` makes 6525 periods without signals out of the series. `fts` finds 17 decodes in them, `jt9` 21. All `fts` decodes came from the fast phase; the longest one on these periods is 0.02 s.

13 `fts` decodes and 12 `jt9` decodes are one station, `DG7RBV`: `M1DBB DG7RBV -14` in six periods and `CQ DG7RBV JN69` in seven, all on the mirrored recordings. These are again frequency-inverted copies of real transmissions, as on series `14074`. In twelve of the thirteen periods the live decoder printed the same text at the station's real frequency. The copies lie at 421–435 and 2335–2350 Hz when the signal sits at 510–518 Hz, and at 1065–1079 and 2018 Hz when it is at 1744–1759 Hz. No other station produced a copy in four and a half hours.

Truly false: 4 in `fts` and 9 in `jt9`, that is 0.06 and 0.14 per hundred periods. On FT8 at the same station the same morning, `fts` has 2.0 per hundred.

```
fts                                jt9
CQ SE5ECS EI52                     <...> <...> R 571494 BP41EO
N24ZLC/R US4HIY/R DF44             <...> <...> 580377 EQ66RL
CQ Y93EHE/R DA73                   K1ABC DW5DHG/P R HD19
CQ J56JFP/R QQ69                   CQ 0V9OZ2T0BC3
                                   RY3RMY/R RC4NFA JD29
                                   CQ OT6GH/R DJ76
                                   CQ_001 YC4DJN R 529 6609
                                   CQ 7L9NWX NO92
                                   O8RAW DS5HJ DP41
```

All four `fts` decodes are given away by the locator: two in the Pacific Ocean, one each in Antarctica and the Arctic. Among the `jt9` decodes, two are an EU VHF exchange with two hashed callsigns, which `mfsk-core` does not accept at all, and `K1ABC` is the default callsign of `jt9` in file mode (`lib/jt9.f90:111`), inserted a priori.

On the real recordings the picture is the same. There are 270 `fts` decodes that no run of the WSJT-X decoder has: 153 are confirmed by the same text in a neighbouring period, in 115 all callsigns are known from other decodes, in one (`TO9W OK1IWS +01`) one of the two is known. One looks false: `BR4BJM OP1BOC R 599 1604`. The WSJT-X decoder has 534 decodes that `fts` does not have, and among them four look false: `<...> <...> 521751 PL10UL`, `<...> <...> R 571800 AA51UD`, `12D231636D65` and `ND6NUS K3AAC 569 3137`. Senders heard once and by no one else: 6 in `fts`, 5 in `jt9`.

### How it was measured

```sh
D=$PWD/bench-data/14080
python3 $P/series_level.py $D                                   # audio; recognizes FT4 by the file length
$B --mode ft4 --jt9 $J --csv ft4.csv --times ft4_times.csv $D/save
$B --mode ft4 --false --jt9 $J --csv ft4_false.csv $D/save
(cd "$(mktemp -d)" && $J -5 -d 3 -L 200 -H 3000 $D/save/*.wav) > seq.txt   # in one process; with -H 5000 this is the live decoding
python3 $P/series_ft4.py $D ft4.csv seq.txt ft4_times.csv       # decoders, windows, stations, differences
$B --mode ft4 --band 200 4000 --csv band4000.csv $D/save        # search band; for FT8 the same on series 14074
```

The thresholds were measured with a temporary build of `fts-decode` in which the FT4 sync threshold and the number of subtraction rounds were set from outside; it is not in the repository. The time of the fast phase was taken on an idle machine; the other variants were run in parallel, so no time is given for them.

## Series `21074`: FT8, 15 m, 3 December 2026

268 periods, 13:26:15–14:33:15 UTC, 21.074 MHz: the band is slowly going quiet. One period, 14:24:15, is missing both from the recordings and from `ALL.TXT`. The clock is synchronized: the median DT of the decodes is 0.2 s. `ALL.TXT` has 3433 messages, 12.8 per period, from 5 to 20: three times fewer than in the morning on 20 m; in the first 36 periods there are 15.8 per period, in the last full 36, 10.9. The station settings are the same: `AGC Limit` 33 %, `ATT` off.

The `fts` numbers here were taken after the change from the section "Callsigns with two designators", which this series prompted.

### The audio is clean, the level follows the band

- **No overflows** in any of the 268 files.
- **No third harmonic:** correlation 0.01, per file from 0.00 to 0.04.
- **The distribution of samples is that of a clean sum:** μ₄/σ⁴ 2.86, the strongest station holds 37 % of the band's power, the deviation from 3 − 1.5·s² is +0.07. The measure does not drop below 1.45 in any file.
- **Outside the receiver's passband it is empty:** −78 dB relative to the band, per file from −84 to −62.

The RMS during transmissions is −22.7 dBFS, per file from −28.3 to −17.1: on the WSJT-X indicator this is 62–73 dB, on average 4 dB lower than in the morning on 20 m. The signal peaks sit at 30–33 % of full scale in only 49 files of 268, in the rest lower, down to 13.5 %: the AGC gain is at its upper limit, and the level follows the band ("The transceiver's AGC and the level on USB"). Over the hour it fell by 4 dB: median RMS −20.2 dBFS in the first 36 periods and −24.6 in the sixth window. This does not harm the quality.

### Decoders

| Decoder | 268 periods | Distinct texts | Stations |
|---|---:|---:|---:|
| `fts`, fast wave | 2947 | | |
| `fts`, both waves | 2972 | 1156 | 134 |
| `jt9 -d 3` | 2939 | 1147 | 135 |
| `jt9 -M -N 4`, each file in a separate process | 2989 | 1153 | 131 |
| `jt9 -M -N 4`, all files in one process | 3324 | 1218 | 136 |
| WSJT-X live (`ALL.TXT`) | 3433 | 1282 | 138 |

The fast wave of `fts` takes 0.44 s on average, no more than 0.54 s in 95 % of periods, the longest 0.60 s.

- **The signals are weak:** the median SNR of the decodes is −10 dB against −4 dB in the morning on 20 m; 27 % are weaker than −15 dB, against 14 %.
- **The three decoders without memory are almost equal.** `fts` is 1.1 % ahead of `jt9`, by windows of 36 periods from 0 to +1.9 %; the JTDX decoder is 0.6 % ahead of `fts`, by windows from −1.1 to +2.4 %. On the busy 20 m `fts` was ahead of `jt9` by 3.1 %: probably because there more signals lie on top of one another and subtraction gives more. Of the union of the three decoders, 3079 messages, `fts` has 96.5 %, `jt9` 95.5 %, the JTDX decoder 97.1 %.
- **Memory adds as much as on 20 m:** 2989 messages without it, 3324 with it, 340 added, 5 disappeared. That is +11 %, by windows from +6 to +16 %; live +15 %. The same text on the same frequency with one period in between was decoded 1433 times without memory and 1748 times with it; five more stations, 136 against 131.
- **One station cost `fts` two percent.** `EA3/F1UGD/P` called for forty minutes, from 13:26:30 to 14:07:30, at 1905 Hz: live, 58 messages `<...> EA3/F1UGD/P` with SNR from −9 to −20 dB. `mfsk-core` rejected such a callsign, and before the change `fts` had 2911 decodes on the series, 1.0 % fewer than `jt9`, and in the first five windows it lagged by 0.6–3.1 %.

### `a9` decodes: every second one of those checked is refuted

| Mark | Decodes | Of them added by memory | A decoder without memory has the same text | From the same sender it has a different text | The sender is not heard there |
|---|---:|---:|---:|---:|---:|
| none | 3142 | 232 | 2937 | 0 | 205 |
| `a1` | 84 | 20 | 65 | 0 | 19 |
| `a9` | 98 | 88 | 12 | 12 | 74 |

Among the `a9` decodes, 12 of the 24 checked are refuted; in `ALL.TXT`, 10 of 22. Eight of the twelve are a text of one of the three previous periods of the same sender; four are a text that is heard from that sender neither in the previous periods nor in the following ones. Not one without a mark is refuted. An example of the second kind:

```
142145  1095 Hz   −9 dB  N0BUI MI7XHT IO64        all decoders
142215  1095 Hz  −16 dB  KB0JMN MI7XHT IO64       fts, background wave
142215  1095 Hz  −20 dB  N0BUI MI7XHT R-18        a9
142245  1095 Hz  −18 dB  N0BUI MI7XHT IO64        all decoders
142315  1095 Hz  −11 dB  KB0JMN MI7XHT R-14       all decoders
```

`MI7XHT` calls several partners in turn. At 14:22:15 `fts` prints the call to `KB0JMN`, JTDX's memory a report for `N0BUI`, which `MI7XHT` did not transmit a single time in the whole recording: both before and after, it calls `N0BUI` with the locator. `jt9` and the JTDX decoder without memory are silent in this period. The tones in the recording side with `fts`: the strongest tone matches its text in 43 data symbols of 58, the `a9` text in 21; of the 38 symbols where the two texts differ, 25 belong to the first and 3 to the second.

### False decodes of `fts`

`decode-bench --false` makes 804 periods without signals out of the series and finds 17 decodes in them: 5 on the reversed recordings, 7 on the mirrored ones, 5 on the reversed and mirrored ones; 11 came from the fast phase, 6 from the pass over the residual. That is 2.1 per hundred periods, as on 20 m. The longest fast phase on these periods is 0.62 s.

Fifteen of the 17 can be seen by the message type or the locator. Four are Field Day exchanges and free text. In eleven the locator lies in the ocean, in the Arctic or Antarctica, or far from the prefix's country: `CQ XW0LOL JN61` (Laotian prefix, square near Rome), `CQ E39MXW RA95` (Antarctica), `CQ GM3KRP JE00` (Scottish prefix, square in the South Atlantic). Two more cannot be recognized this way: `CQ PZ6VGXFRNZG` has no locator, and in `CQ 0V5KUW BP60` the square lies in Alaska, and only the prefix, which does not exist, gives it away as false.

On the real recordings, the senders that occurred once and nowhere else number six in `fts`, two in `jt9`, five to seven in the JTDX decoder. There are 18 `fts` decodes that no other source has: five are confirmed by the same text in a neighbouring period in another decoder, in six all callsigns are known from other decoders' decodes, one is the call to `KB0JMN` from the previous section. The remaining six look false, and all are given away by the locator or the type: `CQ D0CAO IB87` and `CQ P60GNQ MB40` (Antarctica), `I67ANG/P TZ6NP DE19` (Pacific Ocean), `VN8WAX 2S8CTJ R 2H MS` (Field Day). Six in 268 periods is 2.2 per hundred: as many as `--false` shows.

### How it was measured

The same way as the 20 m series, with `D=$PWD/bench-data/21074`. The disagreement about `MI7XHT` was resolved like this:

```sh
python3 $P/which_msg.py $D/save/261203_142215.wav 1095 0.5 "KB0JMN MI7XHT IO64" "N0BUI MI7XHT R-18"
```

## Evening test: 40 and 80 m without `ATT` and with it, 3 December 2026

Two short FT8 series one after the other, each first without `ATT`, then with it; `AGC Limit` 33 %, the Windows slider at 100. They lie in `bench-data/5min/7074` and `bench-data/5min/3573`. The goal is to check whether the transceiver holds the level on the evening bands on which the series of 2 December were spoiled.

| | 40 m | 80 m |
|---|---|---|
| Periods, UTC | 38, 14:35:15–14:44:30 | 32, 14:45:45–14:53:30 |
| Without `ATT` | 22 periods, up to 14:40:30 | 17 periods, up to 14:49:45 |
| `ATT` switched on | in period 14:40:45 | at the start of period 14:50:00 |
| With `ATT`, 24 dB | 15 periods | 14 periods |
| Transceiver's S-meter without `ATT` and with it | −56 and −52 dBm | −58…−64 and −57 dBm |
| In `ALL.TXT` | 1456 messages, 38 per period | 517, 16 per period |

The period in which `ATT` was switched takes no part in the comparison of the halves.

### The audio is clean even without `ATT`

- **No overflows** in any of the 70 files.
- **No third harmonic:** correlation 0.01, and no higher in any file.
- **The distribution of samples is that of a clean sum:** μ₄/σ⁴ 2.73 on 40 m and 2.60 on 80 m, the deviation from 3 − 1.5·s² is −0.02 and +0.02.
- **Outside the receiver's passband it is empty:** −72 and −74 dB relative to the band.
- **The AGC holds the peaks at the same place as in the morning:** without `ATT` the 99.9th percentile of the sample magnitude sits at 31.1–32.5 % of full scale in each of the 22 files of 40 m and at 30.4–32.6 % in each of the 17 files of 80 m; the largest sample is 46 % of full scale. On the WSJT-X indicator this is 70–71 dB on 40 m and 70–73 dB on 80 m.

So at this time of day, at −56…−64 dBm on the S-meter, the audio is clean: `AGC Limit` 33 % is enough, `ATT` is not needed. The series of 2 December were recorded at 18:25–20:12 UTC; whether it will be the same then, this test does not show.

### What `ATT` changes

The level on 40 m is the same: the AGC compensates all 24 dB. On 80 m it is 1–2 dB lower, because the AGC gain is already at its upper limit ("The transceiver's AGC and the level on USB"). Both halves are clean.

| | 40 m without `ATT` | 40 m with `ATT` | 80 m without `ATT` | 80 m with `ATT` |
|---|---:|---:|---:|---:|
| Periods | 22 | 15 | 17 | 14 |
| `fts`, decodes per period | 32.8 | 31.0 | 16.1 | 15.4 |
| `jt9`, decodes per period | 32.0 | 30.1 | 16.0 | 15.2 |
| WSJT-X live, per period | 40.2 | 35.7 | 16.4 | 16.0 |
| `fts`, decodes with SNR of −20 dB or lower per period | 1.7 | 0.9 | 0.2 | 0.1 |
| SNR of the same stations relative to the half without `ATT` | | −2.0 dB | | +1.5 dB |

The last row covers the stations heard in both halves (89 on 40 m, 41 on 80 m): the median of the difference between each station's median SNRs, the same by `fts` and by `jt9`. Without switching, between two parts of the same half, this measure changes by −1.0…+1.0 dB on 40 m and by 0…+0.5 dB on 80 m.

- **On 40 m `ATT` seems to cost about 2 dB:** the same stations are heard weaker, and there are half as many decodes weaker than −20 dB. The difference is larger than the drift of the band, but not by much, and there are few periods.
- **On 80 m no loss is seen:** the band was just opening, and the signals were growing faster.
- **The number of decodes per period says nothing by itself:** between even and odd periods of the same half it differs more than between the halves (29.7 and 35.8 on 40 m without `ATT`).

### Decoders

| Decoder | 40 m, 38 periods | Stations | 80 m, 32 periods | Stations |
|---|---:|---:|---:|---:|
| `fts`, fast wave | 1201 | | 500 | |
| `fts`, both waves | 1216 | 185 | 502 | 66 |
| `jt9 -d 3` | 1183 | 184 | 499 | 66 |
| `jt9 -M -N 4`, each file in a separate process | 1265 | 181 | 502 | 66 |
| `jt9 -M -N 4`, all files in one process | 1435 | 187 | 516 | 66 |
| WSJT-X live (`ALL.TXT`) | 1456 | 189 | 517 | 66 |

The fast wave of `fts` on 40 m takes 0.73 s on average, the longest 0.83 s; on 80 m 0.49 and 0.59 s.

- **On the clean evening 40 m the standings are the same as in the morning on 20 m:** `fts` is 2.8 % ahead of `jt9`, the JTDX decoder without memory 4.0 % ahead of `fts`, and memory adds another 13 % to it. On the spoiled series of 2 December `fts` was ahead of `jt9` by 20 %: that was robustness to overflow, not sensitivity.
- **On 80 m the three decoders without memory are equal,** 502, 499 and 502, and memory adds only 3 %: the band had just opened, there were few stations, and the signals were strong. The series is short, and memory falls short in the first 12 periods, so this is a lower estimate.
- **`a9` decodes make mistakes on clean audio too.** On 80 m there are 13 of them, and of the 12 that could be checked against something, 7 are refuted: six are a text of the previous period of the same sender (`CQ UX0QT KN28`, when `UX0QT` is already answering `SP5AKI`). On 40 m one of 23 is refuted.
- **One disagreement is not a decoder error.** At 14:40:00 at 336 Hz `fts` prints `CQ SV1QEW KM18`, the JTDX decoder with memory `SP5GEO SV1QEW RRR`, the rest nothing. The tones in the recording say that the station changed the text in the middle of the transmission: the first 33 symbols of 79 belong to `RRR`, the remaining 46 to `CQ`. Each decoder assembled its own part.

False decodes of `fts` in periods without signals: three in 114 (40 m) and two in 96 (80 m), all from the fast phase; the longest fast phase there is 0.76 s. Two of the five are RTTY contest exchanges; in three the locator lies in Antarctica or far from the prefix's country:

```
GA0IKK 3S2RG R 559 1085            8U2THP 5G5LGL R 589 6813
CQ N05XQD FA29                     SD1LSY 9B1HVJ R OB35
VB8BK/P VP1UAJ LN35
```

### How it was measured

```sh
D=$PWD/bench-data/5min/7074                                # likewise 5min/3573
python3 $P/series_level.py $D                              # overflow, third harmonic, sample distribution
python3 $P/series_peaks.py $D 144045                       # peaks and RMS per file before and after ATT is switched on
$B --jt9 $J --csv e40.csv --times e40_times.csv $D/save
(cd "$(mktemp -d)" && $J -8 -d 3 -L 200 -H 3000 -M -N 4 $D/save/*.wav) > e40_seq.txt
$B --false --csv e40_false.csv $D/save
python3 $P/series_summary.py $D e40.csv e40_seq.txt
python3 $P/series_att.py $D e40.csv 144045                 # halves without ATT and with it; for 80 m 145000
python3 $P/which_msg.py $D/save/261203_144000.wav 336 0.2 "CQ SV1QEW KM18" "SP5GEO SV1QEW RRR"
```

`which_msg.py` takes the tones of each text from `ft8code` (WSJT-X) and compares them with the strongest tone of each symbol of the recording. The S-meter and indicator readings were taken from the operator's photos; the WSJT-X indicator matches the RMS of the recording plus 90.3 dB.

## Callsigns with four digits: a change in `fts-decode`

`mfsk-core` checks a decoded message for plausibility, which WSJT-X does not do (`Wsjt77Fields::is_plausible`), and accepts a callsign given in full (type `i3=4`) only with a number of up to three digits. It rejected the messages of station `R1941MB`, and a signal that is not accepted is not subtracted, so the stations under it were lost too. `fts-decode` now widens this verdict through `MessageFilter::AlsoAccept`: it accepts a message of type `i3=4` in which the callsign has the same form as in the library (a prefix of up to three characters with a letter, a number, a letter suffix), but with a four-digit number. The `fts` numbers in the sections on the 40 and 80 m series were taken before this change, in the sections on both 20 m series, FT8 and FT4, after it.

| Set | Decodes before | After | False before | After | Longest fast phase before, s | After, s |
|---|---:|---:|---:|---:|---:|---:|
| `testdata/ft8`, 63 recordings | 1533 | 1533 | 4 | 4 | 0.68 | 0.65 |
| `testdata/ft4`, 1 recording | 16 | 16 | | | | |
| 40 m series, 170 periods | 2530 | 2530 | 13 | 13 | 0.78 | 0.78 |
| 80 m series, 151 periods | 3352 | 3429 | 14 | 14 | 0.83 | 0.77 |
| 20 m series, 362 periods | 11,115 | 11,286 | 25 | 25 | 0.89 | 0.90 |

"False" are the decodes of `decode-bench --false` in periods without signals, of which there are 2238 in total; the lists before and after match. The longest fast phase on such periods is 0.90 s (40 m series), before the change 0.92 s.

- **20 m: +178, −7.** There are two stations with a year in the callsign here, `R1941MB` and `R1941OM`: 131 messages, and all of them are in other decoders (`jt9` has 129). Another 47 are other stations, 44 of them confirmed by other decoders. Seven disappeared, four of them real according to other decoders. On the first 34 periods, on which the change was checked before the commit, it was +13 with none disappearing.
- **80 m: +86, −9.** `R1941MB` was on the air that evening too: 56 of its messages (`jt9` has 55). Another 30 are other stations, 22 of them confirmed by other decoders. Nine disappeared, five of them real according to other decoders: after the new signals are subtracted, the residual is different, and decodes at the edge of sensitivity change in both directions. Among the added ones two look false (`ZW1LQZ/P 9B6ESM PN91`, `A4WD80EUNME?I`), among those that disappeared also two (`<...> S29ZLC R RM62`, `CQ XG0TIO EF00`).
- **The three decoders without memory on 80 m are no longer equal:** `fts` 3429, `jt9` 3346, the JTDX decoder 3378.
- **The hash table now knows this callsign:** `<R1941MB> RA3TVW +06` instead of `<...> RA3TVW +06`.

The comparison is the same bench with two builds, `decode-bench --csv` and `decode-bench --false --csv` on each set.

## Callsigns with two designators: a second change in `fts-decode`

The 15 m series brought one more callsign form that the plausibility check of `mfsk-core` rejects: `EA3/F1UGD/P`, a French station operating portable from Spain. The library accepts one slash in a callsign, with a designator of up to three characters before or after the callsign (`is_valid_callsign`), and with two slashes it accepts nothing. `jt9` and live WSJT-X print these messages; `fts` had none, and neighbours were lost under the unsubtracted signal. `fts-decode` now also accepts, in a message of type `i3=4`, a callsign with a designator on both sides: designator, slash, a callsign that the library accepts without slashes, slash, designator.

| Set | Decodes before | After | False before | After | Longest fast phase before, s | After, s |
|---|---:|---:|---:|---:|---:|---:|
| `testdata/ft8`, 63 recordings | 1533 | 1533 | 4 | 4 | 0.65 | 0.63 |
| `testdata/ft4`, 1 recording | 16 | 16 | | | | |
| 40 m series, 170 periods | 2530 | 2530 | 13 | 13 | 0.78 | 0.78 |
| 80 m series, 151 periods | 3429 | 3429 | 14 | 14 | 0.77 | 0.79 |
| 20 m series, 362 periods | 11,286 | 11,286 | 25 | 25 | 0.90 | 0.86 |
| 15 m series, 268 periods | 2911 | 2972 | 17 | 17 | 0.60 | 0.60 |
| 40 m test, 38 periods | 1216 | 1216 | 3 | 3 | 0.83 | 0.82 |
| 80 m test, 32 periods | 502 | 502 | 2 | 2 | 0.59 | 0.56 |
| FT4 20 m series, 2175 periods | 15,507 | 15,507 | 17 | 17 | 0.10 | 0.11 |

"False" are the decodes of `decode-bench --false` in periods without signals, of which there are 9777 in total; the lists before and after match.

- **15 m: +63, −2.** 56 messages of `EA3/F1UGD/P`, 55 of them in the fast wave; `jt9` has 55, the JTDX decoder without memory 58. Another seven are stations under its signal, at 1874 and 1889 Hz: six messages of `TA4SSK` and one of `EA3JKC`, all of them present in `jt9`. Two disappeared, both from the background wave and both real (`A61CK SV5BYP KM46`, `A61CK K8FF EN91`: these stations call `A61CK` in the neighbouring periods too). They are 270 and 1150 Hz away from the signal of `EA3/F1UGD/P`, so proximity is not the cause. The library computes the sync threshold relative to the background of the whole band (the 40th percentile, as `sync8` does); after one more signal is subtracted, the background is slightly different, and a candidate of the pass over the residual that stood right at the threshold no longer passes it. In the same way, several decodes disappeared after the first change.
- **The other sets did not change** by a single message: they have no callsigns with two slashes.
- **`fts` on 15 m is now ahead of `jt9`,** 2972 against 2939; before the change it was 2911.
- **In false decodes this costs almost nothing.** A false decode is 77 random bits. Of 2 million such messages the library accepts 654,566, and both our rules together another 798: 381 by the four digits and 417 by the two designators. That is +0.12 %, one extra false decode per tens of thousands of periods. The number is held by the test `what_a_session_accepts_beyond_the_library_is_bounded`: the rule cannot be widened without moving it.
- **What stays rejected,** although `jt9` prints it: a callsign of a special form with a designator (`DM100ZM/P`, `R1941MB/P`, `EA3/R1941MB`), a four-character designator (`K1ABC/QRPP`), a year after a prefix that ends in a digit (`S52025AB`, five digits in a row). There were no such stations in the recordings. A general rule, a callsign of any of the accepted forms with a designator on one or both sides, would let through five times more random messages than the two current rules together: about +0.6 % to false decodes. This is not much either, but so far it brings no benefit on the recordings; it is worth adding when such a station turns up on the air.

Both findings are a fault of the check in the library, not in our layer: the right place for the fix is `mfsk-core`, which has both its own ceiling on random messages (`phantom_survival_is_bounded`) and tests on noise. The comparison is the same bench with two builds, as for the first change; the recordings with signals were run one set at a time on an idle machine, the periods without signals three sets at once, so no time is given for them.

## Live next to WSJT-X: 40 m, lab, 17 December 2026

The operator was making QSOs with `ft-station` (build `12d3264`), and next to it WSJT-X was running on the same receiver. `ft-station` had "many more" decodes, "even stations at −25". Both programs recorded everything. `ft-station` recorded 109 periods (08:10–08:37 UTC) with the true rate. WSJT-X recorded 32 periods (08:25–08:37) and its `ALL.TXT`: 615 messages. In the other 17 periods of that stretch `ft-station` was transmitting. The comparison is on the 32 common periods.

`ft-station` itself did not write all decodes to a file then: `ALL.TXT` appeared later the same day, in `bffac83`. So its recordings were reread with the same decoder on the bench. On the lab's i3, live, it finds 99.1 % of what the bench finds.

WSJT-X at the lab is the operator's own 3.0.x fork with the multithreaded decoder (`MultithreadedFT8decoder=true`). This is `lib/ft8var`, which comes from JTDX; in `jt9` it is `-M`. Depth Deep, "Enable AP" off, but the JTDX decoder still puts `a1` and `a9`. `ft-station` ran with depth Deep, the "recommended" preset, in the 200–3000 Hz band, with AP.

`jt9 -M` with the lab's settings on WSJT-X's own recording reproduces its `ALL.TXT`: 613 of 615 messages, the SNR the same to the decibel. So the rest can be measured on the recordings.

| Step | Messages | |
|---|---:|---:|
| WSJT-X live: its audio, the band of its waterfall | 615 | |
| the same JTDX decoder with the lab's settings, the same audio, 200–3000 Hz | 1201 | ×1.95 |
| the same on the `ft-station` recording, with the true rate | 1548 | ×1.29 |
| `fts` on the `ft-station` recording | 1647 | ×1.06 |

- **Band.** WSJT-X decodes FT8 only in the band its Wide Graph shows. `nfa` is the start of the waterfall, `nfb` its right edge (`widgets/mainwindow.cpp:2326-2327`). Above 1449 Hz it had not a single decode, while `fts` in the same periods found 41 messages between 1450 and 1500 Hz and 812 above. So `nfb` stood near 1450–1460 Hz. Where exactly that came from is not visible in the settings. The waterfall saved on closing at 10:37:23 would give 3.3 kHz: 5 bins per pixel, 904 pixels, a bin of 1500/2048 Hz (`widgets/plotter.cpp:39`). Probably during the session the waterfall was narrower (≈ 400 pixels) or closed. The narrowest WSJT-X graph is exactly 400 pixels (`widgets/widegraph.ui`), and 400 × 5 × 1500/2048 = 1465 Hz: most likely, the waterfall window was squeezed to the limit. While the window is not shown, the width is taken from the saved `PlotWidth` (`widgets/widegraph.cpp:73`). For WSJT-X to look up to 3000 Hz, the product of bins per pixel and the waterfall width in pixels must be at least 4100: say, 10 bins per pixel and 410 pixels.
- **Sample rate** (see "Sample rate of the transceiver's audio"). On the WSJT-X recordings the same 1073 messages lie lower in frequency by a factor of 0.99620; the calculation gives 48,000 / 48,176.8 = 0.99633. On the same 32 periods each decoder finds almost a third more on the `ft-station` recording than on the WSJT-X recording: the JTDX decoder +29 %, standard WSJT-X +32 %, `fts` +31 %. That is, WSJT-X at this station loses a quarter of what it could decode.
- **Decoder.** On the `ft-station` recording, all 109 periods, `fts` finds 3865 messages. The JTDX decoder with the lab's settings finds 3679, that is, `fts` has 105.1 % of it; standard WSJT-X 3680 (105.0 %). Without AP `fts` has 3429, 93.2 % of the JTDX decoder, which applies AP even with "Enable AP" off.
- **SNR.** `fts` computes SNR the same way as standard WSJT-X: on the same audio the median difference is 0 dB. The JTDX decoder gives less on the same signals: median −2 dB, mean −3. Side by side live, WSJT-X showed 5–6 dB less than `fts` (600 common messages). So the SNR numbers in the two windows are not comparable. −25 dB is the bottom of the scale: neither `fts` nor WSJT-X writes lower (in 3.2 this is `ft8b.f90:490`).
- **The weak stations are real.** On the 109 periods `fts` has 129 messages at −24 and −25 dB. 111 of them are also found by `jt9` or `jt9 -M` on the same recording, and the sender of 128 is heard in other periods.
- **What none of the WSJT-X decoders finds** on the same recording: 107 messages of 3865 (2.8 %). Of them, `a7` 39, `a9` 20, `a1` 12, the rest without AP. The sender of 101 is heard in other periods. Four look false:
  - `AE4OJE H97XIZ JB91`, `CQ WK3VFI AM12` and `E06IWR HB9HXD CQ45` have a square outside the callsign's country: the core marks them "?", and the automaton does not touch them (`doubts`);
  - `6O HE+CWL8FL-` is free text, and the automaton does not read it. Patterns of free text are not judged yet.

The set, the script and the count: `bench-data/7074-lab-261217/` (`run.sh`, `compare.py`, `README.md`).

### Next live comparisons

Since 17 December 2026, three receivers can be started next to `ft-station` at the lab. All of them lie in `C:\Digi`, each has its own profile:
- WSJT-X 3.0.2-uaham3 with the standard decoder;
- WSJT-Z 3.0.0-2.0.21-uaham5 with MTD;
- JTDX 2.2.159.

The settings are the same as in the operator's `ft-station`: from 200 Hz at the bottom, Deep, AP, AGCc off. Each decodes as thoroughly as it can. They have no transceiver and no transmission, and their priority is below normal so as not to take the CPU from `ft-station`.

- **Where `ALL.TXT` is:**
  - `ft-station`: `%APPDATA%\ft-station\ALL.TXT`;
  - WSJT-X: `%LOCALAPPDATA%\WSJT-X\ALL.TXT`;
  - WSJT-Z: `%LOCALAPPDATA%\WSJT-X - WSJT-Z\ALL.TXT`.

  These three have the same format, and a line starts with the period's start time. JTDX writes `%LOCALAPPDATA%\JTDX\YYYYMM_ALL.TXT` in its own format. It puts the date at the moment the line is written, so in it the period 23:59:45 has the next day's date.

  The country filter in the observers only hides lines from the window. All decodes go to `ALL.TXT`, as in `ft-station`: WSJT-X and WSJT-Z write the line before the filter acts, and JTDX filters only the display (`displaytext.cpp`; `WriteDecodedALLTXT=true`). WSJT-X, even before writing, drops weak decodes of unusual messages (SNR below −12; two hashes, two callsigns with `/P` or `/R`, and so on; "FDR step 1" in `widgets/mainwindow.cpp`), and they are not in its `ALL.TXT`. "Reduce false decodes" is off. WSJT-Z has no such rules before writing.
- **Band.** It depends on the right edge of the Wide Graph. All three are set to 10 bins per pixel, so they search at least up to 3000 Hz at any window width (JTDX from 383 pixels), and usually up to 5000. Compare with `ft-station` only up to 3000 Hz.
  - In FT8 the 5000 Hz edge does not harm the observers: there are even 0.6–1.1 % more decodes than up to 3000 (see "The search band and the receiver's filter").
  - In FT4 it costs about 1 % of the decodes and inflates the SNR above 2.2 kHz.
  - These programs give exactly 3000 Hz only at one window width. So a margin was chosen over precision: a narrow window will no longer cut the search in half, as on 17 December.
- **What settings cannot even out:**
  - Sample rate: only `ft-station` corrects the 48,176.8 Hz, and each of the three loses about a quarter of the decodes because of this (see above).
  - Partner: only `ft-station` knows the DX callsign and the Rx frequency, so only it has a priori decodes of the partner.
  - Band: the observers do not see the transceiver, so the band in their windows is set by hand.

## Live, four side by side: 40 m, lab, evening of 17 December 2026

17:06–20:08 UTC (19:06–22:08 Kyiv time), 7.074 MHz, receive only. `ft-station` `320aaf8` with the operator's settings (Deep, the "recommended" preset, 200–3000 Hz, AP, Rx 2120 Hz) and the three observers from the previous section on the same receiver. For the first two hours "AGCc" was off (17:06–19:07:30, 487 periods), for the third it was on (19:08–20:07:45, 240 periods). The switch was pressed on the page at 19:07:54.7, so the period 19:07:45 lies between the phases and is not counted. `ft-station` saved every period.

The count is the same as above: unique messages per period in the 200–3000 Hz band at the true rate (the observers' frequencies multiplied by 0.99633), hashed callsigns reduced to `<>`, AP marks dropped. The set, the scripts and the count: `bench-data/7074-lab-261217-eve/` (`README.md`).

**Conditions.** The four programs shared one i3. Per minute `ft-station` took 28.5 s of CPU, each of the observers from 24 to 51 s, together 171 of 240. JTDX gave not a single decode in 103 periods of the first phase out of 487 and in 27 of the second out of 240: decoding did not keep up. WSJT-X put 137 messages of late passes under the next period; they were moved back to their place. Only `ft-station` corrects the audio rate.

| | First phase | per period | share | Second phase | per period | share |
|---|---:|---:|---:|---:|---:|---:|
| `ft-station` | 31,278 | 64.2 | 97.6 % | 13,310 | 55.5 | 97.8 % |
| WSJT-X | 19,374 | 40.2 | 60.5 % | 8448 | 35.5 | 62.1 % |
| WSJT-Z | 21,812 | 44.8 | 68.1 % | 9120 | 38.0 | 67.0 % |
| JTDX | 17,841 | 46.5 | 55.7 % | 8319 | 39.1 | 61.1 % |
| all together | 32,044 | | | 13,611 | | |

"Per period" is over the periods where the program decoded something; "share" is of what all four found together.

- **Only `ft-station`:** 7769 and 3441 messages, median SNR −17 and −16 dB; the sender of 7699 and 3392 of them is heard in other periods.
- **What `ft-station` did not find:** 766 and 301, median −15 dB by the observers' count. Mostly only one of the three found it (543 and 227), two found 200 and 67, all three 23 and 7. Among them are stations whose clock is 2.5 s or more behind: 24 JTDX decodes and 27 WSJT-Z decodes over the evening. The decoder's search reached only +2.5 s; on the same recordings it found 12 and 17 of them, and with a wider window it finds 23 and 26.
- **On the same audio the advantage is much smaller** ("The bench" below): most of the live difference comes from the audio rate and the CPU, not from the decoder.

**Who is right when the programs disagree.** Over the evening, 253 times the programs wrote down different things from one station in one period at one frequency (±5 Hz). Each case was judged by the tones on the `ft-station` recording (`scripts/judge.py`): for each text the 79 tones of `ft8code`; on the recording, the energy of the eight tones of each symbol where the sync fits best. A text counts as transmitted if its tone is the strongest on at least three quarters of the data symbols (scaled by how often the sync tone itself is the strongest), and the tone of the other text on 60 % or less.
- **151 judged.** `ft-station` is right in 149 (in one of them, next to the right decode it also has a stale `CQ RD9T LO71` from `a7`) and wrong in one: `a7` repeated `CQ G0RVY JO01` when the station was already calling `YT3H`, while WSJT-Z and JTDX had the right text as an ordinary decode.
- **Wrong texts** among those judged: `^` JTDX 96, `a9` WSJT-Z 88, `a7` WSJT-X 9, WSJT-Z without a mark 6, `a7` `ft-station` 2. As on the series above, this is almost always a repeat from memory of the previous period's text when the station is already transmitting something else.
- **102 not judged:** in 56 the difference is too small; in 22 there is a signal, but no text fits it, mostly because a stronger signal lies 1–2 Hz away and the judge takes it (`RA6FTH R4LBP -18` under `D2UY PD1ADA JO21`); in 24 the sync is barely visible.
- **The check from "What follows from this"** (a decode from memory is dropped if in this period at this frequency there is an ordinary decode from the same sender) `ft-station` would have needed once over the evening: among the bench's 4697 `a7`, 586 `a9` and 1318 `a1`, only `CQ RD9T LO71` next to `R3KME RD9T -10`. It would not have caught `G0RVY`: `ft-station` did not have the right text there.

**Doubt marks live.** The decode event carries the reason (`doubt: "square"`, `held: true` in `CQ 6E0ZJV PQ19`), and `ALL.TXT` has a "?".
- **First phase: 12.** Five telemetry messages, `HYVE?TFAD?U2H`, `<...> EK2NQP IC13` and four messages with a square outside the callsign's country look false. `CQ DK9EU JN94` is a real station: a minute and a half later the same callsign with the same square at the same frequency answered `9A670KC` as an ordinary decode, and the doubt was lifted, as designed.
- **Second phase: 18.** Five that look false and 13 messages of `P00DEX`. The prefix `P0` is not in `cty.dat`, so the doubt "callsign without a country" always holds, but the station is real: at least seven stations called it, and it completed QSOs with several of them. The automaton did not call it by itself. Since then the doubt about the country and the square is also lifted by a call from another station.
- The remaining "?" (365 and 137) are AP decodes with low confidence, as in WSJT-X.

**"AGCc" live.** The switch works from the page in both directions; the decoder's memory is not reset. Live, its effect cannot be separated from the changes of the band: the second phase is a different hour, messages per period decreased in all four, and the share of `ft-station` of all together is the same (97.6 and 97.8 %). So it was measured on the bench, on the same recordings.

**Audio over RDP.** At 16:54:49 UTC, before the test, a Remmina connection with `sound=off` in its profile took the Malamute's audio away from all programs of the session. WSJT-X, WSJT-Z and JTDX did not recover by themselves; they were restarted. `ft-station` picked the audio up by itself as soon as it came back, but while there was no audio it was silent and reported nothing. The Remmina profile is now `sound=remote`, and since then the engine says so when no audio arrives for five seconds.

### The bench: the same recordings

`decode-bench` of the lab build (`320aaf8`) over the whole series (`--series`) with the lab's settings. Next to it, `jt9` of the WSJT-X fork: the standard decoder (`-d 3`) and the JTDX decoder with the lab's settings (`-M -C 3 -U -R 3 -N 4 -E 3 -D 3`). Each decoder is one process on all 728 recordings with the true rate, without competing for the CPU.

- **"AGCc" on the same audio:** 42,108 / 44,619 → 42,837 / 45,397 (fast wave / together), +778 (+1.74 %): 532 messages disappeared, 1310 appeared. In the first phase +1.83 %, in the second +1.51 %. The sender of 91.8 % of the new ones is heard in other periods (among those that disappeared, 88.0 %). The report on the 44,088 common decodes is higher by 2.1 dB on average (higher in 82 %, the same in 13 %), as on the earlier lab recordings (+2.0 dB).
- **False decodes with "AGCc"** (2184 versions of the recordings without signals): 68 → 78. In the mirrored copies, the honest measure of the switch's cost, 25 → 29: nine disappeared, 13 appeared. Ten new ones have a "?": seven CQs from `a1` with low confidence and three with a square outside the country or without a country. Three without "?" are contest exchanges with a serial number (`SD4RZC <...> 529 2486`, `T02ZXJ 5B1UVO R 529 0570`, `P90BKP A6CJW R 589 1486`): the doubt rules do not judge this form yet. On 20 m it was 11 → 18 in 362 periods, here 25 → 29 in 728.
- **A wider search window** (±3.0 s): 42,108 / 44,619 → 42,225 / 44,745, +126; 70 new ones have DT from +2.46 s. False decodes 68 → 69: `UA9OAT CI4JKC/P ND87` at DT +2.92 s from OSD, with the doubt "callsign without a country", which holds.

| | First phase | Second phase | Whole evening |
|---|---:|---:|---:|
| `fts`, as live (second phase with "AGCc") | 31,277 | 13,328 | 44,671 |
| standard WSJT-X decoder | 28,344 | 11,993 | 40,393 |
| `fts` against it | +10.4 % | +11.1 % | +10.6 % |
| JTDX decoder | 30,949 | 12,839 | 43,845 |
| `fts` against it | +1.1 % | +3.8 % | +1.9 % |

- **Decoders on the same audio.** `fts` is ahead of standard WSJT-X by 10.6 % and of the JTDX decoder by 1.9 %, close to the daytime 20 m series (+8.4 and +2.8 %). Messages without an AP mark that the other one does not have: 1493 in `fts`, 1593 in the JTDX decoder; but some of its decodes without a mark also come from memory ("Memory between periods" above). The advantage of `fts` comes from `a7` (1202 such messages) and its own search for stations already heard (`a9`, 412) against the `a9` of the JTDX decoder (642).
- **Live against the bench.** `ft-station` live found 99.7 and 99.6 % of what `fts` finds on the bench. WSJT-X 67.8 and 69.9 % of what its standard decoder finds on the recording with the true rate; WSJT-Z 69.4 and 69.9 % of the JTDX decoder (WSJT-Z's own decoder is not on the bench, so this is a rough guide); JTDX 56.7 and 63.6 %. That is, live the observers lost from a third to more than two fifths: about a quarter because of the audio rate (the morning test above), the rest because of the CPU (JTDX skipped periods, WSJT-X late passes).

## What follows from this

- **Live at the operator's station `ft-station` finds one and a half times as much as each of the observers** (evening of 17 December, 40 m: 64 messages per period against 40–47), and on the same audio 1.9 % more than the JTDX decoder and 10.6 % more than standard WSJT-X. The rest of the difference comes from the audio rate, which only `ft-station` corrects, and from the CPU: on the lab's i3 the observers found live 57–70 % of what their decoders find on the recordings, and `ft-station` 99.6 %.
- **Memory between periods is the largest known reserve:** +11 % decodes in the JTDX decoder on the hour-and-a-half clean 20 m series, by windows from +8 to +14 %, as much on the hour of quiet 15 m, and +13 % on the evening 40 m test; on the 80 and 40 m series, where the audio is spoiled, it was +16 % and +20 %. From two thirds to three quarters of the gain are decodes without a mark. These are repeats of what was already heard: on 20 m memory gives two more stations out of 635. In `mfsk-core` only a7 relies on previous periods, and we had it switched off then; the library has no accumulation of symbols. Since then a7 is on, and next to it runs our own search for stations already heard.
- **JTDX's memory is not fit to be a model.** `a9` decodes are false in a third of the checked cases on the 40 and 80 m series, in every fifth on 20 m and in every second on the quiet 15 m; on 80 and 20 m decodes without a mark are wrong too. These are false decodes of the worst kind: with real callsigns, impossible to tell from real ones in the log. The most frequent error (16 of 18 on 80 m, 47 of 63 on 20 m, 8 of 12 on 15 m) is the text of one of the previous periods on a frequency where the station is already transmitting something else; one check removes it: a decode from memory is dropped if in the same period at this frequency there is an ordinary decode from the same sender. Live on the evening of 17 December it was the same: in the 151 judged disagreements, the wrong text came 96 times from JTDX's `^` and 88 times from WSJT-Z's `a9`.
- **Our own memory should be measured in the same two ways:** whether the same sender is transmitting something else in this period, and how many repeats appear at a frequency from which the signal has been shifted. The first way was measured on the evening of 17 December: in three hours of 40 m, a memory decode of `ft-station` next to an ordinary decode of a different text from the same sender occurred once, and in the judged disagreements the `ft-station` `a7` was wrong twice.
- **We have no fewer random false decodes than the JTDX decoder,** and on the 40 m series noticeably more. Almost all of them are given away by the locator or the message type: 68 of 71 on all FT8 series and all four on the FT4 series. Rules like `chkgrid` should be added before mechanisms that lower thresholds.
- **The plausibility check in `mfsk-core` has cost real stations, twice already.** It rejects a callsign with four digits in a row (`R1941MB`) and a callsign with a designator on both sides (`EA3/F1UGD/P`); `fts-decode` now accepts both itself, and this gave +171 messages on the 20 m series, +77 on the 80 m series and +61 on the 15 m series without a single new false decode on periods without signals. Such stations can be seen only on off-air recordings: `testdata/` does not have them. Every new series should be checked for this: whether most of the messages that `jt9` has and `fts` does not have belong to one sender.
- **The evening 40 and 80 m are clean even without `ATT`,** at least at 14:35–14:53 UTC, at −56…−64 dBm on the S-meter; on 40 m `ATT24` seems to cost about 2 dB of sensitivity. Why the stream saturated on 2 December at 18:25–20:12 UTC is not established: those two series should be re-recorded at the same time of day, first taking a look at the WSJT-X indicator.
- **There are three clean series:** an hour and a half of FT8 and four and a half hours of FT4 on the daytime 20 m and an hour of FT8 on 15 m, and with them two short evening tests. Conclusions about sensitivity on overflowed or clipped audio apply to exactly such audio.
- **On clean air `fts` is steadily ahead of `jt9`:** +3.1 % on 362 periods of the busy 20 m and in each of the ten windows, +2.8 % on the evening 40 m, +1.1 % on the quiet 15 m, where it is not behind in any of the eight windows, +0.6 % on the evening 80 m. The sparser the band, the smaller the advantage: 36–38 messages per period in the first two cases, 13–16 in the last two. It seems to come from subtracting signals that lie on top of one another. `fts` hears no fewer stations than the others: on 20 m 649 against 648 in `jt9` and 644 in live WSJT-X with memory.
- **On a busy band the deadline is met with almost no margin:** the longest fast phase on 362 periods of 20 m is 0.90 s on the development machine.
- **In FT4 `fts` equals the WSJT-X decoder and makes mistakes less often:** 15,507 messages against 15,504 on 2175 periods, 498 stations against 496; truly false decodes 4 against 9 on 6525 periods without signals, 0.06 per hundred periods against 2.0 in FT8. The fast wave takes 0.05 s.
- **FT4 cannot be improved by thresholds:** a lower sync threshold adds at most nine messages out of 15,507, more rounds of subtraction none. The reserve of FT4 remains in what remembers the periods before, and there will be nothing to compare them with: WSJT-X has no memory between periods for FT4.
- **The search band must lie within the receiver's passband.** An FT4 decoder given a band up to 4000 Hz with a filter up to 2.9 kHz loses 6 % of the messages, and with a band up to 5000 Hz, as live at the station, it inflates the SNR at the top of the band by 11–12 dB, in individual decodes by 30. FT8 loses no decodes from a wider band, but the fast phase of `fts` grows from 0.69 to 1.17 s and goes past the deadline. In the engine the search band should be a separate setting with a default of 200–3000 Hz, not the width of the waterfall.
- **The engine's audio input** should downsample with saturation, not with overflow, and show clipping by the waveform: the WSJT-X level indicator showed 50 dB on clipped audio.
- **The bench cannot do this:** compare with `ALL.TXT`. Keeping a decoder session between the files of a series it can do now: `decode-bench --series`.
