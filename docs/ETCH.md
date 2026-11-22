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
5. **Lag is flagged, not hidden.** A pill reading MOTOR CAN'T KEEP UP goes up when the platter is more than 6 degrees from the curve, or when the torque the curve asks for (inertia times its acceleration, plus friction) is more than the torque limit. A hand on the platter is not called a lag.

### Measured (simulator; `cargo test --release --lib apps::etch -- --nocapture`)

Torque limit at its full 8 mN m, humanise off, one full loop after a third of a second of take-up. The error is the platter's angle less the curve's, read at every 30 Hz tick (the read-outs are the simulator's own, 1 ms physics). "ms" is the same error divided by the curve's speed there (how late or early the platter is on the curve). "Delay" is the best-fit shift in time of the curve onto the platter's path, scanned from -60 to +100 ms.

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
