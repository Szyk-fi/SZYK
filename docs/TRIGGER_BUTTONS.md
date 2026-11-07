# TRIGGER / GATE buttons

An envelope, a function generator or a drum or voice module has a Gate or Trig jack on the modulation bus and, on
the device, nothing to press: to hear it you had to patch another app into the jack. Every such app now has a
**TRIGGER or GATE button** on the screen. Code: `src/trigger_buttons.rs` (the table, the button's state, the tests)
and the F-key block of `examples/slint_home_live.rs`.

## What it is

* **Where.** On a free F key of the bottom bar (each key is 200 x 48 px, so it is far over the 36 px touch minimum and
  it can never sit on top of another control). **F3** when the app has no transport action (its F3 reads a dash), else
  **F2** when the app has no pad-layer / MIDI-ARM action. The key is also the hardware key: F3 / F2 on a keyboard, a
  controller or a Push 2 top-row button press it. The bar shows the label (`GATE`, `TRIG`, `CLOCK`, `SAMPLE`, `KICK`) and
  lights it while the gate is up.
* **Hold = gate high, tap = trigger.** The gate is up for as long as the key is held. A tap is stretched to 60 ms
  (`MIN_HIGH`) because every jack is read once per audio block (about 10 ms): a shorter pulse would be missed. A key
  press that has no release to follow (a keyboard F key) is a 60 ms trigger.
* **It fires the real engine.** The button holds a `ModCable` on the app's own input jack ("ADSR: Gate"), the same
  kind of cable a patch or another app's output holds, and writes 1.0 into it while the gate is up (every UI tick, so
  the jack counts as patched) and 0.0 when it falls. The engine reads it through the same `GateJack` as an external
  source. Nothing is drawn that the engine did not receive. Patch cables on the same jack add to it as usual. Leaving
  the app (or opening another) lets go of the cable.
* **More than one jack.** Peaks has two processors: its TRIG fires Trig A and Trig B together (both outputs).
  Chance fires both clock inputs.

## Apps with a button (31)

| App | Button | Jack(s) | Notes |
|---|---|---|---|
| ADSR | GATE | `ADSR: Gate` | hold = sustain at the Sustain dial, release on lift; a tap = a short envelope. (PAD 1 still gates it too.) |
| Peaks | TRIG | `Peaks: Trig A`, `Peaks: Trig B` | both processors, whatever function each has |
| Stages | TRIG | `Stages: Trig` | the gate input of segment 1 |
| Tides | TRIG | `Tides: Trig` | |
| Tides 1 | TRIG | `Tides 1: Trig` | |
| Kinks | TRIG | `Kinks: Trig` | |
| Chance | CLOCK | `Chance: Clock 1`, `Chance: Clock 2` | the probabilistic splitter (Branches-like): one clock into both channels |
| Scale Snap | SAMPLE | `Scale Snap: Sample` | the quantiser's sample gate |
| Analog Drums | KICK | `Analog Drums: BD Trig` | the bass drum (the other 15 voices have pads) |
| Atlas, Wisp, Braids, Chop, Clouds, Constellation, Dexed, Dream, Elements, Hydra, June-60, Orbit, Plaits, Rev2, Rings, Slicer, SoundFont, Starlab, Swarm, Tinkertone, Trellis, Vistas | TRIG | `<App>: Trig` | voice modules: the Trig jack strikes the voice |
| Theremin | GATE | `Theremin: Trig` | a gate: the voice is on while held |

An app gets the button only if a F key is free (rule above). `trigger_buttons::slot` decides it every frame from the app's
own transport action, pad mode and MIDI-ARM state; an app that uses F2 and F3 for something else has none (see below).

## Tests

* `trigger_buttons::tests::every_listed_port_is_a_real_gate_or_trigger_input_of_that_app`: every port in the table is a
  `mod_inputs` entry of that app's manifest, one button per app, labels fit a key.
* `trigger_buttons::tests::a_tap_is_stretched_to_the_minimum_and_a_hold_follows_the_finger`: hold, tap, key tap, letting go.
* `trigger_buttons::tests::pressing_the_button_drives_the_real_engine_of_every_app_that_has_one`: each app is built on a
  fresh modulation bus, listened to for 30 blocks untouched, then the button is held and the same app is run for 60
  blocks: the audio peak (or one of the app's own modulation outputs) must rise. `PORTAMAX_TRIGGER_ONLY=<App name>`
  runs one.
* Display: `PORTAMAX_VERIFY=trigger_button` presses the F3 key of ADSR on the real window (touch down / up), checks the
  jack, the label and the lit state, and writes `trigger-adsr-*.png`.

## Audited and not given a button

An app listed here either has no gate or trigger INPUT, or its triggers are not envelope or voice triggers.

| App | Why |
|---|---|
| Streams, Ears | envelope followers driven by the audio they hear: no gate jack. Patch or play any audio source into them. |
| Marbles, Yarns, Arp, Anemone (Bloom), Chordsmith, Ledger, Nebula, Turing Machine, Color Motion, Gesture, Face, Crowd, Tuner (its gates are outputs) | their Gate / Trig ports are OUTPUTS (they make gates for other apps); there is nothing to trigger them with, they run from their own clock. |
| Loom | a sequencer with 16 track triggers and drum triggers, all played from its pads (one button could not name which); its own transport owns F3. |
| Looper | its Button / Undo gates are looper controls (record / overdub), not an envelope; F3 is its transport. |
| Neural Amp | the nine gate jacks are footswitches (boost, delay, bypass, scenes); the screen has them as toggles. |
| Retro | the gate jacks are the game pad (Up, Down, A, B...), played from the pads and D-pad. |
| Vocoder | `Hold` is a freeze toggle, not a trigger. |
| Frames, Shades, Blades, Blinds, Links, Ripples, Shelves, Veils | CV / audio processors without a gate input. |
| An app with both F2 and F3 in use (a transport action AND MIDI ARM / pad mode) | no free key; the voice is played with its pads and keys. The button appears as soon as one frees up. |

## Engine proof and exemptions

`trigger_buttons::tests::pressing_the_button_drives_the_real_engine_of_every_app_that_has_one` renders each app quiet, then with the button held, and requires the audio or a mod output to change. Proven (19): ADSR, Peaks, Chance, Analog Drums, Atlas, Wisp, Braids, Dexed, Elements, Hydra, June-60, Orbit, Plaits, Rev2, Rings, Theremin, Tinkertone, Trellis (Vistas is proven when its test runs alone, but its scape is shared process state, so it is on the exemption list for the full suite). Wired to a real port (checked by `every_listed_port_is_a_real_gate_or_trigger_input_of_that_app`) but showing no change in a bare test build, with the reason in `SILENT_BARE`: Stages and Tides / Tides 1 (free-running by default), Kinks and Scale Snap (nothing patched to the input they gate), Chop, Slicer, SoundFont, Starlab, Constellation, Dream (need loaded content), Clouds and Swarm (need audio input).
