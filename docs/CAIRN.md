# Cairn: a studio for beginners

Cairn is the app for someone who has never made music on a machine. Open it, tap PLAY, and a loop is already
playing. Tap IDEA for a new part. Tap BUILD A SONG and the loop becomes a song. Tap EXPORT and there is a WAV on the card.

**Name.** A cairn is a stack of stones: loops stacked into sections, sections stacked into a song. The name is in no
other app (searched in `src`, `apps`, `docs`, `assets`, `examples`, AGENTS.md) and is not a DAW or a music product I know of
(not Ableton, FL Studio, GarageBand, Logic, Reaper, Cubase, Bitwig, Reason, Studio One, Pro Tools, Cakewalk, Ardour, LMMS,
Maschine, Koala and so on). The id is `cairn`. The existing `studio` app is a mini Live-style tool and stays as it is.

## The screens (one at a time, tabs along the top)

Always on screen: PLAY/STOP (big), REC, UNDO, REDO, tempo - and +, and the five tabs LOOP, SONG, MIX, SETUP, FILE.
Touch targets are 48 px or more, text 14 px or more. Colour means a track or a state; the rest is graphite.

- **LOOP.** Six tracks in a row: BEAT, PERC (two drum tracks, four lanes each), BASS, CHORD, LEAD, PLUCK. Tap a track
  to select it; tap the selected track again to mute it. IDEA writes a new part for the selected track in the key and the
  feel (every tap is a different one). BAR flips between the bars of the loop, UP/DN scroll the notes, CLEAR empties the
  track (UNDO brings it back), SOUND cycles the drum kit or the track's four sounds. The grid is 16 steps by 4 rows:
  tap a square to add or remove a note, drag to paint. Under it: on drum tracks four pads, on melodic tracks eight keys of
  the scale with OCT- and OCT+. REC then keys records into the loop, snapped to the sixteenth, adding to what is there.
- **SONG.** A row of blocks, each a scene (A to F) with repeats, a label (INTRO, VERSE, CHORUS ...), an optional FILL
  and RISER. Move, repeat, copy, delete. BUILD A SONG takes the loop on screen as the verse and writes intro, chorus,
  break and outro around it (mutes by section, fills, riser, crash), then plays it. SONG/LOOP switches what PLAY plays.
- **MIX.** A fader per track with mute and solo, and three macros: SPACE (room), GRIT (drive and crush), SWEEP (low-pass
  left of centre, high-pass right of it), plus the master volume.
- **SETUP.** Key (12), scale (BRIGHT, MELLOW, DUSKY, FLOATY, EASY BRIGHT, EASY DARK), feel (STEADY, BROKEN, HALF, BUSY,
  SPARSE, SHUFFLE), loop length (1, 2 or 4 bars), SURPRISE ME.
- **FILE.** Eight starters (Sunrise Walk, Night Shift, Paper Boats, Slow Orbit, Copper Street, Glass Rain, Rooftop,
  Tidepool), four save slots plus AUTO (kept every few seconds and on leaving), NEW, EXPORT to the card's `exports` folder.

A coach line at the bottom of the screen shows a short tip once per situation; it can be switched off in the app's menu.

## Wrong notes are impossible

Melodic notes are stored as **scale degrees**, not pitches. The key and scale only decide which pitch a degree is, so
changing the key moves the song with it. A MIDI keyboard is snapped to the nearest degree. A test runs every idea
generator over every scale, feel, length, progression, seed and key and fails on any pitch outside the scale.

## What it reuses, and what it does not (honest)

- Drums: the Analog Drums voices and kits (BEAT, PERC), bass: the Acid Lab bass voice, room: the shared room, limiter: Acid Lab's,
  WAV: the Studio app's 24-bit writer, clock: the shared `Transport` (own tempo, or Follow), scales: `music_scales`.
- **CHORD, LEAD and PLUCK use a small six-voice poly I wrote from Acid Lab's oscillator and ladder filter.** It is not a
  full synth engine. Dread was considered and rejected as too heavy for a beginner app.
- The shared preset bank (`assets/presets`) is not used; the starters are built into the app.
- No allocation or lock on the audio thread: the project is copied into atomics (`engine::Shared`); the screen thread owns
  the plain data and the undo history (64 steps, one per gesture or per recording take).

## Not delivered

- No sample or voice recording slots: six fixed tracks.
- No per-note length editing (lengths come from the idea or the track's default), no pan control, no project renaming.
- No arrangement of individual tracks over time, only scene blocks.
- Nothing was heard by ear and nothing ran on the device hardware. Tests check structure, key, level and export validity,
  not taste. The sounds, the balance of the starters and the fills are untuned.

## On the SNAP (320x240, keys only)

The SNAP is the Rove's pocket sibling: a 2.4 inch screen of 320x240, 16 pads, no touch, no stick, no D-pad, no knobs.
`CairnApp::layout` is `ROVE` (the default, unchanged) or `SNAP`; both apps share `src/snap_input.rs` (the key mapper: SHIFT
chords, auto-repeat, HOME tap or hold) so they cannot disagree. **Everything below was drawn and tested in the simulator
only. It has never run on the SNAP, and nothing was heard on it.** In the simulator SHIFT is L1, HOME is R1, the soft keys
are the four top buttons, `-`/`+` are the first control, PLAY is its press and REC is the second control's press: a stand-in
for the real keys, which the device driver will fill into `Keys` directly.

| Key | Does |
|---|---|
| pad (LOOP) | a step on or off in the edit row; with KEYS on, a note of the key (bottom-left lowest, top-right highest) |
| `-` / `+` | the value of the view: LOOP the edit row, SONG the repeats, MIX the level, SETUP the row's value, FILE the pick |
| F1 to F4 | the four labels along the bottom (they change with the view; SHIFT shows the second set) |
| SHIFT + pad | the second job of the pad (the screen shows the map while SHIFT is held) |
| HOME tap / hold | next view / the app browser; HOME with `-` or `+` is the volume |
| SHIFT + HOME | the view before |
| PLAY, REC | always on screen with the tempo; SHIFT + PLAY mutes the track, SHIFT + REC is ACT (the pad commands) |

Soft keys per view (second set with SHIFT): LOOP IDEA, TRACK, UNDO, BUILD (CLEAR, SOUND, REDO, KEYS or STEPS); SONG BUILD,
ADD, COPY, DELETE (PLAY SONG, EARLIER, LATER, UNDO); MIX PREV, NEXT, MUTE, SOLO; SETUP ROW, SURPRISE, UNDO, REDO; FILE OPEN,
SAVE, EXPORT, NEW. Labels are at most 9 characters (the four cells are 78 px wide at 14 px text).

Key presses (checked by `snap_tests::the_press_counts_the_docs_quote_are_the_press_counts_of_the_code`): hear the loop 1,
a new idea for BASS 3, one step on the snare row 2, record eight notes 10 (REC, 8 pads, REC), build a song and hear it 1,
change the key 4, save to a slot 3, export a WAV 3.

Size: the compact frame is a list of about 60 cells, built each frame on the screen thread (no new audio memory). The
audio engine is unchanged. CPU on the SNAP's 550 MHz Cortex-M7 is **unmeasured**; the app's RAM on the device is unmeasured
too (the project is a few KB; the per-voice poly state is the larger part).

## Files

`src/apps/cairn/`: `model.rs` (project data), `engine.rs` (audio and offline render), `ideas.rs` (generators, starters, song
builder), `ui.rs` and `views.rs` (screens), `files.rs` (slots and export), `mod.rs` (the app), `tests.rs`.
Saves are per copy (`save_key("cairn")`).
