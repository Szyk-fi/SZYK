# Stop-sound audit

Question (Max): "make sure each app has a way to stop the sounds coming out; some have none and it gets annoying when switching apps."

Method: every app the registry builds (95, the `oc` module is excluded as in `rt_audit`) was driven through the real runtime wrapper (`app_runtime::LazyApp` and its audio processor) in the offline harness `src/stop_audit.rs`: opened, a note held on the keyboard and pads for 120 blocks, released, left, then rendered for about 7 s with `background_tick` running as the shell does. `STOP_AUDIT_PRINT=1 cargo test --release --bin portamax-sim print_the_audit_table -- --nocapture` reprints the table below.

## Findings

* **57 of 95 apps had no stop control at all.** Their F3 key showed a dash (no `running()` and no transport verb), or a verb that is not a stop (ARP, BYPASS, ENABLE, RECORD, NEW, CONNECT). Only 38 had a real STOP / PAUSE (a `running()` transport or a STOP verb). Nothing stopped the others except stopping to play them.
* **Leaving an app never silenced it.** `LazyApp` kept the app's DSP awake for 5 s after the last input, forever while `running()` is true, and forever while the app says `needs_background_audio()`. About 50 apps use that hook for "still sounding" (tails, active voices, playing loops, a held arpeggio) and not only for "routed", so a drone, a loop, a sequencer or an effect fed from the hardware input went on sounding after you left.
* In the harness only 18 apps make sound from one held note; of them, **3 kept sounding 7 s after being left** (Anemone, Neural Amp, Pedalboard: self-running generator or live-input effects). The harness cannot start every sequencer or loop, so this undercounts what you hear on the device; the structural causes above apply to every app.
* Sound that outlives the screen is not a bug when it is a patch (a cable out, an effect with its input set, a note or modulation route) or a pad-locked instrument. The old runtime could not tell the two apart.

## Design (one mechanism for every app, none per app)

| Piece | What it does |
|---|---|
| `App::stop_sound()` | The one entry. Implemented by the runtime wrapper for every registered app, so a new app gets it with no code. |
| Wrapper default | Stops the transport (`running()` then `toggle_running()`), calls the app's optional `App::silence()`, releases every held key, pad and gate with one empty `tick`, then mutes the app's output with a 20 ms linear ramp on the audio thread (atomics only, no lock or allocation) and puts its DSP to sleep, patched or not. |
| `App::silence()` | Optional override for state the wrapper cannot reach. Default no-op. No app needed one in the audit: the output mute covers drones, loops, tails and live-input effects. |
| Wake | A stopped app sounds again when it is touched (pad, key, knob, D-pad, screen, transport key). After STOP or PANIC, merely opening it does not wake it; after a leave it does. |
| STOP (this app) | Hold the fourth key (MIXER) for 0.5 s in any app. Toast `STOPPED: <APP>`. |
| PANIC | Hold MIXER for 1.5 s in an app, or at once on Home, the Mixer and Settings; or Settings, Controls, PANIC. Every app stops, patched or not, and the shared clock stops. Toast `PANIC: ALL SOUND STOPPED`. The Mixer has no effects of its own (the effects are apps), so PANIC reaches every tail. |
| Stop on leave | Settings, Controls, Stop Sound On Leave (default on). 60 ms after you leave an app it fades out and sleeps, unless it is pinned, pad-locked, has an audio cable out, is an effect with its input set, is read by a cable, has a note or modulation route, plays the grid or is armed in the Studio. Opening the Mixer or Settings from an app does not count as leaving; it stops when they are left. The shared clock is not touched, so followers keep their time. |
| Keep playing pin | Settings, Controls, Keep Playing In Background: left / right picks an app, press pins it. Saved in `saves/sound.json` with the stop-on-leave choice. |
| Hint row | Every app's hint line gets ` . HOLD MIXER STOPS` where it fits in 80 characters. |

## Menu STOP rows (added 2026-11-07)

The design above says why there is no STOP row in every app's menu. Where the menu is a list with room at the end, one is now added without
touching any control id: the app lists a **Stop Sound** row (value `Press`); pressing or turning it calls `app::request_stop()` from its `tick`,
and the runtime wrapper (`app_runtime::LazyApp::tick`) takes the request right after the tick and runs the same path as the MIXER hold
(`silence_app(true)`, toast `STOPPED: <APP>`). The app needs no handle on the runtime; the request is a thread-local flag only the UI thread sets and reads.
Test: `app_runtime::stop_fade_tests::a_stop_row_request_stops_the_app_like_the_mixer_hold`.

* **Trellis** has 64 controls whose ids are fixed by saved patches, the stick and hand routes and the modulation inputs. It got a separate menu-order layer
  (`MENU_ORDER`, display position to control id): Chords To, Play To, Bass To and Stop Sound first, then every other control in id order. The menu walks and
  edits by id through that table; `instrument_settings`, `adjust_setting`, the Controls pads and the saved parameters still use the ids.
* **Group and leaf menus** (rows are a `Row::Group(g)` / `Row::Leaf(selection)` tree rebuilt each frame): a `Row::Stop` is the last row, after the last
  group, so no leaf and no group moves. It is left out of the controller map (`controller_entries`). Done for: Clouds, Warps, Nebula, Prism, Singularity,
  Umbra, Anemone, Natural Gate, Pam's Workout, Starlab, Turing Machine, and the shelved Rainmaker and Voltage.

### Skipped, with the reason

The groups are by the kind of menu each app has (read from its source and its manifest), not from opening all 95 one by one; an app listed in a group may turn out to have room for a row and can be moved out of it.

| Apps | Reason |
|---|---|
| Studio, Analog Drums, Loom, Chop, Slicer, Sorter, Looper, Orca, Norns, Atlas, Retro, O&C, Rev2, Hydra, Dexed, Braids, Elements, June-60, Pedalboard, Neural Amp, Wisp, Mouth Drums, Tinkertone, Theremin, Keyboard, Chordsmith, Constellation, Scope, Tuner, Vocoder, Face, Gesture, Color Motion, Dream, Crowd, Frames | Custom boards or own screens (pads, grids, lanes, sliders, pointer maps, camera): the menu is not a flat list the app walks by row index, or the list is also the touch surface. A row needs per-app UI work, not a one-line row. They keep MIXER hold and, where they have it, their own PLAY / STOP. Studio has STOP ALL on its board. |
| Sample Hunter, Grid, Arc, Arc Knobs | Another agent is rebuilding these menus (Slint panels in progress); not touched. |
| Beads | Group/leaf, but its row table has no `display_rows` of the shape the others share (rows are built inline), so the mechanical change did not apply. Not done by hand in this pass. |
| Plaits | Group/leaf with a third row kind (`ModSlot`, the modulators' own sub-groups) and a firmware row set; the row needs its own handling of the expand state. |
| Marbles, Rings, Tides, Tides 1, Stages, Peaks, Streams, Yarns, Veils, Shades, Shelves, Blades, Blinds, Ears, Cards, Chance, Kinks, Links, Ripples, Swarm, Ledger, Master | Module-derived apps whose menu rows are the module's own parameter list; the row index is what controller maps and patch settings address, so a row would need the same display-order layer Trellis got. Each is a one-off; none done yet. |
| CV Out, CV Tools, ADSR, Scale Snap, Tempo | They output control voltage or clock; a STOP row would zero what other apps read. The MIXER hold does the same on purpose. |
| Mixer, Settings, Controller, Files, Projects, Samples, Now Playing, Radio, Memories, MIDI Learn, ARP, Pads | System, library or browser screens (no sound of their own, or a transport of their own); PANIC is on them directly. |

Why the gesture is not F3: F3 is already each app's own verb (ARP, BYPASS, RECORD, PLAY/STOP). Why there is no STOP row inside each app's menu: the apps have 94 different menu systems (play-kit columns, ParamLists, custom boards) that handle their own D-pad rows by index; the runtime wrapper cannot add a row without shifting every index, and an app-by-app row would be 94 one-offs, which this design avoids. The control is on the hardware key every app shares, in the hint row, and in Settings.

## Tests (`src/stop_audit.rs`, `app_runtime::stop_fade_tests`)

* Every registered app goes silent (exact zero, finite) after `stop_sound()`, comes back when touched, and stays silent when re-opened without touching it.
* PANIC silences every app at once, focused or not.
* Leaving an unpatched app silences it; the only apps allowed to keep sounding are system apps and effects with an input set.
* Leaving for the Mixer does not stop the app until the Mixer is left.
* A patched source, a pinned app and the off setting are not stopped by leaving; STOP and PANIC still stop them.
* The fade is a click-free ramp (no step bigger than one ramp increment) and the audio path makes no allocator call.

## Per-app table

`Sounded` is the peak with a note held. `Left, before` and `Left, now` are the peak about 7 s / 3 s after leaving the app (old behaviour: stop on leave off). `Stop control before` is the F3 verb (`-` = none). `Why it stays` lists the patch reasons that keep an app playing when left.

| App | Stop control before | Sounded | Left, before | Left, now | Why it stays | Fix |
|---|---|---|---|---|---|---|
| ADSR | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Anemone | transport | 0.00 | 0.002 | 0.000 | - | same, plus its own transport verb |
| Arc | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Arc Knobs | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| ARP | transport | 0.22 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Atlas | none | 0.15 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Beads | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Blades | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Blinds | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Braids | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Cards | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Chance | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Chop | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Chordsmith | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Clouds | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Color Motion | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Constellation | transport | 0.04 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Controller | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Crowd | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| CV Out | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| CV Tools | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Dexed | none | 0.21 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Dream | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Ears | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Elements | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Face | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Field | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Files | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Frames | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Gesture | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Grid | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Hydra | none | 0.15 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| June-60 | none | 0.54 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Keyboard | transport | 0.10 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Kinks | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Ledger | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Links | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Loom | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Looper | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Marbles | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Master | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Memories | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| MIDI Learn | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Mixer | none | 0.00 | 0.000 | 0.000 | system app | MIXER-key hold STOP + stop on leave |
| Mouth Drums | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Natural Gate | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Nebula | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Neural Amp | none | 0.18 | 0.165 | 0.199 | effect with an input set | MIXER-key hold STOP + stop on leave |
| Norns | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Now Playing | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Orbit | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Orca | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Pads | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Pam's Workout | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Peaks | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Pedalboard | none | 0.97 | 0.934 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Plaits | transport | 0.43 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Projects | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Radio | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Retro | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Rev2 | transport | 0.23 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Rings | none | 0.02 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Ripples | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Sample Hunter | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Samples | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Scale Snap | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Scope | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Settings | none | 0.00 | 0.000 | 0.000 | system app | MIXER-key hold STOP + stop on leave |
| Shades | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Shelves | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Singularity | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Slicer | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Sorter | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| SoundFont | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Stages | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Starlab | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Streams | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Studio | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Swarm | transport | 0.02 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Tempo | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Theremin | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Tides | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Tides 1 | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Tinkertone | transport | 0.01 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Trellis | none | 0.43 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Tuner | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Turing Machine | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Umbra | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Vector Filter | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Veils | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Vistas | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
| Vocoder | none | 0.03 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Warps | none | 0.00 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Wisp | none | 0.14 | 0.000 | 0.000 | - | MIXER-key hold STOP + stop on leave |
| Yarns | transport | 0.00 | 0.000 | 0.000 | - | same, plus its own transport verb |
