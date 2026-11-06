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
| 7 | Dial automation lane lag on a fast sweep ("Studio lane lag") | OPEN, by design: the note bus only accepts "step dial by n clicks", so `device.rs` steers closed-loop. Documented in STUDIO.md. A direct value path in the note bus would fix it; not done here (shared file) |
| 8 | No punch in/out | OPEN, not built (OVR overdubs playing note clips; arrangement REC records launches). Not shown on screen, so nothing fake |
| 9 | Arrangement lanes show clip names only: no note or waveform preview, no per-lane meter/mute | OPEN |
| 10 | Note tracks are not in mixdown/stems | OPEN, documented; BOUNCE makes them audio |
| 11 | Time signature has touch only (no knob, no D-pad) | OPEN |
| 12 | Clip parameters (note length, velocity, gain, trim, transpose) have touch and partly D-pad/pads, no knob rows | OPEN |
| 13 | Colour of a track is touch only | OPEN |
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
| Swing | yes (Mixer) | no | yes (new) |
| Metronome | yes | no | yes (new) |
| Count-in | yes | no | yes (new) |
| Time signature (beats, 4/8) | yes | no | no |
| Record length (bars) | yes | no | yes (new) |
| Arrangement loop on/off | yes | pads | yes (new) |
| Loop region | drag ruler | pads | no |
| Arrangement record, overdub, stop all | yes | pads | no |
| Track: arm, monitor, mute, solo | yes | pads, SELECT arms | no |
| Track: volume, pan, send A, send B | yes | up/down + left/right | yes |
| Track: name, kind, input, instrument, colour | yes | name keyboard on D-pad | no |
| Returns: reverb level, size; delay level, time, feedback | yes | no | yes (new) |
| Master level | yes | no | yes |
| Clip: length, note length, velocity, quantise, double, halve, transpose, loop, clip quantise | yes | partly | no |
| Clip (audio): gain, reverse, warp, trim | yes | up/down gain, left/right trim | no |
| Notes: add, move, remove, velocity | yes | pads, D-pad pitch | no |
| Automation: lane, points, shape, snap, zoom, record | yes | partly | no |
| Save, load, name, templates, exports | yes | pads, up/down + SELECT | no |

Rows marked "no" in the D and K columns are the remaining gap for "every parameter on every input". The touch column is
complete.

## Tests added

`swing_delays_only_the_off_beat_sixteenths_and_straight_stays_straight` (engine),
`swing_steps_by_five_is_saved_old_projects_open_straight_and_a_knob_reaches_it`,
`templates_build_a_project_with_clips_and_say_when_no_instrument_is_there`,
`an_empty_project_shows_the_welcome_card_once_and_a_clip_or_got_it_removes_it`,
`the_project_can_be_named_from_the_file_view`.
