# Colossus: a dual-layer, ribbon-controlled analog polysynth

Colossus is a model of the design of a 1977 eight-voice polysynth that gave every voice two independent layers, a
touch ribbon for pitch glissando, and key pressure that worked on each key separately. (That sentence is the one place
this project names the instrument's design as its source, as a matter of fact; there is no code, sample, artwork,
logo, panel graphic or name from the original maker here.) Every line of DSP, every picture and every sound in this
app was written from scratch for ROVE.

**How close is it?** Measured against published specifications and against the properties of the circuits those
specifications describe (filter slopes, envelope stages, how pressure and the ribbon act), **not against a real unit**.
Nothing here has been heard by ear, on the device or next to the original, and the hardware is untested. The tests
check the behaviour that can be checked by measurement (below); how it *sounds* next to the real thing is not
claimed. Section 4 lists what is modelled and what is only approximated.

## 1. Playing it

* **Pads (KEYS layer, F2 changes layer).** Sixteen chromatic notes from C3, shifted by the Octave control. A pad's
  first press sets the velocity; pressing harder afterwards is key pressure. The simulator reports a fixed pressure for a
  plain press, so it counts as no pressure; on the device's pressure-sensitive pads, leaning in is polyphonic aftertouch.
* **MIDI keyboard and other apps' notes** play eight voices with their velocity, and channel aftertouch acts on all keys.
* **Stick.** X is the bend lever (range set on GLOBAL); Y up pushes the brilliance. **Hands (depth sensors).** Left is
  vibrato, right is brilliance. **Mod wheel** is vibrato. **Pitch bend** from MIDI is the bend lever.
* **Ribbon** along the foot of every view. Touch it and slide: the *first touch is the reference* (landing anywhere
  does not jump), moving away bends the pitch up to the span, and lifting the finger glides back. The mode chooses
  whether it bends the pitch, sweeps the filter, or both. Glide sets how smoothly it follows.
* **Voice keys (PLAY view).** Eight one-button instruments per layer (brass, strings, piano, organ, bass, clav, choir,
  sweep). Pressing a key sets the layer; pressing it again steps to its second variant. They are original patches.
* **Hero dials.** K1/K2 (or MIDI encoders) turn the pair of controls marked `1` and `2` on the picture; K1 press goes to
  the next pair, K2 press resets. L1 plus the stick sets a dial directly. D-pad up/down changes the page on a layer
  view. R1 changes view (it does not open a menu: every control is on the picture).
* **Touch.** Drag a fader or the ribbon; double-tap a fader or knob to reset it. Every touch target is at least 36 px.

## 2. The four views

| View | What it shows |
|---|---|
| PLAY | Both layers side by side: voice keys, feet, a window with the live filter response and amplifier envelope, and nine faders each (saw, pulse, ring, high-pass, low-pass, resonance, attack, sustain, release). In the middle: the voice lamps' notes, level meters, layer levels, the layer balance, master, ensemble mix and the bend strip. |
| LAYER I / LAYER II | Four pages each. **OSC**: the live waveform, saw, pulse, width, PWM, sub, noise, sine, fine, the ring modulator and its envelope, feet. **FILTER**: the response curve of the high-pass and low-pass in series, with a ghost where the filter envelope has it right now. **ENV**: both multi-stage envelopes on a logarithmic time axis with the live voice riding them. **TOUCH**: the LFO with its delay, velocity and key-pressure mappings with the live key pressure, pan and level. |
| GLOBAL | The ensemble (three tap LFOs), the split keyboard with held keys, master, balance, brilliance, resonance, bend range, ribbon span and glide, ensemble mix/rate/depth, drift, and the layer, ribbon and octave choices. |

## 3. The signal path (per voice, per layer)

```
VCO: saw (PolyBLEP) + pulse (width, PWM from the LFO) + sub (a square an octave down) + noise
  -> ring modulator (its own oscillator at a ratio of the note, its own attack/decay envelope; the top of Decay is HOLD)
  -> high-pass, 12 dB/oct, resonance, voltage-controlled
  -> low-pass, 12 dB/oct, resonance, voltage-controlled (key tracking, envelope, LFO, velocity, pressure, brilliance)
  -> + sine (after the filters)
  -> VCA (soft saturation) -> level, pan -> layer balance
-> sum of eight voices -> stereo ensemble -> master -> soft limiter
```

Each layer has its own VCF envelope and VCA envelope (initial level, attack level, attack time, decay time, sustain
level, release time), its own sine LFO with a delay that fades the modulation in (to pitch, filter and pulse width),
its own velocity and key-pressure sensitivity (level, brightness, pitch), feet (16', 8', 4', 2') and fine tune. In
LAYER mode a key plays both layers; in SPLIT mode keys below the split point play layer I and the rest layer II.

## 4. Modelled and approximated

**Modelled** (implemented and checked by tests):

* Eight voices, two layers each, with voice stealing (an idle voice, then the oldest released, then the oldest held),
  and a re-struck ringing note re-uses its voice and carries its envelope on, so there is no click.
* Two 12 dB/oct state-variable filters in series (high-pass then low-pass), resonance, key tracking, envelope,
  velocity and pressure control of cutoff. The slopes are measured in the tests.
* Multi-stage envelopes with an attack that bends the way a capacitor charged toward a higher rail does, and
  exponential decay and release.
* Per-layer ring modulator with its own envelope; sine LFO with delay; pulse width modulation; sub oscillator; noise.
* Polyphonic key pressure (per key, not global) to level, brightness and pitch; velocity to level and brightness.
* Ribbon with first-touch reference and glide; bend lever; brilliance; stereo ensemble; layer balance, layer and split.
* Analog behaviour: per-voice tuning scatter and slow drift (a random walk), cutoff and gain tolerance, soft
  saturation in the filter states and the VCA, a soft output limiter. Scaled by the Drift control (0 is a perfectly
  matched instrument).

**Approximated** (a plausible digital stand-in, not a circuit model and not measured against a unit):

* The filters are digital state-variable filters with tanh-style state limiting, not a simulation of the original
  components, so their resonance and overdrive character is an interpretation.
* The brilliance and resonance panel controls are modelled as a tone offset (in octaves) and an added resonance. The
  real instrument's panel tone circuit is not reproduced.
* The ensemble is a three-tap modulated delay with a bucket-brigade-style roll-off. It is not a model of the original's
  chorus board.
* Envelope times and ranges are chosen for usefulness; the original's exact times were not measured.
* The sine oscillator sits after the filters, and the ring modulator acts on the oscillator mix; where the original
  places these was approximated from published block diagrams.
* The original's per-key pressure sensing and its feel are not reproduced: here pressure comes from pad pressure, MIDI
  channel aftertouch or the test rig.
* Drift, scatter and tolerance amounts are artistic, not taken from a real unit.

## 5. Controls

Every parameter is a normalised control with a label, so the shell's lists, preset sheet, MIDI mapping and Moments see
all 95: forty per layer (`I ...` and `II ...`) and fifteen shared (Master, Layer Mix, Layer Mode, Split Point,
Brilliance, Resonance, Bend Range, Ribbon Mode, Ribbon Span, Ribbon Glide, Chorus Mix/Rate/Depth, Drift, Octave). The
first sixteen are the Controls layer's pads: both low-pass cutoffs, brilliance, the layer balance, both resonances,
chorus mix, master, both high-pass cutoffs, both levels, layer I attack and release, ribbon span and drift.

ASSIGN (the shared stick/hand routing sheet) is **not offered**: Colossus uses the stick, the hands, the wheel and
the pad pressure for its own bend, brilliance and vibrato (`assign_menu::EXCLUDED`).

## 6. Patch bay and audio

* Audio: a stereo output, mono mixdown on the audio bus, and a channel on the Mixer ("Colossus").
* Note input: from the pads, a MIDI keyboard and any app's note output (the manifest has `notes_in`). Colossus does not
  send notes.
* Mod inputs: `V/Oct` (adds to every note), `Trig` (a gate plays the last key), `Level`, `I Cutoff`, `II Cutoff`,
  `Brilliance`, `Layer Mix`, `Chorus Mix`, `Ribbon` (a position that acts like a finger on the strip) and `Bend`.
* Mod outputs: `LFO I`, `LFO II`, `Filter Env` and `Amp Env` (the newest voice), and `Ribbon` (how far it is bent).

## 7. Presets

`assets/presets/colossus.json` holds 134 original factory presets in twelve categories: Brass (16), Strings (13), Pads
(13), Keys (12), Leads (11), Bass (11), Organ (9), Effects (9), Soundscapes (8), Noir (14), Neon (9), Menace (9). Noir, Neon and Menace
carry the 80s sci-fi noir and horror-score sounds (slow detuned brass with ribbon dives, rain-soaked pads, a lonely wide lead, sub drones,
ostinato basses and stabs for hammering, minor-second clusters, brass-over-strings layers and a split keyboard); Colossus has no
arpeggiator, so the pulsing basses are short, gated sounds meant to be played as a riff. They are made by
`tools/gen_colossus.py` from plain-unit descriptions (Hz, seconds, percent) and their master level is trimmed by
`cargo test --release --lib calibrate_colossus -- --ignored` so each chord peaks near 0.5. Names and
descriptions are generic; none borrow an artist's, a film's or a product's name. The eight voice keys are in
`assets/colossus/voices.json` (also generated). The presets are settings only; none was auditioned by ear.

The factory bank goes through the shared acceptance harness (`presets::features`): each preset sounds in the 0.25 to
0.9 peak band, rings out cleanly after release, differs from the others in parameters and (within a category) in
measured sound, and the category rules (a bass is dark, a pad attacks slowly, ...) hold.

## 8. Tests

`cargo test --release --lib colossus` runs them (they live in `src/apps/colossus/`):

* **DSP (`dsp.rs`)**: the low-pass and high-pass fall and rise 12 dB per octave; resonance peaks at the cutoff and stays
  bounded; the cutoff follows its coefficient; the envelope's stages, the attack curve and a re-struck envelope; the
  PolyBLEP saw's alias energy; the pulse has no DC; the ensemble is transparent when off and widens a mono signal.
* **Engine (`tests.rs`)**: eight voices, stealing (held and released), re-strike without a click; layers, split and
  balance; feet; low-pass and high-pass; filter and amplifier envelopes; the ring modulator (inert at zero, HOLD);
  velocity; per-key pressure (level, brightness, pitch); the ribbon (pitch with first-touch reference and return,
  filter mode); bend; LFO delay; ensemble; drift; determinism (the same playing is the same sound bit for bit); no
  allocation on the audio thread; no clipping at any master setting; the mod outputs and the audio bus.
* **Panel**: every zone is on screen and at least 36 px; no two faders overlap; every one of the 95 parameters is on
  some view; touching sets a fader, a double tap resets it, choices and tabs work, the ribbon and bend strip hold only
  while touched; every view paints a full frame and the picture follows the sound; pads, MIDI, stick and hands reach
  the synth; settings round-trip through `instance_params` / `restore_params`.
* **Presets (`preset_tests.rs`)**: the bank and the voice keys name only controls that exist; no trade names; the
  harness above; a preset never inherits the one before it.
* The repo's own audits (manifest, ports, rows, registry, flavour, defaults, app walk, stop sound, audio paths,
  instances, patch fixes) include Colossus like every other app.

## 9. Files

| File | What |
|---|---|
| `src/apps/colossus/params.rs` | The 95 controls: units, defaults, how each is shown. |
| `src/apps/colossus/dsp.rs` | Oscillators, filter, envelope, ensemble. |
| `src/apps/colossus/engine.rs` | The voices, the shared state and the audio-thread processor. |
| `src/apps/colossus/skin.rs`, `ui.rs` | The 800x480 picture (brass and silver plates, walnut cheeks, engraved legends, real knob and fader caps, live filter, envelope and waveform windows) and its touch zones. |
| `src/apps/colossus/mod.rs` | The app: pointer, pads, hands, voice keys, the play kit. |
| `apps/colossus/manifest.toml` | Launcher entry, mixer channel, patch-bay ports. |
| `assets/presets/colossus.json`, `assets/colossus/voices.json` | Generated by `tools/gen_colossus.py`. |

## 10. Limits and caveats

* Not heard by ear; the hardware is untested; the sound is an interpretation of published behaviour.
* The ribbon is a touch strip in the simulator; there is no hardware ribbon yet, so on the device it is reached through
  the touch screen.
* Voice allocation has no unison, portamento or arpeggiator; the original had none of the first two in this form and
  they were left out rather than guessed.

## 11. The wide canvas (default layout)

Colossus is on the side-scrolling canvas (`docs/WIDE_CANVAS.md`): seven panels of 704 px, each showing **both layers at once**, layer I in the left two columns and layer II in the right two.

| Panel | What is on it |
|---|---|
| PLAY | the eight voice keys, the footage, level, pan, LPF and RES of each layer, a level meter per layer, the ribbon, the bend strip, I-II MIX |
| OSC | saw, pulse, width, PWM, sub, noise, sine, fine, ring, ring pitch / attack / decay |
| FILTER | the live response of each layer (the filter's response with the brilliance and resonance knobs folded in, the moving curve while notes sound), HPF, HPF RES, LPF, LPF RES, KEY TRACK |
| F-ENV | each layer's filter envelope drawn from its settings, with a live marker, and its five sliders |
| A-ENV | the same for the amp envelope (six sliders) |
| TOUCH | LFO rate / delay / pitch / filter, velocity level / brightness, aftertouch level / brightness / pitch, pan, level |
| GLOBAL | the ensemble picture, the keyboard (layered or split, the split point, the held keys), the twelve global sliders, LAYER / SPLIT, the ribbon mode and OCTAVE |

The header (MASTER, PRESETS, the status line) stays put on every panel. All 95 controls are on a slider (>= 48 px both ways) or a button; a finger held still on a slider drops into fine adjust (`ui_kit::fine`), a double tap puts a slider back to its default, and the sliders have 101 positions (128 for the rest), so a stepped control is as exact as its steps. **R1** hops to the next panel (and wraps), the D-pad hops when the hero dials have nothing to turn, the platter, the bottom slider and a background drag pan as on every wide app. The last four rows of the Colossus settings are the pan rows; the row before them, **Layout**, switches to the **Classic** 800 x 480 picture (Play / Layer I / Layer II / Global, `src/apps/colossus/ui.rs`), which is kept as it was.

Code: `src/apps/colossus/wide.rs` (the panels as one list of widgets, drawn and hit-tested from the same list, so they cannot drift apart), `src/ui_kit/wide_kit.rs` (the shared widget kit), the hooks in `mod.rs`. Tests: `src/apps/colossus/wide_tests.rs` (every one of the 95 controls is on a panel, the touch map passes the audit, every panel paints and differs, a finger sets every slider, the buttons, the ribbon and bend, double tap, R1, the Layout row and its save, and the sound is bit-exact with and without painting). Pictures: `COLOSSUS_PICS=<dir> cargo test --release --lib colossus::wide_tests::pictures`.
