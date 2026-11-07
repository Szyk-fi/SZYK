# Permissive-licence sources for new apps and engines

Research note, 2026-11-05. Nothing in this page is built. It lists open-source code and data that could be ported or
vendored into Rove as new apps or engines, what each one adds on top of what the product already has, and which
well-known projects were looked at and **rejected for licence reasons**.

**How the licences were checked.** Each repository was cloned shallow on 2026-11-05 and the licence read from the
`LICENSE`/`COPYING` file on the default branch, then every source file was searched for `GPL`, `LGPL`, `Lesser`,
`NonCommercial` and `non-commercial`. Where a repository is a bundle (Faust libraries, Soundpipe, the Workshop
Computer cards, O&C) the licence was read file by file or function by function and the counts are given. Anything
not cloned says so. This is an engineering read, **not legal advice**; "not a trademark clearance" applies to every
name in this page. MPL-2.0 is flagged separately (file-level copyleft: fine to link, edits to MPL files must be shared).

**Assumed target** (from the brief, not measured): Cortex-M55 class (STM32N6: ~800 MHz, Helium MVE, ~4 MB on-chip
SRAM plus external RAM, an int8 NPU), no OS, 800x480 UI, 16 keys, camera, two depth sensors, SD card. "Fit" is a
guess from code size and algorithm until each item is benchmarked on a Cortex-M55 model:
**A** comfortable, **B** needs a CPU/RAM budget or a fixed-point/Helium pass, **C** needs external RAM or is too heavy
to run beside other apps. Effort: **S** days, **M** one to three weeks, **L** a month or more.

## 0. What the product already has (so this page only lists gaps)

From `apps/*/manifest.toml` (94 apps), `docs/MI_*.md`, `docs/RETRO.md` and `vendor/`:

- **Synths and voices:** Plaits (Plaits, 24 engines, Palette variant), Braids (Braids, 47), Elements (Elements), Rings (Rings,
  Mini), Beads (Beads), Clouds (Clouds, Parasite and Kammerl firmwares), Dexed (vendor/dexed, the Apache-2.0 msfa engine),
  Hydra (hybrid synth), June-60, Rev2-style synth, Tinkertone, Theremin, SoundFont (TinySoundFont), Wisp, Starlab,
  Analog Drums (six kits), Vocoder, Swarm, Vistas, Dream.
- **Module-derived utilities:** Warps, Streams, Stages, Peaks, Tides, Tides 1, Frames, Yarns, Marbles, Veils, Blinds, Shades, Kinks, Links,
  Ripples, Shelves, Blades, Ears; O&C (+ Hemisphere, Phazerville), Orca, Turing Machine, Pam's, Chance, Scale Snap, CV Tools.
- **Sequencing and performance:** Loom (16-track), Ledger (tracker), ARP, Chordsmith, Orbit, Anemone, Nebula, Studio
  (clip launcher), Looper, Chop, Slicer, Sample Hunter, Sorter and Mouth Drums (NPU), Tuner.
- **Camera/sensor AI:** Gesture, Face, Color Motion, Crowd; Mouth Drums and Sorter use the NPU.
- **Hosts:** Norns (Lua), Retro (NES, SNES, Game Boy, arcade, Neo Geo via `tetanes-core`, `rboy`, `super-sabicom`,
  `ymfm-sys`, `vendor/gme`), Radio, Controller.
- **Already vendored but not offered as an app:** `vendor/airwindows` holds **524 Airwindows effects** (MIT) compiled
  by `build.rs`; the app that exposed them now lives in `attic/apps/airwindows` and `attic/src/apps/airwindows.rs`.
  `ymfm-sys` (BSD-3-Clause) is already a dependency for the Neo Geo core. Neo Geo licence check (2026-11-07): Geolith is BSD-3-Clause
  (own code; MIT / MIT-0 parts), the safest outside core if the in-house one is ever replaced; FBNeo is non-commercial, gngeo is GPL and MAME is GPL as a whole: none of them is used.

Licence facts about the existing tree that came up while checking (so they are not lost):

- **`vendor/gme` is LGPL-2.1-or-later** (already recorded in `docs/RETRO.md`). Static linking into the closed firmware
  needs a relinking offer. Everything below avoids repeating that.
- **Slint 1.18 is GPL-3.0 / Slint Royalty-free / paid** (already recorded in `docs/RETRO.md`); a closed embedded device
  needs the paid licence. This is the biggest licence line in the whole product, larger than anything on this page.
- **O&C family has no top-level licence file**, about 35 files with no header (already recorded in `vendor/o_c/NOTICE.md`).
  Re-checked today: `mxmxmx/O_C` still has no `LICENSE`; `O_C-Phazerville` README now says "the whole thing is also
  subject to compliance with the GPL". The two GPL-3 files and the Grids data are already left out of the vendor trees.

## 1. Ranked candidates

Ranked by (new capability for a handheld) x (fit) / (effort), with licence cleanliness as a gate: nothing with an open
licence question is in the top ten. "Verified" says what was read.

| # | Candidate | Repo | Licence (verified) | Lang | Size | What it adds vs what we have | Fit | Effort | Risks |
|---|---|---|---|---|---|---|---|---|---|
| 1 | **Airwindows** (resurrect the attic app) | github.com/airwindows/airwindows | MIT, `LICENSE` (c) 2018 Chris Johnson; same file is in `vendor/airwindows`. Already vendored, 524 effects | C++ (VST2 shim) | ~524 plugins, each 1-3 files | A whole effects library: tape, consoles, reverbs, dithers, saturation, EQs, compressors. Today only Umbra, Shelves and Blades are effects of this kind; the app that exposes the 524 is in `attic/` | A for most; B for the heavy reverbs/oversampled ones (benchmark each, mark the rest "too heavy") | S | Name: Airwindows is a brand, give credit, no endorsement. A few plugins hit UB at extreme settings (already audited in `vendor/airwindows/PATCHES.md`) |
| 2 | **Signalsmith Stretch** + Signalsmith DSP | github.com/Signalsmith-Audio/signalsmith-stretch, `.../dsp` | MIT, both `LICENSE.txt` (c) Geraint Luff; no GPL/NC strings | C++ header-only | ~35 KB header + small DSP lib | High-quality **time-stretch, pitch-shift and formant-shift** (polyphonic, no sidechain). We have granular stretch in Clouds and slicing in Chop/Slicer, but no clean warp. Gives Studio clip warp, a vocal harmoniser, "tempo-match this sample", key shift on the Looper | B (STFT, 2 channels; benchmark on M55, use CMSIS-DSP/Helium FFT via its `SIGNALSMITH_USE_*` switch) | M | CPU and latency (hundreds of ms of block delay) |
| 3 | **Basic Pitch** (audio to MIDI, NPU) | github.com/spotify/basic-pitch | Apache-2.0, `LICENSE` + `NOTICE`; model files are in the repo (`nmp.tflite` is **200 KB**, `nmp.onnx` 228 KB) | Python/TF; model is TFLite/ONNX | ~200 KB model | Polyphonic **sing/hum/play into the mic and get notes** (onsets, pitch bends) straight into Loom/Ledger/Studio. Slicer finds onsets and pitch changes; this is full note transcription, and it is the best use of the N6 NPU that is not a toy | B (needs ST Edge AI conversion; CQT front end may need to run on CPU with CMSIS-DSP; confirm every op maps to the NPU) | M | Not all TFLite ops map to the NPU; accuracy on a small mic; Apache-2.0 patent grant is a plus; keep NOTICE |
| 4 | **ymfm** Chip Bay (OPL/OPN/OPM/OPZ/OPQ, SSG, ADPCM, PCM) | github.com/aaronsgiles/ymfm | BSD-3-Clause, `LICENSE` (c) 2021 Aaron Giles; no GPL strings. Same licence as `ymfm-sys` we already ship | C++ | ~13.5k lines in `src/` | A **real FM-chip synth app**: YM2151, YM2203, YM2608, YM2610, YM2612, YM2413 (OPLL), YM3526/3812 (OPL/OPL2), YMF262 (OPL3), YM2164, YM2414 (OPZ), YMF278 (OPL4), YM2149. Today FM is Dexed (DX7) only. Plays VGM, loads .opm/.dmp/.tfi/.dmp patches, which are community scenes | A (ymfm runs on much smaller CPUs) | M (patch editor UI + bank loading) | Chip names are Yamaha trademarks: call the app by function. Patch banks have their own licences: ship none, load from SD |
| 5 | **Pink Trombone** (Faust port) + Face app | github.com/grame-cncm/faustlibraries (`pinktrombone.lib`); original Neil Thapen 2017 (MIT per its page, https://dood.al/pinktrombone/) | MIT, `declare license "MIT"`; header: "The Faust port is MIT-licensed, Copyright 2026 David Braun. It is a derivative" of Thapen's MIT code. **Do not use `zakaton/Pink-Trombone`: it is GPL-3.0** | Faust (compile to C++) | one `.lib` | A **singing vocal-tract model**: tongue, lips, nasal. Wisp is a touch synth and Vocoder needs a modulator; nothing here sings. With the front camera the **mouth/smile/eyebrow outputs of Face drive the tract** ("play it with your face"). Best demo in this list | A/B | S-M | Verify the original page's MIT statement before shipping (it is on the web page, not in a LICENSE file). Soundpipe's `voc.c` is a C port with no header, use the Faust MIT version instead |
| 6 | **STK** instruments | github.com/thestk/stk | STK licence (MIT-like), `LICENSE` (c) 1995-2023 Cook and Scavone; a *request*, not a condition, to send modifications back ("not a binding provision"). No GPL strings in `src/` | C++ | ~92 sources, 45 `rawwaves` | **Recognisable physical-model instruments**: Clarinet, Flute, Brass, Bowed, BlowHole, BlowBotl, Saxofony, Mandolin, Sitar, Plucked, Guitar, BandedWG, ModalBar, Rhodey, Wurley, TubeBell, PercFlut, BeeThree, FMVoices, Moog, Shakers, Drummer. Elements/Rings/Plaits give generic physical models; STK gives named instruments with 3-4 meaningful controls | A | M (per instrument S) | `rawwaves` are STK-licensed, fine. Drop RtAudio/Socket/File code (RtAudio is MIT-like but unneeded) |
| 7 | **libopenmpt** + `ft2-clone`/`pt2-clone` replayers | github.com/OpenMPT/openmpt (libopenmpt); github.com/8bitbubsy/ft2-clone, `pt2-clone` | OpenMPT repo `LICENSE`: BSD-3-Clause (c) OpenMPT Project, (c) 1997-2003 Olivier Lapicque; ft2-clone and pt2-clone: BSD-3-Clause (c) Olav Sorensen. The OpenMPT tree bundles third-party code (lame, miniz, mbedtls) with other notices: **take `libopenmpt/` only** | C++ / C | libopenmpt ~100k+ lines | **Play .mod/.xm/.s3m/.it from the SD card** (the whole modarchive scene), split into stems/channels into Studio or the sampler, or use it as a tracker engine. Ledger is our own tracker with Plaits voices; this adds the existing music | A/B | M | Module files' own copyright (never ship any); keep libopenmpt out of GPL build options |
| 8 | **Cartridge SDK**: Heavy (`hvcc`) + Faust | github.com/Wasted-Audio/hvcc; github.com/grame-cncm/faust, `faustlibraries` | hvcc **compiler is GPL-3** (tool only, never linked). Its **static C runtime is ISC** (`HvSignalVar.h` header: "Permission to use, copy, modify, and/or distribute", (c) Enzien Audio) and the generated files are copyright-your-own. Faust compiler is GPL-2 with an output exception; **its libraries are per-function** (see section 3) | Pd patches (hvcc), Faust DSP | runtime ~100 KB | The **"cartridge" idea made real**: anyone drops a Pure Data patch or a Faust `.dsp` into a folder, a Mac tool turns it into a native app (a cartridge) with the 16 keys, screen and sensor inputs mapped. Norns runs Lua scripts, but nothing runs Pd/Faust. This is the community multiplier | A (generated C is light) | L (generator, UI mapping, packaging; the licence work is small) | Faust libraries: only use functions licensed STK-4.3/MIT/ISC/BSD, check each. hvcc generated code carries a default Enzien copyright header unless told otherwise (keep or replace via `--copyright`) |
| 9 | **sfizz** + **VCSL** (CC0) | github.com/sfztools/sfizz; github.com/sgossner/VCSL | sfizz: BSD-2-Clause (c) sfizz contributors; VCSL: CC0 1.0 (`LICENSE`) | C++; SFZ data | sfizz ~24 MB repo; VCSL **5.8 GB** (pick subsets) | SFZ sampler with velocity layers, round-robin, keyswitches, filters and ~hundreds of free CC0 instruments (VCSL ships orchestral and world instruments as SFZ). SoundFont app uses TinySoundFont (SF2, no layered SFZ) | B/C (RAM streaming from SD is the issue; sfizz is heavier than TSF) | L | Check each bundled dependency (sfizz pulls abseil, kissfft, simde, pugixml, st_audiofile with dr_libs/stb_vorbis: all permissive, but list them). libsndfile (LGPL) is optional: do not enable |
| 10 | **Spectral Multiband Resonator** | github.com/4ms/SMR | MIT, `LICENSE` "Software" section (c) 2015 Dan Green; the *hardware* is CC BY-SA-NC and is not used | C | ~50 files, STM32F4 | A **20-band resonant filterbank** (rotate, tilt, Q, freeze): spectral colouring you play with the 16 keys; nothing like it here (Ripples/Blades are filters, Shelves an EQ) | A | M | 2015 code, STM32F4 codec glue to be dropped; name "4ms" and "SMR" are theirs |
| 11 | **RNNoise** + **Speex DSP** | github.com/xiph/rnnoise; github.com/xiph/speexdsp | rnnoise: BSD-3-Clause (`COPYING`, (c) Valin, Amazon, Mozilla); speexdsp: BSD-3-Clause (`COPYING`, (c) Xiph.Org, Analog Devices) | C | rnnoise `src` ~350 KB incl. model weights | Mic denoise for **Field** and vocal sampling, plus a good resampler and AEC pieces. Nothing like it today | A | S | Model weights are in the C source; check the training-data note in `datasets.txt` before shipping |
| 12 | **WORLD** vocoder | github.com/mmorise/World | BSD-3-Clause style (`LICENSE.txt`, "Neither the name of the M. Morise ..."); (c) Morise | C++ | 768 KB | Analysis/resynthesis of a voice: **pitch, formant and "robot/choir" re-synthesis**, much better than a channel vocoder for speech. Pairs with Mouth Drums and Vocoder | B (analysis is heavy; resynthesis is cheap; analyse offline) | M | Name clause: no use of the author's name to endorse |
| 13 | **CloudSeed** reverb | github.com/ValdemarOrn/CloudSeed | MIT, `license.txt` (c) 2018 Valdemar Erlingsson | C++ | 864 KB | Lush algorithmic reverb. We have Oliverb/Clouds reverb, Starlab's tank and the Airwindows reverbs: low novelty | B/C (many delay lines, wants external RAM) | M | Redundant; only if the Airwindows reverbs prove too thin |
| 14 | **SID in zlib**: `floooh/chips` `m6581.h` + `ay38910.h` | github.com/floooh/chips | zlib/libpng `LICENSE` (c) Andre Weissflog; `m6581.h` says "based on tedplay (c) 2012 Attila Grosz, used under Unlicense" | C single headers | m6581.h 756 lines, ay38910.h 666 | The only **permissively-licensed 6581 SID** found, plus AY-3-8910. reSID and libsidplayfp are GPL. Fidelity is below reSID (tedplay-style), which suits a pocket SID synth | A | S-M | Fidelity; the c64 name is a trademark; do not call it a "SID emulator" in marketing, call it a voice |
| 15 | **SameBoy APU** | github.com/LIJI32/SameBoy | Expat (MIT) for everything except the iOS and HexFiend folders (`LICENSE`) | C | `Core/apu.c` 2,772 lines | A **Game Boy sound-chip instrument** (2 pulse, wave, noise) with the wave RAM editor. The Retro app already runs `rboy` for whole games, but not as an instrument | A | S-M | Game Boy is a Nintendo mark |
| 16 | **Workshop Computer cards** (MIT ones only) | github.com/TomWhitwell/Workshop_Computer | **No top-level licence.** 144 releases, per-card licence: 35 card LICENSE files read "MIT License" (list in section 2), 3 GPL-3, 2 "GPL-3.0-or-later" (one is `03_Turing_Machine`), 2 "Laboratory 0 Freeware", 1 MPL-2.0, and **87 of the 144 cards have no licence file at all** (57 have one). `ComputerCard.h` (the shared header) is MIT | C++ (Pico SDK) | each card 1-3 files | Ready reference for **bytebeat, tape bias/grade, skipping stones, 8mu, Voder, BitPhase, quantiser, clockwork, wild pebble, dub warning ...** small ideas that fit a 16-key handheld | A | S each | One card (`64_voices_of_sid`) is MIT but links **reSID (GPL-2)**: not usable. Always read the card's own LICENSE; do not assume the repo's |
| 17 | **TIC-80** (fantasy console as a cartridge format) | github.com/nesbox/TIC-80 | MIT, `LICENSE` (c) 2017 Vadim Grigoruk; `LICENSES/` folder for bundled libraries (read it per library) | C | 18 MB | A second **cartridge ecosystem** (Lua/JS/Wren games with a built-in music and SFX tracker). Overlaps the cartridge idea more than the sound; not a music instrument | B | M | The `baremetalpi` port pulls in third-party GPL-mentioning files: leave it out |
| 18 | **DaisySP** | github.com/electro-smith/DaisySP | MIT, `LICENSE` (c) 2020 Electrosmith. Many modules are ports of Emilie Gillet's Plaits/stmlib (MIT) and Soundpipe (MIT, see warning) with their own headers. `DaisySP-LGPL` is a **separate, empty submodule** and `USE_DAISYSP_LGPL` is off: leave it off | C++ | ~60 modules | Small clean building blocks: phaser, flanger, chorus, autowah, tremolo, decimator, sample-rate reducer, wavefolder, overdrive, ladder, SVF, KarplusString, modalvoice, FM2, formant/VOSIM, granularplayer, drums, looper, harmonic oscillator. Most of the voices are already here via Plaits; the effects are the gap | A | S per module | The ported Soundpipe parts (see row 22) |
| 19 | **fundsp** | github.com/SamiPerttu/fundsp | MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`), version 0.23, `no_std` keyword in `Cargo.toml` | Rust | 2 MB | A **graph DSP language in Rust** (filters, reverbs, oscillators, waveshapers). Fits the Rust core if we want to write new engines quickly; adds no sound by itself | B (check `no_std` + `alloc` features on the target) | M | Allocations in graph building must happen off the audio thread |
| 20 | **rubato** + **dasp** + **realfft** | github.com/HEnquist/rubato; github.com/RustAudio/dasp | rubato: MIT/Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`); dasp: MIT/Apache-2.0 | Rust | small | Resampling for sample import (44.1 to 48 k, SRC at record) and sample-format glue. Infrastructure, not an app | A | S | None |
| 21 | **CMSIS-DSP** | github.com/ARM-software/CMSIS-DSP | Apache-2.0, `LICENSE` | C | 210 MB repo (use `Source/` only) | **Helium/MVE-accelerated FFT, biquads, FIRs, matrix** for every item above that needs an FFT. Not a feature but it decides whether #2, #3, #12 fit | A | S | Large repo; vendor only the files used |
| 22 | **Soundpipe** (original modules only) | github.com/PaulBatchelor/Soundpipe | `LICENSE` is MIT (c) 2020 Paul Batchelor, **but 53 of its 132 modules say "extracted from the Csound opcode ..."** (`reson`, `revsc`, `bar`, `moogladder`, `mincer`, `streson`, `pareq`, `fof`, `dcblock` ...). Csound is **LGPL-2.1**. Others are generated from Faust (`zitarev` is Fons Adriaensen's Zita, `vocoder`, `jcrev`) | C | 132 modules | Original modules worth taking: `padsynth`, `paulstretch`, `talkbox` (mda, MIT), `diode` (Pirkle design). Everything labelled Csound is a licence question | B | S per module | **Do not vendor the library wholesale.** Take named modules after reading each header |
| 23 | **sndkit** | github.com/PaulBatchelor/sndkit | `COPYING`: org files CC0; code tangled from them is Unlicense OR MIT (`UNLICENSE`, `LICENSE.MIT`) | C | 4 MB | Literate DSP notes with many algorithms (oscillators, filters, reverbs). A source of clean public-domain reimplementations | A | S per algorithm | Bundled `dr_wav.h` is public domain/MIT-0 |
| 24 | **Teensy Audio Library** | github.com/PaulStoffregen/Audio | MIT per file (81 of 83 `.cpp` carry the notice; the two without are the codec control files). `Vocoder19Band.ino` example says GPL2: **leave `examples/` out** | C++ | 28 MB | Reference for freeverb, granular, wavetable, FIR, Karplus-Strong, chorus, flange. Heavily Teensy/M4 specific (DMA, `dspinst.h` inline asm, fixed-point) | B | M | The wavetable examples carry instrument data of unclear licence (GM sample sets): do not ship them |
| 25 | **glicol** | github.com/glicol/glicol | MIT, `LICENSE` (c) 2020 Qichao Lan | Rust | 9 MB | Live-coding graph DSL with a parser, usable offline. Text entry on a 16-key device is poor | B | M | Low fit for the UI |
| 26 | **RTNeural** + **NeuralAmpModelerCore** | github.com/jatinchowdhury18/RTNeural; github.com/sdatkinson/NeuralAmpModelerCore | RTNeural: BSD-3-Clause (but bundled **Eigen is MPL-2.0**, flag); NAM core: MIT | C++ | 13 MB / 4 MB | Real-time neural amps and effects ("capture your pedal"). Heavy on a CPU, a natural NPU target if models are small | C for LSTM captures; B for WaveNet-small | L | Each NAM capture/profile has its own licence (CC variants, sometimes NC): ship none |
| 27 | **mGBA** audio, **ares** cores | github.com/mgba-emu/mgba; github.com/ares-emulator/ares | mGBA: **MPL-2.0** (`LICENSE`). ares: ISC (`LICENSE`) but the PS1 GTE files mention GPL: audit per core | C / C++ | 83 MB / 45 MB | Console sound hardware (GBA, SNES S-DSP, Genesis, PCE) as instruments. Retro already runs games | B | M-L | MPL flagged; ares per-core audit |
| 28 | **sfxr/ZzFX** | github.com/KilledByAPixel/ZzFX; sfxr | ZzFX: MIT (`LICENSE`, (c) 2019 Frank Force). `grimfang4/sfxr` has **no licence file** | JS (ZzFX) | tiny | "Bleep" sound-effect generator, a toy app for beginners | A | S | Port ZzFX only; sfxr has no stated licence |
| 29 | **Mozzi-style synths** | github.com/sensorium/Mozzi | **LGPL-2.1-or-later** (README line 177) | C++ | 41 MB | Rejected, see section 4 | n/a | n/a | n/a |
| 30 | **Hagiwo** modules, Modulove ports | note.com/solder_state; github.com/modulove/A-RYTH-MATIK; github.com/Testbild-synth/HAGIWO_arduino_oscillator | Hagiwo's own page states **no licence**, only a request to link back ("not mandatory"). The Modulove and Testbild repos carry an MIT `LICENSE`, but that is **a re-licensing by a third party of code they did not write** | Arduino C++ | small | Euclidean drum sequencer, oscillators: ideas we already cover (Loom, Chance, Marbles) | n/a | n/a | Rejected, see section 4 |

## 2. Data and sample sets (licence checked, ship nothing in the firmware image by default)

| Set | Source | Licence (verified) | Notes |
|---|---|---|---|
| **AKWF single-cycle waveforms** | github.com/KristofferKarlAxelEkstrand/AKWF-FREE | `LICENSE.md` = CC0 1.0 | Use the original `AKWF/` set only (**65 folders**). The repo has **43,649 `.wav`** files and folders named after other synths (`AKWF--Alchemy--Camel-Audio`, `AKWF--Akai-MPC` ...): treat the extras as unverified provenance |
| **VCSL** (Versilian Community Sample Library) | github.com/sgossner/VCSL | `LICENSE` = CC0 1.0 | 5.8 GB, SFZ-ready: ideal with row 9 |
| **STK rawwaves** | github.com/thestk/stk `rawwaves/` (45 files) | STK licence | Fine with row 6 |
| **Faust `dx7presets`** | github.com/grame-cncm/faustlibraries | not stated per file | We already have Dexed presets: skip |
| **Tidal Dirt-Samples, Hydrogen kits, GeneralUser GS soundfont** | various | mixed / custom, not verified here | Not a safe default. If a drum or GM bank is bundled it needs its own check |

Workshop Computer cards whose own `LICENSE` reads MIT (read 2026-11-05): 101_Gnarly_C1ZZL3, 104_barbers_pole,
105_voder, 108_GBA, 110_Impermanence, 111_8mu_cv, 112_Equanimity, 113_Constancy, 115_Temperance, 118_JP8K,
122_You_Spin_Me_Round, 14_cvmod, 174_Skipping_Stones, 197_CosmikM1N1D, 202_ScaryLingo, 26_clockwork,
333_Spatial_Disorientation, 34_dual_quant, 389_Qi_Gong_Timer, 433_sense_of_space, 45_bends, 49_Tape_Bias,
505_dot_dash, 52_F1shnet, 54_Tapegrade, 580_Vortex_Runner, 58_LoChoVibes, 59_BitPhase, 662_Workshop_Scope,
74_Wild_Pebble, 77_PunkConfusion, 818_Bibesque, 833_BuzzyBee, 84_CosmikC1zzl3, 85_plant_holder,
873_Blueberry_Smoothie, 87_fr330hfr33, 90_Pantograph, 92_quattro_formaggio, 999_Dub_Warning. A card whose LICENSE
is MIT can still embed code under another licence (check includes).

## 3. Faust libraries: licence by function (verified by `declare ... license` lines)

The `faustlibraries` repo has no single licence. Counting the per-function declarations in the `.lib` files:
272 STK-4.3 (MIT-style), 192 MIT, 31 LGPL-2.1-or-later **with Faust exception**, 33 GPL-3.0-only, 6 LGPL-2.1-only,
2 LGPL-3.0-only, 2 LGPL-2.1-or-later, 2 GPL-2.0-or-later, 2 AGPL-3.0-only, 1 ISC, 1 BSD-3-Clause. Rules for the Cartridge SDK:

- **Allowed:** STK-4.3, MIT, ISC, BSD-3-Clause, and the "LGPL-with-Faust-exception" functions (the exception lets
  generated code be used under any licence; read the wording once before relying on it).
- **Blocked list (add to the SDK's linter):** all of `compressors.lib` that is GPL-3 (limiter_lad_*, FFcompressor_N_chan,
  RMS_*), `reverbs.lib` `vital_rev` and `kb_rom_rev1` (GPL-3), `hysteresis.lib` `ja_*` (LGPL-2.1-only, no exception),
  `interpolators.lib` `frwtable`/`frdtable` (LGPL-3), `basics.lib` `parallelOp/Min/Max/Mean/RMS` (GPL-3) and
  `processArray`, `tabulateNd` (AGPL-3), and every `demos.lib` demo marked GPL/LGPL (greyhole, jprev, vital_rev).
- Libraries with no `declare license` lines (`physmodels.lib`, `oscillators.lib`, `filters.lib` header) carry a file-level
  "GRAME LICENSE" LGPL block: read the **function** license, not the file header.

## 4. Rejected for licence reasons (do not port, do not read the source while writing ours)

| Idea | Licence found | Why it is out |
|---|---|---|
| **Surge XT, sst-filters, sst-effects, sst-waveshapers, sst-basic-blocks** | GPL-3.0 (`LICENSE` files read; sst repos too) | GPL |
| **Vital, Helm** | GPL-3.0 (read) | GPL |
| **Cardinal, VCV Rack plugins incl. Befaco, Valley** | GPL-3.0 (Cardinal, VCVRack/Befaco, ValleyAudio read; Befaco ships `LICENSE-GPLv3.txt`) | GPL |
| **4ms MetaModule firmware** | GPL-3 + a "MetaModule License" (read) | GPL |
| **Cmajor** (`SoundStacks/cmajor`) | "dual GPLv3 (or later) / Commercial license" (`LICENSE.md`) | GPL unless paid |
| **Mozzi** | LGPL-2.1-or-later (README) | LGPL on closed firmware |
| **reSID**, **libsidplayfp**, VICE SID | reSID: GPL-2 headers; libsidplayfp: GPL-2 `COPYING` | GPL. Use #14 |
| **Nuked-OPL3, Nuked-OPM** | LGPL-2.1 (`LICENSE`) | LGPL. ymfm replaces them |
| **FluidSynth, OxiSynth (Rust)** | LGPL-2.1 (FluidSynth `LICENSE`; OxiSynth crates `license = "LGPL-2.1"`) | LGPL. TinySoundFont and rustysynth (MIT) are the replacements |
| **Csound opcodes and anything "extracted from Csound"** | LGPL-2.1 (`COPYING`) | Includes 53 Soundpipe modules |
| **Rubber Band** | GPL-2 (`COPYING`) | Use Signalsmith Stretch |
| **aubio** | GPL-3 (`COPYING`) | Use Basic Pitch / `sevagh/pitch-detection` (MIT, YIN/McLeod) |
| **LittleGPTracker (current)** | GPL-3.0 (`LICENSE`: "originally BSD 3-Clause", the maintained fork is GPL) | Only the old BSD-3 commits are usable and they are unmaintained |
| **TidalCycles / Strudel** | GPL-3 (Tidal `LICENSE`) / AGPL | GPL |
| **Rebel Technology EARS patches** (`OwlProgram`) | GPL-3 (read) | GPL |
| **hvcc compiler** | GPL-3 (tool only) | OK to run as a build tool; never link it or ship it |
| **Pink Trombone fork by zakaton** | GPL-3 | Use the Faust MIT port |
| **Hagiwo modules and the MIT relabels** | no licence from the author | A third party cannot grant MIT for another's work |
| **Workshop Computer `64_voices_of_sid`** | MIT card around **reSID (GPL-2)** | GPL inside |
| **Workshop Computer cards with no LICENSE file (87 of 144)** | none | No grant |
| **Mutable Instruments AVR projects** (Grids, Branches, Edges, Frames-AVR, Peaks-AVR ...) | GPL-3 (upstream README) | Already excluded; Phazerville's Grids data left out |
| **RAVE, MusicGen weights, Stable Audio weights** | non-commercial / community licences (not cloned; per their model cards) | NC |

## 5. Recommended top ten and build order

Why this order: each step is either almost free (it already exists in the tree), a differentiator nobody else has in a
pocket device, or it multiplies what comes after. The first four are done in the time one "big" item would take.

1. **Airwindows Rack (S).** Restore the attic app. 524 effects are already compiled; this is the cheapest "wow, 500
   effects" in the product. Do a CPU sweep on the target model and tag each effect A/B/C so the list only shows what runs.
2. **Signalsmith Stretch (M).** Turns Chop, Slicer, Looper and Studio from "slice and loop" into "stretch and pitch
   anything to the tempo and key". Gives a vocal harmoniser. Proves the CMSIS-DSP FFT path that rows 3 and 12 need.
3. **Basic Pitch audio-to-MIDI (M).** Hum or play into the mic, get notes in Loom/Ledger. The NPU is already in the
   device (Mouth Drums, Sorter), this is the model that makes people say "it hears what I sing". Spike first: confirm
   the 200 KB model converts with every op on the NPU.
4. **Chip Bay on ymfm (M)**, with emu2413/emu8950/ayumi and the zlib `chips` SID/AY as extra voices. One app, nine
   Yamaha families, a 40-year library of community patches, tiny CPU. Neighbouring SameBoy APU and chips SID are one
   more S each.
5. **Pink Trombone + Face (S-M).** Face already outputs mouth/smile/brows. A singing vocal tract played with your face
   and the depth sensors is the screenshot and the demo clip. Uses the MIT Faust port, not the GPL fork.
6. **STK instruments (M).** Named physical instruments (clarinet, bowed, sitar, mandolin, Rhodey, tubular bells)
   with the 16 keys as a playable instrument. Makes the "orchestra-instruments" idea concrete at low CPU.
7. **Module player on libopenmpt (M).** Opens the modarchive and every tracker scene file; per-channel stems into
   Studio. Cheap, loved by exactly the people who buy handheld tools.
8. **Cartridge SDK on hvcc + Faust (L).** The long-term moat: anyone can write a cartridge in Pd or Faust, a Mac tool
   builds it into the format. Build it after 1-7 so the app interface is stable. The lint list in section 3 keeps GPL
   functions out.
9. **sfizz + VCSL (L).** CC0 orchestral and world instruments as real velocity-layered sample instruments. Heavy; do it
   when SD streaming is proven.
10. **Spectral Multiband Resonator (M).** A 20-band spectral resonator you play with the keys; an effect nobody has in a
    pocket box. Fills the "weird" slot.

Runner-ups, in order: RNNoise + Speex DSP for Field (S); WORLD voice morph (M); CloudSeed reverb (M); TIC-80 as a
second cartridge format (M); DaisySP effect pieces on demand (S each).

## 6. Things to settle before any of this ships

- **Notices screen.** `assets/third_party/licences.tsv` is the existing registry (837 rows: `crate`, `core`, `mame`,
  `mi`, `vendor`). Every item above needs a row with the verified licence text and copyright; `settings_licences.rs` shows it.
- **Patents.** None of the algorithms above (FM chips from the 1980s, SID, Pink Trombone, STK, Freeverb-family reverbs)
  has a known live patent claim; Basic Pitch ships under Apache-2.0 (explicit patent grant); Signalsmith Stretch and WORLD
  are not known to be patent-encumbered. This is not a freedom-to-operate search.
- **Trademarks.** Use function names: not "Yamaha YM2612", "SID", "Game Boy", "Dexed", "Teensy", "Airwindows" (as an
  endorsement), "Mutable Instruments", "Pink Trombone" (credit only), "Cmajor". `docs/MI_RENAME.md` already sets the rule.
- **Closed-device blockers that are not on this page's list:** Slint (paid licence for a closed embedded device) and
  `vendor/gme` (LGPL relinking). Everything in the top ten is MIT/BSD/ISC/Apache/zlib/CC0 and does not add to that list.
