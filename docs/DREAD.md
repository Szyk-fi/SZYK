# Dread

An experimental synthesizer for enormous sounds: drones, basses, pads, leads, impacts, textures, choirs and arpeggios.
The screen is black, white and grey with thin lines and chamfered corners; the only colour is the neon visualiser, which
is drawn from the real output (spectrum, scope, phase, spiral, particles), as a framed window on the MASS, SHAPE, SPACE
and PLAY pages and a LAYERS strip, and full screen on its own page.

## Sound
- **Oscillators.** Two banks (A, B), each 1 to 16 detuned unison voices with per-voice drift and stereo spread. Wave: saw,
  pulse (with width), table (a bank of 16 original generated wavetables morphed by position) or FM (ratio and amount, limited
  so the sidebands stay band-limited). Every wave is band-limited (mipmapped additive tables; aliasing is measured by a test).
- **Layers.** Sub (with an octave stack), noise (brown to blue), a formant choir (vowel and shift) and a struck-metal comb
  resonator.
- **Filters.** A 24 dB / 12 dB ladder, band-pass, high-pass or notch with drive, plus a second formant or comb filter.
- **Shaping.** Drive and a sine wavefolder (2x oversampled), bit and rate crush, and Impact (a sub-harmonic octave that
  follows the low band's envelope).
- **Motion.** Three envelopes (attack, decay, release up to 120 s), two LFOs (sine, triangle, saw, square, S&H, smooth; free
  or key-synced), a slow random Evolve, a 12-slot matrix (16 sources, 23 destinations) and five macros.
- **Space.** Ensemble, tempo-synced multitap delay, a hall (8-line feedback network with freeze), the Abyss (shimmer with a
  pitch-shifted feedback, freeze), a spectral freeze (a frozen spectrum with random phases), width and a look-ahead limiter.
- **Playing.** Poly, mono, legato, drone (a key press latches, the next press lets go), arp (eight patterns, six directions,
  gate, swing) and hit (one-shot). Velocity, aftertouch, mod wheel, pitch bend, the stick, both hands and pad pressure are
  mod sources.

## Macros
MASS widens, detunes and thickens; DARK closes the filter and the colour; MOTION adds drift, ensemble and movement; HEAT adds
drive, fold and resonance; DEPTH pushes it into the hall, the Abyss and the delay. The PLAY page lists what the focused
macro moves.

## Wiring
Audio: **Dread** on the Mixer and the audio bus (the bus carries the voice before the fader). Notes: an instrument on the note
bus. Modulation in: Cutoff, Mass, Dark, Motion, Heat, Depth (and the Mixer level). Modulation out: Env, LFO 1, LFO 2, Evolve,
Level, Gate. ASSIGN is not offered: the app reads the stick and hands itself (they are sources in its matrix).

## Real time
Nothing is allocated or locked on the audio thread (a test counts allocator calls in every play mode with every effect on).
Measured by `cpu_cost_is_measured_and_inside_the_budget` on the development host (one core): worst case (8 voices x 32
oscillators, every layer and effect) about 16 % of real time, a typical patch (4 voices, 7 unison, hall and ensemble) about
4.5 %, idle about 1.5 %. An 800 MHz-class core is slower than the host; a rough scale-up is in `AGENTS.md`.

## Presets
185 original presets in ten categories: Drone, Bass, Pad, Lead, Impact, Texture, Choir, Arp and, new, Pulse (relentless sequenced basses and
arps in ARP mode) and Noir (80s dark-synth and film-score pads, leads, a distant horn, risers and falls). Settings only; none was heard by ear.

## Files
`src/apps/dread/`: `dsp.rs` (tables, filters, envelopes, LFOs), `fx.rs` (effects), `params.rs` (every control), `voice.rs`,
`engine.rs`, `viz.rs`, `ui.rs`, `mod.rs` (app glue), tests in `dsp_tests.rs`, `tests.rs`, `preset_tests.rs`. Presets:
`tools/gen_dread.py`, `tools/dread_presets.py`, `assets/presets/dread.json`.
