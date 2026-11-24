# Fathom

Fathom is a tape-loop and "cinescape" app for the Rove: up to six loops of different lengths run against each other, so
the piece never exactly repeats, and a slow scene (weather, depth, light, density, and a few events) moves the whole
thing through time. It is an instrument, not a sequencer: you set the loops and the weather, then play the hands, the
platter and the pads over it, or leave it alone for forty minutes.

Code: `src/apps/fathom/`. Presets: `assets/presets/fathom.json`. Manifest: `apps/fathom/manifest.toml`.

## What it is not (read this first)

* Nothing here has been listened to by a person. Every sound claim below is backed by tests that render the engine and
  check it is finite, below the limiter, audible, deterministic and allocation-free. Whether it is beautiful is not
  something a test can say. Listen before you trust any preset name.
* There is no camera source in this repo. "Room light" is a patchable ModBus input named `Fathom: Light`.
* The engine runs at 48 kHz only. At any other host rate it stays silent and the screen says so.
* CPU and memory below were measured on a Mac (aarch64, release build), not on Rove hardware.

## How to use it

1. Open Fathom. It opens silent on the LOOPS screen with five loops and a scene called ABYSS.
2. Press SELECT or touch PLAY. The first run takes a fresh random seed; the same seed (set `Drift seed`) reproduces
   a run exactly.
3. Touch a loop to choose it. The first dial edits the chosen item; down / up move to the next / previous item (Down is +1, as everywhere; the sheet too). Pads 1-8 are the eight
   cells of the chosen loop's score (a tap turns a cell on or off, the pressure is its chance).
4. F2 SCENE is the long arc: four lanes (weather, depth, light, density) and an event row. Touch to add a node or an
   event, drag to move, hold to remove.
5. F3 SPACE is the room: reverb, three echoes, the tail type, freeze and the hands' mapping.
6. F4 PLATTER makes the platter the tape: speed, drag, scrub, hold, and whether pitch follows.
7. R1 opens the full settings sheet; every setting is on it (30 pages), with a double tap or SELECT to reset a row.

## Controls

| Control | LOOPS | SCENE | SPACE | PLATTER |
|---|---|---|---|---|
| Down / up | next / previous loop | next / previous row | next / previous item | platter mode (up raises it) |
| First dial | edit the chosen item | move the chosen node / event, or scene slot | edit the item | tape speed (steps of 5) |
| Second dial | weather | weather | weather | weather |
| First dial press | next item | next item | next item | next item |
| Second dial press | HIT | HIT | HIT | HIT |
| Pads 1-8 | score cells | scene slots 1-8 | score cells | score cells |
| Pads 9-14 | tap cues, hold mutes | scene slots 9-14 | tap cues, hold mutes | tap cues, hold mutes |
| Pad 15 | tap HIT, hold BREATH | scene slot 15 | HIT / BREATH | HIT / BREATH |
| Pad 16 | latch the hands | scene slot 16 | latch the hands | latch the hands |
| L1 + down / up | next / previous screen | | | |
| SELECT | play / stop | | | |
| R1 | settings sheet | | | |

On SCENE the sixteen pads are the sixteen scene slots: a tap recalls, a hold saves the scene as it stands. The slots are
saved with the patch.

Weather on the second dial: while the scene lanes run it is a nudge on top of the lanes that fades back over about 40 s;
with `Scene runs` set to FIXED BY WEATHER it sets the weather directly.

### The platter

| Mode | What the hand does |
|---|---|
| RIDE | The motor holds normal speed times `Tape speed`. A hand on the platter nudges the speed. |
| DRAG | A touch slows the tape toward stopped; release eases back in about a second. |
| SCRUB | Speed is the platter's turns per second times `Scrub turn` seconds, clamped to plus or minus x2. It is a speed, not an absolute playhead. |
| HOLD | Touch freezes the tape into a granular hold; a short tap latches it, another tap lets go. |

`Pitch`: VARISPEED lets pitch follow the speed; STRETCH LOCK keeps pitch with a delay-line shifter. The speed slider
snaps to x0.5, x1 and x2 on screen (there are no physical detents).

### The hands

The two distance sensors are the left hand (space: size, decay and mix) and the right hand (bright: tone and shimmer).
The signal goes through a curve (left x^1.3, right x^0.6), a lag (`Hand slew`) and, when the hand leaves, a return over
`Hand return` times a half second. Pad 16 latches the current positions. `Room light` comes from `Fathom: Light`,
lagged by `Light lag`.

## Every setting

Everything is on the settings sheet with a stable label; presets store these labels, normalised 0..1.

### Scene and tune

| Label | Range | Default | Notes |
|---|---|---|---|
| Scene | 1-16 | 3 (ABYSS) | the active slot |
| Scene length | 10-60 min | 40 | |
| Scene end | FADE 90 S / HOLD / LOOP | FADE 90 S | |
| Scene runs | FIXED BY WEATHER / THE LANES RUN | the lanes run | |
| Voices | 1-6 | 5 | loops in use |
| Key | C..B | D | |
| Mode | 16 modes | DORIAN | |
| Harmony | 0-100 % | 50 | how far notes keep to chords |
| Weather | 0-100 | 30 | direct weather when the lanes are not running |
| Drift | 0-100 | 40 | how much the loop lengths and notes wander |
| Length drift | 0-50 | 10 | |
| Drift seed | 0-999 | 0 (fresh each run) | |
| Level | 0-100 | 80 | master |
| Long take | OFF / MASTER / DRY TAPES / BOTH | OFF | what the long-take recorder writes |
| Length grid | 1/16 s / 1 ms | 1/16 s | length step |

### Loops (each of six; labels `V1 ...` to `V6 ...`)

| Label | Range | Default (V1) |
|---|---|---|
| On | 0-1 | 1 |
| Source | SYNTH / BOWED / CHOIR / PIANO / SAMPLE | per loop |
| Length | 4.0 s to 90.0 s (stored in 0.5 ms units) | 23.5 s |
| Phrase | 1-32 notes | 20 |
| Offset | 0-100 % | 5 |
| Level | 0-100 | 70 |
| Pan | -100..100 | -40 |
| Octave | -2..1 | 0 |
| Pass | FROZEN / RE-ROLL | FROZEN |
| Shift | 0-7 | 0 |
| Age | 0-100 | 30 |
| Rest | 0-100 | 35 |
| Sample | 1-16 | 1 |
| Degree 1-8 | 0-13 | per loop |
| Chance 1-8 | 0-100 | 100 60 40 40 25 25 10 10 |

### Space

| Label | Range | Default |
|---|---|---|
| Size | 0.20-2.00 | 0.72 |
| Decay | 1-120 s | 38 |
| Pre-delay | 0-1000 ms | 120 |
| Damp | 0-100 | 35 |
| Swell | 0-20 s | 6 |
| Shimmer | 0-100 | 30 |
| Freeze tail | OFF / ON | OFF |
| Reverb mix | 0-100 | 45 |
| Tail type | RISE / WASH / HALL / VOID | WASH |
| Echo 1/2/3 time | 0.5-12 s | 3.7 / 5.3 / 8.9 |
| Echo 1/2/3 feedback | 0-95 | 55 / 48 / 40 |
| Echo mix | 0-100 | 35 |
| Echo cross-feed | 0-100 | 0 |

### Platter, hands and weather

| Label | Range | Default |
|---|---|---|
| Tape speed | x0.25-x2.00 | x1.00 |
| Platter mode | RIDE / DRAG / SCRUB / HOLD | RIDE |
| Pitch | VARISPEED / STRETCH LOCK | VARISPEED |
| Scrub turn | 2-30 s a turn | 8 |
| Left hand / Right hand | 0-100 % amount | 50 |
| Hand slew | 20-500 ms | 150 |
| Hand return | 1-40 (x 0.5 s) | 8 |
| Light lag | 5-120 s | 20 |
| Light amount | 0-100 | 30 |
| Weather size / decay / tone / bed / wobble / density | 0-100 each | 100 |

The six weather depths say how much the weather word moves each of the six things it moves; at 0 that mapping is off.

## The exact-repeat clock

The LOOPS screen says when the loops will next line up exactly, from the least common multiple of the lengths in
0.5 ms units. The default five loops give about 22,000 years; the "Airports" starting point (three loops of 23.5,
25.875 and 29.9375 s) gives about 27 days. Drift ON says "never": with drift the lengths wander so an exact repeat does
not come back at all. The horizon text is tested for both.

## How it works (short)

* The audio thread only plays back, mixes and runs the effects. It never allocates, locks, touches a file or panics on
  a setting. A test counts allocator calls over 300 blocks of a playing engine and demands zero.
* Phrases are rendered by a worker thread into a tape of atomics (mono, 16 bit, 32 kHz, two banks a voice, about 12 MB).
  A changed score or key requests a new phrase for exactly the voices it touches; a level or a pan needs none.
* The scene clock comes from the audio sample count, so a scene is exactly reproducible at any block size (tested).
* Effects: three echoes into a two-tank feedback-delay-network reverb with a knee limiter, freeze, shimmer and the
  stretch-lock shifter.
* The long-take recorder writes 24-bit 48 kHz WAV through a lock-free ring to a writer thread on the SD card.

## Measured

On a Mac (aarch64, release, 6 voices, 512-frame blocks): mean 171 us, worst 2,290 us per block against a 10,667 us
budget (1.6 percent mean). In the picture run, worst 2,304 us. Not measured on Rove hardware.

Tests: 86 headless tests cover the engine (determinism, block-size invariance, every factory scene finite and below 1,
no denormals, extreme settings bounded, freeze, panic), the app (every screen, page, row, dial, pad, touch zone, platter
mode, scene edit), a ten-minute scene at accelerated time, a recorded take (header and length), save and restore and
the double-tap defaults.

## Not delivered or approximated

* No camera: light is a patchable input.
* No LIVE source (recording the loops from the input) and so a pad hold mutes rather than captures.
* STRETCH LOCK is a delay-line pitch shifter, not a phase-vocoder or WSOLA stretch; it will be audibly different.
* BOWED is additive, not a waveguide.
* The weather curve editor of the concept is replaced by the six weather depth settings.
* SCRUB is a speed, not an absolute playhead.
* No haptic detents.
* Tape is 32 kHz mono 16 bit.

## Technique credits and originality

The idea of letting loops of different lengths drift against each other so that a short phrase never repeats the same
way is a published compositional method (tape-loop phasing, associated in public accounts with Brian Eno's ambient
work and with earlier phasing pieces by others). A method is not code: the engine, the sound sources, the scene
system, the screens and the look were written from scratch for this project, and no code, samples or artwork were
taken from any other product. The names (Fathom, ABYSS, DAWN and the rest) are original. The look follows the project's
own flat black style with accent #CC2C00.
