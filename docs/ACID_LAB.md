# Acid Lab

A groovebox: two acid bass synths, a synthesised drum machine with two kits, a pattern and song sequencer, a mixer with two
aux buses, a tempo-synced delay, a drive bus, a kick-keyed compressor and a limiter. The feature set was inspired by that class
of instruments (two bass lines, a drum machine, pattern and song sequencing, a mixer and effects). Every sound, table, picture
and text here is original; no code, table, artwork or wording was taken from any other product or clone.

Code: `src/apps/acidlab/` (`dsp.rs` oscillator, ladder filter, bass voice, delay, drive, compressor, limiter; `drums.rs` the
twelve drum voices; `pattern.rs` patterns, song and their text form; `params.rs` the 89 knobs; `engine.rs` shared state and the
audio engine; `presets.rs` sessions as presets and the patch-file state; `ui.rs` the self-drawn 800x480 screen and its touch
zones; `mod.rs` the app; `tests.rs`, `preset_tests.rs`). Manifest: `apps/acidlab/manifest.toml`. Bank:
`assets/presets/acidlab.json`, written by `tools/gen_acidlab.py`.

## Bass synths (two)
Saw or square oscillator (PolyBLEP, band-limited), a four-pole ladder low-pass (zero-delay-feedback, asymmetric tanh in the
loop, stable at every setting), resonance, env mod, decay, accent amount, drive, slide time, tune (+-12 semitones), level, pan.
- Per step: a note (C1..C6, with the pattern's transpose), ACCENT (louder, brighter, a fast accent capacitor), SLIDE (glides from
  the previous note and holds the gate across the step), TIE (holds the previous note) or REST.
- Patterns of 1 to 32 steps in two pages of 16. Gate Len sets how much of a step a plain note holds.

## Drum machine
Twelve voices per kit: kick, snare, rim, clap, closed hat, open hat, three toms, crash, ride, cowbell. All synthesised from
recipes (swept sine, filtered noise, a six-square metal bank, clap bursts); the closed hat chokes the open hat.
- KIT A: round, sub-heavy, long decays. KIT B: crisp, punchy, short.
- Per voice: tune, decay, level. Per step: on, accent, flam (a quiet grace hit 14 ms ahead). Drum Accent sets how much an accent adds.

## Sequencer
- 8 banks x 8 patterns per part (Bass 1, Bass 2, Drums). Tempo 40..300, swing 0..50 % of a step on odd sixteenths.
- Step edit (touch a step, then NOTE / OCT / ACCENT / SLIDE / TIE / REST) and live record (REC, then play the pads while it runs;
  a pad lands on the nearest step). COPY, PASTE, CLEAR, SHIFT, RANDOM, MUTATE (a few small changes) and one level of UNDO
  (UNDO again redoes). Steps are scheduled sample-accurately inside the audio block, swing included.
- A part takes a newly selected pattern when it comes round to step 0.

## Song mode
Up to 64 sections, each a pattern per part, a repeat count (1..16) and an optional tempo (0 = keep). Loop on/off with a loop
range, PLAY FROM HERE, and the song stops the transport at its end unless looped.

## Mixer and effects
Strips for Bass 1, Bass 2 and Drums (level, pan, mute, solo, delay send, drive send) and the master (gate length, swing).
- Delay: 1/16 .. 3/4 note, tempo-locked, feedback, tone, width, return; the in-loop saturation keeps full feedback tame.
- Drive bus (a send/return), master compressor (threshold, ratio, makeup) with a **Kick SC** amount that lets the kick key the
  ducking of everything else, and a master limiter with a ceiling.

## Sync and signals
- Transport: **Own** (the app's private clock, it never starts or stops the device's) or **Follow** (the device transport),
  set in the shared Transport row. Tempo, start and stop follow the shared conventions; the screen's PLAY toggles the active clock.
  Acid Lab does not read MIDI clock itself: external clock reaches it through the device clock in Follow.
- Notes: each part sends notes through the NoteBus (Plays Bass 1 / Bass 2 / Drums, each own sound or an instrument). Drums use
  the general MIDI map (kick 36, rim 37, snare 38, clap 39, toms 41/45/48, hats 42/46, crash 49, ride 51, cowbell 56).
- Mod outputs: Step Clock, Accent, Bass 1 Gate, Bass 2 Gate, Kick Trig, Snare Trig, Hat Trig, Clap Trig, Bass 1 Pitch, Bass 2
  Pitch (V/oct style). Mod inputs: Bass 1 Cutoff, Bass 2 Cutoff, Run (a gate starts it, falling stops it).

## Screen (800x480)
Header: PLAY/STOP, tempo (- / + / drag), PATTERN|SONG mode, PRESETS, output and gain-reduction meters. Tabs BASS 1, BASS 2, DRUMS,
MIX, FX, SONG. Bass tabs: pattern bank and slot, wave, length, a 16-step grid, step editor, nine knobs, tools. Drums: a 12 x 16
matrix, voice editor, knobs, tools. Dials drag vertically (one drag covers the range), faders and tempo are absolute.

Hardware: pads 1..16 play notes (bass tabs) or voices 1..12 plus ACCENT, UNDO, COPY, PASTE (drums); L1 + pad is an accent;
K1 turns the step cursor (or the focused control on MIX/FX/SONG) and a K1 press plays/stops; the D-pad moves the focus,
K2 edits it and a K2 press resets it; R1 changes tab; the stick click toggles REC.

## Presets
110 sessions in 10 categories (Acid House, Techno, Electro, Breaks, Trance, Hip House, Minimal, Industrial, Downtempo, Italo
Disco), each a tempo, every knob, three bass patterns per part, four drum grids and a five-section song. See docs/PRESETS.md.
The generator uses per-genre grammars and a seeded random number generator; nothing was copied from other banks.

## Saving
The patch file carries every knob, the tempo, the song mode, the selected patterns and the whole pattern text (the `Pattern Data`
row). User presets are kept per copy of the app in `presets_user.json`.

## Offline render
`apps::acidlab::preset_tests::render_preset(index, seconds)` renders a factory preset through the real audio processor to
interleaved stereo samples. `ACID_SHOTS=dir cargo test --release acidlab::tests::render_acid_pictures -- --ignored` draws every
tab at 800x480 (prefix `ACID_PREFIX`, default `acid`).

## Not done / honest limits
Nothing here was heard by ear: pitch, timing, level and tails are measured (`tests.rs`, `preset_tests.rs`), taste is not.
The drum and bass voices are plain models and will not match any particular hardware. Hardware (pads, encoders) is untested.

## Screen (redesign, 2026-11-10)
The 800x480 picture was redone as an instrument panel; every page has a hero visual driven by live state. Drawn from scratch on the
canvas (no artwork, names or layouts from other products). Code: `ui.rs` (pages and touch zones), `skin.rs` (materials and objects),
`widgets.rs` (pure logic, unit-tested).
- Surface: dark graphite chassis, brushed plates lit from the top left, recessed glass windows, engraved tracked caps, one lit accent
  per channel (acid lime Bass 1, cyan Bass 2, orange Drums, magenta FX). Static art is drawn once per page and cached; only the moving
  parts are drawn each frame.
- Knobs are objects: knurled skirt that turns with the value, domed cap, lit pointer, lit tick scale, value in an LCD window.
- Header: transport key with lamp, 5-digit BPM LCD with ghost digits and beat lamp, segmented tab bar with the active lamp and bar,
  activity lamps per part, output meter with peak hold, gain-reduction bar.
- BASS 1 / 2: piano-roll of the pattern (bar height = pitch, tie bars, slide links, accent lamps, playhead glow) and a live filter
  response: the ladder's transfer function at the set cutoff and resonance (dotted: how far env mod reaches), with the curve following
  an envelope copy that restarts on every note (`EnvSim`, same decay and accent rules as the voice; it is a UI-side copy, not a tap on
  the audio thread).
- DRUMS: 12 identity colours, pads whose brightness is the hit's velocity (accent = full), flam tick, playhead column.
- MIX: channel strips with an identity colour carried through name, fader fill and meter edge; segmented meters (-48..0 dB, green to
  -12, amber to -3, red above) with peak hold (1.2 s, then falling) and a peak readout in dB.
- FX: delay taps on a beat grid (fixed 6 beats across, tap height from feedback, time in ms), drive transfer curve, compressor curve
  with threshold, soft knee and a live input point, gain-reduction bar, limiter output meter with the ceiling marked.
- SONG: arrangement timeline (section width proportional to length, per-lane blocks coloured by pattern bank, repeat ticks, loop range,
  moving playhead); tapping a block selects its section.
- Not heard or measured on hardware; touch targets in a few rows are 32 px high (tools 34) to fit the hero visuals.
