# Skyveil

An ambient drone whose sound and picture behave like the northern lights. The owner's brief, word for word:
"a drone app that fades in and out and fluctuates like the northern lights do ... some kind of ambient in and out
droning sound that's unique".

Status: simulator only. **Nothing here has been heard by ear and nothing has run on the device.** Every claim below is a
measurement on the rendered audio or on the engine's own state, made by the tests in `src/apps/skyveil/tests.rs`.

Source files: `src/apps/skyveil.rs` (the app), `src/apps/skyveil/engine.rs` (the sound, all fixed arrays, no
allocation), `src/apps/skyveil/tests.rs`, `src/apps/skyveil/preset_tests.rs`, `assets/presets/skyveil.json` (the twenty factory
presets, written by `tools/gen_skyveil.py`), the picture in `examples/slint_common/flavour_glass_scene.slint` (the block
for the panel titled SKYVEIL), `apps/skyveil/manifest.toml`.

## What the research says, and what it became

The behaviour comes from two sources and nothing else is claimed about the aurora:

- SpaceWeatherLive, "The forms of aurora": <https://www.spaceweatherlive.com/en/help/the-forms-of-aurora.html>
- The review of pulsating and diffuse aurora in the ISSI book series (the pulsating-patch numbers below are from it).

| Form | What the sources say | What Skyveil does with it |
|---|---|---|
| **Arc** | Steady, smooth, stationary sheet, green (557.7 nm oxygen, 100 to 150 km). Can stay calm for hours before brightening. | The base of the sound at low ACTIVITY: the 32 curtain columns at an almost constant level, a very slow swell across the sky. It never stops being there and can be held for as long as you like. |
| **Band / curtain** | Green with a purple lower edge (nitrogen, 100 to 130 km). Folds and ripples. Rising activity, often before a substorm breakup. | From about Kp 1.5 to 4.5 the columns stop being level: three folds of light travel across the sky at the DRIFT speed and the column levels follow them. The purple layer (a low, inharmonic, slowly beating group a little under the root) comes up with them. |
| **Rays** | Narrow beams along the field lines, green base, red or purple tops (oxygen 630 nm red high up, to 400 to 600 km). Fast flickering, flaring upward. Hallmark of a substorm. | From about Kp 4.8 up, short ray voices of two oscillators each: the lower one is the green base, the upper one an octave above is the red or purple top (it takes the COLOUR balance). Each ray flares upward in pitch by 2 to 7 semitones in about 0.2 s, flickers at 9 to 22 Hz and dies in a fraction of a second to a second. |
| **Corona** | Rays seen overhead bursting outward, very dynamic. | From Kp 8 the ray rate goes up and each burst opens outward across the stereo image as it fades. |
| **Veil / diffuse** | Steady featureless glow, green or deep red. | The arc layer and the red layer when nothing else is going on. |
| **Pulsating patches** | Faint green, 90 to 110 km. Brightening and dimming quasi-periodically, period about 2 to 20 s. "On" times about 2 to 6 s (or short, 0.2 to 0.5 s), "off" from near zero to over a minute. Intensity modulation 50 to 100 % of the background. Rise (about 1.6 s) slightly slower than fall (about 1.4 s). An internal modulation near 3 Hz (1.5 to 3.3 Hz) in over half of the events, up to about 20 % amplitude. Patch size 10 to 200 km, drift a few hundred m/s to a few km/s. Events last about 1.5 h with patches coming and going over minutes. | Four patches, each its own state machine: on for 2 to 6 s (a quarter of them 0.2 to 0.5 s), off for 0.5 to 12 s scaled by PULSE (one in twelve a dark gap of 20 to 70 s), no whole cycle shorter than 2.2 s. The envelope slews up in 1.6 s and down in 1.4 s. Sixty per cent of the patches get a 3 Hz flicker (1.5 to 3.3 Hz) of 5 to 20 % depth. Each patch has its own size (6 to 36 % of the sky, log spread) and drifts 0.004 to 0.04 of the sky a second, either way. A lit patch brings the columns it covers to full level and the columns outside it are dimmed by PULSE x (how much the sky wants patches), so 50 to 100 % modulation of the background is reachable. |
| **SAR arc** | Very stable deep red (630 nm) long-lived glow. | The red layer: six oscillators (three glassy pairs, taken from the scale, 0.4 cent apart) with only a very slow level drift, never pulsating, never flickering. |
| **STEVE** | Mauve / purple ribbon lasting 20 to 60 min. | Not a layer of its own. The nearest thing is COLOUR towards purple, which brings the purple low edge up. |
| **Picket fence** | Fast lateral waving pillars beside STEVE. | Not a layer of its own. The nearest thing is a high DRIFT at high ACTIVITY. |
| **Dunes** | Slow regular drifting ripples. | Not a layer of its own. The nearest thing is a low DRIFT with the middle fold (the second of the three travelling components). |
| **Proton aurora** | Broad faint steady glow. | The same as the arc at the quietest settings. |
| **A night** | Quiet arc, then growth and folding of a band, then the substorm breakup (sudden brightening, rays, rapid motion, expansion), then recovery with pulsating patches, then a fade to quiet. | AUTO NIGHT (below). The breakup is also an event of its own that you can trigger. |

## How it sounds

Sixty-one sine oscillators, no samples, no noise source:

- **32 curtain columns (green, the body).** Column k sits at x = (k + 0.5) / 32 across the sky and on the k-th of the pitches of the
  chosen scale: the pitches are spread low on the left to high on the right, so the picture is also a spectrum. The pitch
  set is the scale on the root over six octaves (and, if SECOND is on, the same scale on the second note too); up to 64 pitches, thinned
  evenly if there are more. Several columns share a pitch when the scale is sparse and then differ by up to 5 cents (15 cents for
  QUARTER TONE), which is the slow beating that makes it a veil instead of an organ.
- **The sky field** makes each column's loudness: a gentle arc, three travelling components (spatial frequencies 1.15, 2.4
  and 3.7 across the sky, speeds 0.05, -0.08 and 0.13 cycles a second times DRIFT and times a factor that grows with
  activity, each with a slowly wandering jitter) sharpened into folds as activity rises, and a noise of the column's own
  (a new random target every 1.6 s). Brightness travels across the spectrum the way light travels across the sky.
- **Spectral tilt.** At Kp 0 the columns fall 7 dB an octave above the root, at Kp 9 1.5 dB; the right hand takes up to 4 dB
  an octave off that. So the sky is dark and warm when quiet and bright when active.
- **Purple (6 oscillators):** root -12, -6 and +6 semitones, each as a pair a few hundredths of a semitone apart, so they beat at 0.2 to 0.5 Hz.
- **Red (6 oscillators):** three pitches at 55, 68 and 80 % of the way up the scale's pitch set, each a pair 0.014 semitone apart.
- **Sub (2):** the root an octave down and the root.
- **Rays (6 voices of 2):** see the table. **Shimmer (3):** the three highest pitches, with a level that wakes up above Kp 2.
- **COLOUR** weights the three colours (green body, purple, red): green 1 at the middle and 0.6 at either end, purple 1 at the purple end and 0.2 at the red end, red 1 at the red end and 0.12 at the purple end.
- **Loudness.** The bed (columns, purple, red, sub) is held at one RMS whatever the sky is doing (0.085 of full scale at Kp 0 rising to 0.13 at Kp 9, times LEVEL), computed from the amplitudes before the pulsating patches
  dim anything so that pulsation is a real loudness change. Rays and shimmer come on top. A DC blocker (about 4 Hz) and a
  soft limiter finish it; the output cannot leave -1 to 1 and every sample is checked for being finite.
- **Stereo.** WIDTH 0 is mono. SKY OFF scatters the columns across at most +-0.45; SKY LINKED pans each column by its place in the sky,
  so the light travelling from left to right is a sound travelling left to right; SKY MIRROR folds the sky so that the
  outer columns go to the two sides and the middle stays at the centre.

## Controls

D-pad up and down pick a setting, left and right change it, SELECT puts it back (a double tap on a card does too).
L1 with D-pad left and right moves ACTIVITY from anywhere. R1 opens the menu. There are no knobs.

| Setting | Range | What it does |
|---|---|---|
| **Activity** | Kp 0 to 9 in halves | The one master control. Under Kp 2 an ARC, 2 to 4.5 a BAND, 4.5 to 7.5 RAYS, above that a CORONA; a breakup in progress shows BREAKUP; patches wanted shows PULSATING PATCHES. Stick left and right push it. Jack: `Skyveil: Activity`. |
| **Drift** | 0 to 100 % | How fast the folds travel (about 0.3 to 9 times the base speed; it also speeds up with activity). |
| **Pulse** | 0 to 100 % | Depth and rate of the pulsating patches (rate 0.5 to 2 times, depth 35 to 100 %). At 0 there are none. |
| **Colour** | purple 100 % to red 100 % | The balance of the three colours. Stick up and down push it. Jack: `Skyveil: Colour`. |
| **Width** | 0 to 100 % | Stereo width. |
| **Sky** | off, linked, mirror | How the sky field relates to the stereo image. |
| **Scale** | open fifth, suspended, minor, major, cluster, harmonic, whole tone, quarter tone | The pitches the columns sit on. Minor is the minor ninth chord (0 2 3 7 10), major the major ninth (0 2 4 7 11), cluster 0 1 2 7, harmonic the first 36 harmonics of the root, quarter tone 0 2.5 5.5 7 9.5 with three times the detune. |
| **Root** | C1 to C4 (A2 at first) | The note the drone is on, moved into the song key like every pad instrument's. |
| **Second** | off, minor 3rd, major 3rd, fourth, fifth, minor 7th, octave | A second note: the pitch set is the union of the scale on both roots. |
| **Night** | manual, auto 1, 3, 10 or 30 min, hold | Manual uses ACTIVITY. Auto plays a whole night by itself (below). Hold freezes the night where it is. |
| **Seed** | 1 to 99 | Which night: the same seed is always the same night. |
| **Level** | 0 to 150 % | The loudness; the soft limiter is behind it. |
| **Preset** | 1 to 20 | The last row. LEFT and RIGHT load the next or the previous factory preset (every setting above at once, gliding there); SELECT is the first. See Presets below. |

Pads set the root and start the sky: the bottom-left pad is the Root setting and the others climb a minor pentatonic
(0 3 5 7 10 12 ... 36 semitones; the order is `pad_order::rank`). The drone glides to a new root over 2.5 s. A routed note sets the root the same way. The V/Oct jack transposes. Trig
starts it. PLAY (F3) starts and stops it. A stick click is a breakup. The left depth sensor adds activity (up to 90 % of
the way to 9), the right one tilts the colours towards the high partials and a quick move towards it throws a ray.
With no hands, nothing changes.

### Starting, stopping, and the audit

The sky is silent when you open the app. The first pad, note, Trig gate or PLAY starts it. It does not start at zero:
it starts from a faint whisper (a gain of 0.03, -30 dB, after a 50 ms ramp up from nothing so that it does not click) and
swells to full over 6 s with a smooth curve. That is how the real fade-in (6 s, which is right for a drone) and the
sound audit's rule (an instrument must sound within 36 blocks, 0.38 s, of its first pad) agree: the whisper is audible
(a peak of about 0.015 in the first 0.4 s, the audit asks for 0.002) and the test
`silent_until_started_then_a_whisper_swells...` checks that it is still far below full level in that window and that the
whole swell takes the six seconds. Leaving the app, STOP, or PLAY again fades it out over 3 s to exact silence.

## Presets

Twenty factory presets, in the order of a ladder: still and calm first, then colour, then motion, then storms, then the dark
ones, then two whole nights. They go through the shared preset system (`docs/PRESETS.md`), not a mechanism of their own:
`assets/presets/skyveil.json` is the bank (written by `python3 tools/gen_skyveil.py`), the shell's preset sheet (hold F2)
lists it through the generic backend (`instance_params` / `restore_params`), and the app reads the same file for its own
PRESET row. Each preset sets all twelve settings, with the same seed (a new seed is a new set of patches, which would step),
and a short name (14 characters at most), a one-line description and a category.

**On the device:** D-pad up once from ACTIVITY is the PRESET row (it is the last row; it is also the last row of the menu).
LEFT and RIGHT step through the twenty, one at a time; SELECT goes back to the first, which is the sky the app opens on
(its twelve values are the defaults of the settings, a test holds the two together). The panel names the preset on its
top line (`PRESET 7/20  GLASS NAVE`, with a star when a setting has been moved since) and describes it under the readings.
Pads, L1 with D-pad left and right, the stick click and the hands work as before whichever row is picked.

**The sound glides.** Loading a preset changes the settings at once; the engine moves the slow dials (drift, pulse, colour,
width, level) and the stereo places of the steady layers to the new values over about a second (a 0.4 s time constant), the
pitches over 2.5 s (as before) and activity over 0.8 s (as before). Nothing steps: the test renders all twenty in a row and the
largest sample-to-sample step in the second after each switch is at most twice the step the sound makes anyway, plus 0.01
(the closest was Tone Shimmer at 60 % of that bound).

**Roots are registers.** Skyveil's ROOT is moved into the song key like every pad instrument's, so with the default song key
(C major) a stored root of 33, 45 or 57 sounds as A1, A2 or A3 and 24 as A0 (27.5 Hz: a small speaker will not reproduce
it; the line out can). In another song key the same presets sit on that key's pitch.

| # | Name | Category, character | The sound | Key settings |
|---|---|---|---|---|
| 1 | **First Light** | Calm, gentle | The sky the app opens on: a minor band, slow patches. | Kp 2.5, drift 40%, pulse 50%, green, width 70%, sky linked, minor, root 45 (A2), level 100% |
| 2 | **Calm Arc** | Calm, still | Still, wide and green: one low steady sheet, no folds. | Kp 0.5, drift 5%, pulse 0%, green, width 100%, sky linked, suspended, root 33 (A1), level 60% |
| 3 | **Slow Breath** | Calm, breathing | Slow patches breathe through a mirrored minor sky. | Kp 2.5, drift 0%, pulse 35%, green, width 100%, sky mirror, minor, root 33 (A1), level 105% |
| 4 | **Open Hymn** | Calm, hollow | Bare fifths over six octaves with a hint of red. | Kp 1.5, drift 50%, pulse 0%, red 20%, width 90%, sky off, open fifth + fifth, root 33 (A1), level 60% |
| 5 | **Midsummer Dusk** | Calm, warm | A warm major sky, a third added, a red glow. | Kp 4, drift 10%, pulse 30%, red 30%, width 80%, sky linked, major + major 3rd, root 57 (A3), level 75% |
| 6 | **Hung Cloud** | Colour, hazy | Suspended chords hang in deep patches of light. | Kp 3.5, drift 35%, pulse 85%, green, width 80%, sky mirror, suspended, root 33 (A1), level 110% |
| 7 | **Glass Nave** | Colour, glassy | Red glass partials high in a wide, still hall. | Kp 6, drift 0%, pulse 0%, red 90%, width 100%, sky mirror, suspended, root 45 (A2), level 45% |
| 8 | **Harmonic Choir** | Colour, vocal | The harmonic series of one note, drifting like a choir. | Kp 3.5, drift 50%, pulse 0%, green, width 50%, sky linked, harmonic, root 57 (A3), level 50% |
| 9 | **Tone Shimmer** | Colour, bright | Whole-tone pitches, the high shimmer awake, some red. | Kp 7, drift 30%, pulse 0%, red 40%, width 90%, sky linked, whole tone, root 57 (A3), level 40% |
| 10 | **Quarter Drift** | Colour, beating | Quarter-tone pitches beat as the folds race past. | Kp 2, drift 100%, pulse 0%, green, width 60%, sky off, quarter tone, root 45 (A2), level 55% |
| 11 | **Wide Drift** | Motion, sweeping | Fast folds thrown wide across a bright major sky. | Kp 5, drift 100%, pulse 0%, green, width 100%, sky mirror, major, root 45 (A2), level 45% |
| 12 | **Pulse Patches** | Motion, flickering | Deep, quick patches, most with a shallow 3 Hz flicker. | Kp 3.5, drift 50%, pulse 95%, red 10%, width 100%, sky linked, minor, root 57 (A3), level 130% |
| 13 | **Cluster Storm** | Storm, dense | A dissonant cluster with rays flaring across it. | Kp 6.5, drift 40%, pulse 30%, red 50%, width 100%, sky linked, cluster, root 33 (A1), level 45% |
| 14 | **Breakup Storm** | Storm, fierce | Kp 8.5: fast rays and bursts all over the sky. | Kp 8.5, drift 80%, pulse 0%, red 30%, width 100%, sky linked, major, root 45 (A2), level 40% |
| 15 | **Deep Rumble** | Dark, low | A sub-bass root under a purple edge that beats slowly. | Kp 1, drift 40%, pulse 0%, purple 100%, width 40%, sky off, open fifth, root 24 (A0, 27.5 Hz), level 60% |
| 16 | **Polar Night** | Dark, cold | Dark and nearly still: a purple edge in a minor sky. | Kp 0.5, drift 0%, pulse 0%, purple 70%, width 60%, sky off, minor, root 33 (A1), level 60% |
| 17 | **Narrow Hum** | Dark, mono | One mono hum: width zero, bare fifths, no folds. | Kp 1.5, drift 0%, pulse 0%, purple 10%, width 0%, sky off, open fifth, root 45 (A2), level 60% |
| 18 | **Ghost Veil** | Colour, airy | High and soft: suspended pitches in a thin red haze. | Kp 3, drift 0%, pulse 0%, red 40%, width 80%, sky off, suspended, root 57 (A3), level 40% |
| 19 | **Short Night** | Night, story | A whole night in 3 minutes: arc, breakup, fade. | Kp 1, drift 70%, pulse 70%, red 20%, width 100%, sky linked, major, root 57 (A3), auto night 3 min, level 65% |
| 20 | **Long Night** | Night, patient | A whole night in 30 minutes, for a long sit. | Kp 1, drift 30%, pulse 60%, purple 40%, width 90%, sky linked, minor, root 45 (A2), auto night 30 min, level 60% |

All twenty keep Seed 7. Hold (a Night setting) is not a preset: it only means something while a night is already playing, where
it freezes the night, so a preset that names it would do nothing on its own. The two Night presets are measured over their first
36 s, that is, in the quiet arc; the other acts of a night are covered by the story tests.

**How the twenty were told apart (measured, not heard).** `src/apps/skyveil/preset_tests.rs` renders each preset through the
whole app (the preset restored, a first pad, 36 s of audio through the audio processor) and takes six numbers over the steady
12 s to 36 s: spectral centroid, brightness range (how far the centroid of 2 s pieces moves, in octaves), stereo RMS in dB,
modulation depth (the standard deviation of the 50 ms RMS, dB), stereo width (side over mid energy, dB) and the energy
below 250 Hz over the rest (dB). In a space where one unit is half an octave of centroid, a quarter of an octave of brightness
range, 3 dB of loudness, 1.5 dB of modulation, 8 dB of width and 6 dB of low-band balance, every pair of presets must be at
least 1.0 apart; the closest pair is Wide Drift and Short Night at 1.33 (a first pass of the same twenty with the roots as
plain numbers collapsed several presets into one, because the song key moves roots; that is how the registers above were
found). The loudness of all twenty lies within 4 dB (the limit; the measured spread is in AGENTS.md), by the LEVEL of each
preset: First Light keeps 100 % (it is the default), the others were set from the measured RMS to -28.8 dB, Ghost Veil to -30.8 dB
on purpose (it is meant to be the softest). That is a measurement of RMS, not of how loud anything seems, and a
distance of 1.0 in that space says nothing about whether two presets sound different to a listener.

## AUTO NIGHT

`Story::new(seed)` draws the five act boundaries from the seed (quiet arc ends at 12 to 22 % of the night, growth 20 to
30 % later, the breakup 7 to 13 % long, recovery 24 to 34 %, the rest fade) and three wandering sines. `Story::eval`
turns a moment of the night into the activity, how much the patches are wanted and the breakup's strength:

| Act | Activity | Patches | Breakup |
|---|---|---|---|
| Quiet arc | about 0.9 (wandering a little) | none | none |
| Growth | 1.5 up to 5.7 | none | none |
| Breakup | 5.8, plus the breakup's brightening to about 8.5 | none | up to full in 0.5 s |
| Recovery | 5.0 down to 2.8 | wanted from a tenth of the way in | down over half of the recovery |
| Fade to quiet | 2.8 down to 0.9 | fading away | none |

After the fade it stays at the quiet arc (the night does not repeat by itself; choose the length again or change SEED to
start a new one). Each seed gives the same night every time and a different one from every other seed; the boundaries
and the wander differ, and the patches and the noise are seeded too, so the audio is the same sample for sample. Hold freezes the clock.

## Measured

All from `cargo test --release --lib skyveil` on the Mac (see AGENTS.md for the numbers of the day):

- Silent until started; the whisper's peak in the first 0.4 s; the six-second swell; fade-out to exact zero; no step bigger than 0.01 between samples at the start.
- A minute of sound at Kp 0 and Kp 9 for each of the eight scales (with the other settings moved around: LEVEL 150 %, WIDTH 100, every SKY mode, SECOND, an auto night, PULSE): every sample finite and inside -1 to 1, not silent, and the median 10 ms block takes well under 3 ms on the Mac.
- A block with every level at zero is not slower than a loud one (no denormal slowdown).
- RMS at Kp 9 is within 0.5 to 2.5 times the RMS at Kp 0, and its peak is under 0.95.
- Pulsation periods over 400 s: median inside 2 to 20 s, none under 2 s, more than 80 % inside 2 to 20 s (the rest are the dark gaps), and the 10 to 90 % rise of the shaped brightness slower than the fall.
- The 3 Hz flicker: on the rendered audio's 100 Hz RMS envelope, the 3 Hz component is 4 to 25 % of the mean, more than three times what a patch without the flicker shows and more than three times what the neighbouring frequency shows.
- Activity 0, 1.5, 3, 4.5, 6, 7.5, 9: brightness (first-difference energy over signal energy) and motion (how much the columns move) both rise at every step.
- The story visits quiet, growth, breakup, recovery, fade, in that order and once each, for 30 seeds at each of 1, 3, 10 and 30 minutes; the engine's one-minute night does the same, brightens to above Kp 7.5 and ends quiet; the same seed renders the same samples, another seed does not.
- A breakup reaches 90 % in under a second, throws rays, brightens the whole sky by more than four and returns.
- WIDTH 0 is mono; SKY LINKED and MIRROR are more than 1.3 times as wide (side energy over mid energy) as OFF; the left-right balance travels more than 1.5 times as far in LINKED as in OFF.
- The purple band is more than 2.5 times as strong in a purple sky as a red one and the red band 1.8 times in a red sky as a purple one; the body sits on the scale's own pitches and not between them.
- The root, scale and second note set the pitches; changing the root glides (columns in flight after a second); at least 16 of the 32 are.
- The twenty presets (see Presets): each sounds within 0.38 s of its first pad, is finite and under 1.0 after the limiter, all lie within 4 dB RMS of each other, every pair is at least 1.0 apart in the feature space; a load gives exactly the stored values, save then restore gives the same sound, the first preset is the default sky, the factory list is 20 unique names of at most 14 characters, the sheet lists and loads the same twenty, a switch makes no step larger than the bound, a jump of every slow dial in the engine is a glide, and the D-pad reaches the row, steps through all twenty and SELECT returns to the first.
- The audio path makes no allocator call while starting, playing, breaking up, changing scale, a note, a new seed, stopping and restarting (`alloc_guard`), and `rt_audit` covers the app too.

Not measured: the CPU on the Cortex-M7 (the engine is 61 oscillators, one `sine` each per sample, one control step of everything else per 32 samples; the Mac's worst median is quoted in AGENTS.md and is no
estimate of the device), and nothing was listened to.

## What is not done

- No compact layout for the 320 x 240 SNAP screen.
- No audio input to the sky field (optional in the brief; skipped).
- STEVE, picket fence and dunes are not layers of their own (see the table).
- It was not heard, by anyone, and it has not run on hardware.
