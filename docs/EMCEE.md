# Emcee

A rap-flow generator and babble voice. It is not a text-to-speech engine and has no words, lyrics or imitation of any artist:
it makes the **rhythm of syllables** that sixteen styles of hip-hop flow have, locks it to the project clock, sends that rhythm out
as gates, CV and notes, and lets a small vocal-tract model say the *sound* of the syllables ("buh-dah-ee", "yeah", "woo").

Code: `src/apps/emcee/` (`flow.rs` pattern generator, `voice.rs` formant voice, `engine.rs` audio processor and shared state,
`ui.rs` canvas screens, `mod.rs` the app, `tests.rs` end-to-end tests). Manifest: `apps/emcee/manifest.toml`.

## Flow engine
- 24 ticks per beat, 96 per bar; patterns of 2, 4 or 8 bars (up to 512 syllables). Every syllable has a tick, a 1/8-tick offset
  (swing and pocket), length, velocity, accent, flags (phrase start, breath, phrase end, ad-lib, word start), a pitch contour
  step, a vowel (and a second vowel for a glide), an onset consonant and a coda consonant.
- Everything is a pure function of the controls: `rnd(stream, key, purpose)` is a stateless hash, so the same SEED and controls
  always give the same pattern, on the UI thread and on the audio thread (a test compares them). No allocation on the audio thread.
- VARIATION decides, slot by slot, whether later cycles reuse the first cycle's random stream (0 = an exact loop). MUTATE re-rolls
  about a third of the slots; REGEN draws a new seed.
- Styles (rhythm models, not recordings): BOOM BAP, OLD SCHOOL, WEST BOUNCE, CALL & RESPONSE, CRUNK CHANT, TRAP TRIPLET,
  DOUBLE TIME, CHOPPER, SING-RAP, MUMBLE DRAG, DRILL, GRIME 140, MULTISYLLABIC, FREESTYLE (phrases, breaths, ad-libs), ROBOT FLOW,
  ABSTRACT POLY. Each has its own grid, density range, accent habit, phrase length, pause length and pitch-contour amount.
- Controls: STYLE, DENSITY, SWING, POCKET, ACCENT, VARIATION, SEED, LENGTH (2/4/8 bars), BREATH, AD-LIBS.

## Voice
Rosenberg glottal pulse with jitter and shimmer, five cascaded formant resonators, noise-shaped consonants (19) and breath, ten
vowels. Four voice types (LOW, MID, HIGH, RASP) and a SIZE that moves every formant together. MELODY sings the pitch contour
on KEY and SCALE with GLIDE (auto-tune style snap); GRIT adds fry and drive; BRIGHT tilts the spectrum; STACK doubles or triples the
voice with detune, delay and pan. At the control rate (every 16 samples) only coefficients change.

## Outputs (mod sources, all 0..1)
Emcee: Trig (one pulse per syllable), Accent, Gate (syllable length), Breath, Phrase (phrase start), Phrase End, Bar, Env (syllable
envelope), Pitch (contour), Ad-lib. Mod sources are written once per audio block, so a pulse lasts at least a block. Notes go to the
NoteBus as PITCH (the contour snapped to KEY/SCALE) or DRUMS (kick 36, rim 37, snare 38, clap 39, closed hat 42, open hat 46 from
syllable class). Mod inputs: Density, Grit, Transpose, Reseed; the mixer has an Emcee Level.

## Screens
FLOW (grid of syllables with a playhead, five knobs, MUTATE/REGEN), STYLE (16 pills with thumbnails), VOICE (vowel chart and
knobs), OUT (the ten traces). Pads pick styles, R1 cycles views, K1 mutates, a stick click regenerates. Targets are 36 px or more
(a test checks every zone).

## Presets
`assets/presets/emcee.json`, made by `tools/gen_emcee.py`: 16 styles times up to seven uses (Straight, Pocket Deep, Hype Stack,
Gate Machine, Sung Hook, Sparse Verse, Packed Bar), 107 in 7 categories. The purpose line is generated from the preset's own numbers.
They are settings, not recordings; none was heard by ear.

## What was and was not checked
Checked by tests: determinism, loop and clock lock, tempo changes and AUTO free-run, styles differ (density, grid, accents), the
outputs mean what they say, finite output and a level band for all styles, no allocation in the audio path, no locks or formatting in
audio code (source scan), CPU cost, vowel F1 peaks, size, voice types, consonant shapes, grit, params round trip, touch zones.
Not checked: how it sounds. The voice is measured (formants, level, no clipping), not judged; hardware is untested.
