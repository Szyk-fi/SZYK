# DEXED

A DX7-style six-operator FM synth with the whole DX7 editor on the screen. The sound is Dexed's own engine (msfa, Apache-2.0, "Modern" engine only) through `vendor/bridge/dexed_bridge.cc`. The screen is touch-first, in the style of Orrery, Constellation and Tidepool: you tap and drag the algorithm, the operators and the envelopes instead of stepping through parameter rows. Code: `src/apps/dexed/` (`algo.rs` the 32 algorithms as pictures, `voice.rs` the 155-byte voice, SysEx and macros, `ui.rs` the widgets and the painter, `files.rs` the player's files, `mod.rs` the app, `tests.rs`). Nothing here has been heard by ear or run on hardware; see "Measured, and what was not".

## Using it

It opens silent. Tap **HEAR** (the top of the SOUND page) and the current voice plays a chord for about a second: that is the first-minute path, one tap, no setup. The voice that opens is the first of the original **Factory ROVE Voices**. The 16 pads play it too.

The header always shows `<` voice name `>` , **A EDIT / B ORIG** (compare) and **STORE**. The tabs under it are the whole editor, one tap each:

| Tab | What is on it |
|---|---|
| SOUND | HEAR, the six operator switches (on/off, with each one's level), feedback, transpose, five macro sliders, the voice name |
| ALGO | all 32 algorithms drawn: the operators as nodes, wires from modulator to the operator it feeds, carriers on the bottom row (the ones you hear), the feedback loop marked. Tap a node to open that operator; the arrows step through the algorithms, or open the grid of 32 thumbnails and tap one |
| LEVEL | the operator rail on the left (tap another operator to switch), output level, velocity sensitivity, amplitude-mod sensitivity, the operator on/off switch |
| PITCH | frequency mode (ratio or fixed), coarse, fine, detune, and the printed frequency |
| SCALE | keyboard level scaling: break point, left and right depth and curve, and rate scaling |
| ENV | the four-rate / four-level envelope as a graph. Drag a handle: left and right move its rate, up and down its level. The values are printed underneath |
| LFO | wave, speed, delay, pitch and amplitude depth, key sync, and the pitch-mod sensitivity |
| PEG | the pitch envelope, drawn and dragged like the operator envelope |
| BANK | the bank browser (below), the store/recall/compare row, import and export |

"Reachable in two taps": every one of the 215 voice fields is on a page that is at most one tab (or one operator-rail tap) away from any other page; `every_parameter_is_two_taps_away_from_every_page_and_one_drag_sets_it_edge_to_edge` walks all of them. A field is changed by dragging its slider or, on the envelope, its handle; a slider's two halves also step by one.

### Bank browser

BANK lists the banks (every `.syx` in `dx7_presets/`, plus MY VOICES and anything you imported) and the 32 voices of the open bank. SEARCH opens an on-screen keyboard and filters the voices by name; the star next to a voice makes it a favourite, and FAVS shows only those. Favourites are saved by bank and voice name, so they survive a bank being edited.

### Compare, store and recall

An edit never touches the bank. **A EDIT / B ORIG** swaps between the edited voice and the voice as it was loaded (the sound changes on a held note). **STORE** writes the voice into **MY VOICES** (up to 32): over its own slot when it came from there, as a new slot when it was renamed or came from a factory bank. **RECALL** goes back to the loaded voice and drops the edit. The edit buffer is kept when you leave and comes back when you return.

### SysEx

**IMPORT** reads every `.syx` in the app's `inbox/` folder: a 32-voice bulk dump (format 9) or single-voice dumps (format 0), whatever mix, as a new bank. **EXPORT BANK** and **EXPORT VOICE** write standard bulk and single dumps (with the DX7 checksum) into `export/`, never over an older file. The files are plain DX7 SysEx a real DX7 or any editor can read.

### Macros, pads, encoders

Five macros (BRIGHT, BITE, ATTACK, TAIL, MOTION) sit on the hero encoder pairs and on the SOUND page. They move many fields at once, on top of the voice and without changing it; the middle is the voice as stored. Controls pads (the play kit's Controls layer) reach the same macros plus voice, bank, level, bend, mod and octave.

### Operator on/off

Each operator has a switch on the SOUND page (the six chips) and on the operator rail of the four operator pages. It goes into the engine's own operator mask, so a switched-off operator is silent, and carriers and modulators both work as on a DX7.

## The voices

Three banks of 32 original voices, **Factory ROVE Voices**, **2** and **3**, built with `tools/make_dx7_bank.py` and `tools/make_dx7_extra.py` (96 voices in all: keys, mallets and bells, plucks, basses, organs, strings and pads, brass and winds, leads, percussion). They are made from the DX7's operator model and named by us; no Yamaha voice or bank data is bundled. `dx7_presets/Giorgio Robino` is a separate third-party collection that was already in the repository and is listed as "Imported".

## Sound engine changes

`dexed_bridge.cc` gained `dexed_edit_voice(handle, 155 bytes)`, which copies a patch in and updates every live voice through the engine's own `update` (so a held note follows an edit, with no all-notes-off), and `dexed_set_op_mask(handle, mask)`. The audio thread only `try_lock`s the pending-voice slot and reads atomics; nothing allocates or blocks there.

## Measured, and what was not

- Tests: `src/apps/dexed/tests.rs` plus the unit tests in `algo.rs` and `voice.rs` (every control path: each of the 215 fields, the envelope handles, the algorithm nodes and grid, operator switches from the three places, compare, store and recall, import and export round trips with checksums, favourites, search, macros, the silent opening and the one-tap HEAR).
- The wiring of every algorithm is decoded from the engine's flag table, not typed in; the carrier counts are checked against the printed DX7 chart.
- Nobody listened to it: levels and balance were checked by measurement (frequency, RMS, release), not by ear.
- Nothing ran on a Rove or a SNAP; CPU on the Cortex-M7 is unmeasured.
- Dexed is not in the SNAP list, so it has no SNAP layout.
- Touch targets: an envelope handle is picked by the nearest one within 40 px of the touch (an 80 px target, not the 48 px minimum per handle in the strict sense, but the graph itself is far larger); buttons and sliders are at least 48 px, checked by `every_widget_is_big_enough_inside_the_picture_and_nothing_overlaps`.
