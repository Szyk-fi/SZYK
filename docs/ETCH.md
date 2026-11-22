# Etch

Etch (app id `etch`, instrument category) is a scratch-pattern designer, recorder and player for the Rove's motorised platter. A pattern is the platter's position over one to four bars, and the fader's gates over the same bars. Played, the motor turns the platter along the curve you drew or recorded, the sound is read at the platter's real angle, and the fader lane shuts and opens the sound.

Source: `src/apps/etch/`. Manifest: `apps/etch/manifest.toml`. Presets: `assets/presets/etch.json`. Tests: `src/apps/etch/tests.rs`.

## What is original, and what is not

**Etch's library is original; techniques are credited to the DJ community; the patterns are not TTM transcriptions; TTM's notation is (c) its authors.**

The 24 patterns in the library were written from general knowledge of how the techniques are done. No site's diagrams or transcriptions were opened, copied, traced or approximated, and no pattern is claimed to match any particular DJ's routine. Every entry says `origin: original`, has a one-line description and a difficulty from 1 to 5. The names are the common names of the techniques.

## The pattern

* Two lanes over 1 to 4 bars (default 2) at the app's tempo (40 to 220):
  * PLATTER: nodes (a time in beats, a position in turns of the record), each segment to the next one smooth (a monotone cubic that never goes past a node, so the platter never overshoots a stroke) or a straight line.
  * FADER: gates (start, end, level 0 to 1, attack and release ramps).
* The pattern also holds its sound (one of Scribble's built-in sounds), its tempo, swing (0 to 40 %) and name.
* 1 turn of the record is 1.8 s of sound at 33 1/3 rpm, as in Scribble. The position 0 is where the platter was when play began (nothing moves when the first beat comes).
* A pattern is at most 128 nodes and 64 gates; `Pattern::validate` checks every number, `sanitise` makes anything valid (what is loaded from a save is always sanitised).

## The four modes

The rail at the left (touch, or up / down on the stick keys) picks the mode; each has eight tools in the strip above the graph.

| Mode | What it does |
|---|---|
| DRAW | Touch the graph to add a node, drag one to move it (snapped to 1/4, 1/8, 1/16, 1/32 or off), the SHAPE tool makes the segment after a node smooth or linear, DELETE, CLEAR, UNDO, REDO. On the fader lane a touch makes a gate, a drag moves it or pulls its ends; LEVEL sets how far open; FADE sets the ramps. |
| REC | One bar of count-in (a click), then the pass: you move the platter by hand and hold the fader (L1, held: HOLD CUTS or HOLD OPENS, set with the tool). The position and the fader are written 96 cells a beat by the audio thread, then reduced to nodes (SIMPLIFY OFF / LOW / MEDIUM / HIGH) and gates so the take is editable. DUB (overdub) keeps what the hand did not touch; TAKES is one pass, two or until stopped; REDUCE (simplify) sets how many nodes are kept; UNDO and REDO work on whole takes. |
| PLAY | The motor performs the pattern. The platter lags if it cannot keep up (below), and the audio follows the platter's real angle. HUMAN (on / off), REPEAT (same take or a new one each loop), RE-ROLL, the torque limit, a 4-slot CHAIN and SWING are on the tools. |
| EDIT | Drag on the graph to select a range; QUANTISE, STRETCH, SQUASH, REVERSE, COPY, PASTE, UP and DOWN (transpose position), DOUBLE and HALVE the length, ADD TO CHAIN, SAVE, UNDO, REDO. |

The 16 pads are the 16 slots: a tap recalls, a hold saves, and a filled slot is lit. Library patterns copy into the pattern being worked on (the library itself is never changed by editing a copy). Everything is saved with the instance (the names of the saved settings, the pattern and the 16 slots as text, in `instance_params`).

## Humanise

Applied at playback; the pattern itself is not changed. Deterministic: the take is made from the pattern, the settings and a seed (a splitmix64 generator, no global random), so the same seed gives the same take every time. With EACH on, every repeat of the loop is a new take (the seed is mixed with the repeat's number). Defaults are conservative: TIMING 10 %, DRIFT 8 %, FADER LAG 10 %, the rest 0.

| Slider | What it does | Largest |
|---|---|---|
| TIMING | each node earlier or later; the ends stay put and the order is kept | 1/16 of a beat |
| DRIFT | slow waves added to the position | 0.08 turn |
| PUSH (-100 to +100) | the whole performance late (+) or early (-) | 0.05 beat |
| FADER LAG | each gate's edges slip and its ramps soften | 0.03 beat edges, 0.06 ramps |
| GHOSTS | an extra small touch in a segment a quarter beat or longer | 0.04 turn |
| TIRED HAND | over the bars played the slop grows (up to three times) and the strokes shrink (up to 20 %); full after 16 bars | |

## The platter against the curve (the owner's requirement)

The platter must move at exactly the rate of the curve on the screen. How it is done:

1. **One clock.** The playhead on the screen, the beat the motor is commanded from and the beat the audio thread counts are all the transport's beat (`Transport::snap().beat`, advanced by the audio thread's `end_block`). There is no second timer. Tempo and length enter in one place: `Seq::pos(phase)` and the curve's own beat times.
2. **Commanded ahead.** The screen thread runs at 30 Hz; the motor's hold is a spring to an angle. A held angle that jumps 30 times a second would make the platter move in steps and lag by half a tick, so the command carries a velocity feed-forward (`Motor.hold_rate`, an addition to the platter contract, see PLATTER.md): each tick the motor is told the curve's angle for the middle of the tick and its slope there, and the held angle runs on at that rate. The model's controller then holds to a moving target, and the lag from the 30 Hz update is nothing but the spring's.
3. **The real angle is shown.** In PLAY the graph draws the ideal playhead as a white line and the platter's real angle as a ring beside the curve's value. When they part, they are seen to part.
4. **The audio follows the platter, not the curve.** The sound is read at the follower's angle (`platter::Follower`, per sample), so a motor that falls behind is heard falling behind. The fader lane gates it at the same transport beat.
5. **Lag is flagged, not hidden.** A pill reading MOTOR CAN'T KEEP UP goes up when the platter is more than the LAG FLAG threshold (6 degrees) from the curve, and for no other reason: it is **position error only**, not the torque the curve asks for (that torque is still worked out, for the numbers, and no longer raises the flag). A hand on the platter is not called a lag, and neither is the platter coming to the curve in the first 12 ticks of play (it starts wherever it was left; the flag is armed when it has been on the curve once or after 12 ticks, so a motor that never gets there is still flagged). The tests allow no flagged ticks at all while the motor tracks (the old 2 % allowance is gone). A subtle torque-saturation hint was allowed by the owner as a separate indicator; none was added, so the screen stays uncluttered.

### Measured (simulator; `cargo test --release --lib apps::etch -- --nocapture`)

This table was measured on the old model (SIM ESTIMATE (OLD): 200 g cm2, 8 mN m). With the new default (real disc 4.2 g cm2, 5.2 mN m) every library pattern at 92 BPM, with all three BO2008 ceilings and both disc inertias, stays within 12 degrees and 40 ms, with no tick flagged (`etch_tracks_the_whole_library_with_the_bo2008_numbers`). The table's rows are kept as the old model's history. Torque limit at its full 8 mN m, humanise off, one full loop after a third of a second of take-up. The error is the platter's angle less the curve's, read at every 30 Hz tick (the read-outs are the simulator's own, 1 ms physics). "ms" is the same error divided by the curve's speed there (how late or early the platter is on the curve). "Delay" is the best-fit shift in time of the curve onto the platter's path, scanned from -60 to +100 ms.

| Pattern | Tempo | Bars | Worst error | Worst error in time | RMS | Delay |
|---|---|---|---|---|---|---|
| quarter-turn sweep | 70 | 1 | 0.05 deg | 0.8 ms | 0.03 deg | 0 ms |
| quarter-turn sweep | 92 | 2 | 0.07 deg | 1.1 ms | 0.04 deg | 0 ms |
| quarter-turn sweep | 120 | 4 | 0.10 deg | 1.4 ms | 0.07 deg | 0 ms |
| quarter-turn sweep | 140 | 2 | 0.13 deg | 1.9 ms | 0.08 deg | 0 ms |
| BABY | 92 | 2 | 0.24 deg | 3.4 ms | 0.16 deg | 0 ms |
| FORWARD | 92 | 2 | 0.95 deg | 13.1 ms | 0.57 deg | 0 ms |
| CHIRP | 92 | 2 | 0.95 deg | 13.1 ms | 0.57 deg | 0 ms |
| ORBIT | 92 | 2 | 0.32 deg | 4.2 ms | 0.21 deg | 0 ms |
| HYDROPLANE (6.9 mN m of demand) | 92 | 2 | 3.48 deg | 17.8 ms | 0.60 deg | 2 ms |

The stated tolerances in the tests: 12 degrees and 40 ms for the sweeps (the measured worst is 0.13 degree and 1.9 ms), 25 degrees for the library patterns (the measured worst is 3.5 degrees), no lag flag raised while the torque suffices.

**Playhead and audio clock.** After every tick the screen's beat is compared with the audio thread's own report of the beat at the end of its last block (`Shared::beat_end`). Over 80 to 240 ticks at 70, 92, 120 and 180 BPM the difference is 0 frames; the test asserts at most one block (256 frames). They agree because they are the same counter (a block's beat is the transport's at its start, and the screen reads it after the block), not because two clocks happen to line up.

**When the torque is not enough** (TEAR, two bars, 140 BPM, the torque limit at its lowest, 25 %): the platter falls up to 314 degrees behind, the flag is up for 100 of 103 ticks, and the worst error is kept for the screen. TWIDDLE at 150 BPM on 25 % shows the same on the picture (`etch1-play-1-motor-cannot-keep-up.png`).

### What is not known

* **No real motor has turned.** All of the above is the simulator's model (`platter::Model`, a rotor with inertia 2e-5 kg m^2, Coulomb friction and a spring-damper hold with the gain `HOLD_K`). The real Constar motor's response, cogging, current limit and driver latency may all differ; the 8 mN m limit and the hold gain are estimates until measured (see PLATTER.md, section 6).
* The error is sampled at the 30 Hz screen ticks, not between them.
* **Nothing has been heard** by a person. The tests prove the sound is read at the platter's angle and gated by the fader; they cannot say it sounds like a scratch.
* The library patterns are drawn from general knowledge and have not been played by a DJ; their positions, speeds and fader timings are first guesses.

## Everything is adjustable

Nothing in Etch is a fixed number the owner cannot reach from the device. The ADJUST tile on the rail (DRAW and PLAY) opens a screen with eight pages of numbers; each number has a label, a value, a 48 px minus and plus (a touch is one step, hold repeats and speeds up, drag along the value to run it) and the dials move the chosen one (the first dial five steps, the second one). The settings sheet (MENU) holds the rest, in four pages: TEMPO AND SOUND, GRID AND RECORD, HUMANISE, MOTOR.

### Technique numbers (the TECH page)

Every library pattern is a technique with named numbers that make its nodes and gates; the generator (`techniques.rs`) is pure and deterministic, and the defaults make exactly the 24 patterns the library always had (`the_default_numbers_make_the_old_library` compares them node for node with the old text table, kept in `legacy_library.rs` for the test). Ranges and steps are the table beside the generator. A fill is two techniques one after the other: it shows the numbers of both, prefixed `1 ` and `2 `. A number changed at the touch regenerates the pattern at once; RESET TO DEFAULTS puts the defaults back (after a hand edit it asks first); the other tile is KEEP AS EDITED on a parametric pattern and REGENERATE FROM NUMBERS on an edited one.

* **PARAMETRIC and EDITED.** A pattern from the library starts PARAMETRIC (the tag is in the header beside MENU, where it cannot touch the curve; it used to sit on the graph and covered the end node at 3 turns). Any hand edit (a node dragged, a gate drawn, SHAPE, LEVEL, FADE, DELETE, CLEAR, QUANTISE, STRETCH, a typed node or gate number, a take merged) makes it EDITED. Choosing a node does not. While EDITED a technique number now offers a choice (see MERGE EDITS below); RESET asks twice (the second touch within three seconds) before it replaces the hand edit, and UNDO brings the edit back with its state. The pattern's numbers are saved with its slot (the text is unchanged, old slots load: `saved_patterns_and_technique_lines_from_before_merge_still_load_and_the_text_is_unchanged`).
* **MERGE EDITS.** On an EDITED pattern, moving a technique number (up to three at a time) changes nothing yet: the page shows the changed numbers and three choices. **KEEP AS EDITED** drops the new numbers. **REGENERATE FROM NUMBERS** replaces the pattern with the one the numbers make (asks twice). **MERGE EDITS** makes the pattern the new numbers make and then replays the hand edits on it. The status line says beforehand how many edits a merge would keep and drop (MERGE WOULD KEEP 5 AND DROP 1).
  * *How it works* (`merge.rs`): the hand edits are found by comparing the pattern with the one its saved numbers make (so nothing new is stored and saved slots are unchanged; it finds edits made by any tool). Nodes are aligned one to one in order (a Needleman-Wunsch alignment, ends forced, cost the time and position difference, a gap costs 0.6; gates are aligned by their edges and level). The edits are operations relative to the generated curve: a node moved by a time and position difference, a node's shape, a node added (kept as where it sits between the generated nodes before and after it, and how far off the curve), a node deleted, a gate changed (edges, level, ramps), added (anchored to a node) or deleted. They are replayed on the new curve by generated-node index when the number of nodes is the same, otherwise by the nearest node in time within half a beat, one to one, ends forced.
  * *Nothing is lost silently.* An edit with no node to land on (the settle node was deleted by the new numbers, say) is listed on the graph for about eight seconds as NODE 5 MOVED +0.00 BEAT +0.24 TURN: GONE (or NO NODE NEAR IT NOW) and counted in the status (MERGED: 5 EDITS APPLIED, 1 DROPPED). Edits that would put two nodes too close or overlap two gates are dropped the same way.
  * A merge is **one undo step**; the result is EDITED, with the new numbers as its base (a second merge works from them). A merge is refused if the number of bars was changed. Any other change to the pattern cancels the waiting numbers.
  * Tests: `merge_replays_every_hand_edit_on_the_new_curve_in_one_undo_step`, `an_edit_whose_target_is_gone_is_dropped_and_listed_never_silently`, `a_number_moved_on_an_edited_pattern_offers_three_choices_and_changes_nothing_until_one_is_made`, `merge_is_refused_when_the_length_was_changed_and_regenerate_and_keep_still_work`. Picture: `progress-shots/etch3-adjust-merge-choices.png`.
* **The graph's numbers.** The BACKSPIN graph (and every graph) draws the whole turns on the left and the beats along the bottom, and the turning points' values (0.25, 1.4, 3), so a curve can be read off the screen. The library's description under the list is replaced, for the pattern that is loaded, by its first three numbers, live (1.40 T, 1.00 B): they follow the technique numbers as they are changed.
* **While playing.** A technique number changed during PLAY arrives at the next loop boundary (the loop that is playing is not touched, so the platter never jumps and the fader table is not changed under the audio thread); the screen says CHANGE ARRIVES AT THE NEXT LOOP until then. A drag on the graph is applied at once as before. Both are tested (`a_number_changed_while_playing_arrives_at_the_next_loop_and_nothing_jumps`).
* **Speed warning.** A number that makes the curve ask for more than 300 rpm (the motor's top speed) says so (517 RPM: MOTOR TOPS OUT AT 300); the platter will lag and the lag flag will show it. For BACKSPIN-FORWARD, 3 turns of SPIN BACK in 1 beat at 120 BPM is such a case.
* **BACKSPIN-FORWARD** in particular: SPIN BACK is how far behind where it began the record goes (0.25 to 4 turns, step 0.05, default 1.4); SPIN TIME is how long the spin takes; SPIN SHAPE is SNAP BACK (fast at first), EVEN or SLOW THEN FAST; PUSH BEFORE, HOLD, SETTLE and the fader's CLOSE and OPEN timing are numbers too. If the times add up to more than a bar the spin and the return are scaled to fit.

### The other numbers

| Page | Numbers |
|---|---|
| NODE (the chosen node) | TIME in beats (steps of 1/64), POSITION in turns (1/64), SMOOTH or LINEAR, PREVIOUS, NEXT, DELETE. The ends stay at the ends and a node cannot cross its neighbour. Not done: a tangent override per node (it would change the saved pattern format). |
| GATE (the chosen gate) | START and END (1/64 beat), LEVEL 0 to 100 %, ATTACK, RELEASE, NEXT. |
| TEMPO | TEMPO 40 to 220 (and a fine 0 to 0.9 BPM), SWING 0 to 40 %, BARS 1 to 4 (repeats or cuts, one undo step), SNAP, SNAP CUSTOM (0 to 256 sixty-fourths of a beat; 0 = use SNAP). |
| SOUND | the sound, CUE, PITCH (-12 to +12 semitones: the sound is read faster or slower for the same platter angle), LEVEL, FADER CURVE, FADER HOLD (cuts or opens). |
| REC | COUNT-IN 0 to 2 bars (read when the recording starts), CLICK on or off, CLICK LEVEL 0 to 100 %, TAKES, OVERDUB, SIMPLIFY and REDUCE CUSTOM (0 to 0.1 turn, 0 = use SIMPLIFY). |
| EDIT | QUANTISE STRENGTH 10 to 100 %, STRETCH FACTOR 1.1 to 4, SHIFT STEP 1 to 64 sixty-fourths of a turn (UP and DOWN), and the actions QUANTISE, STRETCH, SQUASH. |
| HUMAN | the six humanise sliders, FRESH EACH LOOP (REPEAT) and the RNG SEED (1 to 999, shown and set, and a new random one). |

New settings are saved under their own labels, appended after the old ones; no old label, range or step changed (`the_settings_that_were_there_keep_their_labels_ranges_and_defaults`), and a patch saved before restores with every new setting at its default.

### The MOTOR page (and what is a first guess)

| Setting | Range | Default | What |
|---|---|---|---|
| MOTOR LEAD | on / off | on | the command is the curve's value with its slope for the middle of the coming tick; off holds a standing angle for the tick (a staircase) and lags more (measured 2.3 degrees against 0.08 on a sweep at 100 BPM) |
| LEAD EXTRA | 0 to 60 ms | 0 | aims that far further ahead |
| HOLD STIFFNESS | 10 to 600 mN m per rad (shown MNM/RAD) | 300 | the simulator's angle loop; softer follows looser (0.74 degree against 0.08 at 10) |
| LAG FLAG | 1 to 45 degrees | 6 | how far from the curve the ring may be before MOTOR CAN'T KEEP UP |
| PLATTER INERTIA | 1 to 300 g cm2 | 4.2 (the real disc and rotor) | presets SIM ESTIMATE (old, 200), LIGHT (2.7), STEEL DISC (4.2) |
| MOTOR CEILING | 1 to 8 mN m | 5.2 (BO2008 at 7.6 V) | presets SIM ESTIMATE (old, 8), BO2008 AT 7.6 V (5.2), BO2008 AT 5 V (3.9), BO2008 CONTINUOUS (2.8) |
| FEEL PRESET | TECHNICS SL-1200, SIM ESTIMATE (OLD), CUSTOM | TECHNICS SL-1200 | sets the platter inertia, ceiling, stiffness and the four feel numbers below |
| FEEL LAYER | on / off | on | the virtual platter (PLATTER.md 5b); off is the plain motor |
| VIRTUAL PLATTER | 5 to 1000 kg cm2 | 295 | the SL-1200's inertia, from 1.5 kg cm and 0.7 s |
| START TIME | 0.1 to 3 s | 0.7 | to 33 1/3 rpm |
| BRAKE TIME | 0.1 to 5 s | 1.0 | full brake from 33 1/3 rpm |
| COAST TIME | 1 to 120 s | 20 | the platter's own run-down; an estimate, not a data sheet figure |
| PLATTER TORQUE | 10 to 100 % | 100 | now a share of the ceiling |

* The BO2008NBH2B figures are from the motor's drawing (stall 5.2 mN m at 657 mA, nominal 2.8 mN m, Kt 8.9 mN m/A, 11.5 ohm, rotor 2 g cm2). **3.9 mN m is worked out (Kt x 5 V / 11.5 ohm = 3.87), not measured.** The platter is 23 mm x 1 mm, material not known: 2.7 g cm2 (light) and 4.2 g cm2 (steel disc) are the two ends of what it could be, with the rotor. Nothing here is measured on a real motor; no real motor has turned.
* The old simulator numbers (inertia 2e-5 kg m2, ceiling 8 mN m) are about fifty times too heavy and above stall. The owner chose the Technics SL-1200 feel as the default for everything on the platter (Scribble too): the PLATTER FEEL page holds the presets and the numbers, and SIM ESTIMATE (OLD) brings the old model back whole. The feel layer is for speed commands only: Etch playback is a position command, so it sees only the real disc (a heavy virtual platter would need 326 to 11 745 mN m at 92 BPM; the real disc needs under 0.2). Settings saved before keep their values and positions: only the defaults changed, and the five new settings were appended.
* Tracking with the BO2008 numbers: every library pattern at 92 BPM with the three BO2008 ceilings and both inertias stays within 12 degrees and 40 ms (tolerance stated in `etch_tracks_the_whole_library_with_the_bo2008_numbers`; the worst measured was 2.8 degrees, HYDROPLANE). The lag flag is the position error alone, so it does not rise for a tick of high demand; the test allows no flagged tick. With the ceiling too low the flag is up for nearly the whole pattern (TEAR at 140 BPM with 1 mN m: 99 of 103 ticks, 192 degrees).
* The simulator's platter is shared; when Etch is in the background and the music runs, the motor model stays as Etch set it; when Etch is closed and nothing runs, the defaults return.

### Technique tables

Generated from the code (`dump_technique_table`, an ignored test), so the table cannot drift from it. Steps are in the number's own unit; the touch step is one of them, the held step grows.

### BABY

| Number | Range | Step | Default |
|---|---|---|---|
| STROKE | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.30 TURNS |
| STROKES A BAR | 2 to 32 | 2 | 4 |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| FADER LEVEL | 10% to 100% | 5 | 100% |
| FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |

### BABY 16THS

| Number | Range | Step | Default |
|---|---|---|---|
| STROKE | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.12 TURNS |
| STROKES A BAR | 2 to 32 | 2 | 16 |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| FADER LEVEL | 10% to 100% | 5 | 100% |
| FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |

### FORWARD

| Number | Range | Step | Default |
|---|---|---|---|
| STROKE | 0.05 TURNS to 1.00 TURNS | 0.05 | 0.30 TURNS |
| PAIRS A BAR | 1 to 8 | 1 | 4 |
| GATE START | 0% to 90% | 5 | 0% |
| GATE LENGTH | 10% to 100% | 5 | 100% |
| FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.02 BEATS |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| FADER LEVEL | 10% to 100% | 5 | 100% |

### BACKSPIN-FORWARD

| Number | Range | Step | Default |
|---|---|---|---|
| SPIN BACK | 0.25 TURNS to 4.00 TURNS | 0.05 | 1.40 TURNS |
| SPIN TIME | 0.25 BEATS to 3.00 BEATS | 0.05 | 1.00 BEATS |
| SPIN SHAPE | SNAP BACK / EVEN / SLOW THEN FAST | - | EVEN |
| PUSH BEFORE | 0.00 TURNS to 1.50 TURNS | 0.05 | 0.25 TURNS |
| PUSH TIME | 0.25 BEATS to 2.00 BEATS | 0.05 | 1.00 BEATS |
| HOLD | 0.00 BEATS to 2.00 BEATS | 0.05 | 0.50 BEATS |
| SETTLE | 0.00 BEATS to 2.00 BEATS | 0.05 | 0.70 BEATS |
| FADER CLOSE | -1.00 BEATS to 1.00 BEATS | 0.05 | 0.10 BEATS |
| FADER OPEN | -0.50 BEATS to 1.50 BEATS | 0.05 | 0.10 BEATS |
| FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.03 BEATS |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |

### TEAR

| Number | Range | Step | Default |
|---|---|---|---|
| FIRST HALF | 0.05 TURNS to 1.00 TURNS | 0.05 | 0.20 TURNS |
| SECOND HALF | 0.10 TURNS to 1.50 TURNS | 0.05 | 0.40 TURNS |
| CYCLES A BAR | 1 to 4 | 1 | 2 |
| FIRST TIME | 5% to 40% | 2.5 | 25% |
| PAUSE | 0% to 30% | 2.5 | 12.5% |
| SECOND TIME | 5% to 40% | 2.5 | 25% |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| FADER LEVEL | 10% to 100% | 5 | 100% |

### SCRIBBLE

| Number | Range | Step | Default |
|---|---|---|---|
| SHAKE SIZE | 0.01 TURNS to 0.50 TURNS | 0.01 | 0.05 TURNS |
| SHAKES A BEAT | 1 to 16 | 1 | 8 |
| DURATION | 0.50 BEATS to 4.00 BEATS | 0.25 | 3.00 BEATS |
| FADER | OPEN / TAPS | - | OPEN |
| OPEN AFTER | 0.00 BEATS to 1.00 BEATS | 0.05 | 0.25 BEATS |
| TAP LENGTH | 10% to 100% | 5 | 50% |
| FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.01 BEATS |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| FADER LEVEL | 10% to 100% | 5 | 100% |

### DRAG

| Number | Range | Step | Default |
|---|---|---|---|
| PULL BACK | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.35 TURNS |
| PULL TIME | 1.00 BEATS to 3.75 BEATS | 0.25 | 3.00 BEATS |
| OPEN UNTIL | 1.00 BEATS to 4.00 BEATS | 0.05 | 3.90 BEATS |
| FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| FADER LEVEL | 10% to 100% | 5 | 100% |

### HYDROPLANE

| Number | Range | Step | Default |
|---|---|---|---|
| SHAKE SIZE | 0.02 TURNS to 0.40 TURNS | 0.01 | 0.08 TURNS |
| SHAKES A BEAT | 2 to 8 | 1 | 4 |
| DIES OUT OVER | 4 to 64 | 1 | 18 |
| FADER LEVEL | 10% to 100% | 5 | 50% |
| FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.05 BEATS |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |

### CHIRP

| Number | Range | Step | Default |
|---|---|---|---|
| STROKE | 0.05 TURNS to 1.00 TURNS | 0.05 | 0.30 TURNS |
| PAIRS A BAR | 1 to 8 | 1 | 4 |
| GATE START | 0% to 90% | 5 | 60% |
| GATE LENGTH | 10% to 100% | 5 | 40% |
| FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.02 BEATS |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| FADER LEVEL | 10% to 100% | 5 | 100% |

### STAB

| Number | Range | Step | Default |
|---|---|---|---|
| CREEP | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.55 TURNS |
| CREEP TIME | 1.00 BEATS to 3.75 BEATS | 0.25 | 3.00 BEATS |
| STAB RHYTHM | 1-2-3-3+ / EIGHTHS / QUARTERS / OFFBEATS / SIXTEENTHS / HALVES | - | 1-2-3-3+ |
| STAB LENGTH | 0.02 BEATS to 0.50 BEATS | 0.01 | 0.18 BEATS |
| STAB OFFSET | -0.25 BEATS to 0.25 BEATS | 0.01 | 0.00 BEATS |
| FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| FADER LEVEL | 10% to 100% | 5 | 100% |

### STAB 8THS

| Number | Range | Step | Default |
|---|---|---|---|
| CREEP | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.65 TURNS |
| CREEP TIME | 1.00 BEATS to 3.75 BEATS | 0.25 | 3.50 BEATS |
| STAB RHYTHM | 1-2-3-3+ / EIGHTHS / QUARTERS / OFFBEATS / SIXTEENTHS / HALVES | - | EIGHTHS |
| STAB LENGTH | 0.02 BEATS to 0.50 BEATS | 0.01 | 0.18 BEATS |
| STAB OFFSET | -0.25 BEATS to 0.25 BEATS | 0.01 | 0.00 BEATS |
| FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| FADER LEVEL | 10% to 100% | 5 | 100% |

### TRANSFORMER

| Number | Range | Step | Default |
|---|---|---|---|
| DRIFT | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.50 TURNS |
| CUTS A BEAT | 1 to 8 | 1 | 2 |
| OPEN SHARE | 10% to 90% | 5 | 50% |
| CUT OFFSET | -50% to 50% | 5 | 0% |
| FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| FADER LEVEL | 10% to 100% | 5 | 100% |

### FLARE 1-CLICK

| Number | Range | Step | Default |
|---|---|---|---|
| STROKE | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.40 TURNS |
| PAIRS A BAR | 1 to 4 | 1 | 2 |
| CLICKS | 0 to 4 | 1 | 1 |
| CLICK SHUT | 0.02 BEATS to 0.40 BEATS | 0.01 | 0.10 BEATS |
| CLICK SPACING | 0.10 BEATS to 0.60 BEATS | 0.05 | 0.30 BEATS |
| FLARES ON | PUSH / PUSH AND PULL | - | PUSH |
| FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| FADER LEVEL | 10% to 100% | 5 | 100% |

### FLARE 2-CLICK

| Number | Range | Step | Default |
|---|---|---|---|
| STROKE | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.40 TURNS |
| PAIRS A BAR | 1 to 4 | 1 | 2 |
| CLICKS | 0 to 4 | 1 | 2 |
| CLICK SHUT | 0.02 BEATS to 0.40 BEATS | 0.01 | 0.10 BEATS |
| CLICK SPACING | 0.10 BEATS to 0.60 BEATS | 0.05 | 0.30 BEATS |
| FLARES ON | PUSH / PUSH AND PULL | - | PUSH |
| FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| FADER LEVEL | 10% to 100% | 5 | 100% |

### TWIDDLE

| Number | Range | Step | Default |
|---|---|---|---|
| SHAKE SIZE | 0.01 TURNS to 0.50 TURNS | 0.01 | 0.06 TURNS |
| SHAKES A BEAT | 1 to 16 | 1 | 8 |
| DURATION | 0.50 BEATS to 4.00 BEATS | 0.25 | 2.00 BEATS |
| FADER | OPEN / TAPS | - | TAPS |
| OPEN AFTER | 0.00 BEATS to 1.00 BEATS | 0.05 | 0.25 BEATS |
| TAP LENGTH | 10% to 100% | 5 | 50% |
| FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| FADER LEVEL | 10% to 100% | 5 | 100% |

### CRAB

| Number | Range | Step | Default |
|---|---|---|---|
| DRIFT | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.50 TURNS |
| GROUPS A BAR | 1 to 8 | 1 | 4 |
| TAPS A GROUP | 1 to 8 | 1 | 4 |
| TAP SPACING | 0.0312 BEATS to 0.5000 BEATS | 0.03125 | 0.1250 BEATS |
| TAP LENGTH | 0.0156 BEATS to 0.2500 BEATS | 0.015625 | 0.0625 BEATS |
| FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| FADER LEVEL | 10% to 100% | 5 | 100% |

### ORBIT

| Number | Range | Step | Default |
|---|---|---|---|
| STROKE | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.40 TURNS |
| PAIRS A BAR | 1 to 4 | 1 | 2 |
| CLICKS | 0 to 4 | 1 | 1 |
| CLICK SHUT | 0.02 BEATS to 0.40 BEATS | 0.01 | 0.10 BEATS |
| CLICK SPACING | 0.10 BEATS to 0.60 BEATS | 0.05 | 0.30 BEATS |
| FLARES ON | PUSH / PUSH AND PULL | - | PUSH AND PULL |
| FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| FADER LEVEL | 10% to 100% | 5 | 100% |

### CHIRP-FLARE

| Number | Range | Step | Default |
|---|---|---|---|
| CHIRP STROKE | 0.05 TURNS to 1.00 TURNS | 0.05 | 0.30 TURNS |
| CHIRPS | 1 to 3 | 1 | 2 |
| CHIRP START | 0% to 90% | 5 | 60% |
| CHIRP LENGTH | 10% to 100% | 5 | 40% |
| CHIRP FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.02 BEATS |
| FLARE STROKE | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.40 TURNS |
| CLICKS | 0 to 4 | 1 | 1 |
| CLICK SHUT | 0.02 BEATS to 0.40 BEATS | 0.01 | 0.10 BEATS |
| CLICK SPACING | 0.10 BEATS to 0.60 BEATS | 0.05 | 0.30 BEATS |
| SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| FADER LEVEL | 10% to 100% | 5 | 100% |

### BABY>CHIRP FILL

| Number | Range | Step | Default |
|---|---|---|---|
| 1 STROKE | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.30 TURNS |
| 1 STROKES A BAR | 2 to 32 | 2 | 4 |
| 1 SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| 1 FADER LEVEL | 10% to 100% | 5 | 100% |
| 1 FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |
| 2 STROKE | 0.05 TURNS to 1.00 TURNS | 0.05 | 0.30 TURNS |
| 2 PAIRS A BAR | 1 to 8 | 1 | 4 |
| 2 GATE START | 0% to 90% | 5 | 60% |
| 2 GATE LENGTH | 10% to 100% | 5 | 40% |
| 2 FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.02 BEATS |
| 2 SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| 2 FADER LEVEL | 10% to 100% | 5 | 100% |

### FWD>TEAR FILL

| Number | Range | Step | Default |
|---|---|---|---|
| 1 STROKE | 0.05 TURNS to 1.00 TURNS | 0.05 | 0.30 TURNS |
| 1 PAIRS A BAR | 1 to 8 | 1 | 4 |
| 1 GATE START | 0% to 90% | 5 | 0% |
| 1 GATE LENGTH | 10% to 100% | 5 | 100% |
| 1 FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.02 BEATS |
| 1 SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| 1 FADER LEVEL | 10% to 100% | 5 | 100% |
| 2 FIRST HALF | 0.05 TURNS to 1.00 TURNS | 0.05 | 0.20 TURNS |
| 2 SECOND HALF | 0.10 TURNS to 1.50 TURNS | 0.05 | 0.40 TURNS |
| 2 CYCLES A BAR | 1 to 4 | 1 | 2 |
| 2 FIRST TIME | 5% to 40% | 2.5 | 25% |
| 2 PAUSE | 0% to 30% | 2.5 | 12.5% |
| 2 SECOND TIME | 5% to 40% | 2.5 | 25% |
| 2 SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| 2 FADER LEVEL | 10% to 100% | 5 | 100% |

### SCRIB>STAB FILL

| Number | Range | Step | Default |
|---|---|---|---|
| 1 SHAKE SIZE | 0.01 TURNS to 0.50 TURNS | 0.01 | 0.05 TURNS |
| 1 SHAKES A BEAT | 1 to 16 | 1 | 8 |
| 1 DURATION | 0.50 BEATS to 4.00 BEATS | 0.25 | 3.00 BEATS |
| 1 FADER | OPEN / TAPS | - | OPEN |
| 1 OPEN AFTER | 0.00 BEATS to 1.00 BEATS | 0.05 | 0.25 BEATS |
| 1 TAP LENGTH | 10% to 100% | 5 | 50% |
| 1 FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.01 BEATS |
| 1 SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| 1 FADER LEVEL | 10% to 100% | 5 | 100% |
| 2 CREEP | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.55 TURNS |
| 2 CREEP TIME | 1.00 BEATS to 3.75 BEATS | 0.25 | 3.00 BEATS |
| 2 STAB RHYTHM | 1-2-3-3+ / EIGHTHS / QUARTERS / OFFBEATS / SIXTEENTHS / HALVES | - | 1-2-3-3+ |
| 2 STAB LENGTH | 0.02 BEATS to 0.50 BEATS | 0.01 | 0.18 BEATS |
| 2 STAB OFFSET | -0.25 BEATS to 0.25 BEATS | 0.01 | 0.00 BEATS |
| 2 FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |
| 2 SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| 2 FADER LEVEL | 10% to 100% | 5 | 100% |

### BACKSPIN>BABY FILL

| Number | Range | Step | Default |
|---|---|---|---|
| 1 SPIN BACK | 0.25 TURNS to 4.00 TURNS | 0.05 | 1.40 TURNS |
| 1 SPIN TIME | 0.25 BEATS to 3.00 BEATS | 0.05 | 1.00 BEATS |
| 1 SPIN SHAPE | SNAP BACK / EVEN / SLOW THEN FAST | - | EVEN |
| 1 PUSH BEFORE | 0.00 TURNS to 1.50 TURNS | 0.05 | 0.25 TURNS |
| 1 PUSH TIME | 0.25 BEATS to 2.00 BEATS | 0.05 | 1.00 BEATS |
| 1 HOLD | 0.00 BEATS to 2.00 BEATS | 0.05 | 0.50 BEATS |
| 1 SETTLE | 0.00 BEATS to 2.00 BEATS | 0.05 | 0.70 BEATS |
| 1 FADER CLOSE | -1.00 BEATS to 1.00 BEATS | 0.05 | 0.10 BEATS |
| 1 FADER OPEN | -0.50 BEATS to 1.50 BEATS | 0.05 | 0.10 BEATS |
| 1 FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.03 BEATS |
| 1 SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| 2 STROKE | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.30 TURNS |
| 2 STROKES A BAR | 2 to 32 | 2 | 4 |
| 2 SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| 2 FADER LEVEL | 10% to 100% | 5 | 100% |
| 2 FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |

### TRANS>FLARE FILL

| Number | Range | Step | Default |
|---|---|---|---|
| 1 DRIFT | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.50 TURNS |
| 1 CUTS A BEAT | 1 to 8 | 1 | 2 |
| 1 OPEN SHARE | 10% to 90% | 5 | 50% |
| 1 CUT OFFSET | -50% to 50% | 5 | 0% |
| 1 FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |
| 1 SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| 1 FADER LEVEL | 10% to 100% | 5 | 100% |
| 2 STROKE | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.40 TURNS |
| 2 PAIRS A BAR | 1 to 4 | 1 | 2 |
| 2 CLICKS | 0 to 4 | 1 | 1 |
| 2 CLICK SHUT | 0.02 BEATS to 0.40 BEATS | 0.01 | 0.10 BEATS |
| 2 CLICK SPACING | 0.10 BEATS to 0.60 BEATS | 0.05 | 0.30 BEATS |
| 2 FLARES ON | PUSH / PUSH AND PULL | - | PUSH |
| 2 FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |
| 2 SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| 2 FADER LEVEL | 10% to 100% | 5 | 100% |

### CRAB>HYDRO FILL

| Number | Range | Step | Default |
|---|---|---|---|
| 1 DRIFT | 0.05 TURNS to 1.50 TURNS | 0.05 | 0.50 TURNS |
| 1 GROUPS A BAR | 1 to 8 | 1 | 4 |
| 1 TAPS A GROUP | 1 to 8 | 1 | 4 |
| 1 TAP SPACING | 0.0312 BEATS to 0.5000 BEATS | 0.03125 | 0.1250 BEATS |
| 1 TAP LENGTH | 0.0156 BEATS to 0.2500 BEATS | 0.015625 | 0.0625 BEATS |
| 1 FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.00 BEATS |
| 1 SHAPE | SMOOTH / LINEAR | - | SMOOTH |
| 1 FADER LEVEL | 10% to 100% | 5 | 100% |
| 2 SHAKE SIZE | 0.02 TURNS to 0.40 TURNS | 0.01 | 0.08 TURNS |
| 2 SHAKES A BEAT | 2 to 8 | 1 | 4 |
| 2 DIES OUT OVER | 4 to 64 | 1 | 18 |
| 2 FADER LEVEL | 10% to 100% | 5 | 50% |
| 2 FADER FADE | 0.00 BEATS to 0.20 BEATS | 0.01 | 0.05 BEATS |
| 2 SHAPE | SMOOTH / LINEAR | - | SMOOTH |

## The library (24)

BASIC: BABY, BABY 16THS, FORWARD, BACKSPIN-FORWARD, TEAR, SCRIBBLE, DRAG, HYDROPLANE.
FADER: CHIRP, STAB, STAB 8THS, TRANSFORMER, FLARE 1-CLICK, FLARE 2-CLICK, TWIDDLE, CRAB.
COMBO: ORBIT, CHIRP-FLARE, and the FILLs BABY>CHIRP, FWD>TEAR, SCRIB>STAB, BACKSPIN>BABY, TRANS>FLARE and CRAB>HYDRO.

The tests check that every one validates (times rise, positions in range, the fader between 0 and 1, the nodes span the length), that it reads back from text, that its curve never overshoots a node, that its description fits the panel in three lines, and that at 92 BPM none asks the motor for more than its torque or a speed no hand could keep (the table of what each asks is printed by the `DEMAND` lines of the test).

## Costs

Audio, per 256-frame block (5333 us at 48 kHz), measured in the test rig (release): about 6 us mean in DRAW, REC and EDIT and 7.6 us in PLAY, worst under 20 us; the audio thread makes no allocation (`alloc_guard`). The picture's paint time and the example's numbers are in the report of the build (`etch1-*` run of `display_preview.rs`).

## Files

| File | What |
|---|---|
| `model.rs` | pattern, nodes, gates, swing, the curve, the settings |
| `humanise.rs` | the six sliders and their deterministic take |
| `library.rs` | the 24 patterns |
| `edit.rs` | quantise, stretch, reverse, copy, paste, transpose, double, halve, history |
| `record.rs` | a take reduced to nodes and gates, overdub |
| `shared.rs`, `engine.rs` | the audio thread's side: atomics only, no lock, no allocation |
| `mod.rs`, `control.rs`, `frame.rs` | the app, its touches, its tick and its settings |
| `ui.rs` | the picture (800 x 432) and the touch targets (48 px or more) |
