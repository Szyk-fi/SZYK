# Monsoon

Monsoon is rain you can play. This page is about the second version: twenty factory kits, thunder you can tune, a rhythm
layer, and a lightning flash on the screen. The first version (a weather that moves by itself, 16 surfaces on the pads,
buckets, wind, a room) is in `docs/USER_MANUAL.md` section 3.18 and is unchanged underneath. Code: `src/apps/monsoon.rs`
(the app, the rows, the panel), `src/apps/monsoon/engine.rs` (the sound), `src/apps/monsoon/tests.rs` and
`src/apps/monsoon/preset_tests.rs` (the tests), `assets/presets/monsoon.json` (the kits, written by
`tools/gen_monsoon.py`).

## What was asked for

"Some variation in the rain drops, thunder etc.; light and pleasant, deep bass and rhythmic, and a bunch of others." "A few
sound kits as well. Maybe 20." "The rain drops one is cool but it needs something else."

So there are two things: the kits, which are twenty places in the space of sounds the app can already make, and "something
else", which is new: thunder that is played rather than rolled, and drips that keep time.

## The twelve rows

Root, Weather, Change, Wind, Lock, Space (the first six, from the first version), then four new ones, then Preset, which
is last so that every older row keeps its place.

| Row | Values | What it does |
|---|---|---|
| Tuning | Sevenths, Major, Pentatonic, Whole tone, Open, Dorian, Strange, Low fifths | The set of six chords the lightning moves through. A row of four pads is the four notes of the current chord. |
| Surface | Rain, Chimes, Metal, Wood, Sub, Music box, Frozen, Tins | The material of the four rows of pads (ring time, brightness, the partials, and whether a drop rises into its note or falls into it). |
| Groove | Eaves, Four, Off-beat, Broken, Triplet, Poly, Sparse, Dense | The rhythm layer (below). |
| Swing | 0 to 100% | How late the off steps of the groove fall (up to a third of a step). |
| Thunder | Off, Distant, Roll, Rumble, Crack, Storm, On beat | The thunder the lightning brings (below). |
| Preset | the 20 kits | The last row. D-pad up from Weather wraps round to it; left and right step; SELECT is the first kit. |

That is twelve rows, the most the menu allows. The stick pushes Weather (X) and Wind (Y), as before.

## Thunder

Thunder is a family of events, picked by the Thunder row. Each is made of a sine and its fifth (or octave) under noise
that has been low-passed and slowly rolled by two low-frequency oscillators, so it grumbles instead of hissing, and every
one is tuned: its pitch is the tonic of the chord the lightning moved to, folded into the octave that suits the family. So
the thunder follows the key and follows the lightning. The families:

| Setting | Attack | Length | Where | Feel |
|---|---|---|---|---|
| Distant | 1.4 s | 7 s | wide, off to a side | A far roll, quiet. Arrives 1.5 to 4 s after the strike. |
| Roll | 0.3 s | 4.5 s | slightly wide | The roll. Arrives 0.4 to 2.2 s after. |
| Rumble | 0.5 s | 7.5 s | centre | Deep (the lowest octave), long. |
| Crack | 4 ms | 1.6 s | wide | A noise crack with a thump an octave above the tonic. Arrives almost at once. |
| Storm | | | | A crack, and a roll 0.35 s after it. |
| On beat | | | | A rumble that lands on the beat: the strike waits for a beat of the project tempo, the thunder follows two or four whole beats later. |

Lightning comes by itself only in heavy rain (above 60%: about every 25 s in a full storm, the timer running faster the harder it rains); a mist has none. A
click of the stick is lightning now. A routed note below C2 is a thunder clap at that pitch (a Roll, a Crack for the
louder ones), so a sequencer can play it. Off turns the thunder off; the lightning still moves the chord and flashes.

On the screen the lightning is a flash: a white glow over the field the moment it strikes (it is a radial falloff to nothing
before the edge of the square, so there is no hard shape), and a second glow at the bottom when the thunder arrives, scaled
by how loud it is. The later the thunder, the further off the strike.

## The rhythm layer

The Groove row lays drips on a grid of steps that follows the project tempo (the `Clock`), three lanes at a time: the
puddles (the kick), the wood or tin in the middle, and the glass (the hat). Each step has a digit: nothing, a ghost, a drip
or an accent. The groove is its own clock in beats (a position that advances by block length over beat length), so a tempo
change moves it without a jump.

- Swing delays every odd step of the sixteenth-note grooves by up to a third of a step.
- Lock (an older row) says how exactly the drips keep time: at 100% every drip is within one audio block of the grid
  (a test measures this); at 0% each wanders by up to about a tenth of a step.
- Ghost drips: on the empty steps of the middle and the hat lanes a quiet extra drip falls now and then, more of them
  in heavier rain.
- Groove 0, Eaves, is the original (three drips at fixed rates), and is what the first kit uses.
- Poly lanes repeat at different lengths, so it drifts across the bar and comes back.

Nothing is created on the audio thread: the drips are scheduled into a fixed table of 32 pending slots and the drops into
48 voices.

## The twenty kits

A kit is a place in the space of the twelve rows. The first is the app's own opening sound, and its values are the rows'
defaults (a test holds the two together). A kit never changes a row it does not set, and loading one glides the room (over
0.6 s), the wind (0.3 s) and the loudness (0.4 s), and only drops that start after the change use the new surface, so
nothing steps.

| # | Kit | Group | Line |
|---|---|---|---|
| 1 | Open Sky | Light | The rain the app opens on: sevenths, eaves, a roll. |
| 2 | Soft Mist | Light | A hush of tiny drops in a pentatonic mist. |
| 3 | Glass Chimes | Light | Slow chimes on glass, a few notes at a time. |
| 4 | Garden After | Light | After the rain: soft wood drips, far thunder. |
| 5 | Music Box Rain | Light | Tines of a music box in triplets, pentatonic. |
| 6 | Frozen Drips | Light | Tiny glass ticks, whole tone, a long cold room. |
| 7 | Sub Drops | Deep | Bass drops that fall into their note, long rolls. |
| 8 | Rolling Deep | Deep | Storm weather over sub drops and a huge rumble. |
| 9 | Drip Groove | Rhythm | Drips as a four-on-the-floor kit, thunder on the beat. |
| 10 | Swung Gutter | Rhythm | Wood drips on the off-beat with a heavy swing. |
| 11 | Broken Kit | Rhythm | Tins in a broken pattern, ghost drips between. |
| 12 | Triplet Rain | Rhythm | Three to a beat: glass drips in triplets. |
| 13 | Metal Roof | Place | Hard rain on sheet metal and a crack of thunder. |
| 14 | Jungle Canopy | Place | A wet canopy: wood drips, a crack and a roll. |
| 15 | City Rain | Place | Gutters and cars: metal drips off the beat. |
| 16 | Wooden Temple | Place | Temple blocks and open fifths in a vast hall. |
| 17 | Tin Cans | Place | Rain on a row of cans, a dense dorian patter. |
| 18 | Far Storm | Storm | A storm over the hill: distant rolls and gusts. |
| 19 | Odd Weather | Strange | Diminished chords, a polyrhythm, thunder on the beat. |
| 20 | Drone Downpour | Storm | A wall of long chimes in a flooded room. |

They reach the factory list through the shared preset system (`src/presets/factory_data.rs` already named the bank): hold
F2 for the sheet, or use the Preset row. A star after the name on the panel means a row has been moved since the kit was
loaded. A restored sound (a saved patch, a user preset) is not overwritten by its kit: Monsoon writes its own
`restore_params` (the `own_restore` arm of `szyk_host_methods!`), as Skyveil does.

## How the kits are told apart and kept level

Nothing here was listened to. "Different" and "level" are measured, on audio rendered through the whole app (its audio
processor, with the same two lightning strikes at 4 s and 20 s in every kit), over 30 s of a 40 s render:

- Features: the spectral centroid (Hz), the onset density (onsets a second), the share of energy below 250 Hz, the
  rhythmic regularity (the strongest autocorrelation peak of the onset strength between 0.1 and 2 s: random rain has
  none, a groove has a clear one) and the thunder level (the loudest 2 s of the band below 150 Hz in the 8 s after a
  strike). They are scaled (log for the frequency features) and the test `the_twenty_kits_are_pairwise_distinct_by_measured_features`
  requires every one of the 190 pairs to be at least 1.0 apart in that space (`MIN_DISTANCE`). Measured: the closest pair is
  Open Sky / Odd Weather at 1.15, then Soft Mist / Broken Kit at 1.26 and City Rain / Odd Weather at 1.48; every other pair is
  further apart.
- Loudness: the stereo RMS in dB must agree to within 4 dB across the twenty. Before the trims the spread was 19.1 dB (Rolling
  Deep at -12.0 dB and Drone Downpour at -13.5 dB against Frozen Drips at -31.1 dB). `KIT_TRIM` is a gain per kit (the table
  is printed by the ignored test `calibrate_trims`: `cargo test --release --lib calibrate_trims -- --ignored --nocapture`);
  with it the measured RMS runs from -25.74 to -25.19 dB, a spread of 0.55 dB. The trim goes into each drop (and each thunder
  voice) as it starts, not onto the output, so a drop that is already ringing keeps the loudness of the kit it began in and
  a switch between kits steps nothing; the wind, which ducks under the drops, is scaled by the glided trim.
- Every kit's output is finite, inside +-1 and not silent (`every_kit_is_finite_bounded_and_not_silent`).
- Switching: `switching_kits_does_not_click` switches between 25 pairs of kits (every neighbour, and some far apart, including
  the loudest to the quietest) after 12 s and checks that, in the 1.5 s after, no step between two samples is more than 1.6
  times the largest step either kit has on its own (plus 0.01), and that the output stays finite and bounded.
- The character of a name is checked where it can be: Sub Drops has a centroid under half of Glass Chimes and more low-band
  energy than Soft Mist by 6 dB; Drip Groove has a clearly stronger rhythmic regularity than Soft Mist and Jungle Canopy;
  Rolling Deep has more thunder than Soft Mist by 3 dB; Tin Cans is busier than Soft Mist. The same kit and seed render the
  same audio twice, and the kit list is twenty unique, short, original names with a line each.

## What is not done, and what could not be tested

- No kit, no thunder and no groove has been listened to; the tests above measure, they do not hear. The thunder is
  synthesised (tuned sines and fifths under rolled noise), not recorded, and has not been compared with the real thing.
- Nothing has been run on the hardware; the cost of 48 drop voices, four thunder voices and the room on the Cortex-M7 is
  not measured.
- The picture is checked for finite numbers and for the presence of the flash, not for how it looks on a real panel beyond
  the stills in `progress-shots/monsoon1-*.png`.
