# Studio

A small Ableton Live for the 800x480 handheld. Clips live in a session grid
(8 tracks x 16 scenes), are launched on the beat, recorded from any app or
from your playing, mixed through two effect returns, performed into an
arrangement, edited, automated, saved to the SD card and exported.

Code: `src/apps/studio/` (`model`, `engine`, `ctl`, `persist`, `ui`, `views`,
`fx`, `queue`, `mod`). Screen: `examples/slint_common/studio_daw.slint`.

## Concepts

- **Clip**: a loop on a track, in a slot (track, scene). Two kinds. A *note
  clip* holds notes (start and length in beats, key, velocity). An *audio
  clip* holds a recording (mono, in memory, a WAV on disk) with trim, gain,
  reverse and warp.
- **Track**: either NOTES or AUDIO (changeable while it holds no clips). It
  has arm, monitor, mute, solo, volume, pan, send A (reverb), send B
  (tempo-synced ping-pong delay) and a colour. Tracks 1-4 start as notes,
  5-8 as audio.
- **Note track** plays into any instrument app through the note bus (pick it
  with PLAYS INTO on MIXER; the Patch map shows `Studio T1..T8` as sources).
  It records notes from a chosen source: `Studio Live` (the pads and a MIDI
  keyboard while the track is armed) or any other app's note output.
- **Audio track** records any app's audio output ("RECORDS FROM") for N bars,
  then loops it. Arm it in the Studio or with the Mixer's record button (the
  two stay in step through `StudioLink`).
- **Launch quantize**: none, 1/16, 1/8, beat, bar, 2 bars, 4 bars (global, per
  clip override). A clip starts on the exact sample of its quantize point.
- **Scene**: a row. Launching it launches every clip in it.
- **Returns and master**: reverb (Freeverb style) and delay, a master level
  and peak meters.
- **Arrangement**: a timeline of clips per track. REC writes what you launch
  and stop into it; PLAY ARR plays it, with a loop region.
- **Tempo**: the device's shared clock. The Studio sets it and follows the
  Tempo app. Clips stay on the grid through tempo changes.

## Data model (`model.rs`)

`Project { bpm, beats_per_bar, quant, rec_bars, metronome, count_in, master,
reverb/delay settings, loop region, scenes, tracks, next_audio_id }`.
`Track { name, kind, color, vol, pan, send_a, send_b, mute, solo, arm,
monitor, input, rec_from, instrument, slots[16], arr[] }`.
`Clip { name, content (Midi | Audio), looping, quant override, auto lanes }`.
`ArrClip { start, len, offset, clip }`. `AutoLane { param, points }` with
params Vol, Pan, SendA, SendB, Mod1-4. Everything is plain serde data, so a
project is JSON plus the audio WAVs. `History` keeps 64 whole-project
snapshots for undo/redo.

## Engine (`engine.rs`) and real-time rules

The audio processor owns an `Engine`; the UI thread owns `Studio` (`ctl.rs`).
They talk only through `Link`: two lock-free single-producer rings (`Cmd` up,
`Evt` down) and atomics for state, play position, peaks and live values.

- Nothing on the audio thread allocates, locks or frees. Clips are immutable
  `Arc<ClipRt>`; takes are pre-sized buffers handed down in the command;
  retired objects travel back to the UI thread in `Evt::Retire`. Overflow
  paths leak rather than free.
- The block is split at every event sample (a queued launch or stop, a
  recording start, a voice end, an arrangement boundary), so launches start on
  the exact sample of the grid.
- Playback phase is `beat + shift`, so a tempo change moves clips with the
  grid. Warp is varispeed by beat phase; unwarped audio runs at its own rate.
- Note clips emit note on/off for each block window `[a, b)` into the track's
  `NoteOut` (32 simultaneous notes per track). Instruments read their inbox
  once per UI frame, so delivery is block-accurate with instrument-side jitter.
- Cost: eight playing tracks with both returns measure far under the block
  budget (the `eight_playing_tracks_...` test asserts under 15 percent).

## Screen and controls

R1 = next view, L1 + R1 = previous. F2 cycles the pad layer (its label shows
on the F bar), F3 plays/stops, F4 opens the Mixer app. L1 + left/right =
tempo, L1 + up/down = launch quantize. L1 + SELECT = reset the focused
control (Mixer), default note length and velocity (Clip), or stop everything
(elsewhere). Every control also works by touch or mouse, and every touch target
is checked to be at least 26 x 22 px (34 px on its long side).

The top bar is on every view: view tabs, PLAY/STOP, REC (record launches into
the arrangement), OVR (overdub the playing note clips of armed tracks), tempo
- / number (tap it to tap tempo) / +, QUANT (cycles), MET (click; the count-in
button is on SESSION), UNDO, REDO, STOP ALL.

| View | Pads (layers by F2) | D-pad | Touch |
|---|---|---|---|
| SESSION | CLIPS: the 4x4 window launches/stops/records clips. SCENES: 4 scene launches, 4 track stops, play, stop all, rec, ovr, page. PLAY: notes into the selected note track | arrows move the cursor; the window follows by pages; SELECT launches | tap a clip to launch, stop, or (armed empty slot) record; scene arrows; STOP row; EDIT, NEW, REC, DEL, DUP, STOP, UP, DOWN, T1-4/T5-8, CNT-IN |
| CLIP (notes) | STEPS: 16 pads toggle 16th steps at the pitch cursor on the current page. PLAY: notes | up/down pitch, left/right page, SELECT launch | tap an empty cell to add a note, tap a note to select, drag to move (pitch and time), tap the selected note to remove; stepper rows for LEN, NOTE length, VEL; QUANTIZE, DOUBLE, HALVE, transpose -12/-1/+1/+12, CLR NOTES, LOOP, clip quantize, LAUNCH, DUP, DELETE, EXPORT .MID; UP/DOWN/</> scroll; AUTO lane strip |
| CLIP (audio) | trim start/end, gain, reverse, warp, length, loop, clip quantize, launch, dup, export, delete | up/down gain, left/right trim end | drag the waveform handles; GAIN, REVERSE, WARP, S-/S+/E-/E+ trim, LEN, LOOP, etc. |
| MIXER | pads 1-8 pick a track; pads 9-16 arm / mute / solo / monitor by layer | up/down pick a control (volume, pan, send A, send B), left/right change it, SELECT arms | per track ARM, MON, M, S, send A, send B, pan, fader and meter; selected track: KIND, input source, PLAYS INTO, colour, REC bars; reverb, delay and master levels |
| ARRANGE | record, play, loop, start, set loop, place clip, split, dup, del, nudge bar -/+, zoom -/+, scroll -/+, undo, redo | left/right cursor by bar, up/down track, SELECT play/stop | tap or drag a clip to select/move it (snaps to bars), drag the ruler to set the loop region, RECORD, PLAY ARR, LOOP, ZM, scroll, PLACE CLIP, SPLIT, DUP, DEL, BAR < / > |
| FILE | save, save as new, load, new, mixdown, stems, clip wav, clip mid, undo, redo | up/down choose a project, SELECT loads | the same as buttons; list scroll |

The stick and the depth sensors are dials while AUTO is on (see below).

## Automation

AUTO (Clip view) arms recording. While a clip plays, moving the selected
track's volume, pan, send A or send B (by touch or the stick, with the
parameter picked by the stepper beside AUTO) records a lane into that clip,
positioned by the clip's phase. Mod 1 and 2 record the left and right depth
sensors, Mod 3 and 4 the stick X and Y. Lanes play back every loop and
override the fader while the clip plays. Mod lanes are published on the ModBus
as `Studio: Auto 1-4`, so any dial can take them. CLEAR removes a lane.

## Projects, autosave, export

Projects live on the SD card at `<sd root>/projects/<name>.studio/`
(`project.json` plus `audio/<id>.wav`, 32-bit float mono). SAVE writes
atomically and prunes sound files the project no longer uses. A changed
project autosaves every 30 s to `<saves>/studio/autosave.studio` (`saves/`
in the repo, or `PORTAMAX_SAVES_DIR`). A missing sound file loads as silence and says so.

Exports run offline through the same engine on a worker thread and write
24-bit stereo 48 kHz WAV into the project's `exports/` folder: MIXDOWN
(the arrangement through returns and master, with a reverb/delay tail), STEMS
(one WAV per audio track that has arrangement clips), a single CLIP (one
pass). Note clips export as a standard MIDI file.

## What is covered and what is not

Covered: session grid with queued launch, scenes, stop clip/track/all, record
into slots (audio and notes), note overdub, tap and dial tempo, time
signature (2-7 beats per bar, the stepper on SESSION), metronome with count-in, loop region, global and
per-clip quantize, note editor, audio trim/gain/reverse/warp, mixer with two
returns, master and meters, arrangement record/play/move/split/dup/delete/loop,
automation (vol, pan, sends, 4 mod lanes), undo/redo, save/load, autosave,
exports, Mixer arming, Patch map visibility.

Not covered, said plainly:

- **No time-stretch.** Warp is resampling, so pitch follows tempo. Unwarped
  clips play at their recorded speed.
- **No audio overdub.** A slot records once; record into another slot.
- **Note tracks are not in the Studio's mixdown or stems.** Their sound is
  made by the instrument app. Record that app onto an audio track to capture
  it. Note clips export as `.mid`.
- **Note timing** is block accurate (instruments read notes once per UI
  frame), not sample accurate; audio launches are sample accurate.
- The first ~1 UI frame of a freshly recorded loop's first pass is skipped.
- Free-length recordings stop at 8 bars.
- Track names are fixed ("MIDI n" / "AUDIO n"); colour is changeable.
- No automation editing by hand; only recording and clearing a lane.
- Arrangement: no copy between tracks by drag, no zoom by pinch, clips snap to
  bars. The signature is beats per bar over 4 (no 6/8 feel).
- No allocation-counting test for the audio path (reviewed, and the CPU test
  runs the full engine).
