# Tidepool

A game that is really music-making. You look down on a pool. Press a pad and a little creature wakes where that pad
sits; it plays a short pattern of notes, all of them in the key and scale you chose, so nothing is ever a wrong note.
Push them about with the stick. When two creatures touch they sync, when they stay together for a bar they merge into
one bigger, richer creature, and as you make music the levels open: more kinds of creature, a tide, predators that bend
the rules, a bass line that answers you, a conductor, and a pool that remembers.

It is simple to start (press a pad) and gets deeper only as you do. There is no score, no timer, no failing and no
game over. Free play opens everything at once.

Nothing here has been heard by ear and nothing has run on a Rove or a SNAP: it is built and tested in the simulator.

## What is on the screen

| Where | What |
|---|---|
| Left, the pool (380 x 380) | Water with a slow web of light, the current as drifting arrows, your creatures as soft glows that pulse with their own rhythm, faint lines between synced creatures, a ring that spreads from a creature every time it plays a note. Nothing has a hard edge. |
| Right, eight rows | KEY, SCALE, TEMPO, MOOD, LEVEL, MODE, SPECIES, VOLUME. Each is a 48 pixel touch row. |
| Under the pool, the tide chart | Six lights on a slow wave, one for each level: lit when open, a ring when not, a halo on the one in force. Under it, in words, what to try next (for example `NEXT, UNDERTOW: 8 BARS OF POLYMETER 3/8  +  RIDE 2 TIDES 1/2`). It is a map, not a score. |
| The last line | A hint that says what to do next: `PRESS A PAD TO WAKE A CREATURE`, then `PRESS ANOTHER PAD, THEN PUSH THEM TOGETHER`, then `KEEP THEM TOGETHER FOR A BAR TO MERGE`, and so on. |

## Creatures

Sixteen pads, sixteen places in the pool (the pad grid maps straight onto it: top-left pad, top-left of the water). A
pad press wakes the creature at that place; pressing an awake creature's pad again makes it answer with a note.
L1 + pad sends it back to sleep. Touching the pool on the screen does the same as the pad under that spot.

Each creature has a **species** (its voice and register), a **pulse** (its own clock, a little faster or slower than
the others, so unsynced creatures drift against each other), and a short **pattern** of steps. Every step is a scale
degree, never a pitch, so the note is always in the key.

| Species | Voice | Opens at | Pulses per beat | Notes |
|---|---|---|---|---|
| PLUCK | Karplus-Strong string | 1 SHALLOWS | 2 | the first sound |
| BELL | two-operator FM bell | 1 SHALLOWS | 1 | |
| PAD | soft pad (Cairn's poly voice) | 2 REEF | a quarter | plays three-note chords, one a bar |
| KICK | pitch-dropping sine and a click | 2 REEF | 1 | heavy: the current moves it little |
| HAT | high-passed noise | 2 REEF | 4 | |
| GLASS | four sine partials | 3 TIDE | 2 | |
| CHIRP | filtered noise and a gliding sine | 3 TIDE | 3 | |
| BASS | saw and sub through a low-pass | 4 UNDERTOW | 1 | the undertow's own voice |

The SPECIES row can force every new creature to one species; MIXED lets each pad bring its own.

Polyphony is capped (6 plucks, 6 bells, 4 glass, 4 chirps, 3 kicks, 4 hats, 2 basses, and the two six-voice polys for
pads and merged creatures); a new note steals the oldest voice. The master gain shares the headroom between the awake
creatures and a soft limiter sits last, so sixteen creatures are not louder than a few.

## The current

The stick is the current. It pushes every creature (and every predator) across the pool: half the stick moves a
creature half as far, and a heavier species (bass, kick) moves less than a light one (chirp, hat). Up is up on the
screen. The tide (level 3 and up) adds its own push. On the SNAP there is no stick, so the current is **gusts** (see the
SNAP table). Two modulation inputs, `Tidepool: Current X` and `Tidepool: Current Y`, add to the stick, so a CV can blow
the pool too.

## Sync and merge

* **Touch.** Two creatures closer than their two radii (0.12 of the pool) are bonded. A bond is kept until they are
  1.3 times that far apart, so a little drift does not break it.
* **Sync.** A bonded pair pulls its two clocks together. Within about three beats they are phase-locked (the test
  measures the gap closing from 0.37 of a beat to under 0.03). Their drift also fades, so they stay together.
* **Consonant and loud.** A synced creature plays only chord tones and plays louder; a loose one keeps some colour notes
  (in a lively MOOD) and is a little quieter. That is the whole reward: synced music sounds better.
* **Merge.** A pair that has been bonded and phase-locked for a whole bar (four beats) merges into one creature on the
  lower pad. Its pattern is the two parents' patterns end to end, every step is a chord and the **rich voice** plays it
  (a bigger, slower-attack version of Cairn's poly). It can merge again: size 1 plays two notes, size 2 a triad, size 3
  a seventh chord. A merged creature is drawn with a ring for each merge.

## Predators (level 3 and up)

R1 (or F2 on the SNAP) calls the next predator: a dark eye ringed in a colour, drawn with its name. The current can steer
it, and it acts on every creature it is on top of. It is a visible rule layer, not an enemy: nothing is ever lost.

| Predator | Colour | What it does to what it touches |
|---|---|---|
| HUSH | grey | mutes it |
| LIFT | amber | raises it two steps of the scale (still in key) |
| RUSH | rose | doubles its speed |
| ECHO | green | repeats each note three quarters of a beat later, quieter |

Calling a predator for the first time of each kind counts for the level (see the table). A stick click, PLAY on the SNAP
or F4 calms the pool: every creature sleeps, every predator goes.

## The levels

Each level opens when you have made the music in its right-hand column. The counts are kept (and saved) per copy of
the app. They are real events in the pool, read from the simulation, not points.

| Level | Name | What it adds | Opens next level when |
|---|---|---|---|
| 1 | SHALLOWS | Pluck and bell. Pads wake creatures, the stick pushes. | 1 merge |
| 2 | REEF | Pad, kick and hat. The pulses steady (their drift is cut to a third). | 2 merges in all and 8 synced bars |
| 3 | TIDE | A tide every eight bars (a strong push that turns a little each time). Glass and chirp. The four predators. | a chord of size 2 (a triad) and 2 different kinds of predator tried |
| 4 | UNDERTOW | Bass: after the melody a bass line answers it, in key. Polymeter: new creatures get pattern lengths that do not divide each other. | 8 bars of polymeter and 2 tides ridden |
| 5 | OPEN SEA | The tide carries the key (home, a fourth up, a fifth up, home). A conductor creature circles the pool and the quarter it is in sets the chord (I, vi, IV, V) for everyone; the current can push it into another quarter. | a seventh (size 3) and 16 bars played under the conductor |
| 6 | DEEP SONG | The pool records what it plays for sixteen bars and plays it back, in key, a little fainter each lap, under the new notes. | (the top) |

A synced bar is a bar played start to end with a bonded pair or a merged creature. A bar of polymeter is a bar with
two awake creatures whose pattern lengths differ. Counting only happens in LEVELS mode.

**LEVEL row.** AUTO follows the highest open level; you can also pick any open level to play at (never above what is
open). **MODE.** LEVELS counts and unlocks; FREE PLAY has every level on and counts nothing, so it can neither open a
level nor take one away. The saved level lives in `saves/tidepool` (`tidepool-2` for a second copy), written when a
level opens, every ten seconds while a count changes, and when the app is left. A damaged file is a new game.

## Rows and controls (Rove)

No knobs anywhere: the D-pad picks a row (up and down) and changes it (left and right); SELECT puts the row back to its
default and a second SELECT soon after puts every row back; L1 + D-pad left and right is the coarse second dial.

| Row | Range | Default |
|---|---|---|
| KEY | C to B | C |
| SCALE | MAJOR, MINOR, DORIAN, MIXOLYDIAN, MAJOR PENT, MINOR PENT, LYDIAN, PHRYGIAN | MAJOR |
| TEMPO | 40 to 220 BPM | 100 |
| MOOD | 0 to 100%: one macro for brightness, density and how many colour notes a loose creature keeps | 50% |
| LEVEL | AUTO or 1 to the highest open | AUTO |
| MODE | LEVELS or FREE PLAY | LEVELS |
| SPECIES | MIXED or one of the eight | MIXED |
| VOLUME | 0 to 100% | 80% |

| Control | Does |
|---|---|
| pad | wake a creature there (an awake one answers) |
| L1 + pad | send it to sleep |
| stick | the current |
| stick click | calm the pool |
| R1 | call a predator (level 3 and up) |
| touch the pool | the same as the pad under that spot |
| touch a row | pick it; a touch on the right half of the picked row steps up, the left half down |

Leaving the app does not stop the pool: like the other generative apps, creatures that are awake keep playing in the
background (the pads' lights show them), and `silence` (the shell's all-quiet) puts them to sleep.

## SNAP (keys only)

The SNAP has sixteen pads, `-` and `+`, F1 to F4, SHIFT, HOME, PLAY and REC, and no stick. The pool is drawn at
320 x 240 with the same soft light; the picture is simulator only.

| Key | Does |
|---|---|
| pad | wake a creature there |
| SHIFT + pad | send it to sleep |
| F1 | next row |
| F2 | call a predator |
| F3 | the tide chart, on and off |
| F4 or PLAY | calm the pool |
| SHIFT + F1 / F2 / F3 / F4 | a gust left / up / down / right (fades over a second or two; gusts add up) |
| `-` `+` | change the row |
| SHIFT + `-` `+` | tempo |
| HOME + `-` `+` | volume |
| REC | call a predator |
| SHIFT + PLAY | LEVELS or FREE PLAY |
| HOME tap | the tide chart, on and off |

Presses, counted by the keys-only test (`snap_tests.rs`, a pad is one press, SHIFT held across a key is two):

| To | Presses | Then |
|---|---|---|
| wake a creature | 1 (one pad) | it plays at once |
| make a first sync | 2 (two neighbouring pads, tested with the pads 5 and 6) | about seven seconds of waiting: neighbours drift together on their own pull, no gust is needed |
| make a first merge | 2 (the same two pads) | about two and a half seconds more, one bar at 100 BPM |
| a gust | 2 (SHIFT, then F1 to F4) | it fades over a second or two |
| send a creature to sleep | 2 (SHIFT, then the pad) | |
| call a predator (level 3 and up) | 1 (F2 or REC) | |

## Sound, and what is not measured

Everything is synthesised in `engine.rs` with fixed arrays (no allocation, locks or panics on the audio thread),
a soft limiter, a guard that silences a sample that is not finite and resets the voices, and flush-to-zero in every
feedback path. The simulation itself runs inside the audio block (32-sample steps); the screen reads a published copy
through atomics, so the audio never waits for the screen.

Measured on the Mac only: the cost of a 480-frame block with sixteen creatures and four predators, in the engine test
(`TIDEPOOL block cost`): median 0.18 ms and 99th percentile about 1 ms against a 10 ms budget. The worst single block
varies with what else the machine is doing. **Not measured:** CPU or memory on the Cortex-M7, and nothing has been
listened to.

## Tests

`model_tests.rs` (the rules: key lock over every scale, key and mood; sync; merge; the four predators; the current;
determinism; the levels played with a script; persistence), `engine_tests.rs` (silence at open, every species sounds,
tonal ones on pitch, loudness at sixteen creatures, a minute of play finite and bounded, voice cap and stealing, the NaN
guard, no denormals, no allocation on the audio path, the lock-free link), `tests.rs` (the app: rows, defaults, saved
progress, banner, touch, picture, keeps playing when left), `snap_tests.rs` (keys only). The picture check is
`PORTAMAX_VERIFY=tidepool` (`examples/slint_common/display_preview.rs`), which writes `progress-shots/tidepool1-*.png`.
