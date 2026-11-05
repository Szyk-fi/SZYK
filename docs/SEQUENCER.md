# Loom: the sequencer

Loom (`src/apps/loom/`, id `loom`, category sequencer, no Home tile) is a
polymetric note sequencer for Rove. It is inspired by hardware sequencers that
give every track its own pattern length and a real-time effect chain, but the
names, layout and look are Rove's own. It plays **instruments over cables on the
patch map** (the note bus), not MIDI ports, and every track is also a set of
modular outputs.

## Concepts

- **16 tracks x 16 patterns.** A pattern is 1 sixteenth to 32 bars (512 sixteenths)
  long, per pattern. Tracks run on their own lengths, so they drift and realign on the
  common multiple (a 16 and a 12 step track meet every 3 and 4 bars).
- **Track types.** POLY, MONO, DRUM (eight drum keys, no transposition), CHORD (one
  chord shape per note), CV (mod lanes only) and TRSP (a transposing leader: tracks that
  FOLLOW it are shifted by its notes).
- **Run modes.** FWD, REV, PING-PONG (the end steps repeat) and RANDOM, plus per-track
  loop points (LOOP IN / LOOP OUT, in steps).
- **Notes (192 ppqn).** Each note has a start tick, length, key, velocity, CHANCE
  (1 to 100 %), a CONDITION (1:2 .. 8:8 loop ratios, FILL, NOT FILL, 1ST, NOT 1ST, PREV,
  NOT PREV), RATCHET (1 to 8 hits, even / crescendo / decrescendo ROLL), MICRO TIME
  (-48..+47 ticks) and a parameter LOCK (sets Mod A or Mod B while the note sounds).
- **Effect chain.** Six slots per track, run top to bottom on the notes just before they
  are sent, never editing the pattern. ARPEG, REPEAT (decaying echoes), GAPS (euclid
  mask), DICE (probability and velocity jitter), STACK (scale-degree layers), SOLO (one
  note of a chord), WOBBLE (random pitch / velocity / timing), SNAP (to the scale), LILT
  (swing on odd steps), SHIFT (semitones and octave) and RAKE (strum).
- **Launching.** Pattern and section launches wait for NOW, BEAT, BAR, 2 BAR, 4 BAR or
  END (each track's own pattern end). A queued launch lights yellow.
- **Sections and the song.** 16 sections (a pattern per track, CAPTURE stores what plays)
  and a song of up to 32 steps of (section, bars).
- **Modulation.** Four tempo-locked LFOs, an 8-row mod matrix (LFO to a track's Mod A, Mod
  B, transpose, velocity ...), two automation lanes per pattern (drag to draw, or AUTO
  REC from the stick and the depth sensors), and Mod A / Mod B bases.
- **Snapshots, undo and files.** 8 snapshots (STORE / RECALL), undo and redo of every
  edit, copy / paste / clear of a pattern, ALGOS (invert, reverse, shuffle, walk, velocity
  up / down, humanise, double, thin, octave, chance, euclid), 8 project slots on the SD
  card (`<saves>/loom/project-N.json`, `PORTAMAX_SAVES_DIR` moves them) and an autosave
  (`autosave.json`, written within about three seconds of a change, read at start).
- **Recording.** 192 ppqn capture of live notes (pads, or notes arriving on Loom's Notes
  input) into the playing pattern of the armed track, with a count-in (beats), metronome
  click (accented on the bar), optional quantise (1/32 .. 1/4) and OVERDUB or REPLACE.

## Controls

Touch / mouse reaches everything; the pads, D-pad and F bar are a second route.

| Control | Does |
|---|---|
| R1 / L1+R1 | next / previous view (TRACKS, ROLL, FX, SONG, MOD) |
| Pad layer (grid-mode toggle) | STEPS, PLAY (isomorphic notes, scale-locked), CHORD (scale triads), TRACKS (select; L1 + pad mutes) |
| STEPS layer, TRACKS view | pad = launch that pattern of the selected track |
| STEPS layer, ROLL view | pad = toggle a step of the current 16-step page (drum tracks: drum rows) |
| STEPS layer, SONG view | pad = launch that section |
| D-pad | move focus; on a value: left / right changes it; in the roll: cursor in time and pitch |
| SELECT (or centre click) | press the focused control; in the roll: select or add a note |
| L1 + SELECT | reset the focused thing: erase the note under the cursor, clear a pattern, unmute, transpose to 0 |
| L1 + left / right | tempo |
| Touch | tap / drag: notes (draw, move, resize), velocity lane, automation, sliders, scroll bars |
| F bar | the shell's own (HOME, transport, MIXER) |

## Ports (declared in `apps/loom/manifest.toml`, kept by `tools/sync_manifests.sh`)

Notes out (patch map, start unrouted): `Loom T1` .. `Loom T16`, polyphonic with velocity.
Mod outputs: per track `V/Oct Out`, `Gate`, `Trig Out`, `Vel`, `Mod A`, `Mod B`;
`Step Clock`, `Bar Clock`, `Section Clock`; `Drum BD/SD/CH/OH/LT/MT/CY/CP Trig`; `LFO 1..4`.
Inputs: per track `V/Oct` (transposes), `Trig` (queue the next pattern), `Pattern` (a CV that
selects the pattern: RANGE spreads 0..1 over patterns 1 to 16, V/OCT makes a semitone a pattern; read
only while a cable is on it; it queues like a launch), `Level` (scales
velocity) and `Mute`; global `Run` (starts / stops the shared clock), `Reset`, `Clock`
(48 ticks per pulse; drives the steps even with the transport stopped), `Fill`, `Next
Section`. Notes in: records, and plays through the selected track. Audio out `Loom`: only
the metronome click.

## Tests

`src/apps/loom/tests.rs` (engine timing and loops, every input and output, the effect
chain, recording, the allocation guard, the cross-app path to Analog Drums, saving, the
touch UI, pads, D-pad and hints), unit tests in `model.rs`, `fx.rs`, `persist.rs`, and
`display_preview::verify_loom` (real pointer sequences through the Slint panel, stills
`loom-*.png`).

## Covered / not covered

Added since: the roll's fourth parameter page, REC, holds REC MODE (OVERDUB, REPLACE, LOOPER), REC QUANT,
PUNCH IN / PUNCH OUT (steps; OFF until you turn one; a recorded note outside the region is dropped), PLAYS INTO
(the instrument the selected track plays: the same route a cable on the patch map sets), PATTERN CV (RANGE or
V/OCT mapping of the track's `Pattern` input) and UNDO LAYER. In LOOPER mode every pass of the loop is a layer of
its own and UNDO LAYER takes the newest pass off (notes it replaced come back). The ALL / ONE button on the roll's
toolbar draws the playing patterns of the other fifteen tracks dimmed behind the selected one (not editable).
The pattern CV mapping is not saved in the project file.

Not done: two projects open at once (the project is one `Ctl` and one set of atomics shared with the audio thread,
and Loom is a single instance because it owns 120+ modulation outputs and the shared clock; a second one would need
a second engine and port set: use the 8 project slots and snapshots instead); the
cross-app test uses Analog Drums, not Spring; scale-aware chord "generator" is the CHORD
pad layer and the STACK effect, not a separate editor.
