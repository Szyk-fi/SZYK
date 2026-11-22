# Encore

A live jam instrument for a band of four lanes. One idea: you never stop playing to work the machine.

The working name was STAGE. The app is called **Encore** (id `encore`) because the device already has an app called
Stages (the Mutable Instruments module), and "Stage" beside "Stages" in the launcher, in FIND and in port names
("Stage: ..." / "Stages: ...") would be mistaken for it. The pictures in `progress-shots/` keep the `stage1-` prefix.

Source: `src/apps/encore/` (`mod.rs` the app, `engine.rs` the audio thread, `catch.rs` the catch, `voices.rs`,
`fx.rs`, `ui.rs`, `snap.rs`, `bands.rs`, `modes/` one file per play mode, ten of them). Tests: `engine_tests.rs`,
`tests.rs`. Pictures: `progress-shots/stage1-*.png` (38), written by `PORTAMAX_VERIFY=encore`.

Nobody has listened to it and it has not run on a Rove or a SNAP. Every number below is from the code or from a test.

## 1. The three moves

**Catch.** Encore always remembers the last eight bars of what was played on each lane: the notes, and the movements
of the two hands made while that lane was held. There is no record button. KEEP 1 / 2 / 4 / 8 keeps that many bars of
what was just played as the current lane's loop:

- the loop is the bars that end on the last bar line (asked in the last beat of a bar, it waits for the bar line that
  is coming and says KEEPING AT THE BAR LINE);
- every note's start moves toward the timing grid by **Timing pull** (default 60 %: tighter, with some of the feel
  left; 0 = as played, 100 = on the grid; **Timing grid** 1/8, 1/8 T, 1/16, 1/16 T, 1/32);
- on a SCALE lane every note moves to the nearest note of the key (**Key snap**, on by default; a tie goes down);
- a note never runs longer than the loop less 3 ticks; each hand line's last eighth of a bar is blended toward its
  first point so the line is continuous at the join, and the engine slews every control over 20 ms; the lanes' own
  voices restart from where they are (oscillator phase and envelope), and a drum hit struck again hands its last
  sample to a 2 ms decaying offset. Measured: the largest sample step within 10 ms of the join is no larger than
  elsewhere in the loop (`the_loop_comes_round_without_a_click`);
- a note played up to half a grid step before the first bar line is the downbeat; one in the last half step before
  the end belongs to the next bar and is left out;
- with nothing playing, the first note after a bar or more of silence becomes a downbeat (the bar count moves to
  the next bar line), so a take started from nothing is cut where it began;
- a keep starts the band if it was stopped; the new loop carries on from where the player is;
- **Keep mode** REPLACE (default) or LAYER (the lane's old loop stays under the new take; a shorter old loop is
  repeated, a longer one gives its first bars);
- limits: 128 notes per loop and 256 notes of history over all four lanes; more than that and the oldest are lost
  A keep that lost notes this way says so: the dim words CATCH FULL stand in the top bar (FULL on the SNAP's lane
  line) for as long as that loop is the lane's loop. The 256 are counted per lane: only a note of this lane that
  started inside the kept bars and has already left the history counts.

**Grab.** The top row of pads is the four lanes. Hold one: that lane is in your hands. The eight play pads (the two
middle rows, lowest at the bottom left) play it: the notes of the key up from the lane's tonic, or the eight drum hits
on a HITS lane. Both depth sensors and the stick act on it. Let go: it keeps doing what it was doing. A tap (18 frames
or less, with nothing played, kept or moved while it was down) mutes the lane, another tap brings it back. A muted
lane's loop is silent; playing it live is still heard. With no pad held the play pads and KEEP act on the lane held
last. L1 + a lane pad empties the lane (undoable). The bottom row is KEEP 1 / 2 / 4 / 8. A stick click undoes the last
keep or clear (eight steps).

**The mix.** Per lane: a two-pole low-pass (Tone), level, pan, a send to the shared echo and one to the shared reverb.
The kick of a HITS lane (note 36) pulls down every lane by its **Duck** amount (lane 2, the bass: 60 %; lane 3: 20 %)
with a 3 ms attack and **Duck release** (160 ms). A limiter with an instant attack and an 80 ms release sits on the
app's output at **Ceiling** (-1 dB): no sample passes it (`the_limiter_never_lets_a_sample_past_the_ceiling`). The
Mixer strip comes after it.

## 2. The controls

| Control | Does |
|---|---|
| Top pads 1 to 4 | hold: that lane is in your hands; tap: mute / unmute; L1 + pad: empty the lane |
| Middle eight pads | play the current lane (PADS mode), lowest at the bottom left |
| Bottom pads | KEEP 1 / 2 / 4 / 8 bars on the current lane |
| Left hand, right hand | two controls of the lane in your hands (**Left hand** / **Right hand** rows: TONE, SPACE, ECHO, LEVEL, APP INPUT; default TONE and SPACE). They move only a held (or touch-latched) lane |
| Stick left / right | pitch bend of that lane's own voice, 2 semitones each way (live only, not kept) |
| Stick up | more of that lane into the echo (live only, not kept) |
| Stick click | undo |
| D-pad left / right | the current lane |
| D-pad up / down (the two scroll buttons) | the play mode of the current lane |
| L1 + left / right | tempo |
| SELECT, F3 | PLAY / STOP |
| R1 | the settings sheet |
| MIDI keyboard, or notes another app sends to "Encore" | play the current lane; they are remembered and kept like pad notes |

Touch: a ring takes that lane into your hands and keeps it there (HELD BY TOUCH) until the ring, the big ring or HOLD
is touched again; the eight on-screen pads play; the two arcs beside the big ring are the hands (how high the touch is on an arc is its value); KEEP 1 / 2 / 4 / 8,
MUTE, UNDO, CLEAR, HOLD, MODE, PLAY and MENU can all be touched. So everything but pitch bend and the echo throw can be done
by touch alone.

The screen (800 x 432, black, warm ink; Barlow and Barlow Condensed in three sizes, 14, 24 and 46 px). Top: the
wordmark, the tempo and key (replaced for a moment by what just happened), DUCK / LIMIT / DISARMED when they apply,
the transport and MENU. Under it the timeline of the last eight bars on one hairline rule with a tick at every bar:
what you played as fine dashes, a row and a colour per lane, the hands as fainter dots behind them, and the KEEP
bracket (a pair of ink brackets over a faint fill, its words inside at the top left; dimmer while a keep waits for
the bar line). Left, the rail: each lane a small ring of sixteen steps in its colour (a step is lit where a note
starts, brighter for a louder one) with its name inside (cut to the letters that fit the ring: five of most names) and a white playhead; the lane in your hands has a white
circle round it, the current lane a grey one, a muted lane is dimmed. Centre (PADS mode): the current lane's loop as
a large ring of stepped segments (16 a bar, at most 64) with a white playhead and its name, length and note count
inside (a name too wide for the ring, such as an instrument's, goes down a size, and one still too wide ends in two
dots: MIDNIGHT OR..); outside it the two hands as thin arcs that fill from their lower end with a white dot at the value, named
and numbered below (TONE 62, SPACE 48); an arc's track is lighter when the loop holds a kept line for that hand.
Right: the eight play pads as flat tiles (the note at the bottom left, a dot on the root notes, filled when
pressed), KEEP as one segmented control, MUTE / UNDO / CLEAR / HOLD as plain words (lit and underlined when on, grey
when there is nothing to undo) and the MODE row (the name between two chevrons, under it a dot per mode; the row is
two touch targets: the left half, with the left chevron, steps back, the right half steps forward).

Colour: each lane keeps its colour on the rail and on the timeline. Everything else is lit by the lane in your hands
only (the big ring and its glow, the hand arcs, a pressed pad, the root dots, the mode dot, IN YOUR HANDS); with no
lane in your hands those are ink. Nothing is a gradient, a shadow or a blur: the glow is three flat translucent
discs. The settings sheet is drawn the same way (caption, value, a hairline that fills with the value; the row in
focus in the colour of the lane it edits). The app canvas has no font engine, so the type is baked from
`assets/fonts/` into coverage atlases by `tools/gen_ui_type.py` (`src/ui_kit/type/`, drawn by `src/ui_kit/mod.rs`, the look Encore shares with Chipset and Phrase since 2026-11-21).
The kept hand lines are not drawn round the big ring any more; a kept line shows as the arc moving when it plays.

## 3. Lanes and other apps (the engine check)

**A lane can use an installed instrument as its sound. It cannot host an effect or a sequencer inside itself.**

What works, and how:

- **Notes out.** Each lane has a "Plays" row: its own voice, or any instrument on the note bus (every app with
  `notes_in`, and MIDI outputs). Live notes and loop notes go there through a `NoteOut` from the audio thread. The
  instrument takes them the way it takes a MIDI keyboard.
- **Sound back.** Encore is registered as a processor (`registry::is_processor`, like Starlab, Elements and Rings). A
  lane that plays an instrument reads that instrument's output from the audio bus ("Hears: AUTO") and puts it through
  the lane's strip: tone, level, pan, duck, echo and reverb sends, FLUX, the limiter. Because a processor reads it, the
  instrument's own path to the Mixer closes (docs/AUDIO_PATHS.md): it is heard only through its lane, so mute, duck
  and the limiter really act on it. The Mixer's MONITOR button brings its direct sound back.
- **Any source.** "Hears" can also name any audio source (another app's output, the mic). The four inputs are ports
  ("Lane 1 In" ...), so a Patch map cable works too. So an effect app can sit *before* a lane: point the effect at a
  synth, and the lane at the effect.
- **Its parameters.** A hand set to APP INPUT moves one modulation input of the instrument (the **App input** row
  lists the inputs of the instrument the lane plays), through a ModBus cable, 0..1, added to the instrument's own
  setting. The movement is kept and replayed like any hand movement.
- The instrument's own settings are listed under Plays in the list view, as in other note sources.

What does not work, or is limited:

- **Timing of notes to another app.** An instrument reads its inbox once per screen frame (`app_runtime.rs`
  `with_bus_notes`), so a note sent to another app can be up to about 17 ms late and two notes inside one frame land
  together. Encore's own voices are timed to 1.3 ms. This is the note bus as it is; Encore does not change it.
- **Sound is mono and up to one block late.** A bus source is one mono block per callback, read in the same callback
  or the next one (0 or 1 block, 2.7 to 5.3 ms). A stereo instrument is summed.
- **Mute** on a lane that plays an instrument stops the loop's notes; the instrument's tails ring out as it decides.
- **Pitch bend and GLIDE's slide** act on Encore's own voices only.
- **Effects and sequencers are not hosted.** There is no way in this code base to run another app's engine inside
  an app, and Encore does not try. An effect can process a lane's source before the lane (above) or Encore's whole
  output after it (the effect's Source row: "Encore"); it cannot be inserted on one lane *after* the lane's strip,
  because Encore publishes one output, not four. A sequencer can play a lane (send its notes to "Encore": they land
  on the current lane) but cannot be a lane.
- Two lanes that listen to the same source both carry it.
- Not checked with real instruments by ear. The test (`a_lane_plays_another_instrument...`) uses a stand-in on the
  real note, audio and modulation buses.

## 4. Play modes

The lane in your hands can be played in different ways. A mode is a surface (`modes/mod.rs` `Surface`, one file per
mode) that turns touch, pads and hands into held notes and the two hand values of the current lane. Those are the same
notes and values the pads and sensors give, so the history remembers them and KEEP works the same in every mode. Each
lane remembers its own mode ("Lane N mode"). D-pad up / down, the MODE row on screen and the menu row step through them.

Built: all ten that were asked for, in the order asked. Every one is in the mode list, has tests and a picture
(`progress-shots/stage1-mode-<name>.png`); none has been judged by ear or by a hand on a real screen.

1. **PADS** (default). The eight play pads, as above. The centre of the screen is the big ring and the hand arcs.
2. **GLIDE.** Hold and drag. Left to right is pitch: two octaves of the scale from the lane's tonic and the tonic
   above (15 columns for a seven-note scale), always a note of the key; on a HITS lane the eight hits. Up and down is
   the left-hand control (TONE by default). Moving to another column is legato: the new note goes down one frame
   before the old one comes up, and the lane's own voice slides to it over **Glide** (0 to 400 ms, default 160 ms)
   without starting its envelope again. An instrument played through "Plays" gets the same overlapping notes and
   slides only if it has a glide of its own. A trail follows the finger.
3. **FLUX.** An XY effects pad. Touch = the effect in, let go = out (5 ms crossfade); the word HOLD on the surface keeps it in. A
   touch on the pair's name (and the **Flux pair** row) steps through FILTER (cutoff, resonance), ECHO (time 30 to 600 ms,
   feedback), CRUSH (sample rate, drive), STUTTER (the last 1, 1/2, 1/4 or 1/8 beat repeated; pitch an octave down to
   an octave up). With a lane in your hands the effect is on that lane and X and Y are its two hand values, so KEEP
   keeps the movement and, while the lane stays in FLUX, the kept movement plays the effect again. With no lane in
   your hands it is on the whole band's output, live only. Note: a lane in FLUX uses its two hand lines for the
   effect, not for the Left hand / Right hand rows; change the mode and the same kept lines move those instead.
4. **STRUM.** Six strings across the screen tuned to a chord of the key: root, third and fifth by scale steps, then
   the same an octave up. The play pads pick the chord (pad 1 the chord on the tonic ... pad 7; pad 8 the tonic chord
   an octave up) and play no notes of their own in this mode. A swipe across the strings strums them, the distance
   moved per frame setting the loudness; a single touch plucks the nearest string. A string is held for 40 frames.
5. **CHOP.** The lane's kept loop as sixteen slices (four rows of four, 86 x 54 px each). Touch a slice: the loop
   jumps to its start. Hold it: the slice is played again and again. Let go: the loop is where it would have been,
   in time. **Chop repeat** (the row under the slices, or the stick left and right, one step a push) is how much of
   the slice repeats: all of it, 1/2, 1/4 or 1/8 (never less than 6 ticks). A finger sliding over the slices chops
   from one to the next. With no kept loop on the lane the surface says NO LOOP ON THIS LANE YET and does nothing.
   What it is: the loops are notes, so the engine moves the loop's *position* and plays that slice's notes again
   (each cut where the repeat comes round); the loop's own time runs on underneath. It works the same on a lane
   that plays another instrument (it is that instrument's notes that repeat). A muted lane is not chopped. In this
   mode the stick does not bend the pitch.
6. **ORBIT.** Flick a ball onto the field (drag and let go: where the finger went in its last three frames is the
   throw, at most 14 px a frame). Balls fly straight, bounce off the four edges, and every bounce plays a note:
   where across the field it hits is the pitch (GLIDE's columns), how fast is the loudness (velocity 28 to 127).
   **Orbit gravity** pulls them down: the left hand's height over its sensor when a hand is there, else the strip
   at the right edge (the row; default 0, so they fly for ever). With gravity a ball keeps 90 % of its speed at each
   bounce on the floor and is taken away when it comes to rest. CLEAR removes them all. At most eight balls; a ninth
   replaces the oldest. The physics is one fixed step per screen frame, no random numbers: the same flicks give the
   same notes (tested). It runs on the screen thread and holds its notes as a pad does, so a bounce is timed to the
   frame (about 17 ms), not to the sample. The balls go on while another lane is played. In this mode the left
   hand is the gravity and does not move the lane's Left hand control.
7. **DRAW.** Draw a line across the field: left to right is one bar, up and down is pitch (GLIDE's notes as rows,
   or the eight hits). When the finger lifts, the line is snapped: one note for each step of **Timing grid** it
   crosses (16 on the 1/16 grid), taken at the middle of the step, on a note of the key; neighbouring steps on the
   same note are one long note (on a HITS lane every step is struck). It starts at the next bar line and plays every
   bar until another line is drawn (which takes over at the bar line after it) or CLEAR is touched. The bar is the
   engine's own count, which runs whether the band plays or not; while a drawn bar plays, the rule that a first
   note out of silence is a downbeat is switched off, so the bar is not restarted by its own first note. A drawn
   note starts up to a frame late (about 17 ms), like a pad's; KEEP pulls it onto the grid.
8. **AIR.** Hands only. The left hand's height is the pitch: GLIDE's two octaves of the key, snapped (the hand has
   to move a fifth of a row past an edge to leave the row it is on), and the lane's own voice slides to each new
   note over **Glide**. The right hand's height is the loudness, and it has to be there for a note to sound. Small
   quick movements of the right hand are vibrato: what is left of its height when its slow movement is taken out,
   up to a semitone each way at **Air vibrato** 100 % (default 50 %). The lane has to be in your hands (its pad, or
   HOLD; a touch anywhere on the surface holds it): that is the one thing a finger does here. The screen shows both
   hands and the note. Loudness is the lane's level, multiplied by the right hand in the engine, so a kept right
   hand line plays the loudness again. Loudness acts on whatever the lane plays; vibrato only on the lane's own
   voice. It cannot be played by touch alone, and not at all without the two sensors.
9. **WHEEL.** The chords of the key round a wheel, the tonic's at the top (seven in a seven-note scale, one per
   note of the scale up to eight; the eight hits on a HITS lane). Touch a chord: it sounds while the finger is down.
   How far out the finger is sets the voicing, and dragging outward widens it: CLOSE (root, third, fifth), WIDE
   (with the root an octave up), OPEN (root, fifth, octave, the third and the fifth above that). Dragging round
   does not change the chord. A tap on the hub (72 px across) strums the last chord from its lowest note up, two
   frames between notes, and lets it ring for 40 frames. The play pads pick chords too, held while the pad is
   down, in the voicing of the **Wheel voicing** row (which follows the finger). The chords are thirds of the
   scale, as in STRUM. Note on the wording asked for ("tap to strum"): a tap on a chord plays it as a chord; the
   strum is the hub, so that a touch never has to wait to find out whether it is a tap.
10. **REEL.** The lane's kept loop as a reel. A finger on the reel stops it, and the pitch of the lane's own
    voice falls two octaves over **Reel fall** (100 to 1000 ms, default 400); when the fall is over the notes are
    let go. Turning the finger round the reel scrubs: once round is a bar, clockwise is forward; the loop follows
    the hand at up to 24 times its speed and plays each note it passes for 18 ticks. Lifting the finger while
    turning backward faster than about one turn in 1.4 s is a flick: the loop runs in reverse (the notes in reverse
    order, each for its own length, starting where it would have ended) until the reel is touched again. Any
    other lift lets the loop go, back in its own time. With no kept loop it says so.
    **What it cannot do.** There is no tape: a loop is notes, and Encore keeps no audio of any lane. So a stop is
    silence after the fall, not a slowing sound; a scrub is notes played out of time, not sound dragged across a
    head; reverse is the notes backward, not each sound backward. The pitch fall is a bend of the lane's own synth
    voice. The kit's hits have no pitch to bend and are not held, so a stopped kit lane just plays nothing more.
    **Another app's sound is not touched at all**: an instrument played through "Plays" gets the scrubbed and
    reversed notes, and on a stop its notes are held for the fall time and then let go, with no fall, because
    Encore can send it notes but cannot bend or slow what it makes.

**CHOP and REEL and the catch.** These two play no notes of their own, so while a lane is in either the catch
remembers what the lane's loop itself plays (chops, scrubs and reverse included): KEEP then makes the last bars as
they were heard the lane's loop. Three things follow. The lane's loop uses up the history of 256 notes even when
nobody touches it (CATCH FULL says when that bit). A kept bar is pulled toward the grid again by Timing pull. And
LAYER does not lay the old loop under such a take, because the take already is the loop.

**Every lane's surface runs every frame**, so ORBIT's balls and DRAW's bar go on while another lane is in your
hands; touch, pads, hands and stick go to the current lane's surface only. Everything a surface holds is let go
when the app is left (the balls and the drawn bar with it): keep it if it should stay.

The names: CHOP is also the name of an installed app (the slicer `chop`); as a play mode it is the owner's word
and is only ever shown in Encore's MODE row.

## 5. Settings

The sheet (R1 or MENU) has four pages (12, 12, 12 and 6 rows); the first two are about the lane in the title (NEXT LANE steps it).

Per lane: Plays, Mode, Voice (KIT, BASS, KEYS, LEAD, PAD), Pads (SCALE / HITS), Octave, Level, Pan, Tone, Space
(reverb send), Echo (echo send), Duck, Hears, Left hand, Right hand, App input.

For the whole app: Timing pull, Timing grid, Key snap, Keep mode, Band joins (ON PLAY: the band starts with PLAY;
FIRST NOTE: with the first note played), Click, Starter band, Key, Scale, Tempo, Transport (Own / Follow), Duck
release, Reverb size, Reverb level, Echo time, Echo feedback, Echo level, Ceiling, Master, Glide, Flux pair, and
the play modes' own amounts: Chop repeat (1, 1/2, 1/4, 1/8; default 1), Orbit gravity (0 to 100 %, default 0),
Air vibrato (0 to 100 %, default 50), Wheel voicing (CLOSE, WIDE, OPEN; default CLOSE), Reel fall (100 to 1000 ms,
default 400). The last page of the sheet holds Flux pair and these five.

Changing Key or Scale moves every SCALE lane's loop into the new key (and empties the undo list). Changing Starter
band replaces lanes 1 to 3 and empties lane 4.

## 6. Voices, starter bands and presets

The lanes' own voices are plain on purpose (a lane can play any instrument): a synthesised kit of eight hits (kick,
snare, hat, open hat, clap, tom, rim, crash) and one subtractive synth (two polyBLEP saws, a polyBLEP square, a sub
sine, a two-pole low-pass with an envelope) in four timbres.

Five starter bands (HOUSE, BOOM BAP, DUB, AMBIENT, BREAKS) and EMPTY, written as steps and scale degrees in
`bands.rs` and turned into notes in the key chosen. Six factory presets (First Night, Back Room, One Drop, Slow Glass,
Broken Clock, Blank Stage) in `assets/presets/encore.json`, each a band with a tempo, a key and a few mix settings.
**None of the bands, presets or voices has been judged by ear**; the tests check that each preset loads, is silent
until PLAY, plays in key and stays under the ceiling. A saved patch keeps the loops themselves (notes and hand lines)
and what each lane plays, hears and moves.

## 7. The SNAP (320 x 240, no touch, no depth sensors, no stick)

It works with the sixteen pads exactly as on the Rove: top row the lanes (hold / tap), middle rows the play pads,
bottom row KEEP. F1 the row that `-` and `+` change (SHIFT: back), F2 mute (SHIFT: clear), F3 next lane (SHIFT: next
starter band), F4 presets (SHIFT: the other view), PLAY start / stop, REC undo, SHIFT + PLAY silence. Two views:
RINGS (the timeline and the four lanes) and PADS (what each pad does). The type, colours and shapes are the Rove's;
when the bracket is too narrow for its words they sit beside it, above the dashes, never over the notes.

Missing there, plainly: no hand movement can be played or kept (no sensors; kept lines in a patch still replay); no
pitch bend or echo throw; no touch latch (a lane is in your hands only while its pad is held); the Hears and App
input rows and the mix rows of page 3 are not on the `-` / `+` list; only PADS mode. The other nine are simply not
offered there: GLIDE, FLUX, STRUM, CHOP, ORBIT, DRAW, WHEEL and REEL need a finger on a screen, and AIR needs the two
depth sensors. A lane saved in one of them on a Rove plays as PADS on the SNAP (its Mode row keeps its value; a
kept FLUX movement or AIR loudness line still replays; the catch does not remember a CHOP or REEL lane's loop there).
Nothing ran on a SNAP: the pictures are from the simulator.

## 8. Left for stage 2

LIFT, MORPH, band-follow and LIFE variation are not built. The seams: a lane's loop is one `Loop` value the engine
swaps whole (`Engine::do_catch`, undo), so a variation or a morph is another `Loop` put in the same place; the
history (`shared::History`) and the catch (`catch::catch`) are separate from playback; play modes are `Surface`s,
and a mode that acts on the loop asks for a `Head` (repeat, stop, scrub, reverse), which is where a per-lane audio
buffer would be driven from if lanes ever kept sound.

## 9. Cost

Measured on the owner's Mac (release build, `PORTAMAX_VERIFY=encore`, the whole picture run: the starter band
playing, live notes, hands, keeps, all nine touch and hand modes, a keep of 150 notes), 2026-11-21:

- audio: 8,421 blocks of 256 frames (a block lasts 5,333 us at 48 kHz): mean **40.8 us (0.77 % of the block)** with
  nothing else building on the machine (three runs: 40.8, 40.9, 40.8), 42.6 to 42.9 us with another build running.
  Before the six new modes the same run (6,621 blocks) gave 39.9 us: the loop-position code costs nothing that can
  be measured here;
- the **worst block** of a run is the machine, not the engine. The same binary, run again and again: 62.0, 137.3,
  60.5 us (nothing else building); 70.0, 62.5, 77.5 us (another build running); 163.2 and 117.6 us (straight after
  a build of its own). Before the new modes: 71.2, 64.1, 66.8 us quiet, 120.8 us after a build. So the 163 us seen
  once against 81.9 us earlier was noise: one block in eight thousand that the scheduler interrupted. Even that is
  3 % of the block;
- picture (the app's own 800 x 432 frame, before the shell draws it): mean **0.95 ms**, worst **2.1 ms** over 38
  frames (few frames: only the ones a picture was taken of). The worst is WHEEL with a chord held (its wedge is
  filled with four samples a pixel). Before the screens were restyled, at 720 x 432: mean 1.54 ms, worst 2.46 ms;
- the peak of the whole run was 0.891, the ceiling (-1 dB).

Not measured on the Cortex-M7. The engine's memory is fixed at start: about 7 MB by the sizes in the code, most of it delay lines
sized for 96 kHz (the echo 1.9 MB, six FLUX units 4.5 MB); that is too much for the device as it stands and would be cut to
the device's rate there.
