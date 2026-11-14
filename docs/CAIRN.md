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

## Files

`src/apps/cairn/`: `model.rs` (project data), `engine.rs` (audio and offline render), `ideas.rs` (generators, starters, song
builder), `ui.rs` and `views.rs` (screens), `files.rs` (slots and export), `mod.rs` (the app), `tests.rs`.
Saves are per copy (`save_key("cairn")`).
