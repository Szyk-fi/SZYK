# Drums audit: Analog Drums vs the machines it follows (2026-11-07)

Scope: `src/apps/analog_drums/` (the only drum machine app that has the classic voices as synthesis; Sample Drum, Mouth Drums and
the old `sequencer_drums.rs` are different instruments and were not touched). Names on screen stay neutral ("Boom 8", "Punch 9",
"Acid bass"); this document names the machines they follow.

## Sources used to decide what "every knob" means

| Machine | Source read |
|---|---|
| TR-808 | Roland, TR-808 Technical Specifications (support.roland.com/hc/en-us/articles/201963539): per-voice knobs, global knobs, outputs |
| TR-909 | Roland TR-909 Owner's Manual (rolandcloud.com, TR-909-Manual-E.pdf) as summarised by MusicRadar "Anatomy of a Roland TR-909": level / tune / attack / decay / tone / snappy, Total Accent, shuffle, flam, tempo |
| TB-303 and clones | Sound On Sound review of the Behringer TD-3-MO (controls the clones added: normal decay, accent decay, soft attack, accent sweep speed, muffler, overdrive, filter FM, filter tracking, sub-oscillator), and the ladyada x0x envelope-mod notes (the accent sweep capacitor C13 and its Fast / Normal / Slow values 0.47 uF / 1 uF / 100 uF, VCA decay R123, accent decay) |

Limits of this research: the Behringer RD-8 / RD-9 / TD-3 manuals, the Arturia pages and the Roland Cloud / Boutique pages were
searched but only the pages above returned usable text. No schematic was measured; every time, frequency and curve here is a
judgement by ear against the published behaviour, as in `docs/DRUMS.md`.

## Before this change

* Sixteen voices per kit, each with five generic knobs (Tune, Decay, Tone, Snap/Attack, Level) on a "SOUND" page, one voice at a time.
  No panel showed the original machine's knobs together; the labels were not the original's.
* No bass-line synth at all. The voice called TB is a tambourine; the 303 did not exist.
* Pattern copy/paste dropped the locks and chance; no fill; patterns were A1-B8.
* Everything else (accent lane, ratchet, flam, swing, song chain, mute/solo, per-voice audio and gate outputs, MIDI in, save banks,
  parameter locks, step rate) existed and is kept.

## Parameter inventory and reachability

Reachable = a widget on a panel that works by touch (drag a knob up/down, tap a button), by the D-pad (arrows move, left/right
adjust, SELECT presses, L1+SELECT resets) and by the 16 pads where it makes sense. Saved = in the bank file and in the instance
patch. Mod = a ModBus input or output exists. Tests: `analog_drums::tests::every_acid_parameter_is_on_the_panel_and_reachable`,
`every_original_knob_of_the_808_and_909_panels_is_reachable` (the arrows reach every widget of both panels).

### TR-808 ("Boom 8") - PANEL view

| Original control | Where | Reach | Saved | Mod |
|---|---|---|---|---|
| BD level / tone / decay | PANEL: BD LEVEL, TONE, DECAY | yes | yes | Level, Decay CV (BD Level, BD Decay) |
| BD tuning (a mod on the original) | PANEL: BD TUNE | yes | yes | BD Tune CV |
| SD level / tone / snappy | PANEL: SD LEVEL, TONE, SNAPPY (+ TUNE) | yes | yes | Level/Tune/Decay CV |
| LT, MT, HT level / tuning | PANEL: LEVEL, TUNE, DECAY (decay is an extra) | yes | yes | yes |
| Low / mid / hi conga | one conga voice CG: LEVEL, TUNE (the original shares the tom tuning knobs; there is one conga voice, not three) | yes | yes | yes |
| RS, CP, CB, MA, CL level | PANEL: LEVEL | yes | yes | Level CV |
| CY level / tone / decay | PANEL: CY LEVEL, TONE, DECAY | yes | yes | yes |
| OH level / decay | PANEL: OH LEVEL, DECAY | yes | yes | yes |
| CH level | PANEL: CH LEVEL (+ DECAY, an extra) | yes | yes | yes |
| ACCENT level | PANEL: ACCENT; per-step accent lane; Accent CV and Accent Gate | yes | yes | yes |
| Tempo 40-300, fine | header - / + (1 BPM), L1+left/right; or the shared Tempo app (Transport = Follow) | yes | yes | Run gate |
| Auto fill-in | FILL button: the last four steps of each loop roll on SD, toms and CP (and SD answers on the last two) | yes | yes | no |
| Basic rhythm 1-12, intro/fill-in, basic variation A / B | not factory patterns: 16 free patterns A1-D4 with copy / paste / clear, song chain, queued switch at the loop end | yes | yes | no |
| Multi out, trigger out, pedal, sync | one audio output and one gate output per voice, Run input, shared clock | yes | n/a | yes |

### TR-909 ("Punch 9") - PANEL view

| Original control | Where | Reach | Saved | Mod |
|---|---|---|---|---|
| BD level / tune / attack / decay | PANEL: BD LEVEL, TUNE, ATTACK, DECAY | yes | yes | Level, Tune, Decay CV |
| SD level / tune / tone / snappy | PANEL: SD LEVEL, TUNE, TONE, SNAPPY | yes | yes | yes |
| LT / MT / HT level / tune / decay | PANEL | yes | yes | yes |
| RS, CP level | PANEL | yes | yes | yes |
| CH level / decay, OH level / decay | PANEL | yes | yes | yes |
| Crash level / tune, Ride level / tune | PANEL: CY, RD LEVEL, TUNE | yes | yes | yes |
| Total accent + per-voice accent | PANEL: ACCENT; accent lane (accent A) and step type ACCENT (accent B) | yes | yes | yes |
| Shuffle | PANEL: SHUFFLE (swing 50-70 %), also KIT | yes | yes | no |
| Flam | step type FLAM (fixed 24 ms, half-level grace). The original's flam level / interval knobs are NOT built | partial | yes | no |
| Compressor / drive (not on the 909, clone-style) | PANEL: COMP, DRIVE | yes | yes | no |
| Tempo, tap write, step write, instrument select | header, KIT: TAP / STEP WRITE, pads | yes | yes | Run |

The other four kits (Rhythm 78, Compact 6, Digital 7, Rhythm 8K) open a PANEL with LEVEL and TUNE for every voice; their other dials stay on
SOUND.

### TB-303 and clones - ACID view

| Control | Original / clone | Where | Reach | Saved | Mod |
|---|---|---|---|---|---|
| Tuning | 303 | TUNING (+/- 2 semitones) | yes | yes | Bass Tune |
| Cut off freq | 303 | CUT OFF (60 Hz to 8.8 kHz base) | yes | yes | Bass Cutoff |
| Resonance | 303 | RESO (rings at the top, bounded) | yes | yes | Bass Reso |
| Env mod | 303 | ENV MOD (up to 4.5 octaves) | yes | yes | Bass Env Mod |
| Decay | 303 (filter, normal notes) | DECAY 0.1-2 s | yes | yes | Bass Decay |
| Accent | 303 | ACCENT (level boost, extra env depth, sweep depth) | yes | yes | no |
| Waveform saw / square | 303 | WAVE selector | yes | yes | no |
| Accent decay | Devil Fish / TD-3 | ACC DCY | yes | yes | no |
| Soft attack | TD-3-MO | SOFT | yes | yes | no |
| VCA decay | Devil Fish (R123) | VCA DCY | yes | yes | no |
| Slide time | Devil Fish | SLIDE 10-300 ms | yes | yes | no |
| Accent sweep speed Fast / Normal / Slow | TD-3-MO (C13) | SWEEP selector | yes | yes | no |
| Muffler | TD-3-MO | MUFFLER (post-VCA low-pass) | yes | yes | no |
| Filter FM | TD-3-MO | FLT FM (the filter's own output into its cutoff) | yes | yes | no |
| Filter tracking | TD-3-MO | TRACK | yes | yes | no |
| Overdrive | TD-3-MO | OVERDRV (before the VCA) | yes | yes | Bass Overdrive |
| Distortion | TD-3 | DISTORT (after the VCA, asymmetric) | yes | yes | no |
| Sub-oscillator | TD-3-MO | SUB OSC (one octave down, no range switch) | yes | yes | no |
| Delay send / time / feedback | not on the 303 (the ask) | DLY SND, DLY TIME (1/16 to dotted 1/4 of the tempo), DLY FB | yes | yes | no |
| Level, pan, mute | n/a | LEVEL, PAN, BASS ON/MUTED | yes | yes | Bass Level |
| Per-step note, octave down / up, accent, slide, tie, rest | 303 | 16 steps + 12 piano keys + OCT-, OCT+, ACC, SLIDE, TIE, ON | yes (pads too) | yes | Bass Gate out |
| Pattern length | 303 | LEN- / LEN+ (1 to 16) | yes | yes | no |
| Transpose | 303 | TRNS- / TRNS+ (live, +/- 12) and LINE- / LINE+ (rewrites the line) | yes | yes | no |
| Random pattern generator | TD-3 | RAND (four scales, repeatable seed) | yes | n/a | no |
| Shift (rotate) | 303 | SHIFT< / SHIFT> | yes | n/a | no |
| Ready patterns | the ask | PRESET (six, with drums, kit and tempo) | yes | n/a | no |
| Tempo, run | 303 | shared transport / header | yes | yes | Run |
| MIDI in / out | clones | note-bus instrument "Analog Drums Bass" (overlapping keys slide); note-bus source "Analog Drums Bass" (starts routed to NONE) | yes | route is the note bus's | n/a |
| Filter FM input jack, tap-in tempo, 303 pitch / time entry modes | clones | NOT built (no jack to feed; the piano-key entry writes pitch and flags together) | no | | |

## What changed

* `bass.rs`: the acid voice (saw / square polyBLEP, 4-pole zero-delay diode-ladder-style filter with tanh in the loop at 2x
  oversampling, filter envelope with separate normal and accent decay, accent sweep capacitor, slide that keeps the envelopes
  running, VCA envelope, overdrive, distortion, muffler, sub, delay send), the 16-step sequencer logic (ties, slides that hold
  the gate across the next step, note on / off for the note bus), notation, six presets, generator.
* `engine.rs`: the bass is rendered after the drum master section (so the drum compressor does not duck it), mixed to the main
  mix and the `Analog Drums: Bass` audio output; per-pattern bass lines in the same slots as the drum patterns; FILL.
* `panels.rs` + `ui.rs`: PANEL and ACID views, a rectangle-built rotary knob, spatial D-pad navigation over every widget.
* `persist.rs`: bass knobs, lines, transpose, mute, fill saved in the banks (old banks still load).
* Patterns are named A1-D4 (four banks of four; the same 16 slots as before); copy / paste carries locks, chance and the bass line.

## Not built, on purpose

* No real-hardware measurement (the filter is a model, not a capture of a 303's diode ladder).
* No 808 / 909 factory pattern library, no 909 flam level / interval, no separate mid / hi conga, no 303 tap-in tempo, no
  external filter-FM input.
* ACID has one monophonic line per pattern slot (not twelve banks of 303 patterns); chain it with the song list.
