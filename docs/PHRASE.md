# Phrase, the pattern generator

Phrase (app id `phrase`, sequencer category) makes note patterns for any instrument, from **one note to sixteen bars**, with real
algorithms, and plays them on its own small voices or on any instrument on the note bus. Everything it makes is deterministic: the
same settings (the seed is one of them) give the same pattern on every machine, so the settings are the pattern's shareable code
(`FAB1-...`, see `Spec::to_code`). Nothing here has been heard by ear and nothing has run on a Rove: it is checked on the simulator.

Until 2026-11-21 the app was called **Fabula** (id `fabula`). Saves written under the old name load: the first start of a build
with the new name moves `saves/fabula*` (the MIDI files it saved, its routes) and `saves/presets/fabula*` to `phrase*` and rewrites
`Fabula`, `Fabula Lead`, `Fabula: Bar Trig`, `Mixer: Fabula Level` and the id in every saved JSON file
(`patch::legacy_names::migrate_root_v6`, the old file kept as `*.pre-rename6`). A pattern's code still begins `FAB1-`, so codes
shared before the rename still load. One of the settings is also called `Phrase` (the phrase form: call and response, build, arch).

Source: `src/apps/phrase/`. `theory.rs` (random source, scales, chords, meters, rhythm makers, Markov chain, drum kits), `model.rs`
(settings table, `Spec`, `Pattern`, `Note`), `gens.rs` (the generators), `ops.rs` (edits, history, statistics, MIDI file),
`engine.rs` (audio thread), `views.rs` and `ui.rs` (the pictures and the touch targets), `mod.rs` (the app). Tests: `gens_tests.rs`,
`tests.rs` and tests inside each file. Presets: `tools/gen_phrase.py` writes `assets/presets/phrase.json` (32 named patterns).

## What a pattern is

A pattern has four lanes: LEAD, BASS, CHORDS, DRUMS, a length and a meter. Time is in ticks (96 to a quarter note), so halves, triplets and
32nds all land on whole ticks. Lengths: 1 NOTE (one step), 1 BEAT, 1/2 BAR, 1 BAR, 2, 3, 4, 6, 8, 12, 16 BARS. Meters: 4/4, 3/4, 2/4, 5/4,
6/4, 7/4, 3/8, 5/8, 6/8, 7/8, 9/8, 12/8, each with its beat groups (5/4 is 3+2, 7/8 is 2+2+3). Resolutions: 1/4, 1/8, 1/16, 1/32 and the
triplets 1/8T, 1/16T, 1/32T. Each note has a start, a length (its gate), a velocity and a chance to play (probability), and the sequencer
adds swing and, in the engine, a hash-seeded chance so a probability plays the same way on every pass of a given loop count.

## The generators

* **Lead engines** (setting `Lead engine`): MOTIF (a short figure and its developments over the bars: transposed, inverted, retrograde, augmented,
  diminished, sequenced, ornamented, with call and response, build, arch or A A B A phrase forms and a fill on the last bar), CONTOUR (an arch,
  wave, ramps, saw or random walk shape, stepped through the scale), MARKOV (a chain of scale degrees trained from a style's built-in phrases, from
  what you taught it with TEACH MARKOV, or from the current pattern), EUCLID (a Euclidean rhythm with a turn, pitches from the chord), AUTOMATON
  (rows of an elementary cellular automaton, rules 30, 90, 110, 45, 73, 54, 150, or Conway's Life, one row per bar), FRACTAL (an L-system whose
  string is read as steps and rests), POLY (several interlocking cycles, 3:4, 3:4:5, 5:7 and so on) and ONE NOTE (the best single-note rhythm:
  scored for syncopation and spacing, with accents, ghost notes and a ratchet).
* **Harmony**: a progression track (16 named progressions or a generated one), chord rate 2 bars, 1 bar or half a bar, sevenths by chance. The lead
  steps toward chord tones on strong beats; the chords lane has eight comping patterns (whole, stabs, offbeat, sync, pad, arpeggio up, up and down);
  the bass lane has seven types (root, octave, fifths, walking, funk, sub, acid) and locks to the kick.
* **Drums**: twelve kits with per-grid-position probabilities and a signature pattern each, with rules for the other meters; ghost notes rise
  with SURPRISE; a fill on the last bar.
* **Controls**: scale and root (or follow the song key), octave and range, density, surprise, repeat versus vary per bar, tension curve (flat, rise,
  fall, arch, wave, late), humanize, swing, gate, dynamics, ratchets, and **INTENT**, one macro that leans density, surprise, repeat and ratchets
  from calm (0) to wild (10).

## What you can do to a pattern

GENERATE (a new seed each press; a locked lane is kept), REROLL this lane (only that lane changes), LOCK a lane, FREEZE a bar (GENERATE keeps it),
MUTATE, ROTATE left or right, REVERSE, DOUBLE or HALVE the length, COPY and PASTE a bar, MORPH from A to B over several repeats, TEACH MARKOV,
CLEAR, UNDO and REDO (32 deep), A/B compare (B starts as a copy of A), tap a step on the terrain to add or remove a note (a long press cycles
its chance to play 100, 75, 50, 25), and SAVE MIDI FILE (standard format 1, one track per lane, drums on channel 10, written to the app's save
folder). A manual edit is part of the pattern on screen but not of a preset or a code; a preset or a code regenerates from its settings.

## Output

Four note outputs (`Phrase Lead`, `Phrase Bass`, `Phrase Chords`, `Phrase Drums`): route each to any instrument on the note bus, to a MIDI out route,
or leave it on `Internal` to hear Phrase's own voices (a saw lead, a sub bass, a soft pad, a small drum kit). The settings sheet's `Plays` row is
first and shows the route of the lane picked in `Lane`; the instrument's own settings come under it. Modulation outputs: `Phrase: Lead V/Oct`,
`Lead Gate`, `Bass V/Oct`, `Bass Gate`, `Chords Gate`, `Drums Trig`, `Bar Trig`. Inputs: `Mixer: Phrase Level`, `Phrase: Thin` (thins the notes out
by their chance to play) and `Phrase: Swing`. The transport is the shared device clock: `Transport` OWN uses Phrase's tempo, FOLLOW takes the device's.
It opens silent: GENERATE or PLAY on an empty pattern makes one and starts the transport.

## The six pictures

The plain look Phrase shares with Encore and Chipset (`src/ui_kit/`): the whole 800 x 432 picture, black, warm ink, flat dark tiles
and hairlines, Barlow and Barlow Condensed at 14, 24 and 46 px. A note has its lane's colour wherever it is drawn (lead amber, bass
blue, chords violet, drums coral); the playhead and the thing in focus are the one accent, a mint green; a sounding note has one flat
translucent disc behind it and nothing else glows. Every position is the audio thread's real loop position.

1. **TERRAIN**: a piano roll under a strip of the whole loop (every note a mark on one rule, the part on screen between two
   brackets), bar and step lines, chord names over the bar numbers, drum rows, velocity as brightness, a line under a note that
   plays only some of the time. Tap a step to edit, drag sideways to scroll, drag up and down to zoom. The row names (the
   octave Cs, and KICK, SNARE, HAT, PERC) have a gutter of 48 px at the right edge to themselves: the roll ends before it, a
   note that would run into it is cut at its edge, and a tap on the names does nothing (the compact picture has no names and
   no gutter).
2. **SPIRAL**: the loop is a spiral, one turn per bar, beads for notes (size is velocity), the playhead a hairline from the middle;
   the polyrhythm layers are polygons in the middle whose corners light as the cycles come round, and with no polyrhythm the
   middle shows the bar the playhead is in.
3. **STARS**: notes as points (height is pitch), the lead's and the bass's paths and each chord joined by hairlines.
4. **LAB**: how the pattern was made, and only what this pattern used: the Euclidean rhythm as a stepped ring (with the playhead),
   the automaton's rows, the Markov table with the walked transitions, over the tension curve per bar and the motifs with their
   developments. An engine the pattern did not use has no panel (there used to be three that said NOT USED).
5. **FALL**: the next bar falling onto a keyboard, lit as the notes sound. The drums fall as small discs down a strip of their
   own at the left edge (46 px, when the pattern has drums); the keyboard starts after it.
6. **HEAT**: where the notes are, by time and pitch, in steps of the accent.

## Touch and hardware

Top bar: the name, what just happened (or the style, the length and the tempo), QUICK / ADVANCED, the transport, MENU. The six
views are plain words on a rail at the left. Bottom bar: GENERATE, UNDO, REDO, A / B, and the four lanes as one segmented control
(touch one to pick it, touch it again to lock it: a ring round its dot). QUICK mode: twelve styles as flat tiles, the length as one
segmented control (1 NOTE, 1 BAR, 2, 4, 8, 16 BARS) and DENSITY and SURPRISE as hairline sliders under the first three pictures.
ADVANCED mode gives the pictures the full height. The settings sheet (MENU or R1) is six pages of 48 px rows: PATTERN, FEEL,
ENGINES, LANES, EDIT, MORE; the EDIT page runs the actions above. Hardware: L1 generates, R1 opens the settings, SELECT or a stick click plays,
left and right change the view, the dials change the density, up and down scroll, and the pads are 1 to 4 lanes (a second press locks), 5 play,
6 generate, 7 undo, 8 redo, 9 A/B, 10 mutate, 11 reroll, 12 freeze, 13 and 14 view, 15 menu, 16 mode.

## SNAP

The SNAP (320 by 240, sixteen pads, no touch) has a compact layout in `src/apps/phrase/snap.rs`, in the same look: one small piano roll of all lanes and the whole loop on a hairline, the lane in hand, the settings row in focus with its hairline, and the soft keys as plain words. Pads 1 to 4 pick a lane (SHIFT locks it), 5 to 8 set the length (1 NOTE, 1 BAR, 4 BARS, 16 BARS; SHIFT: 1 BEAT, 2, 8, 12 BARS), 9 to 12 pick a style (SHIFT: the other four), 13 to 16 mutate, reroll the lane, reverse, rotate. F1 to F4 generate, undo, A/B, next row (SHIFT: redo, freeze, morph, MIDI file). `-` `+` change the row's value, PLAY starts and stops, REC saves the MIDI file. The full key table is at the top of `snap.rs`. It is drawn and tested in the simulator only, the six big pictures stay on the Rove.

## Known limits

* A hand edit is not in a preset or a code. UNDO restores the settings and the pattern together; the LAB's pictures for a pattern restored that way are
  regenerated from the settings, so they show how the generator would have made it.
* Probabilities are decided by a hash of the seed, the loop count and the note, so they repeat with the seed (a feature), not a random draw.
* The built-in voices are small on purpose (a saw pair, a sub, a pad, noise drums). Route a lane to a real instrument for anything better.
