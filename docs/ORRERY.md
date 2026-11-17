# ORRERY

An orrery of rhythm. Up to six rings turn round a middle; each ring has sixteen places on it and turns at a ratio of the main tempo. A hit sounds when a ring's hand passes a planet. Rings at 3:4, 5:4 or 7:4 slide against the beat and fall back in together at exactly the least common multiple of their turns. **EVOLVE** (off unless you turn it on) rewires one ring by one small step on a bar line, with rules that keep the backbeat and the density sane. Every ring can play ORRERY's own twelve sounds, a kit of the **Analog Drums** app, an acid bass, a mallet, a chord or send **MIDI**. Code: `src/apps/orrery/` (`model.rs` the rules, `engine.rs` the sound and clock, `ui.rs` the picture, `mod.rs` the app, `midi.rs` the MIDI sender, `gains.rs` the loudness trims, `snap.rs` the SNAP keys). Nothing here has been heard or run on hardware; see "Measured, and what was not" below.

## Using it

Open it: silent, nothing on the rings. **Press any pad** (the pad you press picks the first kick's groove: sixteen different ones) or press PLAY: ring 1 appears as a kick and the orrery starts. From then on the 16 pads are the 16 steps of the **focused ring** (pad index = step): press one to toggle a hit; **L1 + pad** steps that step round **hit, accent, ghost note, hit**. A pad on an empty focused ring creates that ring from the plan.

On the Rove's screen the left side is the orrery disc (one tap picks the next ring), a legend naming what each ring plays, the **sixteen step cells** of the focused ring (52 x 48 px each), a **bar counter** with four beat pips and a bright first pip for the downbeat "1", and a strip with **HOLD**, **UNDO** and the four **scenes** A to D. The right side is the row list of the current page.

| Gesture | Does |
|---|---|
| pad | toggle a hit on the focused ring (an empty orrery starts a kick instead) |
| L1 + pad | step that step round: hit, accent, ghost note |
| tap a step cell | toggle it; taps in quick succession (under half a second) cycle hit, accent, ghost, off |
| stick left / right | focus the previous / next ring |
| stick up / down | the next / previous instrument of the focused ring |
| L1 + stick left / right | spin the ring (rotate its pattern) |
| stick click | **HOLD**: freeze everything that moves by itself (one press, on and off) |
| L1 + stick click | lock the ring (EVOLVE leaves it alone) / unlock |
| R1 | add the next ring of the plan and focus it |
| L1 + R1 | drop the focused ring |
| L1 + SELECT | keep the music in the scene the SCENE row points at |
| PLAY / STOP | start / stop |
| left depth sensor | adds to EVOLVE while a hand is over it (not while held) |
| touch | tap the disc (next ring), a step cell, HOLD, UNDO or a scene; tap a row to select it, tap its right / left half to change it |

**Rows**, four pages of at most eight (up and down walk all of them, the page follows; the last row of each page, PAGE, turns to the next page). SELECT resets a row, a second SELECT resets the tempo, tone and feel rows, L1 + left / right is the second dial:

| Page | Row | Left / right | L1 + left / right |
|---|---|---|---|
| PLAY | PRESET | EMPTY, the 20 factory rhythms, LAST SESSION; `*` after the name once you change anything | same |
| | TEMPO | 1 BPM (40 to 220) | 10 BPM |
| | EVOLVE | 5 % (off at 0) | DRIFT: fewer or more hits |
| | SCENE | picks scene A to D and, if kept, recalls it on the next bar | same |
| | RING | which ring is focused | same |
| | SOUND | the instrument: ORRERY's own 12, then each kit's 16, bass, mallet, chord, MIDI (132 in all) | jumps a family |
| | HITS | fills the ring with that many hits (Euclidean) | rotates |
| FEEL | SWING | 5 % | 20 % |
| | HUMANIZE | 0 (off) to 100 % | 20 % |
| | MICRO | the ring's timing, -12 to +12 ticks of 1/24 step | 3 ticks |
| | CHANCE | the chance each hit sounds | 20 % |
| | RATIO | the ring's ratio (twelve) | same |
| | MIX | the ring's loudness | 20 % |
| | KEY | SONG, then C maj ... B min | 2 steps |
| EDIT | ROTATE | turn the steps one place | same |
| | CLEAR RING | empty the ring (UNDO brings it back) | same |
| | UNDO | take back the last edit or evolve step | same |
| | LOCK | the ring is left alone by EVOLVE | same |
| | HOLD | freeze everything that moves by itself | same |
| | SEED | the number EVOLVE and HUMANIZE are drawn from | 16 |
| | VOLUME | 5 % | 20 % |
| OUT | MIDI CH | the channel the ring sends its notes on (OFF, 1 to 16) | same |
| | MIDI NOTE | one fixed note, or the instrument's own | octave |
| | NOTE OUT | where the ring's notes go on the note bus (Orrery Ring N) | same |
| | MIDI PORT | the one MIDI port the notes are written to (NONE until chosen) | same |
| | SYNC (Transport) | Own / Follow the device clock | same |

## Control of the beat: what moves and what does not

**EVOLVE is the only thing in ORRERY that adds surprise.** At EVOLVE 0 (the default, and how every preset but the five "Evolving" ones starts) the orrery is fully deterministic and static: the same rings play the same notes at the same samples, every time, bit for bit (tested over 30 s). Nothing drifts: with SWING 0, HUMANIZE 0 and every MICRO at 0, 128 bars of 16 steps land within one sample of their grid positions.

When EVOLVE is on it is gentle: it acts **only on the downbeat of a bar**, at most **one ring and one small change** per event, and the first event comes only after the bar in which it was switched on. How often depends on the amount: every 8 bars up to 25 %, every 4 up to 50 %, every 2 up to 80 %, every bar above. It never changes a ring's ratio, sound or the key; it always keeps the backbeat anchors (kick on 1, snare and clap on 2 and 4); the bigger moves (rotating, nesting, shifting several steps) only happen above 60 %. A locked ring never changes. **UNDO takes the last evolve step back.** The seed makes it repeatable.

**HOLD** freezes everything that moves by itself: no evolve, no chance drops, no humanize, no hand or patched amounts. It is one press (stick click, SNAP F3, the HOLD button or row) and shows as an amber HOLD pill, a lit button and a hint line. Your own edits and scene recalls still work while held.

**Edits** are direct: toggle, accent and ghost notes (a ghost is a quiet hit at 34 % of the level) per step. CLEAR RING, FILL (HITS), ROTATE and any step edit can each be undone (one level). **MICRO** moves a whole ring early or late by ticks (1/24 of a step); **HUMANIZE** (0 by default) adds a seeded, repeatable looseness that only ever delays a hit by up to 15 % of a step and varies the velocity.

**Scenes** A to D keep the whole music (rings, evolve, swing, humanize, key, seed). A recall made while playing waits for the next bar line; stopped, it is immediate. The four slots are the old "moments" and are saved with the app.

## Ratios

A ring turns sixteen steps a revolution. A ratio p:q makes it step 4p/q times a beat.

| Ratio | Steps a beat | A turn takes (beats) |
|---|---|---|
| 1:4 | 1 | 16 |
| 1:2 | 2 | 8 |
| 2:3 | 8/3 | 6 |
| 3:4 | 3 | 16/3 |
| 1:1 | 4 | 4 |
| 5:4 | 5 | 16/5 |
| 4:3 | 16/3 | 3 |
| 3:2 | 6 | 8/3 |
| 7:4 | 7 | 16/7 |
| 2:1 | 8 | 2 |
| 5:2 | 10 | 8/5 |
| 3:1 | 12 | 4/3 |

Rings realign when every ring is at its top together: the least common multiple of the turn lengths (`model::realign_beats`). 1:1 with 3:4 meets every 16 beats; 3:4, 5:4 and 7:4 together every 16 beats too; 1:1 with 5:4 every 16. A test runs two rings for 18 beats and checks they coincide at beat 0 and beat 16 to the sample and nowhere between. Changing a ratio while it plays moves the ring's offset so its position is continuous: no step is skipped or doubled (tested).

## What a ring is

An **instrument**, a ratio, sixteen steps that can be a hit, an accent or a ghost note, a chance, a mix, a scale-degree offset for the tuned ones, a micro-timing, a lock flag, and an optional MIDI channel and note. The instrument is one of:

- **ORRERY**: twelve sounds, all synthesized here (KICK, SNARE, CLAP, HAT, SHAKER, TOM, CLAVE, CONGA, BELL, BASS, MARIMBA, LOG DRUM). KICK, TOM, CONGA, BELL, BASS, MARIMBA and LOG DRUM are tuned: they play notes of the KEY's scale.
- **The six Analog Drums kits** (RHYTHM 78, COMPACT 6, DIGITAL 7, BOOM 8, PUNCH 9, RHYTHM 8K), sixteen voices each, running the Analog Drums app's own voice code and recipes (`analog_drums::dsp::Voice`, `kits::recipe`). A new drum ring starts on the kit the Analog Drums app was left on (kit 1 if it was never opened).
- **BASS** (the Analog Drums acid voice: ACID, DEEP, SQUELCH, SOFT), key-following.
- **MALLET** and **CHORD**: the Mutable Instruments Plaits modal, string and chord engines through the same FFI the rest of the simulator uses (MARIMBA, VIBES, PLUCK, BLOCK; STAB, 7TH, OPEN, PAD). The chord follows the key and the ring's degree.
- **MIDI OUT**: makes no sound of its own; it only sends notes.

Every ring, whatever it plays, also sends each hit to its **note output** on the note bus (`Orrery Ring 1` to `6`, routed to an instrument on the NOTE OUT row, off by default) and, if its MIDI CH is set, as MIDI notes with a note-off after half a step to the one MIDI port chosen on the MIDI PORT row (none by default: ORRERY never writes to a port you did not choose). The gate outputs `Orrery: Ring N Gate` still go high at each hit.

Hits start on the exact sample their step begins; swing delays odd steps by up to a third of a step; chance uses a deterministic roll so a ring plays the same every run, and a sound's anchor steps are never skipped by chance.

## EVOLVE

On a bar downbeat (see above) the engine makes one mutation on one ring that is on and not locked. The mutations are seeded: the same seed, rings and amount write the same music (tested). A mutation is one of: shift a hit one step, add a hit, remove a hit, move an accent, re-spread the ring as a Euclidean rhythm, rotate it, or nest (blend in a thinned echo of another ring). It is thrown away and retried (up to six times) unless it keeps these rules, which a test checks over 4000 runs:

- **Anchors stay.** The kick and bass keep step 0; the snare and clap keep steps 4 and 12, whenever the ring has a hit there.
- **Density stays bounded.** At least one hit; at most 12 (hat, shaker), 8 (kick, snare, clap, bass) or 9 (the rest), unless the ring already had more.
- **No stuck runs.** No run of adjacent hits (round the ring) longer than three, or than the pattern already had.
- **Not on top of each other.** A hit is not added where two other rings at the same speed already hit.
- **Locked rings and sounds never change;** accents only sit on hits; ghost notes only sit on hits that are not accents.

DRIFT leans the choice of moves towards fuller or sparser patterns. The audio thread does the mutating (a few comparisons and bit operations, no allocation); it writes each ring with one compare-and-swap so an edit from the screen and a mutation cannot undo each other (the screen's edit wins), and remembers the ring as it was so UNDO can put it back.

## Scenes

Four slots A to D. L1 + SELECT (or SNAP REC, or a tap on an empty scene button) keeps the whole state in the scene the SCENE row points at; recalling is on the SCENE row, a tap on a kept scene button, and always lands on a bar line while playing. They are saved with the app. The app always opens empty and silent; the music it held when it was last left comes back as the last entry of the PRESET row, LAST SESSION, one step backwards from EMPTY. Saves from before this version (twelve sounds, "moments") still load.

## Presets

Twenty factory rhythms (`assets/presets/orrery.json`, written by `tools/gen_orrery.py`), shown on the PRESET row and in the shell's preset sheet (F2). Loading one puts every ring where the preset says (rings the preset does not use are switched off), keeps your volume and your SYNC choice, and puts every ring back on the beat grid. Every preset starts with EVOLVE off and HUMANIZE 0 except the five in the Evolving category, which evolve gently (20 to 40 %) and show an EVOLVE badge on the screen.

| # | Name | Kind | What it is |
|---|---|---|---|
| 1 | Four On The Floor | Drum machine | PUNCH 9: kick on every beat, open hats between; 126 BPM |
| 2 | Heartbeat | Simple | one slow kick lub-dub, a quiet shaker; 68 BPM |
| 3 | Slow Bossa | Simple | bossa kick, clave, shaker, a little swing; 92 BPM |
| 4 | Backbeat | Drum machine | COMPACT 6: kick, snare on 2 and 4, eighth hats; 100 BPM |
| 5 | Shuffle Walk | Drum machine | RHYTHM 78 swung kit with an acid-voice bass that follows the key |
| 6 | Three Against Four | Poly | a ring of three (3:4 marimba) crossing a four-beat bar |
| 7 | Five Against Seven | Poly | 5:4 conga and 7:4 bell over a kick; line up every 16 beats |
| 8 | Clave Cloud | Drum machine | RHYTHM 78 clave, 3:2 conga, a 3:4 cowbell |
| 9 | Seven Moons | Poly | marimba 5:4, bell 7:4, log drum 3:4, slow kick |
| 10 | Slow Tide | Poly | bass at 1:2, tom 2:3, bell 1:4: a minute to turn |
| 11 | Polymeter Pulse | Poly | kick, hat at 4:3, clap at 3:2 |
| 12 | Tumbling Machine | Evolving | six rings, EVOLVE 30 %, always on the backbeat |
| 13 | Self-Rewiring Break | Evolving | broken beat, EVOLVE 35 %, drift +20 |
| 14 | Drifting Garden | Evolving | marimba, conga, bell, EVOLVE 25 %, drift -20 |
| 15 | Wild Orbit | Evolving | six rings at six ratios, EVOLVE 40 % |
| 16 | Glass Procession | Evolving | bell, marimba, log drum, slow EVOLVE 20 %, minor |
| 17 | House | Drum machine | BOOM 8: four on the floor, clap on 2 and 4, open hats, a chord stab; 124 BPM |
| 18 | Boom Bap | Drum machine | PUNCH 9: lazy kick, snare on 2 and 4, swung hats, deep bass; 88 BPM |
| 19 | Electro | Drum machine | COMPACT 6: syncopated kick, clap, hats, squelching acid line; 128 BPM |
| 20 | Dub | Drum machine | RHYTHM 78: one-drop with a rim, deep bass and a chord skank; 72 BPM |

Each preset's ring mixes were scaled by a measured factor (`tools/orrery_mixscale.json`, from a first pass of the test that checks the result) so the twenty sit at the same loudness (see "Measured").

## Patching

Inputs: `Mixer: Orrery Level`, `Orrery: Evolve` (added to the EVOLVE row, ignored while HOLD is on), `Orrery: Swing` (added to SWING). Outputs: `Orrery: Ring 1 Gate` to `Ring 6 Gate`: a gate that goes high at each hit of that ring for 30 ms (at least one block), at the hit's velocity; and six note outputs `Orrery Ring 1` to `6` for the note bus (choose the instrument on the NOTE OUT row). SYNC = Follow makes the orrery run on the device clock (MIDI clock in, or another app's transport) instead of its own tempo.

## SNAP

Keys only, no stick, no shoulders. Press counts are measured by `snap_tests.rs`.

| Key | Does | Presses |
|---|---|---|
| pad | start a kick (empty orrery) / toggle that step | 1 |
| SHIFT + pad | step that step round: hit, accent, ghost note | 2 |
| F1 RING | next ring | 1 |
| F2 ADD | add a ring | 1 |
| F3 HOLD | freeze everything that moves by itself, on / off | 1 |
| F4 ROW | next row (pages are rows too: PAGE is the last of each) | 1 |
| SHIFT + F1 LOCK / F2 DROP / F3 EVOLVE / F4 UNDO | lock the ring / drop it / evolve on (25 %) or off / undo the last edit | 2 |
| `-` `+` | change the row | 1 |
| SHIFT + `-` `+` | tempo | 2 |
| HOME + `-` `+` | volume | 2 |
| PLAY | start / stop (an empty orrery starts a kick) | 1 |
| REC | keep the music in the scene the SCENE row points at | 1 |
| SHIFT + REC | new seed | 2 |
| SHIFT + PLAY | silence everything | 2 |

Start a pattern: 1 press. Add a ring: 1. Hold: 1. Evolve on: 2. Keep a scene: 1. A three-ring evolving orrery from nothing: pad, ADD, ADD, SHIFT + EVOLVE = 5 presses. It was drawn and driven in the simulator only; nothing ran on a SNAP.

## Measured, and what was not

Measured on the Mac that built it (release build, simulator, no audio device):

- **Timing.** Hits land within one sample of their step's start at 120 BPM; a swung odd step lands 0.33 of a step late to within two samples; two rings realign at beat 16 to within two samples; micro-timing ticks move a ring by exactly its ticks (1/24 step each) and nothing else; with HUMANIZE at 0 two runs are bit-identical, and a long run does not drift off the grid.
- **Instruments.** The loudest 50 ms of every instrument of every family at full accent (the twelve own sounds, 6 drum kits of 16 voices, bass, mallet, chord), after a per-voice trim table (`gains.rs`, made by the `mix_scale_tool` test): median -3.8 dB, from -5.7 to -2.4 dB. Everything is within 1.6 dB of the middle except the own CLAP, which is 1.9 dB low because its voice runs out of headroom before it gets there; the test allows at most four such voices and none beyond 2.5 dB.
- **Presets.** The 20 factory rhythms (sixteen of them with their mix scaled by `tools/orrery_mixscale.json`), rendered 14 s each after 2 s of warm-up at volume 80, are within 0.6 dB of each other (about -14 dB RMS). A hand-built set (a pad press and two ADDs) is 0.9 dB above the preset median. Switching preset while playing makes no sample step larger than 1.5 times what the two rhythms do on their own.
- **Cost.** One 128-sample block with six rings and EVOLVE at 100 % on the own sounds: median 28.1 us, p99 33.5 us, max 47 us. With Analog Drums rings and a chord ring: median 50.2 us, p99 56.8 us, max 99 us. Both against 2667 us available (about 2 %). That is a Mac under load from other builds. The CPU cost on the Rove or SNAP has not been measured.
- **Real time.** The render path made zero allocator calls over 20 s with edits, resyncs, scene recalls and auditions mid-stream. MIDI leaves the audio thread through a lock-free ring; the port is opened and written on its own thread. A NaN planted in a voice is caught and the output stays finite and bounded.
- **Tests.** 81 tests in `src/apps/orrery/` (rules, engine, beat control, app, presets, SNAP, MIDI queue).

**Not done or not known:** nobody has listened to it; the loudness and the balance between rings and families were set by measurement, not by ear. It has not run on a Rove, SNAP or any hardware, and the MIDI path has only been run against the queue, not against a real port or synth. A step has no free probability: it is on, an accent or a ghost (the ghost is a quiet hit); the ring's CHANCE row is the only dice. The pointer has no press length, so there is no long-press: tapping a step cycles it (quick taps: off, hit, accent, ghost) and SHIFT or L1 plus a pad does the same on the pads. The disc is one large tap that moves to the next ring; there is no tap per ring band, so the pads and the stick are the primary way to pick a ring. The own CLAP sits 1.9 dB low (see above).
