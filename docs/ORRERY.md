# ORRERY

An orrery of rhythm. Up to six rings turn round a middle; each ring has sixteen places on it and turns at a ratio of the main tempo. A hit sounds when a ring's hand passes a planet. Rings at 3:4, 5:4 or 7:4 slide against the beat and fall back in together at exactly the least common multiple of their turns. **EVOLVE** slowly rewires the rings, with rules that keep the backbeat and the density sane. Code: `src/apps/orrery/` (`model.rs` the rules, `engine.rs` the sound and clock, `ui.rs` the picture, `mod.rs` the app, `snap.rs` the SNAP keys). Nothing here has been heard or run on hardware; see "Measured, and what was not" below.

## Using it

Open it: silent, nothing on the rings. **Press any pad** (the pad you press picks the first kick's groove: sixteen different ones) or press PLAY: ring 1 appears as a kick and the orrery starts. From then on the 16 pads are the 16 steps of the **focused ring** (pad index = step, the same order as the step sequencers): press one to toggle a hit, **L1 + pad** toggles that step's accent. A pad on an empty focused ring creates that ring from the plan.

| Gesture | Does |
|---|---|
| pad | toggle a hit on the focused ring (an empty orrery starts a kick instead) |
| L1 + pad | toggle that step's accent |
| stick left / right | focus the previous / next ring |
| stick up / down | change the focused ring's sound |
| L1 + stick left / right | spin the ring (rotate its pattern) |
| stick click | lock the ring (EVOLVE leaves it alone) / unlock |
| L1 + stick click | new seed for EVOLVE |
| R1 | add the next ring of the plan and focus it |
| L1 + R1 | drop the focused ring |
| L1 + SELECT | keep this moment (four slots, then the oldest is reused) |
| PLAY / STOP | start / stop |
| left depth sensor | adds to EVOLVE while a hand is over it |
| touch | tap a ring on the disc to focus it; tap a row to select it, tap its right / left half to change it |

**Rows** (up and down pick, left and right change, SELECT resets, a second SELECT resets every row but PRESET and RING, L1 + left / right is the second dial):

| Row | Left / right | L1 + left / right |
|---|---|---|
| PRESET | steps round a ring of entries: EMPTY, the 16 factory rhythms, the kept moments (empty slots skipped), LAST SESSION; `*` after the name once you change anything. SELECT goes back to EMPTY | same |
| TEMPO | 1 BPM (40 to 220) | 10 BPM |
| EVOLVE | 5 % | DRIFT: fewer or more hits (-100 to +100) |
| SWING | 5 % | 20 % |
| RING | which ring is focused | same |
| SOUND | the focused ring's sound (twelve) | same |
| RATIO | the focused ring's ratio (twelve) | same |
| HITS | the number of hits as a Euclidean rhythm | spin the pattern |
| CHANCE | the chance each hit sounds (5 to 100 %) | 20 % |
| KEY | SONG (follows the song key), then C maj, C min ... B min | 2 steps |
| VOLUME | 5 % | 20 % |
| SYNC (Transport) | Own / Follow the device clock | same |

Twelve rows, eight shown at once (the list scrolls to keep the focused row visible).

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

Sound (twelve, all synthesized here, nothing sampled): KICK, SNARE, CLAP, HAT, SHAKER, TOM, CLAVE, CONGA, BELL, BASS, MARIMBA, LOG DRUM. KICK, TOM, CONGA, BELL, BASS, MARIMBA and LOG DRUM are **tuned**: they play notes of the KEY's scale (the kick plays the tonic), a different contour for each. Ratio, sixteen hits, sixteen accents, chance, mix, a scale-degree offset for the tuned ones, and a lock flag. Hits start on the exact sample their step begins; swing delays odd steps by up to a third of a step; chance uses a deterministic roll so a ring plays the same every run, and a sound's anchor steps (kick downbeat, snare 2 and 4) are never skipped by chance.

## EVOLVE

Every `32 / (1 + 15a)` beats (a = the amount: 8 bars at the bottom, 2 beats at the top) the engine makes one to three mutations (more at higher amounts) on rings that are on and not locked. The mutations are seeded: the same seed, rings and amount write the same music (tested). A mutation is one of: shift a hit one step, add a hit, remove a hit, move an accent, re-spread the ring as a Euclidean rhythm, rotate it, nest (blend in a thinned echo of another ring: every second hit of it, turned by some steps), or change the ratio (the ratio takes effect the next time the ring passes its top). A mutation is thrown away and retried (up to six times) unless it keeps these rules, which a test checks over 4000 runs:

- **Anchors stay.** The kick and bass keep step 0; the snare and clap keep steps 4 and 12, whenever the ring has a hit there.
- **Density stays bounded.** At least one hit; at most 12 (hat, shaker), 8 (kick, snare, clap, bass) or 9 (the rest), unless the ring already had more.
- **No stuck runs.** No run of adjacent hits (round the ring) longer than three, or than the pattern already had.
- **Not on top of each other.** A hit is not added where two other rings at the same speed already hit.
- **Locked rings and sounds never change;** the first ring that is on never changes ratio; accents only sit on hits.

DRIFT (the second dial of EVOLVE) leans the choice of moves towards fuller or sparser patterns. The measured direction: with drift +1 patterns end fuller than with -1, and the distance from the starting music grows with the number of events (tested on means over 30 seeds). The audio thread does the mutating (a few comparisons and bit operations, no allocation); it writes each ring with one compare-and-swap so an edit from the screen and a mutation cannot undo each other (the screen's edit wins).

## Moments

L1 + SELECT keeps the whole state (rings, tempo, evolve, swing, key, seed) in one of four slots. They appear after the 16 factory rhythms on the PRESET row (as MOMENT 1 to 4) and are saved with the app. The app always opens empty and silent; the music it held when it was last left is saved too and comes back as the last entry of the PRESET row, LAST SESSION, one step backwards from EMPTY.

## Presets

Sixteen factory rhythms (`assets/presets/orrery.json`, written by `tools/gen_orrery.py`), shown on the PRESET row and in the shell's preset sheet (F2). Loading one puts every ring where the preset says (rings the preset does not use are switched off), keeps your volume and your SYNC choice, and puts every ring back on the beat grid.

| # | Name | Kind | What it is |
|---|---|---|---|
| 1 | Four On The Floor | Simple | kick on every beat, hat between; 124 BPM |
| 2 | Heartbeat | Simple | one slow kick lub-dub, a quiet shaker; 68 BPM |
| 3 | Slow Bossa | Simple | bossa kick, clave, shaker, a little swing; 92 BPM |
| 4 | Backbeat | Simple | kick, snare on 2 and 4, eighth hats; 104 BPM |
| 5 | Shuffle Walk | Groove | swung kit with a key-following bass; 96 BPM |
| 6 | Three Against Four | Poly | a ring of three (3:4 marimba) crossing a four-beat bar |
| 7 | Five Against Seven | Poly | 5:4 conga and 7:4 bell over a kick; line up every 16 beats |
| 8 | Clave Cloud | Poly | son clave, 3:2 conga, a 3:4 bell |
| 9 | Seven Moons | Poly | marimba 5:4, bell 7:4, log drum 3:4, slow kick |
| 10 | Slow Tide | Poly | bass at 1:2, tom 2:3, bell 1:4: a minute to turn |
| 11 | Polymeter Pulse | Poly | kick, hat at 4:3, clap at 3:2 |
| 12 | Tumbling Machine | Evolving | six rings, EVOLVE 60 %, always on the backbeat |
| 13 | Self-Rewiring Break | Evolving | broken beat, EVOLVE 75 %, drift +20 |
| 14 | Drifting Garden | Evolving | marimba, conga, bell, EVOLVE 32 %, drift -20 |
| 15 | Wild Orbit | Evolving | six rings at six ratios, EVOLVE 90 % |
| 16 | Glass Procession | Evolving | bell, marimba, log drum, slow EVOLVE 20 %, minor |

Each preset's ring mixes were scaled by a measured factor (`tools/orrery_mixscale.json`, from a first pass of the same test that checks the result) so the sixteen sit at the same loudness.

## Patching

Inputs: `Mixer: Orrery Level`, `Orrery: Evolve` (added to the EVOLVE row), `Orrery: Swing` (added to SWING). Outputs: `Orrery: Ring 1 Gate` to `Ring 6 Gate`: a gate that goes high at each hit of that ring for 30 ms (at least one block), at the hit's velocity. SYNC = Follow makes the orrery run on the device clock (MIDI clock in, or another app's transport) instead of its own tempo.

## SNAP

Keys only, no stick, no shoulders. Press counts are measured by `snap_tests.rs`.

| Key | Does | Presses |
|---|---|---|
| pad | start a kick (empty orrery) / toggle that step | 1 |
| SHIFT + pad | toggle the accent | 2 |
| F1 RING | next ring | 1 |
| F2 ADD | add a ring | 1 |
| F3 EVOLVE | evolve on (45 %) / off | 1 |
| F4 ROW | next row | 1 |
| SHIFT + F1 LOCK / F2 DROP / F3 SPIN / F4 MOMENT | lock / drop / spin the ring / recall the next kept moment | 2 |
| `-` `+` | change the row | 1 |
| SHIFT + `-` `+` | tempo | 2 |
| HOME + `-` `+` | volume | 2 |
| PLAY | start / stop (an empty orrery starts a kick) | 1 |
| REC | keep this moment | 1 |
| SHIFT + REC | new seed | 2 |
| SHIFT + PLAY | silence everything | 2 |

Start a pattern: 1 press. Add a ring: 1. Evolve on: 1. Capture: 1. A three-ring evolving orrery from nothing: pad, ADD, ADD, EVOLVE = 4 presses. It was drawn and driven in the simulator only; nothing ran on a SNAP.

## Measured, and what was not

Measured on the Mac that built it (release build, simulator, no audio device):

- **Timing.** Hits land within one sample of their step's start at 120 BPM (1:1 steps every 6000 samples; 3:4 steps every 8000); a swung odd step lands 0.33 of a step late to within two samples; two rings realign at beat 16 to within two samples.
- **Sounds.** Short-term (100 ms) RMS of each of the twelve sounds at full accent, within 1.5 dB of each other (-14.4 to -12.9 dB); the loudest peaks -3.1 dB.
- **Presets.** The 16 factory rhythms, rendered 14 s each after 2 s of warm-up at volume 80, are within 0.2 dB of each other (about -23.8 dB RMS). Switching preset while playing makes no sample step larger than 1.5 times what the two rhythms do on their own.
- **Cost.** One 128-sample block with six rings and EVOLVE at 100 %: median 26.4 us, p99 34.3 us, max 56 us, against 2667 us available (about 1 %). That is a Mac. The CPU cost on the Rove or SNAP has not been measured.
- **Real time.** The render path made zero allocator calls over 20 s with edits, resyncs and auditions mid-stream (`rt_audit`-style count). A NaN planted in a voice is caught and the output stays finite and bounded. 60 s of rendering with EVOLVE at 100 % stayed finite, below 1.0 and kept every ring's anchors.
- **Tests.** 53 tests in `src/apps/orrery/` (rules, engine, app, presets, SNAP).

**Not done or not known:** nobody has listened to it; the loudness and the balance between rings were set by measurement, not by ear. It has not run on a Rove, SNAP or any hardware. The preset sheet (F2) was not pictured; the PRESET row was. The disc's tap targets (a 30 px band per ring) are smaller than the 48 px used for rows: the pads and the stick are the primary way to pick a ring. The factory presets are about 8 dB quieter than the rings a pad press makes (the plan's mixes), which were not scaled.
