# Constellation

A living chord cloud. A sky holds three to seven **stars**. Every star is its own small voice group: it has its own set of chord tones, its own pulse rate and phase, its own place in the stereo image and its own brightness on the screen. Together they make slow music that never repeats the same way twice and is always in your key and scale.

It replaces the old Collection-engine Constellation (one pad-driven chord pulsing at one rate, behind a menu of roughly a hundred rows). The old app is gone; see AGENTS.md, "Constellation redo", for what was removed and why.

Not heard by a person yet, and not run on the Cortex-M7. Everything below that says "measured" was measured on the Mac with the tests named in the last section.

## How it sounds

* **Three layers.** A slow *anchor* star holds the root of the chord (a soft, low swell). *Chord* stars take the other chord tones at mid pitch, each at its own pulse. *Sparkle* stars are fast and high and ring for a moment.
* **Polyrhythm.** The stars' pulse lengths are different numbers of beats (for example 4, 3, 2 and 0.5 in the sky called Crown), so the pattern between them takes a long time to come round. PULSE sets the tempo (52 to 140 BPM) and also how far apart the stars' rates are: at the lowest PULSE the rates are close together (a gentle sway), at the highest they are at their full ratios.
* **Linked stars.** In some skies one star is *linked* to another: it fires with its leader (together), or half a pulse after it (call and answer).
* **Harmonic motion.** A slow progression of four chords (the I chord first, then others from the key's own scale) moves under all the stars. MOOD picks how adventurous the progression is (four tiers, from I IV I V to I iii vi IV). MOTION sets how long each chord lasts (from about 3 beats to 24, or STILL: one chord for ever). Each star goes to the *nearest* octave of its next chord tone, so voices move by small steps (voice leading).
* **Key lock.** Every note is a note of the chosen scale, and a tone of the chord that is sounding. Not one sounds outside, for any key, any of the eight scales, any MOOD.
* **Spice.** PURE (triads), SEVENTHS, NINTHS or SUSPENDED (a fourth in place of the third): a few chord tones swap, still in the scale. MOOD sets how often.

## Controls

Eight on the main screen, three more behind **MORE** (press down from the eighth). D-pad up and down pick a row, left and right change it, SELECT puts it back, a double tap on a card puts it back. L1 with D-pad left or right moves MOOD from anywhere. R1 opens the menu.

| Row | What it does |
|---|---|
| SKY | Which sky: Trine (3 stars), Kite (4), Lyre (5), Crane (5), Crown (6), Harbour (7). Each has its own stars, layers, rates and links. |
| KEY | The tonic, C to B. |
| SCALE | Major, Minor, Dorian, Lydian, Mixolydian, Phrygian, Major pentatonic, Minor pentatonic. |
| MOOD | Calm and close (a plain progression, notes near the middle, soft) to adventurous (a wider progression, the stars spread over their full registers, brighter, more tension). |
| PULSE | Tempo, and how far apart the stars' rates are. |
| DENSITY | How many stars play (one at the lowest, all at the highest) and how often each pulse is played. |
| MOTION | How fast the chords change. |
| TONE | Soft and long to bright and short. |
| MORE: SPICE | PURE, SEVENTHS, NINTHS, SUSPENDED. |
| MORE: SYNC | FREE (PULSE sets the tempo) or CLOCK (the device clock sets the tempo, and the beat while it runs). |
| MORE: LEVEL | The output level. |

The sky opens **silent**. It comes up when you press PLAY (F3) or the first pad, or when a note arrives on its Notes input. PLAY again or STOP ends it.

Pads follow the pad layout (bottom left is the first pad): the **bottom two rows** play the chords (the chord on scale degree 1 to 8, the sky carries on from there) and the **top two rows** pluck stars 1 to 8 at once, whatever DENSITY says. The stick moves MOOD (left and right) and PULSE (up and down). The left depth sensor adds stars, the right one adds MOOD.

## Where it plays

By default it plays its own sound. On the patch map its **Notes** cable can send every star's notes to another instrument instead (the sky then moves and sends and its own output is silent), or to nothing (signal only). A note played into it (from a sequencer or the Arp) names the chord and raises the sky. There is no Plays row in the menu: with at most twelve rows there is no room for one, and the patch map already has the cable.

## Jacks

Inputs: `Constellation: Tension` (MOOD), `Root note` (KEY), `Tone color` (TONE), `Voices` (DENSITY), `Pulse rate` (PULSE), `Motion` (MOTION), `V/Oct`, `Trig`, `Level`, and `Mixer: Constellation Level`. V/Oct moves the key in whole semitones and, past an octave, the whole sky by octaves. Trig acts like a note held while its gate is high (at the V/Oct pitch, or the key's root with V/Oct unpatched): it names the chord and raises the sky.

Outputs: `V/Oct Out`, `Gate Out`, `Trig Out`. **V/Oct Out follows the latest note**: whichever star played last, mono, last note wins (0 is middle C, one unit is 60 semitones). Gate Out is high while any star's note is held; the notes sent out are shorter than the voices ring (an anchor holds its whole pulse, a chord star about half, a sparkle less than half) so the gate has gaps between the stars. Trig Out is a short pulse on every fresh gate.

## Leaving the app

PLAY or a pad puts the sky in the *self-running* state: it keeps playing when you leave, its clock keeps time, and STOP, PANIC and the MIXER hold end it (the manual's "keeps playing" list names it). A sky raised only by a routed note plays while you are in the app and goes quiet when you leave, like a hand-played instrument; notes that keep arriving from another app unmute it again.

## Factory skies

Twelve, in five groups (Still, Deep, Drift, Bright, Wild): Lantern Hours, Low Tide Choir, Paper Moons, Glass Orchard, Harbour Lamps, Slow Comet, Crown of Wires, Night Ferry, Sparrow Code, Amber Weather, Static Garden, Velvet Orbit. Each is a setting of the same eight-plus-three rows; they differ measurably (see below).

## Old saved states

A state saved by the old app (Root note, Octave spread, Inversion, Glide, Tension, Voices, Tone color, Instrument, Attack, Tail length, Main scale, Octave and the rest) still loads. None of those labels is a row of the new app, so every row stays at its default and nothing panics (tested with the old labels, with positions outside 0 to 1 and with entries that have no position).

## Measured (on the Mac)

`cargo test --release --lib constellation` runs 28 tests (25 in the app's own file, 3 in the stop audit), all passing:

* every note is in the scale and on a tone of the chord for all 8 scales, 12 keys and 3 moods (about 13 700 notes, six seconds each);
* the stars' pulse intervals differ and stay in ratio (3 against 2 exact to 2%, no wobble beyond 10 ms) and the leaders of every sky differ by at least 10%;
* the progression is visited in order and returns;
* MOOD and DENSITY are monotone on measured outputs (tension and spread, stars and notes);
* no more than twelve rows, eight on the main screen;
* an old saved state loads; the app is silent at open and sounds at once after PLAY or the first pad;
* sixty seconds of rendering at the extremes is finite and bounded, with no allocation on the audio path (the studio allocation guard);
* the twelve skies are pairwise distinct on a measured vector (notes per second, pitch range, how uneven the gaps are, how much of what sounds together clashes);
* registry, manifest, port, docs, walk, defaults, pad-order, glass-controls and stop/sound audits that cover it.

## What is not done

* Nobody has listened to it. The skies and the levels were set by measurement, not by ear.
* Not run on the Cortex-M7; the audio cost was not measured there.
* SNAP (320 x 240): not done.
* Pictures: `PORTAMAX_VERIFY=constellation` writes `const1-*.png` (the Rove screen at 800 x 480).
