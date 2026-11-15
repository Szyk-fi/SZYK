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

## Without touch (the Rove's own keys)

On the Rove the D-pad, the two controls, L1 (SHIFT) and the pads drive the grid:

| Key | Does |
|---|---|
| D-pad left / right | next field (SHIFT: next track) |
| D-pad up / down | row (SHIFT: 16 rows) |
| first control, or `-` / `+` | change the value under the cursor (SHIFT: bigger steps) |
| first control press | PLAY / STOP |
| second control | tempo; its press: REC |
| L1 (hold) | SHIFT: the pads become the legend |
| pads | play a note (a drum slot on a drum instrument), write it with REC armed |

The legend (SHIFT + pad, row by row): NOTE -1, NOTE +1, CUT, MIX-IN / UNDO, REDO, NOTE OFF, CLEAR CELL / NEXT VIEW, BLOCK,
COPY, PASTE / INSERT ROW, DELETE ROW, MUTE TRACK, SOLO TRACK. In SONG the pads of the first row are MOVE UP, MOVE DOWN,
COPY PAT and PLAYS, and ADD, DELETE and NEW PAT replace BLOCK, COPY and PASTE. The OS owns F1 to F4 on the Rove, so the four
soft keys are on-screen buttons and the legend's pads do the same jobs. This is unchanged.

## On the SNAP: a tracker with no D-pad

The SNAP has 16 pads, `-` and `+`, four soft keys F1 to F4 (named by the screen), SHIFT, HOME, PLAY and REC. No stick, no
D-pad, no touch. A tracker needs a cursor in two dimensions, so the soft keys are the cursor, and the pads, which a tracker
needs for notes, are only a map of the pattern while SHIFT is held. **Simulator only: it has never run on the SNAP and
nothing was heard on it.** (Simulator stand-ins: SHIFT is L1, HOME is R1, the soft keys the four top buttons, `-`/`+` the
first control, PLAY its press, REC the second control's press. `snap_input::Keys` is what the device driver fills.)

| Key | Does |
|---|---|
| F1 / F2 | UP / DOWN one row (held: repeats). UP from row 0 enters the strip above the grid, DOWN leaves it |
| F3 / F4 | LEFT / RIGHT one field (past the last field: the next track) |
| `-` / `+` | change the value under the cursor |
| SHIFT + `-` / `+` | previous / next track (the three-track window follows) |
| SHIFT + pad | jump to a row: the 16 pads are the pattern in 16 equal parts, the screen shows the row numbers |
| SHIFT + F1 / F2 / F3 / F4 | BLOCK (mark), COPY, PASTE, UNDO |
| pad | play a note (a drum slot on a drum track); with REC armed it is written at the cursor and the cursor steps down |
| SHIFT + REC | ACT: the screen shows a map of commands; the next pad runs one (below) |
| SHIFT + PLAY | MUTE the cursor's track |
| HOME tap / SHIFT + HOME | next / previous view; HOME hold: the app browser; HOME + `-` / `+`: volume |
| PLAY, REC | on screen with the tempo at all times |

ACT map, by pad (top-left first): NOTE OFF, CLEAR, INSERT, DELETE / REDO, CUT, MIX-IN, SOLO / NOTE -1, NOTE +1, TEMPO -,
TEMPO + / PAT -, PAT +, LEN, STEP. Any other key closes the map and does its own job.

Why this scheme. Moving by one row at a time is what a tracker does most, so it gets the two keys nearest the screen's
labels and auto-repeat. The long moves are the part a four-key cursor does badly, so the pads become a jump map (a pad is
1/16 of the pattern, so any row is at most 2 presses away, and the nearest row is within pattern length / 16). Tracks are
three at a time on a 320 px screen, so track moves live on SHIFT + `-`/`+` and the window scrolls. The note pads stay note
pads because the SNAP's pads are its instrument. Commands (rare, but many) sit behind one ACT key rather than a SHIFT
chord per pad, so SHIFT + pad can be the jump map. A first design that put the jump on `-`/`+` was clumsy for values and was
dropped.

Key presses, counted by `snap_tests::the_press_counts_the_docs_quote_are_the_press_counts_of_the_code` (a press is one key
going down; SHIFT held across several keys is one chord, but a chord counts as the two keys):

| Job | Presses |
|---|---|
| move to a row 40 away (64-row pattern) | 2 (SHIFT + pad 11) |
| move to the next track | 2 (SHIFT + `+`) |
| enter eight notes | 10 (REC, eight pads, REC) |
| change an effect and its value | 10 (RIGHT x3, `+` x2, RIGHT, `+` x4) |
| copy four rows and paste them eight rows down | 11 (BLOCK, DOWN x3, COPY, jump, PASTE, each chord 2) |
| chain a new empty pattern | 2 (HOME, NEW PAT) |
| chain pattern 05 again | 7 (HOME, ADD, `+` x5) |
| undo | 2 (SHIFT + F4) |
| save and export a WAV | 4 (SHIFT + HOME, SAVE, EXPORT counted from the pattern view) |

The tests also walk every view by keys alone, make a pattern and a song, save, export a WAV and load it back.

RAM: the project is one 64-bit word per step, 8 tracks x 64 rows x 8 patterns at most (about 32 KB), the undo history is
extra. CPU on the SNAP's Cortex-M7 is **unmeasured**.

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

`ui.rs` re-exports the shared `Layout` (`src/snap_input.rs`): `ROVE` (800x480, panel 784x360, touch, 8 tracks of 18 px rows)
and `SNAP` (320x240, no touch, three tracks of ten 15 px rows). `RunnelApp::layout` picks which the panel draws. The SNAP
has a compact screen for every view (PATTERN, SONG, SOUND, MIX, FILE: `snap_views.rs`) with the same chrome: PLAY, REC and
the tempo on the first line, what the cursor is on in two lines at the bottom, and the four soft-key labels. Text is 14 px
or more, nothing leaves 320x240, labels are at most 9 characters (the cells are 78 px). **Drawn in the simulator only, never
run on the device** (the SNAP skin is on the unmerged branch `claude/pocket-os`, not on main). The pictures are
`progress-shots/snap1-runnel-*.png`, labelled as simulator pictures.

Touch sizes: every button is at least 48 x 48 at 800x480 and text is never under 14 px. Two things are smaller and are also
reachable by keys: the grid (one touch zone, 18 px rows; a tap picks the row, the 48 px UP and DN buttons nudge) and the
strip of eight fields above it (20 px high).

## What is missing, and what was not heard

- **No sample playback.** The sampler's engine is not reusable in a few lines; SOUND has no sample kind.
- The shared preset store is not used: a Runnel project is a song, not a patch; instruments are four-sound families.
- A track is monophonic (the last note ends the one before).
- No per-note length (use NOTE OFF or CUT), no pattern names, no rename of the song on the device.
- Nothing was heard by ear, and nothing was run on the Rove or the SNAP. The tests check timing, the six effects, silence
  after STOP, the WAV, saves and every screen; whether it sounds good is unjudged.
- The SNAP layout is simulator-only (above); its key scheme was measured in press counts, not tried by hand.
