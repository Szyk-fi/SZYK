# Trellis: feature parity with a chord-keyboard synthesizer

Trellis (`src/apps/trellis/`, `apps/trellis/manifest.toml`) is a chord instrument for the Rove: one pad plays a whole chord, and
the rest of the machine (playing styles, a loop, a sound engine, effects, a bass, notes out) is built around that.

It is **functionally inspired by** chord-keyboard synthesizers, in particular the Orchid by Telepathic Instruments (manual v3.1,
help.telepathicinstruments.com, and published reviews). Only functions are matched. The name, artwork, text, panel layout,
colour scheme and factory sound names of that product are not used: Trellis has its own name, labels, look and 24 original
sounds. "Orchid" is a product name of its owner and appears in this file only to say what the app is inspired by.

Status words: **PRESENT** = the Rove already had it before this app; **BUILT** = built for Trellis; **PARTIAL** = built with a
stated difference; **NOT POSSIBLE** = cannot be done on this hardware or in this software, with the reason.

## Playing chords

| Function of the original | Status | In Trellis |
|---|---|---|
| Four chord-type buttons (major, minor, suspended, diminished) | BUILT | Top row of the CHORDS layer: Maj, Min, Sus, Dim. Held while a key is pressed. |
| Four extension buttons (6, m7, M7, 9) that stack | BUILT | Second row: 6, m7, M7, 9. They stack, and the chord symbol follows the notes (Maj + m7 reads as a dominant seventh). |
| One-octave keyboard that plays the chord | BUILT | Bottom two rows: eight keys (a major scale from C, or the degrees of the key lock). The NOTES layer has all twelve. |
| Re-voicing a held chord when a button changes | BUILT | Extra Notes: "New notes only" adds just the new notes, "Whole chord" strikes it again. |
| Three play styles (Simple, Advanced, Free) | PARTIAL | Chord Style: Simple (one extension), Advanced (stacks), Free (extensions alone, unions of triads). The original does not document its exact rules; these are our reading of them. |
| Chord voicing dial (inversions) | BUILT | Voicing: three inversions down to three up. |
| Single-note mode (split or full range) | BUILT | Single Notes: Off, Split (upper half plays notes), Full. Not affected by the playing mode. |
| Key lock with "harmonic quantisation" | BUILT | Key Lock, Key (12) and Scale (16 scales from the shared scale table): keys become the scale's chords; notes outside the scale snap to the nearest scale tone (ties go down). Chord buttons override it. |
| Transpose in semitones | BUILT | Transpose, plus 12 down to 12 up. |
| Dedicated bass voicing | BUILT | Bass Octave, Bass on/off, Bass Mode (Root, Key, Octaves, Solo) and a bass sound of its own (four). |
| Velocity sensing option | BUILT | Velocity: on uses pad pressure (and MIDI key velocity); off is fixed. |
| Play a chord from an outside keyboard | PRESENT + BUILT | Any MIDI keyboard or app that sends notes plays the chords (`notes_in`). The original has no MIDI input; Trellis does. |

## Performance

| Function | Status | In Trellis |
|---|---|---|
| Strum, strum over two octaves | BUILT | Play Mode Strum / Strum 2 oct; Play Amount sets the speed; Strum Direction (down, up, alternate). |
| Slop (random timing) | BUILT | Play Mode Slop. Every note still plays; only the timing scatters. |
| Arpeggiator, over two octaves | PRESENT + BUILT | Arp / Arp 2 oct run the ARP app's own engine (`apps/arp/engine.rs`), so orders, swing and gate are shared. Play Amount picks the order. Arp Rate and Arp Gate. |
| Rhythmic pattern mode | BUILT | Pattern: eight rhythms played as whole chords, using the ARP lanes. |
| Harp (sweeps over many octaves) | BUILT | Harp: three octaves, speed from Play Amount. |
| Performance dial picks speed or sequence | BUILT | Play Amount (and the hero pair Play Mode / Play Amount). |
| Everything synced to BPM | PRESENT + BUILT | Sync: Follow uses the shared device transport; Own uses Trellis's tempo. |
| Keep the play mode across sound changes | BUILT | Keep Play Mode. |

## Loop

| Function | Status | In Trellis |
|---|---|---|
| Looper, free (starts on the first note) | BUILT | Loop Length "Free": records from the first note until stopped. |
| Looper synced to bars with count-in | BUILT | Loop Length 1, 2, 4, 8, 16 bars with a one-bar count-in (clicks). |
| Overdub, unlimited layers | PARTIAL | Layers are unlimited; the loop holds 4096 gestures in total, after which further gestures are not recorded (there is no on-screen warning yet). |
| Undo, which becomes clear at the last layer | BUILT | Undo row / pad; the Loop row's reset clears. |
| Pause and resume | BUILT | Loop row, turned down while playing. |
| Quantise (1/4 to 1/32, 1/12, 1/24) | BUILT | Quantise: Off, 1/4, 1/8, 1/12, 1/16, 1/24, 1/32. |
| The loop follows the tempo | BUILT | Gestures are stored in beats (960 per beat), so changing the tempo changes the loop. |
| Save loops | NOT POSSIBLE as a feature of the original (it cannot either) | Loops are not saved here either. Stated plainly in the manual. |

## Sound

| Function | Status | In Trellis |
|---|---|---|
| Virtual-analog engine | BUILT | Analog: PolyBLEP saw and pulse, detuned saw, sub, noise, low-pass filter, two envelopes. |
| FM engine | BUILT | FM: two phase-modulation pairs, ratio table, decaying index, feedback. |
| Vintage reed piano engine | BUILT | Reed: harmonics, tine partial, pickup non-linearity, key click. |
| Eight voices | BUILT | Eight chord voices plus four bass voices; the oldest voice is stolen. |
| About 50 factory sounds, not editable | PARTIAL | 24 original sounds. Unlike the original they are editable (Cutoff, Resonance, Attack, Decay, Sustain, Release, Filter Env, Timbre, Detune, Sub, Texture, LFO Rate, Vibrato, LFO Filter), and your own go in Moments. |
| Saving your own sounds ("coming soon" on the original) | BUILT | The kit's Moments layer saves and recalls all 63 controls. |
| Eight effects with one intensity each (reverb, delay, chorus, phaser, flanger, drive, tremolo, ensemble) | BUILT | Effect (which) and one amount per effect, all eight at once. |
| Keep the effects across sound changes | BUILT | Keep Effects. |
| Metronome with level and click sounds | PARTIAL | Metronome on/off and Click Level; one click sound (an accented click on the bar). |
| Volume | BUILT | Volume (its own CV input is the knob's: it adds to the knob). |

## Display and controls

| Function | Status | In Trellis |
|---|---|---|
| Six view modes (scope, chord, keyboard, chord and keyboard, notes, geek-out) | PARTIAL | View: Scope, Chord, Keys, Chord+Scope, Tones, Scope+Keys. There is no "geek-out" page. |
| Loop ring indicator | PARTIAL | A progress bar along the foot of the picture (and the loop state in the page line). |
| Chord name and note names on screen | BUILT | Chord symbol as the title, note names in the picture. |
| Dedicated knobs | PRESENT | The Rove's two knobs (hero pairs of controls), the D-pad and the stick. |

## Connections

| Function | Status | In Trellis |
|---|---|---|
| 3.5 mm audio out, volume, output choice (auto, headphones, speakers, both) | PRESENT | The shared audio bus, mixer and output routing of the device. Output selection is the device's, not an app setting. |
| MIDI out on 5-pin and USB, default channels 1 chords, 2 performance, 3 bass | PARTIAL | Three note routes ("Chords To", "Play To", "Bass To"): each sends to any instrument, app or MIDI out the note bus knows. The channel numbers are those of the device's MIDI routing, not fixed per stream. |
| MIDI in | PRESENT | `notes_in`: the original has none. |
| MIDI clock | PRESENT | The device clock is shared (Sync: Follow). |
| CV out | PRESENT | V/Oct, Gate and Trig outputs follow the notes (the original has no CV). |
| Mod inputs for the controls | BUILT | A ModBus input for every continuous or stepped control (not for actions and routes), plus V/Oct (transposes what is played, 60 semitones per unit) and Trig (plays the chord of the Key while high): 58 inputs. |
| Battery | NOT POSSIBLE here | The Rove's power is the device's. Nothing for an app to do. |
| Firmware update over WebMIDI | NOT POSSIBLE | Not a function of an app. |
| Single-octave hardware keyboard | NOT POSSIBLE as hardware | The Rove has a 4x4 pad grid, no key bed. The CHORDS layer maps the original's 8 buttons and an octave of keys onto the 16 pads; the NOTES layer gives all twelve notes. |

## What differs on purpose

- 16 pads instead of 8 chord buttons plus 13 keys, so extensions on the NOTES layer are a hold (Triad Hold, Extension Hold) and
  the CHORDS layer has eight keys.
- Loops are in beats, not in recorded audio, so they follow tempo changes (and cannot be saved).
- Arp, Pattern and Harp share the ARP app's engine instead of a second copy.

## Rights note

The name "Trellis", the labels, the sound names and the look (spruce graphite and amber, Rajdhani and IBM Plex Mono) are original.
No logo, text or preset name of the inspiring product is used. Chord naming (Maj, Min, Sus, Dim, 6, m7, M7, 9) is common musical
vocabulary. A rights review before release should still look at: the four-plus-four button arrangement (a functional layout, but
it is the original's best-known feature), and whether "chord synth" as a kicker is acceptable.
