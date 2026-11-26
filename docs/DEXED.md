# DEXED

A DX7-style six-operator FM synth with the whole DX7 editor on the screen. The sound is Dexed's own engine (msfa, Apache-2.0, "Modern" engine only) through `vendor/bridge/dexed_bridge.cc`. The screen is touch-first and one wide side-scrolling canvas of five panels (`docs/WIDE_CANVAS.md`): you tap and drag the algorithm, the operators and the envelopes instead of stepping through parameter rows. Code: `src/apps/dexed/` (`algo.rs` the 32 algorithms as pictures, `voice.rs` the 155-byte voice, SysEx and macros, `ui.rs` the widgets and the painter, `files.rs` the player's files, `mod.rs` the app, `tests.rs`). Nothing here has been heard by ear or run on hardware; see "Measured, and what was not".

## Using it

It opens silent. Tap **HEAR** (the orange button at the top right, always there) and the current voice plays a chord for about a second: that is the first-minute path, one tap, no setup. The voice that opens is the first of the original **Factory ROVE Voices**. The 16 pads play it too.

The editor is one **side-scrolling canvas of five panels** (`docs/WIDE_CANVAS.md`): turn the platter (a quarter turn per panel by default), drag the slider along the bottom or tap a panel's name on it, drag the background, or press the D-pad left / right when the focused dial is at its end. A strip of the next panel shows at the edge. The header never scrolls: `<` voice name `>` (tap the name to open the bank), **A EDIT / B ORIG** (compare), **STORE** and **HEAR**.

| Panel | What is on it |
|---|---|
| OPERATORS | all six operators as rows: on/off, output level, mode (ratio or fixed), coarse, fine, detune and a small envelope. Tap the small envelope to open that operator on ENVELOPES |
| ENVELOPES | the four-rate / four-level envelope as a big graph for the chosen operator or the pitch EG (seven chips pick which). Drag a handle: left and right move its rate, up and down its level. Under it the eight values as sliders; the operator's velocity, amp mod and rate scaling; on the right the keyboard level scaling: break point, left and right depth and curve |
| ALGORITHM | all 32 algorithms drawn from the engine's own wiring table: operators as nodes (tap one to choose it), wires, carriers filled, the feedback loop marked. Arrows step, ALL 32 opens a grid of thumbnails, feedback, key sync, transpose. Under the diagram a **scope**: each operator's patch output level as a bar and the real output waveform |
| LFO + PEG | wave, speed, delay, pitch and amplitude depth, key sync, pitch-mod sensitivity, a wave preview; and the pitch envelope, drawn and dragged like an operator's |
| VOICE | five macro sliders (BRIGHT, BITE, ATTACK, TAIL, MOTION), the six operator switches, a level meter and the number of voices sounding, BANKS AND VOICES (opens the bank sheet), RECALL, INIT VOICE, NAME and STORE |

The **bank sheet** covers the VOICE panel: the banks and the 32 voices of the open one, SEARCH (an on-screen keyboard, which covers the whole window), FAVS, STORE, RECALL, EXPORT BANK, EXPORT VOICE, IMPORT, NAME and BACK.

### The nine pages before the wide canvas, and where each went

| Old page | Now |
|---|---|
| SOUND | VOICE (macros, operator switches, name), HEAR in the header, feedback and transpose on ALGORITHM, the algorithm in small is the diagram |
| ALGO | ALGORITHM |
| LEVEL | OPERATORS rows (output level, on/off); velocity and amp mod on ENVELOPES |
| PITCH | OPERATORS rows (mode, coarse, fine, detune) |
| SCALE | ENVELOPES, right column (break point, depths, curves) and rate scaling in its bottom row |
| ENV | ENVELOPES |
| LFO | LFO + PEG, left half |
| PEG | LFO + PEG, right half, and ENVELOPES with the PEG chip |
| BANK | the bank sheet over VOICE |

Every field is on a panel; the walk that proves it is `every_field_has_a_48_pixel_control_in_some_panel_and_one_touch_sets_it_edge_to_edge`. **`Field::all()` has 145 entries** (6 operators x 21, 8 pitch-envelope values, 11 globals); with the 10 characters of the voice name that is **155, the DX7's real voice parameter count**. The earlier "215" was wrong and is gone. Every entry of the table is reachable. A field is changed by dragging its slider or, on the envelope, its handle.

### Setting exact values: fine adjust

The sliders on the operator rows are 76 to 88 px wide for up to 100 values, under a pixel a step, so a finger cannot land on a number. `ui_kit/fine.rs` is the shared answer, used for every slider that has fewer than 3 px to a step (`wants_fine`): **press and drag** works as before (coarse, edge to edge); **pause** the finger for about 0.4 s and the slider goes **fine**: from the value it paused on, the finger is relative, one step for every 6 px of travel (48 px is eight steps), either way, nothing jumps; **lift** ends it. While the finger is down a **loupe** sits above the slider (below it when the slider is in the top row, so it never covers the slider under the finger) with the exact value in large type, a ruler of the neighbouring steps that scrolls under a centre mark, and a badge: `HOLD: FINE` in coarse, `FINE` (accent) in fine. Sliders with room for their steps (feedback, the macros) get the exact value above the finger and never go fine. The D-pad and dial still nudge the focused value by one step (CONTROL_CONTRACT 4.2).

### Bank browser

The bank sheet (tap the voice name, or BANKS AND VOICES on the VOICE panel) lists the banks (every `.syx` in `dx7_presets/`, plus MY VOICES and anything you imported) and the 32 voices of the open bank. SEARCH opens an on-screen keyboard and filters the voices by name; the star next to a voice makes it a favourite, and FAVS shows only those. Favourites are saved by bank and voice name, so they survive a bank being edited.

### Compare, store and recall

An edit never touches the bank. **A EDIT / B ORIG** swaps between the edited voice and the voice as it was loaded (the sound changes on a held note). **STORE** writes the voice into **MY VOICES** (up to 32): over its own slot when it came from there, as a new slot when it was renamed or came from a factory bank. **RECALL** goes back to the loaded voice and drops the edit. The edit buffer is kept when you leave and comes back when you return.

### SysEx

**IMPORT** reads every `.syx` in the app's `inbox/` folder: a 32-voice bulk dump (format 9) or single-voice dumps (format 0), whatever mix, as a new bank. **EXPORT BANK** and **EXPORT VOICE** write standard bulk and single dumps (with the DX7 checksum) into `export/`, never over an older file. The files are plain DX7 SysEx a real DX7 or any editor can read.

### Macros, pads, encoders

Five macros (BRIGHT, BITE, ATTACK, TAIL, MOTION) sit on the hero encoder pairs and on the VOICE panel. They move many fields at once, on top of the voice and without changing it; the middle is the voice as stored. Controls pads (the play kit's Controls layer) reach the same macros plus voice, bank, level, bend, mod and octave.

### Operator on/off

Each operator has a switch on the OPERATORS panel (its row) and on the VOICE panel (the six chips). It goes into the engine's own operator mask, so a switched-off operator is silent, and carriers and modulators both work as on a DX7.

## The voices

Three banks of 32 original voices, **Factory ROVE Voices**, **2** and **3**, built with `tools/make_dx7_bank.py` and `tools/make_dx7_extra.py` (96 voices in all: keys, mallets and bells, plucks, basses, organs, strings and pads, brass and winds, leads, percussion). They are made from the DX7's operator model and named by us; no Yamaha voice or bank data is bundled. `dx7_presets/Giorgio Robino` is a separate third-party collection that was already in the repository and is listed as "Imported".

## Sound engine changes

`dexed_bridge.cc` gained `dexed_edit_voice(handle, 155 bytes)`, which copies a patch in and updates every live voice through the engine's own `update` (so a held note follows an edit, with no all-notes-off), and `dexed_set_op_mask(handle, mask)`. The audio thread only `try_lock`s the pending-voice slot and reads atomics; nothing allocates or blocks there.

## Measured, and what was not

- Tests: `src/apps/dexed/tests.rs` plus the unit tests in `algo.rs` and `voice.rs` (every control path: each of the 145 fields of `Field::all()`, the envelope handles, the algorithm nodes and grid, operator switches from the three places, compare, store and recall, import and export round trips with checksums, favourites, search, macros, the silent opening and the one-tap HEAR).
- The wiring of every algorithm is decoded from the engine's flag table, not typed in; the carrier counts are checked against the printed DX7 chart.
- Nobody listened to it: levels and balance were checked by measurement (frequency, RMS, release), not by ear.
- Nothing ran on a Rove or a SNAP; CPU on the Cortex-M7 is unmeasured.
- Dexed is not in the SNAP list, so it has no SNAP layout.
- Touch targets: an envelope handle is picked by the nearest one within 40 px of the touch (an 80 px target, not the 48 px minimum per handle in the strict sense, but the graph itself is far larger); buttons and sliders are at least 48 px and text at least 14 px, checked by `every_widget_is_big_enough_inside_its_panel_and_nothing_overlaps` and `no_text_is_smaller_than_14_pixels`.
- The wide canvas (`docs/WIDE_CANVAS.md`): the sound is unchanged (a hash of the rendered samples of five patches equals the one computed on main before this work: `the_sound_is_bit_exact_with_the_code_before_the_wide_canvas`). The scope on ALGORITHM shows each operator's **patch output level** (the engine does not expose a per-operator audio level) beside the **real output waveform** (the audio ring the shell already reads); nothing in it is simulated.
- The platter detents and end stops the shell commands while Dexed pans are estimates and were never felt on a motor. Dexed does not keep the platter, so it always pans; an app that does gets the platter-mode tile (`docs/WIDE_CANVAS.md`).
- Paint cost and the pictures: see the work log entry in `AGENTS.md`.
