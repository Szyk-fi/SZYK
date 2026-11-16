# Weave

One grid, four depths. Easy to start, deep when you want it, and the whole pattern is a short text code you can share.

Weave is an instrument (pro-tool family, scene order after Cairn and Runnel). It opens with a small groove already in the
grid, stopped: nothing plays by itself. One press on PLAY is music. Nothing in it can be a wrong note: every pitch is a
degree of the key and scale you picked.

The idea is that the same grid is the pattern at every depth. There is no mode switch to a different editor: four
layers look at the same sixteen squares and the same six tracks, and each layer adds a little more you can do.

| Layer | What it is for | What you do |
|---|---|---|
| TAP | Make a pattern | Tap a square: a step switches on or off and is heard at once. |
| SHAPE | Give one step character | Pick a step, then set its note, ratchet, chance, condition and nudge. |
| RULES | Bend a whole track without losing it | Stack up to four rules on a track. Each has an amount and can be bypassed. |
| WIRE | Let something else move a value | Wire the depth sensors, the wheel, two jacks, an LFO or a track's own loudness to a value. |

On a touch screen a **hold** on a square (about half a second) is the way into SHAPE for that step: no menu, just rest
a finger on it. A **slide** across squares paints them.

## The tracks

Six tracks, each with its own voice, level, pan, mute and solo, and its own **length** from 1 to 32 steps.

| Track | Plays | Sounds (SOUND row) |
|---|---|---|
| KICK | Analog Drums voice | KICK, LOW TOM, TOM, CONGA |
| SNARE | Analog Drums voice | SNARE, CLAP, RIM, CLAVE |
| HAT | Analog Drums voice | HAT, OPEN HAT, SHAKER, TAMBO |
| BASS | the Acid Lab bass | three bass patches |
| CHORD | a triad of the scale on each step (the step's note, a third and a fifth above it) | three poly patches |
| LEAD | one note a step | three poly patches |

The sound is reused from Analog Drums, Acid Lab and Cairn; Weave adds the sequencing, not new synthesis.

Because every track has its own length, tracks whose lengths do not divide each other drift against each other and come
back together: a track of 3 steps and a track of 5 realign after exactly 15 steps (the test checks it). `cycle_steps` is
the least common multiple of the lengths, capped at 512; an export of N loops is N of those.

## TAP

Sixteen squares are the first sixteen steps of the selected track (a longer track has a second page, the `17+` button).
Step 1 is top left, then left to right, top to bottom, like every step sequencer here. A pad does what a tap does.

Tapping the selected track again mutes it. The rows under the grid are TEMPO, SWING, KEY, SCALE, LENGTH, LEVEL, PAN,
SOUND, MUTE and SOLO. Swing delays every odd sixteenth by 0, 10, 20, 30 or 40 percent of a step.

## SHAPE

A step carries, besides on/off:

* **NOTE**: scale degrees above or below the track's own root note, -8 to 8. Drums ignore it.
* **RATCHET**: 1 to 4 hits in the step. The hits are rolled evenly through the step.
* **CHANCE**: 0 to 100 percent. Decided by a seeded generator, so the same bar plays the same way every time it is
  rendered or exported. 0 never sounds, 100 always does (the tests check both exactly).
* **WHEN**: a condition on the loop count: always, every 2nd to 8th loop, only the first loop, every loop but the first.
  (The loop is one trip round that track's own length.)
* **NUDGE**: micro-timing, -50 to +50 percent of a step (early to late).

A step with anything set shows a `*` in its square. The SHAPE layer picks a step by pad or touch; a step that is off is
switched on when picked, so it can be shaped at once.

## RULES

Up to four rules a track, applied in order to a copy of the track's steps. **The stored steps are never changed**: remove
a rule or bypass it (ACTIVE off) and the track is exactly what you tapped. The grid shows what a rule makes: a hollow
square is a hit the rules added, an outlined one is a stored step the rules silence.

| Rule | AMOUNT | EXTRA | Does |
|---|---|---|---|
| EUCLID | hits | rotate | spreads that many hits as evenly as it can over the length (4 in 16 is steps 1, 5, 9, 13), rotated |
| REVERSE | | | plays the track backwards |
| MIRROR | | | the second half is a mirror of the first |
| SHIFT | steps | | rotates the track (negative: left) |
| SKIP | N | | every Nth step is silenced |
| MUTATE | how much | seed | a seeded, repeatable handful of changes: the same seed always makes the same change |
| DENSITY | -8 to 8 | | thins (negative) or fattens (positive) the pattern, always in the same order |

A step keeps its character (ratchet, chance, note) when a rule moves it. Euclid keeps the character of the steps it
lands on.

## WIRE

Up to four wires. A wire is `FROM -> TO` and an amount from -100 to +100 percent:

* FROM: HAND L, HAND R (the depth sensors), WHEEL (the MIDI mod wheel, CC 1), LFO (one LFO whose rate is the LFO RATE row:
  4 bars to half a beat), JACK A and JACK B (the modulation inputs `Weave: Mod A` and `Weave: Mod B`, which anything in
  the patch can drive), FOLLOW and a track name (how loud that track has just been).
* TO: SWING, and for each track its LEVEL, the AMOUNT of its first active rule that has one, the CHANCE of every step, or
  the NOTES (a shift in scale degrees, so the line still stays in key).

Wires are worked out once per block of audio, on the audio thread, with no allocation. The hands are ignored when the
performance is not armed, exactly like the other instruments that read them.

## SHARE: seeds

The SHARE view shows the **code** of the pattern as it is now, loads a code typed in, keeps eight slots, exports a WAV and
makes new patterns.

* **SURPRISE ME** makes a whole new pattern from a number. The same number always makes the same music. While the pattern
  is exactly what that number makes, its code is short (13 characters). Change a step and it becomes your own, and the
  code is the long one.
* **MUTATE** nudges the pattern you have (a few steps and values), repeatably. UNDO takes it back.
* **LOAD CODE** reads what was typed. A wrong checksum, a wrong version or a character that is not in the alphabet is
  refused, says why, and changes nothing. Case does not matter; `O` reads as 0, `I` and `L` as 1; dashes and spaces are
  ignored.
* **Slots**: eight per copy of the app, in `saves/weave` (the second copy `saves/weave-2`, and so on, like Cairn), as JSON.
  The last state is also kept as AUTO a few seconds after a change.
* **EXPORT WAV** renders two loops (plus a tail) offline, on a worker thread, as a 48 kHz stereo 24-bit WAV in the SD
  card's `exports` folder. It uses the same engine as the live sound; the audio thread is never involved.

### The code format (version 1)

Crockford base32 (`0123456789ABCDEFGHJKMNPQRSTVWXYZ`, no I, L, O or U) of these bytes:

```
[ version = 1 ][ bits, packed from the high bit down ][ CRC-16/CCITT, high byte, low byte ]
```

The CRC (polynomial 0x1021, start 0xFFFF) covers every byte before it. The bits start with a 2-bit kind.

* kind 1, GENERATED: a 32-bit number; the pattern is `generate(number)`.
* kind 0, FULL: key (4), scale (3), tempo - 40 (8), swing (6), kit (3), LFO rate (3); then for each of the six tracks its
  length - 1 (5), sound (2), level (7), pan + 8 (5), mute (1), solo (1); then for each step up to the length: on (1),
  has-character (1), and if so note + 8 (5), ratchet - 1 (2), chance (7), condition (4), nudge + 50 (7); then the rule
  count (3) and each rule's kind (3), A + 16 (6), B (8), active (1); at the end the wire count (3) and each wire's source
  (4), destination (5), amount + 100 (8).

Steps past a track's length are not in the code (a pattern that has been shortened and lengthened again does not keep
them when it is shared). Leftover bits must be zero. A decoder never panics on any text. The tests round-trip 500
generated patterns, flip every character of a code, and reject a bad checksum and an unknown version.

## Rove controls

No knobs. The D-pad up and down pick a row, left and right change it, **SELECT** puts the row back to its default (and a
double tap on a row does the same), L1 + left or right is the bigger step. R1 steps to the next layer (L1 + R1 the
previous). The pads are the sixteen squares. The first control's press is PLAY, the second's picks the next track.
Touch: every target is at least 46 units, text at least 14.

## SNAP: keys only (320 x 240)

The SNAP has sixteen pads, `-` and `+`, F1 to F4 (named along the bottom, and again with SHIFT), SHIFT, HOME, PLAY and
REC, and no touch. Everything Weave does is possible with them. The picture is drawn by the same code as the Rove's screen
at its own size; the soft keys are labelled on screen. **This layout has only run in the simulator**: the tests drive the
same `Keys` a driver would, and the pictures are labelled "SIMULATOR PICTURE, NOT THE DEVICE".

| Key | GRID | SHARE |
|---|---|---|
| pad | TAP: switch the step. SHAPE: pick the step (switched on). RULES, WIRE: switch the step | type 0 to F |
| SHIFT + pad | TAP: the track is that many steps long (1 to 16). SHAPE: switch the step. RULES, WIRE: pick the step | type G to Z |
| F1 / SHIFT + F1 | next layer / undo | save the slot / delete a character |
| F2 / SHIFT + F2 | next track / redo | load the slot / clear what was typed |
| F3 / SHIFT + F3 | next row / previous row | export a WAV / surprise me |
| F4 / SHIFT + F4 | SHARE / mutate | back to the grid / mutate |
| `-` `+` | change the row that has the focus | pick the slot |
| SHIFT + `-` `+` | tempo | tempo |
| PLAY / SHIFT + PLAY | play and stop / mute the track | the same |
| REC / SHIFT + REC | add a rule or a wire (RULES, WIRE) / surprise me | load the typed code / surprise me |
| HOME tap / SHIFT + HOME | next layer / previous layer | back to the grid |

Key presses, counted by the tests (`snap_tests.rs`; a SHIFT chord with one key is two presses):

| Job | Presses |
|---|---|
| hear the loop | 1 |
| four on the floor on the kick (from the starting groove) | 4 |
| add a ratchet to a step | 4 (F1, pad, F3, +) |
| add a Euclidean rule | 3 (F1, F1, REC) |
| ... and make it four hits | 3 more |
| change a track's length | 2 |
| turn a track's mute on | 2 |
| a wire (a hand moving a level) | 4 |
| a surprise pattern | 2 |
| load a surprise code someone gave you | 1 (open SHARE) + the 13 characters (a character from G on is a chord, 2 presses) + 1 (REC) |
| share the code you have | 1 (open SHARE; read it off the screen) |

On the SNAP the pads reach steps 1 to 16 of a track only: there is no key for the second page of a track longer than
16 steps (the Rove has the `17+` button). MIDI keyboard notes do not play Weave; the mod wheel reaches the wires.

A pattern with a lot of character makes a code longer than the SNAP's screen shows (five lines of 36). The Rove shows more;
a very long code is better exchanged as a slot file or a WAV.

## What is tested, and what is not

Tested in the simulator: the key lock (every note in every scale and offset), each rule (deterministic, non-destructive,
bypass restores exactly, does what it says), polymeter realigning after 15 steps, chance (exact at 0 and 100, statistical
with a fixed seed between), conditions, ratchet counts, nudge timing, the seed round trip and its refusals, the touch and
key walks, undo depth 32, the slots, the WAV export, a 10 second render that is finite and bounded, no allocation on the
audio path, no sound at open, and the registry, manifest, port, row, pad-order and glass-control audits.

**Not done:** nobody has listened to it, so how it *sounds* and how the patterns *feel* are unjudged. Nothing has run on
the Rove or SNAP hardware. The cost of one audio block was measured only on a development Mac (worst block well under a
tenth of its own duration at 48 kHz); it was not measured on the Cortex-M7 target.

## Files

`src/apps/weave/`: `model.rs` (the project, tracks, steps, rules, wires), `rules.rs` (the rule stack), `seed.rs` (codes,
SURPRISE ME, MUTATE), `engine.rs` (the audio: a lock-free store the audio thread reads, the sequencer, the voices),
`files.rs` (slots, WAV), `ui.rs`, `views.rs` (the Rove screen), `snap.rs`, `snap_views.rs` (the SNAP), `mod.rs` (the app),
and the tests. Manifest: `apps/weave/manifest.toml`.
