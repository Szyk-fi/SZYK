# Busker

Busker is a one-person show in one app: a guitar (or any instrument) goes in, through a Pedalboard effect chain with a
tuner, into four bar-synced loop tracks, over a drummer, and with **Shadow** on, a bass and drums that follow the chords
you play and how hard you play them, and stop when you stop. A setlist of eight songs, five parts each, runs from one
footswitch. A limiter and a feedback hunter keep the PA safe. The mix is published on the audio bus as `Busker`.

Code: `src/apps/busker/`. Manifest: `apps/busker/manifest.toml`.

## Busker as a live host (2026-12-12, new)

Busker can load other installed apps into a **rack** of eight slots and mix them with its own show. Nothing is embedded: a slot listens to the app's published audio on the audio bus, as Synth Host and the effect apps do, so the app is unchanged and still opens and patches on its own (code: `src/rack.rs`, screen model `src/apps/busker/rackui.rs`, panel `examples/slint_common/busker_panel.slint`).

* **PERFORM:** tap an empty card to pick an app; level bar, mute per card; a second tap on a loaded card opens **FOCUS** (that app's own dials from the note bus, MUTE, SOLO, OUT, CLEAR, BACK). The bottom row is scenes A to C, the five parts, FILL and the STOMP.
* **OUT:** each slot goes to Main (the Busker mix), Out 2 (device outputs 3-4), Out 3 (5-6) or Main plus one of them. Needs a device with more than two outputs (`src/out_pairs.rs`); Busker's own guitar, loops and band stay on Main. Only tested on synthetic 4-channel buffers.
* **ROUTE:** Busker's input, and the note outputs of the rack apps (including MIDI Out ports), step to the next destination with a tap.
* **SET:** the eight songs; a tap loads one.
* **Scenes** A to C remember the rack (apps, levels, mute, solo, outputs) and save with the setlist.
* **RACK:** one row per loaded app with its role and output; a tap steps the role label (the guess from the app's name can be wrong). **MIDI:** every MIDI output port and which note outputs play it (read only; send a note output to a port on ROUTE).
* Not built yet: OPEN FULL APP, portrait, the apps' own dials per scene, Busker's private copies of apps. Nobody has run these screens in the real simulator yet.

## What it is not (read this first)

* **Nobody has heard it.** Every sound claim below is backed by tests that render the engine (finite, below 1.0, no
  DC, deterministic, the same at any block size, no allocation in `process`). Whether the band grooves is not something
  a test can say. No real guitar has been plugged in: the chord and dynamics tests use synthetic strums (each note six
  harmonics at 1/n, an exponential decay), not recordings.
* **Shadow is a follower, not a musician.** It reads a chord from the spectrum and plays a root-based bass figure on
  the beat; it does not predict where the song is going, so a chord change is heard about 0.25 to 0.35 s after it is
  struck (the FFT window plus three readings in a row). On a fast change the bass will land late.
* **Chord reading has plain limits.** Only four qualities: major, minor, dominant 7 and minor 7, on all twelve roots.
  A power chord (root and fifth) reads as major. A chord whose third is missing or buried is a guess. Inversions report
  the chord, not the bass note (the bass plays the chord root). Sus, add9, diminished and the rest land on the nearest
  of the four. The thresholds (score 0.62, contrast 0.30) are set from the synthetic strums and white noise.
* **The tempo is the loops' or yours.** Shadow does not track the tempo of your playing. It plays at the song's tempo
  (or the first loop's, or a tapped one) and starts on your first strum.
* **The feedback hunter is a detector of persistent narrow peaks.** A note held dead steady with sustain (an EBow, a
  synth pad) can look the same and get notched. Four notches; the oldest is replaced.
* Mono throughout, as most street amps are. 48 kHz is what was tested.
* CPU below was measured in a shared Linux container (x86_64, release), not on Rove hardware.

## How to use it

1. Open Busker. Plug in on the INPUT page (`Source`: the hardware input, or any app's audio on the bus; with no input
   it says AUTO: NO INPUT, and TEST GUITAR plays a built-in strummed guitar through the chain). The tuner always
   listens; `Tuner mute` silences you while you tune.
2. Pick a sound: pads 13 to 15 recall scenes A, B, C (clean, crunch, warm). A scene holds the whole chain (the pedal
   in each stage and its knobs); what you change is kept in the scene in use.
3. **Stomp** (pad 6, or SELECT). With Shadow on BAND, just start playing instead: your first strum is beat one and the
   band comes in with you.
4. The stomp runs the song: **record** the first loop → **play** (the loop's length sets the tempo) → **overdub** →
   **next part** at the bar line, with a fill into it. A part that records nothing ends the song at the bar on its
   stomp; the next stomp starts the next song with empty loops.
5. Stop playing and Shadow stops after `Stop after` beats; strum again and it comes back at the next bar.
6. A double stomp stops everything and takes back the overdub (or part change) the first stomp began.

## Controls

| Control | What it does |
|---|---|
| Pads 1-5 | Go to part INTRO, VERSE, CHORUS, BRIDGE, OUTRO at the next bar (a fill leads in) |
| Pad 6 / SELECT | STOMP: record, play, overdub, next part, end the song, start the next one |
| Pad 6 twice quickly | Stop, taking back what the first stomp began |
| Pad 7 | Tap: undo the last overdub. Hold: clear the armed track |
| Pad 8 | Tap tempo (refused while loops hold the tempo). Hold: reset the set clock and song count |
| Pads 9-12 | Tap: mute or unmute track 1-4. Hold: the next take goes to that track |
| Pads 13-15 | Scenes A, B, C |
| Pad 16 | A fill now |
| F3 | Start / stop (nothing is taken back) |
| Dials, R1, pages | As on every slide app: the five macros on HOME are Guitar, Loops, Drums, Bass and Master; each page's dials edit its settings; the settings sheet has every setting |

The HOME screen shows the set clock and song count, the song and part, what the next stomp will do, the beat, the chord
Shadow hears, whether the band is in, your dynamics, the drums' level, the bass note, the tuner, and the four loop
lanes.

## Every setting

Presets store these labels, normalised 0..1. Songs (tempo, style, kit, Shadow, bass style and the five parts) and the
three scenes are saved with the instance as text.

### Levels and input

| Label | Range | Default | Notes |
|---|---|---|---|
| Guitar | 0-100 % | 80 | The live guitar in the mix |
| Loops | 0-100 % | 80 | |
| Drums | 0-100 % | 70 | |
| Bass | 0-100 % | 70 | |
| Master | 0-100 % | 80 | Before the limiter |
| Source | AUTO, TEST GUITAR, bus sources | AUTO | AUTO is the hardware input when there is one (else silence: AUTO: NO INPUT) |
| Input gain | -12 to +24 dB | 0 | |
| Scene | A, B, C | A | |
| Tuner mute | OFF, ON | OFF | |
| Reference | 430-450 Hz | 440 | The tuner's A |

### The chain (scene controls)

Each stage holds one Pedalboard pedal (the same DSP, not a copy) or nothing. The knobs are the pedal's own first face
knobs, named as the pedal names them; changing the pedal puts its knobs at the pedal's defaults.

| Stage | Pedals | Knobs shown |
|---|---|---|
| Gate | OFF, quiet_gate | 1 |
| Comp | OFF, studio_comp, squeeze_comp, opto_level, glow_comp | 2 |
| Amp | OFF, glass_amp, tweed_amp, brit_amp, roar_amp, wood_di, amber_drive, tube_push | 3 |
| Cab | OFF, cab_112, cab_212, cab_room | 0 |
| Mod | OFF, chorale, pulse_trem, swirl_vibe, jet_flanger, pure_vibrato | 3 |
| Delay | OFF, clean_delay, tape_echo, bucket_echo, slap_back | 3 |
| Reverb | OFF, room_tone, spring_tank, plate_hall, great_hall | 3 |

Labels: `Gate`, `Gate A`, `Comp`, `Comp A/B`, `Amp`, `Amp A/B/C`, `Cab`, `Mod`, `Mod A/B/C`, `Delay`, `Delay A/B/C`,
`Reverb`, `Reverb A/B/C`. Knobs glide over 20 ms. Synced delay times follow the show's tempo. Changing a stage's pedal
starts the new one from silence (a tail is cut).

### Loops and drums

| Label | Range | Default | Notes |
|---|---|---|---|
| Track | 1-4 | 1 | Which track Track level and Length act on |
| Track level | 0-100 % | 100 | |
| Length | the track's bars | - | Up doubles the track (the loop played twice), down halves it |
| Quantise | FREE, BAR | BAR | BAR: takes after the first start and end on bar lines (a press up to 12 % late ends on the bar just passed) |
| Style | FOLK, ROCK, SHUFFLE, BOSSA, REGGAE, TRAIN, BALLAD, FUNK | per song | Each at three strengths (SOFT, MID, FULL) |
| Kit | RHYTHM 78, COMPACT 6, DIGITAL 7, BOOM 8, PUNCH 9, RHYTHM 8K | RHYTHM 8K | Analog Drums' own voices and recipes |
| Tempo | 60-180 BPM | per song | Locked while loops hold it |
| Swing | 0-60 % | 0 | Delays the off sixteenths |
| Fills | OFF, ON | ON | A fill in the half bar before a part change, a crash on its downbeat |

The first loop's length sets the tempo: the smallest power-of-two number of bars that gives at least 75 BPM. A take
under 0.25 s is thrown away. Loops are 24 s each at most.

### Shadow

| Label | Range | Default | Notes |
|---|---|---|---|
| Shadow | OFF, DRUMS, BASS, BAND | BAND | DRUMS: the drums follow your dynamics and stop when you stop, no bass. BASS: the bass follows your chords, the drums play the part's strength. BAND: both |
| Bass style | ROOT, ROOT-5TH, WALKING, OCTAVES | per song | WALKING steps root, 3rd, 5th and a leading note below the next root |
| Bass tone | 0-100 % | 40 | Cutoff and resonance of the bass voice (Analog Drums' acid bass voice) |
| Follow | 0-100 % | 70 | How far the drums follow your dynamics instead of the part's strength |
| Stop after | 1-8 beats | 2 | Quiet beats before the band stops |
| Sensitivity | 0-100 % | 50 | What counts as playing: -24 dBFS (0) to -60 dBFS (100) |

How it listens: a short-time Fourier transform (8192 samples, a reading every 2048) gives a 12-bin chroma (local spectral
peaks from 110 Hz to 2.5 kHz, square-root compressed); that is matched by cosine similarity to 48 chord templates built
from each note's first six harmonics (Gomez 2006); a new chord must win three readings in a row and beat the held one
by 0.03. An envelope follower finds strums (fast against slow envelope, 80 ms refractory); the strum strength sets the
intensity, which picks the groove strength and the velocity.

### Song

| Label | Range | Default | Notes |
|---|---|---|---|
| Song | 1-8 | 1 | Loading a song loads its tempo, style, kit, Shadow and parts |
| Part | INTRO..OUTRO | INTRO | The part the four settings below edit |
| Part scene | A, B, C | per part | Recalled when the part starts |
| Part drums | OFF, SOFT, MID, FULL | per part | |
| Part loops | track mask | per part | Which tracks play in the part |
| Part records | none, track 1-4 | per part | The track its stomp records; none: its stomp ends the song |

### Safe

| Label | Range | Default | Notes |
|---|---|---|---|
| Gig safe | OFF, ON | ON | OFF: a soft clip at 0.98 instead of the limiter and no hunting |
| Ceiling | -12 to -0.5 dB | -1 | Limiter: 64-sample look-ahead (1.3 ms), 120 ms release |
| Howl sense | 0-100 % | 50 | A peak 32 dB (0) to 20 dB (100) above its neighbourhood for 12 to 5 readings, not decaying 3 dB |
| Notch depth | -24 to -6 dB | -15 | Q 16, at the peak's frequency (parabolic fit between bins) |
| Notches | 0-4 | - | Shows how many are set; turn it down to clear them |

## Measured

Mean 909 us, worst 1,734 us per 512-frame block at 48 kHz against a 10,667 us budget (shared Linux container,
x86_64, release build; a full show with Shadow, a loop and an overdub). Not measured on Rove hardware.

Tests: 23 in `busker::`: the test guitar through the chain; the first loop sets the tempo and plays; later takes start
and end on bar lines; overdub, undo, half and double; mute and a part change; the stomp through a whole song to the
next; the double stomp; the drums play and stop; every groove complete; seven chords named (C, Am, G7, Dm7, E, Em, D); a
held chord read once and a change followed within half a second; noise and silence name no chord; Shadow starts on a
strum, plays C then G in the bass and stops two beats after you do; harder strums raise the intensity and the groove;
the hunter notches a growing 1234 Hz howl within 4 Hz and leaves a plucked note alone; the limiter holds its ceiling;
every setting moves and resets; save and restore; finite, bounded, DC-free, deterministic, block-size invariant and
allocation-free output; plus the slide's conformance and "every setting is on a page" tests.

## Not delivered or approximated

* No tempo tracking of your playing (Shadow plays at the set tempo, starting on your strum).
* No key or progression prediction; the bass follows, it never anticipates.
* Chord qualities beyond major, minor, 7 and m7 are not recognised as such.
* No stereo, no separate guitar and mix outputs, no per-track effects.
* Loops are not saved with the instance (only the songs, scenes and settings).
* Changing a stage's pedal cuts its tail; there is no spill-over.
* The tuner runs on the interface thread from a copy of the input (YIN, Amp Neural's own), a few frames behind.
* Not opened in the live window; nothing has been heard.
