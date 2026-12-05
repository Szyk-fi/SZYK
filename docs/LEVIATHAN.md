# Leviathan

Leviathan is a cinematic low-end designer for the Rove: trailer "braams", sub drops, risers that land on impacts and
huge sustained beds, built to fill a theatre or a stage without hurting the speakers. Every note is five layers (sub,
braam, grit, air, impact), the master keeps the sub mono, dry and above a safe floor, and a true-peak limiter keeps it
below full scale.

Code: `src/apps/leviathan/`. Presets: `assets/presets/leviathan.json` (generated from `presets.rs`). Manifest:
`apps/leviathan/manifest.toml`.

## What it is not (read this first)

* Nothing here has been listened to by a person. The tests render the real processor and check that it is audible,
  finite, below full scale between samples, mono under the crossover, quiet under the floor, free of DC, deterministic,
  block-size invariant and allocation-free. Whether a preset sounds like its name is not something a test can say.
* It is not Tectonic. Tectonic is a mono bass moved by slow drifting modulators; Leviathan is polyphonic (six voices),
  layered for hits and beds, and its point is size and loudness safety in a room.
* It is not a sampler: every layer is synthesised. There are no recorded braams or hits.
* The "infrasonic" safety floor is a high-pass at 20 to 40 Hz (default 25 Hz). It protects speakers from content they
  cannot reproduce; it is not a guarantee about any particular PA, and it cannot be switched off. Below the floor the
  sub's pitch also stops falling: a drop lands on the floor and stays there.
* The limiter's ceiling is -1 dBTP measured by a 4x interpolator inside the limiter; a final hard clip at -0.18 dBFS
  catches anything the estimate misses. It is safe for the master, not a mastering limiter.
* CPU was measured in the Linux build container (x86-64, release), not on Rove hardware.

## How to use it

1. Open Leviathan. It opens on HOME with the BRAAM-like defaults and the platter turning at 33 1/3 (TAPE).
2. Hold a pad. The bottom-left pad is Root (E1 by default); the pads run up Root's scale (natural minor by default).
   Pressure opens the filter and grows Size.
3. Tap a preset chip on HOME (seven of the twelve presets are there; all twelve are in the shell's preset browser).
4. L1 is DROP: every sounding note falls by Drop octaves over Fall time, a classic trailer sub drop.
5. A stick click is PRE-ROLL: a riser of Rise length that lands on a hit of the last note played.
6. Turn SCORE on (SCORE screen) and hold one pad: an eight-step progression plays from that note by itself, a riser
   before each change when Rise is up. Hold a different pad to move the whole progression there at the next step.
7. Touch the platter: it is the tape. Slow it and every pitch falls with it; stop it and the sound stops (a tape
   stop); push it and it speeds up, to twice the pitch at most.

## Controls

| Control | What it does |
|---|---|
| Pads | notes of Root's scale, bottom-left lowest; pressure opens the filter and adds Size |
| Routed notes | the same as pads (any sequencer or keyboard); V/Oct, Trig, Level jacks as on every voice |
| L1 | DROP: sounding notes fall by Drop octaves over Fall time (stops at Floor) |
| Stick click | PRE-ROLL: a riser into a hit |
| Stick | pushes Dread (left / right) and Size (up / down) while held |
| Platter | Platter = TAPE: varispeed of every pitch, a tape stop at standstill; FREE: ignored |
| R1 / K1 | next screen / turn screens |
| K2, D-pad left / right | turn the lit setting; K2 press resets it |
| D-pad up / down | walk the settings of the screen |
| Touch | drag a slider or macro, double tap to reset, tap a preset chip, the moon swaps light and dark |

## Screens

HOME (layer meters, output wave with glue and limiter readings, the score's eight steps, tape speed, sub frequency, the
five macros and seven presets), then SUB, BRAAM, HORN, GRIT, AIR, IMPACT, SPACE, SCORE and PLAY. Every setting is on
exactly one screen (a test checks it). The settings are also the menu rows (`slint_rows`) and the saved parameters.

## Every setting

Presets and saves store these labels, normalised 0..1. Output and Platter are the player's: no preset changes them.

| Label | Range | Default | What it does |
|---|---|---|---|
| Size | 0-100 % | 50 | macro: up to 4 more saws, longer reverb and wider, every envelope x0.5 to x2 |
| Dread | 0-100 % | 30 | macro: darker filter and reverb, more detune and drift, a beating sub twin, vowel toward U |
| Impact | 0-100 % | 50 | macro: thump and crack level, glue threshold (-10 to -20 dB) and ratio (1.5 to 4.5) |
| Rise | 0-100 % | 40 | macro: riser level; the score puts risers before its changes when above 0 |
| Drop | 0-3 oct | 2.00 | macro: how far L1 drops |
| Sub | 0-100 % | 80 | sub level |
| Sub shape | 0-100 % | 0 | sine to triangle |
| Boom | 0-100 % | 0 | the 808 mode: a +1 octave pitch kick gone in 30 ms, a decaying level, saturation |
| Sub fall | 0-3 oct | 0 | the sub alone falls this far from each note's start |
| Fall time | 0.1-8 s | 2.0 | time of Sub fall and of DROP |
| Body | 0-100 % | 70 | braam level |
| Voices | 7-16 | 9 | saws in the stack (plus Size) |
| Spread | 0-50 ct | 18 | detune of the outermost saws (x2.5 at full Dread) |
| Body oct | -12, 0, +12, +24 | +12 | the stack's octave against the note |
| Attack | 0-4 s | 0.15 | body attack (times Size) |
| Cutoff | 40 Hz-7.8 kHz | 30 % | ladder cutoff (tracks the note, darkened by Dread) |
| Resonance | 0-100 % | 36 | ladder feedback, short of self-oscillation |
| Open | 0.05-8 s | 1.2 | how long the filter takes to open (times Size) |
| Env amount | 0-100 % | 60 | how far it opens (up to 7 octaves) |
| Vowel | A, O, U | 20 % | the formants' vowel |
| Bark | 0-100 % | 46 | formant (brass bark) level |
| Grit | 0-100 % | 36 | grit level |
| Drive | 0-100 % | 50 | gain into the clipper (1 to 16x) |
| Fold | 0-100 % | 30 | soft clip to wavefolder |
| Grit HP | 100-1200 Hz | 300 | the grit's 4-pole high-pass |
| Air | 0-100 % | 26 | noise swell level |
| Air tone | 200-8000 Hz | 1500 | the noise band |
| Swell | 0.05-8 s | 2.0 | noise swell time (times Size) |
| Rise length | 0.5-8 s | 3.0 | the pre-roll riser's length |
| Hit | 0-100 % | 60 | thump level |
| Thump | 30-90 Hz | 45 | where the thump lands (it starts 2 octaves above) |
| Hit decay | 0.05-2 s | 0.5 | |
| Crack | 0-100 % | 40 | 12 ms high-passed noise burst |
| Reverb | 0-100 % | 36 | send (times Size) |
| Decay | 1-20 s | 6.0 | reverb T60 (times 0.6 to 1.4 by Size) |
| Width | 0-100 % | 60 | ensemble on the band above the crossover |
| Crossover | 60-200 Hz | 120 | below it everything is mono |
| Floor | 20-40 Hz | 25 | the safety high-pass |
| Score | OFF / ON | OFF | |
| Progression | i VI III VII, i iv VI V, i VII VI VII, i bII, i v VI III, PEDAL i | i VI III VII | eight steps, two per chord |
| Step | 1-16 s | 4.0 | step length |
| Chord | ROOT / POWER / TRIAD | POWER | |
| Root | E0-E2 | E1 | the bottom-left pad |
| Scale | the 16 shared scales | natural minor | |
| Release | 0.1-10 s | 2.5 | |
| Pressure | 0-100 % | 40 | how much pressure opens the filter and adds Size |
| Output | 0-100 % | 50 | 50 % is unity, 100 % is +6 dB into the glue and limiter |
| Platter | FREE / TAPE | TAPE | |

Modulation inputs: `Leviathan: Size`, `Dread`, `Impact`, `Rise`, `Drop` (added to the setting), plus the standard
`V/Oct`, `Trig`, `Level` and the mixer level. Audio is published as "Leviathan".

## Presets

BRAAM, SUB DROP, RISER HIT, DRONE BED, 808 BOOM, DREAD SCORE, HORN STAB, ABYSS, TITAN MARCH, PHRYGIAN, GRIT WALL,
STORM SWELL. Each is a whole sound (every setting but Output and Platter); the names describe intent, not a verified
sound.

## How it works

* **Sub:** a sine (or toward a triangle) per voice with a twin detuned by 0.25 to 1.25 Hz for beating (Dread). Its pitch
  never goes below Floor.
* **Braam:** 7 to 16 PolyBLEP saws, detuned symmetrically, panned alternately, each with its own slow drift, summed
  per side into a four-pole zero-delay-feedback ladder (the loop solved exactly each sample). Then three state-variable
  band-passes at the vowel's formants (Peterson and Barney's male A, O and U) added on top: the bark.
* **Grit:** sub plus body through drive, a Pade tanh and a triangle wavefolder, a 4-pole high-pass and a 5 kHz low-pass.
* **Air and riser:** band-passed white noise. The riser is noise and a saw rising two octaves through a band-pass that
  sweeps from 150 Hz to 6 kHz, under a time-reversed exponential so it swells into its end.
* **Impact:** a sine falling from four times Thump to Thump with a 35 ms time constant, and a 12 ms crack.
* **Master:** the reverb (an eight-line FDN, Hadamard mix, damping in each line) is fed through a 4-pole 180 Hz
  high-pass, so the sub is dry. Then a Linkwitz-Riley 4th-order crossover: the low band is summed to mono, the high band
  gets the three-tap ensemble. An 8-pole Butterworth high-pass at Floor, a DC blocker, Output, a stereo-linked glue
  compressor and a 2 ms look-ahead limiter whose detector reads 4x interpolated peaks and whose gain path (window
  minimum then box average) is down before the peak arrives.
* **Platter:** the motor holds 33 1/3 rpm with a slipmat torque. While it is untouched and at speed the pitch is exactly
  in tune; from the first touch until it is back at speed every oscillator's frequency is multiplied by the measured
  speed (true varispeed: the stack's beating and the formants move too), and under 15 % of speed the sound fades out.
* Control-rate updates run on a global sample count, so the output is the same at any host block size (tested).

## Measured

Linux container (x86-64, release), six voices of 16 saws with every layer on: see the work log entry for the mean and
worst per 512-frame block. Hottest settings and every preset: highest 4x-interpolated peak 0.91. Energy under 15 Hz in
a sub drop from the lowest root: about -52 dB of the total. Side against mid under 50 Hz with full width: about -52 dB.

## Not delivered or approximated

* Nothing has been heard. The vowel table is speech data used as an approximation of brass formants.
* The riser's pre-roll from the stick starts now and hits after Rise length; there is no tempo-synced pre-roll.
* DROP and the stick click are read once per audio block, so a press and release faster than one block can be missed.
* The limiter's true-peak estimate is a 12-tap interpolator, not a full ITU-R BS.1770 meter; the final clip covers the
  difference.
* No per-layer output routing; no Slint screen of its own beyond the slide.
