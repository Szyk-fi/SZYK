# Pedalboard

A ten-slot guitar pedalboard for the ROVE: 123 pedal models in eight families, each with every control its
face shows plus a hidden layer (dip switches, deep knobs), expression and ramp mapping on every control, scenes,
tap tempo and a tuner. Feed it the demo guitar, the demo bass, a live input, or any app on the audio bus.

Code: `src/apps/pedalboard/` (`dsp.rs` primitives, `drive.rs` `dynamics.rs` `modfx.rs` `delay.rs` `reverb.rs`
`pitch.rs` `filter.rs` `lofi.rs` the pedals, `engine.rs` the board, `model.rs` scenes / tap tempo / tuner,
`canvas.rs` + `ui.rs` the screen, `mod.rs` the app). Manifest: `apps/pedalboard/manifest.toml`. Flavour: family 11,
`src/flavour/pedalboard.rs`. Manual: USER_MANUAL.md, "Pedalboard".

## Inspired by (and the names we use)

Every name and legend on screen is our own. The originals are named here, in the docs, as the thing each model was
studied from. Nothing below is a copy of a circuit board, a schematic or a firmware; each model is written from
the published behaviour of the control set and the well-documented circuit topology.

| Pedal (on screen) | Inspired by | What was taken from it |
|---|---|---|
| Amber Drive | Ibanez TS808 | op-amp stage with diodes in the feedback loop, mid hump, clean signal riding on top |
| Gilded Boost | Klon Centaur | clean and clipped paths in parallel, one ganged gain pot, 9 V / 18 V rail, Ge / Si diodes |
| Rodent Dist | ProCo RAT | op-amp gain limited by its gain-bandwidth product (LM308 slew and GBW), hard diode clip, passive filter |
| Orange Dist | Boss DS-1 (and the SD-1 asymmetric clip) | transistor boost into hard op-amp clipping, tone tilt |
| Mud Fuzz | Electro-Harmonix Big Muff | cascaded clipping stages, passive tone stack with its mid scoop, vintage / "rams" / modern voicings |
| Wall Fuzz | EarthQuaker Devices Hizumitas | Muff-family wall of fuzz with a mids control and a gate |
| Round Fuzz | Dallas Arbiter Fuzz Face | two-transistor fuzz, Ge / Si, bias, guitar-volume cleanup, temperature |
| Void Fuzz | Death By Audio Fuzz War / Octave Clang | voltage-starved fuzz, octave and gated characters, sputter |
| Squeeze Comp | MXR Dyna Comp | OTA feed-forward compressor, sensitivity / output, blend and treble lift as the hidden layer |
| Opto Leveler | optical (LA-2A style) leveling amps | slow program-dependent opto release, peak reduction / gain, compress / limit |
| Chorale | Boss CE-2 | BBD chorus with clock-dependent bandwidth, dual tap, ageing |
| Warble Vinyl | Chase Bliss Audio Warped Vinyl | BBD chorus / vibrato with RPM, WARP, per-side waveform, tap divisions, ramp |
| Jet Flanger | Boss BF-2, Electric Mistress | manual / width / rate / regen, filter matrix, polarity |
| Phase Four | MXR Phase 90 | four all-pass stages with a single speed control; 6- and 8-stage as the hidden layer |
| Pulse Trem | Fender / Boss tremolos | bias, opto and harmonic tremolo, tap division, symmetry |
| Swirl Vibe | Shin-ei Uni-Vibe | four-stage phase shift with the lamp / photocell lag, chorus and vibrato modes |
| Whirl Rotary | Leslie 122 (Strymon Lex, Boss RT-20) | horn and drum with separate speeds and accelerations, crossover, microphone distance |
| Ring Core | Moog MF-102, EHX Ring Thing | carrier oscillator ring modulator with an LFO and envelope follower |
| Bucket Echo | Boss DM-2, Electro-Harmonix Memory Man | BBD delay: the clock sets both time and bandwidth, companding, ageing |
| Interval Echo | Chase Bliss Audio Thermae | BBD delay and pitch shifter from two interval knobs, glide, step, smooth, runaway |
| Tape Echo | Roland RE-201, Strymon El Capistan | multi-head tape delay with wow, flutter, saturation, ageing, dropouts |
| Clean Delay | Boss DD-3 | clean digital delay: E.LEVEL, F.BACK, TIME, range switch, hold |
| Reverse Echo | Strymon Timeline, Eventide delays | reversed repeats with smear |
| Echo Collector | Chase Bliss Audio Habit | micro-looper: a rolling memory, scan, spread, random dropouts, collect |
| Spring Tank | Accutronics spring tanks, Fender Reverb | dispersive spring model with drip and boing |
| Plate Hall | EMT 140 plate, Strymon BigSky plate / hall | feedback delay network reverb with damping, size, pre-delay |
| Shimmer Cloud | Strymon BigSky shimmer, Eventide Space | reverb with a pitch-shifted feedback path |
| Slow Wash | Walrus Audio Slo | rise / dream / dark multi-texture reverb with bloom and duck |
| Dual Space | Eventide H9 / Space, Chase Bliss Audio Mood | delay and reverb in one pedal, in either order |
| Sub Octaver | Boss OC-2, Electro-Harmonix POG | tracking sub-octave generator |
| Pitch Bender | DigiTech Whammy | pitch shifter with position (expression) control, glide |
| Interval Harmony | Boss PS-6, Eventide H9 harmonizer | two fixed-interval voices |
| Grain Cloud | Hologram Microcosm, Strymon BigSky cloud | granular delay |
| Cry Wah | Dunlop Cry Baby (Thomas Organ) | treadle band-pass with resonance and voices |
| Quack Filter | Mu-Tron III | envelope-controlled filter |
| Tape Loss | Chase Bliss Audio Generation Loss MKII | tape degrader: wow, flutter, failure, noise, drop, snag, hum |
| Crush Lo-Fi | bit-crushers (EHX Bit Pusher, DBA Rosie) | sample-rate and bit-depth reduction |

## Trademark and trade dress: read before anything leaves the house

* UI text, manifest, and anything the player sees use **generic or invented names only**. The brand and model names
  in the table above live in docs. Do not put them in the launcher, the store, a screenshot caption or marketing
  copy; "inspired by" is a statement about how a model was designed, not a licence.
* The enclosures are drawn from our own seven layouts (wide, compact, slab, tall, rack, boutique, round) and 36
  palettes. Colours were chosen to be distinct from each other, but a few follow the broad habits of the category
  (a green overdrive, an orange distortion, a purple fuzz). Trade dress is the part of this that a lawyer, not a
  compiler, should look at before a commercial release: change any colourway that a rights holder objects to
  (it is one `look(...)` line per pedal in the family file).
* No brand logo, typeface or legend text is reproduced. Control names such as DRIVE, TONE, LEVEL are descriptive.
* The list of controls on the Chase Bliss-style pedals follows what the maker documents; those pedals are the most
  recognisable, so they are the ones to review first (Warble Vinyl, Interval Echo, Echo Collector, Tape Loss).

## How the audio works

* **Block-based, allocation-free.** The board runs 32-sample blocks. Pedals are built on the UI thread
  (they allocate) and handed to the audio thread through a `try_lock` mailbox; the retired pedal goes back the same
  way so it is freed on the UI thread. The audio thread never allocates, locks or waits.
* **Oversampling.** Every clipping stage runs 4x through two cascaded polyphase half-band stages (Kaiser, 20 taps
  each): flat within 0.01 dB to 16 kHz, 28 samples of group delay (`LATENCY4`, used by Gilded Boost to time-align
  its clean path). Aliasing is measured by the tests, below.
* **Controls** live in atomics, are mapped (expression / ramp) once per block, smoothed with a 20 ms one-pole, then
  converted to real units by each control's own `Unit`, so the numbers on the face are the numbers the DSP gets.
* **Bypass** is a 6 ms crossfade. Delay and reverb pedals keep their tails when bypassed ("trails") and the
  board stops running them only when their output has decayed below -94 dB.
* **Series or parallel.** Parallel splits the chain in two lanes (A and B per pedal) summed with an equal-power
  balance (in stereo the two lanes can also go to the left and right channels, see Stereo). The output has a soft
  ceiling so a stack of boosts cannot leave the converter's range.
* **Denormals** are flushed in every feedback path; the tests run each tail to silence and check.

## Stereo

The board is stereo end to end. A mono input feeds both channels; what happens next depends on the pedals.

* **Two instances per pedal.** Every slot holds two copies of its pedal (`Duo` in `engine.rs`), built together on the
  UI thread and handed over through the same `try_lock` mailbox. The left copy is the pedal exactly as it was in
  mono. The right copy is told it is the right channel (`Pedal::set_right`) and offsets its LFO phases, reseeds its
  noise, takes its own delay time or its own reverb tank. Both read the same controls, so there is one set of knobs.
* **A lane stays one channel until something is stereo.** While the signal is the same on both sides only the left
  copy runs, so a board of drive, compressor and wah costs what it did in mono. The first engaged pedal that
  sounds different on the right (`Pedal::wide`) turns the lane into two channels; from there every pedal after it
  runs both copies (a drive pedal after a chorus is processed once per side, with shared parameters). A copy that has
  been idle is reset when it joins in, so no stale echo comes out of it.
* **What the right side does**, by pedal:
  * Chorale, Warble Vinyl, Jet Flanger, Swirl Vibe, Phase Four: the right LFO is a quarter to half a cycle away;
    Phase Four and Swirl (chorus) also mix their phase-shifted signal in upside down on the right, so a notch on
    one side is a peak on the other.
  * Pulse Trem: dip AUTO-PAN runs the right wave upside down, so the sound swings between the speakers.
  * Whirl Rotary: the two microphones sit 90 degrees apart (horn and drum), a real rotary's stereo.
  * Bucket, Interval, Tape, Clean, Reverse Echo, Echo Collector and Dual Space: hidden knob R TIME sets the right
    delay time as a ratio of the left (0.25x to 1.5x, default 0.75, a dotted rhythm). Dip PING-PONG instead keeps the
    times equal and feeds the right line half a delay late, so the repeats alternate left, right, left, right. Taps
    still follow the tempo. Echo Collector's SPREAD tap sits further back on the right.
  * Spring Tank (springs of different length), Plate Hall, Slow Wash, Dual Space (the reverb) and Shimmer Cloud:
    the two tanks have different delay lengths, diffusers and modulation phases, so a mono input comes out
    decorrelated. Shimmer's right pitch shifter is 12 cents sharp.
  * Interval Harmony: hidden knob STEREO (default 100%) pans voice 1 hard left and voice 2 hard right with the dry in
    the centre. At 0% both voices are central.
  * Grain Cloud: the two copies draw different grains.
  * All the others (drive, fuzz, compressors, wah, envelope filter, octaver, bender, ring, lo-fi) are the same on both
    sides, and so are left and right.
* **Output mode** (Setup): MONO sums to one channel before the output stage and runs no right copies, so it costs the
  same as the old mono board and the two channels are bit-identical. STEREO is the above. PING/SPREAD is STEREO with
  PING-PONG forced on in every delay, plus a decorrelator (two Schroeder allpasses) that adds a phase-shifted copy
  of the mid signal to the side channel, which widens a board that is still mono. The decorrelator is added to the
  side only, so it cannot change the mono sum.
* **Width and balance.** WIDTH scales the side signal (0 = mono, 100% = as played, 200% = twice the side); BALANCE
  lowers the far channel (centre = both full). Both are smoothed, and both have a mod input
  (`Pedalboard: Width`, `Pedalboard: Balance`, added to the knob).
* **Parallel lanes.** MIX LANES sends both lanes to both channels (each lane keeps its own stereo image); A>L B>R
  sends lane A to the left and lane B to the right. The lane balance slider still trades the two.
* **Bypass** crossfades both channels with the same 6 ms ramp and the same trails; a stereo tail is kept until both
  sides have decayed below -94 dB.
* **Meters and indicator.** The top bar has an input meter and a left / right output meter pair, and a STEREO / MONO
  tag that follows the signal (left and right correlation over the last few blocks: MONO when they are the same,
  STEREO when they differ, PHASE! when they are out of phase), or the chosen mode when the board is silent.
* **Ports.** The mixer gets the board as an interleaved stereo block, so the Mixer and its dry send carry left and
  right. The audio bus (patch cables) carries one channel per source, so the board publishes three: `Pedalboard`
  (the mono sum, (L + R) / 2, which is what an old cable or a single-input effect takes), `Pedalboard: Left` and
  `Pedalboard: Right`. Patch the last two to the two inputs of a stereo effect to keep the image.
* **Scenes** save the output mode, width, balance and lane split. Scenes saved before stereo existed have none of
  these and load as STEREO, width 100%, centre, mix lanes.
* **Mono compatibility.** The mid signal never loses more than 6 dB against the average channel for any stereo
  pedal at its defaults (the test prints each pedal's side and mono levels), and width, spread and balance only
  move the side signal. Phase Four, Swirl Vibe and Whirl Rotary lose about 3 dB in the mono sum, by design: that is
  the stereo effect cancelling.
* **Cost** (ten of the heaviest pedals in series, at 48 kHz, one core of this machine): mono 4.7%, STEREO 8.6%, PING/SPREAD 9.7% of a core in the quietest of several runs (7 / 11 / 12% and 15 / 24 / 20% while other builds were running); a stereo board of the heaviest pedals is about 1.8 times the mono cost, and the worst single pedal is 0.7%. A lane that stays mono costs what it did before.

### Expression and the hidden layer

Each control can follow a **source** between its knob position and a second ("other end") position: OFF, EXP 1-4,
or the pedal's own **RAMP**. EXP 1 and EXP 2 are the two depth sensors; EXP 1-4 are also mod inputs
(`Pedalboard: Exp 1` ... `Exp 4`), so any LFO or envelope in the rig can sweep a pedal. RAMP is a per-slot
sweep that starts when the pedal is engaged and takes 0.3 s to 120 s (or eight beats of the tapped tempo), once
or bouncing, rising or falling per control. This is how the Chase Bliss-style "ramp" and "sweep between two
knob positions" are done: any control, not a fixed list. The dip switches and deep knobs of each pedal are listed
in the manual and are only on the Edit screen.

## NAM captures: two pedals

`NAM Capture` (Drive) and `NAM Amp` (Amp & Cab) each hold one `.nam` capture, chosen on the pedal face with the
PREV / NEXT buttons either side of the name display (hardware: L1 + D-pad left / right steps). The list is every `.nam`
in `sd/nam/` followed by the factory models in `assets/amp/models`. With nothing available the display reads
`EMPTY - add .nam files to sd/nam/`. The engine is the amp app's (`amp_neural::neural`, nothing forked).

* Controls: TRIM (input, -12..+12 dB), LEVEL (output, -18..+18 dB), MATCH (on: output is loudness-normalised
  from the capture's metadata towards -18 dB, clamped +-18 dB; off: raw capture level).
* Loading happens on a loader thread (read, FNV-1a hash, parse, finite-output probe). The audio thread never
  allocates or blocks; a new capture crossfades in over 25 ms, so a swap does not click.
* A capture that is missing, corrupt, changed, produces non-finite output or is too heavy becomes a clean
  bypass (dry signal passes bit-exact) with the reason on the face, the side panel, the board tile and a toast.
* Cost: model cost is estimated from the weight count at 600 MHz and 2 MAC/cycle; one capture may use at most
  85% of a core and the whole board shares that budget. A run-time guard also drops a capture to bypass if the
  measured load stays above 90% for 200 blocks. A bypassed pedal does not run its model.
* Persistence: scenes, user boards and board files store `cap` = file name, size and FNV-1a hash. A missing file
  keeps the reference and shows a warning; a file whose size or hash changed is refused as CHANGED.
  Only plain `*.nam` names are accepted (no paths).
* No third-party captures are bundled. The two factory models are the amp app's example WaveNet and a synthetic
  LSTM reference, not real amps. Not auditioned by ear.

## Not supported (said plainly)

* **MIDI program change** does not reach apps in this build. Scenes are recalled with the `Pedalboard: Scene`
  mod input (0..1 in eight steps), the scene screen, or pads 13 and 14.
* **Cables carry one channel per source**: the stereo image survives only through the mixer and through the pair `Pedalboard: Left` / `Pedalboard: Right`. The mono input is not split into an image of its own except by the pedals and PING/SPREAD.
* Interval Harmony is a **fixed-interval** harmonizer (no key tracking). Diode and transistor curves are static
  fits, not circuit solutions; BBD companding is a model, not a netlist.
* The UI is drawn with the device's bundled bitmap fonts; legends are small at 800x480 but never below 6x12.

## Tests

* `tests_dsp.rs`: every pedal at defaults, extreme and random settings (finite, bounded, audible), tails settle
  without denormals, oversampler flatness and latency, aliasing of the drive pedals (a bin-centred tone, only
  energy below 18 kHz counted), BBD bandwidth follows the clock, CPU per pedal.
* `model.rs`: scene JSON round trip, a corrupt file is not trusted, tap tempo, the tuner names open strings.
* `tests.rs`: touch targets >= 36 px on every view, every control of every pedal reachable by touch and Edit,
  knob drag, switch, reorder by drag, browser, hardware pads and dials, expression / ramp maths, the scene input,
  persistence, audio from all eight factory scenes, bypass transparency, mute.
* `tests_stereo.rs`: the two copies of every pedal (finite; mono pedals identical per side; stereo pedals decorrelated with
  the mono sum within 6 dB), ping-pong repeats between the left ones, mono mode bit-identical, stereo mode correlation
  and meter, width, balance and their mod inputs, the spread decorrelator keeping the mono sum, lane split, bypass
  transparency and a click-free crossfade in both channels, scenes with and without the new fields, the bus sources, and the
  cost of a full stereo board.
* `PEDAL_SHOTS=dir cargo test --release --lib render_pictures` writes a picture of every face and view.

## The screen, 2026-11-08 redo
The board is drawn as a real pedalboard: ten pedals on two rails, patch cables from IN to OUT that glow with the signal, bypassed pedals greyed with a dark LED. The strip under the board has series / parallel, mute, an input button (it cycles LIVE INPUT, DEMO GUITAR, DEMO BASS; the knob-2 press does the same and the Setup page has all three plus PLAY AGAIN), the current board name with a BOARDS button beside it, and eight scene chips. BOARDS (or a tap on the name chip, or an F2 hold) opens the shell's preset sheet: the 200 factory boards by category, the user's own, favourites, and SAVE, which stores the chain on the panel as a user board. The app asks the shell through `App::take_preset_request`; `examples/slint_home_live.rs` polls it each frame. Drag a pedal onto the bin that appears at the bottom to remove it, onto another tile to reorder. In a pedal's face, drag a knob up or down (120 px is the full range) and double-tap it to restore the default. Every pedal, face, browser, scenes and tuner picture is rendered by `render_pedalboard_pictures` (see AGENTS.md).

## 2026-11-09: 41 more pedals, two new families, a picker for ~100 (branch `pedals-time`)
New files (all additive): `looper.rs`, `time_fx.rs`, `time_fx_verbs.rs`, `tone_fx.rs`, `tone_fx2.rs`, `picker.rs`, tests `tests_fx.rs`, `tests_picker.rs`. Original names, original designs; no brand names. Everything is allocated in `new` (the long loop buffers, delay lines, Hilbert filter) and nothing allocates, locks or branches on the heap on the audio thread; every state that decays is flushed.

| Family | New pedals |
| --- | --- |
| LOOPER (new) | Loop Station (10 s record / play / overdub with decay / undo on F2 / half, double speed / reverse), Stutter Box and Phrase Catch (always-recording ring; F2 freezes the last slice and loops it), Hold Pad (F2 freezes a granular cloud) |
| DELAY | Slap Back, Pong Delay (ping-pong), Tap Four (multitap), Twin Delay, Wobble Tape, Duck Delay, Swirl Delay, Dot Cascade (pitch-shifted, tempo-locked repeats), Pixel Delay |
| REVERB | Room Tone, Great Hall, Cathedral, Glass Room, Gate Verb, Reverse Verb, Bloom Verb (all on the shared 8-line network, stereo) |
| MODULATION | Dimension Wide, Ensemble Strings, Phase Twelve, Harmonic Trem, Auto Pan, Pure Vibrato, Freq Shifter (65-tap Hilbert, single sideband), Opto Trem, Voice Double |
| PITCH | Octave Pair, Micro Detune, Key Harmony (zero-crossing pitch tracker, scale-aware third / fifth / sixth), Zap Shift |
| FILTER | Step Filter, Random Filter (sample and hold), Vowel Talker (three formants, a e i o u), Growl Synth (pitch-tracked oscillator opened by the picking) |
| UTILITY (new) | Wide Mood (stereo widener, bass kept centred), Clean Buffer, Swell Volume, Trance Gate |

The catalogue is 78 pedals (was 37) in ten families; `tools/pedal_catalogue.txt` is regenerated.

**The picker** (Browse view): two rows of chips (ALL, FAVOURITES, RECENT and the ten families), eight cards a page with a small coloured miniature, family glyph, knob row and LED for each pedal, a page stepper (`<  n / N  >`, wraps), a first-letter stepper (`< ANY >`, only letters that exist in the current filter), a star on every card (own 46 px wide touch target) and a RECENT list of the last twelve pedals added. Favourites and recents are stored by id in `picker.json` beside the board and survive a restart; the picker opens on RECENT when there is one. Hardware: L1 + D-pad left / right steps the filter, D-pad left / right steps the pedal and carries into the neighbouring filter at the ends, SELECT adds, R1 cancels. Blurbs longer than three lines end in "...". Board ordering and dragging are untouched.

**Tests added**: `tests_fx.rs` (registered in the right family; each pedal sounds in a -30..+24 dB band and differs from the dry signal; siblings differ; every control moves the sound; delays and reverbs ring out; moving effects keep moving; the Loop Station records, repeats, overdubs and undoes; catchers hold; octave down lands near 110 Hz; the gate verb's hold changes its tail; blurbs fit a card) and `tests_picker.rs` (every family list, A to Z for ALL, the letter stepper reaches every pedal, real taps on chips / pages / cards / stars, targets of at least 36 px and no overlapping zones on every page of every filter, favourites and recents persist across a restart). The existing global tests (finite and bounded at extremes, tails settle, CPU per pedal, stereo identity, legible looks, distinct enclosures, touch targets) cover the new pedals too. Pictures: `PEDAL_SHOTS=dir PEDAL_PREFIX=fix24b cargo test --release --lib render_picker_pictures -- --ignored`.

**Said plainly**: nothing was heard by ear, only measured. Key Harmony and Growl Synth track pitch by zero crossings: good on single notes, unreliable on chords and very low or noisy input (the last good note is held). Freq Shifter's quadrature filter has a 32-sample delay and leaks a little near DC and Nyquist. The loopers hold the dry signal until you play them (Loop Station starts stopped). Hold Pad is mono (the stereo test needs identical channels with F2 up). Sync switches on Pong Delay, Stutter Box and Trance Gate follow the board tempo only after a tap.



## Wave 2a: amps, cabs, fuzz, dynamics and EQ (43 pedals, 80 in all)

New files: `amps.rs` (family AMP & CAB: 8 amp heads / preamps and 6 cabinets), `fuzz.rs` (13 drive pedals and a bit-crushing fuzz in LO-FI), `dynamics_more.rs` (11), `eq.rs` (4, family FILTER). All names, faces and blurbs are original.

* **Amps** (`Glass Clean`, `Brit Crunch`, `Roar Stack`, `Tweed Sag`, `Lead Furnace`, `Iron Gain`, `Bass Deck`, `Wood DI`): one engine with up to four asymmetric tube-style stages with coupling high-passes, a Miller low-pass, a three-band tone stack, a sagging power section and a presence shelf, all inside a 4x oversampler; GAIN, BASS, MID, TREBLE, MASTER, PRESENCE and a BRIGHT dip switch. The high-gain heads carry a gate.
* **Cabs** (`Hollow 1x12`, `Twin Twelve`, `Wall Four`, `Low Rise`, `Tiny Ten`, `Room Mic`): a 512-tap FIR whose impulse response is synthesised from a biquad cascade (high-pass, cone resonance, dip, bark, proximity shelf, two low-passes) plus a comb for the speaker array and early reflections for the room. It is rebuilt in-process when MIC, ROOM, LOW CUT or HIGH CUT change, into a preallocated buffer. No recorded impulse responses are used.
* **Drive / fuzz**: `Clean Lift`, `Tube Push`, `Treble Booster`, `Iron Metal`, `Tape Heat`, `Warm Pre`, `Octa Fuzz`, `Velcro Gate`, `Bender Fuzz`, `Fold Fuzz`, `Slam Dist`, `Blue Keys`, `Crunch Box` (family DRIVE, 4x oversampled, the aliasing test covers them) and `Bit Fuzz` (LO-FI, aliases on purpose).
* **Dynamics**: `Glow Comp` (optical), `Fast Grip` (FET), `Velvet Mu` (vari-mu), `Studio Comp`, `Long Sustain`, `Hard Ceiling` (1 ms look-ahead limiter), `Quiet Gate`, `Opening Expander`, `Sidestep Duck`, `Volume Foot`, `Auto Swell` (3 ms look-ahead so each note starts silent).
* **EQ**: `Seven Band` (graphic, 100 Hz to 6.4 kHz), `Sweep EQ`, `Mid Push`, `Tilt Balance`.
* The browser has a ninth tab, AMP & CAB (second in the row), and pages eight pedals at a time (PREV / NEXT; the encoder still walks the whole list).
* Tests: `tests_gear.rs` (level band -20..+14 dB, differs from dry and from every sibling, every face knob and every switch position moves the sound, gates and expanders judged on a riff with volume gaps), plus all the catalogue-wide tests. Levels and make-up gains were set by measurement against a plucked riff, not by ear; nothing here has been auditioned.
* Pictures: `render_gear_pictures` (ignored; `PEDAL_SHOTS`, `PEDAL_PREFIX`).


## Demo bass (`bass.rs`)

The Input row cycles Live / Demo guitar / Demo bass. Demo bass is a plucked-finger bass: Karplus-Strong on a variable-length delay line (so notes can slide), a soft finger excitation (two one-pole filters, no DC), a one-pole output filter near 1.1 kHz for the round tone, and a decay time of about 4 s whatever the pitch. Four voices, one string: a new note damps the old one. The groove is four bars of E minor funk/rock at 96 bpm, E1 (41.2 Hz) up to G3, with ghost notes (muted thumps), a slide up (D2 to E2) and a long slide down to the low E at the end of the loop. The delay line is 8192 samples: E1 needs 1165 at 48 kHz, 2330 at 96 kHz and 4660 at 192 kHz, so every rate the engine accepts is exact. Nothing is allocated in `render`. The choice is runtime state like the demo/live switch (`Shared::bass` beside `Shared::demo`; nothing about it is saved in boards or scenes, so older files load unchanged, and choosing a live source puts it back to Live). PLAY AGAIN restarts the guitar and the bass from the top of their loops. Tests in `bass.rs` (non-silent, bounded, deterministic restart, fundamental within 1.5 % at 44.1 to 192 kHz, slide, duller than the guitar, finite through every amp and drive) and `tests.rs` (cycling, setup buttons, the BOARDS button, replay through the processor). Not heard by ear.

## 2026-11-17: reaching your own boards (branch `pedalboard-boards`)
Owner report: "I can't access my own boards in pedalboard". The boards were saved correctly (`presets_user.json` beside the
scenes, keyed by the instance's `save_key`); they were not reachable. The shared sheet had no MINE chip, its category chips
ran past the screen edge so a category the player invented was off screen, the D-pad had no way to a chip at all, and the
shell blanked L1 for a play-surface app. Now: MINE is always on screen (newest first, "3 boards", empty state "Nothing saved
yet. Press SAVE"), the chips are a window of four that the arrows slide, the D-pad and pads reach every chip, the sheet
opens on MINE when the current board is the player's, a board that does not read back is listed greyed with the reason
and written back untouched (a corrupt boards file is copied to `presets_user.json.unreadable` before a save, where it used
to be overwritten), RENAME and DELETE (with a confirm) work on a player's board. Pedalboard answers `owns_shoulders()`.
The strip and help no longer say K1 / K2: L1 + D-pad, SELECT and R1 are named as the other apps do. Tests:
`src/apps/pedalboard/boards_tests.rs`, `src/presets/boards_tests.rs`; pictures `PORTAMAX_VERIFY=pedboards`
(`examples/slint_common/pedboards_check.rs`). Pedalboard has no SNAP layout, and SNAP has no preset sheet. Not run on hardware.


## 2026-11-26: the wide canvas (branch `wide-apps`)

Pedalboard's picture is seven panels of 704 px on the side-scrolling canvas (`docs/WIDE_CANVAS.md`), in `src/apps/pedalboard/wide.rs`;
the old 800 x 480 picture (`ui.rs`) stays behind the **Layout** setting (Wide / Classic, followed by the four pan rows). The
launcher builds Wide; `PedalboardApp::new` builds Classic, which is what the older tests run on.

| Panel | What is on it |
| --- | --- |
| BOARD | the ten slots, two groups of five: the pedal's name key (tap opens it) over a footswitch key (ON / BYPASS); SERIES, PARALLEL, the input (live, demo guitar, demo bass), the lane split, the lane balance slider; scenes 1-8 as keys |
| PEDAL | the pedal of the current slot: PREV, name (opens EDIT), NEXT, footswitch, the second footswitch, lane A / B; every control of its face as a slider (a switch is a stepped slider); SWAP, CLEAR, EDIT, MOVE <, MOVE >, CAP < / CAP > on a capture pedal |
| EDIT | the options (ramp bounce, sweep end, tap ramp, lane, the second footswitch), then the controls four to a page with the expression source, RISE / FALL and the other end of the sweep; PG UP / PG DN, DONE, PREV, NEXT |
| ADD | the fourteen filters, eight pedals a page (name key and star), page, first letter, CANCEL |
| SCENES | RECALL / SAVE and the eight scene keys |
| SETUP | input gain, output, tempo, wet mix, lane balance, width, balance as sliders; the output meters; the input, routing and output-mode keys |
| TUNER | the note, the cents needle, A4 - / A4 + and MUTE |

The panels stand for the old views, so the hardware works as before: R1 is the next panel, the D-pad, the knobs and L1 + SELECT do on a
panel what they do on the old screen's view (`hardware()` is the same code), and swiping to a panel makes its view the current one.
A view the app changes (tapping a pedal opens PEDAL, EDIT opens EDIT) pulls its panel into sight. The touch map is audited (nothing
under 48 px, nothing overlapping), and the sound is bit-exact whether or not the picture is painted. Tests:
`src/apps/pedalboard/wide_tests.rs`; pictures with `PEDALBOARD_PICS=<dir>` on the `pictures` test.

Not done: dragging a pedal to reorder it (MOVE keys instead); the D-pad does not hop panels at the ends of a list; the picker has no
on-screen alphabet strip, only the letter stepper; nothing seen on a Rove.

## 2026-11-26: it looks like a pedalboard (branch `pedalboard-pedals`)

The wide canvas is drawn as pedals and patch cables (`src/apps/pedalboard/board_view.rs`; panels in `wide.rs`). Max: "It needs pedals, and cables", then "I like the second view" and "fix the text, it's very sterile".

* **PEDAL panel** (the one the app opens on): the STRIP on top (ten small pedals, the cable running in at the left and out at the right, tap to open, drag sideways to reorder with a marker where it will land), then the pedal's enclosure in its family's colour (11 colours, darker when bypassed) with four screws, a name plate, a dial per face control (up to 12; six or fewer are big, more are a compact two rows, the rest are on EDIT), ON / BYPASS, `<` `>`, aux, lane, MOVE, SWAP, EDIT, CLEAR, CAP and the footswitch (tap = bypass).
* **BOARD panel**: the ten pedals in two rows of five with a footswitch each (tap the body to open, the footswitch to bypass, drag to move), cables behind them: series is one rail, parallel has a rail per lane, brightness follows the level out of each pedal, grey when muted. SERIES / PARALLEL, input, lane split and balance and the scenes are under it.
* **Lettering**: the name in a display face chosen by the family (Righteous, Rajdhani Bold, DM Serif Display, all SIL OFL, baked by `tools/gen_ui_type.py` into `src/ui_kit/type/`), a rule under it, the family and slot in tracked Barlow Condensed capitals, a printed pictogram per family, knob legends above each dial, eleven tick marks round each knob and the value in a recessed window. Ink is black or white, whichever has more contrast on the enclosure (`theme::contrast`, at least 4.5 for every family, lit or bypassed; Modulation and Filter were nudged to reach it). Everything is flat (no gradients, shadows or rotation), 14 px or more.
* **Touch**: dials turn by vertical drag (100 px is the whole sweep, a quarter as fast well to the side), switches step per 28 px of drag or per tap; all targets are at least 48 px (checked by the audit). Sound is untouched (the hash test still passes bit for bit).
* Tests: `board_view.rs` (contrast, cable runs, hit-testing, dial geometry), `wide_tests.rs` (`the_strip_and_the_board_answer_a_finger`, dial and switch drags, every face control a dial or an EDIT slider, touch audit, every panel paints). Pictures: `PEDALBOARD_PICS=<dir>` also writes one PEDAL panel per family.
