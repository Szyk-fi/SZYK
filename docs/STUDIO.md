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
  then loops it. Recording while one of its clips plays (REC, OVR or the slot's REC
  button) overdubs: one pass from the clip's next loop start is summed into the
  clip as a new sound (undoable). The take is mixed at the level it was heard
  (the clip's gain is divided out) and follows the clip's trim and reverse. Arm it in the Studio or with the Mixer's record button (the
  two stay in step through `StudioLink`).
- **Launch quantize**: none, 1/16, 1/8, beat, bar, 2 bars, 4 bars (global, per
  clip override). A clip starts on the exact sample of its quantize point.
- **Scene**: a row. Launching it launches every clip in it.
- **Returns and master**: reverb (Freeverb style) and delay, a master level
  and peak meters.
- **Arrangement**: a timeline of clips per track. REC writes what you launch
  and stop into it; PLAY ARR plays it, with a loop region.
- **Swing**: 50 to 75 percent (project, MIXER STRIPS stepper or the knob bank). The engine delays every off-beat
  16th of a note clip by `(swing - 50) * 0.005` beats; notes off the 16th grid and audio clips are not moved.
- **Templates and names**: FILE has NAME PROJECT and three starters (SKETCH, BEAT, HOUSE). An empty SESSION shows a
  welcome card (GOT IT hides it). Audit and parameter inventory: `docs/STUDIO_AUDIT.md`.
- **Punch**: `Project.punch_on/in/out` (beats from the clip start). An overdub keeps only that window: audio through
  `overdub_mix_window` (4 ms ramps), notes by start time. First takes and arrangement recording are not punched.
- **Bounce scene**: ARRANGE has BOUNCE SCENE, which runs BOUNCE for every note clip of the selected scene on separate audio
  tracks, started together on the next bar line.
- **Tempo**: the device's shared clock. The Studio sets it and follows the
  Tempo app. Clips stay on the grid through tempo changes.

## Data model (`model.rs`)

`Project { bpm, beats_per_bar, quant, rec_bars, metronome, count_in, master,
reverb/delay settings, loop region, scenes, tracks, next_audio_id }`.
`Track { name, kind, color, vol, pan, send_a, send_b, mute, solo, arm,
monitor, input, rec_from, instrument, slots[16], arr[] }`.
`Clip { name, content (Midi | Audio), looping, quant override, auto lanes }`.
`ArrClip { start, len, offset, clip }`. `AutoLane { param, points }` with
params Vol, Pan, SendA, SendB, Mod1-4. `Project.beat_unit` (4 or 8) is the signature's
bottom number; positions stay in quarter-note beats, so `bar() = beats_per_bar * 4 / beat_unit`
(6/8 is a 3-beat bar) and the shared clock is told `clock_beats()`. Everything is plain serde data, so a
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
(elsewhere). A gamepad's L1 + SELECT and the Reset binding arrive as the second
knob press, which counts too. While the NAME keyboard is open it owns the D-pad,
SELECT (types the highlighted key) and L1 + SELECT (cancel). Every control also works by touch or mouse. The top bar is 36 px tall
and every target in the views is checked to be at least 26 x 22 px (34 px on
its long side); the session cells, mixer strips and arrangement lanes are
still below the 36 px ideal because the 8 x 8 grid and eight strips need the room.

The top bar is on every view: view tabs, PLAY/STOP, REC (record launches into
the arrangement), OVR (overdub the playing note clips of armed tracks), tempo
- / number (tap it to tap tempo) / +, QUANT (cycles), MET (click; the count-in
button is on SESSION), UNDO, REDO, STOP ALL.

| View | Pads (layers by F2) | D-pad | Touch |
|---|---|---|---|
| SESSION | CLIPS: the 4x4 window launches/stops/records clips. SCENES: 4 scene launches, 4 track stops, play, stop all, rec, ovr, page. PLAY: notes into the selected note track | arrows move the cursor; the window follows by pages; SELECT launches | tap a clip to launch, stop, or (armed empty slot) record; scene arrows; STOP row; EDIT, NEW, REC, DEL, DUP, STOP, UP, DOWN, T1-4/T5-8, CNT-IN |
| CLIP (notes) | STEPS: 16 pads toggle 16th steps at the pitch cursor on the current page. PLAY: notes. DEVICE: pick dial / step it / PLAYS INTO / AUTO REC. AUTO: REC, lane, CLEAR, six presets, SNAP, ZOOM, ADD, SHAPE, DELETE | up/down pitch, left/right page, SELECT launch | tap an empty cell to add a note, tap a note to select, drag to move (pitch and time), tap the selected note to remove; stepper rows for LEN, NOTE length, VEL; QUANTIZE, DOUBLE, HALVE, transpose -12/-1/+1/+12, CLR NOTES, LOOP, clip quantize, LAUNCH, DUP, DELETE, EXPORT .MID; UP/DOWN/</> scroll; BOUNCE; pages EDIT / DEVICE / AUTO; velocity lane under the roll |
| CLIP (audio) | trim start/end, gain, reverse, warp, length, loop, clip quantize, launch, dup, export, delete | up/down gain, left/right trim end | drag the waveform handles; GAIN, REVERSE, WARP, S-/S+/E-/E+ trim, LEN, LOOP, etc. |
| MIXER | pads 1-8 pick a track; pads 9-16 arm / mute / solo / monitor by layer | up/down pick a control (volume, pan, send A, send B), left/right change it, SELECT arms | per track ARM, MON, M, S, send A, send B, pan, fader and meter; selected track: KIND, NAME (on-screen keyboard, 12 characters), input source, PLAYS INTO, colour, REC bars; reverb, delay and master levels |
| ARRANGE | record, play, loop, start, set loop, place clip, split, dup, del, nudge bar -/+, zoom -/+, scroll -/+, undo, redo | left/right cursor by bar, up/down track, SELECT play/stop | tap or drag a clip to select/move it (snaps to bars), drag the ruler to set the loop region, RECORD, PLAY ARR, LOOP, ZM, scroll, PLACE CLIP, SPLIT, DUP, DEL, BAR < / > |
| FILE | save, save as new, load, new, mixdown, stems, clip wav, clip mid, undo, redo | up/down choose a project, SELECT loads | the same as buttons; list scroll. LOAD and NEW with unsaved clips ask for a second tap (the status line says so) |

The stick and the depth sensors are dials while automation recording is armed (see below).

## Clip device and automation

A clip has an optional `device` (an instrument's name): note clips play into it instead of their track's
Plays-into. The engine resolves the name to a note-bus slot when the clip is sent (`ClipRt::route`, re-resolved when
instruments come and go) and writes the notes into that inbox directly, so the Studio Tn tap mirror is not fed for such
clips. The CLIP view's DEVICE page lists the instrument's published rows (`instrument_settings`/`instrument_shapes`).

`Clip.auto` holds lanes: `AutoLane { param, dev, points: [(beat, value)], curves: [Linear|Hold|Smooth] }`. `param` is a
built-in (volume, pan, sends, Mod 1-4) or `Dev`, in which case `dev` is the label of an instrument dial and the values are
the dial's 0..1 place on its range. The engine evaluates every lane per block by clip phase (no allocation); built-in
lanes override the fader/pan/send or publish a Mod value, dial lanes publish `Link::dev_val`. The UI thread steers the
instrument closed-loop: the note bus only takes "step dial i by n clicks", so `device.rs` learns each dial's click size from
the published position, sends clicks, and waits for the answer. Old files (points as plain tuples, no `curves`/`dev`) load as
linear lanes; on load every lane is clamped (finite, in the clip, in range, sorted, <= 1024 points, <= 32 lanes per clip).

The AUTO page is a breakpoint editor (`ui/lanes.rs`): tap adds, drag moves, tap deletes; snap, per-lane zoom, shapes,
presets, record (samples collected during one pass, smoothed and thinned by `thin_samples`). Every edit is an undo step
(a drag is one). The velocity lane under the roll edits note velocity (`G::Vel`).

## Projects, autosave, export

Projects live on the SD card at `<sd root>/projects/<name>.studio/`
(`project.json` plus `audio/<id>.wav`, 32-bit float mono). SAVE writes
atomically and prunes sound files the project no longer uses. A changed
project autosaves every 30 s to `<saves>/studio/autosave.studio` (`saves/`
in the repo, or `PORTAMAX_SAVES_DIR`).

Why two folders: projects are files on the SD card, so they follow
`PORTAMAX_SD_DIR` (default `sd/` in the repo, with `samples/` beside
`projects/`), while autosave and every other app's saves follow
`PORTAMAX_SAVES_DIR`. Moving one does not move the other on purpose: a real card
and the device's own storage are different places. Screenshot and demo runs that
save projects should set both. (The tests that save set `PORTAMAX_SD_DIR` to a
scratch folder, so a test run no longer litters `sd/projects`.) A missing sound file loads as silence and says so.

Exports run offline through the same engine on a worker thread and write
24-bit stereo 48 kHz WAV into the project's `exports/` folder: MIXDOWN
(the arrangement through returns and master, with a reverb/delay tail), STEMS
(one WAV per audio track that has arrangement clips), a single CLIP (one
pass). Note clips export as a standard MIDI file.

**Note tracks in audio.** The instrument is a live app, so the offline render
cannot play it. BOUNCE (Clip view, note clip) does it live instead: it picks an
audio track with that slot free (preferring one already listening to the
instrument), points it at the instrument's audio output, arms it, and starts the
take and the note clip together on the next bar line, for the clip's length in
bars (rounded up). The result is an ordinary audio clip that loops, so it is in
the mixdown and stems once placed on the arrangement. It needs the instrument
set (PLAYS INTO), an audio source of the same name on the bus, and CNT-IN off
(the take and the clip must start together).

## What is covered and what is not

Covered: session grid with queued launch, scenes, stop clip/track/all, record
into slots (audio and notes), note and audio overdub, bounce note clips to audio, track
names, tap and dial tempo, time signature (x/4 and x/8, the stepper on SESSION), metronome with count-in, loop region, global and
per-clip quantize, note editor, audio trim/gain/reverse/warp, mixer with two
returns, master and meters, arrangement record/play/move/split/dup/delete/loop,
automation (vol, pan, sends, 4 mod lanes; record, clear, cut), undo/redo, save/load, autosave,
exports, Mixer arming, Patch map visibility.

Not covered, said plainly:

- **No time-stretch.** Warp is resampling, so pitch follows tempo. Unwarped
  clips play at their recorded speed.
- **Audio overdub** is one pass per press, summed into the clip (a new sound,
  so undo restores the old one). An unwarped clip is lined up by time from its
  loop start, so it can drift against the beat if the clip's length is not its
  sound's length.
- **Note tracks are not in the Studio's mixdown or stems** (their sound is made by
  the instrument app). Bounce them to audio clips (above) or export `.mid`.
- **Note timing** is block accurate (instruments read notes once per UI
  frame), not sample accurate; audio launches are sample accurate.
- The first ~1 UI frame of a freshly recorded loop's first pass is skipped.
- Free-length recordings stop at 16 bars (the longest clip); the stepper says so.
- Time signatures are 2-7 over 4 and 2-12 over 8 (tap the middle of the signature
  stepper to flip 4 / 8). The metronome clicks every quarter note and accents the
  bar line, so 6/8 has no eighth-note click.
- A dial lane steers by clicks, so it lags a very fast sweep and cannot set a dial to an exact value; a dial that is
  at its end or read-only is left alone for a while.
- A clip with its own instrument does not feed the Studio Tn tap (the Studio's own recorder/monitor of that track).
- The picture in the CLIP header is the app's manifest `icon`; an app without one shows its initial.
- Arrangement: no copy between tracks by drag, no zoom by pinch, clips snap to
  bars (a bar being the signature's).

## Real-time check

`apps::studio::tests::the_audio_path_never_allocates_or_frees_...` installs a
counting global allocator in the test binary and arms it around
`StudioProcessor::process` only (UI work between blocks is outside it). The scenario
plays note and audio clips, records audio, notes and an audio overdub from live
sources, runs the metronome with a count-in, records automation, launches scenes,
changes tempo, records and plays the arrangement with a loop, and edits, undoes
and deletes under playing clips: zero allocator calls (allocations, frees and
reallocations) on the audio thread. The rest of the rule (no blocking) is by
construction: `Engine::block` only uses `try_lock` (the audio-bus tap), atomics and
the two lock-free rings; the CPU test runs the full engine.

## Note tracks in mixdown and stems

BOUNCE renders audio clips and the master only. Note tracks drive live apps, which cannot be rendered offline, so they are left out. The export status names the tracks left out; record them to an audio clip to include them.
