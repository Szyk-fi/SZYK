# Pomplemouse

One app that can be a whole sunset-coloured French-touch rack. Twelve voice models, two at a time, with a shared
arpeggiator, a 16-step pattern sequencer, tape echo, chorus / flanger / phaser, reverb, a tempo-synced "pump", a master
filter sweep, a limiter and eight morphing scenes. The models are inspired by the sound of the instruments in French 79's
setup. Everything (DSP, interface, artwork, presets) was written from scratch for this project; none of it is a copy,
a sample or an emulation of a specific unit, and the names describe character, not products.

Code: `src/apps/pomplemouse/`. Manifest: `apps/pomplemouse/manifest.toml`. Bank: `assets/presets/pomplemouse.json`
(150 presets, made by `tools/gen_pomplemouse.py`).

## The twelve models

Each model has its own 20-control panel page. All are original designs built from the shared parts in `dsp.rs`
(band-limited oscillators, a zero-delay-feedback ladder filter, a state-variable filter, envelopes, Karplus string,
FM operators, a filter-bank vocoder). What each one approximates, honestly:

| Model | Voices | Architecture | What it approximates, and where it stops |
|---|---|---|---|
| LADDER MONO | 1 | three oscillators (triangle, saw, square, pulse), noise, 4-pole ladder filter with drive, one ADSR, glide | the classic fat ladder-filter mono bass and lead. Filter is a clean zero-delay model, not a transistor-level one; there is no analogue drift. |
| CHORUS POLY | 6 | saw + pulse (PWM) + sub, high-pass steps, 24 dB low-pass, ADSR, LFO, two-stage chorus | the warm 80s poly with the wobbling stereo chorus. The chorus is a generic modulated-delay model. |
| PAD POLY | 5 | two oscillators with phase modulation (envelope to freq / width, B to A, B to filter), sync, filter | wide evolving phase-modulated pads. Not a copy of any specific panel. |
| SCREAMER | 1 | two oscillators with ring mode, separate high-pass and low-pass filters each with a peak, a "scream" feedback drive | the raw dual-filter mono with a harsh edge. The scream stage is a soft-clip feedback loop of our own design. |
| CUBE MONO | 1 | saw / pulse / sub, 4-pole filter, gate or envelope amp, LFO with S&H, accent | the small sequenced bass box (acid style squelch). Accent and slide follow the pattern flags. |
| DUO CAT | 2 | two oscillators with interval, detune, hard sync, 12 or 24 dB filter, "fat" stacking | the duophonic lead and bass machine. Duophony is voice-allocated, not a real paraphonic path. |
| ANALOG KEYS | 8 | wave-morph oscillator pairs, digital layer, drive, filter, a motion lane engine | plucky electric keys with moving wave position. The motion lanes are our own sequencer-style modulators. |
| VOCO | 8 | filter-bank vocoder (voice input or built-in speech machine) or a three-formant singer | robot voice and sung vowels. The speech machine is a vowel-sweep generator, not text to speech. |
| POCKET | 8 | four engines: FM, plucked string, small drum, lo-fi sample-style | a tiny toy-like keys / pluck / drum box. The SAMPLE engine is synthesised, not sample playback. |
| BOOM | 8 drum | analog-style drum synthesis (deep round kick, snare, clap, hats, tom, perc, rim) | the "round" long-decay kit family. It is not a circuit model: bridged-T behaviour is approximated with decaying sines and shaped noise. |
| SNAP | 8 drum | the same lanes tuned for a punchier, noisier, harder kit | the "crisp" kit family, with noisier hats and a punchy kick. |
| PIANO | 8 | additive partials with inharmonicity, hammer noise, soundboard, damper and pedal, felt, tremolo | a warm piano, not a sampled one. It is a physical-flavoured additive model: pleasant for chords, not a concert grand. |

TAPE ECHO is not a model but an effect, and it works on every model including the voice input: three playback heads,
wow and flutter, tape-saturated feedback (the loop gain equals the Feedback knob, so it always decays below 1.0),
tone and a drawn reel whose angle follows the real delay time and wow.

## Layers, arp, sequencer, scenes

* **Layers.** SINGLE, STACK (both models on every note) or SPLIT (A below the split point, B above). Each layer has
  its own level and pan. Choosing a drum model on a layer turns the pads into drum lanes when only drums are playing.
* **Arpeggiator.** UP, DOWN, UP/DOWN, RANDOM, AS PLAYED, CHORD; rates 1/4 to 1/32 with triplets, 1 to 4 octaves, gate,
  swing and latch. Scheduling is sample-exact; the tests count the sample of every step.
* **Pattern sequencer.** 16 steps, each with a note, on, accent, slide, tie and ratchet (x1 to x4); rate, length, gate,
  swing, transpose and target layer (A, B or BOTH). Eight drum lanes with accent. When one layer is a drum model the
  melodic steps go to the other layer and the lanes go to the drums.
* **Clock.** The sequencer and arp follow the shared transport (Follow) or run on the app's own clock (Own); the tempo
  chip in the footer changes either.
* **FX chain.** model mix, then chorus / flanger / phaser, tape echo, reverb, pump, sweep, limiter.
* **Pump.** a French-touch sidechain: a smooth duck keyed by the kick lane, a clock division, or both; depth, release
  and curve. It is the effect of a compressor ducking, produced by a gain envelope.
* **Sweep.** one knob: low-pass to the left, high-pass to the right, with resonance.
* **Scenes.** eight snapshots of every parameter. A pad recalls, STORE writes. MORPH glides between the current state
  and a scene over 1 to 8 bars; discrete controls (model, mode) switch at the halfway point and continuous controls
  glide without clicks. Scenes are saved to the app's folder.

## Connections

* Notes in: the pads and MIDI keyboards (manifest `notes_in`). A note-bus output is **not** implemented in this version.
* Audio in: one port, "Voice", read by VOCO and by the tape echo path (Voice In level).
* Audio out: one stereo output (`Pomplemouse`) on the Mixer, with a Mixer level input.
* Mod outputs: Gate, Pitch, Envelope, Pump, Step. Mod inputs: Cutoff, Sweep, Echo Mix, Pump Depth, plus the V/Oct, Trig
  and Level jacks.
* ASSIGN: excluded (`src/assign_menu.rs`). The app reads the stick (bend and wheel), the shoulders (L1 sustain, R1 next
  page) and the pads itself, and every control is already on its own page and in the menu.
* The depth sensors and camera are not used.

## Controls

Top bar: tabs MODELS, PANEL, ARP, SEQ, FX, SCENES; PLAY; BANK (presets). Touch anything, or use the hardware: R1 next
page, knob 1 moves focus (press toggles play), knob 2 edits the focused item (press resets or activates), the stick
click swaps the edit layer between A and B.

## Presets

150 original presets in nine categories: Keys 25, Bass 23, Leads 19, Drums 18, Songs 18 (full scenes with pattern, arp
and FX), Arps 14, Textures 13, Pads 11, Voices 9. Every model has at least six. They pass the shared acceptance
harness (sound, sane peak, clean tail, unique). Masters are trimmed by the ignored test `trim_the_levels`.

## The wide canvas (default layout)

Pomplemouse is on the side-scrolling canvas (`docs/WIDE_CANVAS.md`): eleven panels of 704 px. PLAY / STOP, tempo - / window / +, PRESETS and the layer line stay put at the top of every panel.

| Panel | What is on it |
|---|---|
| MODELS | the A / B layer keys (the key picks the layer the model keys below work on), LAYERS and SPLIT, the twelve model keys (A / B marks which layer wears it), the two levels and pans, OCT, MASTER, PANIC |
| A / B | a live picture of the voice (filter curve, scope, keys, formants, engine, drum rings, by model) over all the controls of that layer's model, five to a row (up to twenty) |
| ARP | the keyboard with held keys and the note the arp is playing, the seven arp controls, the staircase of what it played |
| SEQ | ON, RATE, LEN, SWING, TARGET, TRANS, GATE, the sixteen steps (tap to select, tap the selected one to switch it), the ten step keys (NOTE, OCT, ON, ACC, SLIDE, TIE, RATCH, CLEAR) and a line saying what the step is |
| DRUMS / DRUMS 2 | four drum lanes each of sixteen cells, the accent row on both, and the sequencer controls for that side |
| ECHO / SPACE / MASTER | the tape echo (reels, loop, heads), the modulation and the room, the pump curve, the sweep and the limiter; each with all its controls |
| SCENES | the eight scene slots (tap to recall), STORE, MORPH time |

Every control of the app is on a slider (>= 48 px both ways) or a button. A finger held still on a slider drops into fine adjust (`ui_kit::fine`), a double tap puts a slider back to its default (the model's own default for a voice control). **R1** hops to the next panel, the D-pad walks the controls of the panel and hops when it runs off the end; the pads, the knobs and the transport keys work as before. The last four rows of the settings are the pan rows; the row before them, **Layout**, switches to the **Classic** 800 x 480 picture (MODELS, PANEL, ARP, SEQ, FX, SCENES, `src/apps/pomplemouse/ui.rs`), which is kept as it was.

Code: `src/apps/pomplemouse/wide.rs` (the panels as one list of widgets, drawn and hit-tested from the same list; the buttons carry the classic picture's own `Hit`, so the touch logic is shared), `src/ui_kit/wide_kit.rs`, the hooks in `mod.rs`. Tests: `src/apps/pomplemouse/wide_tests.rs` (every control on a panel for every model on both layers, the touch map passes the audit for six pairs of models, every panel paints and differs, a finger sets every slider, the buttons, steps, lanes and accent row, double tap, R1 / D-pad / Layout and its save, the sound is bit-exact while painting). Pictures: `POMPLE_PICS=<dir> cargo test --release --lib pomplemouse::wide_tests::pictures`. The step cells are 44 px wide and the lane cells 39 x 45 px: smaller than the 48 px rule, because sixteen steps must share 704 px (the classic cells were 46 x 100 and 42 x 36).

## Limits (honest)

* Nothing has been heard by ear by the author; the tests measure pitch, aliasing, filter response, timing and level.
* Hardware untested.
* The models are character approximations, not circuit emulations. The vocoder and the speech machine are simple.
* The piano is additive, and the sample-style POCKET engine has no real samples.
* No note-bus output, no depth-sensor or camera control.
