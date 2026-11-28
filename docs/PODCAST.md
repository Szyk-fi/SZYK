# Podcast

A podcasting desk for the Rove: record a show with up to four mics, a caller, music and a pad bank, hear it levelled and ducked as you go, drop chapter markers, and leave with finished files on the SD card. It lives in the Studio / tape family (`src/apps/podcast/`, manifest `apps/podcast/manifest.toml`) on the wide canvas: six panels, R1 for the next one.

## What it does

**ON AIR** (the one to leave open): REC / STOP, PAUSE, MARK, short-term LUFS against a target with momentary, integrated and true peak, level meters for the seven channels and the master, the duck switch with depth and release, the master ceiling, the take card (take number, marks, minutes left on the card), TOUCH-ARM and FADER SPEED. Stopping a take takes two presses (the first arms it for three seconds), so a stray touch cannot end a show.

**MIX**: eight strips (MIC 1-4, CALL, MUSIC, PADS, MASTER), each with its name, a tall fader (218 px of travel) and MUTE.

**PADS**: four banks of eight pads (JINGLES, STINGERS, FX, BEDS), each ONE-SHOT, LOOP, HOLD or TOGGLE; a pad can be renamed; a stop-all; music ducks while a pad sounds (switchable). The factory pads are synthesised; a file called `A1.wav` ... `D8.wav` in `sd/podcast/pads/` replaces its pad (any WAV the reader accepts, resampled to 48 kHz).

**PROCESS**: per channel, a preset (FLAT, VOICE, DEEP, BRIGHT, CALL, MUSIC), the source (a bus or a mixer input), and the chain high-pass, gate, compressor, de-esser, three-band tone, drawn with its own response curves. The master has a look-ahead limiter and the loudness meter.

**CLEANUP**: voice cleanup per channel, described honestly below.

**SHOW**: the last take's waveform and numbers, a loudness target (-23, -19, -16, -14 LUFS), MASTER TO TARGET, CHAPTERS, CLEAR MARKS, auto-trim with head and tail, LIMITER and RELOAD PADS.

### Names
Channel names (MIC 1 ... or "ANNA") and pad names are edited with the on-screen keyboard (NAME on PROCESS and PADS), up to ten characters. They are saved with the instance, shown on the strips, the meters and the pads, and become the stem file names (`anna.wav`). Names are sanitised for file names and made unique.

### Levels: slow, relative, forgiving
- A finger on a fader does not jump to it: the fader moves by how far the finger moves, times FADER SPEED (10-100 %, default 35 %). Holding L1 makes it five times finer.
- Double-tap a fader to reset it to 0 dB.
- TOUCH-ARM: a fader only moves after the finger has rested on it for a quarter second, so brushing past it changes nothing.
- The dial (K1) nudges the selected channel by 0.5 dB a click (3 dB with L1); K2 selects the channel; the D-pad left / right nudges 0.5 dB.
- The audio never follows a fader step: every level and the master glide in about 30 ms and cannot move faster than 60 dB per second.

### Hardware keys
Keys 1-8 play the pads of the current bank, 9-12 pick the bank, 13 MARK, 14 PAUSE, 15 REC / STOP, 16 stops all pads. K1 press is REC, K2 press is MARK.

## The signal path
Each channel: input, high-pass, CLEANUP (fixed 512-sample delay, always, so switching it never moves the channel against the others), gate, compressor, de-esser, tone, level and pan. The music channel is ducked by the voices; the mix-minus (output "Podcast Mix-Minus") is the mix without the CALL channel, for sending back to a remote guest. The master has the limiter (1.5 ms look-ahead, four-times-oversampled peak detection) and the BS.1770-4 loudness meter. Outputs: "Podcast" (the mix) and "Podcast Mix-Minus"; the mod input "Mixer: Podcast Level".

## Recording
A take is a folder `exports/<show>/take-001/` on the SD card with 24-bit, 48 kHz WAV: `master.wav` (stereo, after the limiter), one mono stem per live channel (named from the channel names; processed, before the fader, so a fader move during the show can be undone in the edit) and `pads.wav`. The file is written by its own thread; the audio thread only pushes into a lock-free ring. Markers go into every WAV as cue points with labels (Audacity, Reaper, Logic, Ableton and Hindenburg read them), into `markers.txt` (an Audacity label track) and `chapters.txt` (a chapter list for podcast hosts). A take keeps recording while you leave the app. The master is the stems' mix plus the limiter's 1.5 ms, so stems and master differ by that delay.

MASTER TO TARGET writes `master-final.wav`: optional trim of silence at head and tail, a gain to the chosen integrated loudness (measured, not guessed: gated BS.1770-4, 0.1 LU histogram), and a limiter pass so the true peak is under the ceiling. The numbers before and after are on SHOW. There is no MP3 export on the device.

## CLEANUP: what it is and is not
**It is classic spectral signal processing, not a neural network, and it is on the device; nothing is sent anywhere.** The panel says so.

- **PURIFY** (the macro): a spectral noise reduction on a 512-point STFT (hop 256, 48 kHz). It estimates the noise floor per frequency bin either from a **learned room tone** (LEARN ROOM TONE: stay quiet for the 3 seconds it listens; FORGET TONE removes it) or, with none learned, by tracking the minimum of the running spectrum. The gain is a smoothed, floor-limited Wiener-style rule with temporal smoothing against musical noise.
- **DE-REVERB**: a late-reverberation estimate (exponential tail model of the previous frames at a 0.6 s decay time) subtracted in the spectral gain.
- **DE-PLOSIVE**: a crossover at 120 Hz (Linkwitz-Riley, flat when idle); the low band is turned down only when it jumps well above its recent level, up to 15 dB, with a 5 ms-class attack.
- **DRY/WET**, **A/B COMPARE** (plays the original at the same delay, so the switch is click-free and level-matched by construction) and a NOISE REMOVED meter in dB.
- The de-esser and the de-thump are in the strip's own chain (PROCESS), so the whole "tone purifier" job is there; nothing is called AI because nothing learns beyond the room tone.

Influences: the Muse Hub TP-1 Tone Purifier and the one-knob voice cleaners of Adobe Enhance Speech, iZotope Dialogue Isolate / RX Voice De-noise, Accusonus ERA and Krisp. Those use trained neural models; this does not and will not sound the same on a hard case (a voice over a noisy street, over music, a barking dog). It is built for steady room noise (fans, hiss, hum, air-conditioning) and a boomy room, where a learned profile does well. Possible later option: RNNoise (BSD-3-Clause, Xiph) or its Rust port `nnnoiseless` (BSD-3-Clause) as a second engine. Neither is bundled; nothing third-party was added for this app (see `docs/NAMING_AND_LICENCES.md`).

### Cost (measured on the build machine, an Apple-silicon Mac, one thread, CPU-time clock)
- All seven strips with cleanup, de-reverb and de-plosive on, pads playing, recording: **5.2 % of one core**.
- One channel of cleanup alone: **0.15 % of one core**.
- The Rove-class budget is not measured here. As a rule of thumb for planning, the Rove's cores are several times slower than the Mac's; at 4x slower the whole desk is about a fifth of a core, and four mics with cleanup is well within what an app may spend. **This is a Mac measurement and has to be repeated on the Rove.**

## Influences
Zoom PodTrak P4 and Rodecaster Pro II (pads with banks and modes, per-channel processing presets, mix-minus for the call, record with chapter markers, a "do not stop by accident" feel), Zoom F-series and Sound Devices (24-bit multitrack, stems and master, markers in the file), Auphonic and the EBU R128 / BS.1770 practice (loudness targets, true peak, loudness range), Adobe Podcast, Descript and Hindenburg (cleanup in one knob, chapters, loudness targets), Muse Hub TP-1 (the purify macro and before / after). Nothing was copied from any of them; the numbers (-16 LUFS for stereo podcasts, -19 for mono, -23 for broadcast, -14 for streaming) are the published conventions.

## Tests
`src/apps/podcast/tests.rs` (DSP against reference numbers: a -23 dBFS 1 kHz stereo tone reads -23 LUFS; absolute and relative gating; K-weighting; the true peak of an fs/4 sine; gate, compressor curve, de-esser, tone, limiter ceiling; ducker timing; cleanup latency, noise removal after a learned tone, voice kept, A/B, plosive, de-reverb; engine level, mute, mix-minus, smoothing; pads; recorder round trip with cue chunks and names; mastering to -23 / -16 / -14 LUFS; trim; relative faders, double-tap, touch-arm, dial nudges; names saved and restored; CPU cost) and `wide_tests.rs` (touch map audit on every channel and the keyboard, every parameter reachable, every panel paints and differs, the buttons do what they say). `PODCAST_PICS=<dir> cargo test --release --lib podcast::wide_tests::pictures` writes real 800 x 432 PNGs of every panel.

## Not done / not verified
Nothing was heard or touched on a Rove. HOLD pads behave as one-shots on touch (no key-up on a touch pad). The show name is fixed ("show"). The live limiter is a look-ahead limiter with true-peak detection, not a certified one: the master-final pass is what is measured. Cleanup is steady-noise only (see above).
