# Foundry

Foundry is an avant-garde percussion instrument for the Rove: eleven synthesized sound sources (struck bars, plates,
bowls and skins, a prepared string, dust and Geiger clicks, FM metal, breath / scrape / stick-slip friction, a spring
or a can, digital glitches, a sub thump) on eight lanes. Each lane turns its source into rhythm with its own
generator (Euclidean or chance, its own length, accents, ratchets, lay-back), or into a texture (a cloud of strikes).
A conductor moves every lane at once; a resonator bank and a reverb are shared; pads play the lanes live.

Code: `src/apps/foundry/`. Manifest: `apps/foundry/manifest.toml`. Max asked for "a percussion app that makes a bunch
of different avant-garde sounds and textures and makes them into rhythms".

## What it is not (read this first)

* **Nothing here has been listened to by a person.** The tests render every source and every kit and check that the
  output is finite, audible, below 1.0, free of DC, deterministic, the same at any block size and allocation free.
  Whether any of it sounds good is not something a test can say. The kit names (GLASS RAIN, TEMPLE, DATA ROT...)
  describe what the settings were reasoned to do, not what anyone heard.
* It plays no samples. Every sound is synthesized when it is struck.
* The sources are models, some of them simplified (see "Not delivered or approximated"). The mode ratios of the
  struck objects are textbook formulas, but real bowls and plates are not ideal.
* It is not a step sequencer you draw notes into. Rhythm comes from the generators; you can play hits into a lane
  (RECORD), but there is no grid editor.
* Scenes live in memory only: they are not saved with a patch or to the card.
* CPU figures below were measured on the Linux build machine (x86-64, release), not on Rove hardware.

## How to use it

1. Open Foundry. It opens on the slide's HOME with the FOUNDRY kit and the transport stopped.
2. Press SELECT (or F3, or the PLAY / STOP pad) to run it. The eight lanes are the rows on HOME: each row is as long
   as its lane (lanes of different lengths drift against each other), lit cells are this cycle's hits, the orange
   ones accents, a mark under a cell a ratchet, the ring the step playing. A texture lane is drawn as its cloud.
3. Turn the conductor on HOME: DENSITY thins or fills every lane, CHAOS rolls a share of every cycle afresh (0 = every
   cycle the same), TENSION brings in accents and ratchets and makes the strikes brighter and shorter. SPACE is the
   reverb's return, TEMPO the tempo.
4. Strike a pad of the top two rows: that lane sounds and becomes the lane the pages edit. Hold a pad firmly and it
   rolls (faster the harder you press).
5. Go through the pages (R1, K1, or the bar's names) to change the lane picked: LANE (mode, length, hits, rotation),
   FEEL, SOURCE, MIX, TEXTURE. GROOVE has swing, the A/B morph and which side you edit. SPACE, SCENES, KIT.
6. Store what you have in a scene (SCENES layer: hold a top pad), keep playing, mutate, recall.

## Controls

| Control | What it does |
|---|---|
| Pads 1-8 (top two rows), layers PLAY and SOLO | Strike lanes 1-8 (velocity from the pad; held with pressure above a quarter: a roll of 8ths to 32nds). Picks the lane. While RECORD is on and the transport runs, the strike is written into the lane's nearest step |
| Pads 9-16, layer PLAY | Mute lanes 1-8 (lit green = playing, red = muted) |
| Pads 9-16, layer SOLO | Solo lanes 1-8 |
| Pads 1-8, layer SCENES | A tap recalls scene 1-8, a hold (about 0.6 s) stores the piece there |
| Pads 9-16, layer SCENES | MUTATE (lane), MUTATE ALL, COPY A>B, EDIT A/B, RECORD, CLEAR REC (lane), TAP TEMPO, PLAY / STOP |
| GRID MODE (the shell's pad-layer button) | PLAY, SOLO, SCENES |
| SELECT | Play / stop |
| R1, K1, the bar | Next page, turn pages, jump to a page |
| D-pad up / down | Walk the controls of the page |
| D-pad left / right, K2 | Turn the lit control (K2 press: back to the kit's value) |
| Platter | Turns the lit control (not the stepped ones); L1 fine |
| Touch | Drag a slider or a HOME dial; a tap only lights it; a double tap puts it back to the kit's value; the half moon swaps dark and light |

## Every setting

The lane controls act on the lane picked; the rhythm controls (STEPS ... HUMAN) on the side being edited (A or B).
"Default" is the value of the loaded kit: a double tap puts it back there. KIT, SCENE and the four actions have no
default.

### HOME (the conductor)

| Setting | Range | What it does |
|---|---|---|
| DENSITY | 0-100 % (50 % = as written) | Euclid: up to half the lane's length more or fewer hits. Chance: the probability times 2^(3 x (density - 0.5)) |
| CHAOS | 0-100 % | That share of steps is rolled again every cycle; a Euclid necklace may also turn by a random amount (half the chaos per cycle); adds to every hit's lateness and 0.3 x chaos to every source's chaos macro |
| TENSION | 0-100 % | Accent chance + 0.8 x (tension - 0.3); ratchet chance + 0.6 x (tension - 0.5) above half; material + 0.25 x (tension - 0.3); damp + 0.3 x (tension - 0.3) above 0.3 |
| SPACE | 0-100 % | The reverb's return |
| TEMPO | 40-240 BPM | The app's own tempo (shows FOLLOW when following the device clock) |

### LANE and FEEL (the rhythm; per lane, per side A / B)

| Setting | Range | What it does |
|---|---|---|
| LANE | 1-8 | Which lane the pages edit |
| MODE | EUCLID, CHANCE, TEXTURE | Euclid spreads HITS as evenly as possible over STEPS (Bresenham form of Toussaint's Euclidean rhythms); chance rolls each step; texture plays a cloud (see TEXTURE) |
| STEPS | 1-32 | The lane's length (the side that decides most steps sets the length heard) |
| HITS | 0-STEPS | Euclidean hits |
| ROTATE | 0-31 | Turns the necklace |
| CHANCE | 0-100 % | Euclid: the chance each hit plays. Chance mode: the chance each step plays |
| ACCENT | 0-100 % | Chance a hit is accented (velocity about 0.95 against about 0.6) |
| RATCHET | 0-100 % | Chance a hit is a ratchet of 2, 3 or 4 strikes inside its step (each 15 % quieter) |
| NUDGE | 0-50 % late | Every hit of the lane is late by this much of a step |
| HUMAN | 0-100 % | Each hit is late by a random amount up to a quarter step x human |

### SOURCE (per lane)

| Setting | Range | What it does |
|---|---|---|
| SOURCE | BAR, PLATE, BOWL, SKIN, STRING, DUST, METAL, FRICTION, SPRING, GLITCH, THUMP | What the lane strikes |
| PITCH | -24 to +24 semitones | From the source's own pitch (BAR C5, PLATE E4, BOWL A3, SKIN C3, STRING A2, DUST 1.2 kHz click resonance, METAL D4, FRICTION G4, SPRING F3, GLITCH D5, THUMP 49 Hz) |
| The four macros | 0-100 % | Named by the source (table below) |

| Source | Macro 1 | Macro 2 | Macro 3 | Macro 4 |
|---|---|---|---|---|
| BAR, PLATE, BOWL, SKIN | MATERIAL: wood (high modes die fast, soft mallet) to metal / glass (even ringing, hard mallet) | SIZE: up to 0.75 octave lower and longer | DAMP: shorter | CHAOS: mode detuning, strike position |
| STRING | PREPARE: BOLT (to 33 %), PAPER (to 67 %), RATTLE | LENGTH: lower and longer | DAMP | AMOUNT: how strong the preparation is |
| DUST | DENSITY: 20 to 2,560 clicks a second | LENGTH: 30 ms to 1.6 s burst | FADE: how the clicks thin over the burst | CHAOS: regular to Poisson gaps, wandering click pitch |
| METAL | RATIO: modulator ratio 1.7 to 4.5 | SIZE: longer ring and index decay | DAMP | FEEDBACK: modulator self-feedback |
| FRICTION | ACTION: BREATH, SCRAPE, STICK-SLIP (thirds) | LENGTH of the gesture | DAMP | GRIT: ridge / slip irregularity |
| SPRING | SPRING/CAN: spring below half, can above | SIZE: delay and ring | DAMP | CHAOS: dispersion / can saturation |
| GLITCH | WAVE: sine, square, noise, chirp (quarters) | SLICE: 4 to 84 ms | REPEATS: 1-8 stutters | CRUSH: sample hold 1-25 and 15 down to 3 bits |
| THUMP | SWEEP: pitch drop depth 1-16x | LENGTH | SNAP: how fast the pitch falls | DRIVE: saturation and click |

### MIX and TEXTURE (per lane)

| Setting | Range | What it does |
|---|---|---|
| LEVEL | 0-100 % | Gain = level squared x 1.1 |
| PAN | L100-R100 | Equal power; texture strikes add their scatter |
| REVERB | 0-100 % | Send to the reverb |
| RESO SEND | 0-100 % | Send to the resonator bank |
| MUTE, SOLO | ON / OFF | A muted lane rings out silently |
| RATE | 0.5-80 strikes a second | A texture lane's cloud density (a Poisson process) |
| SCATTER | 0-100 % | Each strike's pitch up to +-12 semitones x scatter and place up to +-scatter |
| SWELL | 0-100 % | The cloud's density breathes once round the lane's length (raised cosine, depth = swell) |

### GROOVE, SPACE, SCENES, KIT

| Setting | Range | What it does |
|---|---|---|
| SWING | 50-70 % | The clock's swing (every second 16th late) |
| MORPH | A100 B0 to A0 B100 | Each step has a fixed threshold; steps whose threshold is below morph play B's rhythm |
| EDIT | A / B | Which side the rhythm controls change |
| TRANSPORT | OWN / FOLLOW | Own clock (the default, started here) or the device transport (Tempo, Studio, Loom) |
| ROOM | 0-100 % | The reverb's line lengths x 0.5-1.5 |
| DECAY | 0.3-9.6 s | Reverb T60 |
| TONE | 0-100 % | The reverb's in-loop low-pass, 1.2 to 15.6 kHz |
| RESO ROOT | -24 to +24 semitones from 110 Hz | The resonator bank's root (combs at root, fifth, octave, twelfth) |
| RESO RING | 0-100 % | Comb feedback 0.6-0.99 |
| SCENE | 1-8 | Picks a scene and recalls it if it is stored |
| STORE, MUTATE, COPY A>B, CLEAR REC | actions | Fire when turned (or a slider pushed past its middle) |
| RECORD | ON / OFF | Pads write into the steps while the transport runs |
| KIT | 10 kits | Loads a whole piece |
| SEED | 1-999 | Every roll of the dice; the same seed plays the same piece |
| MASTER | 0-100 % | Output level |
| HITS TO | an instrument | Sends every strike as a note (lane 1 = 36 ... lane 8 = 43, 30 ms) to another app |

## Notes in and out

* **In** (`notes_in`, the instrument "Foundry"): notes 36-43 strike lanes 1-8 at their own pitch, with the note's
  velocity; notes 48 and up strike the lane picked, transposed by (note - 60) semitones. Others are ignored.
* **Out** (`note_outputs = ["Foundry Hits"]`): every strike, from the pattern, a texture, a pad or a note, goes out as
  note 36 + lane. It starts on "None"; set it with HITS TO on KIT.
* **Plays**: the first menu row is where Foundry Hits go (HITS TO on KIT is the same thing), with that instrument's
  own settings listed under it.
* **Modulation inputs**: `Foundry: Density`, `Foundry: Chaos`, `Foundry: Tension` are added to the macros;
  `Foundry: Lane 1 Trig` ... `Lane 8 Trig` strike a lane on a rise through 0.5 (velocity = the height, at least 0.5;
  re-armed below 0.25); `Foundry: V/Oct` transposes every strike (1.0 = 60 semitones); `Mixer: Foundry Level` is the
  mixer channel.
* **Modulation outputs**: `Foundry: Lane 1 Gate` ... `Lane 8 Gate` (high 12 ms after each strike of the lane, and at
  least to the end of the block it fell in) and `Foundry: Velocity` (the last strike's, held).
* **Audio**: "Foundry" on the audio bus (the mix, mono, before the mixer fader).

## The kits

FOUNDRY, GLASS RAIN, GEIGER, TEMPLE (lanes of 5, 7, 9, 11, 13, 16, 15 steps, the resonator on), PAPER LUNGS, SCRAP
YARD, SPRING TIDE, DATA ROT, SLOW BELLS (mostly textures, lanes of 19-32 steps), STICK SLIP. The first seven are the
chips on HOME; all ten are on KIT. None has been listened to.

## How it works (short)

* `sources.rs`: every source is a `Voice` struck once. The modal sources are eight two-pole resonators (impulse
  response r^n sin((n+1)w)) at the shape's mode ratios: the free-free beam's (beta_n L)^2 from cos x cosh x = 1, a
  simply supported plate with sides 1 : sqrt 2 (m^2 + n^2/2), Rayleigh's thin ring n(n^2-1)/sqrt(n^2+1) for the bowl,
  the Bessel zeros of an ideal membrane. They are struck by a half-sine pulse of unit area whose contact time
  (0.4-6 ms) filters the high modes. Decay per mode is T60_n = T0 (f_1/f_n)^k with k higher for wood.
* `gen.rs`: what a lane plays on a step is a pure function of its settings, the conductor, the seed and the step count,
  so the screen draws exactly what is played. Every random choice is a hash.
* `engine.rs`: per block it reads the model from atomics, polls pads / notes / modulation, then per sample follows the
  clock (`StepFollower`, sample exact), fires strikes due (a 16-slot queue per lane for late hits and ratchets), draws
  texture strikes, runs 32 voices (four per lane: a new strike takes a free voice, else the quietest), the resonator
  bank (four combs with a low-pass in the loop, input scaled by 1 - feedback) and a reverb (two Schroeder allpasses,
  then a four-line feedback delay network with a Householder matrix and a low-pass per line), a DC blocker and a
  tanh soft clip (the output cannot reach 1).

## Measured

Filled in from `cargo test --release --lib foundry:: -- --nocapture` (`cpu_cost_per_block`), every kit with density
and tension at 100 % and textures at rate 80 % or more, 512-frame blocks at 48 kHz (10,667 us of real time):

| kit | mean | 99th pct | worst |
|---|---|---|---|
| FOUNDRY | 485 us | 2491 us | 4473 us |
| GLASS RAIN | 397 us | 641 us | 1085 us |
| GEIGER | 407 us | 674 us | 877 us |
| TEMPLE | 636 us | 879 us | 923 us |
| PAPER LUNGS | 715 us | 941 us | 956 us |
| SCRAP YARD | 801 us | 1052 us | 1200 us |
| SPRING TIDE | 699 us | 848 us | 881 us |
| DATA ROT | 476 us | 751 us | 926 us |
| SLOW BELLS | 742 us | 967 us | 1031 us |
| STICK SLIP | 849 us | 1339 us | 2543 us |

That is 4-8 % of one desktop core on average. The test asserts the mean below 25 % of the budget and the 99th percentile
below the budget; the single worst block is printed but not asserted, because on a shared test machine it measures the
scheduler. Nothing has been measured on the STM32N6 target. Every recursive state (resonators, filters, delay writes,
envelopes, the reverb) is flushed to zero before it goes subnormal: without that a dying wooden bar cost 30 times a
live one (396 against 13 ns a sample) and SPRING TIDE averaged 2.9 ms a block.

## Not delivered or approximated

* Nothing has been heard. Levels, decay times and the kits are reasoned, not tuned.
* BOLT on the string is loop dispersion (two allpasses), an approximation of a mass on the string, not a model of
  one. PAPER is a clipping-and-noise contact, RATTLE a noise tick fired while the string swings wide: both are
  phenomenological.
* The friction sources are simple: BREATH is noise through two band-passes; SCRAPE an impulse train through a comb;
  STICK-SLIP a relaxation oscillator (stretch builds, slips past a jittered threshold) striking a two-mode body, not a
  bow-friction model.
* METAL's FM is not band-limited: at high pitch and index it aliases.
* The spring is a delay with eight first-order allpasses, not a measured tank. The can is two coupled delays.
* A voice stolen while it rings is cut, not faded (the quietest of the lane's four is taken), which can click in a
  dense texture.
* A recorded strike rounded forward to the next step also sounds live: you hear it twice the first time.
* The roll and the pad strikes are taken at the start of a block (up to 10.7 ms late at 512 frames).
* Scenes are not saved; the app keeps no state across a restart (no `instance_params`).
* The STEPS, HITS and the other rhythm controls of lanes that are TEXTURE do nothing until the lane is EUCLID or
  CHANCE again.
* The tanh saturation on the string (RATTLE / PAPER at full) and on the friction sources keeps a hot strike or a
  squeal that builds up in a body mode below full scale; its gains were set by the peak test, not by ear.
* The modal bank is scaled by the sum of its mode amplitudes so all modes peaking together stay below 1: a soft
  wooden strike is correspondingly quieter than it was before that fix, and the kits' levels were not retuned.
* The launcher picture (`assets/app_previews`) is not made yet (the coordinator regenerates them).
