# Runnel: a tracker

Runnel is a tracker for the Rove: a vertical grid where each column is a track and each row is a sixteenth note. A cell
holds a note, an instrument slot, a volume and one effect command. Patterns of 16, 32 or 64 rows are chained into a song
order and played by the project clock. It opens on a song: one tap on PLAY is music.

**Name.** A runnel is a small channel that water runs down; the song runs down eight of them. The name is in no other
app (searched in `src`, `apps`, `docs`, `assets`, `examples`, `attic` and AGENTS.md) and is not a music product I know of.
The id is `runnel`. The design, the screens, the words and the code are original; no other tracker's name, screen or layout
was copied.

## The idea in one minute

1. Tap **PLAY**. A starter song plays (Coal Road, Slow Tide, Tin Garden; FILE has them and a blank one).
2. The cursor is one field of the grid. The D-pad moves it, **+** and **-** (the first knob) change what is under it, and
   a line at the bottom says in plain words what the cell is.
3. A pad plays a note. With **REC** armed a pad also writes it: stopped, at the cursor (the cursor then moves down by the
   edit step); playing, at the playhead, snapped to the nearest row.
4. Everything can be undone (**UNDO**, **REDO**, or SHIFT + pad 5 and 6).

## The grid

Eight tracks side by side; each track's column has five fields: **NOTE** (C-5 is middle C; the strip above can show degrees
of the song's key instead, `3-5` in the key and `3#5` out of it), **INST** (the instrument slot 1 to 8, blank means the last
slot above still plays), **VOL** (0 to 64, blank means the instrument's own) and the effect **CMD** and **PARAM**. A track
plays one note at a time.

Effect commands, six ticks to a row (the line under the grid explains the one under the cursor):

| Letter | Name | What it does |
|---|---|---|
| S | SLIDE | glides into the note; the parameter is how many ticks it takes |
| A | ARPEGGIO | steps through the root, then +hi and +lo semitones (the two digits of the parameter), repeating |
| R | RETRIGGER | plays the note again every N ticks (low digit, 1 to 5), each repeat quieter (high digit) |
| P | CHANCE | plays the note only some of the time (the parameter over 255 is the odds) |
| K | CUT | ends the note after N ticks |
| D | DELAY | starts the note N ticks late |

The strip above the grid is eight more fields: PAT, LEN (16, 32, 64), BPM, SWG (swing, up to 40 % of a row), STEP (rows the
cursor moves after a note is entered), OCT (the octave of pad 1), PADS (KEY plays only notes of the key, ALL every semitone)
and SHOW (notes or degrees).

## Screens

PATTERN, SONG, SOUND, MIX and FILE, as tabs and as F1 (NEXT VIEW).

- **PATTERN**: the grid. F2 BLOCK starts a selection, the cursor stretches it, F3 COPY (SHIFT: CUT), F4 PASTE (SHIFT:
  MIX-IN, which writes only the filled cells). On a selected block, + and - transpose the notes (SHIFT: an octave). Insert
  row and delete row shift every track.
- **SONG**: the order list (up to 64 entries), ADD, DELETE, MOVE UP and DOWN, NEW PAT (a fresh empty pattern after the
  cursor), COPY PAT, and PLAYS: THE WHOLE SONG or ONE PATTERN (the edited pattern loops).
- **SOUND**: eight instrument slots per track. Kinds: DRUMS (the 16 Analog Drums voices), BASS (Acid Lab's bass), KEYS, LEAD,
  PLUCK (Cairn's six-voice poly, four sounds each). Each slot has patch, volume and tune. A pad plays the slot being edited.
- **MIX**: per track a fader, meter, pan (UP and DOWN), MUTE and SOLO; the shared room (SPACE) and MASTER.
- **FILE**: the starter songs, five save slots, SAVE, LOAD, NEW SONG, EXPORT WAV. The project is also kept as the AUTO slot a
  few seconds after each change and when you leave the app.

## Without touch (the Romp has none)

| Key | Does |
|---|---|
| D-pad left / right | next field (SHIFT: next track) |
| D-pad up / down | row (SHIFT: 16 rows) |
| first knob, or `-` / `+` | change the value under the cursor (SHIFT: bigger steps) |
| first knob press | PLAY / STOP |
| second knob | tempo; second knob press: REC |
| L1 (hold) | SHIFT: the pads become the legend |
| pads | play a note (a drum slot on a drum instrument), write it with REC armed |

The legend (SHIFT + pad, row by row): NOTE -1, NOTE +1, CUT, MIX-IN / UNDO, REDO, NOTE OFF, CLEAR CELL / NEXT VIEW, BLOCK,
COPY, PASTE / INSERT ROW, DELETE ROW, MUTE TRACK, SOLO TRACK. In SONG the pads of the first row are MOVE UP, MOVE DOWN,
COPY PAT and PLAYS, and ADD, DELETE and NEW PAT replace BLOCK, COPY and PASTE. The OS owns F1 to F4 on the Rove, so the four
soft keys are on-screen buttons and the legend's pads do the same jobs.

## Sound

Reused, not new: the Analog Drums voices and kits, Acid Lab's bass and limiter, Cairn's six-voice poly (its sounds and its
bend), the shared small room. Stop fades the voices in 30 ms and then kills them, so a stop is silence. The audio thread
takes no lock and allocates nothing: the project reaches it as atomics (a step is one 64-bit word), all voices are made
in `Engine::new`.

## Files

Saves are in `saves/runnel` (a second copy of the app: `saves/runnel-2`; `util::saves_dir()`, `instance::save_key`): `auto.json`
and `slot1.json` to `slot5.json`, written to a temporary file and renamed. WAV export renders the whole order list once
(plus a 2.5 s tail) offline on a worker thread, 48 kHz, 24-bit stereo, with Cairn's writer, to `exports/` of the SD root.

## Layouts

`ui.rs` has a `Layout`: `ROVE` (800x480, panel 784x360, touch) and `ROMP` (320x240, no touch). `RunnelApp::layout` picks
which the panel draws. The Romp layout exists for the PATTERN screen only (`compact_frame`: three tracks at a time, ten
rows, 14 px text, the soft keys as a line of text); the other screens say they have none yet. **It has been drawn in the
simulator only and never run on the device** (the Romp skin is on the unmerged branch `claude/pocket-os`, not on main).
The picture `tracker1-romp-320x240-MOCK-untested-on-device.png` shows it.

Touch sizes: every button is at least 48 x 48 at 800x480 and text is never under 14 px. Two things are smaller and are also
reachable by keys: the grid (one touch zone, 18 px rows; a tap picks the row, the 48 px UP and DN buttons nudge) and the
strip of eight fields above it (20 px high).

## What is missing, and what was not heard

- **No sample playback.** The sampler's engine is not reusable in a few lines; SOUND has no sample kind.
- The shared preset store is not used: a Runnel project is a song, not a patch; instruments are four-sound families.
- A track is monophonic (the last note ends the one before).
- No per-note length (use NOTE OFF or CUT), no pattern names, no rename of the song on the device.
- Nothing was heard by ear, and nothing was run on the Rove or the Romp. The tests check timing, the six effects, silence
  after STOP, the WAV, saves and every screen; whether it sounds good is unjudged.
- The Romp layout is a mock (above).
