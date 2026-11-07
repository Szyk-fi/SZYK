# Studio audit (2026-11-07)

Scope: `src/apps/studio/` and its screen (`studio_daw.slint`, `TapeDawPanel`). Method: read every view builder
(`views.rs`), the action table (`ui.rs`), the knob bank (`mod.rs`), the engine and the docs, then rendered every view at
800x480 and looked at them. Items marked FIXED were changed in this pass and have tests; OPEN are said plainly.

## Inspiration used

Read before designing: Ableton Push 3 (clip launch from the hardware, track colours picked on the device, hold a step
and turn an encoder to capture a value), Native Instruments Maschine+ (Ideas view = scenes of patterns, Song view
= arranger; SWING is a quick-edit dial on the group; Step / Keyboard / Chord pad modes), Elektron/Roland groove boxes
(a few global dials: tempo, swing, quantise, always one turn away). What was taken: global groove (swing) reachable from
a knob, starter material so the first minute is never a blank grid, a visible "what do I do now" on an empty session,
parameters on the knob bank, not only on glass. Sources: musicradar.com "10 tips for getting started with your Ableton
Push 3", docs.native-instruments.com Maschine+ manual (overview).

## Findings

| # | Finding | Status |
|---|---|---|
| 1 | Empty SESSION is a blank grid; nothing says how to start | FIXED: welcome card (4 steps, NEW CLIP, TEMPLATES, GOT IT); gone when any clip exists or GOT IT is tapped |
| 2 | No swing anywhere | FIXED: project `swing` 50..75 percent (old files open straight). Engine delays the off-beat 16th of note clips (`Globals.swing`, no allocation, atomics-free: it rides the existing `Cmd::Globals`). Mixer STRIPS stepper and knob row. Audio clips are not swung (they are recordings; said here, not hidden) |
| 3 | No templates | FIXED: FILE view: SKETCH (empty, click and count-in on), BEAT (90 BPM, swing 60, drums + bass in scenes 1 and 2), HOUSE (124 BPM, kick, offbeat bass, stabs). Instruments are assigned only if a likely one is running; otherwise the status says to pick PLAYS INTO. Replacing unsaved clips asks for a second tap |
| 4 | Project name stuck at "Project n" | FIXED: NAME PROJECT (the on-screen keyboard, 16 characters); SAVE writes it |
| 5 | Knob bank (Controls page) had 8 rows: returns, metronome, count-in, record length, loop, swing missing | FIXED: 18 rows (see inventory) |
| 6 | Bar.beat readout in the status line was 11 px | FIXED: 13 px, wider |
| 7 | Dial automation lane lag on a fast sweep ("Studio lane lag") | FIXED as far as the bus allows: once a dial's click size is learned, `device.rs` no longer waits for each answer; it dead-reckons where the last batch will put the dial and sends the next correction at once (up to 48 clicks a frame). Test `a_fast_sweep_does_not_lag_far_behind...`. The note bus is unchanged: it still only takes "step by n clicks", so a dial cannot be set to an exact value in one move |
| 8 | No punch in/out | FIXED: PUNCH on the audio clip view (waveform shading, IN/OUT steppers) and the note clip view (red band on the ruler, PUNCH button), SETUP pads, knob rows. An overdub keeps only IN..OUT (audio with 4 ms edge ramps; notes by start). It applies to overdubs (OVR / REC on a playing clip), not to first takes or arrangement recording |
| 9 | Arrangement lanes show clip names only: no note or waveform preview, no per-lane meter/mute | FIXED (preview, meter): notes drawn as pitch bars, audio as a waveform, a live level meter per lane. Per-lane mute/solo is still on MIXER only |
| 10 | Note tracks are not in mixdown/stems | PARTLY: an instrument is a live app and cannot be rendered offline, so that stays. New BOUNCE SCENE (ARRANGE) bounces every note clip of the selected scene to its own audio track on the same bar line; placed on the arrangement those audio clips are in mixdown and stems. Not automatic: you press it |
| 11 | Time signature has touch only (no knob, no D-pad) | FIXED: knob rows Beats per bar and Beat unit; SESSION SETUP pad layer (F2) |
| 12 | Clip parameters (note length, velocity, gain, trim, transpose) have touch and partly D-pad/pads, no knob rows | FIXED: knob rows for clip length, note length, velocity, gain, trim start/end, transpose; CLIP note view PARAMS pad layer (F2); audio clips already had them on pads |
| 13 | Colour of a track is touch only | FIXED: knob row Track colour, SETUP pads |
| 14 | Touch targets: session cells and arrangement lanes are 36-37 px (the minimum), mixer buttons 35 wide | OK, test `every_touch_target_is_big_enough_in_every_view` |
| 15 | Real-time rules | OK: the audio-thread allocation test still passes with swing (no new allocation; one `f64` added to a `Copy` struct) |
| 16 | Contrast | OK in the stills (ivory on charcoal, accent amber); status text is 0.75 ink at 11 px, readable |
| 17 | Bad links / dead controls | none found: every `A::` in a view has a handler (the audit test `audit_tests.rs` walks them) |

## Parameter inventory (T touch, D D-pad / pads, K knob bank; code-read, tests where noted)

| Parameter | T | D | K |
|---|---|---|---|
| Play / stop | yes | F3, SELECT (Arrange) | no |
| Tempo | -, +, tap | L1+left/right | yes |
| Launch quantise | yes | L1+up/down | yes |
| Swing | yes (Mixer) | SETUP pads | yes (new) |
| Punch on, in, out | yes | PARAMS / SETUP pads (in and out step up only on pads) | yes |
| Metronome | yes | SETUP pads | yes (new) |
| Count-in | yes | SETUP pads | yes (new) |
| Time signature (beats, 4/8) | yes | SETUP pads | yes |
| Record length (bars) | yes | no | yes (new) |
| Arrangement loop on/off | yes | pads | yes (new) |
| Loop region | drag ruler | pads | no |
| Arrangement record, overdub, stop all | yes | pads | no |
| Track: arm, monitor, mute, solo | yes | pads, SELECT arms | no |
| Track: volume, pan, send A, send B | yes | up/down + left/right | yes |
| Track: name, kind, input, instrument | yes | name keyboard on D-pad | no |
| Track colour | yes | SETUP pads | yes |
| Returns: reverb level, size; delay level, time, feedback | yes | no | yes (new) |
| Master level | yes | no | yes |
| Clip: length, note length, velocity, transpose | yes | PARAMS pads | yes |
| Clip: quantise, double, halve, loop, clip quantise | yes | PARAMS pads (not clip quantise) | no |
| Clip (audio): gain, trim | yes | D-pad and pads | yes |
| Clip (audio): reverse, warp | yes | pads | no |
| Notes: add, move, remove, velocity | yes | pads, D-pad pitch | no |
| Automation: lane, points, shape, snap, zoom, record | yes | partly | no |
| Save, load, name, templates, exports | yes | pads, up/down + SELECT | no |

Rows still marked "no" are the remaining gap for "every parameter on every input" (track name/kind/input/instrument and
the loop region on the knob bank, reverse/warp, clip quantise, automation editing and exports). The touch column is complete.

Look: TapeDawPanel was redrawn as a pad-controller deck (graphite surface, pads glowing in their track colour, gloss, light
bars on lit buttons, a colour strip across the top). Same cells and touch area, so nothing about behaviour changed.

## Tests added

`swing_delays_only_the_off_beat_sixteenths_and_straight_stays_straight` (engine),
`swing_steps_by_five_is_saved_old_projects_open_straight_and_a_knob_reaches_it`,
`templates_build_a_project_with_clips_and_say_when_no_instrument_is_there`,
`an_empty_project_shows_the_welcome_card_once_and_a_clip_or_got_it_removes_it`,
`the_project_can_be_named_from_the_file_view`, `a_fast_sweep_does_not_lag_far_behind...`,
`a_punch_window_keeps_only_its_part...`, `punch_filters_a_note_overdub...`, `setup_and_params_pads_reach...`,
`the_knob_bank_reaches_signature_colour_clip_values_and_punch`, `the_arrangement_draws_what_its_clips_hold...`.
