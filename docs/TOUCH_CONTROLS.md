# Touch controls: one drag covers the whole range

Code: `src/touch_range.rs` (Rust), `examples/slint_common/touch_range.slint` (`TouchRange` global).
Test: `PORTAMAX_VERIFY=knob_range cargo run --release --example slint_home_live -- --render-display <dir>`; the
full list of what it covers and does not cover is written to `<dir>/knob-range-report.txt`.

## The rule

| Control | One drag | Touching |
| --- | --- | --- |
| Knob / dial (all flavours, play column, Rove screen, Prophet panel, Amp, Pedalboard, Analog Drums) | 120 px of vertical travel (`KNOB_TRAVEL_PX`, never more than about half the panel) sweeps minimum to maximum, linearly, whatever the number of steps the parameter has | Relative: the value under the finger when the drag starts is the start of the sweep; a pause of 400 ms starts a fresh sweep |
| Horizontal slider / bar (menu rows, Vocoder bars, mixer faders) | Full bar width is the full range, the value follows the finger 1:1 | Absolute: touching sets the value where the finger is |
| Pick rows (choice, toggle) | The row's width / a 120 px drag is divided evenly over its items, so one drag visits every item | The item under the finger |

Unchanged: double tap resets to the default (`src/defaults.rs`), touch targets stay at least 36 px, hardware encoders step as before.

Implementation: leaf dials emit one unit per pixel; `edit_play_dial` hands the pixels to `touch_range::DialDrag`, which turns them into a target
fraction and then drives the app's own `adjust_setting` one frame at a time until the dial's norm matches (the same servo as menu sliders).
So an app with 3 steps and an app with 1000 steps both cover their range in one drag.

## Not covered (reasons)

* Arc, Arc Knobs, Grid: their menu uses monome tiles (`Act::Step`), not draggable rows. Arc rings are endless encoders (no min/max).
* O&C: firmware slot is process-wide; checked by `PORTAMAX_VERIFY=oc`.
* Mouth Drums dials 1-4 and Kinks dial 4: drawn in a panel of their own, not the generic Rove layout.
* SoundFont "Preset" dial: the app does not respond to `adjust_setting`.
* Rows the harness cannot move through the shell's knob steps (slider rows of Wisp, Loom, Pedalboard, Grid, Hydra, Slicer, Sorter, SoundFont, parts of Analog Drums / Now Playing): they own their input and ignore the generic row nudge. Their on-screen bars still follow the finger where drawn by the shared list.
* Pick rows that are gated, wrap, or latch (Beads "random" toggles, Latency, Loom, Wisp, ARP): the harness counts only exact first/last item.
* Mouth Drums "Strictness" (0.30..0.98) and Starlab "LP Resonance" (0..0.95): the app clamps its own range; a drag covers all of it.
* Expression surfaces (stick, XY pad, hands, Theremin) are absolute already.
