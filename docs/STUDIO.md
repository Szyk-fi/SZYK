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

## Inserts, keys and modulators (Studio v2, engine half, 25 Nov 2026)

Concept: `concepts/studio-wide-v2/studio-wide-v2-concept.md`. Branch `studio-v2`. This is the part that needs no new screen; the
five-panel wide canvas (SOURCE | LOOPS | FX | MOD | ARRANGE) waits for the shared Pan mechanism (see "Not done" below). Everything here is
driven from `Studio` methods (`chain.rs`) and tested headless against the real engine.

**Insert chain** (`insert.rs`). Every track has up to 4 inserts (`SLOTS`), before the strip (fader, pan, sends). Kinds: FILTER (state
variable, low / high / band pass), DRIVE (tanh with tone and level), CRUSH (bit depth and sample-rate reduction), EQ (low shelf 120 Hz,
peak 200 Hz to 5 kHz, high shelf 6 kHz, plus or minus 12 dB), SQUEEZE (compressor, soft knee, 1 to 20 : 1), GATE (hysteresis, hold,
range to -80 dB), LIMIT (instant attack, never passes its ceiling) and CHORUS. Each has four parameters, all 0..1 in the file, shown as
real units by `insert::show`. The sends (reverb, delay) are unchanged and come after the chain. An insert that is off costs nothing and
is bit for bit the dry signal; a kind change in a slot resets its state; NaN, infinity and runaway values are scrubbed at the insert's
output. The chain is stored per track (`Track.fx`, optional in the file), so a FORMAT 1 project without it loads unchanged.

**Keys (sidechain).** SQUEEZE and GATE take a KEY: `Own` (their own signal), `Track(n)` (another track's signal, read before any insert
of its own) or `App(name)` (an app's AudioBus buffer, one buffer per insert, read with `try_lock`; a missed lock reads as silence for that
block). A key is only read. Rule from `AUDIO_PATHS.md`: an app that a processor reads leaves the Mixer unless MONITOR is DIRECT. The Studio
is not a processor (`registry::is_processor` is false: category `utility`, no audio input), so a key read never closes the keyed app's dry
path; this is a test (`the_studio_is_not_a_processor...`), and so is "the kick is bit for bit the same with and without a key reading it".
A note track has no audio of its own: `Track.tap` names the app it is heard through (read-only AudioBus buffer), and that buffer is what a
key, FOLLOW and ENV read for that track. Reading wakes the app (the pump reads its source), like arming does.

**Modulators** (`modsrc.rs`). Five per project, made on the audio thread once per block: LFO 1 and LFO 2 (sine, triangle, saw, square;
free in Hz or locked to the beat, `beats` > 0), RANDOM (sample and hold, free or tempo locked, slew 0..1; fixed seed, so it repeats),
ENV (attack and decay; fired by a note-on on a note track or by a hit above 0.1 on an audio track) and FOLLOW (the level of one track,
fast up, `smooth_ms` down). Values 0..1. They are ModBus sources `Studio: LFO 1`, `Studio: LFO 2`, `Studio: RANDOM`, `Studio: ENV`,
`Studio: FOLLOW` (declared in the manifest), so any app's dial can take them from its own mod sheet as well.

**Routes.** `ModSetup.routes` (at most 32): source -> target, signed depth -1..1. Sources: the five, or any outside ModBus source (at most
8 distinct per project, e.g. Pam's Workout Ch 3, Marbles, Tides). Targets: a track's volume, pan, send A or B, an insert's parameter (the
audio thread applies these itself, so they are sample-block exact and cost nothing on the UI thread), or any app's modulation input on
the ModBus (a `ModCable` per route, written each UI tick, so it adds to the dial and to every other cable on it). LFO 1, LFO 2 and RANDOM swing around the
setting (`depth * (2 v - 1)`); ENV, FOLLOW and outside sources push from it (`depth * v`). A route is an offset: the setting itself is never
overwritten, and removing the route puts the control back exactly (tested). Removing, moving or reordering an insert takes or renumbers
the routes that name it. **LEARN** (`learn_start`): the next control that moves becomes the target: any Studio fader, pan, send or insert
knob, or an app input that something moves on the ModBus. An app's own knob does not announce itself on the ModBus, so those are picked by
name (`set_route_dst` / `mod_inputs`), not learned.

**Manifest tags.** `studio_tag` in each instrument's manifest: `drums`, `bass`, `synth`, `sampler`, `vocal`, `audio-in` (`manifest::STUDIO_TAGS`).
69 apps are tagged; every instrument that makes sound must carry one and every tag must be used (test in `manifest.rs`). An app without a
tag shows under ANY APP in the SOURCE picker.

**Tests** (`chain_tests.rs`, `insert.rs`, `modsrc.rs`, `manifest.rs`): per-kind DSP (filter modes, drive, crush levels, EQ gains, squeeze,
gate, limiter ceiling, chorus), garbage and extremes (no NaN), a kick ducking a pad through a track key and through an app key, the kick
unchanged, bypass bit exact, a chain of four and undo, CPU (8 tracks x 4 inserts, mean and worst per block, printed), LFO to a fader, to an
insert parameter, to an app input and its release, an outside source driving a route, ENV and FOLLOW, LEARN (fader, knob, bus input),
renumbering, save and load, an old project without any of the new fields, a damaged project that tries to overfill the chain.

**Not done in this half:** the five panels and their pictures; the SOURCE picker's one-step "notes in AND audio from" and NEW COPY; the
arrangement's scenes lane, mod lane and mini-map; project functions behind a long press on the title. Offline export (`persist::render`) runs the inserts and
the built-in modulators; an `App` key reads silence there (the apps are not running), so a keyed compressor does nothing in a
mixdown. Nothing was heard on hardware and the CPU figures are this Mac only.

## The wide canvas (Studio v2, panels, 26 Nov 2026)

Studio's face is a **wide canvas** (`docs/WIDE_CANVAS.md`): five panels of 704 px with a 16 px gap, left to right
**SOURCE, LOOPS, FX, MOD, ARRANGE**. LOOPS is the panel it opens on. The shell pans the canvas (platter, slider, finger,
D-pad) and the Studio paints the 800 x 432 window (`wide.rs`: one widget list that is both the picture and the touch
map, so a button is where it is drawn). The header is fixed on every panel: the project's name, PLAY, STOP ALL,
tempo (- number +) and the status line. The track a panel works on is the cursor's track (SOURCE and FX show a row of
eight track chips; LOOPS and ARRANGE pick it from their own headers).

| Panel | What it does |
|---|---|
| SOURCE | What the selected track plays. Category chips from each app's `studio_tag` (DRUMS, BASS, SYNTH, SAMPLER, VOCAL, AUDIO IN, ANY), then a page of apps (nine at a time, NOTHING first). Picking an app sets the track's instrument and the audio output it is heard through (the tap that FOLLOW, ENV and sidechain keys read). AUDIO IN lists the apps that hear the outside (they become an audio track recording it). |
| LOOPS | The session: 8 track columns by scenes (five rows a page, the first button pages). Tap a clip to launch (an empty note slot makes a clip), a scene button launches a row, a track header selects it (tap again to stop it). Playing clips show pause bars, queued ones flash, recording is a red dot. |
| FX | The selected track's chain (four slots, EMPTY + offers the eight effects), the selected insert's four parameters as sliders, ON / BYPASS, move up / down, REMOVE, the KEY (OWN signal, any other track, any app) and the gain reduction meter, and the channel strip (volume, pan, send A, send B). |
| MOD | The five modulators (LFO 1, LFO 2, RANDOM, ENV, FOLLOW) with a live bar each, their settings as steppers, and the routes from the selected one: its target, a depth slider (-100 to +100), remove. LEARN on a modulator arms the next control that moves (any Studio fader, pan, send, insert slider, or an app's modulation input); tapping a route's name re-learns its target. |
| ARRANGE | REC, PLAY, LOOP, zoom (8, 16, 32, 64 bars), scroll, and a lane per track with its clips on a bar ruler and the playhead. |

**Project functions** sit behind a long press (0.6 s) on the project's name: NEW PROJECT, OPEN (a page of the projects
on the card), SAVE, SAVE AS NEW, EXPORT MIX, EXPORT STEM (the selected track), EXPORT MIDI (the cursor's clip), CLASSIC
VIEW and CLOSE. The sheet covers the window (no slider, no panning under it).

**Classic views.** The five classic views (SESSION, CLIP, MIXER, ARRANGE, FILE) are unchanged and still do everything
the panels do not (clip editors, automation, the on-screen keyboard to rename, punch, templates). CLASSIC VIEW in the
project sheet shows them; R1 steps through them and past FILE returns to the wide canvas.

**Keys.** The pads work as before (the 4 x 4 launch window of the cursor). D-pad LEFT / RIGHT turn the **focused dial**,
the slider touched last (an insert parameter, a route's depth or a strip fader); at the end of its range, or with none
focused, they hop a panel. UP / DOWN pick the track, SELECT launches the cursor's clip, L1 + LEFT / RIGHT is the tempo.
The Pan settings (turns per panel, direction, momentum, detents) are the last four rows of the Controls page.

**Not in this version.** A scene lane and a modulation lane on ARRANGE (modulation lives on MOD); renaming from the wide
canvas (CLASSIC VIEW has the keyboard); the Pan settings are not saved with the project; the hold-modifier of the Pan
mechanism is not wired (see `docs/WIDE_CANVAS.md`).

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
