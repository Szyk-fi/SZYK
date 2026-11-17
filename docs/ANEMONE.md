# Anemone

Evolving melodies from intersecting orbits. Eight independent **shapes**, each a ring of **trigger dots** on the boundary and a set
of **note dots** that orbit inside it, every dot at its own speed; a note sounds when a note dot crosses a switched-on trigger
dot. The note is the dot's ring (inner is low, outer is high) in the shape's scale and key. A shape plays its own voice, any
instrument on the note bus, or nothing but its CV outputs. The rules of the orbits are unchanged by the 2026-11-17 facelift
(see "What changed" at the end); this page is about the new face, the touch and SNAP controls, and the temple bell.

Nothing here has been heard by ear and nothing has run on a Rove or a SNAP: it is built and tested in the simulator.

## What is on the screen (Rove, 720 x 432 picture)

| Where | What |
|---|---|
| Left, the orbit | The focused shape on black: a faint ring, the trigger dots on it (a soft rose light when switched on, a thin ring when off, a gold flare and a ring that spreads when one fires), the note dots on their rings in flat rose-to-gold by height, a faint line through them in order. Every light is a soft falloff (no hard edge, no gradient fill). Above it the pattern name; below it the counts, or `STOPPED: TAP TO START`. A rung bell sends one slow teal ring out from the middle. |
| Under it, eight shape tiles | 4 x 2 tiles, 75 x 48 each. The picked shape is lit; a teal light on a tile means that shape is running. |
| Under them, two buttons | RUN / STOP (the picked shape) and STOP ALL (every shape, and the bell). 147 x 48 each. |
| Right, eight rows | The picked shape's controls on four pages of at most eight rows, 48 pixels each; the last row of a page, PAGE, turns to the next. |
| Under the rows | The two dials the play view is turning, in words, and a hint line. |

No text is under 14 px (the 8 x 16 font); every touch target is at least 48 px each way (a test checks the geometry and that
none overlap).

## The four pages

| Page | Rows |
|---|---|
| RHYTHM | RUN, PATTERN (50), NOTE DOTS (2 to 32), TRIGGERS (1 to 8), SPEED (or CLOCK when tempo sync is on), CHANCE, TEMPO |
| NOTES | SCALE, ROOT, OCTAVES (1 to 4), TRANSPOSE (-24 to +24), LOWEST NOTE, HIGHEST NOTE, SOFTEST |
| VOICE | PLAYS (own voice, an instrument, or nothing), VOICE, HARMONICS, TIMBRE, DECAY (for an instrument: its settings, then NOTE LENGTH), GATE AUDIO, TEMPLE BELL |
| SHAPE | TRIGGER TURN, DOT FAN, RING TWIST, DIRECTION, TEMPO SYNC, RANDOMIZE, RESTART |

The full menu with every control (per-trigger octaves, velocity range, link range, custom scale, the CV outputs, Randomize All
and the rest) is unchanged and is one R1 press away; R1 again returns to the picture.

## Touch

- A tap on a row **picks** it. A tap on the **left half** of the picked row steps it down, on the **right half** up (a number
  by one step or 5 %, a choice to the previous or next, a switch off or on).
- RANDOMIZE, RESTART, TEMPLE BELL and PAGE act on the **first** tap (PAGE: right half the next page, left half the previous).
- A tile picks that shape; the rows follow it. RUN starts or stops the picked shape; a tap on the orbit does the same;
  STOP ALL stops every shape and ends the bell.

## Hardware (the play view, unchanged)

Dial 1 and dial 2 turn the two dials the play view shows (speed and trigger turn first), the D-pad up and down browse the 50
patterns, the pads are throws, controls, moments or the custom scale editor, the stick and the hands are routed as before; the
transport button starts and stops the picked shape; R1 opens the full menu. The line under the rows names what the dials are
turning right now.

## The temple bell

Anemone is silent when it opens (the registry audit `no_app_plays_by_itself_when_opened` holds for every app). The temple bell
therefore rings **once on the first thing you do after opening it** (a touch, a pad, a dial, a button, a MIDI key), and again
whenever you ring it (the TEMPLE BELL row, F4 on the SNAP). Opening the app again re-arms it. It is tuned to the root of the
picked shape, in the octave from G3 to F#4 (196 to 370 Hz), so its hum is half that.

It is built by additive synthesis (nothing is sampled, `src/apps/bloom/bell.rs`):

- nine inharmonic partials at the ratios of a cast bell: hum 0.5, prime 1, tierce 1.183 (a minor third), quint 1.506, nominal 2,
  then 2.514, 2.662, 3.011 and 4.166;
- each partial falls 60 dB on its own clock, from 12 s (the hum) and 10 s (the prime) down to 1.2 s (the top), so the bell
  thins out from bright to a bare hum and is finished after about 18 seconds (below -100 dB the voice stops and the output is
  exactly zero);
- each partial is a pair of modes 0.18 to 1.13 Hz apart sharing the amplitude 65 : 35, which gives the slow, shallow beating
  of a real bell (the prime's two modes are 0.31 Hz apart, a swell and fade about every three seconds), never a tremolo;
- a soft strike: a 6 ms swell instead of a click, an upper-partial tilt that is steeper for a gentler strike, and a gentle
  one-pole low-pass at 1.8 kHz plus 2.4 kHz times the strike force (about 3.4 kHz at the greeting's force 0.65).

Real time: the bell is the audio thread's. The screen only counts requests (`bell_ring`, with the MIDI note in `bell_note`,
and `bell_kill` for a stop); the voice is a fixed set of arrays, rotates 18 phasors (renormalised every 2048 samples) and
never allocates or locks. It is added after the shapes, not divided by the number of sounding voices. STOP SOUND, STOP ALL and
leaving the app end it at once.

### What was measured (`cargo test --release --lib bloom`)

| | |
|---|---|
| Peak, greeting strike (force 0.65) | in 0.07 to 0.22 of full scale (test); measured 0.129 |
| RMS of the first two seconds | 0.014 to 0.055 (test) |
| Against Anemone's own default voice | bell peak 0.129 against 0.155 for the shape's own voice; RMS over the bell's first four seconds 0.0193 against 0.0100 (a bell is a strike that fades, so it is about 2x the RMS of a sparse shape at a matched peak). Tested within a factor of 2 on the peak and 2.5 on the RMS (`the_bell_is_as_loud_as_anemones_own_voice`) |
| Decay | -15 to -40 dB at 5 s, under -30 dB at 15 s, under -60 dB at 25 s; the nominal falls about 27 dB in two seconds; finished (exact zero) between 10 and 30 s |
| Partials | the tierce is a minor third at least 18 dB above the major third; the real partials 0.5 to 2.514 are all within 64 dB of the strike |
| Beat | the prime's amplitude varies by a factor of 1.4 to 4.5 with at most eight turns in ten seconds |
| Strike | the first half millisecond is under 12 % of the peak; no sample steps by more than 10 % of the peak; under -50 dB at 9 kHz |
| Allocation | none in `strike`, `render_add`, `kill`, and the bell adds none to `process` with two shapes playing and rings and stops arriving (`alloc_guard`, same count with and without the bell; the shapes' own scale tables make a few small allocations per block, as they did before this change) |

CPU was not measured on a device. The cost is 18 phasors and 9 envelopes per sample while it rings (about 150 multiplies per
sample) and nothing once it is done.

## The SNAP (keys only; simulator picture)

The SNAP has no touch, stick or D-pad. The screen is 320 x 240: the orbit left, the shape's name, state, page, picked row and
its value right, the eight shape numbers under the orbit (a teal light for a running shape) and the four soft-key labels along
the bottom (SHIFT shows the second names).

| Key | Does |
|---|---|
| pads 1 to 8 (top two rows) | pick that shape; the shape already picked starts or stops |
| pads 9 to 16 (bottom two rows) | trigger dot 1 to 8 of the picked shape on or off; a dot past the count grows the ring to it and switches it on |
| SHIFT + pad 1 to 8 | randomize that shape |
| SHIFT + pad 9 to 16 | step that dot's octave (-2 to +2, then round) |
| F1 / F2 / F3 / F4 | next row / next page / RUN or STOP / ring the temple bell |
| SHIFT + F1 / F2 / F3 / F4 | next shape / next pattern / STOP ALL / RESTART the orbit |
| `-` `+` | change the picked row (the action rows act) |
| SHIFT + `-` `+` | tempo, 5 BPM a press |
| HOME + `-` `+` | volume |
| PLAY / REC | RUN or STOP / randomize the picked shape |
| SHIFT + PLAY / SHIFT + REC | STOP ALL / RESTART |
| HOME tap / SHIFT + HOME | next page / previous page |

## What changed (2026-11-17)

- The play view's picture and controls: the old Rove picture (the flower-and-dials panel) is replaced by the face above. The
  menu, the play kit (pads, dials, moments, throws), the engines, the CV and note outputs, the saved settings and the audio
  rules of the shapes are unchanged.
- New: the paged touch rows, the eight tiles, STOP ALL, the SNAP layout, the temple bell, the per-shape `fires` counter that
  flares the dot that fired.
- The flavour family stays organic (the picture covers the whole panel).
