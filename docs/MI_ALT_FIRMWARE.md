# Mutable Instruments alternate firmwares: survey, licences and what the sim runs

Surveyed 2026-11-04 from the repositories themselves (cloned and diffed against upstream where it mattered), not from
lists. Every module's alternates the survey found are in the table; "not found" rows say what was looked for.

**Licence rule used.** Upstream (`pichenettes/eurorack`) says: *Code (AVR projects): GPL3.0. Code (STM32F projects):
MIT.* A fork of an STM32F module's code keeps MIT unless its author says otherwise; a fork of an AVR module (Branches,
Frames, Grids, Edges, Yarns-v1 era, Peaks-AVR era...) is GPL-3.0. A port into this tree is allowed only for MIT
(or BSD/ISC) with the source in hand. **GPL firmware is listed and not ported: the repository is not GPL and the owner
has not decided.** The author's *documentation* licence (for example CC BY-NC-SA on a web page) is not the code licence;
where only the page states a licence, the row says so.

**Names.** Upstream asks that derivatives do not carry the name "Mutable Instruments" (the README's "Guidelines for
derivative works"). The app rows say `Parasite`, `Sheep` etc., never "Mutable Instruments Parasite".

## Table

| Module | Firmware | Author | Repository | Licence | Source | What it changes | Port status |
|---|---|---|---|---|---|---|---|
| Clouds | **Parasite** v1.x | Matthias Puech | github.com/mqtthiqs/parasites (`clouds/`) | MIT (README: "licenced under the MIT Licence"; STM32) | yes | Oliverb (the Miverb reverb) and Resonestor (polyphonic resonator, Karplus-Strong) playback modes; ramp/saw/square grain envelopes and much smaller grains; grain Reverse; tempo-synced, stereo (ping-pong) looping delay and stretch | **BUILT** (Clouds app, FIRMWARE row: Stock / Parasite) |
| Clouds | Beat-Repeat + Spectral Clouds v0.42 | Julius Kammerl | github.com/jkammerl/eurorack (`clouds/`, 2017) | MIT (fork README keeps the upstream "STM32F: MIT" licence text; no separate LICENSE) | yes | beat-repeat effect, spectral changes | licence OK, source available, **not built** (see "Not built") |
| Tides (2013) | **Parasite** v1.121 | Matthias Puech | github.com/mqtthiqs/parasites (`tides/`) | MIT | yes | Two-bumps (16-voice harmonic oscillator, centroids/width, sub-oscillator, 1-bit out) and Two-drunks (duophonic random-walk / Bernoulli generator) feature modes; 7-scale pitch quantizer; PLL tweaks | **BUILT** (Tides 1 app, FIRMWARE row) |
| Tides (2013) | **Sheep** | Emilie Gillet (Mutable Instruments) | official: `tides/generator.*` with `WAVETABLE_HACK` in pichenettes/eurorack | MIT (STM32) | yes (already vendored) | wavetable oscillator: Mode picks the bank, Shape/Slope the position in the 8x8 wave grid, Smoothness the wavefolder / low-pass | **BUILT** (Tides 1 app, FIRMWARE row) |
| Tides (2018) | Tides Symbiote 0.1.0 | Leandro B | github.com/leandrob13/eurorack (tag `v0.1.0-tides`) | MIT code (STM32 fork, no LICENSE file of its own); its web page is CC BY-NC-SA 4.0 | yes | four chaotic-attractor / Poly LFO / wavetable modulation options | licence OK, **not built**: the Tides app (tides2) needs its UI rows and the new modulators |
| Tides (2018) | Freshets | Dylan Bolink | github.com/Dylan-Bolink/eurorack (`tides2/`) | MIT (fork of the STM32 tree) | yes | builds on Symbiote: frequency lock, alt output layer per mode, attractors, formant, wavetable and chord engines | licence OK, **not built** (same reason) |
| Warps | **Parasite** v1.01 | Matthias Puech | github.com/mqtthiqs/parasites (`warps/`) | MIT | yes | 9 modes (meta, frequency shifter, dual delay, binaural Doppler panner, dual bit-mangler, Chebyshev waveshaper, ...) | licence OK, **blocked technically**: the Warps app is a Rust clone, not the module's C++ engine, so "Stock" would not be the real stock firmware (see "Not built") |
| Warps | Warps Symbiote 0.4.0-beta | Leandro B | github.com/leandrob13/eurorack (tag `v0.4.0-beta`) | MIT code; page CC BY-NC-SA 4.0 | yes | stereo / dual-parallel filter, ensemble, reverbs (Caveman, Rings, Clouds, Elements), Doppler panner, delays | licence OK, same technical block |
| Marbles | Marbles Symbiote 0.3.0 | Leandro B | github.com/leandrob13/eurorack (tag `marbles-symbiote-v0.3.0`) | MIT code (STM32) | yes | Grids mode (drum engine on T, TB-3PO-style acid sequencer on X), 4-slot pattern bank, Markov / Toggle T models | licence OK, **not built** (see below) |
| Marbles | Truchets 1.2 | Dylan Bolink | github.com/Dylan-Bolink/eurorack (`marbles/`) | MIT (fork of the STM32 tree) | yes | Grids drum generator in the T side, Round Robin / Envelope / Acid X modes, explicit reset | licence OK, **not built** |
| Braids | **Bees-in-the-Trees** v4.1 | Tim Churches | github.com/timchurches/Mutated-Mutables (`braids/`) | MIT (STM32) | yes | more internal modulation, more CV-able parameters, extra models (triple triangle/sine, WTx2, bytebeat...) | licence OK, **not built** (see below) |
| Braids | Renaissance 0.4 | Tom Burns | burns.ca/eurorack.html (download only); the chord engines are also published as MIT packages in lylepmills/eurorack `alt_firmwares/plaits_lab_sdk/packages/braids-renaissance` | MIT for the chord packages (LICENSE: (c) 2012 Gillet, (c) 2018 Tom Burns); the firmware repository itself was not found; **SAM speech engine: licence not established** | partial | SAM text-to-speech, 5 diatonic chord and 5 chord-stack algorithms | chords: licence OK; **SAM blocked** (no source/licence found); firmware source not found; **not built** |
| Peaks | Dead Man's Catch v0.7-beta | Tim Churches | github.com/timchurches/Mutated-Mutables (`peaks/`) | MIT (STM32) | yes | changed trigger/envelope processors | licence OK, **not built** |
| Plaits | Palette (Rubato Audio) banks and engines | Lyle Mills et al. | github.com/lylepmills/eurorack (`alt_firmwares/plaits_lab_*`, rubato.audio/plaits-palette) | MIT / BSD-2 / BSD-3 / ISC per package (the SDK requires one of them); STK-derived parts carry the STK MIT notice | yes | extra engine banks (Lyle's 2024 bank: feedback, subharmonic, granular; Rubato: brass, shakers, metalwork, pulsar, skins, circuit-zaps; Braids Renaissance and Bees-in-the-Trees engines), chord tables, FM options | licence OK, **not built** (a catalogue of ~50 engines, not one firmware) |
| Plaits | official 1.1 / 1.2 banks (phase distortion, 6-OP FM, wave terrain) | Emilie Gillet | pichenettes/eurorack | MIT | yes | not an alternate: the official final firmware | n/a |
| Rings | Mini-Elements | Lyle Mills | github.com/lylepmills/eurorack (`rings/`, `alt_firmwares/README.md`) | MIT (STM32) | yes | internal Elements exciter (bow/blow/strike), frequency lock, alternate chord tables, hold-on-strum, waveform on EVEN; engine at 32 kHz | licence OK, **not built** (see below) |
| Elements | frequency lock (octaves/semitones) | Lyle Mills | lylepmills/eurorack (`elements/`, `alt_firmwares/elements_freqlock_*.wav`) | MIT (STM32) | yes | a UI/CV change (lock the frequency knob) with no DSP change | licence OK; nothing to port in the DSP; **not built** |
| Stages | multi-mode firmware (harmonic oscillator at run time, six DAHDSR envelopes, bipolar/slow/audio-rate LFOs, probabilistic gates, ...) | joeSeggiola, then Bryan Head (qiemem) | github.com/qiemem/eurorack (`stages/`) | MIT (STM32) | yes | alternative segment-generator modes | licence OK, **not built** (see below) |
| Streams | none found | | | | | no alternate firmware found in searches or in the forks inspected | n/a |
| Beads | none found as firmware | | | | | only ports to other hardware (see below) | n/a |
| Branches | **Twigs** | Ari Russo | github.com/arirusso/twigs | **GPL-3.0** (AVR) | yes | alternate firmware | **BLOCKED (GPL)**; no Branches app in the sim |
| Branches | Erbse | Widy75 | github.com/Widy75/Eurorack-Builds | GPL-3.0 inherited from the AVR Branches code (repo not retrievable to confirm) | yes | alternate firmware | **BLOCKED (GPL)**; no Branches app |
| Frames | **Parasite** v1.21 | Matthias Puech | github.com/mqtthiqs/parasites (`frames/`) | **GPL-3.0** (Frames is AVR, so the repository's AVR clause applies, not the MIT one) | yes | quad Euclidean and shift-register modes, preset memory, improved sequencer, autoplay | **BLOCKED (GPL)** pending owner decision; Frames app exists, so this is the row to decide |
| Grids | none found as a Grids firmware | | | | | Grids ideas live inside Marbles (Truchets, Symbiote, MIT) | n/a |
| Yarns | **Loom** v3.0.0 | Chris Rogers | github.com/rcrogers/yarns-loom | MIT | yes | more voices/parts, layouts, a more usable UI | licence OK; a Yarns app is being written by another agent: **not built**, the firmware needs its own Yarns port first |
| Not Mutable Instruments firmware, but related | mi-alchemy (Clouds, Elements, Marbles, Plaits, Warps/Parasite, Meld, Beads ported to the Hermetic Modular Alchemy Lab) | Tim Cox | github.com/timncox/mi-alchemy | repository licence not stated; DSP is MIT (Gillet, Puech) | yes | hardware ports, no new DSP | n/a |

## What is in the sim

| App | Firmware row | Choices | Source in this repo |
|---|---|---|---|
| Clouds | `Firmware` (menu, Playback group; play-kit control 13) | Stock, Parasite (+ `Reverse` row for Parasite) | `vendor/alt/parasites/pclouds`, bridge `vendor/bridge/clouds_parasite_bridge.cc` |
| Tides 1 | `Firmware` (+ `Parasite Feature`, `Parasite Quantizer`) | Stock, Parasite, Sheep | `vendor/alt/parasites/ptides`, `vendor/bridge/tides1_parasite_bridge.cc`, `vendor/bridge/tides1_sheep_bridge.cc` (the vendored stock source compiled with `WAVETABLE_HACK`) |

Details of how the sources are vendored (renamed namespaces so two firmwares link side by side) are in
`vendor/alt/PATCHES.md`. The tests are listed in AGENTS.md's work log.

## Not built, and why

- **Parasites Warps / Warps Symbiote.** `src/apps/warps.rs` is a Rust re-implementation of the module's behaviour
  (12-band vocoder instead of 20, etc.), not a bridge to the real C++ `warps::Modulator`. Adding a "Parasite" choice beside a
  non-faithful "Stock" would be a fake comparison. The honest route is to bridge the real Warps engine first (the other
  agent's MI module work), after which the Parasite is a drop-in like Clouds'.
- **Kammerl Clouds, Rings Mini-Elements, Stages (qiemem), Marbles (Truchets/Symbiote), Tides 2 (Symbiote/Freshets), Braids
  (Bees-in-the-Trees), Peaks (Dead Man's Catch), Plaits Palette banks, Loom.** All are MIT with source and could follow the
  same recipe. Each one is a fork of a whole module tree that also changes the UI/CV layer the sim re-creates by hand,
  so each needs its app's menu extended and its own reference test. They were left for the owner to prioritise, not
  dropped for licence reasons. Rings Mini-Elements and Marbles Truchets are the two with the clearest DSP change.
- **GPL: Twigs, Erbse, Frames Parasite.** Listed, not ported. (Note for the owner: `vendor/eurorack/frames` and the Frames
  app are already AVR code; the GPL question is wider than this task.)
- **SAM (Braids Renaissance).** No source or licence for the speech engine was found; do not port until it is.
