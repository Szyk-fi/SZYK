# ASSIGN: give the stick (and the other surfaces) their targets, in every app

The joystick, the two depth sensors, the mod wheel, aftertouch and pad pressure used to push a fixed pair of controls
per app. The **ASSIGN sheet** lets you decide, per app, which control each of them moves, by how much, with which curve,
and whether it springs back or stays where you leave it. It is reachable in every app that has something to push; the
choices are saved per app.

Code: `src/assign.rs` (the model and the engine, shared by everything), `src/assign_menu.rs` (the generic path for apps
that are not built on the play kit), `src/play_kit.rs` and `src/apps/plaits_play.rs` (the two apps that own a router),
`examples/slint_common/assign_sheet.slint` (the sheet), `examples/slint_home_live.rs` (`AssignUi`, `assign_pre`,
`assign_post`). The play view itself is described in [PLAY_KIT.md](PLAY_KIT.md); the sheet is the same sources and the
same "push away from the knob, return exactly" rule, made editable.

## Opening it

| How | What |
|---|---|
| Touch: the **ASSIGN** chip in the title bar | Opens (and closes) the sheet. The chip is on every app that has a sheet; it is the whole 40 px height of the bar to touch |
| Hardware: **hold L1 and click the stick** | Opens the sheet. The click is swallowed, so it does not also keep the sound |
| **CLOSE** (touch), **R1** or **encoder 1 press** from the source list | Closes it |

An app that reads the stick itself has no sheet (the chip is not shown, and the gesture says why in the toast). See the
inventory below.

## The sheet

Left: the eight **sources**, each with its live position and a one-line summary of what it moves. Right: the targets of
the selected source (up to three), each a card:

* **Target** (tap): opens the **picker**, a scrolling list of every parameter of the app with its live value and bar. A
  choice or a switch is listed but greyed and refuses ("CHOICE"): nothing can push a stepped control.
* **LEARN**: the sheet steps aside to a slim bar; turn or touch the parameter you want (turn its dial, tap its pad on the
  Controls layer, or move the menu cursor onto its row) and the source takes it. **CANCEL** (or R1) gives up.
* **REMOVE**: drops this target. Anything it was pushing goes back exactly.
* **Amount**, -100 to +100 %: tap the bar, or the - and + buttons (5 % steps). A negative amount inverts.
* **CURVE**: linear, expo or soft (the shape keeps the sign).
* **SPRING / LATCH**: spring returns to the knob setting when the source returns to rest; latch keeps where it was left
  and the knob continues from there (Plaits renders its surfaces in the DSP and only springs).

Below: **RESET TO APP DEFAULTS** (the app's own routing back, and the saved file removed), **CLEAR THIS SOURCE** and
**CLEAR ALL**. Clearing puts every control back on its own setting exactly.

In the simulator there is no stick or wheel on the sheet's own screen, so **dragging the meter** at the top of the right
side drives the selected source (Stick X/Y, hands, mod wheel, aftertouch; a tap on Stick click's meter clicks it). The
target's bar and value move live. Pad pressure is only driven by leaning on a pad.

### Hardware keys while the sheet is open

The sheet takes the navigation keys; the stick, hands and wheels keep driving the sources.

| Where | Keys |
|---|---|
| Source list | up/down (or encoder 1): choose a source; right (or encoder 2): go to its targets; encoder 1 press or R1: close |
| Target cards | up/down: choose a target (the last row is ADD); left/right or encoder 2 turn: amount -/+ 5 %; encoder 2 press: open the picker; encoder 1 press: Learn; L1 + encoder 2 turn: cycle the curve; L1 + encoder 2 press: spring / latch; encoder 1 turn: next source; R1: back to the list |
| Picker | up/down or encoder 2 turn: choose a parameter; encoder 2 press: take it; R1 or encoder 1 press: cancel |
| Learn bar | turn or touch the parameter; R1 cancels |

The hint line says the same, for the focus you are on.

## The sources

| Source | Reads | Default (unchanged from the play kit) |
|---|---|---|
| Stick X, Stick Y | the stick, signed (-1 to +1) | the app's two routed controls, +-50 % |
| Stick click | the click | keeps the pushed sound; with targets it toggles them instead |
| Left hand, Right hand | the depth sensors, 0 to 1 | +60 % |
| Mod wheel, Aftertouch | a MIDI keyboard | follow Stick Y and Stick X until set on the sheet, so a keyboard behaves as before |
| Pad pressure | the pad you are leaning on | +60 % |

A source with several targets pushes them all, each with its own amount; two sources on one control add up. The push is
always an **offset over the knob**: turning the knob moves the base, letting go returns exactly to it (bit for bit; for
an app reached through its menu, by undoing the clicks one for one). **A stepped control is never pushed**, by any
source, on any path.

## Where it is saved

`saves/<app>/routes.json`, per app. The file keeps the keys the play kit always wrote (`stick_x`, `stick_y`, `hand_l`,
`hand_r`, `pressure`, as control indexes), so an old file still loads and an old build still reads a new one, and adds
an `assign` block with the full table:

```json
{
  "stick_x": 2,
  "assign": { "sources": { "stick_x": { "slots": [
      { "target": "Tone color", "index": 2, "amount": 50.0, "curve": "linear", "mode": "spring" } ] } } }
}
```

Targets are found again **by label** if the app's control list has moved; one that no longer exists is kept (greyed,
marked `?`) and pushes nothing.

## How every app is covered

* **Play kit apps** (54 here): the kit's own router is the engine. The app
  needs no code; its dials are the targets.
* **Plaits** has its own expression settings (`ExprSettings`, rendered in the DSP). The sheet edits them through the same
  table; with the defaults it sounds exactly as before (a test compares the rendered offsets with the old routing).
  Plaits has two targets per surface and no latch.
* **Menu apps** (the generic path, `assign_menu::GenericAssign`, wired once in `LazyApp`): the settings of the app's
  menu are the targets. A continuous row is pushed by clicking it the way an encoder would (`adjust_setting` when the app
  has it, the menu's own edit otherwise), closed-loop on the row's shown position, so it needs nothing from the app. A
  row that is a toggle or a pick is a choice and refused. While something is assigned to a stick or hand the app is
  handed the play surface (the stick stops moving the menu cursor; the D-pad still does).
* **Utilities and apps that play the stick themselves** are excluded (below); the registry test keeps the list honest in
  both directions.

## Inventory (this checkout: 103 app manifests)

| Path | Count | Apps |
|---|---|---|
| Play kit | 54 | bloom, atlas, beads, blades, blinds, braids, clouds, constellation, cv_tools, dexed, dream, ears, elements, field, frames, hydra, june60, kinks, ledger, links, marbles, master, memories, natural_gate, nebula, orbit, pams, peaks, radio, rings, ripples, sample_hunter, scope, shades, shelves, singularity, soundfont, stages, starlab, streams, swarm, sylph, tessera, tides, tides1, tinkertone, trellis, turing_machine, black_hole, vector_filter, veils, vistas, warps, yarns |
| Own router (Plaits) | 1 | plaits |
| Generic menu path | 15 | adsr, chance, chop, chordsmith, color_motion, crowd, face, gesture, mixer, mouth_drums, retro, scale_snap, settings, sorter, tempo |
| Excluded | 32 | see below |

Excluded apps (`assign_menu::EXCLUDED`; a test fails if an app is neither routed nor listed here, if a listed app can
in fact be routed, or if a reason is empty):

| Why | Apps |
|---|---|
| Utility: nothing continuous to push | cards, controller, cv_out, files, midi_learn, norns, now_playing, pads, projects, samples |
| Reads the stick, hands and shoulders itself | acidlab, amp_neural, analog_drums, arc, arc_knobs, arp, bebot, emcee, grid, keyboard, loom, looper, oc, orca, pedalboard, prophet, slicer, studio, theremin, tuner, vocoder |
| Play surface with its own panel and no play-kit column yet | rhodes |

These keep their own gestures; a second route would fight them. Giving one of them a sheet means moving its stick code
onto the play kit first.

## Tests

`cargo test --release --bin portamax-sim -- assign:: assign_menu apps::plaits_play play_kit:: registry::runtime`:
routing math (amount, inversion, curves, several targets, two sources on one control), spring and latch, a stepped
control never pushed, clearing restores the base exactly, the default table pushing exactly what the play kit always
pushed, learn (a turn, a touch, a menu cursor move, its own push not mistaken for a touch), the JSON round trip and an
old file, label re-finding, stale slots, the generic path on a fake menu app, and
`every_installed_app_is_routed_or_documented_as_excluded` (builds every app: routed or listed, a menu app never pushes
a choice, a pushed row comes back to the value it showed).

`PORTAMAX_VERIFY=assign_sheet cargo run --release --example slint_home_live -- --render-display DIR` drives the sheet
through real pointer events in Plaits, Orbit, ADSR and Chordsmith (chip, row, picker, amount, meter drag, Learn and its
banner, clear, reset, close) and writes `assign-*.png` at 800x480.

## Not done, and caveats

* Nothing was heard by ear, and none of it ran on hardware. The pushes are measured against the offsets the play kit
  always produced; how a given row sounds under the stick is not judged.
* The sheet is a Slint shell sheet (the simulator and the Slint device build). The framebuffer `os.rs` shell has no sheet.
* **Moments** (the pad layer that stores whole sounds) keep their own format; the assignments are not stored in a moment.
* The generic path ticks the app while it steps a row; an app that advances a transport on every tick sees a few extra
  ticks during a push (the same cost the defaults walk accepts).
* The apps that read the stick themselves are not routable (above).
