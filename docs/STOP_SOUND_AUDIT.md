# Stop-sound audit

Question (Max): "make sure each app has a way to stop the sounds coming out; some have none and it gets annoying when switching apps."

Method: every app the registry builds (95, the `oc` module is excluded as in `rt_audit`) was driven through the real runtime wrapper (`app_runtime::LazyApp` and its audio processor) in the offline harness `src/stop_audit.rs`: opened, a note held on the keyboard and pads for 120 blocks, released, left, then rendered for about 7 s with `background_tick` running as the shell does. `STOP_AUDIT_PRINT=1 cargo test --release --lib print_the_audit_table -- --nocapture` reprints the table below.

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

## Self-running apps keep playing when left (added 2026-11-07, fix9)

Report: "Constellation and Anemone still stop when I exit the app." The earlier un-latch fix (`LazyApp::update_activity`) only covered sound other apps ask for (notes, cables, effects). The player's own case is different: an app that is playing by itself (Anemone's shapes started with F3, Constellation after PLAY, a sequencer, a loop) and the player goes Home.

**Defaults.** Stop Sound On Leave is on by default and stays on (docs above, `saves/sound.json`); Keep Playing In Background pins nothing by default. What the player expects, and what is implemented: an app that is running by itself keeps playing, in time, until the player stops it (STOP in the app, MIXER hold, PANIC); only what the fingers were holding (keys, pads, gates, a held drag) is let go on leave. An app that is only ever played by hand fades out on leave, as before.

**Root cause.** `LazyApp::leave_blockers` named patches, pins and pad-locks but not "this app is running". 60 ms after the leave `silence_app(false)` muted every other app: the 20 ms mute ramp, `latched` and `enabled = false`, which puts the DSP to sleep. In an audio-thread engine (Anemone's eight shapes, Constellation's chord sequence) that freezes the sequence position, so it is not only quiet but stopped, and it resumes from the same spot on return. Anemone had a second gap: `running()` reports only the focused shape, so unfocused running shapes were not seen at all (after 5 s the DSP slept even without a leave). The 20 ms ramp, `on_exit` and `on_performance_blur` were not at fault: they release held keys only. No app's tick was needed off screen: the engines run on the audio thread; the UI-thread `background_tick` was enough in every registry app that makes sound by itself.

**Fix (one mechanism, no per-app code for most apps).**

* `App::self_running()` (default: `running() == Some(true)`); the wrapper adds the blocker `"playing by itself"` to `leave_blockers`, keeps the DSP awake for it (`update_activity`) and, when that is the only blocker, lets go of what was held with one empty tick (no tick reaches an app off screen, so a held key would stick).
* Overrides where `running()` is not the whole truth: **Anemone** (any of the eight shapes running), **Looper** (playing, overdubbing, multiplying), **Trellis** (performance loop playing or overdubbing).
* STOP (this app), the MIXER hold and PANIC are unchanged: they call `silence_app(true)`, which toggles the transport off, so the app stays silent and does not restart.

**Tests.** `stop_audit::every_app_that_plays_by_itself_keeps_playing_after_it_is_left` (registry-wide, real `LazyApp` and `DeferredProcessor`: start the app's own PLAY, play on screen, leave, render six one-second windows with nothing but `background_tick`; every app that sounded on screen sounds in every window, every self-running app is not stopped and names the blocker, STOP ends each), `stop_audit::constellation_and_anemone_keep_their_clock_after_leaving_and_stop_and_panic_still_silence_them` (a held key down at the leave, four seconds sounding with changing block levels and, for Anemone, new note onsets; then STOP and PANIC silence them for good), `app_runtime::self_running_leave_tests` (a generator keeps sounding and its held key goes up; the same app not started fades out; STOP ends a started one). `STOP_AUDIT_PRINT=1 cargo test --release --lib print_the_background_table -- --nocapture` prints the table below.

### Registry audit: what keeps playing when left, what stops by design

Measured with the offline harness: open, press the app's own PLAY (if it has a transport that is not RECORD / CONNECT / NEW), play 3 s on screen, leave, 6 s later. "Sounds" = the peak is nonzero in every second after the leave; before this fix all of these were silent after the first second.

| Keeps playing when left (started, makes sound in the harness) | Analog Drums, Anemone, Constellation, Dream, Ledger, Mouth Drums, Nebula, Orbit, Orca, Swarm, Tides 1, Tinkertone, Vistas |
|---|---|
| Keeps running when left, silent in the harness (needs a loaded clip, a camera / audio input, a patch or CV output; the clock and transport stay awake) | Chop, Color Motion, Crowd, CV Tools, Face, Gesture, Loom, Marbles, Pam's Workout, Rev2, Stages, Studio, Tempo, Tides, Yarns |
| Has a transport but only sounds while a key is held (a held note is let go on leave, the clock goes on) | ARP, Keyboard, Norns, Plaits |
| Loops: keep playing when a loop plays (Looper, Trellis); fade out when the loop is empty or stopped | Looper, Trellis |
| Stops on leave by design: played by hand, nothing in it runs by itself. Held notes, tails and drones fade out in 20 ms; the patch exceptions above still apply | Atlas, Dexed, Hydra, June-60, Rings, SoundFont, Wisp, Vocoder, Theremin, Pads, Braids, Elements, Clouds, Beads, Plaits voice, Neural Amp (effect with an input set keeps going), Pedalboard, Turing Machine and the CV modules without a transport (their routes keep them awake) and every other app not listed above |
| System apps | Mixer, Settings, Controller, Files, Projects, Samples, Now Playing, Radio: not stopped by a leave |


**Constellation redo (2026-11-17).** The new Constellation (its own engine, `docs/CONSTELLATION.md`) keeps this rule for PLAY and for a pad: either one makes it self-running, so it plays on after you leave, and STOP, PANIC and the MIXER hold end it. A sky raised only by a note that arrives from another app (or by a held key) is *not* self-running: it plays while the app is open and goes quiet on leave, and notes that keep arriving unmute it. Tests: `stop_audit::constellation_*` (three), and the app's own `nothing_sounds_until_it_is_started_and_it_sounds_at_once_after`.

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
