# Tectonic

Tectonic is a bass synth whose sound never sits still: slow geological movement under a playable bass. Max asked for
"another that makes huge evolving bass". A note is a stack of oscillators through a ladder filter and a drive stage;
under it eight very slow modulators, the plates, move the timbre over seconds to minutes. Pressure builds tension
while it sounds and a quake lets it go. The low end stays mono and clean below a crossover.

Code: `src/apps/tectonic/` (`engine.rs` the sound, `dsp.rs` the parts, `plates.rs` the evolution, `seq.rs` the
pattern, `slide.rs` the screen, `tests.rs`). Manifest: `apps/tectonic/manifest.toml`.

## What it is not (read this first)

* Nobody has listened to Tectonic. The tests render it and prove that it sounds and stops, that it moves over a
  minute, that the lows are mono, that every preset is finite, below full scale and free of DC, that it is
  deterministic, independent of the block size and allocation-free. Whether it is huge, or good, is for an ear.
* It is not a model of any hardware. The ladder is the textbook zero-delay-feedback form with one saturator in the
  loop, not a transistor-level Moog model; the drive stage is a plain asymmetric soft clipper.
* The tanh used everywhere is a rational approximation (within 2 % of tanh, never above 1 in magnitude).
* Phase modulation (FM) of the band-limited wavetable is not itself band-limited: a high FM on a high note can alias.
* The wavetable picks one mip level per sample with no crossfade between levels: a long glide across an octave line
  can step the top harmonics.
* CPU figures below are from this Linux build machine (release), not from Rove hardware.

## How to use it

1. Open Tectonic. It opens on HOME, silent, with the preset CRATON (the defaults).
2. Hold a pad: the bottom-left pad is the root (A1 by default; it follows the song key like the other pad instruments),
   then up the scale left to right and row by row. Routed notes (a keyboard, a sequencer) play it too.
3. Hold the note and leave it: the plates move the cutoff, the wavetable, the drive, the detune, the sub and the width.
   HOME draws the last minute of that movement as layers of rock.
4. Pressure builds tension while it sounds (the column beside the layers). With Fault on Auto it quakes by itself
   when the tension is full; a stick click, a touch on the layers or the `Tectonic: Quake` input quakes now.
5. START (SELECT) or F3 runs the mode on PULSE: a drone on the root, a 16-step pattern from the newest held key (or the
   root) or an arpeggio of the held keys.
6. On HOME the platter scrubs the evolution clock: a turn is 30 seconds of movement, forward or back.

## Controls

| Control | What it does |
|---|---|
| Pads | Bass keys in the scale from Root (rank order: bottom-left lowest). Pressure above a light touch opens the filter and adds drive (Touch). |
| Stick | X pushes Cutoff, Y pushes Drive (back to the setting when let go). Click: a quake. |
| SELECT / START, F3 | Runs or stops the mode (Drone, Pulse, Arp). |
| Platter | On HOME: scrubs the evolution clock (30 s a turn). On a page: turns the lit slider (L1 fine). |
| K1 / R1 / stick click on the slide | Screens (the slide kit's rules). K2 and D-pad left / right turn the lit control, up / down walk the controls. |
| Touch | Sliders follow the finger, a double tap resets to the default, the preset chips load a sound, the moon swaps dark / light. A touch on HOME's layers is a quake. |

## Every setting

HOME (macros, each with a modulation input `Tectonic: <name>`):

| Setting | Range (default) | What it does |
|---|---|---|
| Pressure | 0-100 % (30) | How fast tension builds while a note sounds: 100 % fills it in 20 s. Tension adds up to 1.5 octaves of cutoff, 9 dB of drive, resonance, detune, and half again of the plates' depth. |
| Drift | 0-100 % (60) | How far the plates move everything (multiplies every move). |
| Cutoff | 30 Hz - 8 kHz (212 Hz) | The ladder's corner (plus half-octave-per-octave key tracking from C2, the filter envelope, the plates, tension, quakes, pressure). |
| Drive | 0-100 % (35) | 0 to 24 dB, half into the ladder's saturator, half into the asymmetric clipper after it. |
| Weight | 0-100 % (60) | The sine sub an octave down, added clean after the filter and drive. |

SOURCE: Wave (the eight-frame morph: Sine, Triangle, Saw, Square, Pulse, Organ, Formant, Hollow; 30), Blend (wavetable
against the three spread saws; 50 %), Detune (0-50 cents between the saws, 12), FM (phase-modulation index 0-3 rad, 0),
Ratio (the modulator's 0.5, 1, 1.5, 2 or 3 times the note; 1).

FILTER: Reso (35 %, self-oscillates near 100), Env (filter envelope depth, up to 5 octaves; 40 %), Decay (10 ms - 2 s;
400 ms), Slope (24 or 12 dB/oct), Touch (how much pad pressure opens and drives it; 50 %).

EVOLVE: Rate (x0.25 to x4 the plates' speed; x1), Chaos (weight of the two Lorenz plates against the walks and LFOs;
40 %), Restart (Global: the evolution clock runs on; Per note: a note from silence starts it at 0), Seed (1-64; the
same seed and clock give the same movement), Fault (Off, or Auto: quake when the tension is full).

MOVES: Wave mv, Cutoff mv, Reso mv, Spread mv, Drive mv, Sub mv (0-100 %): how far the plates push each one
(at 100 % and Drift 100 %: half the wave range, 3 octaves, 0.3 of resonance, double the detune, 12 dB, 0.4 of sub).

PLAY: Root (C1-C3, A1), Scale (Pent, Minor, Dorian, Phrygian, Major, Chromatic), Voices (Mono, or Para 2 / 3:
paraphonic, separate oscillators through one filter and one envelope), Glide (0-1 s; 60 ms, legato), Attack (1 ms -
2 s; 8 ms), Release (5 ms - 4 s; 300 ms).

PULSE: Mode (Off, Drone, Pulse, Arp), Pattern (P1-P16), Density, Slides, Accents (0-100 %), Step (1/8, 1/16, 1/32,
1/8T, 1/16T of the device tempo). Each pattern's steps draw fixed random numbers, so more density only adds steps.
An accent opens the filter envelope half as much again and shortens its decay; a slide ties into the next step with a
60 ms glide (as on a TB-303, not a model of one).

WEIGHT: Mono (crossover 40-250 Hz; 120), Width (0-100 %, 50 % is the saws' natural spread; 60), Width mv (40 %), Growl
(a three-formant vowel filter, "u" to "a", moved by the plates; 0), Level (80 %), Preset (the ten sounds).

Presets: CRATON (defaults), SUBDUCT (slow drone), MAGMA (driven, FM, growl), FAULT (fast pressure, auto quakes),
BEDROCK (sine-heavy, narrow), PANGAEA (paraphonic pad-bass), SHOCK (pattern with slides and accents), TREMOR (fast
1/32 pattern), ABYSS (very low drone), RIFT (arpeggio). Loading one resets every other setting to its default first.

## How it works (short)

* **Oscillators.** The wavetable has 8 frames x 10 mip levels x 2048 samples, built once by additive synthesis from
  each frame's harmonic series, so every level is band-limited by construction (the top harmonic stays under 0.45 of
  the rate). The saws are PolyBLEP; the centre one goes to both sides, the sharp one left and the flat one right.
* **Filter.** A stereo TPT ladder (Zavalishin, "The Art of VA Filter Design"), the feedback solved exactly each sample,
  tanh on the loop input; 70 % of the bass that resonance takes away is made up.
* **Plates.** Pure functions of the evolution clock and the seed: three discrete Ornstein-Uhlenbeck walks on knots
  joined by Catmull-Rom curves, two sines and a triangle at 8.4 s x powers of the golden ratio (13.6 s to 151 s), and
  the Lorenz attractor (sigma 10, rho 28, beta 8/3) integrated once with RK4 into a 2-hour table. A fixed matrix gives
  each destination its own mix of plates. Because they hold no state, the platter can scrub them both ways.
* **Weight.** DC blocker (about 10 Hz) after the drive; then a Linkwitz-Riley 4th-order crossover: the low band from
  the mid only, the high band in stereo with the side through a second LR4 high-pass (48 dB/oct below the corner);
  then a peak limiter (instant attack, 120 ms release, no look-ahead) and a soft clip at 0.98, so the output can
  never reach 1.0.
* **Real time.** Control values (plates, coefficients) every 32 samples on a counter that runs across blocks, so the
  output is the same for any block size (tested to 1e-4 at 97 against 512 frames). No locks beyond the shared kit's
  bus `try_lock`; no allocation (a counting allocator over 400 blocks says zero).

## Measured

* Evolution, one held A1, default sound, Pressure 0, sampled every 5 s for a minute: the cutoff moved between 162 and
  362 Hz and the spectral centroid between 82 and 151 Hz. With Drift at 0 the cutoff stays put. (A bass note's
  centroid is low; these are the defaults, Drift 60 % and moves 30-50 %: more Drift moves it further.)
* Mono low end, Width 100 %, A1: at 55 Hz the side is 59 dB under the mid; overall the side is 7.7 dB under the mid.
* CPU (this Linux box, release, three paraphonic voices with growl, 512 frames at 48 kHz): mean 97 us, worst 338 us
  per block against a 10,667 us budget (0.9 % mean). Not measured on Rove hardware.
* Tests: 25 in `tectonic::` (`dsp`, `plates`, `seq`, `slide` including the shared slide conformance run, and
  `tests.rs`). Pictures: `SLIDE_PICS=<dir> cargo test --release --lib tectonic::tests::slide_pictures`.

## Not delivered or approximated

* No look-ahead in the limiter; a hot transient is caught by the soft clip, which distorts it briefly.
* The sequencer's step clock follows the device tempo's BPM but is not phase-locked to the transport's beat.
* The patterns are generated, not edited step by step.
* The Arp plays the held keys upward only.
* The slide's PLATTER readout at the bottom names the lit control on HOME too, although on HOME the platter scrubs
  the evolution clock.
* Song key: Root is moved like the other pad instruments' (to where a minor pentatonic fits the key); the other
  scales are built on that note and are not all inside the song key.

## Originality

The ideas (slow random modulation, a chaotic attractor as a modulator, a mono-bass crossover, a 303-style accent and
slide) are well-known techniques; the code, the presets and the look were written for this project.
