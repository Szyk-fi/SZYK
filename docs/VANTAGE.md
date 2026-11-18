# Vantage

The two depth sensors as an instrument, and as a lidar screen. Hold a hand over either sensor and it sounds; the same
hands draw themselves five ways: a classic radar sweep, a point cloud, a terrain of ridge lines, an aurora and a pitch
wheel. One tap on a tab changes the view; the sound never stops.

Nothing here has been heard by ear and nothing has run on a Rove: it is built and tested in the simulator.

## What the sensors really give (read this first)

Each sensor gives **one number**: how close the nearest thing is, 0 for nothing there up to 1 for as close as it reads.
There is no angle, no grid and no depth image. So Vantage does not pretend to scan a room: every "scanning" picture is
drawn from the **history** of those two numbers (the last six seconds), and the pictures say so (the lidar view's
caption is `TWO RANGE SENSORS: ONE DISTANCE EACH`). The radar sweep arm turns because that is how the picture is drawn,
not because anything is scanning; it re-reads the newest range on each pass.

Assumptions that have not been checked on hardware: the sensors are time-of-flight parts with a field of view of about
27 degrees (the cones in the picture are drawn that wide), they report about 30 to 100 times a second, and the first
reading after a hand arrives can be a few tens of milliseconds late. The engine takes all of that into account the same
way: it follows each hand with a short smoothing, waits 60 ms before it decides a hand has gone (a ToF sensor drops
single readings), and treats anything that is not a finite number as "no hand".

In the simulator the hands are the two sensor strips of the frame, the O and P keys, or a finger or mouse on this
app's picture (left half is the left hand, right half the right hand; up is closer; the bottom edge takes the hand away;
the hand stays where you drop it).

## Playing

**Right hand is the pitch** (you can swap with `Pitch hand`): near is high, far is low, over `Range` octaves from
`Low note`, quantised to `Scale` and `Root` (FREE gives a continuous pitch, like a Theremin). **The other hand** is the
volume, the timbre, both, the space, or the motion (the speed of the arpeggio and the width of a chord).

| Mode | What the hands do |
|---|---|
| LEAD | One voice. The pitch hand plays it, the other hand does what `Other hand` says. |
| DUET | Each hand is its own voice, panned apart; the right one is shifted by `Duet offset` semitones (an octave by default). |
| CHORD | The pitch hand plays a chord on the scale (TRIAD, 7TH, SUS2, SUS4, 9TH, POWER, OPEN); the other hand widens it. |
| ARP | The same chord, played as an arpeggio (UP, DOWN, UP-DOWN, RANDOM, SKIP) at `Rate` and `Tempo`. |

**Voices** (all synthesised, no samples, loudness-matched to within 3 dB by a test): SINE (with a soft sub), SAW (three
band-limited saws through two filters), BELL (two-operator FM), PULSE (a moving pulse width), CHOIR (a vowel that morphs
with brightness) and PLUCK (a Karplus-Strong string).

**Latch.** `Hold` (or a stick click, or the HOLD button) keeps the note when the hand leaves; the hand coming back takes
it over; RELEASE (in the settings sheet) or a second click lets it go. **Pads** play the scale too (the lowest pad is
the lowest note of the scale from `Low note`), so Vantage can be played with no sensor at all; MIDI keys do the same.
**Stick:** left and right bend, up adds vibrato.

**Response.** Each hand has a curve (LINEAR, EASE IN, EASE OUT, S-CURVE, REVERSE), and `Far cut` and `Near cut` shrink
the sensor's useful window, so a short reach can cover the whole range.

It opens silent and stays silent until a hand arrives. Leaving the app, STOP or PANIC let go of everything.

## The five views

| View | What it shows |
|---|---|
| LIDAR | The classic: a radar screen. A bright arm sweeps (one turn in 0.42 s), range rings, bearing ticks, and each hand leaves a decaying phosphor-green return where it was when the arm passed. Two cones show the sensors' fields of view; each hand has a labelled contact (note and range). To the right a console with RANGE %, LOCK or NO RETURN, the note, a range bar and a six second range strip. |
| CLOUD | A point cloud in perspective, slowly orbiting: each reading becomes a point in space (time along one axis, range along another, pitch up), the live hands are bright discs, and the floor grid and sensor cones give it a room. |
| TERRAIN | Forty-four ridge lines, hidden-line, scrolling away. The hands raise peaks in them; the sound's own spectrum ripples the ridges; colour follows the pitch. |
| AURORA | Curtains of light that follow the sound's eight bands, particles that the hands attract and swirl, ribbons and stars. |
| RINGS | A pitch wheel (one turn is one octave) with the scale's notes as nodes, comets for each hand, a ripple every time the note changes and a ring of bars for the spectrum. |

A clean bar on top (the five tabs, MODE, MENU) and a readout below (each hand's range, note, scale, HOLD, DISARMED and
SIGNAL LOST warnings) frame all of them. Until the first hand arrives, a hint says `HOLD A HAND OVER EITHER SENSOR`.
Everything is drawn in black with soft light; text is at least 14 px and every target at least 48 px.

## Settings sheet (R1, or MENU)

Three pages: PLAY (Mode, Voice, Pitch hand, Other hand, Scale, Root, Low note, Range, Glide, Hold, View, Plays),
RESPONSE AND SOUND (Pitch curve, Other curve, Far cut, Near cut, Brightness, Vibrato, Echo, Space) and PATTERNS (Chord,
Pattern, Rate, Tempo, Duet offset). Up and down walk the rows, left and right change, SELECT resets a row, a second
SELECT resets all, a tap on a row's left or right half steps it. (In the list view `Plays` comes first with the chosen instrument's own settings listed under it, as for every note source; on this app's own sheet only `Plays` is shown.) `Plays` sends the notes to another instrument or MIDI
(the audio stays on this app unless the notes are routed away).

## Ports

Inputs: `Mixer: Vantage Level`, `Vantage: Space`, `Vantage: Brightness` (both are added to the setting, -1 to 1).
Outputs: `Vantage: V/Oct Out` (the lead voice), `Vantage: Gate Out` (high while any voice sounds), `Vantage: Left Hand`
and `Vantage: Right Hand` (each hand's closeness 0 to 1, usable as a CV), and the audio `Vantage`. The notes go out as
MIDI/note-bus notes with velocity from the voice level.

## Safety and the audio thread

The audio thread follows the hands through atomics only: nothing allocates and nothing locks (a test counts allocator
calls over 600 blocks of every mode and voice: zero), the bus mix uses `try_lock`. A watchdog counts the screen thread's
ticks: if they stop for 0.35 s (a hung screen with a hand on the sensor) the sound fades out by itself and comes back
when the ticks do. A sensor that goes quiet, reports NaN or infinity, or jumps wildly is "no hand": the note fades in
about a tenth of a second, and a test sweeps the engine with garbage in every mode and voice and checks every sample is
finite and under full scale. The master has a soft clip as its last stage.

**Mono.** The speaker may well be mono, so every stereo voice is built so that its mono sum is steady: both sides share the
fundamental and the slightly detuned partner is added to one side and taken from the other. (A first draft detuned the two
sides against each other; summed to mono the note pulsed in level by up to 10 dB every few seconds. A test now plays each voice for nine seconds in mono and
requires the level to stay within 3 dB, 12 dB for the voices that ring out by themselves.)

## What was measured (desktop CPU, release build, the simulator)

| | |
|---|---|
| Audio block (256 frames at 48 kHz = 5.3 ms): CHOIR, four-note chord, echo and reverb | 41 us, 0.8 % |
| Frame (tick + paint, 720 x 432) LIDAR | 3.9 ms |
| CLOUD | 4.7 ms |
| TERRAIN | 4.5 ms |
| AURORA | 1.8 ms |
| RINGS | 1.2 ms |
| Voice loudness (1 s of a held note at one pitch, dBFS rms) | SINE -15.9, SAW -16.5, BELL -16.9, PULSE -16.9, CHOIR -17.0, PLUCK -19.7 |

None of this has been measured on the device's CPU. The painting is done in software into one RGBA canvas; if a view is
too slow on the device the TERRAIN and CLOUD views are the ones to look at first (the ridge fill is the heaviest part).

## SNAP

The SNAP has no depth sensors, so Vantage has no SNAP layout and nothing is faked for it.

## Files

`src/apps/vantage/`: `model.rs` (the rules: curves, window, scale, chords, arpeggios, the hand follower),
`dsp.rs` (voices, echo, reverb, meter), `engine.rs` (the audio thread), `ui.rs` (bars, sheet, hit targets),
`live.rs` (what the pictures remember), `v_ppi.rs`, `v_cloud.rs`, `v_terrain.rs`, `v_aurora.rs`, `v_rings.rs` (the five
views), `mod.rs` (the app and the processor). Presets: `assets/presets/vantage.json`, written by `tools/gen_vantage.py`.
