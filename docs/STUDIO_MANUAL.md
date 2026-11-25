# Studio user manual

Studio is the clip launcher, recorder, mixer and arranger on the Portamax. It works on a grid of
**8 tracks x 16 scenes**. Every claim below was checked against the code in `src/apps/studio/`
(`ctl.rs`, `ui.rs`, `views.rs`, `mod.rs`, `model.rs`, `engine.rs`, `persist.rs`) and the tests in
`src/apps/studio/*tests*.rs`. The design notes and the data model are in `docs/STUDIO.md`; this page is
for playing it.

Contents: 1 Opening it, 2 The screen, 3 Ideas you need, 4 Controls (touch, buttons, pads),
5 The five views, 6 Step-by-step examples, 7 Ports and routing, 8 Saving, loading, exporting,
9 Limits, 10 Troubleshooting, 11 What Studio does not do.

---

## 1. Opening it

- Home tile **STUDIO** (the fourth tile), or the Studio entry in the app list.
- The bottom function bar (F1 to F4) is the device's own and works in Studio like everywhere else:
  **F1 HOME**, **F2 PADS: &lt;layer&gt;** (cycles what the 16 pads do in the current view), **F3 PLAY or STOP**
  (the Studio's transport), **F4 MIXER** (opens the Mixer app).
- Leaving Studio does not stop it: while a clip is playing, recording or queued, or an export is running, Studio asks the
  shell to keep its audio running, so music continues in other apps. Notes you are holding on the pads are released when you leave.
- Studio saves nothing by itself except a safety copy (section 8). Use the FILE view to save.

## 2. The screen

The panel is one 784 x 360 drawing area. Every button is a touch target; the same actions are also reachable
from the pads and the D-pad (the hint line at the bottom of the device says what the D-pad does in the
current view).

### The top bar (every view)

Left to right:

| Control | What it does |
|---|---|
| **SESSION CLIP MIXER ARRANGE FILE** | the five views (the lit one is the current view) |
| **PLAY / STOP** | starts or stops the shared clock. Shows STOP while running. Other apps play with it only if their **Transport** setting is *Follow* (Ledger, Orca, Kria, Skins, Analog Drums and Rev2 start on *Own* and are not started by Studio) |
| **REC** (red) | records what you launch and stop into the arrangement (section 5.4). Stopping the transport also ends it |
| **OVR** (red) | overdubs into the clips that are playing on armed tracks (section 6.4) |
| **-**  **number**  **+** | tempo down 1 BPM, the tempo, tempo up 1 BPM. Tap the number four or more times in rhythm to **tap tempo** (a gap over 2 s starts again; the last 6 taps are averaged). 30 to 300 BPM |
| **launch quantize button** | shows NONE, 1/16, 1/8, BEAT, 1 BAR, 2 BARS or 4 BARS; each tap goes to the next one and wraps |
| **MET** | metronome click on every beat, higher click on the bar line. Lit when on |
| **UNDO / REDO** | dimmed when there is nothing to undo or redo |
| **STOP ALL** | stops every clip (at the launch quantize) |

### The status line (bottom of every view)

Left: the last message ("Recording Plaits at the next bar", "Unsaved changes. Tap again to discard them,
or SAVE first"). Right: the play position as `bar.beat`, the time signature, `rec Nb` (the record length in
bars) or `rec free`, `COUNT-IN` while counting in, and `(commands dropped)` if the engine ever missed a command
(it should not appear).

### First minute

An empty SESSION shows a welcome card with four steps. **TEMPLATES** (FILE view) starts from SKETCH (click and
count-in on), BEAT (90 BPM, swing 60) or HOUSE (124 BPM); note clips need an instrument, so pick PLAYS INTO on MIXER if
the status line says none is running. **SWING** (MIXER, strips page; also a knob row) delays the off-beat 16ths of note
clips. **NAME PROJECT** (FILE) names what SAVE writes. The knob bank (Controls page) also has the returns, metronome,
count-in, record length and arrangement loop.

**Pad layers added:** SESSION has SETUP (signature, 4/8, count-in, swing, click, quantise, colour, record length, punch,
undo); a note CLIP has PARAMS (clip length, note length, velocity, transpose, quantise, double, halve, loop, punch).
**Punch** keeps only IN..OUT of an overdub. **BOUNCE SCENE** (ARRANGE) renders the scene's note clips to audio so they reach the
mixdown. The arrangement draws what each clip holds and a level meter per lane.

## 3. Ideas you need

- **Track.** Eight of them. Tracks 1 to 4 start as **NOTES** tracks, 5 to 8 as **AUDIO** tracks. A track's kind can
  be changed on the MIXER view only while it holds no clips (the KIND button; it also resets the track's name to
  "MIDI n" or "AUDIO n").
- **Slot and clip.** A slot is one cell (track x scene). A clip is a loop in a slot. A **note clip** holds notes
  (up to 512). An **audio clip** holds a recording (mono).
- **Scene.** A row of slots. Launching a scene launches every clip in it.
- **Launch quantize.** A clip starts exactly on the next grid line (sample accurate). NONE starts it at once.
  Each clip can override the global setting (CLIP view, the button next to LOOP).
- **Note track.** Makes no sound itself. It sends notes to an instrument app (Plaits, Rings, ...) chosen with
  PLAYS INTO. The instrument's own sound reaches the Mixer, not the Studio.
- **Audio track.** Records another app's audio output for a number of bars, then loops it. It plays through the
  Studio's own output (the app **Studio** in the Mixer).
- **Returns.** Every track has two sends: **A = reverb**, **B = tempo-synced ping-pong delay**.
- **Arrangement.** A timeline per track, made of copies of clips. It is a separate thing from the session grid.
- **Transport.** Studio is a transport master: PLAY starts the device clock, and apps whose Transport is *Follow*, the Looper and ARP keep time with it. A pattern player on *Own* (the default for Ledger, Orca, Kria, Skins and Analog Drums) does not start with Studio and does not stop with it; start it in its own app, or set it to Follow. Starting an Own app never starts or stops the Studio.

## 4. Controls

### 4.1 Touch and mouse

Everything on screen can be touched. Sliders and faders follow the finger and keep following when it leaves
them. The note roll, waveform, arrangement lanes, ruler and automation strip are drag surfaces (section 5).

### 4.2 Buttons and D-pad (the device's own controls)

| Input | Effect |
|---|---|
| **R1** | next view (SESSION, CLIP, MIXER, ARRANGE, FILE, back to SESSION) |
| **L1 + R1** | previous view |
| **D-pad** | depends on the view (table below) |
| **SELECT** (D-pad centre) | SESSION: launch / stop / record the cursor slot. CLIP: launch or stop the clip. MIXER: arm or disarm the selected track. ARRANGE: play the arrangement or stop. FILE: load the highlighted project |
| **L1 + left / right** | tempo down / up by 1 BPM |
| **L1 + up / down** | steps the launch quantize |
| **L1 + SELECT** | reset: in MIXER the focused control goes back to its default (volume 0.85 = 68 %, pan centre, send 0); in CLIP the default note length (1/16) and velocity (100); anywhere else it **stops all clips and releases held notes** |
| **F2** | cycles the pad layer (its label is on the F bar) |
| **F3** | PLAY or STOP |

A gamepad's L1 + SELECT arrives as the second knob press and counts as the same L1 + SELECT.

| View | D-pad |
|---|---|
| SESSION | moves the cursor around the grid; the 4x4 pad window follows by pages of four |
| CLIP (notes) | up / down moves the pitch cursor (and scrolls the roll), left / right scrolls the roll by 4 beats |
| CLIP (audio) | up / down changes the gain by 1 dB, left / right moves the clip's end by a quarter beat |
| MIXER | up / down chooses the control (volume, pan, send A, send B), left / right changes it |
| ARRANGE | left / right moves the cursor one bar, up / down changes the track (the five-lane view scrolls to follow) |
| FILE | up / down chooses a project |

### 4.3 The 16 pads (layers by F2)

The pads are numbered left to right, top to bottom. The pad LEDs show state in SESSION (green playing, yellow queued,
red recording, blue stopped), in the CLIP steps layer (green where the cursor pitch has a note) and in MIXER.

**SESSION**
- *CLIPS*: the pads are a 4x4 window on the grid (the outline on the screen). A pad does what a tap on that slot does.
- *SCENES*: pads 1 to 4 launch the four scenes of the window; pads 5 to 8 stop the four tracks of the window; 9 PLAY;
  10 STOP ALL; 11 REC (arrangement record); 12 OVR; 13 / 14 move the window up / down by four scenes; 15 / 16 move it
  left / right by four tracks.
- *PLAY*: the pads play the notes (below).

**CLIP, note clip**
- *STEPS*: pad *n* toggles a 16th-note step: beat = first visible beat + (*n* - 1) x 1/4, at the pitch cursor, with the
  current NOTE length and VEL.
- *PLAY*: play the notes around the cursor pitch.

**CLIP, audio clip** (the layer does not matter): 1 to 4 = S- S+ E- E+ (trim start and end by a quarter beat), 5 / 6 gain
-1 / +1 dB, 7 REVERSE, 8 WARP, 9 / 10 LEN -1 / +1 bar, 11 LOOP, 12 clip quantize, 13 LAUNCH or STOP, 14 DUP, 15 EXPORT WAV,
16 DELETE.

**MIXER** pads 1 to 8 pick the track. Pads 9 to 16 act on tracks 1 to 8 by layer: *ARM*, *MUTE*, *SOLO*, *MON*.

**ARRANGE** (one layer): 1 REC, 2 PLAY ARR, 3 LOOP, 4 START (cursor and scroll to bar 1), 5 set the loop region from the
cursor, 6 PLACE CLIP, 7 DUP, 8 DEL, 9 / 10 BAR < and >, 11 / 12 zoom - and +, 13 / 14 scroll < and >, 15 UNDO, 16 REDO.
(SPLIT is touch only.)

**FILE** 1 SAVE, 2 SAVE AS NEW, 3 LOAD, 4 NEW, 5 MIXDOWN, 6 STEMS, 7 CLIP WAV, 8 CLIP MIDI, 9 UNDO, 10 REDO.

**PLAY layers** turn the pads into a 4x4 key block. In SESSION the bottom row is notes 48 to 51 (C3 to D#3) and each row
up adds 4 semitones. In CLIP the base is the cursor pitch minus 6 (never below 12). Notes are played at velocity 100.

### 4.4 A MIDI keyboard, the stick and the depth sensors

- A connected MIDI keyboard plays the **Studio Live** note source. It plays the instrument of the armed note track (or, if none is
  armed, the selected note track), and is recorded if that track records from Studio Live.
- While recording is armed (**REC** on the AUTO page, **AUTO REC** on the DEVICE page) the stick and the two depth sensors are
  dials for the lane you chose: MOD 1 records the left depth sensor, MOD 2 the right one, MOD 3 the stick X, MOD 4 the stick Y.
  With VOLUME, PAN, SEND A or SEND B chosen, the stick's Y axis moves that control of the selected track (and records it). With
  one of the instrument's own dials chosen, the first depth sensor (else the stick's X axis) moves that dial and records it.

---

## 5. The five views

### 5.1 SESSION

The grid. Columns are the eight tracks (the header shows the name, a red dot when the track is armed; tap it to select the
track). **Six scene rows show at a time** out of sixteen; **UP** and **DOWN** move four scenes. A cell shows its state:

| Cell | Meaning |
|---|---|
| dark, `o` in red | empty slot on an armed track (tap to record) |
| dim colour, `> name` | stopped clip |
| blinking, `> name` | queued: will start on the next grid line |
| bright, `# name` + a thin bar | playing, with its loop position |
| red `REC` / `REC...` | recording / waiting for the bar line |

The outlined 4x4 block is the **pad window**; the thin white outline is the **cursor** (the selected slot).
To the right of each row a **> n** button launches that scene. Under the grid, one **STOP** button per track.

**What a tap on a cell does** (it also selects the cell):

| Cell is | Tap |
|---|---|
| empty, track armed | starts recording into it (section 6) |
| empty, note track not armed | makes a new, empty note clip there (length = the record bars setting, 1 bar if it is FREE) |
| empty, audio track not armed | nothing; the status line says to arm the track |
| stopped | launches it at the clip's quantize |
| queued | cancels the launch (stops at once) |
| playing | stops the track at the global quantize |
| recording | ends the recording at the bar line |

The right-hand panel (two columns):

| Button | What it does |
|---|---|
| **EDIT** | opens CLIP for the selected clip (the status line says so if the slot is empty) |
| **NEW** | makes an empty note clip in the selected empty slot of a note track and opens CLIP |
| **REC** | on an empty slot or one that is recording: starts or stops recording as above; otherwise it does what **OVR** does (overdubs the clips that are playing on armed tracks; if none, the status line says to arm a track and launch a clip) |
| **DEL** | deletes the selected clip (undoable) |
| **DUP** | copies the clip into the next free slot of the same track (below it, wrapping to the top) and selects the copy |
| **STOP** | stops all clips (same as STOP ALL) |
| **UP / DOWN** | move the cursor and the pad window by four scenes |
| **T5-8 / T1-4** | moves the pad window to the other four tracks |
| **CNT-IN** | count-in: a new recording first plays one bar of clicks |
| **x/y stepper** | the time signature (2 to 7 over 4, or 2 to 12 over 8). Tap the middle of it to flip between 4 and 8 below the line. A bar is `top x 4 / bottom` quarter notes (6/8 is 3 quarter-notes) |

Under the buttons: the selected slot's clip name, kind (notes or audio) and loop or one-shot.

### 5.2 CLIP

Edits the selected clip. With no clip selected it says so and offers **BACK TO SESSION**.

The header shows the picture and name of the instrument the clip plays into (the app's launcher picture, or its initial),
`(THIS CLIP)` or `(TRACK)`, then the clip's track, slot, name and length, and the page tabs **EDIT / DEVICE / AUTO**
(an audio clip has no DEVICE page). Tapping the picture opens DEVICE. On the pads, F2 steps the layers: note clip STEPS,
PLAY, DEVICE, AUTO; audio clip EDIT, AUTO. Every button on these pages is at least 36 px tall.

#### EDIT

**Note clip.** The roll shows 8 beats and 8 pitches. The numbers above are beat numbers; the bar line is brighter. The
cursor pitch row is outlined.

- **Tap an empty spot** to add a note there (snapped down to a 16th). Its length is the NOTE stepper's, its velocity the VEL
  stepper's. A note it cannot hold (512 notes) says "That clip holds no more notes".
- **Tap a note** to select it (its velocity shows in VEL). **Tap the selected note again to delete it.**
- **Drag a note** to move it (time snaps to 16ths, pitch to rows). The whole drag is one undo step.
- **Velocity lane** (under the roll, one bar per note in view): press near a bar and drag up or down to set that note's
  velocity (1 to 127). A drag is one undo step.
- The right panel: **LEN** in bars (1 to 16; shortening cuts notes past the end), **NOTE** length 1/16, 1/8, 1/4, 1/2, 1 bar
  (also changes the selected note), **VEL** in steps of 8 (also changes the selected note), **QUANTIZE** (snap every note to
  a 16th), **DOUBLE** (repeat the notes to make the clip twice as long; refuses past 16 bars or 512 notes), **-12 -1 +1 +12** (transpose all
  notes), **HALVE** (cut the length in half; only when longer than 1 beat), **CLR NOTES**, **LOOP** (loop or one-shot), the
  quantize button (GLOBAL, or this clip's own value; each tap steps through NONE...4 BARS and back to GLOBAL),
  **LAUNCH / STOP**, **DUP**.
- Along the bottom: **UP / DOWN** (scroll pitch by three rows), **< / >** (scroll four beats), **BOUNCE** (section 6.6),
  **DELETE** and **EXPORT .MID**. The 16 small lights under the roll are what the STEPS pads write.

**Audio clip.** The waveform fills the left. The two bright bars are the **start** and **end** trim handles: press near one
and drag (snaps to quarter beats). Right panel: **LEN** in bars (moves the end), **GAIN** in dB (1 dB steps, -20 to +12),
**REVERSE**, **WARP** (follow the project tempo by resampling, so pitch follows tempo), **S- S+ E- E+** (trim by a quarter
beat), **LOOP**, the clip quantize button, **LAUNCH / STOP**, **DUP**, **DELETE**, **EXPORT WAV** (one pass). If the clip's
sound file was missing when the project loaded, the clip is silent and the trim buttons do nothing.

#### DEVICE (note clips)

**PLAYS INTO** picks the instrument this clip plays: **- / +** step through "follow the track" (shown as `Name (track)`) and every
instrument; **FOLLOW TRACK** goes back to the track's. A clip with an instrument of its own overrides its track's **Plays into**
(the MIXER stepper), and the session cell shows `> Name` under the clip name; the SESSION right panel has **DEV- / DEV+** for the
selected clip. The choice is saved with the clip, copies with it (DUP, PLACE CLIP) and is one undo step. If that instrument is
gone when a project loads, the clip follows its track.

Under it, the instrument's real dials, as it publishes them (**5 at a time**; **DIALS UP / DOWN** or the D-pad scroll): the name,
a slider and the value. **Drag a slider** to move the instrument's own dial; **LANE** opens that dial's automation lane in the AUTO
page (lit when the clip already has points for it). Choice and switch rows are also on the slider (left half off, right half on, or
the item along the track). Rows that are only readings show `read-only`. **AUTO REC**, then move dials while the clip plays: the move
(of one or several dials) becomes a lane per dial. D-pad: up and down pick a dial, left and right step it.
Pads: 1 to 4 pick a dial, 5 and 6 step it, 7 and 8 PLAYS INTO -/+, 9 FOLLOW TRACK, 10 AUTO REC, 11 and 12 scroll the dials, 13 LAUNCH, 14 DUP, 15 UNDO, 16 REDO.

The dial is set the only way an instrument takes edits, by clicks, so Studio steers it: it learns how far one click moves that dial
and sends clicks until the published position reaches the lane. It is a loop with a delay of a few frames: a lane can lag a very
fast sweep and a dial at its limit stops short, but a held value lands within about a click.

#### AUTO (all clips)

A breakpoint editor for one lane of the clip. The lane stepper (**- / +**) picks: VOLUME, PAN, SEND A, SEND B, MOD 1 to MOD 4,
then every dial of the clip's instrument (and any lane the clip already has, even for a dial the instrument no longer lists;
that lane is kept, shown `(silent)`, and plays again when the dial returns). Lanes of the same clip play with it and override the
control while the clip plays; MOD lanes appear on the Patch map as `Studio: Auto 1` to `Auto 4`.

- **Tap an empty place** to add a point; **drag a point** to move it (it stops at its neighbours); **tap a point** to delete it.
  The selected point (the one last added or dragged) shows its beat and value in a label and in the right panel.
- **SNAP** steps OFF, 1/16, 1/8, BEAT, BAR (the time of a point snaps; values stick to the ends and the middle of a bipolar range).
- **SHAPE** cycles the line after the selected point: LINEAR, HOLD (a step) or SMOOTH (an S curve). With no point selected it
  sets every segment of the lane.
- **Presets** fill the lane over the whole clip: RAMP UP, RAMP DOWN, TRIANGLE, SINE, SQUARE, RANDOM STEPS. The same preset tapped
  again doubles its cycles (x2, x4, x8, back to 1). RANDOM STEPS gives a new pattern each tap.
- **ZOOM - / +** shows the whole clip, 1/2, 1/4 or 1/8 of it (each lane remembers its own zoom); **< / >** scroll.
- **ADD PT** puts a point at the cursor (the thin line; the D-pad moves it) on the line, **DELETE PT** removes the selected one,
  **CLEAR** removes the lane. **UNDO / REDO** are in the right panel.
- **REC** arms recording for the chosen lane. While the clip plays, moves of the control (a fader, the stick or sensors, or a dial
  on the DEVICE page) are collected for one pass over the clip (or until you tap REC again), then smoothed and thinned into a few
  breakpoints, replacing that part of the lane. One undo step.
- Pads: 1 REC, 2 and 3 lane -/+, 4 CLEAR, 5 to 10 presets, 11 SNAP, 12 and 13 ZOOM -/+, 14 ADD PT, 15 SHAPE, 16 DELETE PT.
  D-pad: with a point selected, left/right move it in time (by the snap step) and up/down in value; with none, left/right move the
  cursor and up/down pick the lane.
- Old projects load unchanged: lanes without shapes are linear; values and times are clamped into the clip and the range on load.

### 5.3 MIXER

Two pages, switched with **PAGE** (bottom right, shows the page you are on).

**STRIPS page.** One strip per track: the name (tap = select the track), **ARM** (red), **MON** (monitor), **M** (mute), **S**
(solo) and a tall fader with a peak meter. Tracks that are not audible (muted, or shut out by a solo) are greyed. The
selected track's settings are on the right:

| Control | What it does |
|---|---|
| **KIND NOTES / AUDIO** | switches the track kind; refused while the track holds clips ("A track with clips keeps its kind") |
| **NAME** | opens the on-screen keyboard (12 characters) |
| **RECORDS FROM** (audio) | steps through "pick source", then every app's audio output on the bus (apps named Studio are left out) |
| **RECORDS NOTES FROM** (notes) | steps through the note sources: **Studio Live** first (the pads and a MIDI keyboard), then other apps' note outputs |
| **PLAYS INTO** (notes only) | the instrument app this track's notes play, or "no instrument" |
| **COLOUR n** | 1 to 8 |
| **REC n bars** | how long a new recording runs: 1, 2, 4, 8 bars or FREE (stop it yourself, 16 bars at most). One setting for the whole project |

**ARM** on an audio track arms it for recording (and lights the matching button on the Mixer app, and the other way round).
**MON** only matters while the track is armed: the track's input is heard (a clip that is already playing is mixed with it).

**SENDS page.** For each track: a **REV** slider (send A), a **DLY** slider (send B), a **PAN** slider (centre detent), and the
level shown beside the meter (set it on STRIPS). Tracks that are muted are greyed. On the right, **RETURNS AND MASTER**:
**REVERB** and **DELAY** return levels, **MASTER** with its meter; and under **REVERB AND DELAY SETTINGS**: **REV SIZE**,
**DLY TIME** (1/16 to 4 beats, in 16th steps) and **DLY FEEDBACK** (0 to 95 %).

D-pad control picks (volume on STRIPS; pan, send A, send B on SENDS): the page switches to the one that holds the control
and the focused control is outlined in the accent colour on the selected track.

### 5.4 ARRANGE

A timeline of the eight tracks, **five lanes at a time** (the **TRK ^ / TRK v** buttons, or the D-pad, step through the
eight), with a bar ruler. Zoom is 4, 8, 14, 28 or 56 pixels per beat (**ZM-**, **ZM+**).

- **RECORD** (also REC in the top bar and pad 1): while on, every clip you launch or stop is written into the arrangement as it
  plays. It starts the clock if it was stopped. Press it again to finish ("Arrangement recorded (n clips)"). Clips under the
  recording are cut back.
- **PLAY ARR**: the arrangement plays on every track that has clips on its lane. Launching any session clip hands that track
  back to the session. An empty arrangement says so.
- **LOOP**, and the ruler: **drag across the ruler** to set the loop region (snapped to whole bars; a drag of less than half a bar is
  ignored); it turns LOOP on. A shaded band shows the region.
- **Tap a clip** to select it, **drag it** to move (bar snaps; landing on another cuts it), **tap an empty part of a lane** to move the cursor and select the track.
- **PLACE CLIP**: copies the session clip in the selected track and selected scene (pick it on SESSION; tapping a lane here
  changes the selected track) onto that track at the cursor bar, as long as its length rounded up to whole bars.
- **SPLIT** (cursor must be inside the selected clip), **DUP** (copy right after it), **DEL**, **BAR <** / **BAR >** (move the
  selected clip by a bar), **<** / **>** (scroll half a screen), **START** (cursor and scroll back to bar 1).
- Arrangement clips are **copies**: editing the session clip afterwards does not change them. A track holds 64 arrangement clips.

### 5.5 FILE

The list of saved projects (7 rows, newest first; **UP / DOWN** scroll; tap a row, or use the D-pad). If an autosave exists the
last row is **(autosave)**. Buttons:

| Button | What it does |
|---|---|
| **SAVE** | saves the project under its name. A project that was never saved takes the first free name (a second "Untitled" becomes "Untitled 2"), so it never writes over another project |
| **SAVE AS NEW** | saves under "Project 1", "Project 2"... (the first free) |
| **LOAD SELECTED** | loads the highlighted row (stops the clock; clears undo) |
| **NEW PROJECT** | an empty project at the current tempo |
| **EXPORT MIXDOWN / STEMS** | offline WAV renders (section 8) |
| **CLIP AS WAV / CLIP AS .MID** | export the selected clip |

**LOAD** and **NEW** with unsaved clips need a second tap: the status line says "Unsaved changes. Tap again to discard them, or
SAVE first". The info box lists the project name (`(unsaved)` when changed), its folder, and the export formats.

## 6. Step-by-step examples

These use only controls described in section 5. Button names are the ones on screen.

**Record a note clip from the pads**
1. Open Studio (home tile 4). In SESSION, tap a note track (tracks 1-4) and an empty scene cell.
2. On the MIXER view, check **PLAYS INTO** for that track: pick the instrument app that should sound.
3. Press REC (or the SESSION REC button). Recording starts at the next bar line at the earliest; with CNT-IN on there is a one-bar count-in first.
4. Play the pads or a MIDI keyboard (source "Studio Live"). Press REC/the cell again to stop. The clip loops.

**Edit notes**: open the CLIP view, draw or erase on the roll, and use LEN, HALVE and DOUBLE. DOUBLE refuses past 16 bars or 512 notes.

**Record audio from another app**
1. Make sure the app makes sound (it must appear as an audio source on the bus; names starting "Studio" are not offered).
2. Pick an audio track (5-8), choose its input source, ARM it, then launch a record on an empty cell.
3. A free-length take is capped at 16 bars; the status line says `rec free`.

**Bounce a note clip to audio**: select the note clip, tap BOUNCE. It needs: a PLAYS INTO instrument, an audio source with the same name, CNT-IN off, and an audio track with that slot free. Otherwise the status line tells you which is missing.

**Launch scenes**: tap a scene button to launch every clip in that row; quantize decides when they start.

**Arrange and export**: record or place clips in the ARRANGE view, then use FILE, EXPORT MIXDOWN. Note tracks are not in the mixdown, so BOUNCE them first.

**Save and restore**: FILE, SAVE (type a name). After a crash open FILE and load the `(autosave)` row. It opens as unsaved; SAVE to keep it.

## 7. Ports and routing

| Direction | Port | Kind |
|---|---|---|
| out | Studio | audio (the bus; the Mixer takes it) |
| out | Studio T1 ... Studio T8 | notes, one per track |
| out | Studio Live | notes from the pads and a MIDI keyboard |
| out | Studio: Auto 1 ... Auto 4 | modulation (automation lanes) |
| in | Mixer: Studio Level | modulation |

The Mixer's ARM button and a Studio track's arm stay in step (StudioLink). Note track sources exclude "Studio T*"; Studio Live is listed first. PLAYS INTO sends a track's notes to the chosen instrument app. In the Patch view these ports appear on the Studio box and can be cabled to other apps.

## 8. Saving, loading, exporting

- Projects: `<sd>/projects/<name>.studio/` holding `project.json` and `audio/<id>.wav` (32-bit float mono). The SD root can be changed with `PORTAMAX_SD_DIR`.
- Autosave: every 30 s to `<saves>/studio/autosave.studio` (`PORTAMAX_SAVES_DIR` moves it).
- A new, never-saved project never overwrites an existing one: the name gets " 2", " 3" and so on.
- Exports go to `<project>/exports/`: `mixdown.wav`, `stem_trackN.wav`, `clip_tN_sM.wav`, `clip_tN_sM.mid` (24-bit stereo 48 kHz WAV).
- Loading a project file clamps absurd values (tempo, bars, levels) to safe ranges.

## 9. Limits

| Item | Limit |
|---|---|
| Tracks x scenes | 8 x 16 |
| Tempo | 30-300 BPM |
| Clip length | 16 bars |
| Notes per clip | 512 |
| Breakpoints per lane / lanes per clip | 1024 / 32 |
| Arrangement clips per track | 64 |
| Undo depth | 64 |
| Free-length recording | 16 bars |
| Track name | 12 characters |

## 10. Troubleshooting

- **"(commands dropped)" in the status line**: the UI-to-audio ring overflowed; slow down and retry.
- **No sound from a note track**: set PLAYS INTO on the MIXER view.
- **Bounce refused**: read the status line (no instrument, no audio source of that name, CNT-IN on, no free slot).
- **Mixdown is silent for note tracks**: they are not rendered; bounce them.
- **Audio clip cannot be trimmed**: its sound file is missing; trimming does nothing rather than crashing.
- **LOAD/NEW asks twice**: you have unsaved changes; tap again to discard or SAVE first.

## 11. What Studio does not do

- No time-stretching beyond the clip WARP flag.
- Note tracks are not in the mixdown or stems.
- No tempo or transport CV input.
- ARRANGE pad 5 sets the loop from the cursor, so SPLIT is touch only.

## Effects, keys and modulators (engine 25 Nov 2026; the panels follow the wide canvas)

Every track can carry up to four effects before its fader: FILTER, DRIVE, CRUSH, EQ, SQUEEZE, GATE, LIMIT and CHORUS. SQUEEZE and GATE can listen to
something else (a KEY): another track, or any app that is making sound. The kick ducks the pad, and the kick itself is untouched and still
heard. Five modulators (two LFOs, RANDOM, ENV from a track's hits, FOLLOW of a track's level) can move a track's fader, pan or sends, any effect knob
or any app's modulation input; each route has its own signed depth and takes nothing away from the control's own setting. LEARN picks the target for
you: touch the next Studio control. Older projects open exactly as they were. The screens for all of this arrive with the Studio's wide canvas;
until then the controls exist in `src/apps/studio/chain.rs` and are covered by tests, not yet by a button. Details: `docs/STUDIO.md`.

