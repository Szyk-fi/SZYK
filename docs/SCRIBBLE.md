# Scribble

Scribble is the app for the platter: the small motorised disc that takes the joystick's place on the Rove
([PLATTER.md](PLATTER.md)). It is one screen with a rail of modes down the left and the platter in the middle. Each
mode gives the platter a different job.

**Twelve modes were asked for and twelve are in the list: SCRATCH, REEL, CRANK, BOW, GRAIN, STEP, DIAL, JUGGLE, FLIP,
ROLL, RISER and PHASE.** The rail pages (section 2): six modes and MORE on the first page, the other six on the
second.

**Nobody has heard it and no real motor has turned.** Everything below was checked by tests that count cycles,
measure levels and places, and by looking at the pictures. The platter is a model with estimated constants.

## 1. The platter in this app

* The sound follows the platter's **angle**, read on the audio thread for every sample (`platter::Follower`). In the
  simulator's shell the platter is stepped at 1 kHz and the sound is where the platter is now (about 3 ms of
  smoothing). Where a host only steps a platter once a screen frame (the tests; a host that starts no platter, where
  Scribble steps a stand-in of its own) the sound is one frame (33 ms) late, and passes through every reading exactly.
* Every mode says what it wants of the motor each frame (`App::platter`): a speed, a torque limit, drag, or nothing.
  `Platter torque` (a row, 1 to 100 % of the motor's 8 mN m, default 3 %) is how hard the motor may pull in every
  mode: low is a slipmat.
* **Touch.** The disc on the screen carries a dot that turns with the real platter. A finger on the disc turns the
  real platter: the motor takes it where the finger goes (a position hold at 6 mN m). So every mode can be played by
  touch alone, on a device with a platter. This is the motor moving, not the hand: it feels nothing like holding the
  platter, and it has not been tried on hardware.
* **No platter (SNAP).** The SNAP has no platter and no touch screen. Scribble has no SNAP layout and nothing in this
  branch offers it there. It must not be listed on a SNAP: without a platter the app runs on its stand-in, which only
  the screen's disc can turn.

## 2. The screen (800 x 432) and the controls every mode shares

| Where | What | Pads | Keys |
|---|---|---|---|
| Left rail | the modes; the one on screen is orange and underlined. Up to seven fit; with more, the seventh place is MORE and turns the page (six modes a page) | | up / down: previous / next mode |
| Middle | the platter: its art, the disc with the dot, a word or number | | |
| Top right | eight tiles | the two top rows | |
| | a segmented control (two to four choices) | bottom row, one pad a choice | |
| | four words (on / off, or an action) | third row | |
| | a stepped choice between two chevrons | | left / right |
| Top bar | the transport ring (play / stop), MENU | | SELECT: play / stop; R1: MENU |

L1 is shift where a mode has a second meaning for a pad. MENU opens the settings sheet: the mode, then the rows every
mode shares, then the rows of the mode on screen; PRESETS and CLOSE along the bottom. In the sheet: up / down a row,
left / right the value, SELECT back to its default (twice quickly: everything back). Every touch target is 48 px or
more and none overlap (tested for one to twelve modes and two to four segments).

Only the mode on screen sounds. Changing mode fades the old one out in 5 ms and the new one in.

## 3. SCRATCH: a sound on the platter

The sound is read at the platter's angle: one turn is 1.8 s of it, whichever way and however fast the platter goes.
The motor at 33 1/3 plays it at its own pitch; at 45 it is a third faster and higher (a 33 played at 45); a hand on
the platter is a scratch. There is no play head apart from the platter.

* **Reading.** Four-point Hermite between samples, in either direction. The sound is kept at four sizes (each a
  half-band filter and every second sample of the one before) and faster reading mixes in the smaller ones, so reading
  at up to 8 times does not alias (tested: 9 kHz read at 4 times is gone, 500 Hz is whole). Under 3 % of its own speed
  the level falls with the speed, over 15 ms, so a platter at rest is silent wherever it rests and a quick change of
  direction has no gap.
* **PLATTER** 33 / 45 / FREE (motor off). The transport ring starts and stops the motor. Stopped, the platter is
  braked and can still be scratched by hand. `Scratch pitch` is +/- 8.0 %.
* **Tiles, top row: four cue points.** A pad whose cue is not set sets it where the sound is; a set one jumps there,
  crossfaded over `Scratch cue fade` (1 to 20 ms, default 3). L1 + pad sets it anew. Holding a pad 0.6 s empties it
  (not the first, which is the start unless moved). A new sound has only its start.
* **Tiles, second row: four one-shots** (KICK, SNARE, STAB, AH), played straight, not through the platter.
* **CUT** silences the platter (not the one-shots). **REV** runs the motor backwards. **BRAKE** lets the platter run
  down over about two seconds. **SLIP**: while a hand holds the platter the place the sound would have reached is
  kept, and the sound goes there when the hand lets go. What the platter loses while it picks its speed up again
  after the hand is not made up.
* **Left hand over its sensor = crossfader.** `Scratch fader curve`: SMOOTH (equal power over the whole reach), SHARP
  (open to half way, shut at three quarters; the default), CUT (a switch at half way).
* **SOUND** (the chevrons): seven built-in sounds made in code from sines and noise (four two-bar drum breaks at 92,
  100, 86 and 110 BPM, AH, STAB, TONE), then every WAV under `samples/`, read with the reader the other sample apps
  use (`chop::read_wav`, mono, 48 kHz), cut to 30 s. A file that cannot be read says so and the sound stays. There is
  no file browser in the app: the chevrons and the Sound row step through the list.
* **The picture.** The ring of bars is the whole sound; it turns so the place being read is under the fixed needle.
  Bars already played are orange (darker when the fader is shut). Cue points are numbered dots on the ring.

## 4. REEL: another app's sound on a tape the platter drives

What Scribble hears is written into twelve seconds of memory all the time. With the motor running, a read head plays
it back at the platter's speed against 33 1/3: left alone that is the sound as it arrives (3 samples late).

* Push the platter: fast. Drag it: slow, and it falls behind. Hold it: it stops, the pitch falling over `Reel hold
  fall` (0 to 2000 ms, default 300). Throw it backwards: the sound runs backwards.
* **CATCH UP**, when the hand is off and the platter is back near 33: GLIDE plays faster by `Reel catch speed` (5 to
  100 %, default 25) until it has caught up, easing off over the last tenth of a second; JUMP crossfades to the
  present (10 ms) once the platter is back at speed; STAY stays behind.
* **Tiles, top row:** hold one to go round the last 1, 1/2, 1/4 or 1/8 beat (labelled 1/4, 1/8, 1/16, 1/32 notes),
  the join crossfaded. **Second row:** step back 1/2, 1, 2 or 4 beats. Beats are the transport's tempo.
* **LIVE** jumps to the present. **BRAKE** lets the platter run down. **SPIN**: the motor throws the platter backwards
  at 150 rpm for one beat, then takes it up again. **MUTE**.
* With the motor stopped the sound passes through untouched (tested sample for sample).
* Read faster than it was recorded, a one-pole filter takes the top off. That softens aliasing; it is not the proper
  band-limiting SCRATCH has.

**What REEL can reach, exactly.** One source of the audio bus at a time: another app's published output, or the
device's audio input. The chevrons (and the row `Reel hears`, and the Patch map's cable into `Reel In`) choose it.
While REEL is the mode on screen and has a source, that source is heard only through Scribble (Scribble is a
processor for that input, like an effect); in any other mode Scribble does not read it and it is heard as usual.
**REEL cannot reach the master mix.** The device's mix is summed after the apps (`audio::MixBus`) and is not a source
on the audio bus, so there is nothing to read. It never starts the other app: a source that is not playing is silence.
Scribble's own output is refused as a source.

## 5. CRANK: a music box

The tune is pins on a drum and the drum is the platter: it plays only as the platter turns, at the speed it turns,
forwards or backwards. One turn is 32 steps (two bars of sixteenths).

* Eight rings of pins, one for each pad's note: eight steps of the scale up from the root at or above C3 (`Root`,
  `Scale`; A minor pentatonic by default: A3 C4 D4 E4 G4 A4 C5 D5). The request said five notes; there are eight
  pads, so there are eight rings.
* A pin sounds when its step arrives at the comb (the fixed mark at the bottom) from either side. How fast it arrives
  is how hard it is plucked. The drum has to turn a little more than half a step to be at the next step, so a drum
  resting on a step never chatters.
* **PIN** on: a pad sets a pin where the comb is (or takes it out) and sounds its note. PIN off: the pads only play.
  **CLEAR** takes every pin out. **UNDO** takes back the last change (24 deep). **HOLD** lets the tines ring three
  times as long.
* **MOTOR** OFF (yours to turn), HELP (the motor keeps the pace you last turned it at, in either direction), AUTO (one
  turn every two bars of the tempo while the transport runs: 92 BPM is 11.5 rpm).
* **TUNE**: LULLABY, CLOCKWORK, RAIN, LADDER, EMPTY. All were written for this app. Choosing one replaces the pins
  (UNDO brings the old ones back). A saved patch keeps the pins themselves.
* The voice is a tine: a sine with a short bright second partial at 6.27 times its pitch (the ratio of a bar clamped
  at one end, which is what the comb of a music box is). `Crank ring` 0.55 to 2.8 s, `Crank tone` the level of the
  second partial. Twelve tines; a new note takes the quietest. It is a model of the idea, not a measured instrument.
* It plays its own voice only. Sending the notes to another instrument is not built.

## 6. BOW: the platter is a bow

The platter's speed is the bow's speed on a physical model, and its direction the bow's.

* **STRING**: a bowed string as a digital waveguide: two delay lines (bow to nut, bow to bridge), a one-pole loss
  filter at the bridge, and the stick-slip friction of the bow as a table of the difference between the bow's speed
  and the string's.
* **GLASS**, **BOWL**: bowed banded waveguides, one delay line and one narrow band-pass for each mode, all driven by
  the same friction table. GLASS has five modes (1, 2.32, 4.25, 6.63, 9.38), the higher ones losing more. BOWL has
  six in close pairs (0.996, 1.0038, 2.979, 2.993, 5.704, 8.998), which is where its beating comes from.
* The pads choose the note: eight steps of the scale from the root at or above C2 (A2 C3 D3 E3 G3 A3 C4 D4 by
  default). The last pad down is the note and the pitch slides to it. With no pad held the bow is off the string and
  the sound rings out. **HOLD** keeps the last note under the bow. **OCT** steps the octave (+1, +2, -1, back).
  **MUTE**.
* **DRONE**: the motor keeps the bow moving at the speed the hand left it.
* **The platter pushes back.** The motor adds drag that grows with the level of the sound, up to `Bow drag` (0 to
  100, default 50; at 100 and full level 0.12 mN m per rad/s). At 0 there is none.
* **GRIP** (the chevrons): SILK, ROSIN, GRIT: the bow's pressure (0.35, 0.6, 0.85); GRIT also roughens the bow's
  speed with noise.
* **Right hand over its sensor = space**: a small reverb (four damped combs into two all-passes, a little different
  left and right), added to `Bow space`.
* Tested: nothing sounds without a pad or without the platter turning; each body is within 1.2 Hz of 110 Hz on the
  first pad at 33 rpm; it sounds bowed either way; it stops when the bow stops on the string; it stays bounded at the
  fastest spin with GRIT. Low notes need the 48 kHz the device runs at: the delay lines hold 2046 samples.
* Not done: the string has no body resonances; DRONE is the motor holding a speed, not a second string.

## 6a. GRAIN: the platter's angle is a place in a sound

One turn of the platter is the whole sound (the one SCRATCH uses). A cloud of grains plays what is at the platter's
place: held still it is a frozen moment that goes on sounding; turned slowly it smears through the sound. The speed of
the platter is not the pitch here.

* Grains are pieces `Grain size` long (10 to 500 ms, default 120) under a Hann window, started `Grain density` times
  a second (2 to 60, default 20, each a little early or late so the cloud has no pitch of its own), at places
  scattered round the centre by `Grain spread` (at 100, a quarter of the sound either way; default 15), read at the
  sound's own pitch or `Grain pitch` semitones from it (-12 to +12). Twenty-four grains at most. The level is scaled
  by the square root of how many overlap, so it stays about even.
* It sounds while a hand is on the platter, while a spot's pad is held, or with **HOLD** on. Otherwise it is silent.
* **The eight pads are spots.** A pad with no spot remembers the platter's place; a pad with one plays there while it
  is held. L1 + pad, or holding the pad 0.6 s, moves it to where the platter is. A new sound has no spots.
* **REV** reads the grains backwards, **OCT** plays every other grain an octave up, **WIDE** scatters them left and
  right.
* **MOTOR** OFF, DRIFT (1 rpm, the slowest the motor goes: the whole sound in a minute), TURN (8 rpm), while the
  transport runs.
* The picture: the sound round the ring, its start at the top; a line at the platter's place; a dot for every grain
  that is sounding, where it is reading; the spots as numbered dots.

## 6b. STEP: a sequence round the circle, the platter its playhead

Sixteen or thirty-two steps (LENGTH). Each step holds any of the eight pads' notes (the same eight notes as CRANK,
`Step octave` up or down).

* **Stopped**, the platter has one detent a step (`Step detent`, up to 3 mN m) and turning it by hand steps through
  the sequence; each step sounds as the platter arrives at it. A pad puts its note on the step at the playhead, or
  takes it off, and sounds it.
* **Running**, the steps are timed by the clock (sixteenths, placed to the sample) and the motor turns the platter
  once round the sequence in step with it: one turn a bar for 16 steps (23 rpm at 92 BPM), one every two bars for
  32. The motor runs up to a third fast or slow to stay where the clock is. A hand on the platter does not move the
  timing (tested: held for a bar, the bar still has its four notes); let go, the platter catches the clock up. A pad
  goes on the step that is playing.
* **PLAYS** (the chevrons; the row `Plays`, first in the list): Scribble's own tine voice (CRANK's), or any
  instrument on the note bus. Notes to another app leave the audio thread at the sample their step falls on, held for
  `Step gate` of a step; that app plays them in its next block. The other app's own settings are listed under Plays.
* **CLEAR** empties every step, **ERASE** the step at the playhead, **OCT** steps the octave, **MUTE** plays nothing.
* Not built: an undo, velocity per note, swing, more than eight notes, a pattern longer than 32 steps. An empty
  sequence is what a new one is.

## 6c. DIAL: a control wheel for any other app

This is how another app gets a wheel now that the stick is going. Eight wheels, one a pad: the platter turns the one
that is chosen, the others keep their values (the tiles show them, 0 to 100).

* Each wheel is a **source on the mod bus** ("Scribble: Dial 1" to "Dial 8", 0..1). Any app's dial can be given one
  in its mod sheet or on the Patch map, the same way as any other source. Nothing new was added to that routing.
* Each wheel can also be **sent straight to one input** of another app (TO, the chevrons; every input on the bus but
  the Mixer's and Scribble's own). It adds to that input: nothing at the wheel's middle, down the input's range at 0
  and up at 1, times `Dial amount`.
* **FEEL** is what the motor makes the wheel feel like: SMOOTH (free), DETENT (24 clicks a turn, and the value moves
  through `Dial steps` values, one a click), SPRING (it goes back to the middle when let go, for a bend), STOPS (a
  wall at 0 and at 1). `Dial strength` is how firm the clicks and the spring are. `Dial turn` is how far the platter
  turns for the whole range (a quarter, half, one or two turns). In SMOOTH, DETENT and SPRING a wheel turned past its
  end stays at the end and answers at once when turned back.
* **CENTRE**, **ZERO**, **FULL** set the chosen wheel. **INVERT** turns it over.
* The wheels keep sending their values when another mode, or another app, is on screen. A patch keeps the values,
  what each wheel is sent to (by name) and which are inverted.
* The values are written by the screen thread, thirty times a second: a control, not an audio-rate signal. DIAL
  makes no sound.

## 6d. JUGGLE: two decks of one sound

Two copies of the sound on the platter, decks A and B. Only one is heard. It runs with the transport (stopped, nothing
sounds), at the project's tempo when the sound's own tempo is known (the built-in breaks) and at its own speed when
it is not.

* **The platter always holds the deck that is not sounding**, stopped. One turn is one bar of it, either way; it is
  not heard while it is held. The motor does not turn it: it adds a light drag (`Juggle drag`) and a notch on every
  bar line of the sound (`Juggle notch`), so the downbeat is found by feel.
* **SWITCH** (the fourth pad of each row, or a pass of the left hand over its sensor): the held deck starts sounding
  from where the platter put it, the other stops, and the platter now holds that one where it stopped. `Juggle
  switch` says when: NOW, on the next BEAT (default) or on the next BAR of the transport. The two decks are
  crossfaded over 3 ms. The tile is lit while a switch waits for its beat.
* **A 1 to A 3, B 1 to B 3**: each deck's cue points. A pad with no cue sets it where its deck is; a set one sends its
  deck there (the sounding deck jumps with a crossfade, the held deck moves without the platter moving); L1 + pad
  sets it anew. Each deck's first cue starts at the start of the sound.
* **LOOP** (OFF, 1/2 BAR, 1 BAR): the sounding deck goes round that length from where it came in.
* **CUT** silences. **SNAP** rounds the place a deck comes in at to the nearest sixteenth, so a pull back that is a
  little off is still in time. **NOW** is the NOW setting of `Juggle switch`. **RESET** puts both decks on their
  first cue with A sounding.
* The screen: deck A is the outer ring and deck B the inner; each turns so that the place it is at is under the line
  at the top; the sounding one is orange.
* The notch is a spring toward the bar line that the screen thread re-aims thirty times a second, within 0.3 rad of
  it; outside that the platter stays where it is put. A sound with no known tempo is measured in beats of the
  project's tempo.

## 6e. FLIP: dig and chop

The sound on the platter is the same one SCRATCH has (the SOUND chevrons: the built-in sounds, then `samples/`). The
motor is off.

* **Digging.** The platter reads the sound at its angle, as SCRATCH does, but slowly: ONE TURN is 1, 2 or 4 seconds of
  it. It is heard while the platter turns and is silent at rest.
* **Hits.** When a sound arrives its hits are found (the level over 21 ms rising by 40 % or more over the 16 ms before
  it, and by more than anywhere within 48 ms either side; then its first sample is looked for; the 64 strongest are
  kept; the count is on screen). Each is a tick inside the ring and a fine notch
  for the hand: within 0.1 rad of a hit the platter is pulled onto it (`Flip notch`), so it clicks into every hit it
  passes. A sound with no such rises (a steady tone, a pad) has no notches.
* **Pads.** A pad with no chop takes the place the platter is at (PIN 1 to PIN 8 become CHOP 1 to CHOP 8; L1 + pad
  takes the place anew). After that the pad plays its chop, straight (not through the platter): from its place to the
  next pad's place, or to the end of the sound, with a 1 ms start and `Flip release` at the end.
* **Tuning a pad.** While a pad that has a chop is held the platter does not dig: it tunes that pad, a semitone a
  notch (twelve notches a turn), an octave either way. The tile shows the pitch. The dig is where it was when the pad
  is let go.
* **AUTO** gives the eight pads the eight strongest hits, in the order they come in the sound (fewer if fewer were
  found; none found is said on screen). **HOLD**: a chop sounds only while its pad is down. **CHOKE**: a new chop
  silences the ones sounding. **CLEAR** empties the pads.
* Another sound on the platter empties the pads, because their places were in the old one. A patch keeps the places,
  the pitches, HOLD and CHOKE, and puts them back with their sound.
* Limits: the hit finder looks at level only, so a new note inside a held chord is not found; a chop has no loop and
  no reverse; the pads are not velocity sensitive here.

## 6f. ROLL: note repeat by wheel

Hold a pad and its hit repeats. The platter chooses how fast.

* **The pads** are eight drums made in code (KICK, SNARE, HAT, OPEN, CLAP, RIM, 808, PERC; no samples from anyone
  else). PADS HELD: a pad rolls while it is down. PADS LATCH: a press starts its roll and another ends it; STOP ends
  them all.
* **The platter has one notch a rate**: 1/4, 1/8, 1/8T, 1/16, 1/16T, 1/32, 1/64, a twelfth of a turn apart, with a
  soft wall past each end (`Roll notch` is how firm). The seven rates are drawn where their notches are and the
  platter's dot points at the one it is on. The scale sits wherever the platter was when the mode came on screen.
  Turning it while a pad is held runs the roll up or down through the rates. The `Roll rate` row is the same value;
  changed in the menu, the notch the platter is in becomes that rate.
* **Timing.** With the transport running the hits fall on its grid of that rate, exact to the sample: a pad pressed
  between two lines waits for the next line. Stopped, the first hit comes as the pad goes down and the rest follow at
  the project's tempo. A change of rate takes effect on the next line of the new rate.
* **Loudness.** How fast the platter is moving at the moment of a hit is how loud that hit is: at rest it is
  100 % minus `Roll accent` (50 % by default), at 60 rpm or more it is full. FULL makes every hit full.
* **Pitch.** The left hand over its sensor raises the pitch of each new hit, up to `Roll hand pitch` semitones with
  the hand right over it. DOWN turns that over.
* **Plays.** The hits are Scribble's own drums, or go to any instrument on the note bus (the PLAYS chevrons and the
  `Plays` row; it is the one choice STEP has, so the two modes play the same instrument). To another instrument each
  pad is a note of the Root and Scale rows (as in STEP), the hand's pitch is added in whole semitones, the spin is the
  velocity, and each note lasts half the rate's length. Notes to another app leave at the start of the audio block
  the hit falls in, not at its exact sample.
* The outer ring is one bar of the rate (a tick a hit); the tick the transport is on is lit, orange while a roll is
  sounding.

## 6g. RISER: the build and the drop

**What it acts on.** Not the master mix: the master is not on the audio bus, so no app can reach it. RISER acts on
Scribble's own output, and on the one source of the audio bus that Scribble hears (the HEARS chevrons; it is the same
choice as REEL's `Reel hears`). While RISER is on screen that source is heard through Scribble only, untouched until
the build is wound. With nothing chosen the build is the noise, the roll and the tone alone.

* **Winding.** Where the platter is when the mode comes on screen is "not wound". Turning it forward winds the
  build, `Riser turns` turns (3) for the whole way. The motor pushes back toward the start, harder the further it is
  wound (`Riser pull`: 2.5 mN m at full by default), and is a wall at full. The gauge shows how far it is wound.
* **The four parts**, each scaled by how far it is wound, each with its own amount row and its own word to take it
  out:
  FILTER, a high-pass on what Scribble hears that rises from 20 Hz to 4 kHz at full (so the low end goes, and comes
  back on the drop); NOISE, a band of noise climbing from 300 Hz to 10 kHz and getting louder; ROLL, the snare on
  quarters, then eighths, sixteenths and thirty-seconds, doubling at each quarter of the way (on the transport's grid
  when it runs); PITCH, a tone that rises two octaves from the Root row's note.
* **The drop.** LET GO DROPS (the default): taking the hand off arms the drop, the motor holds the platter where it
  was let go, and on the next bar line of the transport the build is gone within 5 ms, the impact plays (`Riser
  impact`: a kick, a falling low sine and a burst of noise) and the motor spins the platter back to where it started.
  The bar line is found on the audio thread, so the drop is on the exact sample. With the transport stopped the drop
  is at once. **DROP** does the same from a pad. LET GO STAYS: the motor keeps the platter wound when the hand comes
  off, until DROP.
* **BUILD** winds it by motor: from the next bar line the motor turns the platter from the start to full over `Riser
  bars` bars (the 1 / 2 / 4 / 8 BARS pads, or 16 in the row) and it drops on the bar line that ends them. A hand on
  the platter takes over. BUILD needs the transport running and says so.
* **CANCEL** takes the build away without a drop and spins the platter back. **IMPACT** plays the impact alone.
* Limits: "the hand came off" is the platter's touch reading; the constants of the motor are estimates, so how the
  push back feels is not known. Nothing here was heard.

## 6h. PHASE: two copies of one sequence

Both copies play the same steps on Scribble's own tine voice (the one CRANK and STEP have; it has no `Plays` row
here). The first copy is on the transport's sixteenths. The second is ahead of it by the platter's angle.

* **The sequence** (the FROM chevrons): OWN is Scribble's own short one, `Phase length` steps (8), one note or a
  rest a step. It opens with eight notes of the scale so that it can be heard at once. A pad writes its note on the
  next step and moves on (the dot outside the ring is where the next one goes; L1 + pad writes a rest); the pad's
  note sounds as it is written. STEP is STEP's pattern, as it is now, with its 16 or 32 steps; it is written in STEP.
* **The platter is the offset.** A sixteenth of a turn is one step. Sixteen notches a turn are the offsets where the
  two copies lock together (`Phase notch`); a notch reaches 0.08 rad either side, and between two notches the
  platter is free, so the second copy falls between the first one's steps. The offset is counted from where the
  platter was when the mode came on screen. The number on the disc is the offset in steps, round the sequence.
* **`Phase drift`** (0 to 60 steps a minute, 0 is off): the motor turns the platter slowly by itself so the two slide
  in and out of phase. A hand on the platter stops it; let go, it goes on from there. It drifts only while the
  transport runs.
* **LOCK**: the motor takes the platter to the nearest notch (pressed with a hand on the platter, when the hand
  lets go). **RESET**: where the platter is now is "no offset" (it
  does not move). **HALF** / **DOUBLE**: the second copy at half or twice the speed. **PAN** MIDDLE / SPLIT: with
  SPLIT the first copy is on the left and the second on the right (`Phase split` is how far apart).
* Stopped, turning the platter steps the second copy through the sequence by hand; the first is silent.
* The screen: the first copy is the outer ring and stands still, the second is the inner ring, turned so that the
  steps the two are playing are under the same line. A long tick is a step with a note.
* Limits: one note a step in the own sequence; no swing; the two copies have the same sound, so with PAN MIDDLE and
  no offset they are one louder voice.

## 7. Settings (every amount is a row with a default)

| Row | Range | Default |
|---|---|---|
| Sound | built-in sounds, then `samples/` | BREAK 01 |
| Reel hears | a source of the audio bus | none |
| Mode | the finished modes | SCRATCH |
| Level | 0 to 100 % | 80 % |
| Root, Scale | 12 roots, 16 scales | A, minor pentatonic |
| Tempo | 40 to 220 BPM | 92 |
| Transport | Own, Follow | Own |
| Platter torque | 1 to 100 % of 8 mN m | 3 % (0.24 mN m) |
| Scratch platter | 33, 45, FREE | 33 |
| Scratch pitch | -8.0 to +8.0 % | 0 |
| Scratch fader curve | SMOOTH, SHARP, CUT | SHARP |
| Scratch one-shots | 0 to 100 % | 80 % |
| Scratch cue fade | 1 to 20 ms | 3 ms |
| Reel catch up | GLIDE, JUMP, STAY | GLIDE |
| Reel catch speed | +5 to +100 % | +25 % |
| Reel hold fall | 0 to 2000 ms | 300 ms |
| Crank motor | OFF, HELP, AUTO | OFF |
| Crank tune | five tunes | LULLABY |
| Crank ring | 10 to 100 | 50 |
| Crank tone | 0 to 100 % | 60 % |
| Bow body | STRING, GLASS, BOWL | STRING |
| Bow grip | SILK, ROSIN, GRIT | ROSIN |
| Bow octave | -1 to +2 | 0 |
| Bow drag | 0 to 100 % | 50 % |
| Bow space | 0 to 100 % | 25 % |
| Grain motor | OFF, DRIFT, TURN | OFF |
| Grain size | 10 to 500 ms | 120 ms |
| Grain density | 2 to 60 a second | 20 |
| Grain spread | 0 to 100 % | 15 % |
| Grain pitch | -12 to +12 semitones | 0 |
| Plays | own voice, or an instrument | own voice |
| Step length | 16, 32 | 16 |
| Step octave | -1 to +1 | 0 |
| Step gate | 10 to 100 % of a step | 60 % |
| Step detent | 0 to 100 % of 3 mN m | 60 % |
| Dial feel | SMOOTH, DETENT, SPRING, STOPS | SMOOTH |
| Dial turn | 1/4, 1/2, 1, 2 turns | 1/2 turn |
| Dial steps | 2 to 32 | 12 |
| Dial amount | 0 to 100 % | 100 % |
| Dial strength | 0 to 100 % | 60 % |
| Juggle loop | OFF, 1/2 BAR, 1 BAR | 1 BAR |
| Juggle switch | NOW, BEAT, BAR | BEAT |
| Juggle notch | 0 to 100 % (100 is 8 mN m a radian) | 50 % |
| Juggle drag | 0 to 100 % | 30 % |
| Flip turn | 1 S, 2 S, 4 S of the sound a turn | 2 S |
| Flip notch | 0 to 100 % (100 is 12 mN m a radian) | 50 % |
| Flip release | 5 to 500 ms | 20 ms |
| Roll rate | 1/4, 1/8, 1/8T, 1/16, 1/16T, 1/32, 1/64 | 1/16 |
| Roll accent | 0 to 100 % | 50 % |
| Roll hand pitch | 0 to 24 semitones | 12 |
| Roll notch | 0 to 100 % (100 is 10 mN m a radian) | 60 % |
| Roll pads | HELD, LATCH | HELD |
| Riser filter | 0 to 100 % (100: the high-pass reaches 4 kHz) | 100 % |
| Riser noise | 0 to 100 % | 60 % |
| Riser snare roll | 0 to 100 % | 70 % |
| Riser pitch | 0 to 100 % | 50 % |
| Riser impact | 0 to 100 % | 80 % |
| Riser bars | 1, 2, 4, 8, 16 bars | 4 |
| Riser turns | 1 to 8 turns | 3 |
| Riser pull | 0 to 100 % (100 is 5 mN m at full) | 50 % |
| Riser let go | DROPS, STAYS | DROPS |
| Phase sequence | OWN, STEP | OWN |
| Phase length | 2 to 16 steps | 8 |
| Phase second copy | HALF, SAME, DOUBLE | SAME |
| Phase drift | 0 (off) to 60 steps a minute | off |
| Phase notch | 0 to 100 % (100 is 14 mN m a radian) | 50 % |
| Phase pan | MIDDLE, SPLIT | SPLIT |
| Phase split | 0 to 100 % | 100 % |
| Phase octave | -1 to +1 | 0 |

Root and Scale do nothing in SCRATCH and REEL (they have no notes). A patch keeps the rows, the sound's name, what
REEL hears (by name), the cue points, the words that are on, CRANK's pins, GRAIN's spots, STEP's notes and what it plays, and DIAL's wheels, JUGGLE's cue points and its CUT and SNAP, FLIP's chops with their pitches, HOLD and CHOKE, ROLL's MUTE, FULL and DOWN, RISER's four parts, and PHASE's own sequence. Twenty-two factory presets
(`assets/presets/scribble.json`, written from `src/apps/scribble/bank.rs` by a test).

## 8. Where things are

`src/apps/scribble/`: `mod.rs` (the app), `engine.rs` (the audio thread's frame), `modes/{scratch,reel,crank,bow,grain,step,dial,juggle,flip,roll,riser,phase}.rs`
(each mode: what the screen thread does and what the audio thread plays), `sounds.rs`, `ui.rs`, `model.rs`,
`shared.rs`, `bank.rs`, `tests.rs`. The look is `src/ui_kit/`. Pictures: `PORTAMAX_VERIFY=scribble`
(`examples/slint_common/display_preview.rs`, `verify_scribble`) writes `progress-shots/scribble1-*.png`.

The audio thread never waits, allocates or frees (tested with the allocation counter over the modes the test names): settings
and readings are atomics, and a new sound for the platter arrives through a slot the audio thread only tries, while
the screen thread keeps the old one alive until the audio thread has let go of it.

## 9. What was checked, and what was not (2026-11-21)

Run on one Mac (release build), nothing else heavy running when the costs were taken.

* **Tests.** `cargo test --release --lib -j2 -- apps::scribble platter`: 86 passed, 0 failed. The full
  `cargo test --release --lib -j2`: 4257 passed, 3 failed, 72 ignored. The three failures were
  `instances::a_copy_of_every_copyable_app...`, `port_audit::every_jack_the_audit_could_drive_responds` and
  `stop_audit::every_app_that_plays_by_itself_keeps_playing_after_it_is_left` (all on the known flaky list); run alone with
  `--test-threads=1` all three passed. Scribble's own tests passed in both runs.
* **Pictures.** `PORTAMAX_VERIFY=scribble` asserts and writes 52 stills (`progress-shots/scribble1-<mode>-<state>.png`):
  all twelve modes, two to six states each, the settings sheet, and the shell with and without the platter. Every text in
  the app is drawn at 14 px or more (the faces are `R14`/`M14`/`C14`/`C24`), cut to its box rather than shrunk. The checking agent
  looked at 27 of the 52 (every mode, from both rail pages, the settings sheet and the shell with the platter; the rest were not opened). It found one cut-off line (CRANK's "ONE TURN EVERY TWO BARS AT 92", now "TWO BARS A TURN AT 92") and fixed it.
  The left rail shows six modes and MORE; MORE turns to the other six (two dots show the page). Both pages were seen in the stills.
* **Cost** (mean / worst per 256-frame block, a block is 5333 us; three runs, microseconds; the run-to-run spread is
  the range given): SCRATCH 9.3-9.7 / 22-29, REEL 8.6-8.7 / 174-196, CRANK 27-29 / 60-64, BOW 19-20 / 27-34,
  GRAIN 21-23 / 94-101, STEP 37-40 / 57-69, DIAL 5.0-5.4 / 13-23, JUGGLE 6.7-7.2 / 13-20, FLIP 11.6-12.3 / 25-32,
  ROLL 10.3-11.1 / 15-23, RISER 11.1-11.2 / 27-30, PHASE 87-92 / 103-113 (the dearest: about 1.7 % of a block).
  The app picture (800 x 432) costs 1.48-1.55 ms mean, 4.5-4.8 ms worst, over all modes together; the check does not split it per mode.
  These are an M-series Mac, not the Cortex-M7 of the Rove.
* **PHASE LOCK** now waits for the hand: pressed with a hand on the platter it chooses the notch when the hand lets go.
* **First guesses** (made to be changed once heard): every physical constant of the platter and its motor; the
  torque, drag and spring values of every mode; the speeds of the RISER's build and its roll curve; PHASE's drift
  rate; FLIP's hit finder (level only); the built-in sounds and drums.
* **Not checked.** Nothing was heard by ear. Nothing ran on a real motor. The simulator's platter (drag, flick,
  jog, double-click to spin at 33 rpm) was driven by the tests and the verify, never by a person at the mouse. No
  Cortex-M7 measurement. Nothing on a real panel.
