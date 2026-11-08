# Tessera

An original wavetable / granular / resonator / kernel polysynth for Rove, "Iridium-class by feature set" (see
`IRIDIUM_CLASS_SPEC.md` for the checklist with sources and the done / partial / not done status). Code:
`src/apps/tessera/`; manifest `apps/tessera/manifest.toml`; look: the glass family (`TESSERA` in `src/flavour/glass.rs`).

## Layout of the code
| File | Role |
|---|---|
| `tables.rs`, `samples.rs`, `fft.rs` | generated wavetable pyramid (34 tables x 64 frames x 8 mips) and 16 samples; no third-party material |
| `osc*.rs` | the five oscillator models: wavetable, waveform (PolyBLEP/BLAMP VA), particle, resonator (8-lane modal bank), kernels |
| `filter.rs` | zero-delay-feedback filters (SVF, ladder, diode, formant; 12 modes) and the 10-mode former |
| `modsrc.rs` | 6 envelopes, 6 LFOs, Komplex |
| `fx.rs` | 8 effects, 5 slots per layer |
| `patch.rs`, `engine.rs` | typed patch, mod matrix (40 slots, 29 sources, 83 destinations, via scaler), voices, allocation, unison, layers |
| `arp.rs` | arpeggiator, rhythms, 32-step sequencer |
| `params.rs` | the flat 0..1 parameter store (about 1,700 values), encode / decode |
| `presets.rs` | 58 factory programs |
| `mod.rs` | the Rove app: play screen, navigation, persistence, MIDI, audio processor |

## Playing and editing
The play screen shows 12 dials at a time. Page, Layer, Unit and Bank choose which 12; the dial bank never changes shape
while you cycle (see `LAYOUT_STABILITY.md`). Preset, Category, Letter, Favourite, User slot, Store and Init are on the
first rows. Double-tap puts a dial back to its default; 120 px of drag is the full range.
Pages: Osc, Kernels, Mix, Filter, Env, LFO, Komplex, Matrix, FX, Voice, Arp, Steps, Global.

## Real-time rules
The audio thread allocates nothing and takes no locks (the note queue and bus are `try_lock`; tables and samples are built
on the UI thread in `new`). The patch is decoded from the atomic store only when a control moved. Control rate is every 16 samples.

## CPU (release build, Apple silicon, 48 kHz, % of one core, from `engine::bench::cpu_report`)
| Case | 1 voice | 16 voices | per voice |
|---|---|---|---|
| idle | 0.04% | | |
| wavetable | 2.72% | 5.77% | 0.36% |
| waveform | 0.31% | 4.42% | 0.28% |
| particle | 1.11% | 3.88% | 0.24% |
| resonator | 0.33% | 4.68% | 0.29% |
| kernels | 0.47% | 6.97% | 0.44% |
| heavy (3 osc, 2 filters, former, 20 slots) | | 13.80% | 0.86% |
Effects add 0.06% (EQ) to 0.28% (phaser) each. Run: `cargo test --release --bin portamax-sim tessera::engine::bench -- --ignored --nocapture`.

## Tests
85 DSP and engine tests next to the code (pitch across the keyboard, alias energy, band-limited mips, every model and
filter mode finite and bounded, voice stealing, matrix routing, arpeggiator and sequencer timing, every preset sounds
and stays in range) and 9 app tests in `tests.rs` (every preset sounds through the real audio path, pitch, MIDI velocity
and release, a matrix route, save / restore and user slots, navigation shape, every control under edits, filters, mod inputs).

## Not verified by ear
Everything is verified by measurement (spectra, pitch, levels), not listening. Preset balance, the musical feel of the
envelopes and the character of the filters and effects need a human ear.

## Known gaps
MPE and polyphonic aftertouch, Scala tuning, sample / wavetable import, speech synthesis, step recording, effect
parameters in the matrix, sequencer timing is quantised to the audio block (about 2.7 ms at 128 frames).
