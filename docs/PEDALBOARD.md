# Pedalboard

A ten-slot guitar pedalboard for the ROVE: 36 pedal models in eight families, each with every control its
face shows plus a hidden layer (dip switches, deep knobs), expression and ramp mapping on every control, scenes,
tap tempo and a tuner. Feed it the demo pluck, a live input, or any app on the audio bus.

Code: `src/apps/pedalboard/` (`dsp.rs` primitives, `drive.rs` `dynamics.rs` `modfx.rs` `delay.rs` `reverb.rs`
`pitch.rs` `filter.rs` `lofi.rs` the pedals, `engine.rs` the board, `model.rs` scenes / tap tempo / tuner,
`canvas.rs` + `ui.rs` the screen, `mod.rs` the app). Manifest: `apps/pedalboard/manifest.toml`. Flavour: family 11,
`src/flavour/pedalboard.rs`. Manual: USER_MANUAL.md, "Pedalboard".

## Inspired by (and the names we use)

Every name and legend on screen is our own. The originals are named here, in the docs, as the thing each model was
studied from. Nothing below is a copy of a circuit board, a schematic or a firmware; each model is written from
the published behaviour of the control set and the well-documented circuit topology.

| Pedal (on screen) | Inspired by | What was taken from it |
|---|---|---|
| Amber Drive | Ibanez TS808 | op-amp stage with diodes in the feedback loop, mid hump, clean signal riding on top |
| Gilded Boost | Klon Centaur | clean and clipped paths in parallel, one ganged gain pot, 9 V / 18 V rail, Ge / Si diodes |
| Rodent Dist | ProCo RAT | op-amp gain limited by its gain-bandwidth product (LM308 slew and GBW), hard diode clip, passive filter |
| Orange Dist | Boss DS-1 (and the SD-1 asymmetric clip) | transistor boost into hard op-amp clipping, tone tilt |
| Mud Fuzz | Electro-Harmonix Big Muff | cascaded clipping stages, passive tone stack with its mid scoop, vintage / "rams" / modern voicings |
| Wall Fuzz | EarthQuaker Devices Hizumitas | Muff-family wall of fuzz with a mids control and a gate |
| Round Fuzz | Dallas Arbiter Fuzz Face | two-transistor fuzz, Ge / Si, bias, guitar-volume cleanup, temperature |
| Void Fuzz | Death By Audio Fuzz War / Octave Clang | voltage-starved fuzz, octave and gated characters, sputter |
| Squeeze Comp | MXR Dyna Comp | OTA feed-forward compressor, sensitivity / output, blend and treble lift as the hidden layer |
| Opto Leveler | optical (LA-2A style) leveling amps | slow program-dependent opto release, peak reduction / gain, compress / limit |
| Chorale | Boss CE-2 | BBD chorus with clock-dependent bandwidth, dual tap, ageing |
| Warble Vinyl | Chase Bliss Audio Warped Vinyl | BBD chorus / vibrato with RPM, WARP, per-side waveform, tap divisions, ramp |
| Jet Flanger | Boss BF-2, Electric Mistress | manual / width / rate / regen, filter matrix, polarity |
| Phase Four | MXR Phase 90 | four all-pass stages with a single speed control; 6- and 8-stage as the hidden layer |
| Pulse Trem | Fender / Boss tremolos | bias, opto and harmonic tremolo, tap division, symmetry |
| Swirl Vibe | Shin-ei Uni-Vibe | four-stage phase shift with the lamp / photocell lag, chorus and vibrato modes |
| Whirl Rotary | Leslie 122 (Strymon Lex, Boss RT-20) | horn and drum with separate speeds and accelerations, crossover, microphone distance |
| Ring Core | Moog MF-102, EHX Ring Thing | carrier oscillator ring modulator with an LFO and envelope follower |
| Bucket Echo | Boss DM-2, Electro-Harmonix Memory Man | BBD delay: the clock sets both time and bandwidth, companding, ageing |
| Interval Echo | Chase Bliss Audio Thermae | BBD delay and pitch shifter from two interval knobs, glide, step, smooth, runaway |
| Tape Echo | Roland RE-201, Strymon El Capistan | multi-head tape delay with wow, flutter, saturation, ageing, dropouts |
| Clean Delay | Boss DD-3 | clean digital delay: E.LEVEL, F.BACK, TIME, range switch, hold |
| Reverse Echo | Strymon Timeline, Eventide delays | reversed repeats with smear |
| Echo Collector | Chase Bliss Audio Habit | micro-looper: a rolling memory, scan, spread, random dropouts, collect |
| Spring Tank | Accutronics spring tanks, Fender Reverb | dispersive spring model with drip and boing |
| Plate Hall | EMT 140 plate, Strymon BigSky plate / hall | feedback delay network reverb with damping, size, pre-delay |
| Shimmer Cloud | Strymon BigSky shimmer, Eventide Space | reverb with a pitch-shifted feedback path |
| Slow Wash | Walrus Audio Slo | rise / dream / dark multi-texture reverb with bloom and duck |
| Dual Space | Eventide H9 / Space, Chase Bliss Audio Mood | delay and reverb in one pedal, in either order |
| Sub Octaver | Boss OC-2, Electro-Harmonix POG | tracking sub-octave generator |
| Pitch Bender | DigiTech Whammy | pitch shifter with position (expression) control, glide |
| Interval Harmony | Boss PS-6, Eventide H9 harmonizer | two fixed-interval voices |
| Grain Cloud | Hologram Microcosm, Strymon BigSky cloud | granular delay |
| Cry Wah | Dunlop Cry Baby (Thomas Organ) | treadle band-pass with resonance and voices |
| Quack Filter | Mu-Tron III | envelope-controlled filter |
| Tape Loss | Chase Bliss Audio Generation Loss MKII | tape degrader: wow, flutter, failure, noise, drop, snag, hum |
| Crush Lo-Fi | bit-crushers (EHX Bit Pusher, DBA Rosie) | sample-rate and bit-depth reduction |

## Trademark and trade dress: read before anything leaves the house

* UI text, manifest, and anything the player sees use **generic or invented names only**. The brand and model names
  in the table above live in docs. Do not put them in the launcher, the store, a screenshot caption or marketing
  copy; "inspired by" is a statement about how a model was designed, not a licence.
* The enclosures are drawn from our own seven layouts (wide, compact, slab, tall, rack, boutique, round) and 36
  palettes. Colours were chosen to be distinct from each other, but a few follow the broad habits of the category
  (a green overdrive, an orange distortion, a purple fuzz). Trade dress is the part of this that a lawyer, not a
  compiler, should look at before a commercial release: change any colourway that a rights holder objects to
  (it is one `look(...)` line per pedal in the family file).
* No brand logo, typeface or legend text is reproduced. Control names such as DRIVE, TONE, LEVEL are descriptive.
* The list of controls on the Chase Bliss-style pedals follows what the maker documents; those pedals are the most
  recognisable, so they are the ones to review first (Warble Vinyl, Interval Echo, Echo Collector, Tape Loss).

## How the audio works

* **Mono, block-based, allocation-free.** The board runs 32-sample blocks. Pedals are built on the UI thread
  (they allocate) and handed to the audio thread through a `try_lock` mailbox; the retired pedal goes back the same
  way so it is freed on the UI thread. The audio thread never allocates, locks or waits.
* **Oversampling.** Every clipping stage runs 4x through two cascaded polyphase half-band stages (Kaiser, 20 taps
  each): flat within 0.01 dB to 16 kHz, 28 samples of group delay (`LATENCY4`, used by Gilded Boost to time-align
  its clean path). Aliasing is measured by the tests, below.
* **Controls** live in atomics, are mapped (expression / ramp) once per block, smoothed with a 20 ms one-pole, then
  converted to real units by each control's own `Unit`, so the numbers on the face are the numbers the DSP gets.
* **Bypass** is a 6 ms crossfade. Delay and reverb pedals keep their tails when bypassed ("trails") and the
  board stops running them only when their output has decayed below -94 dB.
* **Series or parallel.** Parallel splits the chain in two lanes (A and B per pedal) summed with an equal-power
  balance. The output has a soft ceiling so a stack of boosts cannot leave the converter's range.
* **Denormals** are flushed in every feedback path; the tests run each tail to silence and check.

### Expression and the hidden layer

Each control can follow a **source** between its knob position and a second ("other end") position: OFF, EXP 1-4,
or the pedal's own **RAMP**. EXP 1 and EXP 2 are the two depth sensors; EXP 1-4 are also mod inputs
(`Pedalboard: Exp 1` ... `Exp 4`), so any LFO or envelope in the rig can sweep a pedal. RAMP is a per-slot
sweep that starts when the pedal is engaged and takes 0.3 s to 120 s (or eight beats of the tapped tempo), once
or bouncing, rising or falling per control. This is how the Chase Bliss-style "ramp" and "sweep between two
knob positions" are done: any control, not a fixed list. The dip switches and deep knobs of each pedal are listed
in the manual and are only on the Edit screen.

## Neural capture: not included, on purpose

The brief asked for a neural-capture slot only if the amp app already had a NAM / AIDA-X loader. The sibling amp
app's tree has a clean-room NAM parser (`src/apps/amp_neural/nam.rs`: WaveNet and LSTM) but it is uncommitted,
the app has no `mod.rs` yet, and its API is still moving. A slot here would either duplicate it (forbidden) or
depend on files that are not in the repository. So there is no neural-capture pedal and no placeholder for one.
When the amp app lands, a "Capture" pedal is a thin wrapper: `nam::parse`, `tick` per sample, input / output trim
and a 4x-free path (captures include their own aliasing behaviour).

## Not supported (said plainly)

* **MIDI program change** does not reach apps in this build. Scenes are recalled with the `Pedalboard: Scene`
  mod input (0..1 in eight steps), the scene screen, or pads 13 and 14.
* The signal path is **mono** (stereo reverbs and delays are summed to mono at the pedal output).
* Interval Harmony is a **fixed-interval** harmonizer (no key tracking). Diode and transistor curves are static
  fits, not circuit solutions; BBD companding is a model, not a netlist.
* The UI is drawn with the device's bundled bitmap fonts; legends are small at 800x480 but never below 6x12.

## Tests

* `tests_dsp.rs`: every pedal at defaults, extreme and random settings (finite, bounded, audible), tails settle
  without denormals, oversampler flatness and latency, aliasing of the drive pedals (a bin-centred tone, only
  energy below 18 kHz counted), BBD bandwidth follows the clock, CPU per pedal.
* `model.rs`: scene JSON round trip, a corrupt file is not trusted, tap tempo, the tuner names open strings.
* `tests.rs`: touch targets >= 36 px on every view, every control of every pedal reachable by touch and Edit,
  knob drag, switch, reorder by drag, browser, hardware pads and dials, expression / ramp maths, the scene input,
  persistence, audio from all eight factory scenes, bypass transparency, mute.
* `PEDAL_SHOTS=dir cargo test --release --bin portamax-sim render_pictures` writes a picture of every face and view.
