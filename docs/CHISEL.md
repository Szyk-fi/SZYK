# Chisel

Sculpt sound with the shape of your hand. The two depth sensors (two ams OSRAM TMF8828 multizone time-of-flight sensors,
see `docs/DEPTH_IMAGING.md`) each see a coarse grid of distances over the device; Chisel draws that grid in 3D, reads a pose
from it (height, tilt, open or closed, sweeps, pushes) and turns the relief of the hand into a spectrum that plays.

**Nothing here has run on a Rove, and nothing was heard by ear.** The firmware gives one number per sensor today, so every
picture is made from the simulator's sensor MODEL and says **SIMULATED SENSOR MODEL** (pink, top left and bottom) while it is.
When a firmware driver feeds `Input::zones` (`ControllerState::set_zones`, `docs/DEPTH_IMAGING.md`) the same app runs on that
data and the tag says LIVE SENSORS. There is no SNAP layout: the SNAP has no depth sensors.

## Playing

Hold a hand over either sensor. The first movement makes a pleasant sound (it is silent until a hand arrives).

| The hand | The sound |
|---|---|
| Height | pitch: near is high, over `Range` octaves from `Low note`, snapped to `Scale` and `Root`, with `Glide` |
| Open and close | brightness: a spread hand is bright, a fist is dark. This is a proxy (width and roughness of what the sensors see), not a finger count |
| Tilt left and right (roll) | pan, with a mono-safe width; |
| Tilt forward and back (pitch) | the filter (`Tilt depth`) |
| Relief | the spectrum. In HARMONICS the silhouette across the two windows is laid over 24 harmonics; in SLICES each of five rows of the hand is its own spectrum and tilting morphs between them |
| Sweep right or left | octave up or down (up to two) |
| Push toward the sensors | an accent |
| Pull away | a hush |

The on-screen readout names what it sees (`HEIGHT 21 CM  TILT +12/-4  OPEN 70%`, the last gesture, `ZONES 38/128`). `Gestures` turns
the three gestures off.

**Freeze** (SELECT, or the FREEZE button) holds the pose: the sound keeps playing the held shape. **Take**: REC records the pose
at 30 Hz for up to the `Take length` (2, 4, 6 or 8 seconds); LOOP plays it back over and over and it is also a control source
(`Chisel: Take`). A take plays with no hand over the sensors.

**Scan.** The SCAN view keeps the closest surface seen in each cell of a 48 x 30 cm map while something moves through the
windows; CLEAR empties it. It is a smear of where things passed, not a 3D scan: there is no IMU on the board to know how the device
moved, so scanning an object or a room by moving the device is not possible.

## The six views

MESH (translucent faces tiled per zone, smoothed between zones), WIRE (the grid as lines with poles to the device), POINTS (a beam
and a point for each zone, a short trail, a hollow marker for each zone with no return), HEIGHT (one coloured cell per zone with
its distance in cm, `--` where nothing returned), CONTOUR (lines of equal height, every 10 % of the playing window) and SCAN.
Tabs on top change view in one tap; the stick turns the 3D view; dragging on the picture turns it too. Every view is drawn from
the zones; the bottom caption says what the data is: how many sensors and what grid, frames per second, the range mode, the pulses
and the playing window.

Two things the pictures show that are easy to miss: the two windows do not meet below about 16 cm (8x8), and the gap is marked
`NOT SEEN`; and zones that returned nothing are drawn hollow, not filled in.

## The stage (the simulator only)

On the right, a panel moves the virtual object the model looks at: HAND, BALL, CUP or BLOCK; POSITION, HEIGHT, TILT and OPEN; AUTO
moves it by itself; FLAT squares it up. The toggle chip hides it. On a Rove there is no stage; the real hand is the object. The
sensor frame strips and the O and P keys also put the virtual hand over a sensor.

## Settings sheet (R1, or MENU)

Three pages of twelve, twelve and two rows, 48 px high each.

* SENSING: `Grid` (3x3, 4x4, 3x6, 8x8), `Pulses` (50k to 1000k per capture: accuracy against speed), `Range mode` (long, short), and
  for the **model only** `Ambient light`, `Window calibration`, `Noise`, `Model truth` (draw the true shape as a ghost) and
  `Stage`; then `Reach` (the playing window, 20 to 80 cm), `Smoothing`, `Smooth display`, `View`.
* SOUND: `Sculpt` (harmonics or slices), `Scale`, `Root`, `Low note`, `Range`, `Glide`, `Brightness`, `Tilt depth`, `Width`, `Echo`,
  `Space`, `Gestures`.
* TAKES: `Plays` (send the notes to another instrument or MIDI) and `Take length`.

Thirteen factory presets (First Clay, Open Palm, Free Hand, Slice Choir, Held Breath, Wide Water, Glass Relief, Etched, Quartz Rows,
Bedrock, Cave Mouth, Siren, Shatter), written by `tools/gen_chisel.py` into `assets/presets/chisel.json`. A preset holds only
the sound settings. Their levels are within 1 dB of each other (a test).

## Ports

Inputs: `Mixer: Chisel Level`, `Chisel: Space`, `Chisel: Brightness`. Outputs: `Chisel: V/Oct Out`, `Chisel: Gate Out`
(a gate), `Chisel: Height`, `Chisel: Tilt`, `Chisel: Open`, `Chisel: Take`, and the audio `Chisel`. The notes go out as MIDI or
note-bus notes with a velocity from the level.

## Sound and safety

Real synthesis: 24 additive harmonics (a sine table, no samples) with a spectral low-pass, a detuned partner added to one side and taken from the
other (so the mono sum is not wider), constant-power pan, echo and reverb shared with Vantage, a soft clip last. The level is matched to
an RMS target whatever the spectrum (a test checks hand, fist, ball and block within 7 dB; the measured spread is 0.3 dB). Nothing
on the audio thread allocates (a test counts allocator calls over 400 blocks: zero) or locks. A watchdog treats a screen thread that stopped ticking
for 0.35 s as no hand and fades out. Garbage zone data (any grid, any status, any distance), NaN and infinity never reach the sound.

## What was measured (desktop CPU, release build)

| | |
|---|---|
| Audio block (128 samples) | about 11 microseconds, 0.4 % of the 2.7 ms the block lasts at 48 kHz |
| Frame, tick + paint, per view | MESH 3.0, WIRE 3.1, POINTS 3.5, HEIGHT 3.2, CONTOUR 2.8, SCAN 3.0 ms |

Nothing measured on the device's CPU; the numbers are a desktop's.

## Files

`src/zones.rs`, `src/zone_sim.rs` (the data and the model), `src/apps/chisel/`: `model.rs` (the rules: frame, relief, pose, gestures, take, scan),
`engine.rs` (the audio thread), `gfx.rs` (projection and shading), `views.rs` (the six views), `ui.rs` (bars, stage, sheet, hit targets), `mod.rs`
(the app and the processor), `tests.rs`. Presets `assets/presets/chisel.json`.
