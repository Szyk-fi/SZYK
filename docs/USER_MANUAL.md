# ROVE User Manual

ROVE is a self-contained groovebox/instrument simulator: 89 installed
apps sharing one audio engine, one clock, one modulation bus, and one 4x4 pad grid +
D-pad + joystick + 16 pads + F1-F4 control surface. This manual covers
what's actually implemented today, not a roadmap.

Run it with:

```sh
cargo run
```

or, for the live Slint UI preview used during development:

```sh
cargo run --example slint_home_live
```

## 1. Navigation basics

- **D-pad up/down** selects a parameter row; **left/right** changes its value.
- **R1** performs the selected row's action (load a scene, trigger a menu item, etc).
- **F1** goes Home (opens Settings from Home, if installed).
- **F2** is contextual: the app's pad-layer action, or MIDI Arm/Disarm for
  instruments without a pad-layer action.
- **F3** always shows and performs the current app's next transport action
  (Record/Stop/Play, etc.) — never a generic "play" button.
- **F4** opens Mixer, when installed.
- The 4x4 pad grid means different things per app (notes, sample slices,
  track select, mute/solo...) — each app's own section below says what.

To play one instrument while editing another, choose any installed MIDI
instrument in the **MIDI ARM** selector below the ROVE console. One instrument
is armed at a time; the keyboard and pads keep playing it while you edit any
other app. The red **DISARM** button stops keyboard/pad input. Choose **Follow
screen** to restore automatic routing, or **ARM** to arm the visible instrument.
On Push 2, lower display button 2 arms/disarms; Shift + that button opens the
target chooser. The Push display names both the armed and edited apps. In the
framebuffer simulator, F5 opens the chooser and F6 arms/disarms. See
[Push 2](PUSH2.md) for all controls.

The launcher groups installed apps into **Instruments, Effects, Sequencing,
Library, Utilities, AI** and **Kids**. Up/down selects an app, left/right changes
category, R1 opens it. F2 cycles categories, F3 opens Recent (last 12 apps
opened this session, not persisted across restarts), F4 opens Mixer. A green
dot marks an app with an active transport.

**The preview.** The right-hand column of the Apps list shows a picture of the highlighted app: a screenshot of the app's
own play screen in a small device frame, the frame's rim in the app's colour, with its name, section and description
beneath. Move the highlight and the picture follows; tap the picture (or OPEN APPLICATION) to open the app. An app
without a picture shows its icon instead. The pictures are regenerated with `tools/gen_app_previews.sh`.

**Launcher styles.** Settings > Appearance > Launcher Style swaps this list for DECK, ORBIT, WALL, MARQUEE or SHELF (section 17); DECK is the default and CLASSIC is still there.

**Highlight colours.** Settings > Appearance has the accent wheel, a row of twelve **Highlight Presets** and **Highlight In Apps** (*Own look*, the default, or *Every app*). To give one app a colour of its own, open it and hold its name at the top of the screen for half a second (or hold L1 and press K1): the COLOUR sheet has a FOLLOW switch, twelve swatches and HUE and LIGHT tracks, and the app changes behind it as you go. A colour that would disappear into the screen is brightened (never changed in hue) until it stands out. Your choices are kept across restarts. Details: `docs/THEME.md`.

**FIND and TOUR (Apps list).** Under the sections, **FIND** opens a letter pad in the right-hand column (A to Z, 1 to 4,
SPACE, DEL, CLEAR, DONE; every key is at least 36 px). The list narrows as you spell: apps whose name starts with the
letters come first, then a word of the name, then the name containing them, then apps whose description or section does;
several words must all match, and the search covers every section. **DONE** closes the pad and keeps the filter (the list
header says `FIND: ...`); **CLEAR** or tapping a section removes it. **TOUR** replays the first-run tour: six cards (play,
patch, controls, find and keep, record) shown once on a fresh install, skippable at any moment (SKIP, or right / OK to go
on, left to go back); the flag lives in `saves/first_run.json`, delete it to see the tour again at the next start.

### 1.1 The play view

Every instrument, effect, sequencer and recorder opens on its **play view**:
the parameter list is replaced by a play column (four dials, the 16 pads
labelled for what they do right now, the stick and both hand sensors), next
to the app's own panel. The layout is the same in every app:

| Control | On the play view |
|---|---|
| **R1** | Toggle the full menu — everything is still there |
| **F2** | Cycle pad layers: the app's own (notes, steps, slices, gates...) first, then **Controls**, **Moments**, and **Throws** on effects |
| **L1** | Peek at the Controls layer. On a touch screen or in the simulator, press it once to latch it on and again to release; on the device, hold it. |
| **D-pad** | Left / right change the picked dial; SELECT puts it back to its default; a tap on a dial, or its pad on the Controls layer, picks it |
| **D-pad up/down** | Step the app's main choice (engine, preset, algorithm, octave, track, scene...) |
| **Stick, hands, mod wheel, aftertouch** | Push the routed controls away from where the dial sits; letting go returns exactly to it; stick click keeps the pushed sound |
| **ASSIGN** (title-bar chip; or hold L1 and click the stick) | Open the ASSIGN sheet: pick which parameter the stick, hands, mod wheel, aftertouch and pad pressure move, how much, with which curve, spring or latch. Saved per app. See [ASSIGN](ASSIGN.md) |
| **Controls layer** | 16 parameters on the pads; press one (or tap it) to pick it, then D-pad left / right change it |
| **Effects with no input** | An effect (Clouds, Beads, Warps, Vocoder, Blades, Ripples, Shelves, Streams and the rest) has nothing to process until a source is patched, so opened bare it is silent, and a toast says **NO INPUT PATCHED**. Pick **Test Tone** as its source (its own source row, or a cable from Test Tone on the Patch map) to hear it at once: a quiet 220 Hz tone that plays only while the effect is on screen. STOP silences it like anything else. An effect with two inputs (Warps, Vocoder, Beads, Streams) needs a source on each, or it has nothing to work with on the other |
| **Pad order (every app)** | Pads that play pitches or values start at the **bottom-left pad (the lowest)**, rise to the right along the bottom row and then up row by row, so the **top-right pad is the highest**. Fixed labelled kits (drum voices, the A/B/MATCH style button rows) and sequencer steps (1-16 read left to right, top to bottom) keep the order they are drawn in. One shared helper (`pad_order`) and two audits (`pad_order_audit`, the scan in `pad_order`) keep it that way |
| **Moments layer** | Tap = recall a whole sound, hold 0.6 s = store (saved to `saves/<app>/moments.json`) |
| **Throws layer** | Hold a pad to push a control somewhere (feedback up, freeze, octave...); release springs back |

**ASSIGN.** Every app that has something to push also has the ASSIGN sheet (the chip in the title bar; hold L1 and click the
stick on the hardware). It lists the eight sources (Stick X, Stick Y, stick click, left and right hand, mod wheel,
aftertouch, pad pressure) and the parameters each one moves, with live values; tap a target to pick another from a scrolling
list, or press LEARN and turn the parameter yourself. Each target has an amount from -100 to +100 %, a curve and spring or
latch. RESET TO APP DEFAULTS brings the app's own routing back. Apps that are not built on the play view are routed through
their menu rows (a choice or a switch is never pushed); the few that read the stick themselves are listed in
[ASSIGN](ASSIGN.md).

On a play-view app a MIDI keyboard plays the app's pads by pitch where the
pads are pitched. Utilities (Settings, Mixer, Now Playing, MIDI Learn, CV Out, Portal,
Scope, Analyzer, Visualizer, Retro, Controller) keep their menus.

### 1.2 Stopping the sound

Every app has the same three ways to stop, and nothing to learn per app.

- **STOP (this app).** Hold the fourth key (MIXER) for half a second in any app. The app's sound fades out in 20 ms (no click), its transport stops, every held key and pad is let go, and the top line says `STOPPED: <APP>`. Touch the app again (a pad, a key, the D-pad, the screen, PLAY) and it sounds again.
- **PANIC (everything).** Hold MIXER for two seconds in any app, hold it at once on Home, in the Mixer or in Settings, or press **PANIC** in Settings (Controls). Every app stops, patched or not, and the shared clock stops. The top line says `PANIC: ALL SOUND STOPPED`.
- **Leaving an app.** An app that is not patched, pinned, pad-locked or playing by itself fades out and sleeps about a tenth of a second after you leave it (you can open the Mixer from it first: it stays on until the Mixer is left). Coming back resumes it. Turn this off with **Stop Sound On Leave** in Settings (Controls); then only STOP and PANIC stop things.

An app keeps playing when you leave it if: it is playing by itself (you started it and it goes on with nobody holding a key: a sequencer, a scape, a generative pattern, a drum machine, a loop or a player; Anemone while any of its eight shapes runs, Constellation after PLAY or a pad, the Studio's transport, a Looper or Trellis loop; only what your fingers were holding is let go, and its clock keeps time), a cable leaves it (an audio cable to an effect, a note route to another instrument, a modulation route), it is an effect with its input set, you pad-locked it (MIDI ARM), or you pinned it: **Keep Playing In Background** in Settings picks an app (left / right) and pins or unpins it (press). The patch is intentional, so leaving never touches it; PANIC and STOP still do. The hint line of every app that has room says `HOLD MIXER STOPS`. Pressing STOP in the app (F3), holding MIXER, or PANIC still ends a self-playing app. Apps you only play by hand (a synth voice, a keyboard) stop on leave because nothing in them is running. Apps whose menu has room also list a **Stop Sound** row that does the same as the hold (Trellis; the rest are in the audit's "Menu STOP rows" section). The list of what each app does when left is in `docs/STOP_SOUND_AUDIT.md`.

### 1.3 Double tap sets a dial to its default

Double-tap (or double-click) any dial or any menu row in any app and it goes back to the value the app starts with. Two quick taps, within about a third of a second and a fingertip of each other, make a pair. A single tap, a drag, a tap then a drag, or two slow taps are not a pair, and the + / - stepper buttons never reset (double-tapping them steps twice). On the hardware, press SELECT twice quickly on the selected menu row. Play-view dials reset in the play view; menu rows reset in the menu.

How it works: there is no central table of defaults. The first time an app is built its settings are read, and a reset steps the setting (the same click the D-pad makes) until it shows that first value again. That is why it works in every app without a per-app change, and why a few settings cannot return exactly. Not covered (and why):

- Amp Neural: choosing an amp model rewrites the other amp rows; Gate, Boost and EQ steps depend on the model.
- Plaits modulation targets (LFO, S&H, Follower, Ramp, Drift, Sequencer): a target is a menu pick, not a stepped value.
- Analog Drums Voice, CV Tools Logic, Grid Pads row, Tinkertone Synchro Start, Vocoder Bands: selectors, one-way modes or one-shots with no default of their own.
- Black Hole delay times: the shipped value sits between two dial steps (749 / 750 ms).
- Bespoke panels that draw and hit-test their own touch (Studio, Drums, Pedalboard, Sorter, Hunter, Arc, the Mixer board and grid pages of Trellis): their controls are not dials or menu rows. Oscillators & Co (O&C) apps are skipped.

The unit test `defaults::tests::a_double_tap_puts_every_installed_apps_settings_back_to_their_defaults` runs every installed app; `PORTAMAX_VERIFY=double_tap` drives real pointer events (dial, flavoured dial, menu row, stepper buttons, slow taps, drags).

### 1.3a Touch controls: one drag covers the whole range

Every dial, slider, bar and fader answers the same way, in every app, so a full sweep is one move of a finger, not many swipes.

- **Dials** (the dials down the side of an app, the mini dials in the play column, the dials drawn inside Neural Amp, Pedalboard, Analog Drums, Rev2 and the like): drag **up or right to raise, down or left to lower**. **120 px of drag (about a quarter of the screen height) is the whole range**, from minimum to maximum, mapped in a straight line, however many steps the setting has: a setting with three positions still crosses all three over the 120 px. A short drag moves it by the same fraction (12 px is a tenth of the range). The dial starts from where it was; nothing jumps when you touch it. If you pause for about half a second, the next drag starts from the new value.
- **Bars and sliders** (the bar under each row of a full-width menu, the narrow list's bar, the Mixer's faders): **touch the bar and the value goes to your finger** (left edge = minimum, right edge = maximum, for a fader the bottom and the top of its travel), and **dragging follows the finger one to one**. The whole width of the bar is the whole range. Touching a row's name only selects it; a long sideways drag that starts there moves the bar relatively.
- **Picks and switches** (on/off, a short list of choices): the row is cut into one segment per choice; touch a segment or drag across them and the value follows the finger. A tap on the row (no drag) still presses it, as before.
- **A row with no scale** (a name, a file, a button) has no range: a sideways drag steps it, 10 px per step.
- **Unchanged:** double tap still puts a dial or a row back to its default (1.3), a long press on a dial still opens its modulation sheet, the D-pad still steps by one click, the + and - buttons still step by one, and every control is at least 36 px tall.

The rule is one piece of code, `src/touch_range.rs` (Rust) with `examples/slint_common/touch_range.slint` (Slint), and `PORTAMAX_VERIFY=knob_range` checks it on every app. The few controls that cannot follow it, and why, are listed in `docs/TOUCH_CONTROLS.md`.

### 1.4 The TRIGGER / GATE button

Envelope, trigger and gate-driven apps (ADSR, Peaks, Stages, Tides, Kinks, Chance, Analog Drums, Theremin and the voice modules: Plaits, Braids, Rings, Elements, Hydra, Rev2 and so on) show a big button on a free F key: F3 when the app has no transport action, otherwise F2. It is labelled GATE (hold it: gate high) or TRIG, KICK, CLOCK, SAMPLE as fits the app. Hold it and the gate stays high; tap it and you get a trigger at least 60 ms long. It writes the app's real gate or trigger jack, the same cable a patch cord writes, so the engine, the Mixer and anything patched from it react. The F key is 200 x 48 px. The full list, with the jack each app uses and the apps left without one, is in `docs/TRIGGER_BUTTONS.md`.

### Presets (hold F2, or tap PRESETS)

Hold **F2** for half a second in an app with presets (Rev2, Hydra, Tessera, Vocoder, June-60, Wisp) to open the preset sheet. With no F2 key (the simulator in a window), tap the **PRESETS** chip on the play screen of Plaits, Clouds, Beads, Rings, Elements or Braids, in the bottom row beside MENU. The sheet:
category chips across the top (eight at a time, arrows page through them), seven presets a page, a letter filter, and **FAV / SAVE / INIT / RANDOM / MUTATE** along the bottom.
D-pad up/down moves, left/right pages, a connected MIDI controller's first encoder changes category and its second the letter, SELECT (or a tap on a row) loads it,
R1 or **CLOSE** leaves. A tap on F2 closes it. SAVE keeps the sound on the panel under the category you are browsing. Details in
`docs/PRESETS.md`.

### 1.5 The body in the simulator window

A window of 1530 x 664 px or more shows the Rove's body drawn to scale from the mechanical master (mech v15o, main board rev B,
see [ROVE_BODY](ROVE_BODY.md)), in the light silver aluminium finish of the owner's reference render: sixteen pads on the right, the D-pad (four square keys and a round centre) and the stick on
the left, two depth sensors above the screen (two small status LEDs and a slot at the top left, one LED and a slot at the top
right; hover a sensor for its hint, press it and drag up to bring a hand closer, down to pull it away), a speaker grille of thin
slots under the pads, L1 and R1 on the top edge, and on the right edge **Vol+**,
**Vol-**, **Prog 1** and **Prog 2**. Vol+ and Vol- change the master volume in 2 % steps and repeat while held. Prog 1, Prog 2 and
the power key on the top edge are drawn but do nothing in the simulator. A smaller window shows only the 800 x 480 screen.

## 2. How routing works

Nothing is hardwired. Every app that produces audio publishes it on a shared
bus under its own name; every app that accepts input (an effect, a recorder,
a mixer channel) has a **Source** row where you pick which published output
to listen to. Selecting a source does not start anything — transports and
hardware input both stay explicit. A source is tapped *before* its own Mixer
fader, mute and solo, so nothing you do to the source's Mixer strip changes
what an effect hears of it.

**Hearing the effect, the original, or both.** When an effect (Vocoder,
Clouds, Beads, Warps, Vector Filter, Streams, Natural Gate, Singularity,
Umbra, Neural Amp, Pedalboard, Looper, Elements, Rings) reads an app, that
app's *direct* sound leaves the Mixer on its own: you hear the effect, not the
dry app on top of it. The app keeps running. Open the Mixer (F4) to change it:

- On the source's strip, the small button **FX ONLY** means "heard only through the effect"; tap it to make it
  **DIRECT** (the dry app plays in the Mixer beside the effect, at its strip level).
- On the effect's strip, the small **FX HEAR** button steps **PROCESSED** (only the effect, the default) ->
  **DRY** (only the original signal; the effect keeps running, so flipping back is instant) -> **BOTH**.
- Hardware: select the strip and press **R1**. On an effect that is reading a source it steps HEAR; on a source an
  effect reads it flips DIRECT / FX ONLY. In the list the strip reads `TO FX` / `+FX`, and `DRY` / `BOTH` for an effect.
- The choices are saved (`saves/sound.json`). If you pick "none" as the effect's source, the dry app is back in the
  Mixer a quarter of a second later. STOP and PANIC work as before.

The full map of every path, the tap points and the delays (the mic path is about 10 to 20 ms) is in
`docs/AUDIO_PATHS.md`.

For an external microphone or interface: pick it in **Settings → Input**
first, then select **Hardware input** as the receiving app's Source. Nothing
opens the input device until you do that.

**Now Playing** is a single window onto all of this. Its first section lists
every note source (sequencers, Anemone, Hum, Session...) with the instrument it
plays, and a `*` while that instrument is sounding; press D-pad left / right on a row to send
the source to another instrument, or press it to list that instrument's own
settings underneath, ready to turn. Its second section lists every channel
that is making sound this moment with a live level, and D-pad left / right on one moves its
Mixer fader (press resets it to 100%). These are the note bus's own routes and
the Mixer's own faders, so Portal's Notes page and each app's "Plays" row move
with them.

### 2.1 Patching modulation

Modulation works the same way. Every app lists the parameters it accepts
modulation on (its *inputs*), and every installed app's inputs are
available from the moment ROVE starts — you don't have to open an app
first. Any modulation source (Turing Machine, Pam's Workout, Queen of Pentacles,
Natural Gate's envelope out, Nautilus's sonar, Portal, MIDI Learn) picks a
destination in two steps:

1. **… App** — press D-pad left / right to choose the app (or None). Landing on an app
   selects its first input.
2. **… Input** — the row right below it; D-pad left / right now walks only that app's
   inputs.

Each app's level fader also shows up as an input, under **Mixer**.
Patching into an app you haven't opened yet wakes it up so it can hear the
modulation. Portal (see §5) is the dedicated patch bay for LFOs and audio
followers; its **Destination** / **Destination input** rows work the same
way.

## 3. Instruments

| App | What it does |
|---|---|
| **Plaits** | Plaits voice (ported DSP, not an approximation) — all 24 engines of the Eurorack module's 1.2 firmware, with a play view built around the whole device (see §3.1). It plays like a normal synth by default: **Poly** voices (a chord is about as loud as one note) and an **Envelope** row set to **Synth**, so a held note sustains under the Attack/Sustain/Release envelope. Set Voice Mode to Mono and Envelope to **Pluck** for the module's own behaviour, where every note is a strike that rings and dies away even with the key down. A new key pressed over a held one is always struck. **Output** (menu Voice, and dial page 5) is **Mix** by default: every voice sounds, so the last key's release rings under the next one. **Solo** lets only the newest key's voice speak (see `docs/PRESETS.md`). The eight engine lights follow the module: engines 1-8 yellow, 9-16 green, 17-24 red, the row says which. |
| **Voltage** | Classic 2-oscillator subtractive synth (Saw/Square/Triangle/Sine), filter, envelopes, mono/glide, chorus, delay and reverb. 100 preset slots, 20 synthwave factory presets. |
| **Dexed** | A DX7-compatible 6-operator FM synth running Dexed's own engine, with the whole DX7 editor on a touch screen: all 32 algorithms drawn, a draggable envelope per operator, a bank browser with search and favourites, compare and store, SysEx import and export (§3.30). Loads real `.syx` banks from `dx7_presets/`. A factory bank of 32 original voices, **Factory ROVE Voices** (electric pianos, mallets and bells, plucks, basses, organs, pads, brass and leads; regenerate it with `tools/make_dx7_bank.py`), is included and loads first. Add your own banks alongside it. Replaces the earlier Cascade (see §3.8). |
| **SoundFont** | Plays your `.sf2`/`.sf3` sound banks with TinySoundFont: any General MIDI bank or single instrument. U/D browses a bank's presets. Banks go in `soundfonts/` (see §3.8). |
| **Synth** | The simplest instrument: 4x4 grid as a 16-note held keyboard, cutoff and volume as the two dials. |
| **Madness** | Independent per-position phase drift warping a polygon into a generative voice (started life as "Bloom", renamed once the mechanic diverged). |
| **Nebula** | A small real 2D gravity simulation — particles drift and get captured into orbits, each capture fires a note. |
| **Queen of Pentacles** | CV/gate generator driven by real 1D chaotic maps (logistic map and two relatives), not a disguised sequencer. |
| **Starlab** | A Karplus-Strong string voice sharing a comb/allpass reverb tank that also processes one audio input. The pads pluck the string the moment the app opens (bottom-left pad lowest, a tap is never lost); its reverb listens to nothing until you pick a source in the menu (R1 → Source), and the screen says so when you open it: pick **Test Tone** to hear the tank at once. DELAY mode (Delay/Karplus control) turns the string into a tap-tempo echo that needs an input. |
| **Synth** (was Atlas) | The ROVE synth: a library of designed sounds (wavetable, granular, modal, Plaits, supersaw, ladder...) all played with the same eight controls — CHARACTER, COLOR, MOTION, SPACE, SHAPE, ENERGY, TEXTURE and MORPH (see §3.3). |
| **Trio** | Three layered Plaits engines that split what you play: Full, Bass, Top or Arp per layer; pads play the scale or diatonic chords. |
| **Hydra** | The all-in-one hybrid synth (see §3.9): 16 voices, three oscillators each Analog / Wavetable / FM / Pluck / Noise, two filters, a 12-slot mod matrix, effects, an arpeggiator, chords, Hold, and over 250 presets in 16 folders. |
| **Blaster** | Hold a key and it charges up; let go and it fires. A charge-and-release sound designer for video-game blasts, with 28 characters (see §3.10). |
| **Tinkertone** | An early-80s home keyboard with the MT-40's feature set (37 keys, 22 tones, 15-key bass, 6 rhythms) in an original look. Analog-modelled bass and drums, and you can record your own looping bass line (see §3.2). |
| **Orbit / Swarm / Mutant / Dream** | Four Collection-engine instruments — see §7. |
| **Constellation** | A sky of three to seven stars, each its own voice group with its own pulse, drifting through a key-locked chord progression (see §3.27). |
| **Rings** | Rings resonator: modal bodies, sympathetic and inharmonic strings, FM voice, and the hidden "Disastrous Peace" string synth (see §3.5). |
| **Elements** | Elements: a bowed, blown and struck physical-modelling voice with its own reverb (see §3.5). |
| **Braids** | Braids macro oscillator: 47 models (saws, sync, filtered and vocal shapes, FM, plucked/bowed/blown, drums, wavetables, noises), TIMBRE and COLOR, an AD envelope on timbre/colour/pitch/VCA, bit and rate reduction (see §3.5). |
| **Chordsmith** | A whole chord under one finger, on any instrument: the bottom two pad rows are the key's chords (I ii iii IV V vi vii° bVII), the top two rows modify them (7th, sus4, add9, flip, 6th, power, bass on the fifth, wide). Each chord is voice-led from the last. Styles: pad, strum, arp up, arp up-down, pulse. **Plays** picks the instrument. |
| **Skins** | A drum synthesizer: eight synthesized voices (kick, snare, clap, hats, tom, rim, metal) with six controls each, 16-step lanes of independent length (polymeter), accents, ratchets, chance, and per-step sound locks. Four factory kits. Plays only when started in Skins; its **Transport** setting (Own / Follow) can join the device clock instead (see §5.1). Notes from 36 (C2) up play the voices. |
| **Chop** | A resampling sampler in the spirit of the SP-404 (see §3.6): record or load into 16 pads, chop at hits or into equal slices, two effect slots, and resample its own output. Notes from 36 play the pads. The **ROVE sample pack** (about 100 original hip-hop break loops, drum shots, Italian-cinema-style library loops, instrument one-shots and textures, all synthesised so they are royalty-free; regenerate with `tools/make_sample_pack.mjs`) lives in `samples/Samples/ROVE Pack`. |
| **Looper** | Four loops locked to the device clock, with overdub, undo and redo (see §3.7). |

### 3.1 Playing Plaits

Plaits opens on its **play view**; **R1** flips to the full parameter menu and
back. Notes keep sounding in both.

| Surface | What it does |
|---|---|
| D-pad left / right, SELECT | D-pad left / right turn the picked dial of the current pair (badged 1 and 2). SELECT: next pair (Harmonics/Timbre → Morph/Decay → Attack/Release → Colour/Octave). L1 + SELECT: reset the pair. |
| D-pad ▲▼ | Step through the 24 engines; the strip under the name shows where you are. |
| F2 | Pad layer: **Notes** (in key) → **Chords** (each pad is that degree's chord in the key) → **Controls** (16 parameters; tap one, then D-pad left / right change it) → **Moments** (tap to recall a whole sound, hold 0.6 s to store it). |
| L1 | Peek at the Controls layer without leaving the one you're on (the simulator and the website latch it: press once to open, again to close). |
| F3 | Arpeggiator on/off (it walks the held Notes pads). |
| Joystick | Bends Timbre (X) and Morph (Y) by up to half their range. **Click** keeps the bent sound: the offset is folded into the dials. |
| Depth sensors (L2/R2 on a gamepad, the lenses on the sim frame, O/P keys) | Right hand: a theremin — plays on its own, pitch from height over 12 semitones, unquantised. Left hand: Harmonics. |
| MIDI keyboard | Real note numbers and velocity (louder and brighter), pitch bend (±2 semitones), mod wheel (Morph), aftertouch (Timbre). |
| Audio in | Optional envelope follower (Play Surface → Audio In) from **Hardware input** to any target. |

Every routing above lives in the menu's **Play Surface** group. Expression is
always an offset on top of the dials, never overwriting them. Moments are
saved to `saves/plaits/moments.json` (the SD card on hardware). The camera is
not used by Plaits.

### 3.2 Tinkertone's bass line

The bass keys (F2 → **BASS**) play in three modes, set by **Bass** in the
menu or the **Bass Mode** control:

- **Manual** — the bass key you hold sounds.
- **Auto** — with the rhythm running, the held key is the root of a bass
  pattern in the **Auto Chord** you choose (Major / Minor / Minor 7th).
- **My Line** — your own recorded line loops with the rhythm.

To record one: turn **Record Line** on (it switches to My Line), set
**Line Length** (1, 2 or 4 bars), and play the bass keys. If the rhythm is
stopped, your first key starts it. Notes snap to the nearest step; holding
a key holds the note, and playing over an earlier take replaces only the
steps you play. Turn Record Line off to hear it loop. While it loops,
holding a bass key moves the whole line to start from that key, and a
Minor chord flattens its thirds and sevenths. **Clear Line** empties it.
The line is saved to the SD card (`saves/tinkertone/bassline.json`) and
comes back next time.

The power-on tempo is 84 BPM, in the 80–110 range where the original's
Rock rhythm found its second life in dancehall.

### 3.3 Synth (formerly Atlas)

Every Atlas preset is a full synth patch (generators, filters, shapers and
effects wired into each other), but you always play it the same way:

| Surface | What it does |
|---|---|
| Dials | CHARACTER / COLOR → MOTION / TEXTURE → SPACE / SHAPE → ENERGY / MORPH (SELECT: next pair). A macro the preset doesn't use shows "—". |
| D-pad ▲▼ | Next / previous preset. |
| MORPH | Glides every parameter through the preset's stored states, A → B (→ C → D). |
| Joystick | X pushes MORPH, Y pushes COLOR. Depth sensors: left = MOTION, right = SPACE. |
| Pads | Play the scale the preset sets (bottom-left is the root, blue pads are roots). |
| F2 | Pads → Controls → Moments (a Moment stores the whole sound: preset, states, macros, MORPH). |

R1 opens the menu. Its **Depth** row sets how much you see:

- **Play**: the controls above, plus level, voices, root, scale and transpose.
- **Edit**: adds every parameter by page and the envelope. It also adds
  **Store → A–D** (capture where MORPH is now as a state, adding one if
  needed), **Mutate**, **Revert** and **Save**, which writes a copy to
  `saves/atlas/presets/`.

  An edit changes the state MORPH is nearest to.
- **Deep**: adds the compiled graph (each block with its live activity), the
  patch's estimated cost, and the **CPU Budget**. Polyphony is capped to what
  fits in the budget, and **Voices** shows "fits N" when it bites.

The format and engine are documented in `docs/SYNTH_PLATFORM.md`. The same
engine runs Oracle.

### 3.4 Voltage presets

Voltage has **100 preset slots**. Slots 1–20 hold the factory presets,
twenty original synthwave patches; slots 21–100 start empty. A preset
holds the whole sound: oscillators, filter, envelopes, LFO, mono/glide,
the effects and the arp (so the arp presets start arpeggiating as soon as
you hold a chord).

| Where | What to do |
|---|---|
| Play view | The Controls layer's last pad is **Preset**: left/right steps through the slots. The status line shows the loaded preset when no note is held. |
| Menu → Presets → **Preset** | Left/right browses and loads. A `*` after the name means you've changed the sound since loading it. Hold SELECT to undo your edits. |
| Menu → Presets → **Save to** | Left/right picks the slot (it starts on the first empty one), SELECT saves. Saving over a preset keeps its name; an empty slot gets "User NN". Hold SELECT to clear the slot; a factory slot gets its factory preset back. |

Saved presets are written to the SD card at `saves/voltage/presets.json`
and come back after a restart. The factory set lives in
`assets/voltage/factory.json`; any field a preset leaves out takes the
init patch's value, so the file is easy to read and edit.

The factory presets:

| # | Name | # | Name |
|---|---|---|---|
| 1 | Neon Arp (arp) | 11 | Polaroid Sky |
| 2 | Night Drive Bass (mono) | 12 | Starfield Sweep |
| 3 | Outrun Lead (mono) | 13 | Coastline Lead (mono) |
| 4 | Sunset Pad | 14 | Tape Choir |
| 5 | Chrome Brass | 15 | Arcade Bass |
| 6 | Midnight Keys | 16 | Crystal Bells |
| 7 | Gated Pluck | 17 | Turbo Saw Stack |
| 8 | VHS Strings | 18 | After Hours Sub (mono) |
| 9 | Black Ice Bass (mono) | 19 | Rain Arp (arp) |
| 10 | Hyperdrive Arp (arp) | 20 | Final Lap Poly |

They are written for Voltage "in the style of" synthwave artists (each
preset's note in the file says which), not copies of anyone's patches.

**Mono** (Oscillators group) plays one voice at the newest held pad's
pitch; letting go of it returns to the pad still held. **Glide** slides
between notes played legato, up to 1 s. The **Effects** group runs
chorus → ping-pong delay → reverb, in stereo.

### 3.5 Apps built on open-source eurorack firmware: Rings, Elements, Marbles, Braids...

These run the original C++ firmware (Emilie Gillet's open-source eurorack
repository, MIT-licensed; the credit is in Settings > About > Licences), as Plaits and Clouds do.
The apps carry the module names; their icons are drawn for this project (`docs/MI_RENAME.md`).
Each opens on a play view with the module's panel on the dials; R1 shows
every control, plus the module's routing rows.

| App | Play it | Routing rows |
|---|---|---|
| **Rings** | Pads (chromatic from C3) or any keyboard strum it. Each note goes to the next of up to four voices. U/D picks the model. | **Exciter**: another app's audio excites the resonator instead of the internal exciter, like patching into the module's IN. |
| **Elements** | Pads play it; hold a note to keep bowing or blowing. A hand in the depth sensors bows (left) or blows (right). SPACE above 7/8 freezes the reverb. | **Input**: another app's audio strikes the resonator. |
| **Marbles** | F3 starts it (it opens stopped). X1, X2 and X3 play notes on T1, T2 and T3. | **Plays**: the instrument the notes go to. **T1–T3, X1–X3, Y App / Input**: patch any output to any app's mod input. |
| **Braids** | Pads play it, one voice, last note wins; each note strikes it. U/D picks the model. | Turn **Env > VCA** off and it drones. |
| **Peaks** | Pads are its two gate inputs (lower two rows fire A, upper two B; notes from other apps too). Each of its two processors is one of twelve functions: envelope, LFO, tap LFO, bass / snare / FM drums, hi-hat, pulse shaper, pulse randomizer, bouncing ball, mini sequencer, number station. Four pots each. | The drums and the number station are audio; the rest are control voltages: **Out A / B App / Input** patch them to a mod input. |
| **Stages** | F3 starts it (it opens stopped). Pads are the gate input, high while held. U/D loads a preset group (ADSR, AR, LFOs, oscillators, pulse and gate generators, sample and hold, sequencer...). | The panel is the module's own: 1-6 segments, each with type, loop, slider and pot, so every preset stays editable. **Value / Phase App / Input**: patch its output to a mod input. The oscillator presets are audio. |
| **Tides** | F3 starts it. Pads are its TRIG and V/OCT: they fire the AD/AR envelopes and transpose from C3, so in the Audio range they play it. | **Out 1–4 App / Input**: patch each output to a mod input. Looping slopes swing both ways around the set value; envelopes push one way. |

Braids, Stages and Peaks follow the same pattern (below), and Streams is an effect (§4). Why these: they fill the gaps the other modules leave. Rings and
Elements are physical-modelling voices (Plaits has only a simple modal
engine); Marbles is a generative source for every instrument on the note
bus; Tides is the modulation source the mod bus didn't have. Grids, the
other obvious candidate, isn't here because its code is GPL-licensed and
ROVE is MIT.

### 3.6 Chop

The touchscreen tabs select Play, Slices, Edit, Input, FX and Loop.
F2 cycles the same views. **INPUT / SAMPLE**: pick the source (the hardware input,
or any app's output), how to chop (whole, 4, 8, 16 slices, or at each
hit, with a sensitivity), and press SELECT (or F3) to record; press again
to stop. The take lands on the picked pad, or across the pads from there
when chopped. **EDIT**: the picked pad's start, end, pitch, gain, mode
(one-shot, gate, loop) and reverse, and the **Library** row loads any WAV
from `media/`. **FX**: two effects in series on everything Chop plays —
vinyl, lo-fi, DJ filter, tempo delay, reverb, compressor, isolator, tape.
**PLAY**: the pads play; SELECT resamples Chop's own output, effects and
all, into the next empty pad. Banks save to `saves/chop/` as WAVs and a
JSON sheet.

**Touchscreen chopping:** put audio files in `samples/` or `media/`. Chop scans
both folders and their subfolders; `PORTAMAX_MEDIA_DIR` overrides the media
folder while `samples/` remains included. Tap **Library → Rescan files** after
adding files. Open **Slices**, use the browser arrows to pick a file, and set **Slices**
to any count from **1 to 128**, then tap **Load + cut**. This assigns the
selected file directly to the chosen number of one-shot pads; the original timing, including leading silence, is preserved.
Tap the pads to play slices: lifting your finger does not cut off a one-shot. Each new pad hit immediately
cuts off the previous pad, including hits across banks or from MIDI.
**CUT N** recuts the source equally; **At hits** uses transient detection.
These actions replace the current pad assignments.

**Manual slice markers:** tap **MARKERS** to start with the sample's beginning.
Tap the waveform to add up to 127 more start markers. Drag a marker to
move it; markers cannot cross. The numbers show which pad will receive each
slice. Tap **Apply markers** to assign the regions as one-shots. Select a pad
then **Remove marker** to remove its start point (the first stays fixed).
Trim individual slices in EDIT with Start/End, or adjust pitch and gain.

**Loop your playing:** tap **REC LOOP** to arm. The display shows **ARMED**;
the first playable pad hit (touchscreen, console or MIDI) starts recording.
Waiting and empty-pad presses are excluded. Tap **CANCEL ARM** to disarm
before playing. Once recording, tap **END LOOP**. Chop records up to 32
seconds of its own post-effects output
and immediately repeats that audio. **PAUSE / PLAY LOOP** pauses or resumes;
**CLEAR LOOP** removes the performance. This is an audio loop, timed by your
record/stop gestures, rather than a quantized MIDI pattern or overdub mode.
Bank save/load also keeps the loop; a restored loop waits for Play.

**Pad banks:** the touchscreen and console show sixteen pads at a time.
Tap **+ Bank** above the pads to create another empty bank, then select a pad
and use **Load pad** in Play to assign the browser file without changing other
pads. Empty banks remain available when navigating away and are saved.
Use **‹ / ›** above the pads to reach additional slices (up to eight
banks). The pad labels show absolute slice numbers, for example 17–32.
Changing banks while holding a console pad still releases the original slice.
The slice count is saved with the bank. Counts need not be powers of two:
7, 13, 23 and 48 work just like 8 or 16. Very short sources are limited to
at least two audio frames per slice.

**Preview:** use the sample browser arrows to choose a WAV, then **Preview**
to hear it before loading. **Stop** cancels; changing files also stops preview.
Preview leaves pad assignments and slice markers untouched, and never starts
an armed performance recording. **Load + cut** replaces the slice set;
**Load pad** changes only the selected pad.

**Backing drums:** in Play, tap **Drum beat** to start or stop the independent
synthesized drum track. Tap its pattern button to cycle Straight, Half-time,
and Breakbeat. The tempo buttons change BPM by five, from 40–240. Drums
continue through pad changes and are excluded from performance-loop capture,
so replaying a loop does not double the beat. Drum playback alone never
triggers armed recording. Added banks and pattern selection save with the kit;
playback waits for an explicit tap after launch.

**Load your own backing drums:** tap **Library**, select a drum-loop file and
choose **Load backing**. In Play, **Drum beat** starts/stops the loaded loop;
its filename appears underneath. It repeats at the file's original speed,
without changing pitch or following the built-in BPM controls. **Use built-in**
returns to synthesized patterns. The backing file is saved with the kit and
waits for Play when restored. Samples/backing loops may be up to 32 seconds;
WAV, FLAC, MP3, Ogg, M4A/AAC and AIFF use the shared audio decoder.

**Precise slice placement:** in **Slices**, tap **Zoom** to open the full-width
waveform editor. **+ / -** magnify around the selected marker; **Fit** shows the
whole source. Use the arrows or drag the overview strip to pan. Tap the detail
waveform to select/add a marker and drag it to refine its position; the first
marker stays fixed at zero. **- 1 sample / + 1 sample** move the selected marker
by exactly one source frame (Chop's 48 kHz timeline). Time guides and the sample
number show the position. **Done** returns to Slices; **Apply slices** commits
the marker boundaries to the pads. Zoom and panning do not change the audio.

The Chop library shows byte-identical copies only once, preferring originals
in `samples/` over exported kit copies in `media/`. Files with different contents
remain separate even when they have the same name. No source files are deleted.

**Sync samples with drums:** tap **Sync** at the top of Chop, then **Sync ON**.
The first playable pad starts the drums on beat one if they are stopped.
With drums already running, pad hits wait for the selected **Launch** grid:
Free, 1/16, 1/8 or Beat. An amber **Queued** pad shows a waiting hit; the
previous pad is cut off when the new one actually starts. Quick taps still
launch one-shots; releasing a queued gate/held-loop cancels that hit.

The **Source length** is the number of beats in the entire source file, before
it was chopped. For example, a one-bar loop has four beats; two bars have eight.
Slices keep their proportional lengths. **Drum loop length** describes the
loaded backing file in the same way. Initial lengths are estimates based on
duration and tempo, not automatic beat detection: correct them with −/+.
**Use drum loop tempo** derives the shared BPM from that declared length.
Turning Sync on initially adopts the loaded drum loop's tempo this way.
Set lengths for clean loops whose first frame is the downbeat; use Edit's
Start/End to correct sample attack/trim where needed.

**Fit samples ON** fits source timing to the shared tempo while keeping pitch
(and the pad's chosen pitch offset). Loaded backing loops also follow BPM with
pitch preserved. Short individual hits start in **Natural**, preserving their
original attack and tail; Source length + can explicitly assign them beats.
Source length − below a quarter-beat restores Natural. **Fit samples OFF**
keeps all pad samples at their original duration while retaining launch timing.
**Sync OFF** returns to immediate pad hits and original-speed backing playback.
The existing waveform-overlap stretcher works best with modest tempo changes;
large changes and sustained tones can produce audible grain/phase artifacts.

In Sync, **Record loop** still arms until the first actual pad launch. **Stop
recording** changes to **Ending at bar…**, finishing at a whole number of four-
beat bars from that first hit, so no empty lead-in is recorded. The resulting
performance follows the shared beat clock and later tempo changes. The bounded
recorder automatically closes at the last complete bar that fits its 32-second
capacity. Sync/grid, beat lengths and recorded-loop timing save with the kit.

**Manage pads safely:** tap the **Bank … ···** button above the pads. Choose
**Erase bank** to remove that bank and move later banks left, or **Clear all
pads** to empty every pad and return to one empty bank. A separate screen
shows what will happen; only **Confirm erase** performs it. **Cancel** leaves
the pads intact. Erasing stops pad voices and cancels an armed take; original
library files, loaded backing audio and the recorded performance loop remain.
These changes cannot be undone; use Input → Save bank to save the current kit.

**Shared audio browser:** Chop and the collection's media players/sample
instruments have a **Library** button. Search matches filenames and folder
paths without regard to capitalization. The complete matching list scrolls
by finger/mouse drag or scrollbar; dragging does not load a file. Select a
row, then Preview or the labeled load action. Rescan files picks up audio
added under the configured media folder. Collection preview uses its player;
Chop preview stays separate from pad assignments and performance recording.

The Slint Chop panel uses native text, waveform bars, and touch controls at
800×480; the desktop panel can grow without stretching the original artwork.

### 3.7 Sampler

Turns any sound into a keyboard instrument. A **zone** puts one sound on a
range of keys (and, if you like, a range of velocities); press a key in the
range and the sound plays pitch-shifted by its distance from the zone's
**Root** (the key at which it plays at its recorded pitch), so one recording
covers the whole keyboard. Give several zones different ranges and each key,
or group of keys, plays its own sound; zones that overlap layer. Sixteen
voices, with a quick fade-out when a voice is stolen.

The pads play chromatically (**Pad Octave** shifts them); MIDI keys and notes
from any sequencer on the note bus play it too. Rows (D-pad up / down moves,
D-pad left / right edits, L1 + SELECT resets the row):

- **Zone**: pick a zone; press to add one (a copy of the current one).
- **Sound**: step through the audio files found in `samples/` (WAV at full
  precision, plus FLAC, MP3, OGG, AIFF) and in `saves/sampler/captures/`.
  Press to rescan after dropping in new files. Real sample content is never
  committed; `samples/` is yours.
- **Key Lo / Key Hi / Root**: the key range and root note. **Learn** sets
  them from the keyboard instead: *next key → Lo / Hi / Root*, *one key*
  (range and root all set to the key you play), or *two keys → range*.
- **Vel Lo / Vel Hi**: velocity range, to split one key between soft and hard
  sounds.
- **Mode**: *One-shot* plays the whole sound and ignores key release
  (drums); *Gate* fades out on release; *Sustain loop* repeats the region
  between **Loop Start** and **Loop End** while the key is held, then plays
  the sound's tail on release.
- **Tune** (cents), **Level**, **Pan**, **Attack**, **Release** per zone.
- **Delete Zone**: press to remove the selected zone.
- **Rec Source / Record**: capture any app's audio (pick it under Rec Source,
  press Record, press again to stop; up to 30 s at 48 kHz). The take is saved
  to `saves/sampler/captures/` and becomes a new zone over the whole keyboard,
  rooted on C4, ready to loop or trim.
- **Master**, **Master Tune** (semitones) and **Velocity** (how much key
  velocity scales the level).

A first run starts with one zone, the Plucked string starter across the whole keyboard, so it sounds at once
(delete it, or swap its Sound; once a zone map is saved it is never re-added). Modulation inputs: V/Oct (shifts the
pitch every note starts at, by that many semitones), Trig (plays the last key, middle C if none, while high), Level
(a 0..1 gain ahead of the Mixer fader) and Tune (+-12 semitones, continuous). A copy of the Sampler on the Patch map
keeps its own zone map and captures in `saves/sampler-2/` and so on.

**The screen is a touch screen** (mouse or finger; the D-pad and pads work as well).
It shows the zones laid over the 128 keys (the selected zone is bright, its root
is the dark tick, held keys are lit; tap a bar to select that zone and hear the key),
the selected sound's waveform, a tab for each zone, and every parameter as a cell: tap
a cell to pick it and drag it up or down to change it (taps cycle Mode, Learn and Rec
Source). In Sustain-loop mode, drag the two red loop markers on the waveform.

**Library.** Tap LIBRARY (or press the Sound row). It lists, with a way back at the top of
every folder: **Starter sounds**, **Captures** (your recordings), and your `samples/`
folder with its sub-folders (WAV, FLAC, MP3, OGG, AIFF). Tap a folder to open it and a
sound to hear it (the preview plays at the sound's own pitch, so a long sound can be
stopped with STOP). **USE IN SELECTED ZONE** swaps the sound on the current zone;
**NEW ZONE** adds a zone for it. D-pad up / down picks, SELECT opens or listens, L1 +
SELECT uses the sound.

**Starter sounds** are made by the app, so there is something to play before you add
any files: a sine, saw and square single cycle (exactly C4 at the root, so they play in
tune across the keyboard), a plucked string (Karplus-Strong), a struck bell, a kick, a
snare, a hi-hat and noise. The drums land on their own keys (36, 38, 42); the rest
cover the keyboard.

Pitch shifting is a windowed-sinc resampler that also low-passes when a sound is
played up, so transposed sounds don't alias. The zone map saves to
`saves/sampler/zones.toml`. Mod inputs: Level, Tune.

### 3.7 Looper

Four loops, one per column of pads: row 1 records / overdubs, row 2
plays / mutes, row 3 undoes (and redoes) the last overdub, row 4 clears
(hold it). SELECT or F3 does record → close → overdub on the selected
loop; up/down picks the loop.

- **With the clock stopped**, the first recording starts the moment you
  press and stops when you press again. Closing it sets the tempo — the
  number of bars that puts it nearest 110 bpm — and starts the clock, so
  Studio, Loom and every app whose **Transport** is set to Follow play
  along in time with what you just played.
- **With the clock running**, recording waits for the next bar (SETUP:
  *Start on* bar, beat or at once) and closes on a bar line, so loops are
  whole bars; *Length* can fix it at 1–16 bars instead. A press up to a
  quarter beat late closes the bar just passed.
- Loops are tied to the clock's beat, so they never drift and loops of
  different lengths phase exactly. Change the tempo and they follow like
  tape (the pitch moves too).
- SETUP: input, hearing the input, start/length, and per loop level,
  pan, reverse and how much an overdub keeps of what's there. Eight save
  slots, as WAVs in `saves/looper/`.

Not modelled: input latency compensation (the device knows its codec's
round trip; the simulator can't know the computer's).

### 3.8 Bring your own sounds

Several apps play content you supply; none is bundled, and none of it is
committed to the repository:

| Folder | For | Formats |
|---|---|---|
| `soundfonts/` | SoundFont | `.sf2`, `.sf3` |
| `dx7_presets/` | Dexed | DX7 SysEx `.syx` (a folder per bank collection) |
| `chiptunes/` | Chip Player | `.nsf` `.nsfe` `.spc` `.gbs` `.vgm` `.vgz` `.gym` `.hes` `.kss` `.ay` `.sap` |
| `orca/` | Orca | `.orca`; bundled examples are under `orca/examples/`, saved patterns under `orca/saved/` |

### 3.9 Hydra, the all-in-one synth

Hydra is built to make almost any sound and to be played, not just edited.

**What is in it.** Sixteen voices. Each has three oscillators, and each
oscillator is Analog (band-limited saw / pulse / triangle / sine, with a
wavefolder and up to seven unison voices), Wavetable (six banks of sixteen
frames), two-operator FM, a Karplus-Strong plucked string, or Noise. Add a sub
oscillator, ring modulation, cross modulation and hard sync. Two filters (a
state-variable one with eight modes and a four-pole ladder) run in series or
in parallel. There are three envelopes, two LFOs, a 12-slot mod matrix and
four macros; then drive, chorus, phaser, ping-pong delay and a reverb. Poly,
mono and legato modes with glide, and an arpeggiator.

**The play view.** Hydra opens on 16 controls, on the pads (F2 → Controls) and
the dials:

| Slot | Control |
|---|---|
| 1–2 | Cutoff, Resonance (the stick moves these) |
| 3–4 | **Preset** and **Folder** browsers (D-pad ▲▼ steps the preset) |
| 5–10 | Six controls that change with the **Page** (slot 11): Osc, Filter, Env, Mod, FX or Play |
| 12 | Level |
| 13–16 | **Macros 1–4**, named by the sound (the hand sensors move macros 1 and 2) |

Turn the **Page** control to swap the six: *Osc* (the oscillators' main
controls, named for their type), *Filter* (ladder cutoff and resonance, envelope
amounts, drive, key track), *Env* (attack to release), *Mod* (LFO rates, cross
mod, glide, velocity, Morph), *FX* (drive, chorus, delay, reverb) and *Play*
(Chord, Hold, Arp, arp rate, octave, unison). D-pad left / right turns the control you
grabbed; hold **L1** and move the stick to set it directly; L1 + SELECT resets
it. Resetting **Preset** puts the sound back as it was saved.

**Macros.** Every preset names its four macros and wires each to two things
(for example *Bright*: cutoff and resonance; *Swell*: attack and release;
*Space*: reverb and delay). At zero a macro changes nothing, so the sound is
exactly as designed; turn it up to push those controls from where the sound has
them. In the menu, the **Macros** group lets you choose what each one moves and
by how much (negative amounts push the other way).

**Chords and Hold.** *Chord* turns every note you play, from the pads, a
keyboard or another app's sequencer, into a chord: Octave, Power, Major, Minor,
Sus2, Sus4, the 7ths and 9ths, or **Scale triad / 7th / 9th**, which builds the
chord from the pad scale so each pad plays the right chord for its degree (on a
major scale, a minor chord on the second degree and so on). With the
arpeggiator on, it arpeggiates the chord. *Hold* keeps the notes sounding after
you let go until you play again. *Pad layout* is the scale, every semitone, or
rows a fourth apart.

**Sounds.** The preset area is at the top of the menu. **Folder** picks one of
16 folders (Favorites, Init, Bass, Lead, Pad, Keys, Pluck, Strings, Brass, Organ,
Bells, Vocal, Atmosphere, Arp, Drums, FX, Retro, Wavetable); **Preset** steps
through the folder, and **Browse** lists its sounds so you can pick one.
**Favorite** stars the sound and collects it in the Favorites folder. **Save as
new preset** writes it to `saves/hydra/presets/<Folder>/` as a small JSON file;
a file dropped in a folder there shows up in that folder. **Randomize** makes a
playable random patch and **Mutate** nudges a few settings. **Morph** slides
every setting from the current sound toward another (the next in the folder, or
the one you choose under *Morph toward*); on the Mod page it is a dial.

Every factory sound is levelled so that moving through the library does not
jump in volume (`HYDRA_WRITE_LEVELS=1 cargo test --lib
calibrate_levels` rewrites the table if you add presets).

Other apps' sequencers can play Hydra and list its controls under their "Plays"
row. Hydra publishes 14 modulation inputs (cutoff, resonance, pitch, mod wheel,
the four macros and more) for Portal to patch.

### 3.10 Blaster: charge shots and blasts

Hold a pad: a tone climbs and chirps faster the longer you hold, and
flutters when the charge is full. Let go: it fires a blast, a pitch sweep with
a burst of noise, as big as the charge was. A quick tap fires a small shot.
Use it to design the shots, beams and bombs of video-game characters.

**Playing.** The pads play the pad scale (each pad is its own charge, up to
eight at once). Notes from another app's sequencer work the same way: a
note-on starts the charge and the note-off fires it, so the length of the note
is the size of the blast. **Fire at full** makes it shoot by itself the moment
the charge is full, for rapid fire. The meter on the right fills with the
charge, with a tick at each third, and flashes when you fire.

**Characters.** Step through the 28 characters with the D-pad or the
Character control. The first, *X Charge Shot*, was built by measuring a
recording of a classic charge shot: a 1.4 s pitch rise that accelerates from
155 to 502 Hz and lands exactly at full charge on a held 502 Hz tone that
ripples at about 19 Hz, then a noise burst with no tone that swells for 0.1 s,
sweeps from bright to dull and is gone in about 0.55 s. Its held tone uses the
**Reed** wave, whose harmonics were measured from the same recording (strong
evens, nearly missing 5th and 7th; no plain square or saw has that). Then a
synthetic *Buster Charge* in 8-bit, a *Pea Shot*, *Plasma Beam*,
*Fireball*, *Spin Rev*, *Laser Rifle*, *Ice Shot*, *Thunder Strike*, *Bomb*,
*Wave Cannon*, *Magic Orb*, *Rail Gun*, *Meteor* and more. Each is a starting
point: change anything, then **Save to slot** (8 slots).

**Designing your own.** In the play view, the dials are Charge time, Blast
length, Level, Charge pitch, Climb, Chirp speed, Chirp depth, Blast start and
end pitch, Sweep time, Noise, Body, Crush bits, Echo and Fire at full. The
menu has every setting in groups:

- **Charge**: the wave (square, saw, triangle, sine, pulse, noise, metal, reed),
  its pitch, how loud it starts, a noise bed, a wobble and the charge's overall
  level (so it can sit well under the blast).
- **Climb**: how many octaves the charge rises, whether it climbs in steps, and
  the chirps (how fast they restart at the start and when full, how deep, their
  curve). **Chirps per charge** counts a set number of ramps back from full, so
  the last one ends exactly as the charge completes (1 gives a single smooth
  rise, shaped by the curve); **Chirps deepen** makes them deeper as the charge
  builds.
- **Full charge**: what it does when full: keep chirping, flutter between two
  pitches, or ripple (a smooth shimmer in the volume, **Ripple depth**). **Hold
  at top** makes the held tone sit at the top of the chirp rather than the bottom.
- **Blast**: the wave, the start and end pitch of its sweep (set the end above
  the start for a rising zap), the sweep time and curve, length, a hold for
  beams, attack, a second oscillator (the body) at an interval, FM, pulse width
  and the click of the shot. **Tone level** at 0 leaves a noise-only blast.
- **Sub**: a bass oscillator one or two octaves below the tone (**Sub octave**),
  a sine, triangle or square (**Sub wave**), with its own level during the charge
  (**Sub (charge)**) and during the blast (**Sub (blast)**). It follows the
  charge's climb and the blast's sweep, so it rises and then booms down with
  them; it sounds even when the blast's tone is off or the blast is noise only.
  The two levels are on the play view (**Sub (charge)** and **Sub (blast)**).
  It is off by default, and on in the bass-heavy characters (Bomb, Gravity Well,
  Meteor, Thunder Strike, Dragon Breath, Power Fist).
- **Size**: how a bigger charge changes the blast: its pitch, length, noise and
  volume, and how quickly size builds (the tap threshold is under Main).
- **Noise**: the burst's level, decay, filter and how the filter sweeps (its own
  time and curve), and **Noise ends**, which cuts the burst off with a quick fade.
- **Crush & Echo**: bit depth and sample rate for 8-bit grit, drive, and echo.

Randomize makes a usable random blast and Mutate nudges the current one.
Blaster publishes three modulation inputs (Pitch, Charge Time, Blast Length).

### 3.11 Rev2: native patches and a two-layer software synth

**Rev2** is a working software instrument with native Prophet Rev2 `.syx`
program/edit-buffer/bank import. Put files in `patches/prophet-rev2/`, then
use **Programs → Rescan .syx → Program**. Both A/B layers, patch names,
modulation, effects and sequencer data are retained. **Write SysEx** saves
user programs under `saves/prophet-rev2/`.

Pads and the note bus play it. L1 selects A/B, R1 selects a section, the
encoders select/edit rows, and F3 starts/stops polyphonic sequencing. Direct
MIDI input is optional under Performance. The app includes 16 original
starting points; it does not bundle Sequential factory patches.

This is a **draft implementation**, not the completed exact Rev2 clone.
Chord-memory decoding and several recording/clock/MIDI workflows remain
unfinished, and the audio model has not been calibrated against hardware.
See [the implementation and compatibility guide](PROPHET.md) for controls,
validation and the complete list of current limits.

### 3.12 Analog Drums and its acid bass

Seven views, R1 steps through them (L1 + R1 steps back): **SEQ** (eight voice rows and the accent lane), **SOUND** (one voice, five
dials), **PANEL** (every dial of the kit's classic machine at once: Boom 8 shows the 808-style panel, Punch 9 the 909-style one; the other four kits show
their own machine's dials too, tune / decay / tone / snap on the main voices and level on the rest),
**ACID** (the bass-line synth), **PATT** (16 patterns A1-D4, copy / paste / clear, song chain, FILL), **KIT** and **LOCKS**.

- **Dials.** Drag a dial up or down with a finger (it follows how far you drag, it does not jump); with the D-pad move to it and press
  left / right; L1 + SELECT puts it back to its default. A short sound plays when you let go so you hear the change.
- **ACID.** Twenty-one dials and selectors (tuning, cut off, resonance, env mod, decay, accent, wave, accent decay, soft attack, VCA
  decay, slide time, sweep speed, muffler, filter FM, tracking, overdrive, distortion, sub, delay send / time / feedback, level, pan).
  Below them the sixteen steps of the bass line: tap a step to select it (tap again to switch it between note and rest), press a piano key
  to write its note and move on, then OCT- / OCT+, ACC, SLIDE (a bar under the step: glides into the next note without retriggering), TIE
  (holds the previous note through the step) and ON. The 16 pads are the same steps. RAND makes a new line in a scale, SHIFT rotates it,
  LINE- / LINE+ transpose the written line, TRNS- / TRNS+ transpose playback live, LEN sets 1 to 16 steps, PRESET loads the next of twelve
  ready acid patterns with a kick / hat / clap pattern, the kit and the tempo. One bass line belongs to each pattern slot and is saved
  with it.
- **Connections.** The bass is its own audio output (`Analog Drums: Bass`) and is also in the mix; ModBus inputs Bass Cutoff, Reso, Env
  Mod, Decay, Tune, Level and Overdrive, output Bass Gate; the note-bus instrument "Analog Drums Bass" plays it from a keyboard
  (overlapping keys slide), and the source "Analog Drums Bass" sends the sequenced notes out (route it in Portal).
- **Level.** The drum bus and the acid line meet in a master limiter (clean up to 0.8, then bending towards 1, never above), so loud presets do not clip.
- Details, the control inventory per original machine and what is not built: `docs/DRUMS_AUDIT.md`.


### 3.13 Trellis: a chord instrument

Trellis plays a whole chord from one key. Functionally it follows the chord-keyboard synthesizers (see
`docs/ORCHID_STYLE_PARITY.md` for the line-by-line comparison and what differs). It is an instrument: it has its own sound, and its
notes also go out on three routes.

**The pads.** Two layers, switched with the grid-mode key. CHORDS: the top row is the chord family (Maj, Min, Sus, Dim), the second
row the extensions (6, m7, M7, 9), the bottom two rows eight keys. Hold a family and extensions, then press a key: extensions stack,
and moving one while the key is down re-voices the chord (Extra Notes: "New notes only" or "Whole chord"). NOTES: the top row is
the family again, the other twelve pads are the twelve notes (use Extension Hold for the extensions). Triad Hold and Extension Hold
keep a family or extensions on without holding a pad.

**Key lock.** With Key Lock on, the eight keys are the chords of the chosen Key and Scale (sixteen scales), and any note outside the
scale snaps to the nearest scale note (ties go down). A family pad overrides it. Transpose moves everything by up to 12 semitones;
Voicing inverts the chord; Chord Style is Simple (one extension), Advanced (stacks) or Free (extensions alone, unions of families).
Single Notes plays plain notes (all pads, or the upper half only).

**Playing styles (Play Mode).** Pad (the chord at once), Strum, Strum 2 oct, Slop (random timing), Arp, Arp 2 oct, Pattern (eight
rhythms), Harp (three octaves). Play Amount sets the speed, or the arp order or pattern. The arp modes use the ARP app's engine.
Sync: Follow locks them to the device transport, Own uses Trellis's Tempo.

**Loop.** Loop Length is Free (starts on your first note) or 1 to 16 bars with a one-bar count-in. The Loop row: turn up to record,
again to overdub, down to pause; Undo removes the last layer (the last one left is the clear); resetting the Loop row clears. Quantise
snaps hits to a grid. The loop stores gestures in beats, so it follows the tempo. **Loops are not saved**, and the loop holds 4096
gestures in all. When it is full the play screen says **LOOP FULL** and counts the notes it could not take, until the loop is cleared.

**Sound.** Sound (24 factory sounds) on three engines: Analog, FM, Reed. Edit with Cutoff, Resonance, Attack, Decay, Sustain,
Release, Filter Env, Timbre, Detune, Sub, Texture, LFO Rate, Vibrato, LFO Filter. Eight effects, each with its own amount (Effect
picks which one the dial shows). Keep Play Mode and Keep Effects hold those across sound changes. The bass has its own level, octave,
mode and sound. Moments save and recall all of it. View picks the screen: Scope, Chord, Keys, Chord+Scope, Tones, Scope+Keys.

**The play screen.** Four dials: Chord Style, Key, Scale and Sound. The D-pad's left and right turn Key and Scale (SELECT swaps which),
so the key and scale change without leaving play; Voicing and the rest are on the Controls pads and in the menu. The top line of the picture is the status: the chord's notes
and how many voices sound, and the key, tempo and loop state with its layer count.

**Notes in and out.** Any MIDI keyboard or app that sends notes plays the chords. Chords To, Play To and Bass To choose where the
chord notes, the performance notes (strum, arp, pattern, harp) and the bass go, each separately. V/Oct, Gate and Trig outputs follow
them. In the menu the three route rows come first, then **Stop Sound** (press or turn it: the same as holding MIXER), then every
other control. Only the order the menu lists them in changed: control numbers, saved patches, and the stick and hand routes did not move.
Every control has a modulation input ("Trellis: Cutoff" and so on). Two more: `Trellis: Trig` plays the chord of the Key (with the Triad and Extension Hold) while it is high, and `Trellis: V/Oct` transposes what is played (60 semitones per unit), so a sequencer and a CV can play chords.

### 3.14 Theremin, Vector Filter, Vistas and Vocoder (fix pass, 2026-11-07)

**Theremin: MIDI ARM / DISARM.** The Theremin now takes part in the shared arm switch (F2, or the MIDI ARM selector under the console). A green **ARMED** pill and a red **DISARMED** pill sit at the top of the play view so the state is never a guess. Disarmed, nothing reaches the instrument: not the depth sensors (O/P keys, L2/R2, the lenses on the frame), not the two hands dragged on the screen, not the pads. A hand left over a sensor stops sounding at once (the voice releases normally) and the dragged hands are put away. Arm again (F2) and it plays on the next frame. Armed from another app, the sensors play the Theremin in the background while you edit that app; leaving the Theremin lets go of any held hand so no note hangs.

**Vector Filter: the menu (R1).** R1 flips between the play view and the menu. The play view is the glass screen, as it always was (the projected cube face you drag for cutoff and resonance, the glass dials, the Z strip for drive). The menu wears the same look: the near-black navy ground, glass cards with a thin rim, the cyan accent, a "[ VECTOR FILTER ]" kicker with the filter type as its title, a small filled response graph with the cutoff marked, and on each row a dial ring and a slim bar like the play screen's. The menu is one plain list with all seven rows on one page: **Source** (the app being filtered; NONE until you pick one), **X Cutoff**, **Y Resonance**, **Z Drive**, **Wet**, **Filter type** (LOW / BAND / HIGH) and **Filter** (ON / BYPASS). Each row has its label on the left, the value in big type, a bar (or segments) and [-] [+] (or [<] [>]) buttons; the selected row is highlighted and a line under the list always explains it. A small picture in the title bar shows the response you have set and the output level. **Buttons:** up/down moves the selection (it wraps from the last row to the first), left/right changes the selected value (2% a click on a bar, more when held; the bars stop at their ends, the source and the filter type step round), L1 + SELECT puts the selected row back to its default (a notch on each bar marks where that is). On the Filter row right is ON and left is BYPASS; F3 also toggles it from anywhere. **Touch:** tap a row to select it, tap or drag along a bar to set the value, tap a segment to pick it, [-] [+] step by one click, two quick taps on a row put it back to its default. R1 goes back to the play view; HOME leaves the app.

**Vistas: playing it.** Vistas stays quiet until you play it (no app plays by itself when opened): press any pad and it rings at once, or press F3 to start the generative scape. The pads open on **NOTES**: the sixteen pads play shimmer pings on the notes of the current mood and key, climbing from the middle octave, so every pad is in tune with the chords. MIDI keys from C2 up play the same pings, moved to the nearest note of the mode (velocity is the loudness); MIDI keys below C2 set the key. The note you played is shown at the top right for a moment. F2 steps through the pad layers: NOTES, MOOD (ten moods, play/stop, new progression, mode, next chord), KEY (twelve keys, octave), **SCAPE** (the twelve presets on twelve pads, plus PLAY/STOP, NEW and NEXT), then the dials and the moment snapshots. The pings sound through the Shimmer layer, so its level and timbre shape them.

**Vocoder: how to use it.** The vocoder makes one sound (the **carrier**) speak with the shape of another (the **modulator**). Out of the box the modulator is a built-in talking voice and the carrier is a built-in synth, so: hold a pad or a MIDI key and it speaks. The play view has two big buttons at the top: tap **MODULATOR** to step through the demo voice, **Mic / line in** (your microphone or line input), and every other app's output; tap **CARRIER** to step through the built-in synth and other apps. A line under them says what to do next (it warns NO SIGNAL when the chosen modulator is silent). The band columns show the modulator's level in each band (the orange markers are where the carrier's bands sit after the formant shift); IN and OUT meters show the levels; **HOLD** freezes the vowel; the last button flips Classic and Modern. A stray tap on the bands no longer freezes anything. With a quiet mic raise **Mod gain** in the menu (default +12 dB, up to +48 dB, applied only to an external modulator) until the IN meter moves on speech. An automatic leveller then evens out soft and loud speech (slow, bounded, with a noise gate so silence and mic hiss are not amplified), and in Classic mode a quiet carrier such as another app is levelled too, so speech through a typical carrier lands around -12 to -6 dBFS on the OUT meter. **Level** (-12 to +12 dB) is output makeup after the vocoder. The IN and OUT meters hold their peaks briefly so a syllable is visible, and OUT shows what leaves the app including the mixer fader. The built-in synth has a **Noise** wave for whispered speech. The menu (R1) shows all sixteen rows as cells with [-] [+] buttons, and a line explaining the selected row: Modulator, Carrier, Preset, Mode, Bands, Formant, Release, Sibilance, Hold, Carrier wave, Breath, Octave, Width, Mix, Mod gain, Level.

**Vocoder presets.** A strip under the two source buttons shows the preset name in big letters: tap the name (or the **>** button) for the next preset, **<** for the previous one; with the hardware, press SELECT for the next and L1 + SELECT for the previous one. The menu has the same **Preset** row (bar, [-] [+], and L1 + SELECT on the row goes back to Default). A star after the name (`Choir*`) means you moved a row after choosing it. **SAVE** (play view and menu title bar) keeps the current rows as a user preset: it overwrites the user preset you are on, else fills the first empty one of four, else replaces the oldest; user presets come after the factory ones in the list and are kept between sessions. The last preset and your edits are kept with the app like its other settings. A preset sets the thirteen shaping rows (Mode to Level) and **never changes the Modulator and Carrier rows**: your mic and Plaits stay where you put them. The factory presets: **Classic Robot** (1970s buzz, 16 narrow bands, quick release), **Clear Speech** (20 bands, strong s and t, the one to start with), **Choir** (wide, thick, breathy), **Whisper** (noise carrier and high Breath; on Plaits it adds noise to the carrier too), **Deep Giant** and **Chipmunk** (formant down or up, with the built-in synth also an octave away), **Talk Box** (8 bands, hollow pulse), **Pad Talker** (long release and wide, for a pad), **Plaits Voice** (24 bands, crisp consonants, +18 dB mod gain, for another app as the carrier), **Gated Rhythm** (5 ms release, the carrier chops with each syllable), **Ghost** (12 bands, long release, 70% mix with the dry voice) and **Subtle Double** (40% mix: a vocoded layer behind your own voice). Every one was checked with a speech-like test signal through the built-in synth, a saw and a saw chord from another app, at a quiet and a hot mic: loud enough, no clipping, the output follows the voice's band envelopes, and silent when the voice or the carrier stops (numbers in `docs/VOCODER_PRESETS.md`). Some Vocoder changes came with them: the output now has a limiter (a saw carrier gives sharp pulses that used to be squashed and distorted), the leveller also turns a hot mic down so the output does not depend on the mic, and Breath above 25% adds noise to another app's carrier.

**How to get a good vocoder sound.** (1) *Mic:* speak close to it (a hand's width, slightly off to the side so the p and b do not pop), in a quiet room, and watch the IN meter: it should move on every syllable and not sit at the top; raise **Mod gain** if it barely moves, lower it if it sits at the top. Headphones keep the vocoder out of the mic. Speak clearly and a little slowly: consonants matter. (2) *Choose the preset by carrier:* built-in synth (hold a chord on the pads) starts with **Clear Speech**, **Classic Robot** or **Choir**; Plaits or another harmonic app starts with **Plaits Voice**; a pad, strings or a drone with **Pad Talker** or **Ghost**; a drum or a plucked sound with **Gated Rhythm**; use **Whisper** with a noise engine; and **Subtle Double** to add a vocoded layer to your own voice (turn Level up if it is too quiet). Then change one row at a time: Bands for clarity, Release for smoothness, Sibilance for s and t, Formant for the size of the voice. (3) *Keep Plaits playing a chord:* a single low note leaves most of the bands empty (a vocoder can only speak where the carrier has energy), so hold a chord of three or four notes spread over two octaves, in a harmonic engine such as a saw, super saw or chord engine, and keep it sustained (envelope on Synth, not Pluck); the more harmonics, the clearer the words. (4) The carrier source is muted FX ONLY in the Mixer by default, so you hear the vocoder and not Plaits plus the vocoder; use the Mixer's DIRECT if you want both.

### 3.15 Tessera, a wavetable polysynth (2026-11-08)
Tessera is an original 16-voice, two-layer polysynth with three oscillators per voice. Each oscillator is a wavetable, a waveform (band-limited saws, pulses and stacks with sync), a particle (sampler or granular), a resonator (a struck or bowed modal bank) or six FM/AM/ring/phase-modulating kernels. Two filters, a "former", six envelopes, six LFOs, the Komplex modulator, a 40-slot modulation matrix with a "via" amount, five effects per layer, an arpeggiator with rhythm patterns and a 32-step sequencer complete it. 330 factory programs in 23 categories (Bass, Lead, Pad, Keys, Pluck, Bells, Texture, Rhythm, FX, Organic, Strings, Brass, Organ, Choir, Drone, Ambient, Chiptune, Cinematic, Experimental, Soundscape, Percussion, Arp, Template), 16 user slots.
* **Play screen**: a strip of eight sections is always on screen (OSC, KERNEL, FILTER, ENV, MOD, FX, ARP, MASTER), with a row of chips under it for the section's units (OSC 1/2/3, LFO 1-6, MATRIX, STEPS...) and, when a chip has more than twelve controls or several units, a pager at the right end. Every control is two taps away and the twelve dials never change shape. LAYER A/B flips the layer. **Finding a program**: the bar at the top always shows the name, category, character and place in the list, with previous / next and a star; tap the name (or hold F2) for the preset sheet: all 330 programs, 26 category chips (eight at a time, arrows to page; any category within three taps), favourites, recent, a letter filter, and a purpose line for each program. MENU keeps the old row list (Page, Layer, Unit, Bank, Category, Search, Jump, Recent...) for R1.
* **Keys**: the pads, MIDI keys, the V/Oct and Trig mod inputs. Bend and Mod wheel dials are on the screen. Macros 1-4, Cutoff and Resonance are mod-bus inputs.
* **Saves**: each copy of the app keeps its own user slots and favourites.
* Details, CPU figures and gaps: `docs/TESSERA.md`; feature checklist with sources: `docs/IRIDIUM_CLASS_SPEC.md`.

### 3.16 Membrane, Murmur, Bent and Graft (2026-11-13)

Four instruments that are not ports of anything. They share a few habits: **R1** (or MENU on the screen) opens the menu, where every setting is a row; the four dials on the play screen are the same settings (drag one, double tap for its default); the **D-pad** picks a setting (up / down), changes it (left / right) and puts it back (SELECT), the same way in all of them (3.22); the **stick** pushes two settings away from where they are set and lets them return when you let go; **L1** and a **stick click** are each app's two extra actions. All four take notes from a keyboard or a sequencer (pick them in any "Plays" row), have a Mixer channel and can be the Source of an effect, and two settings of each can be patched (2.1).

**Membrane** is scanned synthesis. An 8x8 surface of masses on springs moves slowly, and the sound is that surface read as a waveform, so the tone is whatever shape the surface has. A pad plays a note (minor pentatonic up from Root) and holds the surface up under your finger: playing is what changes the tone. Stick X is Stiffness (how fast the tone moves), stick Y Damping (how long a strike rings in it). L1 freezes the surface; a stick click flattens it. The screen shows the surface, a pin for each held pad, and the wave being read off it.

**Murmur** is a drone of up to 320 sine partials that drift like a flock. Hold pads to sound it: the 16 pads are 16 bands of the spectrum, low on pad 1, so a shape of pads is a chord of the spectrum. A note from a keyboard or sequencer holds the whole cloud on that note. Stick X is Stretch (1.00 is the harmonic series; below it the partials crowd together, above it they spread into bell-like tones), stick Y where the Cloud sits. L1 narrows the cloud; a stick click freezes or releases the drift. Partials sets how many there are, 16 at a time. With more than two outputs each partial goes to its own output; on two it is spread across the stereo field.

**Bent** is an acid bass line you circuit-bend. START plays a built-in 16-step line. The 16 pads are points in the voice (SAW, SQR, SUB, NOISE / F.IN, POLE1 to POLE3 / POLE4, RESO, OUT, ENV / LFO, PITCH, CUTOFF, GND): hold two and those two points are shorted together, harder for more. OUT to GND turns it down; OUT to PITCH is where it stops being polite. L1 keeps the bends you are holding (up to eight); a stick click clears them. Stick X is Cutoff, stick Y Resonance; Env mod and Decay are in the menu. A held note transposes the running line; with the line stopped, notes play the voice. The filter is a four-pole ladder of the classic kind, not a model of one particular machine.

**Graft** blends two instrument spectra. Pads are the keys (minor pentatonic up from Root), one note at a time, and routed notes play it too. Stick X is Morph, from profile A (a bowed string: every harmonic, two body resonances) to profile B (a hollow reed: mostly odd harmonics); stick up adds Vibrato; L1 holds the loudest level reached. The screen shows the 32 harmonics being played, each profile's own outline behind them, and the morph on a rail. The two profiles are written by hand; nothing here is a trained model.

### 3.17 Plate, Throat, Flock, Kepler and Strange (2026-11-13)

Five more instruments that are not ports of anything, with the same habits as the four above (R1 or MENU for the menu, four dials that are the settings, the D-pad that picks, changes and resets them (3.22), a stick that pushes two settings and lets them return, routed notes, a mixer channel, V/Oct, Trig and Level jacks, two modulation inputs). On each, the picture is the engine's own state.

**Plate** is a square metal plate made of its 36 resonant modes. The 4 x 4 pads are 16 places on it: a press strikes it there, and holding the pad keeps rubbing it, so it sustains. Where you strike decides which modes ring (the middle is round and low, a corner bright). The stick moves the pickup, which decides which modes you hear. L1 is a palm on the plate; a stick click is one hit in the middle. Routed notes strike it and retune it. Settings: Root, Decay, Material (glass to wood), Pickup X, Pickup Y. The screen shows the sand on the plate in slow motion (the modes at their real levels and ratios, turning far slower than they sound), with a grain wherever the plate is passing through rest, and under it the 36 modes from low to high.

**Throat** is a vocal tract, 17 cm of tube. The 16 pads run along it from the glottis (pad 1) to the lips (pad 16), and pressing one narrows the tube there: shapes of the hand are vowels, a tight squeeze hisses, a full one shuts it. Touching a pad voices it at Root; routed notes voice it at their pitch. Stick X is Tension (breathy-loose to pressed), stick Y Breath. L1 holds the shape when you let go; a stick click releases it. Settings: Root, Tension, Breath, Vibrato. The screen shows the tube's two walls, the pressure wave inside it, and the sound at the lips. It is not a speech synthesiser.

**Flock** is up to 24 birds, each a stream of short sine grains. How high a bird flies is its pitch (minor pentatonic over three octaves), how fast it flies is how loud and how often it sings, and left to right is its place between the speakers. A held pad calls the flock to that place and lets it sing; it fades when you let go. Stick X is Cohesion (a tight flock is a tone, a loose one a cloud), stick Y Lift (where the flock likes to be, low to high). L1 freezes the flight; a stick click scatters it. A routed note moves the bottom of the scale to that note. Settings: Root, Birds, Cohesion, Grain, Lift. It makes its own grains and does not record.

**Kepler** is a small solar system of FM voices. Held pads are suns, as heavy as the pressure; a faint star sits in the middle. A routed note launches a planet at its pitch, which sings while the note is held and then fades over Life; L1 launches one at Root. A planet's motion is its sound: speeding up bends it sharp (Doppler), passing a sun makes it brighter, and two planets passing close modulate each other. A stick click clears the sky. Stick X is Gravity, stick Y Doppler. Settings: Root, Gravity, Doppler, Life.

**Strange** is Chua's circuit, the simplest circuit that goes chaotic, solved sample by sample. Pads are keys (one voice); pressing harder adds chaos. Chaos takes it from a plain tone through period doubling into the double scroll. In the periodic part it plays in tune; in chaos the pitch is a centre, not a note. Stick X is Chaos, stick Y Warp. L1 holds the note; a stick click kicks the circuit to its mirror state. Settings: Root, Chaos, Warp, Tap (the smooth voltage to the jagged one). The screen draws the circuit's state as it moves: one loop for a tone, two scrolls for chaos.

### 3.18 Monsoon (2026-11-17)

**Monsoon** is rain you can play, and it plays itself once you press START (stopped, only your own drops sound and the weather waits). Every drop is a note: a short tuned strike on one of 16 surfaces, which are the 16 pads. The top row is glass, then tin, then wood, then puddles; across a row the four surfaces are the four notes of the chord. In a mist a drop falls about once a second; in a storm there are dozens a second, each shorter and quieter, so a storm is wider and deeper, not just louder. From steady rain up, a low band of wind comes in under the drops, and thunder is a distant rumble. Lightning moves the chord (the header shows it).

The rhythm is in the drips. A few eaves drip at steady rates tied to the project tempo once it rains at all. Hold a pad and a bucket drips on that surface in time, as loud as you press: the columns are a beat, a half, three quarters and two thirds of a beat, the top row twice as fast, the bottom row half. Lock sets how exactly the drips keep time.

The weather moves by itself and does not repeat: three slow cycles of about seven, three and one minute whose timing drifts at random. Weather sets where it sits, from calm to storm; Change sets how fast it moves (0 stops it). The strip under the picture is the barometer: the last three minutes, and the minute to come as the cycles stand now, which is a forecast, not a promise. The weather starts differently each time the app is opened and is not saved.

Stick X pushes Weather, stick Y is Wind (which side the rain leans to). L1 holds the weather where it is; a stick click is lightning now. A routed note, or a pulse at the Trig jack, is one drop at that pitch (low notes are puddles, then wood, tin and glass), so a keyboard or a sequencer can play the rain; V/Oct moves the root. Settings: Root, Weather, Change, Wind, Lock, Space (the room), Tuning, Surface, Groove, Swing, Thunder and Preset. On the screen every ring is a drop that is still sounding.

**Twenty kits.** The last row, Preset, is a list of twenty factory kits, in six groups: light and pleasant (Open Sky, Soft Mist, Glass Chimes, Garden After, Music Box Rain, Frozen Drips), deep (Sub Drops, Rolling Deep), rhythmic (Drip Groove, Swung Gutter, Broken Kit, Triplet Rain), places (Metal Roof, Jungle Canopy, City Rain, Wooden Temple, Tin Cans), storms (Far Storm, Drone Downpour) and strange (Odd Weather). Press D-pad up from Weather to reach Preset (it wraps round), then left and right step through the kits; SELECT goes back to the first. Hold F2 for the preset sheet, which lists the same twenty. A kit sets every other row, and the room, the wind and the loudness glide over a moment, so a change does not click. The panel names the kit at the left, with a star once you have moved a row away from it.

**Thunder you can tune.** The Thunder row picks what the lightning brings: Off, a Distant roll (slow, wide, far), a Roll, a deep Rumble, a Crack, a Storm (a crack and a roll after it) or a rumble On the beat (it lands two or four beats after the strike, on the beat of the project tempo). Every thunder is built on the pitch of the chord the lightning moved to (a sine and its fifth under rolling noise), so it is always in the key. A stick click is lightning now: the panel flashes at the strike and glows again when the thunder arrives, and the later the thunder, the further off the strike. A routed note below C2 is a thunder clap at that pitch.

**A rhythm layer.** The Groove row lays drips on a grid that follows the project tempo: Eaves (the original three), Four (a kick of puddles, wood in the middle and glass as the hat, four on the floor), Off-beat, Broken, Triplet, Poly (three lanes of different lengths that drift across the bar), Sparse and Dense. Swing delays the off steps, Lock decides how exactly the drips keep time, and between the steps quiet ghost drips fall, more of them in heavier rain. Tuning picks the chord sets the lightning moves through (sevenths, major, pentatonic, whole tone, open, dorian, strange, low fifths) and Surface the material of the four rows of pads (rain, chimes, metal, wood, sub, music box, frozen, tins).

### 3.19 Biome (2026-11-17)

**Biome** is a small ecosystem that makes music by living. Press START and three kinds of life share the square: plants, grazers that eat them and sing the tune, and hunters that eat the grazers and keep the bass and the time. Every creature has a genome: a four-step melody (steps of the Scale, or rests), how often it sings (in beats of the project tempo), its octave and three genes of timbre. Two well-fed grazers breed, and every gene of the child comes from one parent or the other, then may mutate with the probability you set, so melodies are inherited, drift and die out. Plants (moss and fungus) hold a soft drone on a note of the scale and ring a bell when they bloom; what dies sows new plants. A heron holds a bass note, a drummer is a thump, and every hunt is a strike you can hear. Everything is in the key (the Root, moved by a fifth each year) and in the Scale, so it cannot clash, and at most ten notes ring at once. Nothing is scripted and it does not come round again.

**The hand.** The stick moves a hand over the world, and the Hand setting says what it does: FEED (food, and the creatures are drawn to it), SCARE (they run), SHELTER (a grazer under it cannot be hunted) or HERD (grazers follow it). The hand is a soft glow whose colour tells which. **The pads** call or plant a species where the hand is (or near the middle): the bottom row is a finch, then a heron, then moss; the top row holds the rare species, which open as you find things (the first hunt opens fungus, the first bloom a songbird, a world that came back from one or no grazers a drummer, a creature of the sixth generation an elder). A pad that is not open yet does nothing. L1 holds the world as it is (no births, deaths or ageing; the choir keeps singing). A stick click is a frost: the weaker half dies and the plants are cut back. A routed note, or a pulse at the Trig jack, drops in a grazer whose melody starts on that note; V/Oct moves the key.

**The year.** Spring sings often and a little brighter and breeds, summer is dense and full, autumn thins out and the hunters are keenest, winter is sparse, dark and long. The panel is washed in the season's colour: green, gold, orange, ice. Settings: Root, Climate (how much energy the world gets), Mutation, Year (two to twenty minutes), Space (the room), Hand, Scale (minor pentatonic, major pentatonic, Dorian, Lydian, Hirajoshi), Hunters (how many the world keeps, none to four) and Seed (OPEN is the world the app opened with; 1 to 99 starts the same world every time for that number, so a world can be shared by telling its number).

**On the screen** a note sung is a soft ripple, a hunt a rose one, a bloom a green one, a mutation a white glow on the child, and a thin line of the family's colour joins every creature to its parent. A grazer's body is its timbre (a bright one is spiky, a hollow one has every other spoke short), a hunter is a diamond, the ones singing glow. At the left is how the ecosystem is (a percentage and a word, THRIVING to FRAGILE: every role present and in proportion; it is a reading, not a score) and which species are open; the strip is that over the last three minutes, with a tick at the time of year. The world is kept: when you leave the app (and every half minute while it runs) it is written to `saves/biome/world.txt`, and the next time the app is opened the same creatures and plants are there, with their genes, energy and age, the season, the key, the discoveries and the counts. To start a new world, delete that file or change the Seed. A copy of the app keeps its own world. Worlds saved by the first version of Biome are not read: they start a new world. Details and the tests: `docs/BIOME.md`.

### 3.20 Tank, Gearbox and Terrain (2026-11-13)

Three more original instruments with the habits of the ones above (R1 or MENU for the menu, four dials that are the settings, the D-pad that picks, changes and resets them (3.22), a stick that pushes two settings, routed notes, a mixer channel, V/Oct, Trig and Level jacks, two modulation inputs).

**Tank** is a wave tank, and the picture is the water you hear. A sheet of water, 40 by 26 cells, obeys the wave equation; the edges and any walls reflect. A held pad is a wave maker at that pad's place, driving the water at that pad's pitch (minor pentatonic up from Root) as hard as you press, and a new press also drops a pebble. Two microphones a little apart listen to the surface, one for each speaker, so the tones arrive delayed by distance, coloured by the tank's own resonances and shadowed by walls. With L1 held, a pad builds or removes a wall over its part of the tank. The stick moves the microphones; a stick click stills the water and removes the walls. Routed notes are wave makers too, each at its own place. Settings: Root, Calm (how fast the water settles), Speed (how fast waves travel: the tank's own tuning), Mic X, Mic Y. The tank passes on little below its own lowest resonance, which is why Root starts at A3. It is the heaviest of these instruments on the processor.

**Gearbox** is rhythm from gears. START runs the motor, which turns the train one tooth per tick: a sixteenth note at the project tempo with Motor at 50%, half that at 0 and double at 100. Every gear in the train moves one tooth per tick, so a gear with 12 teeth comes round every 12 ticks and one with 16 every 16, and the groove is their patterns sliding against each other. Each tooth is a hit or a gap. The eight gears are eight voices: kick, snare, hat, open hat (top row of pads), tom, clave, bass, bell (third row). Tap a gear's pad to put it in the train or take it out. The pad under it is its brake: held, that gear stands still. L1 + the brake cuts that gear new (another number of teeth, another pattern). Slip makes a gear miss a tick now and then, which shifts it against the others for good; Wear files a tooth off or cuts one back in every so often. With both at zero the groove repeats exactly. Stick X pushes Motor, stick Y Slip; a stick click lines every gear up on its first tooth. Routed notes hit a gear by hand (eight neighbouring keys are the eight voices). It always starts with the same three gears: a 16-tooth kick, a 16-tooth snare and a 12-tooth hat. Settings: Root, Motor, Slip, Wear, Space.

**Terrain** is wave terrain synthesis. There is a landscape, and each voice runs round a loop on it once per cycle of its note; the height it passes over is the sound, so one lap of the loop is one cycle (the strip shows it). A small loop on a smooth slope is nearly a sine, a wide one crosses more ridges and is brighter, and the same loop somewhere else is another timbre. The land moves: four long ridges drift at different speeds (Drift; 0 stops them), so the same place does not sound the same a minute later. Pads are keys (six voices). With L1 held, a pad raises a hill at its place on the land, which wears away again; a stick click levels the hills. The stick flies the loop east-west and north-south. Settings: Root, Loop (its size), Drift, East, North.

### 3.21 Conductor and Duet (2026-11-13)

Two instruments that play with you. They have the habits of the ones above (R1 or MENU for the menu, four dials, a stick that pushes two settings, routed notes, a mixer channel, V/Oct, Trig and Level jacks, two modulation inputs).

**Conductor** is a small ensemble that follows your hands. Four sections play in a minor key on Root: a bass, strings, a lead line and a plucked pulse. They compose as they go: the chord changes bar by bar among six chords of the key, the lead walks the scale and lands on chord notes on the strong beats, the pulse runs up the chord. START begins the piece. The LEFT depth sensor is the dynamics: a hand close to it is loud, bright and busy, a hand far away soft and sparse; with no hand there the Dynamics setting is used. The RIGHT depth sensor is the beat: each time your hand comes down towards it counts as a beat, and the ensemble takes its tempo from the time between your beats (40 to 200 a minute); stop beating and after four seconds it returns to the project tempo. The picture is the last two bars as a score, with your two hands as the dots at its sides. Pads, top row: the four sections in and out. The next six: the six chords; press one and the ensemble goes there at the next bar. Then HOLD (a fermata: time stops and the notes hang while it is held) and HIT (everyone strikes the chord now). Bottom row: hold one to hear that section alone. A routed note or the Trig jack is a hit on that note. Without depth sensors it still works: the stick pushes Dynamics and Motion and the tempo is the project's. Settings: Root, Dynamics, Motion (how busy the lead and the pulse are), Space. The four sections are simple voices made here; it is not an orchestra.

**Duet** listens to a phrase and answers it. Play or sing into the audio input (or any app chosen as its source: L1 + a click of the stick steps through them), or play on the pads or the keys. Duet follows the pitch note by note and writes the phrase down in the top half of the picture: where each note began, how long it was, how loud. When you have been quiet for the Wait time it plays an answer with its own voice (bottom half), then listens again. Answer chooses what it says: ECHO (your phrase), THIRD (a third higher, staying in the natural minor key on Root), MIRROR (upside down from your first note), REVERSE (backwards), VARY (your rhythm and your first and last notes, the ones between moved a step in the key). Play while it is answering and it stops to listen. A click of the stick says the last answer again. Octave moves its voice against yours. Its limits: it follows one note at a time (a chord confuses it), between about 50 Hz and 1.5 kHz, up to 32 notes or 30 seconds a phrase, and it does not listen while it is answering, because through a microphone it would hear itself. Settings: Root, Answer, Wait, Octave, Tone, Space.

### 3.22 Picking, changing and resetting on the glass panels (2026-11-14, reworked 2026-11-15)

This is for the instruments of 3.16 to 3.21 and the three CV tools of 5.4 (Membrane, Murmur, Bent, Graft, Plate, Throat, Flock, Kepler, Strange, Monsoon, Biome, Tank, Gearbox, Terrain, Conductor, Duet, Gesture, Contour, Compare, Sweep). The Rove has no rotary controls, so these apps are played with what it has: the pads, the D-pad with SELECT in its middle, the stick, L1 and R1, and the touch screen. All nineteen work the same way, on the play screen and in the menu (R1):

- **Pick with the D-pad.** **Up / down** moves through every setting the app has, and wraps round; the picked setting is the lit card. The four cards are a window on the settings (the app's readings, such as LEVEL or IT HEARS, stay on the panel); the window moves only when the pick would leave it. The app opens on its main setting.
- **Change with the D-pad.** **Left / right** changes the picked setting by one step; hold it and it repeats. Nothing needs the menu: every setting of every app can be reached from the play screen.
- **Reset with SELECT.** **SELECT** (the D-pad's middle) puts the picked setting back to the value the app starts with. It resets only that one.
- **Touch is the same, on the card.** **Drag anywhere on a card**, up or right to raise, 120 px for the whole range; **tap a card once** to pick it (nothing moves under your finger, so the second tap of a double tap lands on the same card); **tap it twice** to put it back to its default. A card that is a reading does nothing. In the menu, tap a row to pick it and drag along its bar to set it; a tap on a row never resets it.
- **Presets.** Each of the nineteen has a small factory bank (eight to ten presets, twenty for Monsoon): **hold F2**, as in 1 (Presets). A preset sets the app's settings, nothing else: not the gears of Gearbox, the walls of Tank, the hills of Terrain, a recorded Gesture or the world of Biome. SAVE, INIT, RANDOM and MUTATE work on the same settings.
- **Stick, L1, stick click** are each app's own, as described under each app; they push settings away from where they are set and let them return, and never change what the D-pad has picked.

The hint line at the bottom of the screen says the same: `UP / DOWN PICK, LEFT / RIGHT CHANGE, SELECT DEFAULT, R1 MENU` (in the menu: `ROW`, `VALUE`, `PLAY VIEW`). A test (`glass_controls_audit`) walks every one of these apps with the D-pad alone, setting by setting, and fails if one cannot be reached, changed or reset, or if any text on these screens, the apps' sources, their panel files or these manual passages names a physical control the device does not have.

### 3.23 Cairn (2026-11-14)

A studio for beginners. It opens with a loop ready: tap **PLAY**. Five tabs along the top (**LOOP, SONG, MIX, SETUP, FILE**, R1 steps through them); PLAY, REC, UNDO, REDO and the tempo buttons are always on screen. **LOOP**: six tracks (BEAT, PERC, BASS, CHORD, LEAD, PLUCK), **IDEA** writes a new part in your key, tap squares to add or remove notes, **REC** then the keys plays notes in, snapped to the beat. **SONG**: **BUILD A SONG** turns the loop into intro, verse, chorus, break and outro with fills and a riser; tap a block to move, repeat, copy or delete it. **MIX**: faders and the SPACE, GRIT and SWEEP macros. **SETUP**: key, scale, feel, loop length. **FILE**: eight starters, four save slots, and **EXPORT** to a WAV in the card's `exports` folder. Notes are stored as degrees of the chosen scale, so a wrong note is impossible. Full description and what is not done: `docs/CAIRN.md`.

### 3.24 Runnel (2026-11-14)

A tracker. Eight tracks run down the screen as columns, each row is a sixteenth note, and a cell holds a note, an instrument slot, a volume and one effect command (slide, arpeggio, retrigger, chance, cut, delay, each explained in words under the grid). It opens on a song: tap **PLAY**. Five screens (tabs, or F1): **PATTERN** (the grid; F2 BLOCK, F3 COPY / CUT, F4 PASTE / MIX-IN, transpose, insert and delete row), **SONG** (the order of patterns, new and copied patterns, song or loop), **SOUND** (eight instrument slots a track: drums, bass, keys, lead, pluck), **MIX** (faders, meters, pan, mute, solo, room, master) and **FILE** (starter songs, five save slots, EXPORT WAV to the SD exports folder). The D-pad moves the cursor (left and right through the fields of a track, up and down through the rows), D-pad left and right (**-** and **+**) change the value under it, SELECT plays, L1 is SHIFT and turns the pads into a legend of commands (undo, redo, note off, clear, block, mute, solo and more). A pad plays a note; with **REC** armed it also writes it, at the cursor when stopped or at the playhead (snapped to the row) when playing. Everything works without touch. No sample playback; nothing heard by ear or run on the device. Full description: `docs/RUNNEL.md`.

### 3.25 Skyveil (2026-11-16)

A drone that behaves like the northern lights. It opens silent. Press any pad (or play a note, or press PLAY) and the sky comes up from a faint whisper over about six seconds; STOP, PLAY again or leaving the app fades it out. The bottom-left pad is the **Root** setting and the other pads climb a minor pentatonic above it; the drone glides to the new root over about two and a half seconds instead of jumping.

One setting runs the whole sky: **Activity**, from Kp 0 to 9 like the real index. At the bottom it is a calm arc (a steady sheet of sound, as bright as you like and as long as you like), above Kp 2 a band whose folds of light travel across the spectrum, from about Kp 5 rays that flare upward and flicker, at the top a corona that bursts outward across the stereo image. The pulsating patches fade areas of the sky in and out with periods of two to twenty seconds. **Night** plays a whole night by itself (quiet arc, growth, breakup, recovery, fade) in 1, 3, 10 or 30 minutes; **Seed** chooses which night, and the same seed is always the same night. **Hold** freezes it where it is.

Settings (D-pad up and down pick one, left and right change it, SELECT resets it): Activity, Drift (how fast the light travels), Pulse (the patches), Colour (green body, the purple lower edge, the red glow), Width, Sky (off, linked, mirror: whether the light's place in the sky is its place in the stereo image), Scale (eight, from open fifth to quarter tone), Root, Second (a second note of an interval), Night, Seed, Level, **Preset**. **Presets:** twenty factory skies, from a calm arc to a breakup storm, a glass hall, a sub-bass rumble and two whole nights. Press D-pad up once from Activity: the last row is **Preset**, D-pad left and right step through the twenty (the sound glides to each over about a second instead of jumping) and SELECT goes back to the first, the sky the app opens on. The panel shows the name, the number and a line about it, with a star when you have moved a setting since. They are also in the preset sheet (hold F2). They were told apart by measurement (centroid, brightness range, loudness, modulation, width, low-band balance); none was heard by ear. The table of all twenty is in `docs/SKYVEIL.md`. L1 with D-pad left and right moves Activity from anywhere. A stick click is a breakup. The left depth sensor adds activity, the right one tilts the sound brighter and a quick move towards it throws a ray. Jacks: `Skyveil: V/Oct`, `Skyveil: Trig`, `Skyveil: Level`, `Skyveil: Activity`, `Skyveil: Colour`, `Mixer: Skyveil Level`. R1 opens the menu.

The picture is the sound: each of the 32 curtains is one column of the sound, as bright as it is loud, with its purple edge, its red crown and the rays and patches as they sound. It has been measured in unit tests (stability, loudness, pulsation, the 3 Hz flicker, the story order, stereo, colour bands, no allocation) but not listened to and not run on the device. The aurora behind it, and what each form became in the sound, is in `docs/SKYVEIL.md`.

### 3.26 Weave (2026-11-16)

One grid, four depths. It opens with a small groove in the grid, stopped: tap **PLAY** and it is music. Six tracks (KICK, SNARE, HAT, BASS, CHORD, LEAD) share sixteen squares; **tap a square** to switch a step, **slide** across squares to paint, and every pitch is a note of the key, so nothing is wrong. **Hold** a square for about half a second and **SHAPE** opens for that step: its note, a ratchet of 1 to 4 hits, a chance, a condition (every Nth loop, first, not first) and a nudge. **RULES** stacks up to four transforms on a track (Euclid, reverse, mirror, shift, skip, mutate, density), each with an amount and a bypass; the steps you tapped are never changed, so taking a rule off puts the track back exactly. **WIRE** lets the depth sensors, the wheel, two jacks, an LFO or a track's own loudness move a value. Every track has its own length (1 to 32), so a track of 3 and a track of 5 drift and meet again after 15 steps. **SHARE** shows the whole pattern as a short code (`ABCD-EFGH-...`), loads one typed in, keeps eight slots, exports a WAV and has **SURPRISE ME** (a new pattern from a number; its code is 13 characters) and **MUTATE**. UNDO goes 32 steps back. Controls: the pads are the squares, D-pad up and down pick a row, left and right change it, SELECT or a double tap puts it back to its default, L1 plus left or right is a bigger step, R1 is the next layer. Jacks: `Weave: Mod A`, `Weave: Mod B` and `Mixer: Weave Level`. Not heard by ear and not run on hardware. Details: `docs/WEAVE.md`.

### 3.27 Constellation (2026-11-17)

A sky of three to seven stars. Every star is its own voice group with its own chord tones, its own pulse and its own brightness on the screen, so the music is a slow polyrhythm that never comes round the same way twice. A low *anchor* star holds the root, *chord* stars take the other chord tones at mid pitch, fast *sparkle* stars ring on top, and some stars are linked (they fire together, or answer half a pulse later). Under all of them a slow progression of four chords moves through your key, each star going to the nearest octave of its next chord tone, and every note is a note of the scale and a tone of the chord that is sounding.

It opens silent. Press PLAY (F3) or any pad and the sky comes up. The **bottom two pad rows** play the chords (scale degrees 1 to 8), the **top two rows** pluck stars 1 to 8 at once. Eight settings on the main screen: Sky (six: Trine, Kite, Lyre, Crane, Crown, Harbour), Key, Scale (eight), Mood (calm and close to adventurous: the progression, the register and the tension), Pulse (tempo and how far apart the stars' rates are), Density (how many stars play), Motion (how fast the chords change, or still), Tone. Press down from the eighth for three more: Spice (pure, sevenths, ninths, suspended), Sync (the device clock sets the tempo) and Level. D-pad up and down pick a row, left and right change it, SELECT resets it; L1 with D-pad left and right moves Mood from anywhere. The stick moves Mood and Pulse, the left depth sensor adds stars, the right one adds Mood. Twelve factory skies are in the preset sheet.

Its Notes cable on the patch map can send the stars' notes to another instrument. Jacks: `Constellation: Tension` (Mood), `Root note`, `Tone color`, `Voices` (Density), `Pulse rate`, `Motion`, `V/Oct`, `Trig`, `Level`, `Mixer: Constellation Level`; outputs `V/Oct Out` (follows the latest note any star played), `Gate Out`, `Trig Out`. Full description, measurements and what is not done: `docs/CONSTELLATION.md`.

### 3.28 Tidepool (2026-11-17)

A game that is really music-making. You look down on a pool. **Press a pad** and a little creature wakes where that pad sits; it plays a short pattern of notes, every one of them in the key and scale you chose, so there is no wrong note. The **stick is the current**: it pushes the creatures about the pool (half the stick, half the push; the heavy ones, bass and kick, move less). Two creatures that touch **sync** (their pulses lock and they play chord tones, louder and sweeter); if they stay together for a bar they **merge** into one richer creature, which can merge again into a chord of three or four notes. The pool opens silent; nothing plays until you press a pad, and nothing in it can be lost, scored or timed.

The levels open as you make music, and the soft **tide chart** under the pool shows them as six lights on a slow wave with what to try next: SHALLOWS (pluck, bell), REEF (pad, kick, hat; opens with a first merge), TIDE (a tide every eight bars, glass and chirp, and four predators that mute, raise, speed up or echo whatever they sit on; opens with two merges and eight synced bars), UNDERTOW (a bass line that answers the melody, patterns of different lengths; opens with a triad and two kinds of predator), OPEN SEA (the tide changes key and a conductor walks the pool through a chord progression; opens with eight bars of polymeter and two tides), DEEP SONG (the pool records sixteen bars and plays them back; opens with a seventh chord and sixteen conducted bars). The last line of the screen always says what to do next. **R1** calls a predator, **L1 + a pad** sends a creature to sleep, a **stick click** calms the whole pool. A creature that is awake keeps playing when you leave the app.

Settings (D-pad up and down pick one, left and right change it, SELECT resets it and a second SELECT puts every row back; L1 + left / right is the bigger step): Key, Scale (eight), Tempo, Mood (one macro for brightness, density and colour notes), Level (AUTO or any level that is open), Mode (LEVELS, or FREE PLAY which has everything open and counts nothing), Species (mixed or one of the eight) and Volume. How far you have got is saved with the app. Details, the exact unlock events and the SNAP key table: `docs/TIDEPOOL.md`. Simulator only: nothing here has been heard on a device.

### 3.29 Orrery (2026-11-17)

An orrery of rhythm. Up to six rings turn round a middle, each at a ratio of the main tempo (1:1, 3:4, 5:4, 7:4, 2:3 and seven more), and a hit sounds when a ring's hand passes a planet. Rings at different ratios slide against each other and come back exactly together at the least common multiple of their turns, so a ring of three crossing a bar of four meets it again every sixteen beats. It opens silent. **Press any pad** (each of the sixteen starts a different kick groove) or PLAY and ring 1 starts as a kick; after that the 16 pads are the 16 steps of the focused ring. **Stick left and right** pick the ring, **up and down** change what it plays, **R1** adds the next ring, **L1 + R1** drops it, **L1 + SELECT** keeps the music in one of four scenes.

**You control the beat.** On the screen the sixteen steps of the focused ring are big cells: tap one to toggle it, tap it again quickly for an accent, a ghost note (a quiet hit), then off; on the pads, L1 + pad does the same walk. **CLEAR RING**, **FILL** (the HITS row), **ROTATE** and any step edit can be taken back with **UNDO**. **HOLD** (one press of the stick, or the HOLD button) freezes everything that moves by itself. **MICRO** pushes a ring early or late by a few ticks, **HUMANIZE** (off) loosens the timing a little and the same way every time, **SWING** swings the odd steps. **Scenes A to D** keep the whole music; picking one while it plays brings it in on the next bar line. A bar counter with four beat pips shows where the "1" is. At EVOLVE 0, which is how it starts, it is fully deterministic and static: nothing changes unless you change it.

**EVOLVE** is the only thing that adds surprise, and it is gentle: only on the first beat of a bar (every eight bars at the bottom of the dial, every bar at the top), one ring, one small change (a hit shifts, appears or goes, an accent moves), never the key, the speed or the backbeat (kick on one, snare and clap on two and four), and a locked ring is never touched. UNDO takes the last change back. The seed repeats it; DRIFT leans it fuller or sparser; the left depth sensor pushes EVOLVE up while a hand is over it (not while held).

**Every ring can play something different**: ORRERY's own twelve sounds (kick, snare, clap, hat, shaker, tom, clave, conga, bell, bass, marimba, log drum; the tuned ones play the key's scale), the sixteen voices of any of the six **Analog Drums kits** (RHYTHM 78, COMPACT 6, DIGITAL 7, BOOM 8, PUNCH 9, RHYTHM 8K: the same sound as in that app, starting on the kit you left it on), an acid **bass**, a **mallet**, a **chord**, or **MIDI OUT**. Every ring can also send its notes as MIDI (a channel and, if you like, one fixed note, to the one port you choose) and out on the note bus.

Settings come on four pages of up to eight rows (up and down walk through all of them, left and right change, SELECT resets, a second SELECT resets the tone and feel rows; L1 + left / right is the second dial; the last row of a page, PAGE, turns to the next). PLAY: Preset (twenty factory rhythms, among them four drum machines: House, Boom Bap, Electro and Dub; then LAST SESSION; EMPTY is the blank orrery; a `*` marks a preset you have changed), Tempo, Evolve (second dial: drift), Scene, Ring, Sound (every instrument; second dial: jump to the next family), Hits. FEEL: Swing, Humanize, Micro, Chance, Ratio, Mix, Key. EDIT: Rotate, Clear Ring, Undo, Lock, Hold, Seed, Volume. OUT: MIDI Ch, MIDI Note, Note Out, MIDI Port, Sync. Jacks: `Orrery: Evolve`, `Orrery: Swing`, `Mixer: Orrery Level`; gate outputs `Orrery: Ring 1 Gate` to `Ring 6 Gate`; note outputs `Orrery Ring 1` to `6`. A running orrery keeps playing when you leave the app; it always opens empty and silent (what you had comes back as LAST SESSION). Details, the ratio table, the evolve rules and what was measured: `docs/ORRERY.md`. Simulator only: nothing here has been heard on a device.

### 3.30 Dexed, the DX7 editor (2026-11-17)

Dexed now has the whole DX7 on its screen, on a side-scrolling canvas of five panels: OPERATORS (all six at once), ENVELOPES (the big draggable envelope and the scaling), ALGORITHM (all 32 drawn, with a scope of the real output), LFO + PEG and VOICE (macros, operator switches). Turn the platter to move between panels (a quarter turn each; the settings are under the Dexed menu as "Pan: ..."), drag the slider along the bottom, drag the background, or press the D-pad left or right when the dial under it is at its end. It opens silent; tap **HEAR** (always top right) and the current voice plays a short chord. Every field of the voice is on a panel (`docs/WIDE_CANVAS.md`).

Colossus is on the same canvas, seven panels (PLAY, OSC, FILTER, F-ENV, A-ENV, TOUCH, GLOBAL), each showing both layers side by side with live graphs; all 95 controls are on a slider or a button. Hold a finger still on a slider for fine adjust, double tap to reset it, press R1 for the next panel. The Colossus menu has a **Layout** row (Wide or Classic) before the four pan rows; Classic is the old four-view picture (`docs/COLOSSUS.md` section 11).

Acid Lab is on the canvas too, eleven panels: a pattern panel and a sound panel for each bass, two drum grids, two panels of drum voices, MIX, FX and SONG. The transport and the tempo stay at the top of every panel. Same gestures as Colossus (hold for fine, double tap to reset, R1 for the next panel) and the same Layout row (`docs/ACID_LAB.md`).

Pomplemouse is on the canvas too, eleven panels: MODELS, one panel for each layer's voice, ARP, SEQ, two drum-lane panels, ECHO, SPACE, MASTER and SCENES. Same gestures and the same Layout row (`docs/POMPLEMOUSE.md`).

Dread is on the canvas too, fifteen panels: PERFORM, VOICE, CHAIN, OSC A, OSC B, TEXTURE, FILTER, DRIVE, ENVELOPES, LFO, two MATRIX panels, SPACE, VIZ and the PRESETS browser. The preset bar stays at the top; K1 click opens the browser from anywhere. Same gestures and the same Layout row (`docs/DREAD.md`).

Pedalboard is on the canvas too, seven panels, and it looks like a pedalboard. It opens on PEDAL: a row of the ten pedals joined by cables along the top (tap a pedal to work on it, drag one sideways to move it along the chain; empty ones show a +), and under it the pedal you are on as a stompbox in its family's colour, with its name printed on it, a dial for every control of its face (drag a dial up to turn it up, down to turn it down, with your finger well to the side it moves a quarter as fast; tap a switch to take it to its next position) and the footswitch at the bottom right (ON / BYPASS). Round the dials are < >, ON or BYPASS, the pedal's own extra switch and the lane, and under them MOVE < / MOVE >, SWAP, EDIT and CLEAR. BOARD shows the same ten pedals larger, five to a row, with their cables (they glow while sound goes through, grey when muted; two rails in PARALLEL): tap a pedal to open it, tap its footswitch to switch it on or off, drag one to another place; under it are SERIES / PARALLEL, the input, the lane split and balance, and the eight scenes. EDIT (every control with its expression source, rise or fall and the other end of the sweep), ADD (the pedal picker), SCENES, SETUP (levels, tempo, input, routing, output mode, meters) and TUNER are as before. The board's name, MUTE and TAP stay at the top. R1 is the next panel; the D-pad and stick do on each panel what they do on the old screen. A pedal with more than twelve controls shows the first twelve as dials and the rest on EDIT. Same Layout row (`docs/PEDALBOARD.md`).

**Exact values.** The small sliders on the operator rows (OUT, FINE and so on) are too short for a finger to land on one number out of a hundred. Drag as usual to get close, then **hold still for about half a second**: the slider goes FINE (the box above your finger says so) and from there your finger moves the value one step for every 6 pixels, in either direction. Lift to finish. Whatever you drag, the exact number is shown above your finger. On an app that uses the platter itself, the bottom bar has a **PLATTER** tile: tap it to make the platter pan the screens instead (`PANS VIEW`), tap again to give it back (`APP USES`). The bottom bar also scrolls with your finger: drag it, or flick it.

The bank sheet (tap the voice name) lists your banks and the 32 voices of the open one, with search (an on-screen keyboard) and favourites. Edits never touch a bank: **A EDIT / B ORIG** compares with the voice as loaded, **STORE** keeps it in **MY VOICES** (32 slots), **RECALL** drops the edit. **IMPORT** reads any `.syx` you drop in the app's `inbox/` folder (bulk or single dumps) and **EXPORT** writes standard DX7 SysEx into `export/`. The five macros (Bright, Bite, Attack, Tail, Motion) are on the encoders and the Controls pads; the middle of each is the voice as stored. The three **Factory ROVE Voices** banks are 96 original voices; no Yamaha voice data is bundled. See `docs/DEXED.md`.
### 3.31 Anemone, a new face and a temple bell (2026-11-17)

Anemone keeps its eight shapes, its menu and its play view, and gets a new picture and new touch controls in the style of Constellation, Tidepool and Orrery: black, soft glows, no hard edges. **Left**, the picked shape's orbit (trigger dots on the boundary that flare gold when a note fires, note dots on their rings, a slow teal ring when the bell is rung), eight shape tiles (a teal light on a running shape), RUN / STOP and STOP ALL. **Right**, the shape's controls on four pages of at most eight 48 px rows: RHYTHM (run, pattern, note dots, triggers, speed or clock, chance, tempo), NOTES (scale, root, octaves, transpose, lowest, highest, softest), VOICE (plays, voice, harmonics, timbre, decay, gate audio, temple bell) and SHAPE (trigger turn, dot fan, ring twist, direction, tempo sync, randomize, restart); the last row of every page, PAGE, turns to the next. **Touch:** a tap picks a row, then its left half steps it down and its right half up; RANDOMIZE, RESTART, TEMPLE BELL and PAGE act on the first tap; a tile picks a shape, RUN (or a tap on the orbit) starts or stops it, STOP ALL stops every shape and ends the bell. The dials, pads, D-pad and R1 work as before (the line under the rows names what the two dials turn); R1 opens the full menu and R1 again returns.

**The temple bell.** Anemone is silent when it opens, so the bell rings **once on the first thing you do after opening it** (a touch, a pad, a dial, a button), and again from the TEMPLE BELL row (F4 on the SNAP). It is a real synthesis, nothing sampled: nine inharmonic partials of a cast bell (a minor-third tierce, not a major one), each fading on its own clock from twelve seconds down to one, each a close pair of modes that beat slowly against each other, struck with a soft swell through a gentle low-pass, tuned to the root of the picked shape; it is finished after about eighteen seconds. STOP ALL, STOP SOUND and leaving end it. Its level was matched to Anemone's own voice by a test. Details, the numbers and the SNAP key table: `docs/ANEMONE.md`. Simulator only: nothing here has been heard on a device.

## 4. Effects

All effects tap another app's live audio via the shared bus (the **Source**
row) rather than generating their own signal.

| App | What it does |
|---|---|
| **Warps** | Warps clone: cross-modulates two live app outputs (carrier/modulator). |
| **Beads** | Beads (the module's own code, open-sourced Oct 2026): granular textures, "Beads as a delay", four recording media, and its wavetable synth when nothing is patched. In L / In R pick sources (one = mono, twice the buffer); the pads are SEED (tap, or hold 1.5 s to free-run). |
| **SYLPH** | A singing synthesizer with a voice of its own (no recordings): the pads play notes or pick a syllable (F2 changes layer), a MIDI keyboard and other apps' notes sing too, and the Phrase dial makes it sing a line by itself in time with the clock. Voice, Gender, Breath, Tension, vibrato, Glide, Choir and Snap shape the sound; Mode Lyric sings the phrase's words at your pitches. See docs/SYLPH.md. |

| **Emcee** | A rap-flow generator: pick one of 16 flow styles (STYLE page or the pads), and it makes the rhythm of syllables, locked to the project clock. It babbles them in a vocal-tract voice (not words), and sends Trig, Accent, Gate, Breath, Phrase, Phrase End, Bar, Env, Pitch and Ad-lib out as signals plus notes. MUTATE (K1) re-rolls some syllables, REGEN (stick click) draws a new seed, R1 changes page. Hold F2 for presets. |
| **Acid Lab** | A groovebox: two acid bass synths (squealing ladder filter, accent, slide, tie), a 12-voice synthesised drum machine with two kits, 8 x 8 patterns per part, a song of up to 64 sections, a mixer with delay and drive sends, a kick-keyed compressor and a limiter. Tabs BASS 1, BASS 2, DRUMS, MIX, FX, SONG; pads play notes (L1 + pad = accent), K1 turns the step cursor and a K1 press plays, K2 edits, R1 changes tab, the stick click toggles REC. 110 factory sessions (hold F2 or tap PRESETS). Plays Bass 1 / Bass 2 / Drums sends notes to other instruments. See docs/ACID_LAB.md. |
| **Dread** | An experimental synthesizer for enormous cinematic sounds: stacked oscillator banks of up to 16 unison voices (saw, pulse, a bank of generated wavetables, FM), a sub, noise colours, a formant choir and a struck-metal resonator, a ladder filter with a second formant or comb filter, drive, fold, bit-crush and a sub-harmonic Impact, three envelopes up to two minutes long, two LFOs and a slow random Evolve, a 12-route modulation matrix and five macros (MASS, DARK, MOTION, HEAT, DEPTH), a big hall, a shimmering Abyss, a tempo-synced multitap delay, an ensemble, a spectral freeze and a limiter. Six play modes: poly, mono, legato, drone (latched), arp and hit. Made for the 5 inch touch screen: big tiles, at most eight per card. Six tabs (PLAY, SOUND, TONE, MOVE, SPACE, VIZ), each split into cards by a row of chips; a preset bar on every page (previous, the name in big type, a star for favourites, next); tap a tile to select it and edit it with the big strip, the - and + buttons (COARSE or FINE) or by dragging it, double tap to reset. PLAY opens with five big macro faders (MASS, DARK, MOTION, HEAT, DEPTH), mode and arpeggiator switches and the visualiser; the full-screen neon visualiser (spectrum, scope, phase, spiral, particles) is the only colour. Tap the preset name or press K1 for the preset browser: category chips, a big scrolling list (a tap loads and plays), favourites, RANDOM and INIT. Pads play the scale, a MIDI keyboard and other apps' notes play it too, the stick and hands are mod sources. K1 turns the page, L1+K1 steps presets, K1 click opens the browser, K2 edits (press resets), R1 next card, stick click opens or leaves the visualiser. The 285 factory presets are in the browser. See docs/DREAD.md. |
| **Circuits** | A synth workshop where every part is real and wears. A patch is made of blocks (101 kinds: oscillators, filters, a lamp-and-cell gate, amplifiers, envelopes, LFOs, mixers, five drum voices, a clock, an eight-step sequencer, logic and random voltages, bucket-brigade delay, chorus and flanger, spring reverb, tape echo, a string ensemble, a frequency shifter and an optical compressor, and the catalogue's second tier: more oscillators and noise, drums, filters, shapers, tube and transformer stages, a rotary cabinet, a vibrato, clock dividers, a sequential switch, a ribbon, a pressure pad and a touch plate); every block is a small circuit whose parts are drawn from the unit's SERIAL, worn by AGE, moved by TEMP and warmed up over minutes. Six pages. **PATCH**: the blocks as cards along the signal with their jacks and cables (audio solid, control dashed, gate dotted, the faint ones are normalled from KEYS); tap a block, then one of its jack buttons, then the block that feeds it (the jack again unplugs it); ADD opens the sheet of blocks, DELETE asks first, VIEW or a drag pans, the arrows at the bottom pick one of thirty-nine starter collections (in DRUM KIT, RHYTHM BOX and SEQUENCE hold a key: the clock runs while it is held; in HAND WAVE the role controls Detune and Depth are the two hands, so point HAND L and HAND R at them on the ASSIGN sheet). **BLOCK**: one block's dials and its parts sorted by how much of its error each causes. **PLAY**: pads, level and the eight role controls a collection wires to its dials (ASSIGN targets). **ENV**: AGE, TEMP, WARM-UP, SERIAL, CHAOS, QUALITY (HIGH by default), COLD START, SERVICE (trim), a wear map of the patch and a scope of the first oscillator's pitch drift. **WEAR**: any one part's own wear, NEW, REPLACE, REDRAW, back to AGE. **BENCH**: build a board from resistors, capacitors, diodes, transistors, OTAs and op-amps shown as a drawn schematic (tap a symbol, drag to pan; LIST shows the same parts as rows; FIELD picks a pin, the value, a pot's position or the part's own wear, - / + change it; NAME names the board), watch it on the bench's scope, and WRAP it into a block of the patch. Keys: K1 page, D-pad selection, K2 value (click: reset, or the next field on BENCH), L1 fine, R1 COLD START, L1+R1 SERVICE; on BENCH R1 opens the parts tray and adds, L1+R1 wraps, a K1 click deletes (twice), L1 with a K2 click names. On the schematic a finger on the part you have already chosen holds it, and dragging moves it to another row (only the picture moves). **DRAMA** on the ENV page is off at install: switch it on and worn parts fail audibly (a squeal, a hum, a drifting pitch, a thermal runaway); SAFE RESET, or L1+R1+K2, fixes them. Patches are saved as files in the presets sheet and come in Fresh, Aged and Climate variants. Not there yet: a FAIL button for one part, and no sound has been heard by ear or run on the device (`docs/CIRCUITS.md`). |

| **Colossus** | A model of the 1977 dual-layer, ribbon-controlled analog polysynth: 8 voices, two independent layers (oscillator with pulse width modulation, sub and noise, ring modulator, high-pass and low-pass filters, two multi-stage envelopes, delayed sine LFO), per-key pressure to level, brightness and pitch, a draggable ribbon along the foot for pitch glissando or filter sweeps, stereo ensemble, layer / split / balance, eight one-button voices and 134 original presets. Pads (KEYS layer) or any MIDI keyboard play it; stick, hands and wheel are its own bend, brilliance and vibrato, so ASSIGN is not offered. Details and honest limits: `docs/COLOSSUS.md`. |
| **Pomplemouse** | One sunset-coloured French-touch rack: twelve voice models (ladder mono, chorus poly, pad poly, screamer, cube bass, duo, analog keys, vocoder / formant voice, pocket FM-string-drum, two drum machines, piano), two at once as a stack or a keyboard split, a shared arpeggiator (six modes, sample-exact), a 16-step pattern sequencer with accent, slide, tie, ratchet and eight drum lanes, tape echo with a live reel, chorus / flanger / phaser, reverb, a kick-keyed or clocked pump, a master sweep, a limiter, eight morphing scenes, 150 original presets, and mod outputs (gate, pitch, envelope, pump, step). Pads or a MIDI keyboard play it; the voice input feeds the vocoder. Stick, shoulders and pads are its own gestures, so ASSIGN is not offered. Details and honest limits: `docs/POMPLEMOUSE.md`. |
| **Clouds** | Clouds granular processor (ported DSP). |
| **Nautilus** | Qu-Bit Nautilus-inspired 8-line codependent stereo delay network. |
| **Umbra** | A 24-algorithm glitch/texture multi-effect. |
| **Magnito** | Magnetic-tape saturation/hysteresis processor. |
| **Prism** | Multi-effect in the spirit of Hologram Microcosm. |
| **Singularity** | Four original, deliberately alien-sounding processes (not modeled on any real pedal). |
| **Rainmaker** | Intellijel/Cylonix Rainmaker-inspired 16-tap pitched rhythmic delay. |
| **Natural Gate** | Dual-channel zero-bleed low-pass gate. |
| **Tonestack** | Guitar amp-sim / effects-chain processor. |
| **Vector Filter** | 3D "vector" filter interface — drag a projected cube face: X = cutoff (log, 40–16kHz), Y = resonance, Z-strip = drive. Low/band/high-pass share one control surface. R1 opens a plain seven-row list (source, cutoff, resonance, drive, wet, type, on/bypass). |
| **Mosaic** | Four effects in series (filters, delay, repeat, reverse, crush, drive, gate, ring, pitch, reverb), each switched and shaped by its own 16-step pattern. Pads = the focused slot's steps; hold one and press D-pad left / right to lock its Amount. |
| **Streams** | Streams dual dynamics gate: per channel an envelope, vactrol, follower, compressor, filter controller or Lorenz generator turning an excite signal into gain. Pick each channel's **Audio** and **Excite** source in the menu (with no excite source the pads are the gate). | Gain and filter-frequency control voltages of both channels patch to any mod input. The module's analogue VCA is a digital one here. |
| **Squeeze** | Compressor with soft knee, makeup and parallel mix; pick another app as Sidechain to duck under it. |
| **Airwindows** | Chris Johnson's whole effect library — about 520 real plugins running their own code. Pick a **Source**, a Category (Airwindows' own grouping: Reverb, Tape, Consoles, Dynamics, Dithers...) and step through the Effect. Every plugin's parameters, units and value text come from the plugin itself. Pads and the stick/hands play the first parameters. |
| **Fracture / Ghosts / Tape Machine / Portal** | Collection-engine effects — see §7. |

### 4.1 Neural Amp: guitar amps, neural captures, cabinets

A guitar rig for the audio-in: **input trim, noise gate, boost, amp, cabinet, delay, reverb, tuner**, three scenes (A, B, C)
and saved rigs. With nothing on the audio-in (Input = Auto) it stays silent; set Input to *Test guitar* to hear a built-in
plucked-string riff, so every dial can be heard without a guitar.

- **Amp.** Four built-in physical models (no brand names; they are tube-stage waveshapers with a voiced tone stack and a
  power amp with sag): *Clean Twin*, *British Crunch*, *Modern High-Gain*, *Bass Drive*. Gain, Bass, Mid, Treble,
  Presence, Master and Sag really act on the model. Oversampling 1x/2x/4x removes the aliasing a distorted amp makes.
  The fifth choice, *Neural Model*, runs a capture from the card: Neural Amp Modeler `.nam` files (WaveNet and LSTM) and
  AIDA-X / RTNeural `.json` models (dense, LSTM, GRU layers). Put them in `nam/` on the card (sub-folders are fine;
  `amp/models/` is read too) and pick them in the **LIBRARY** tab, which lists them with search, filters, favourites,
  recents and the share of the real-time budget each one needs (see [NAM_LIBRARY.md](NAM_LIBRARY.md)). Captures are
  third-party recordings with their own licences and are not supplied; two tiny test models ship with the app. For a capture, **Gain** drives the model (-12..+12 dB), **Master** is the output
  trim. **Tone Stack** places Bass, Mid, Treble and Presence: *In amp* (inside a built-in amp; after the model for a
  capture), *Before amp* or *After amp*. **Match** brings captures that state their loudness to a common level. Models trained at another sample
  rate are resampled automatically. Unsupported model types (slimmable, ConvNet, FiLM, multi-input) are refused with
  a message, never faked.
- **Cabinet.** Partitioned FFT convolution of two impulse responses, microphone A and B, crossfaded by **Mic A-B**, then
  Low Cut and High Cut. Five built-in cabinets are synthesised filter models (not measurements); *User IR* uses `.wav`
  files from `amp/irs/` (any rate, first channel, up to 1 second at 48 kHz). IR B "Same as A" makes it a single IR.
- **Effects.** Ping-pong delay (20 ms to 1 s, feedback, tone, mix) and a feedback-delay-network reverb (decay, damping,
  pre-delay, mix). Both ring out when switched off.
- **Scenes and rigs.** Pads 1-3 switch scenes; a scene holds every setting up to Output Level, and crossfades without
  clicks. **RIG** lists the factory and saved rigs; *Save Rig* (or L1 + SELECT on the Rig control) writes
  `amp/rigs/<name>.json` with the three scenes and the model and IR file names.
- **Controls.** Pads: 1-3 scenes, 4 bypass, 5-8 views (Amp, Cab, FX, Chain), 9 boost, 10 gate, 11 delay, 12 reverb,
  13/14 previous/next rig, 15 tuner, 16 cabinet. D-pad up / down moves between controls, D-pad left / right
  turns the focused one, L1 + SELECT resets it, SELECT changes view, R1 opens the full settings list. On
  the touch screen drag a dial up or down, tap a switch, tap the left or right of a picker.
- **Tuner view.** Mutes the output (switchable) and shows note, cents and Hz (reference 430 to 450 Hz).
- **MIDI / patching.** Every continuous dial has a ModBus input named "Neural Amp: <dial>" (MIDI Learn maps any CC),
  every switch a gate input, and Scene A/B/C gates select scenes. The rig's output is a bus source ("Neural Amp") with a
  mixer fader.
- **Performance.** The meter in the footer is the share of the audio budget the whole rig uses; the Chain view also
  shows the neural model alone. Inference never allocates or locks on the audio thread. Weights are float32.

### 4.2 Pedalboard: guitar pedals, ten slots

Open **Pedalboard** from the Effects row. It is a board of ten slots with 36 pedals to put in them: drive and fuzz,
compressors, chorus / flanger / phaser / tremolo / vibe / rotary / ring mod, bucket-brigade, tape, digital, reverse and
micro-looper echoes, spring / plate / shimmer / wash reverbs, octaver / whammy / harmonizer / granular, wah and
envelope filter, and two lo-fi degraders. It plays the built-in demo pluck until you pick a live input (Setup, or the
rig's Source row). The board is stereo: a mono input feeds both channels and the pedals that have a stereo character spread it. It goes to the mixer as a stereo pair (the Mixer and its dry send carry left and right) and to cables as "Pedalboard" (the mono sum), "Pedalboard: Left" and "Pedalboard: Right".

**Board.** Each tile is a pedal in its own colours. Tap the footswitch strip at the bottom of a tile to bypass it, tap the
tile to open it, drag it onto another tile to reorder the chain. An empty tile opens the pedal browser. SERIES runs the
chain in order; PARALLEL splits it into lanes A and B (tap the A / B chip on a tile) with a balance slider.
**Pedal.** Dials turn by dragging up and down; switches tap through their positions. The big switch bypasses; pedals with
a second switch (TAP, HOLD, FREEZE, INFINITE, BRAKE, PERFORM, RUNAWAY) have it on the left. **EDIT** shows every control,
including the hidden dials and dip switches that are not on the face, and for each one a mapping: SOURCE (OFF, EXP 1-4,
RAMP), DIRECTION (rise or fall) and the OTHER END position it travels to. RAMP is a per-pedal sweep that starts when you
engage the pedal and lasts 0.3 s to 120 s (or eight beats of the tapped tempo), once or bouncing. EXP 1 and EXP 2 are the
left and right depth sensors; EXP 1-4 are also mod inputs ("Pedalboard: Exp 1" ... "Exp 4").
**Scenes.** Eight scenes hold the whole board. RECALL loads one, SAVE stores the board into one (saved in
`saves/pedalboard/scenes.json`; the board you leave is restored next time). The mod input "Pedalboard: Scene" (0..1 in eight
steps) switches scenes. MIDI program change does not reach apps in this build.
**Tuner and tap.** The tuner reads the board input before any pedal. TAP sets the tempo that synced delays, tremolos and
RAMP follow. **Hardware:** the D-pad, SELECT and L1 do everything (Board: D-pad cursor, SELECT opens the pedal; Pedal:
D-pad up / down picks a control, D-pad left / right changes the value, L1 + SELECT bypasses; R1 is Edit / next view). Pads 1-10 are the ten
footswitches, 11 tap, 12 tuner, 13 and 14 scene down / up, 15 mute, 16 series / parallel.
**Boards.** BOARDS (or a tap on the board name) opens the preset sheet: 200 factory boards by category, and yours.
**MINE** is always on screen and lists only the boards you saved, newest first, with a count ("3 boards"); the sheet
opens on it when you have boards and the current one is yours. SAVE stores the chain on the panel as a new board
(the same name in the same category replaces it). RENAME and DELETE appear when one of your boards is highlighted, and
DELETE asks twice. A board this build cannot read stays in the list, greyed, with the reason, and is never dropped.
On the hardware: D-pad up / down a row, left / right a page, L1 + left / right the chip, SELECT loads, L1 + SELECT or R1
closes; pads 1-4 are ALL, MINE, FAV, RECENT.

**Stereo (Setup).** OUTPUT picks MONO (one channel, the old behaviour), STEREO, or PING/SPREAD (every delay ping-pongs and a
decorrelator widens whatever is still mono). WIDTH goes from mono (0) through as played (100%) to double side (200%); BALANCE
trims the far channel. With PARALLEL, MIX LANES sends both lanes to both channels and A>L B>R sends lane A left and lane B
right. The top bar shows left and right output meters and a STEREO / MONO / PHASE! tag. Mod inputs: "Pedalboard: Width" and
"Pedalboard: Balance" (added to the dials). Scenes save all of this; older scenes load as STEREO at 100% width.

| Control | Range | What it does |
|---|---|---|
| OUTPUT | MONO / STEREO / PING/SPREAD | MONO sums to one channel and runs one copy of each pedal; STEREO runs a left and a right copy of every pedal downstream of a stereo pedal; PING/SPREAD adds ping-pong in all delays and a mid-to-side decorrelator |
| WIDTH | 0% to 200% | side signal gain; 0 is mono, 100% as played |
| BALANCE | L 100 to R 100 | lowers the far channel; centre leaves both at full level |
| LANE BAL | A 100 to B 100 | the parallel lanes' equal-power balance |
| MIX LANES / A>L B>R | - | both lanes to both channels, or lane A left and lane B right |

What the right channel does, per pedal (hidden controls are on the Edit screen):

| Pedal | Left / right difference |
|---|---|
| Chorale, Warble Vinyl, Jet Flanger | LFO a half or quarter cycle apart |
| Phase Four, Swirl Vibe | LFO half a cycle apart and the phase-shifted signal mixed in upside down on the right (chorus) |
| Pulse Trem | dip AUTO-PAN: the right wave runs upside down, an auto-panner |
| Whirl Rotary | two microphones 90 degrees apart |
| Bucket / Interval / Tape / Clean / Reverse Echo, Echo Collector | hidden R TIME (0.25x to 1.5x of the left time, default 0.75x) or dip PING-PONG (equal times, the right line half a delay late) |
| Spring Tank, Plate Hall, Slow Wash, Shimmer Cloud | decorrelated tanks (other lengths, diffusers, modulation); Shimmer's right shifter is 12 cents sharp |
| Dual Space | decorrelated reverb tanks plus R TIME / PING-PONG on the delay |
| Interval Harmony | hidden STEREO (default 100%): voice 1 hard left, voice 2 hard right, dry centred |
| Grain Cloud | different grains each side |
| All other pedals | identical on both sides (processed once per side with the same controls once the signal is stereo) |

Every pedal has a "ramp time" control as well as the controls listed (the last column counts it). Hidden controls are
marked in the Edit screen. Controls shown in the face column are on the pedal; switches list their positions.


#### DRIVE

| Pedal | Face controls | Hidden (Edit) | Second switch | Controls |
|---|---|---|---|---|
| Amber Drive | DRIVE (0% to 100%); TONE (0% to 100%); LEVEL (0% to 100%); VOICING (CLASSIC / ASYM / LED) | MID HUMP (500 Hz to 1.0 kHz); BASS CUT (OFF / ON); BRIGHT (OFF / ON) | - | 8 |
| Gilded Boost | GAIN (0% to 100%); TREBLE (0% to 100%); OUTPUT (0% to 100%) | 18V RAIL (OFF / ON); SI DIODES (OFF / ON); BASS (0% to 100%) | - | 7 |
| Rodent Dist | DISTORTION (0% to 100%); FILTER (0% to 100%); VOLUME (0% to 100%); CLIPPING (SILICON / LED / NONE) | OP-AMP (LM308 / OP07 / TL072); BASS BOOST (OFF / ON); SLEW (0% to 100%) | - | 8 |
| Orange Dist | DIST (0% to 100%); TONE (0% to 100%); LEVEL (0% to 100%) | CLIPPING (1N4148 / LED / ASYM); BOOST STAGE (OFF / ON) | - | 6 |
| Mud Fuzz | SUSTAIN (0% to 100%); TONE (0% to 100%); VOLUME (0% to 100%); VOICING (VINTAGE / RAMS / MODERN) | SCOOP (0% to 100%); GATE (OFF / ON) | - | 7 |
| Wall Fuzz | SUSTAIN (0% to 100%); TONE (0% to 100%); VOLUME (0% to 100%) | MIDS (0% to 100%); GATE (-72.0 dB to -36.0 dB); GATE ON (OFF / ON) | - | 7 |
| Round Fuzz | FUZZ (0% to 100%); LEVEL (0% to 100%); TRANSISTORS (GERMANIUM / SILICON) | BIAS (0% to 100%); GUITAR VOL (0% to 100%); TEMP (0% to 100%) | - | 7 |
| Void Fuzz | VOLUME (0% to 100%); FUZZ (0% to 100%); TONE (0% to 100%); CHARACTER (FUZZ / OCTAVE / GATED) | GATE (-66.0 dB to -30.0 dB); STARVE (OFF / ON); SPUTTER (0% to 100%) | - | 8 |

#### DYNAMICS

| Pedal | Face controls | Hidden (Edit) | Second switch | Controls |
|---|---|---|---|---|
| Squeeze Comp | OUTPUT (0% to 100%); SENSITIVITY (0% to 100%); ATTACK (FAST / SLOW) | BLEND (0% to 100%); TREBLE LIFT (OFF / ON); RATIO (2.0:1 to 12.0:1) | - | 7 |
| Opto Leveler | PEAK REDUCTION (0% to 100%); GAIN (0% to 100%); MODE (COMPRESS / LIMIT) | TUBE COLOUR (OFF / ON); HF EMPHASIS (0% to 100%) | - | 6 |

#### MODULATION

| Pedal | Face controls | Hidden (Edit) | Second switch | Controls |
|---|---|---|---|---|
| Chorale | RATE (0 Hz to 8 Hz); DEPTH (0% to 100%); OUTPUT (CHORUS / VIBRATO) | DELAY (3.0 ms to 12.0 ms); DUAL TAP (OFF / ON); AGE (0% to 100%); TONE (0% to 100%) | - | 8 |
| Warble Vinyl | VOLUME (-12.0 dB to 12.0 dB); MIX (0% to 100%); RPM (0 Hz to 14 Hz); DEPTH (0% to 100%); WARP (0% to 100%); TAP DIV (x1 / x2 / x4); WAVE L (SINE / TRI / SQUARE); WAVE R (SQUARE / TRI / SINE); RAMP (0.3 s to 120 s) | LO-FI (OFF / ON); DIV 3-6-8 (OFF / ON); CENTRE (2.0 ms to 14.0 ms); AGE (0% to 100%) | TAP | 13 |
| Jet Flanger | RATE (0 Hz to 8 Hz); WIDTH (0% to 100%); MANUAL (0% to 100%); REGEN (0% to 100%); REGEN POLARITY (POSITIVE / NEGATIVE) | FILTER MATRIX (OFF / ON); AGE (0% to 100%); MIX (0% to 100%) | - | 9 |
| Phase Four | SPEED (0 Hz to 8 Hz); INTENSITY (SCRIPT / BLOCK) | DEPTH (0% to 100%); CENTRE (200 Hz to 2.0 kHz); STAGES (2 / 4 / 6 / 8); FEEDBACK (0% to 100%) | - | 7 |
| Pulse Trem | RATE (0 Hz to 16 Hz); DEPTH (0% to 100%); VOLUME (-12.0 dB to 12.0 dB); TYPE (OPTO / BIAS / HARMONIC); WAVE (SINE / TRI / SQUARE) | TAP DIV (1/4 / 1/8 / 1/8T / 1/16); SYMMETRY (0% to 100%); LAG (0% to 100%); AUTO-PAN (OFF / ON) | TAP | 10 |
| Swirl Vibe | SPEED (0 Hz to 9 Hz); INTENSITY (0% to 100%); MODE (CHORUS / VIBRATO); VOLUME (-12.0 dB to 12.0 dB) | BULB LAG (0% to 100%); DRIVE (0% to 100%) | - | 7 |
| Whirl Rotary | SPEED (STOP / SLOW / FAST); ACCEL (0.3 s to 6.0 s); DRIVE (0% to 100%); BALANCE (0% to 100%); DISTANCE (0% to 100%); MIX (0% to 100%) | CROSSOVER (400 Hz to 1.6 kHz); HORN RADIUS (0% to 100%) | BRAKE | 9 |
| Ring Core | FREQ (20 Hz to 4.0 kHz); MIX (0% to 100%); DRIVE (0% to 100%); LFO RATE (0 Hz to 20 Hz); LFO AMT (0% to 100%); WAVE (SINE / TRI / SQUARE); RANGE (LOW / MID / HIGH) | ENV TO FREQ (0% to 100%); FOLLOW MIX (OFF / ON) | - | 10 |

#### DELAY

| Pedal | Face controls | Hidden (Edit) | Second switch | Controls |
|---|---|---|---|---|
| Bucket Echo | BLEND (0% to 100%); FEEDBACK (0% to 100%); DELAY (40 ms to 550 ms); RATE (0 Hz to 8 Hz); DEPTH (0% to 100%); LEVEL (-12.0 dB to 12.0 dB); MODE (ECHO / CHORUS / VIBRATO) | SYNC (FREE / 1/4 / DOT 1/8 / 1/8); AGE (0% to 100%); R TIME (0.25x to 1.50x); PING-PONG (OFF / ON) | TAP | 12 |
| Interval Echo | INT 1 (-12 st to 12 st); INT 2 (-12 st to 12 st); MIX (0% to 100%); LPF (900 Hz to 12.0 kHz); REGEN (0% to 100%); GLIDE (0 s to 2 s); TIME (60 ms to 600 ms); WAVE (TRI / SINE / SQUARE); SMOOTH (CLEAN / RANDOM / GLITCH); RAMP (0.3 s to 120 s) | MODULATION (OFF / ON); STEP (OFF / ON); AGE (0% to 100%); SYNC (FREE / 1/4 / DOT 1/8 / 1/8); R TIME (0.25x to 1.50x); PING-PONG (OFF / ON) | RUNAWAY | 16 |
| Tape Echo | TIME (70 ms to 380 ms); REPEATS (0% to 100%); ECHO (0% to 100%); BASS (0% to 100%); TREBLE (0% to 100%); WOW (0% to 100%); FLUTTER (0% to 100%); SATURATE (0% to 100%); HEADS (H1 / H2 / H3 / H1+2 / H2+3 / H1+3 / ALL) | AGE (0% to 100%); DROPOUT (0% to 100%); SYNC (FREE / 1/4 / DOT 1/8 / 1/8); R TIME (0.25x to 1.50x); PING-PONG (OFF / ON) | TAP | 15 |
| Clean Delay | E.LEVEL (0% to 100%); F.BACK (0% to 100%); TIME (0% to 100%); RANGE (12-50 ms / 50-200 ms / 200-800 ms) | TONE (0% to 100%); MOD (0% to 100%); SYNC (FREE / 1/4 / DOT 1/8 / 1/8); HOLD LATCH (OFF / ON); R TIME (0.25x to 1.50x); PING-PONG (OFF / ON) | HOLD | 11 |
| Reverse Echo | TIME (120 ms to 1500 ms); FEEDBACK (0% to 100%); MIX (0% to 100%); TONE (0% to 100%); MODE (REVERSE / FORWARD / BOTH) | SMEAR (0% to 100%); SYNC (FREE / 1/4 / DOT 1/8 / 1/8); R TIME (0.25x to 1.50x); PING-PONG (OFF / ON) | TAP | 10 |
| Echo Collector | TIME (60 ms to 1200 ms); REPEATS (0% to 100%); MIX (0% to 100%); SCAN (0.0 s to 10.0 s); SPREAD (0% to 100%); DROPOUT (0% to 100%); FILTER (0% to 100%); SMEAR (0% to 100%); MEMORY (ECHO / SCAN / OVERDUB); RAMP (0.3 s to 120 s) | MANUAL SCAN (OFF / ON); COLLECT (OFF / ON); WORN (0% to 100%); SYNC (FREE / 1/4 / DOT 1/8 / 1/8); R TIME (0.25x to 1.50x); PING-PONG (OFF / ON) | FREEZE | 16 |

#### REVERB

| Pedal | Face controls | Hidden (Edit) | Second switch | Controls |
|---|---|---|---|---|
| Spring Tank | DWELL (0% to 100%); TONE (0% to 100%); MIX (0% to 100%); DECAY (0% to 100%); TANK (SHORT / MEDIUM / LONG) | DRIP (0% to 100%); BOING (OFF / ON) | - | 8 |
| Plate Hall | DECAY (0 s to 14 s); SIZE (0% to 100%); DAMP (1.5 kHz to 14.0 kHz); PRE-DELAY (0 ms to 200 ms); MIX (0% to 100%); ROOM (PLATE / ROOM / HALL) | MOD (0% to 100%) | - | 8 |
| Shimmer Cloud | DECAY (0 s to 20 s); SHIMMER (0% to 100%); TONE (1.5 kHz to 14.0 kHz); MIX (0% to 100%); INTERVAL (OCTAVE / FIFTH / OCT DOWN / OCT+FIFTH); SIZE (0% to 100%) | PRE-DELAY (0 ms to 150 ms); MOD (0% to 100%) | FREEZE | 9 |
| Slow Wash | DECAY (1 s to 30 s); MIX (0% to 100%); TONE (0% to 100%); SIZE (0% to 100%); MODE (DREAM / RISE / SWELL); BLOOM (0.2 s to 4.0 s) | SMEAR (0% to 100%); DUCK (OFF / ON) | INFINITE | 9 |
| Dual Space | MIX (0% to 100%); TIME (20 ms to 1500 ms); REVERB (0% to 100%); REPEATS (0% to 100%); ORDER (DLY>REV / REV>DLY / PARALLEL) | DAMP (1.5 kHz to 12.0 kHz); REVERB ONLY (OFF / ON); SYNC (FREE / 1/4 / DOT 1/8 / 1/8); R TIME (0.25x to 1.50x); PING-PONG (OFF / ON) | - | 11 |

#### PITCH

| Pedal | Face controls | Hidden (Edit) | Second switch | Controls |
|---|---|---|---|---|
| Sub Octaver | DRY (0% to 100%); OCT -1 (0% to 100%); OCT -2 (0% to 100%); OCT +1 (0% to 100%); TONE (0% to 100%) | SENS (0% to 100%); SMOOTH SUB (OFF / ON) | - | 8 |
| Pitch Bender | POSITION (0% to 100%); MIX (0% to 100%); GLIDE (0 s to 0 s); SHIFT (OCT UP / 2 OCT UP / 5TH UP / OCT DOWN / 2 OCT DOWN / DIVE BOMB); DRY (MUTED / KEPT) | WINDOW (20 ms to 80 ms) | - | 7 |
| Interval Harmony | VOICE 1 (-12 st to 12 st); VOICE 2 (-12 st to 12 st); LEVEL 1 (0% to 100%); LEVEL 2 (0% to 100%); DETUNE (0 ct to 50 ct); DRY (0% to 100%); QUALITY (SMOOTH / FAST) | SPREAD (0% to 100%); STEREO (0% to 100%) | - | 10 |
| Grain Cloud | SIZE (15 ms to 500 ms); DENSITY (1 /s to 80 /s); PITCH (-12 st to 12 st); SPRAY (0% to 100%); MIX (0% to 100%); SHAPE (HANN / TRI / RAMP) | FEEDBACK (0% to 100%); PITCH SCATTER (0% to 100%) | FREEZE | 9 |

#### FILTER

| Pedal | Face controls | Hidden (Edit) | Second switch | Controls |
|---|---|---|---|---|
| Cry Wah | POSITION (0% to 100%); RESONANCE (0% to 100%); VOLUME (-12.0 dB to 12.0 dB); MIX (0% to 100%); VOICE (VINTAGE / MODERN / BASS); SOURCE (PEDAL / LFO / ENVELOPE) | LFO RATE (0 Hz to 8 Hz); SENS (0% to 100%); TREADLE LAG (OFF / ON) | - | 10 |
| Quack Filter | SENSITIVITY (0% to 100%); PEAK (0% to 100%); FREQ (120 Hz to 1.5 kHz); DECAY (0 s to 1 s); MIX (0% to 100%); FILTER (LOW-PASS / BAND-PASS / HIGH-PASS); SWEEP (UP / DOWN) | RANGE (0% to 100%) | - | 9 |

#### LO-FI

| Pedal | Face controls | Hidden (Edit) | Second switch | Controls |
|---|---|---|---|---|
| Tape Loss | WOW (0% to 100%); VOLUME (-12.0 dB to 9.0 dB); SATURATE (0% to 100%); FAILURE (0% to 100%); FLUTTER (0% to 100%); MODEL (FERRIC / CHROME / METAL / WORN); PERFORM (STOP / FILTER / FAIL); NOISE (NONE / MILD / HEAVY); DRY (NONE / SMALL / UNITY); RAMP (0.3 s to 120 s) | DRY TYPE (OFF / ON); DROP BYPASS (OFF / ON); SNAG BYPASS (OFF / ON); HUM BYPASS (OFF / ON) | PERFORM | 14 |
| Crush Lo-Fi | RATE (1.5 kHz to 48.0 kHz); BITS (3 bit to 16 bit); SURFACE (0% to 100%); WOW (0% to 100%); TONE (1.2 kHz to 14.0 kHz); MIX (0% to 100%); NOISE (DUST / HISS / CRACKLE) | RAW ALIAS (OFF / ON); RUMBLE (0% to 100%) | - | 10 |

Design notes, the "inspired by" list, the trademark and trade-dress note and the test inventory are in docs/PEDALBOARD.md.

## 5. Sequencing & modulation

| App | What it does |
|---|---|
| **Session** | The song layer: 8 tracks × 8 scenes of clips, each track playing any instrument app or Session's own sounds (drum tracks on the built-in kit). LAUNCH (pads launch clips and scenes on the next bar), STEP (edit steps: note, velocity, length, chance, lock), PLAY (play and record from pads or MIDI), SONG (chain scenes into an arrangement), SETUP (routing, mute, octave, lock-lane target, tempo, swing, clock, 8 project slots). Each track's lock lane sends a value per step to any app's modulation input. |
| **Tempo** | The device clock's front panel (see §5.1): tempo, tap tempo, play/stop, MIDI clock in and out, bar length, and a metronome. |
| **Anemone** | Generative circular sequencer built from two groups of the same element ("dots"). Each of its eight shapes picks its own engine right under Pattern: its own Plaits voice, nothing, or any instrument (whose patch and settings then list there). **Gate audio** (under the engine) takes any app's audio output (a Looper, a sampler, an effect) and opens it only while that shape's notes sound, so a shape also works as a rhythmic gate; **Gate level** sets how loud, and the shape's Decay sets how long it takes to close. A new Anemone opens light and airy: seven dots on five gates, a pentatonic scale over three octaves, a soft resonant voice with long decays, and small moving dots. Since 2026-11-17 it has a black, soft-glow face with four pages of touch rows, eight shape tiles, a SNAP layout and a temple bell that rings once on your first action (section 3.31, `docs/ANEMONE.md`). |
| **Pam's Workout** | Multi-channel clock/gate generator with logic combinators between channels. |
| **Turing Machine** | Clocked 16-bit shift register, "Locks" sets random-vs-repeat. |
| **Teletype** | Eight trigger scripts (S1-S8), a metro (M) and an init script (I) in its own little language, with four patterns. Plays any instrument through its **Plays** row and drives the grid (see §5.3). |
| **Kria** | A four-track step sequencer where every parameter has its own loop, clock division and probability. Plays on the grid (see §5.3); Teletype can drive it with KR ops. |
| **Grid** | The on-screen monome grid (8 × 16 up to 64 × 128) that apps play on, and the way to hand the grid to an app (see §5.3). Its menu shows the live keys and size tiles; Arc (five ring gauges) and Arc Knobs (bank chips and 16 route cells) have matching touch menus. |
| **Orca** | The Orca livecoding sequencer: a grid of letters that run as operators and play notes. Edited by pad (D-pad moves the cursor, pads type glyphs, F2 turns the pages, SELECT erases); bundled examples, Save. Plays its own plain voice or any instrument on the note bus (see §5.2). |
| **Marbles** | Marbles: random rhythms and melodies with deja vu, played on any instrument (see §3.5). |
| **Tides** | Tides (2018): four linked envelopes, LFOs or oscillators (see §3.5). |
| **Sequencer** | Multi-track step sequencer in the spirit of Sugar Bytes DrumComputer. Per step (the step you last touched): pitch, rolls, delay, **velocity, accent, flam and chance**; per track: length, rate, probability, **accent amount**. The Drum instrument has the basic Kick/Snare/Hat/Clap plus **808 and 909 voices** (kicks, snares, claps, closed/open hats, toms, 808 rim and cowbell); a closed hat cuts an open one. The 808/909 voices model how those machines make their sounds; the 909's hats were ROM samples on the real machine, so here they are the same six-oscillator metal, brighter and tighter. |
| **Ledger** | A tracker: 8 tracks × up to 64 rows × 16 patterns, each track a Plaits voice or (its Plays row) any instrument app. Plays only when started in Ledger; **Transport** (Own / Follow) can join the device clock (§5.1). Play view = performance (pads 1–8 mute, 9–16 loop / reverse / octave / half speed / dark); R1 = the editor (D-pad up / down rows, SELECT for the next field; D-pad left / right value, L1 + SELECT to clear; pads enter notes). Effects: T M H D (sound locks), R retrigger, P chance, N nudge. |
| **CV Out** | 32 independent CV outputs sent as MIDI CC to an external MIDI-to-CV box. |
| **MIDI Learn** | Browse/add/remove CC → modulation-target mappings. |
| **Portal** | Eight-cable patch matrix: any registered source (LFOs, clocked random, audio buses) to any registered destination (Portal's own sends, or another app's modulation parameter). Direct monitor is off by default. Patches last for the session only — no patch-file persistence yet. |

### 5.1 The device clock

There's one tempo and one transport for the whole device, and an
instrument decides whether to take part in it:

- **Masters.** Studio, Loom and Tempo drive the device clock: their play
  button starts and stops it. They do not make any other app play unless
  that app has chosen to follow.
- **Pattern players (sequencers, trackers, drum machines).** Ledger,
  Orca, Kria, Skins, Analog Drums and Rev2's sequencer and arpeggiator
  each have a **Transport** setting, **Own** by default. *Own*: the app
  plays only when you start it in that app, on its own tempo (it starts at
  the device tempo), and starting or stopping it never starts or stops
  the device clock, nor does anyone else's play button start it. *Follow*:
  the app joins the device transport: it plays while the clock runs,
  locked to the same sample as every other follower, takes the device
  tempo, and its own play button starts and stops the device clock. When
  the setting changes the app stops; the device clock is left as it is.
  (An Own app does not follow external MIDI clock either: set it to
  Follow for that.)
- **Phase followers.** The Looper, ARP and the Keyboard's arpeggiator keep
  following the device clock so loops and arpeggios stay in time. They only
  sound while a loop is armed or a key is held, and they never start the
  clock (the Looper starts it only when you close the first loop of an
  empty session, as before).

Tempo is the device clock's front panel:

- **Tap**: any pad, in time (four taps or more average out).
- **Follow**: *internal*, or *MIDI clock in* — another device's clock
  (24 pulses a beat, Start, Continue, Stop and Song Position) drives the
  tempo and the transport. Jittery clocks are smoothed.
- **Send MIDI clock**: sends clock, Start, Stop and Continue to every MIDI
  output, so drum machines and DAWs follow the ROVE.
- **Bar**: beats per bar (the Looper's bar length and the metronome's
  accent).
- **Metronome**: off, on, or only while something records.

### 5.2 Orca and O&C

**Orca** runs Orca's own simulation. Every letter is an operator, every tick of
its clock (a sixteenth note) runs the whole grid once. The clock is Orca's own
unless its **Transport** setting is Follow (the device clock). The pad pages are
the glyph keyboard: operators A–P, then Q–Z with `* # : ! ? %`, then the values
0–F, G–V and W–Z. `:` plays a note (channel, octave, note, velocity, length),
`%` a monophonic one. Notes go to the app named in **Plays** (menu: R1) or to
Orca's plain built-in voice. MIDI CC, pitch bend, OSC and UDP glyphs run but go
nowhere here.

**O&C** is the Ornaments & Crimes eurorack firmware running as the module's own
code: thirteen apps (quantizers, shift register, sequencers, envelopes, LFOs,
chords, Lorenz...) on its own 128x64 screen (four of them at once, see below). The D-pad is its two encoders
(up/down the left one, left/right the right), SELECT the right encoder's button
(hold for the app list), the top pad row its four buttons, the second pad row
its four trigger inputs. CV 1–4 take a mod-bus input or the Controls dials (the
stick and hands play them); triggers come from the pads or the mod bus. Its four
outputs patch to any mod input, and one output can play notes on another app.
Its settings persist in `saves/oc/`.

The **Firmware** menu row picks what each module runs, as if reflashing it: **Ornaments & Crimes** (the stock firmware), **Hemisphere Suite** (Chysn's fork: two applets side by side, each a small module — clocks, quantizers, envelopes, logic, sequencers, scopes) or **Phazerville Suite** (a large fork of Hemisphere with many more applets). Each module remembers its choice and keeps separate settings per firmware, so four modules can run four different firmwares. Hemisphere and Phazerville take the same controls; MIDI in/out inside them does nothing (no MIDI path into the firmware yet), and Phazerville has no DrumMap applet (it depends on GPL Grids data).

**One app, four modules.** O&C shows four modules at once, 2×2, each its own firmware with its own 128×64 screen, settings, inputs (`O&C 2: CV 1`...) and outputs. All four keep running and updating; one quadrant (outlined) has the controls. The bottom pad row picks the module (its four pads are modules 1–4, lit green for the focused one, while the pads are on the PANEL layer), and so does a tap on a quadrant on the touch screen. The D-pad, SELECT and the top two pad rows then go to that module only. The menu (R1) and the Controls and Moments pad layers (F2) belong to the focused module and take the whole screen until you leave them. In the Slint shell, the menu's **Window** row opens the focused module in a window of its own; the window takes the keyboard: arrows turn the encoders (up/down the left, left/right the right), Return or R is the right button, U, D and L the other three, and 1–4 are the trigger inputs (held while the key is).

### 5.3 The grid: Grid, Teletype and Kria

The grid is one shared monome-style grid of keys that light. One app holds it
at a time (its **focus**): that app reads the key presses and draws every LED.
It shows on screen in the **Grid** app and, when one is plugged in, on a real
monome grid at the same moment (through serialosc, or straight over USB).

**Choosing who plays it.** Open **Grid** and press **SELECT** (or turn the
**Plays** row): the grid goes to the next app. The title line says
`plays: <app>`. Every app that can play the grid is on the list from the
start, built or not (Kria, Teletype, Grid Pads, Norns); handing the grid to
one builds it, so it draws and reads keys at once. A line under the grid says
how the app uses it.

**Teletype on the grid.** There are two cases:

- Every **bundled scene now draws its own grid**: `01 pattern melody` has eight
  faders (one per step, press a key to set the note) with a playhead and three
  pad buttons; `02 euclid drums` has fill and speed faders, four mute buttons
  and a step counter; `03 drunk walk` draws the walk as it goes with a range
  fader; `04 pad scripts` has big pads and a note-length fader; `05 param arp`
  has six faders that paint the chord; `06 grid steps` is a four-track step
  sequencer. Loading a scene takes the grid, so switching scenes changes what
  the grid shows. The grid is 16 keys wide by 8 high; a scene sees the top-left
  of Teletype's 16 × 16 space.
- A scene with **no `G.` ops** (the empty scene, or one you write): the top row is the
  module's script buttons. Keys 1-8 run scripts 1-8, key 10 runs M and key 11
  runs I; each lights while it runs. You can play a scene's triggers and CV
  from the grid without opening Teletype.
- A scene that **uses `G.` ops** (every bundled scene; see above): the
  scene draws and reads the grid itself (`G.LED`, `G.BTN`, `G.FDR`, ...), in a
  16 × 16 space at the grid's top-left, and takes the grid when it loads. Grid
  presses run scripts whether or not the metro (F3) is running.

**Teletype's links, at a glance.** Teletype is not wired to anything until you
choose it, and its screen says where it stands:

- **Notes.** Teletype's four TR outputs play notes at the pitch of the matching
  CV (`N 60` = middle C). The **Plays** row (first in its menu) picks the
  instrument they go to over the note bus; the instrument's own settings are
  listed right below it. On *Own sound* (the start) the built-in voice plays;
  set Plays to an instrument and only that instrument sounds. The menu and the
  side panel both show `TR plays: ...`.
- **CV and TR as modulation.** Each output can also drive any app's mod input
  (the `CV 1 App` / `CV 1 Input` rows).
- **Grid.** The line `Grid: ...` on Teletype's screens says whether it holds
  the grid (`not on it. Grid app > SELECT` means open Grid and press SELECT
  until the title says `plays: Teletype`), whether the keys are the script
  buttons (`keys 1-8 = S1-S8, 10 M, 11 I`) or the scene draws it (`G ops`).

If the grid stays dark: check the title says `plays: Teletype`, and read the
line under the grid. Press F3 in Teletype if the scene needs the metro.

**Kria on the grid** uses Ansible's layout (16 × 8): the keys are the steps of
the current track and parameter. Switch the grid to Kria in the Grid app.

**Adding your own app to the list:** put `grid_client = "Name"` in its
manifest and `register` it with the grid when it is built (see
`docs/ADDING_AN_APP.md`).

### 5.4 Gesture, Contour and Compare (2026-11-14)

Three CV tools. They make no sound: patch their outputs to something. Each has a panel that draws what it is doing, four dials that are its settings, R1 or MENU for the rest.

**Gesture** is a CV recorder. Source chooses what it records: the `Gesture: In` jack, the stick (X or Y), a depth sensor (left or right hand), or the hardest-pressed pad. START begins a recording and START again ends it (a gate on `Gesture: Record` does the same); the recording then plays at once from `Gesture: Out`, drawn on the panel with a ring where the playback is. Up to 60 seconds, kept 250 times a second. Mode: LOOP, ONCE (it stops on its last value; a pulse on `Gesture: Reset` plays it again) or BACK AND FORTH. Speed: a quarter to four times the recorded speed, and `Gesture: Speed` adds up to two octaves either way. Smooth rounds the playback off, including the jump where a loop meets its start. `Gesture: End` pulses each time the playback reaches an end. With nothing recorded, and while recording, the output is the source itself. The recording is not kept when the app is closed.

**Contour** is an envelope with a bank of 24 shapes: PLUCK, SNAP, FALL, SLOW FALL, RISE, SWELL, TRIANGLE, HILL, BELL, STRIKE, HOLD, TWO HILLS, THREE HILLS, BOUNCE (a bouncing ball), TREMOR, RATCHET, STAIRS DOWN, STAIRS UP, TEETH, PULSE, SHARK, SLIDE, WOBBLE, LADDER. A gate on `Contour: Trig`, any pad, or the FIRE button plays the chosen shape once from `Contour: Out` (0 up to Level); a new trigger always starts it again. Time is the length of the whole shape, 10 ms to 20 s. Warp bends time inside the shape: below zero the shape happens early and then waits, above zero it waits and then happens. Repeat LOOP starts it again when it ends, which makes it an LFO with that shape. `Contour: Shape` moves through the bank by voltage, `Contour: Time` halves or doubles the time up to four times, `Contour: Warp` adds to Warp, and `Contour: End` pulses when the shape ends. The shapes are formulas written for this app; the panel draws the same formula the output plays.

**Compare** is a comparator and a switch. It asks whether `Compare: In` is over the Threshold. `Compare: Gate` is high while the answer is yes; `Compare: Rise` and `Compare: Fall` pulse when the answer changes; `Compare: Out` passes `Compare: A` while the answer is no and `Compare: B` while it is yes (Slew turns that into a crossfade of up to half a second). Mode: ABOVE, BELOW, or WINDOW (yes while the signal is within Width of the threshold, either side). Hysteresis is how far the signal must come back past the line before the answer changes again, so a signal resting on the line does not chatter. `Compare: Threshold` adds to the threshold. The panel shows the last second or so of the signal against the threshold, with the gate under it.

### 5.5 Sweep (2026-11-14)

**Sweep** puts sixteen DJ moves under the pads, for any sound, with no music to know. Choose the source in the `Input` row (the audio input, or any app) and hold a pad; let go and the sound comes back. With no pad held the source passes through unchanged. It works on the one chosen source, not on the whole mix.

Row 1, filters that sweep over two beats while held: LOW CUT, HIGH CUT, BAND, WOOSH. Row 2: ECHO (eighth note), DUB ECHO (dotted eighth, darker each repeat), REVERB (rings on after you let go), FREEZE (the last moment held as a drone). Row 3: STUTTER (last eighth note), FAST (sixteenth), GATE (chopped in sixteenths), ROLL (a repeat that speeds up the longer you hold). Row 4: BRAKE (tape stop), REVERSE (the last beat backwards), CRUSH, DROP (silence). Several pads can be held together. The tempo is the shared clock's.

Settings: Level, Depth (how far the moves go; a hand over a depth sensor pushes it further), Input level, Release (how fast a move lets go), Mix (the moves against the source). Jacks: `Sweep: Depth`, `Sweep: Mix`, and `Mixer: Sweep Level`. D-pad up and down pick a row, left and right change it, SELECT puts it back, double-tap restores the default, L1 with left or right turns Level, R1 opens the menu.

### 5.6 Patina (2026-11-16)

**Patina** adds wear to any sound: forty characters from a clean tape machine to a recording that is falling apart. Choose the source in the `Input` row (the audio input, or any app; Test Tone is the easy way to hear it) and pick a character with a pad. Bottom-left is the first of the page, rising to the right and then upward, so the gentlest are low and the roughest high. Page 1 is characters 1 to 16, page 2 17 to 32, page 3 33 to 40.

The five banks of eight run from subtle to strange. CLEAN-ISH: a studio machine, two reel-to-reel speeds, a chrome cassette tape, an ordinary cassette, vinyl, a radio, a car stereo. LO-FI: worn tape, an 8-bit sampler, a phone, a weak AM station, shortwave, an answering machine, a tin speaker, an old TV. VIDEO + TOY: two video tapes, a toy keyboard, a talking toy, a music box, a handheld game, a dying battery, a walkie-talkie. WEIRD: chewed tape, eaten tape, erase, underwater, ghost, melt, between stations, haunted. RUIN: broken, dust, blown, shred, buried, loss, warble, collapse. `docs/PATINA.md` lists every character, what it models and its numbers.

Settings: Wear, Age (how worn: every number of the character slides from mild to ruined), Amount (0% is exactly the input), Noise (0% removes the noise, 200% doubles it), Wow (the speed error), Morph to and Morph (a crossfade from the character to a second one; L1 and a pad picks the second), Page, Level. D-pad up and down pick a setting, left and right change it, SELECT resets it. L1 with D-pad left and right moves Age from anywhere. A hand over the left depth sensor ages the sound; a hand over the right one morphs toward the second character. Jacks: `Patina: Amount`, `Patina: Age`, `Mixer: Patina Level`. R1 opens the menu.

With nothing patched it is silent, and says so: pick Test Tone as the source to hear it. The noise only lives while the input does. Patina has been measured in unit tests (stability, level, pitch wobble, crackle density, bit depth) but not listened to on the device.

## 6. Recording & library

| App | What it does |
|---|---|
| **Sample Drum** *(shelved)* | Erica Synths Sample Drum clone: dual-channel sample player/slicer (Start/Loop/End, four play modes, linear or zero-crossing slicing with FWD/BKW/RND/NONE/CV stepping, AHD envelope with Short/Mid/Long/Relative ranges and curve shapes, one insert FX per channel, presets). It opens with a sample on each channel, so pad 1/2 (TRIG) play straight away. **It also plays from notes**: a keyboard, sequencer or the note bus plays the sample at pitch (C4 = the sample's own pitch, velocity = level), to Ch 1, Ch 2 or both (Global ▸ Notes Play); looping modes fade out when the key is released. **SLICES pads** (F2 cycles TRIG / SLICES / SLICES 17+): one pad per slice of the selected channel, so a chopped break plays like a drum kit. **Tempo Match** (Sample ▸ Tempo Match, Loop Bars) speeds a loop up or down so its bars fit the project tempo, and Auto Clock then fires on that bar, so cutting a loop in 4, 8 or 16 all tile it; it turns on by itself for samples with a tempo in their name (`..._174_...`), and has two modes: **Stretch** (the default for those samples) changes the pace without changing pitch (a WSOLA time-stretch, best on drums and breaks), **Speed** just plays faster or slower so pitch follows, like a record's pitch control. Tune is in semitones plus a Fine Tune in cents; retriggering fades the old hit out under the new one so it doesn't click. |
| **Chip Player** *(shelved)* | Plays NES, SNES, Game Boy, Mega Drive/Genesis, Master System, PC Engine, MSX, ZX Spectrum and Atari chip music with real emulated chips (Game_Music_Emu). Files go in `chiptunes/`. F3 plays; the pads mute and unmute the chip's voices (see §3.8). |
| **Reference / Field / Sample Hunter / Studio / Vinyl / Practice / Radio / Memories** | Collection-engine recording & library apps — see §7. |

## 7. The Collection apps (<!--n:collection-->9<!--/n--> installed, one shared engine)

<!--n:collection-->9<!--/n--> installed apps share one `CollectionApp` engine, each with its own DSP
behavior selected by a `Kind`. The table lists every `Kind` the engine has; the ones marked *(shelved)* are not
installed (their code is in `attic/`). All are real audio-clock-driven engines, not
skinned duplicates.

| App | Implemented behavior |
|---|---|
| Orbit | Audio-clock polyrhythmic sequencer; pads enable trigger points; ratio, pitch, gate, probability, swing. |
| Fracture *(shelved)* | Real rolling-input slices with repeats, reverse, semitone pitch, scatter, dry/wet. |
| Ghosts *(shelved)* | Four delayed generations of the input with geometric decay, drift, filtering, reverse reading. |
| Swarm | Up to 16 oscillators; cohesion/spread/mutation change detuning. |
| Mutant *(shelved)* | Harmonic-parent blending, weighted partials, seeded patch mutation (Breed changes real synthesis coefficients). |
| Tape Machine *(shelved)* | Four delay heads, variable timing/speed, bounded feedback, wow/flutter, saturation. |
| Dream | Audio-clock Calm/Tension/Chaos/Release state sequencing. |
| Portal *(shelved)* | (see §5) |
| Reference *(shelved)* | Stereo audio-file playback, seeking, gain, peak normalization, repeat. |
| Field | Selected-input recording: pre-roll, gain, limiter, low cut, marker, WAV export. |
| Sample Hunter | Input capture, threshold gate, trim bounds, normalized export into the shared library. Its menu lists the sources (tap one to listen, the open one shows the take with draggable A/B trim handles), the trim, pitch and gate dials, and 16 audition pads. |
| Studio | A wide screen of five panels (SOURCE, LOOPS, FX, MOD, ARRANGE; slide it with the platter, the slider or a finger). Clip launcher (8 tracks x 16 scenes), note and audio clips, mixer with two returns, up to 4 insert effects per track (filter, drive, crush, EQ, squeeze, gate, limit, chorus) with sidechain keys from any track or app, five built-in modulators (2 LFO, random, envelope, follower) routed to faders, effect parameters or any app's modulation input, swing, arrangement, automation, projects with templates, WAV/MIDI export. See `docs/STUDIO_MANUAL.md` and `docs/STUDIO.md`. |
| Scope | Real selected-input waveform/FFT — ten display modes (Waveform, Spectral Terrain, Interference Loom, Prismatic Shards, Harmonic Orrery, Phase Portrait, Spectral Crown, Spectrogram, Contour Field, Wave Ribbons). No audible output. |
| Vinyl *(shelved)* | Audio-library browsing, variable-speed playback, repeat, auto-next. No invented metadata/artwork. |
| Practice *(shelved)* | A–B loop with independent speed/pitch (overlapping grains) plus metronome. |
| Radio | User-configured HTTP(S) WAV streaming, bounded queue, resample, gain/limiter. MP3/AAC stations aren't supported — WAV only. |
| Master | A/B bus comparison, RMS-matched loudness, bass/presence, drive, output ceiling. |
| Memories | Shared recording-library playback plus per-file favorite/tag sidecars. |

Common recording pad layout: **1** Record/Stop, **2** Play/Stop, **3** Save
WAV, **4** Marker; Studio uses pads 5–12 for track select.

**Instruments** (Orbit/Swarm/Mutant/Dream) share eight voice
choices (sine, glass FM, reed, plucked string, drawbar organ, round bass,
live-input wavetable, imported sample) and six arp/timing combos (Up, Down,
Bounce, Random, Random Walk, Chords × Straight, Offbeat, Euclidean 5/8,
Sparse, Bursts). Drop a mono/stereo file into `media/instruments/` (or any
media subfolder), **Rescan instruments**, then **Sample instrument** to use
your own sound — one-shot, pitched from C4, not a multisample instrument.

Every Collection app has four **Recall scene** slots (routes/transport/files
are untouched by recall — only parameters, so recall can change levels or
mutes).

**Scale system**: 16 scale families from the Berklee PULSE reference
(chromatic, major/natural/harmonic minor, the 5 modes, major/minor
pentatonic + blues, whole tone, both diminished sequences), shared by every
scale-capable app.

## 8. Retro — multi-console emulation

Retro is a real, multi-console platform, not one emulator: **NES, SNES,
Arcade, Game Boy/Game Boy Color,** and **Neo Geo**, selected from a
`Console` row so switching consoles doesn't mean diving into a submenu.
Every core is a real, vendored emulator statically linked into the binary
(see `src/apps/retro.rs`'s own module doc for the full reasoning) — nothing
here is simulated or faked.

ROMs are user-supplied and never committed to this repo (see `.gitignore`).
Drop them in:

```
roms/nes/        (.nes)
roms/snes/       (.sfc, .smc, .swc, .fig)
roms/arcade/     (one subfolder per game, named like the ROM set — e.g. roms/arcade/pacman/)
roms/gb/         (.gb, .gbc)
roms/neogeo/     (one subfolder per cartridge, containing its P1/P2/M1/S1/C1-C8 ROM files)
roms/neogeo/bios/ (optional: a real SNK BIOS dump, any regional revision — see below)
```

Save states, per console/game/slot, land in the matching `saves/` folder.

**Neo Geo** has its own core in this project (`src/apps/neogeo_core.rs`: a vendored 68000 and Z80, the YM2610 from
`ymfm`, and hand-written video and system hardware). It needs **your own BIOS dump**; nothing is shipped.

* BIOS: a 128 KB dump (`sp-s2.sp1`, `uni-bios_4_0.rom` ...) in `roms/neogeo/bios/` (project folder) or
  `<SD card>/roms/neogeo/bios/`. Optional in the same folder: `sfix.sfix` (the system's own text font, so the
  BIOS's own screens show) and `000-lo.lo` (the sprite shrink table; without it shrunk sprites are approximated).
* Games: one folder per cartridge in `roms/neogeo/<name>/` holding `p1.rom`, `p2.rom`, `s1.rom`, `m1.rom`,
  `c1.rom` ... `c8.rom`, `v1.rom` ... `v4.rom` (a prefix such as `256-p1.rom` is fine). Zipped sets are not read.
* The BIOS start-up (about 4.5 s) runs ahead of the clock and silent, then the game's own screens appear.
* Controls: pads 1-4 direction, pad 6 A, pad 5 B, pad 8 C, pad 7 D, pad 12 Start, pad 11 Select (the coin; it
  also pulls COIN1 low for an MVS BIOS). Touch buttons and a gamepad work the same way.
* Picture 320x224 in the usual Scale / Filter choices. Sound is the real YM2610 (FM, SSG, ADPCM) at 55.5 kHz
  resampled to the output, into the Retro audio out.
* Memory card: the **Memory Card** menu row picks none or card 1 to 4 (2 KB each, kept in `saves/neogeo/memcard-N.bin`, shared by every game,
  as a real card is). The card is at $800000 on the low byte of the bus and shows in the card-detect and write-protect lines of the status
  register; a game or the BIOS that saves to the card writes the file (about every 2 s of play, and on leaving). Changing the card while a
  game runs takes the old one out (written back) and puts the new one in, as a real card is swapped. The default is no card.
* The Files app and the render harness open a game folder (`roms/neogeo/<name>/`) as well as a ROM file.
* Save states (4 slots) work. Not modelled: player 2, the card's lock registers, the raster interrupt, games that need a protection chip
  other than Metal Slug 3's, the hardware's exact horizontal shrink pattern.

### 8.1 Norns — run norns scripts

**Norns** runs scripts written for monome's norns, the Lua sound computer.
Copy a script folder to the SD card as `saves/norns/dust/code/<name>/`
(the same layout as norns' `dust/code`), open Norns, pick it from the
SELECT list and press SELECT. 121 scripts are built in (see below).

| norns | ROVE |
|---|---|
| E2 | D-pad up / down |
| E3 | D-pad left / right |
| E1 | hold pad 16 and use the D-pad (or pads 9 / 10) |
| K2 / K3 | SELECT / hold SELECT, or pads 14 / 15 |
| K1 (hold) | pad 13 |
| PARAMS menu | pad 11 or F2 (up/down picks, left/right changes) |
| back to SELECT | pad 12 or F3 |
| MIDI notes in | pads 1–8 (C major from middle C, MIDI device 1) |

What works: the screen, encoders and keys, params (number, option,
control, taper, binary, trigger, groups), clock (`run`, `sync`, `sleep`,
tempo), metro, MIDI input, MIDI out (its notes go on the note bus, so a
script can play any instrument app), `musicutil`/`util`/`controlspec`,
the **PolyPerc** engine and **softcut** (6 voices, 2 × 60 s buffers,
loops, overdub, filters). Scripts keep running when you leave the app.

Not yet: other engines (a script that asks for one still runs, but its
engine commands are silent, and the status line says so), grid and arc
(scripts see them as unplugged), crow, audio input into softcut, and
saving params sets. awake runs unmodified.

**The built-in scripts.** All are original ROVE scripts written
against the documented norns API. Each one's controls are listed at the
top of its file (`assets/norns/code/<name>/<name>.lua`) and they make
good starting points for your own.

| Script | What it does |
|---|---|
| tidepool | Two tides; notes fall where they meet, into an echo |
| orbits | Four moons ring as they cross the top of their orbit |
| rainfall | Rain on tuned roof panels; wind pans it, K3 is thunder |
| cellular | A 1-D cellular automaton; each row plays its living cells |
| pendulums | A pendulum wave that drifts apart and realigns |
| rings | Three euclidean rhythms on three rings |
| markov | Learns which note follows which from the pads, then improvises |
| lsystem | A growing L-system grammar read as a melody |
| bounce | Balls in a box; where they hit sets the note |
| drone | A drifting chord drone layered into softcut loops |
| looper | Play the pads into a four-bar softcut loop and overdub |
| chordwalk | An arpeggiator over chord progressions; pads set the key |
| flock | A flock of birds; the highest ones sing |
| lorenz | The Lorenz attractor as pitch, pan and brightness |
| steps | A plain eight-step sequencer |
| chimes | Wind chimes in just intonation |
| warble | A melody into a wobbly tape echo |
| stacks | Falling blocks ring their column; a full row plays a chord |
| life | Conway's Game of Life, scanned column by column |
| spiral | Sunflower seeds placed by the golden angle |
| polymeter | A five-step bass against a seven-step melody |

**And 100 more**, all original, each with its controls at the top of its file:
acid, aeolian, aurora, beatty, bees, bellringers, billiards, breakout, breath, brownian, candle, canon, chance, chorale, chordmem, citylights, clapping, clockwork, collatz, comet, constellations, coral, crickets, dice, dragoncurve, drumcircle, dunes, fibonacci, fireflies, fractree, freezer, gamelan, geyser, glacier, grains, graycode, harmonizer, harp, heartbeat, hilbert, intervals, invaders, kaleidoscope, kalimba, koi, lander, langton, lavalamp, lighthouse, lissajous, logistic, loopdrift, lullaby, magnets, mandel, maze, metronomes, morse, multitap, musicbox, notedelay, pascal, pi, pinball, pingpong, pollen, pong, primes, radio, ratchet, reverso, ripples, riverstones, sandpile, scales, seasons, seismograph, sierpinski, slots, snake, snowfall, sonar, springs, starfield, strum, stutter, surf, tanpura, tapeloop, tempo, thunderhead, traffic, train, tron, tuplets, typewriter, volcano, voronoi, walkingbass, zengarden.
They cover nature and physics (snowfall, geyser, metronomes that fall into step), maths (Langton's ant, the dragon curve, primes), music (canon, chorale, bell-ringing changes, gamelan, a walking bass), tape and softcut tools (tape loops, stutter, multitap) and games that play themselves (pong, invaders, lander).

### 8.2 Ableton Push 2 lights

With a Push 2 plugged in, the bottom-left 4×4 of its pads are ROVE's
pads, and the four pads above them are F1–F4. Their lights always match
the pads on screen; both come from one rule (`src/pad_lights.rs`):
- a pad you're holding is red;
- otherwise it shows the app's own colour (the Sequencer's steps, the
  play view's layers, C notes in blue on the keyboards);
- F1–F4 are always lit: yellow, green, blue, red.

Plug the Push in or power-cycle it at any time: ROVE notices the MIDI
port change within a few seconds and sends every light again. It also
refreshes all of them every few seconds, so a dropped message never
leaves a pad wrong for long.

### 8.3 Kids

The **Kids** apps (five for ages 6-9 and five for ages 10-12) are *shelved*: none is installed now
(`attic/apps` holds <!--n:shelved-->53<!--/n--> shelved apps in all, these among them). Each draws its whole screen itself, with big pictures and
a line of help along the bottom; F1 always goes home. They share one small
sound engine (`src/apps/kids_kit.rs`): a glockenspiel and marimba built
from their bars' real overtones, a Karplus-Strong harp, organ, flute,
chiptune and bass voices, a synthesized drum kit (the hi-hats and cowbell
use the TR-808's circuits), a room reverb and a sample-accurate clock.
Each app has its own Mixer channel and audio output, so Studio can record
it.

**Ages 6-9** (little reading needed):

| App | What it does | Pads | Other controls |
|---|---|---|---|
| Rainbow Bells *(shelved)* | A rainbow glockenspiel in the major pentatonic, so every note fits | 16 bars, lowest bottom-left | left/right sound (bells, marimba, harp, flute); up/down octave; SELECT records a loop, again to play it, again to add more; hold SELECT erases; F3 plays/stops the loop |
| Critter Choir *(shelved)* | Animals that sing: a farm choir (cow, dog, duck, cat) and a pond choir (frog, owl, bee, bird) | each column is a critter, bottom pad lowest | left/right other choir; F3 the choir sings a song you can join |
| Copy Cat *(shelved)* | A memory game: the cat plays a tune on four coloured mats, you copy it | the four corners are the mats | SELECT starts; three misses end a game |
| Bug Beats *(shelved)* | A first drum machine: put a bug on a beat and it plays | rows are sounds, columns are the four beats | left/right band (Drums, Jungle, Party); up/down speed; SELECT play/stop; hold SELECT clears |
| Monster Mic *(shelved)* | A voice changer: Me, Robot, Chipmunk, Monster, Alien, Cave, Ghost, Underwater | top two rows pick a voice; pad 9 held records five seconds; pads 10-16 play it back at seven pitches | up/down live mic level (bottom = off); left/right input |

Monster Mic listens to the hardware input once one is chosen in
Settings → Input. With the internal speaker the mic can feed back:
headphones, or the live mic turned down, stop that.

**Ages 10-12** (each one explains what it's doing):

| App | What it teaches | Pads | Other controls |
|---|---|---|---|
| Beat Lab *(shelved)* | Rhythm and genre: 4 tracks × 16 steps, swing, seven styles (rock, boom bap, house, reggaeton, drum & bass, funk, bossa nova), each with a line on what defines it | the 16 steps of the selected track; tap cycles on, loud, soft, off | up/down menu (tracks, tempo, swing, style); left/right changes; SELECT play; hold SELECT clears the track |
| Chord Garden *(shelved)* | Harmony: a four-chord progression in Roman numerals, coloured by function (home, away, pull home) | row 1 pick a chord slot; rows 2-3 the key's seven chords and a 7th; row 4 melody notes that always fit | up/down Key / Style / Tempo; styles Pads, Guitar, Arpeggio, Piano; hold SELECT loads a well-known progression |
| Sound Detective *(shelved)* | Synthesis: match a mystery sound's wave, octave, filter brightness, attack and length; a level hides one more control each time | 1 hear the mystery, 2 hear yours, 3 check, 4 new case; the rest play your sound | up/down pick a control, left/right turn it; SELECT checks |
| Ear Quest *(shelved)* | Ear training in five quests that unlock in turn: higher or lower, major or minor, same or different, intervals, which solfa note | the answers (halves for two, corners for four) | SELECT hear again; up/down quest; hold SELECT skip |
| Music Code *(shelved)* | Programming: a tune as blocks (PLAY, REST, CHORD, DRUM, UP, DOWN, LEAP, DICE, HOME, REPEAT, IF HIGH) run one step at a time | top three rows insert blocks at the cursor; bottom row cursor left/right, delete, run | left/right cursor; up/down instrument; hold SELECT clears |

### 8.4 AI apps (the NPU)

The NPU apps below are each built around a small
neural network made for the STM32N6's Neural-ART NPU. The networks are
trained in `tools/npu` (see its README) on data synthesized there,
quantised to int8, and exported twice: a `.pmxn` file the sim runs, and
an ONNX file for ST Edge AI to compile for the chip. The sim runs them on
the computer's CPU with the same int8 maths, and its tests check the
results bit for bit against the Python reference. Each app's bottom line
shows how many inferences it runs, how much work that is, and roughly
what share of the NPU it would use.

| App | What the network does | How you play it |
|---|---|---|
| **Hum** *(shelved)* | Pitch tracking: 100 times a second, which of 145 pitches (a third of a semitone apart, C2-C6) it hears, or none. Within 50 cents 99% of the time on its test set; the screen is also a tuner. | Sing, hum or play into the input. **Plays** sends the notes to Hum's own sound or any instrument. Scale and key snap the notes; Glide mode follows your voice continuously instead. |
| **Mouth Drums** | Sound embedding: the first 80 ms of each sound becomes 64 numbers; your taught sounds are averaged into prototypes and each new sound goes to the closest. 98% right picking among 8 sounds taught 3 times each (test set). | Hold one of pads 1-8 and make a sound 3-5 times to teach it; then beatbox. Pad 9 records into a 2-bar loop, 10 plays, 11 clears, 12 click. You hear each hit about 80 ms after you make it (the network needs that much of the sound). |
| **Conductor** *(shelved)* | Gesture recognition on the two depth sensors: swipe right/left, push, wave left/right, tap left/right, 20 times a second. Holding still to play is not a gesture. | Six outputs (left hand, right hand, swipes, push, waves, taps) patch to any modulation input. Its own pad shows the gestures while your hands are over the sensors. |
| **Timbre Map** *(shelved)* | A neural synthesizer: a decoder turns a point on a 2-D map of 16 instrument families, the note, the velocity and the time into 32 harmonic levels, 4 noise bands and a loudness, every 4 ms per voice, played by an additive synth. | Pads, MIDI or other apps play it. D-pad, joystick or hands move across the map (moving morphs sounding notes); SELECT jumps to the next landmark, hold SELECT drifts. |
| **Band Mate** *(shelved)* | Chord recognition: 10 times a second, which of 24 major and minor chords is playing, or none (94% on its test set, including sevenths and inversions). | Play chords into the input; drums and bass follow (Rock, Ballad, Funk, Reggae, Shuffle). The band comes in on your first chord. Pad 1 taps the tempo. |
| **Choir** *(shelved)* | Hum's pitch tracker, for a vocal tuner and harmoniser. The shifting is TD-PSOLA, which keeps the voice's formants, so harmonies sound like a second singer rather than sped-up tape. Every voice comes out 33 ms late, together. | Sing into the input. The lead is pulled into the key (Tuning amount; Retune speed, down to instant for the hard-tuned sound). Pads pick two harmony intervals (top rows voice 1, bottom rows voice 2), always in the key; Harmony "keys" sings the notes you hold on a keyboard or that a sequencer sends instead. |
| **Sorter** | Sound classification and similarity: a sample's first 300 ms becomes 48 numbers ("sounds like") and a name — kick, snare, clap, closed or open hat, cymbal, tom, rim, metal, shaker, hand perc, bass, tonal, texture. 97% on its synthetic test set; on drums from synths it never heard, 13 of 14 exactly right. | It hears every WAV in `media/` once (remembered in `saves/sorter/`). Three views, F2 cycles them. **MAP**: islands of one kind each, labelled, dots sized by loudness (rings are loops); the D-pad walks to the nearest neighbour and plays it, K1 zooms, drag pans, tap picks; a minimap shows where you are when zoomed. **LIST**: rows with a waveform, length, note and level; LEFT/RIGHT changes the sort (typical, name, length, loud, similar), K1 pages. **KIT**: SELECT builds a 16-pad kit around the sound you're on, LEFT/RIGHT for other takes, UP/DOWN swaps the pad's sound for the next most alike, L1 locks a pad so rebuilding keeps it, K2 exports it to `media/Kits/Sorter Kit N`. A card shows the sound you're on (name, kind and confidence, waveform with a live playhead, length, level, pitch, peak); the 16 pads always play the sounds most like it. Kind chips along the top filter the map and list (touch, or L1 to step). R1 opens the menu (dots sized by, play while walking, lines, names, rescan, export). First run shows a listening screen with progress. The **ROVE sample pack** (about 100 original hip-hop break loops, drum shots, Italian-cinema-style library loops, instrument one-shots and textures, all synthesised so they are royalty-free; regenerate with `tools/make_sample_pack.mjs`) lives in `samples/Samples/ROVE Pack`. |

The listening apps (Hum, Mouth Drums, Band Mate, Choir) start on the device's
hardware input, which only listens once an input is chosen in Settings →
Input. The network always runs on a worker thread, never the audio
thread, as it would on the NPU.

## 9. Game controllers (PS5 and any other)

A DualSense, Xbox or MFi controller works on macOS through Apple's
`GameController.framework`; other USB/HID gamepads (and every controller on
Linux/Windows) go through `gilrs`. It needs the real app window focused to
be detected on macOS — an Apple platform requirement, not a bug.

What each button does is a mapping you can change in the **Controller** app
(Utilities): two maps, **Navigate** (home screen and menus) and **Play**
(apps on their play view). Select an action, press L1 + SELECT, then press the
button or move the stick/trigger you want; D-pad left clears it; "Reset
this map" restores the defaults. Saved to `saves/controller_map.json`.

Defaults: Navigate is the original DualSense layout (D-pad left/right
browse, up/down edit, Cross select, Circle/Square/Triangle = F1/F2/F3, R1 =
Mixer, L1/Options/PS/touchpad = Home, right stick browses, left stick
unused). Play makes the pad an instrument controller: right stick = joystick
(R3 = keep), L2/R2 pressure = the two hand sensors, L1/R1 = the shoulders
(R1 toggles the menu), face buttons = the bottom row of pads, Options = F2,
Create = F3, D-pad = the device D-pad.

## 10. Known limits (read before filing something as broken)

- **Nothing runs until you ask it to.** Installing an app's manifest only
  creates a dormant factory. No DSP, FFT, recording buffer, media scan, or
  network request happens just because an app appears in the launcher.
- Captures are bounded: recording apps cap at 384,000 frames per track (8s
  @ 48kHz); local file playback caps at 5,760,000 frames (120s @ 48kHz).
  Long-form streaming playback isn't implemented.
- Radio streams uncompressed PCM/float WAV only — no MP3/AAC stations.
- Practice's time-stretch is a lightweight granular technique, not a
  transparent commercial stretch engine.
- Studio saves projects on the SD card and exports a stereo mixdown, stems and clips (note tracks are bounced to audio first); see `docs/STUDIO_MANUAL.md`.
- Patches made in Portal last for the session — no save/load for routing yet.
- This is a desktop simulator. It cannot prove real STM32N6/H7 CPU, RAM, or
  audio-driver budgets — only that the software behavior itself is correct.
  Every module doc comment that makes a hardware-feasibility claim says so
  explicitly, including where it's still unverified.

## 11. Architecture, if you're going to touch the code

- One shared `AudioBus` carries every app's published output; one shared
  modulation bus carries registered parameter targets. Apps never look each
  other up by name — everything is dependency-injected. See
  `docs/app-independence.md`.
- Every real DSP/emulator core in this project is either a genuine, vendored
  third-party implementation (Emilie Gillet's open-source eurorack C++ via FFI,
  `tetanes-core`, `super-sabicom`, `phosphor-machines`, `rboy`, `m68k`,
  `z80`) or, where nothing existed to vendor (Neo Geo's system-level
  hardware), hand-written against public documentation and clearly flagged
  as such. Nothing is a stub pretending to be a real implementation.
- Run `cargo test --lib` before committing anything — the
  suite is large (400+ tests) and covers real behavior, including
  hardware-derived timing and byte-for-byte ROM decode checks, not just
  "doesn't panic."

## 12. The SNAP, keys only (Cairn, Runnel, Weave, Tidepool, Orrery and Anemone)

The SNAP is the Rove's pocket sibling: a 320x240 screen, 16 pads, no touch, no stick. Cairn, Runnel and Weave have a layout for it.
**Simulator only: nothing here has run on a SNAP, and nothing was heard on one.** The Rove's layout is unchanged.

| Key | Cairn | Runnel |
|---|---|---|
| pad | a step on or off (KEYS: a note in the key) | a note; with REC, written at the cursor |
| `-` / `+` | the value of the view | the value under the cursor |
| F1 to F4 | the four labels on the screen (IDEA, TRACK, UNDO, BUILD in LOOP) | UP, DOWN, LEFT, RIGHT in PATTERN |
| SHIFT + pad | track, bar, scene and more (the screen shows the map) | jump to a row (16 equal parts of the pattern) |
| SHIFT + `-` / `+` | bigger steps | previous / next track |
| SHIFT + F1 to F4 | the second labels | BLOCK, COPY, PASTE, UNDO |
| SHIFT + PLAY | mute the track | mute the track |
| SHIFT + REC | ACT: the pad commands | ACT: the command map (NOTE OFF, CLEAR, INSERT, DELETE, CUT, ...) |
| HOME tap / hold | next view / the app browser | next view / the app browser |
| SHIFT + HOME | the view before | the view before |
| HOME + `-` / `+` | volume | volume |

PLAY, REC and the tempo are on screen all the time. Key presses (counted by tests): Cairn hear the loop 1, new idea for
BASS 3, one snare step 2, record eight notes 10, build a song 1, change the key 4, save 3, export a WAV 3. Runnel move 40
rows 2, next track 2, enter eight notes 10, change an effect and its value 10, copy four rows and paste 11, chain a new
pattern 2, chain pattern 05 again 7, undo 2, save and export 4. Details: `docs/CAIRN.md`, `docs/RUNNEL.md`.

Weave on the SNAP: the pads are the sixteen steps; **F1** is the next layer (TAP, SHAPE, RULES, WIRE), **F2** the next track, **F3** the next row, **F4** SHARE; `-` and `+` change the row; SHIFT with them is the tempo; SHIFT + pad in TAP makes the track that many steps long; **REC** adds a rule or a wire; SHIFT + REC is SURPRISE ME. On SHARE the pads type the code (0 to F, and G to Z with SHIFT), **REC** loads it, F1 saves, F2 loads and F3 exports a WAV. Key presses (counted by tests): Weave hear the loop 1, four on the floor on the kick 4, add a ratchet 4, add a Euclidean rule 3, change a track's length 2, add a wire 4, a surprise pattern 2. Details: `docs/WEAVE.md`.

Tidepool on the SNAP: pads wake creatures (SHIFT + pad sends one to sleep); there is no stick, so **SHIFT + F1 / F2 / F3 / F4** blow a gust left, up, down or right (it fades over a second or two); **F1** next row, **F2** calls a predator, **F3** shows the tide chart, **F4** (or PLAY) calms the pool; `-` and `+` change the row, SHIFT with them is the tempo. Key presses (counted by a test): wake a creature 1, a first sync 2 (two neighbouring pads, then about seven seconds), a first merge 2 (the same, about two and a half seconds more), a gust 2, call a predator 1. Details: `docs/TIDEPOOL.md`.

Orrery on the SNAP: a pad starts a kick on an empty orrery (then each pad toggles a step of the focused ring, SHIFT + pad its accent); **F1** next ring, **F2** adds a ring, **F3** switches evolve on and off, **F4** next row; with SHIFT the same keys lock the ring, drop it, spin it and recall the next kept moment; `-` and `+` change the row, SHIFT with them is the tempo; PLAY starts and stops, **REC** keeps a moment. Key presses (counted by a test): start a pattern 1, add a ring 1, evolve on 1, capture 1, a three-ring evolving orrery from nothing 4. Details: `docs/ORRERY.md`.

Vantage has no SNAP layout: the SNAP has no depth sensors (see section 13).

Anemone on the SNAP: the top two rows of pads pick shapes 1 to 8 (the shape already picked starts or stops), the bottom two rows switch trigger dots 1 to 8 on and off (a dot past the count grows the ring); SHIFT + a top pad randomizes that shape, SHIFT + a bottom pad steps that dot's octave; **F1** next row, **F2** next page, **F3** RUN or STOP, **F4** rings the temple bell; with SHIFT: next shape, next pattern, STOP ALL, restart the orbit; `-` and `+` change the row, SHIFT with them is the tempo, HOME with them the volume; PLAY runs or stops, REC randomizes; HOME tap turns the page. Details: `docs/ANEMONE.md`.

## 13. Vantage, the two depth sensors as an instrument and a lidar screen

Vantage (app id `vantage`, instrument category) plays with the Rove's two depth sensors and draws them five ways. Hold a hand over either sensor: the **right hand is the pitch** (near is high, quantised to the scale you pick, or free like a Theremin) and the **left hand** is the volume, the timbre, both, the space or the motion. It opens silent and stays silent until a hand arrives. Honest about the hardware: today each sensor gives **one** distance, not a picture, so every "scanning" view is drawn from the last six seconds of those two numbers and says so. With the planned TMF8828 sensors (zone grids up to 8 x 8) or the simulator's sensor model (the `Depth data` setting, MODEL), LIDAR, CLOUD and TERRAIN show the real depth image, the hand's height, tilt and openness are read, and the pictures say `SIMULATED SENSOR MODEL` while it is the model. The SNAP has no depth sensors, so Vantage has no SNAP layout.

**Four modes** (the MODE button, or L1 + left / right): LEAD (one voice), DUET (a voice per hand, the right one an octave up), CHORD (the pitch hand plays a chord on the scale: triad, 7th, sus2, sus4, 9th, power, open) and ARP (the same chord as an arpeggio at a chosen rate and tempo). **Six synthesised voices**, matched in loudness: SINE, SAW, BELL, PULSE, CHOIR, PLUCK. **Latch** (HOLD, or a stick click) keeps the note when the hand leaves. Pads and MIDI keys play the same scale, so it can be played with no sensor; the stick bends and adds vibrato.

**Five views**, one tap on the tabs across the top (or the left / right keys): LIDAR (the classic radar sweep with phosphor-green returns, range rings and a console), CLOUD (a point cloud in perspective), TERRAIN (ridge lines raised by the hands and rippled by the sound), AURORA (curtains of light and particles that follow the hands), RINGS (a pitch wheel with comets and ripples). In the simulator a finger or mouse on the picture is a hand (left half left hand, right half right hand, up is closer, the bottom edge takes it away); the sensor strips on the frame and the O and P keys work as before.

**Settings** (R1 or MENU): three pages of at most twelve 48 px rows (up and down walk, left and right change, SELECT resets the row, a second SELECT resets everything; a tap on a row's left or right half steps it). Sixteen factory presets (Etherwave, Quiet Pentatonic, Glass Harp, Choir Of One, Held Chord, Open Fifths, Sus Cloud, Two Hands Duet, Pluck The Air, Harp Sweep, Lidar Arp, Bell Rain, Pulse Chase, Siren, Sub And Sparkle, Drift Lock). Jacks: `Mixer: Vantage Level`, `Vantage: Space`, `Vantage: Brightness`; outputs `Vantage: V/Oct Out`, `Gate Out`, `Left Hand`, `Right Hand`; the notes also go out as note-bus notes to whatever `Plays` names. If the screen ever stops ticking, or a sensor goes quiet or reports rubbish, the sound fades out by itself. Details, ports and what was measured: `docs/VANTAGE.md`. Simulator only: nothing here has been heard by ear and nothing has run on a Rove.

## 14. Chisel, sculpt sound with the shape of your hand and see it in 3D

Chisel (app id `chisel`, instrument category) uses the two depth sensors as a coarse 3D camera over the device. Hold a hand over either sensor: the sensors' grid of distances (up to 8 x 8 each) is drawn in six views (MESH, WIRE, POINTS, HEIGHT, CONTOUR, SCAN; one tap on the tabs), and the shape of the hand becomes a sound. **Height** is pitch (near is high, snapped to the scale), **open or closed** is brightness, **tilt** left and right pans and forward and back sets the filter, and the **relief** of the hand is the spectrum (HARM lays the silhouette over 24 harmonics, SLICES gives each row of the hand its own spectrum; the HARM chip on top switches). A quick **sweep** right or left changes the octave, a **push** accents and a **pull** hushes; the readout under the tag names the height, tilt, openness and the last gesture. It opens silent; the first movement of a hand makes a pleasant sound.

**FREEZE** (SELECT) holds the shape; **REC** records the pose for up to 8 seconds and **LOOP** plays it back as a loop that also drives `Chisel: Take`, with no hand over the sensors. **SCAN** keeps the closest surface seen while something moves through the windows: a smear of where things passed, not a 3D scan (there is no motion sensor on the board, so the device cannot be swept over an object). Honest about the hardware: the firmware gives one number per sensor today, so Chisel runs on the simulator's **sensor model** and every picture says **SIMULATED SENSOR MODEL**; the model's hand is moved on the stage on the right (HAND, BALL, CUP or BLOCK, POSITION, HEIGHT, TILT, OPEN, AUTO, FLAT; HIDE closes it). The two sensors' windows do not meet below about 16 cm, so a low hand exactly between them is marked `NOT SEEN`. The SNAP has no depth sensors, so there is no SNAP layout.

**Settings** (R1 or MENU): three pages of 48 px rows: SENSING (Grid 3x3, 4x4, 3x6 or 8x8, Pulses, Range mode, the model's ambient light, window calibration and noise, Reach, Smoothing, view options), SOUND (Sculpt, Scale, Root, Low note, Range, Glide, Brightness, Tilt depth, Width, Echo, Space, Gestures) and TAKES (Plays, Take length). Thirteen factory presets. Jacks: `Mixer: Chisel Level`, `Chisel: Space`, `Chisel: Brightness`; outputs `Chisel: V/Oct Out`, `Gate Out`, `Height`, `Tilt`, `Open`, `Take`, and the notes go out to whatever `Plays` names. Details, what 3D imaging the sensors can and cannot do, and what the firmware must provide: `docs/CHISEL.md`, `docs/DEPTH_IMAGING.md`. Simulator only: nothing has been heard by ear and nothing has run on a Rove.

## 15. Chipset, a chiptune instrument

Chipset (app id `chipset`, instrument category) plays like a small console's sound chip: two pulse channels with four duties (12.5, 25, 50 and 75 %), a 16-step triangle, a noise register (long and short modes) and a 32-step wave channel whose table you draw. A frame clock (60 Hz by default, or 50, 120, 240) runs step macros for volume, arpeggio, pitch and duty; volume has 16 steps; the fast-arpeggio trick makes one channel play a chord. It opens silent; **pads** play the scale (the lowest pad is the Low note), a MIDI keyboard plays notes, the stick bends and adds vibrato, pad pressure shapes the note.

**Five pictures** (the words on the rail at the left): STRIP (a live oscilloscope per channel), PLAY (the keys as flat tiles you can touch, the notes held in large type, a mark rising from a key as its note starts), WAVE (draw the 32 x 4-bit table with a finger; PREV / NEXT pick one of 16 tables, INVERT and SMOOTH), MACRO (draw the step lines of the lead or bass instrument: VOLUME / ARP / PITCH / DUTY pick the line, LEAD / BASS the instrument, DRAW / LOOP / RELEASE / END what a touch does) and SPECTRUM (the real output in 48 bands). The screen is black with warm ink and one accent colour: the `Theme` setting picks it (GREEN, AMBER, CORAL, NEON), and `Look` adds scan lines (LINES) or scan lines and a slow bright band (CRT). The bottom bar: the voice between two chevrons, KEYS (POLY, ARP, DRUMS: touch the one you want), PRESETS. (Until 2026-11-21 the app was called Nibble; saves made under that name load.)

**Sound.** 24 voices (lead, bass, arp, pad, percussion, sfx) and 46 presets. Voicing 3, 4 or 8 channels; key modes POLY, ARP (the held keys are stepped by one channel) and DRUMS (notes 36 to 51 are a 16-hit kit). Chords, glide, bass split, decay and length counters, vibrato, tremolo, slide, REGISTER tuning (low notes a little out, like the real chip), a CLEAN (band-limited) or RAW (aliased) generator, a console or linear mixer, bit depth and sample-rate crush, speaker colour (CLEAN, HANDHELD, TV, TINNY), echo and space. Pan modes keep the mono sum honest. **Settings** (R1 or MENU): four pages of 48 px rows (PLAY, CHIP, SOUND, LOOK); `Plays` is the first row, so Chipset's keys can play another instrument. Jacks: `Mixer: Chipset Level`, `Chipset: Space`, `Chipset: Crush`; outputs `Chipset: V/Oct Out` and `Chipset: Gate Out`.

**Hardware keys.** Left / right picks the view, up / down the voice, L1 + left / right the chord, SELECT the theme, a stick click the LOOK, R1 the settings. **SNAP:** pads play, F1 to F4 (and SHIFT + F1 to F4) pick the row, key mode, voice, look, voicing, presets and theme, `-` `+` change the row, PLAY toggles CLEAN / RAW, REC toggles EXACT / REGISTER, HOME steps three views (STRIP, PADS, SPECTRUM); the wave and macro editors need a finger and are not on the SNAP. Honest about what exists: simulator only, nothing heard by ear, nothing on a Rove or a SNAP. What the idea is and what is original: `docs/CHIPSET.md`.
## 16. Phrase, a pattern generator from one note to sixteen bars

Phrase (app id `phrase`, sequencer category) makes note patterns for any instrument. Press **GENERATE** (or PLAY) and it makes a pattern and starts the transport; it opens silent. A pattern has four lanes (LEAD, BASS, CHORDS, DRUMS) and any length from **1 NOTE** to **16 BARS**, in twelve meters (4/4, 3/4, 5/4, 7/8, 12/8 and more) and seven step sizes (1/4 to 1/32 and triplets). Everything comes from real algorithms (Euclidean rhythms, Markov chains of scale degrees, cellular automata and Life, L-systems, melodic contours, motifs with developments, polyrhythm, chord progressions, drum kits) and is deterministic from the **seed**: the same settings are the same pattern on any Rove.

**QUICK mode** (QUICK / ADVANCED at the top) puts twelve styles, the length (1 NOTE, 1 BAR, 2, 4, 8, 16 BARS) and DENSITY and SURPRISE sliders under the first three pictures; **ADVANCED** gives the pictures the full height. Six pictures, one tap on the words at the left (or left / right): TERRAIN (a piano roll under a strip of the whole loop; tap a step to add or remove a note, a long press cycles its chance to play, drag to scroll and zoom), SPIRAL, STARS, LAB (how it was made, and only what this pattern used: the Euclidean ring, the automaton, the Markov table, the tension curve, the motifs), FALL and HEAT. The playhead in every one is the real loop position. A note has its lane's colour (lead amber, bass blue, chords violet, drums coral). (Until 2026-11-21 the app was called Fabula; saves made under that name load.)

The transport is the ring at the top right. Bottom bar: GENERATE, UNDO, REDO, **A / B** (compare two versions), and the four lanes (tap one to pick it, tap it again to **lock** it so GENERATE leaves it alone; a locked lane has a ring round its dot). **Settings** (MENU or R1): six pages of 48 px rows, PATTERN, FEEL (density, surprise, repeat, tension, the INTENT macro from calm to wild, humanize, swing, gate, dynamics, ratchets), ENGINES, LANES, EDIT and MORE. The EDIT page runs the actions: reroll this lane, freeze a bar, mutate, rotate, reverse, double, halve, copy and paste a bar, morph A to B, teach the Markov chain from the lead, save a **MIDI file** (into the app's save folder). Thirty-two factory patterns across styles, odd meters, single notes, long forms and strange ones.

Each lane has its own note output (`Phrase Lead`, `Bass`, `Chords`, `Drums`): the first row of the sheet, `Plays`, names where the lane picked in `Lane` goes (an instrument, a MIDI out, or its own small voice). Jacks: `Mixer: Phrase Level`, `Phrase: Thin`, `Phrase: Swing`; outputs `Phrase: Lead V/Oct`, `Lead Gate`, `Bass V/Oct`, `Bass Gate`, `Chords Gate`, `Drums Trig`, `Bar Trig`. The tempo is the shared transport (OWN or FOLLOW). Hardware: L1 generates, R1 the settings, SELECT plays, left / right change the view; pads 1 to 4 pick (and lock) a lane, 5 plays, 6 generates, 7 and 8 undo and redo, 9 compares A and B. On the SNAP a compact layout is drawn: pads 1 to 4 pick a lane, 5 to 8 the length, 9 to 12 the style, 13 to 16 mutate, reroll, reverse, rotate; F1 to F4 generate, undo, A/B, next row; PLAY plays, REC saves a MIDI file (key table: `docs/PHRASE.md`). Details: `docs/PHRASE.md`. Simulator only: nothing has been heard by ear and nothing has run on a Rove.

## 17. Launcher styles: DECK, ORBIT, WALL, MARQUEE and SHELF

The Apps screen has six looks. **DECK** (a coverflow of big picture cards) is the default and **CLASSIC** is the list described in section 1. Choose another in **Settings > Appearance > Launcher Style** (left / right, SELECT puts it back to DECK); the choice is kept across restarts. All of them list the same real apps, with the same sections, search and Recent, and open an app exactly as the list does (opening never starts sound).

**DECK**: a row of big cards, the middle one large with a soft glow, its neighbours smaller and dimmer; name, section, description and a big PLAY under it. Swipe or flick, step with left / right, up / down changes section. **ORBIT**: a ring of app pictures around a glowing hub; the app at the top of the ring opens in the hub and in a panel with the description, PLAY, FIND and FAV; turn it with a drag, the wheel or left / right; the < > buttons (or up / down) change section. **WALL**: six columns of picture tiles, section tabs along the top, a row of your favourites, FIND; the focused tile grows and glows; left / right / up / down move, L1 / R1 change section. **MARQUEE**: the app's picture fills the screen with its name and description over it; a rail on the right has RECENT, FAVS and CATS tabs and the list under them; up / down choose, left / right change section; changing app dips the picture to black and back. **SHELF**: cartridges standing on a shelf; the chosen one lifts, and PLAY (or SELECT, or a tap on it) carries it to the console and slides it in; the app opens when it is in.

Every style: **FIND** opens a letter pad (D-pad moves over the letters, SELECT types one; or tap the keys), the search spans every section, best match first; **+ FAV** / **- FAV** (or a stick click) adds or removes the focused app from your favourites, listed under FAVS; section chips are RECENT (the apps opened this session) and FAVS. Touch targets are at least 48 px; a card half off the screen is reached with a swipe or the keys. On the **SNAP** the same five exist as a compact layout driven by `-` / `+` (step), SHIFT with them (section), and the soft keys F1 SECTION, F2 FIND, F3 FAV, F4 OPEN; that layout is drawn by the simulator and has not run on a SNAP. Details, measured frame times and what is not done: `docs/LAUNCHER_STYLES.md`.

## 18. Encore, a live jam for a band of four lanes

Encore (app id `encore`, instrument category; its working name was STAGE) is for playing without stopping to work the machine. It has four lanes (a drum kit, a bass, keys and a lead by default) and opens silent with a starter band loaded; **PLAY** (SELECT, F3 or the button) starts it.

**Catch.** There is no record button. Encore always remembers the last eight bars of what you played on each lane, notes and hand movements. **KEEP 1 / 2 / 4 / 8** (the bottom row of pads, or the buttons) makes that many bars the current lane's loop: cut on bar lines, the timing pulled toward the grid by `Timing pull` (60 %), the notes moved into the key, the join continuous. Asked in the last beat of a bar, it waits for the bar line. A loop holds 128 notes and the memory 256 over the four lanes; a keep that had to leave notes out shows the dim words CATCH FULL in the top bar while that loop is the lane's. A keep starts the band if it was stopped. With nothing playing, the first note after a silence is a downbeat. **A stick click undoes** the last keep (eight steps).

**Grab.** The top row of pads is the four lanes. **Hold** one and it is in your hands: the eight middle pads play it in the key (lowest at the bottom left; drum hits on a HITS lane), the **left and right hands** move two of its controls (TONE and SPACE unless the `Left hand` / `Right hand` rows say otherwise) and the stick bends its pitch (left / right) and throws it into the echo (up). Let go and it keeps doing what it was doing. A **tap** mutes it, another brings it back; L1 + the pad empties it. By touch: a ring takes that lane into your hands until you touch it again, the on-screen pads play, and the two arcs beside the big ring are the hands. What the hands did while a lane was held is kept with the notes and plays again.

**Play modes.** D-pad up / down (the two scroll buttons), the MODE row on screen (its left chevron steps back, its right one forward) or the `Mode` row of the sheet change how the current lane is played; each lane remembers its own. There are ten. PADS (the eight pads), GLIDE (hold and drag: across is pitch over two octaves of the key, up is tone, the lane's own voice slides), FLUX (an XY effects pad: FILTER, ECHO, CRUSH or STUTTER on the lane in your hands, or on the whole band when none is; HOLD keeps it in) STRUM (six strings tuned to a chord of the key that the play pads pick; a swipe strums, a touch plucks), CHOP (the lane's kept loop in sixteen slices: touch one to jump there, hold it to repeat it, let go and the loop is back in time; `Chop repeat` or the stick sets how much of the slice repeats), ORBIT (flick balls onto the field: they bounce off the edges and every bounce is a note of the key, where it hits is the pitch and how fast is the loudness; the left hand or the strip at the right is `Orbit gravity`; CLEAR removes them; eight balls at most), DRAW (draw a line across the field: it becomes the next bar's melody, on the key and on the `Timing grid`, and plays every bar until you draw another or touch CLEAR), AIR (hands only: the left hand's height is the pitch in the key, the right hand's the loudness, and small quick movements of the right hand are vibrato, `Air vibrato`; hold the lane first), WHEEL (the chords of the key round a wheel: touch one to play it, drag outward for a wider voicing, tap the hub to strum the last one; the play pads pick chords too) and REEL (the kept loop as a reel: a finger on it stops it and the pitch of the lane's own voice falls over `Reel fall`, turning it scrubs the loop, a quick flick backward runs it in reverse until you touch it again, and letting go puts it back in time). CHOP and REEL need a kept loop on the lane and say so when there is none. They move the loop's notes, not sound: Encore keeps no audio, so REEL cannot slow or reverse a sound, its pitch fall works on the lane's own synth voice only (not the kit), and it does nothing to the sound of another app a lane plays. KEEP works in every mode: in CHOP and REEL it keeps the last bars as they were heard, chops and all. Balls and a drawn bar go on while you play another lane and stop when you leave the app.

**The mix** is automatic: per lane a tone filter, level, pan and sends to a shared echo and reverb; the bass ducks under the kick (`Duck`, `Duck release`); a limiter holds the output under `Ceiling`. Every amount is a row on the sheet (R1 or MENU, four pages; the last holds the play modes' own rows: `Flux pair`, `Chop repeat`, `Orbit gravity`, `Air vibrato`, `Wheel voicing`, `Reel fall`).

**Other apps.** A lane's `Plays` row can name any instrument instead of the lane's own voice: the lane's notes go to it and its sound comes back through the lane's strip (it is then heard only through Encore; the Mixer's MONITOR button brings its direct sound back). `Hears` can name any other source, and a hand set to APP INPUT moves one of that instrument's inputs. Notes to another app are timed to the screen frame (about 17 ms), its sound is mono and up to one block late, and an effect cannot be put on one lane after its strip. Details and limits: `docs/ENCORE.md`.

Screen: the tempo and key beside the name; a timeline of the last eight bars with the KEEP bracket; on the left a rail of four small rings, one per lane in its colour; in the centre the current lane's loop as the big ring, with the two hands as arcs beside it and their values under it; on the right the play pads, KEEP 1 / 2 / 4 / 8, MUTE / UNDO / CLEAR / HOLD and MODE. Only the lane in your hands lights the screen with its colour; with none held it is plain ink. Six presets (starter bands in different styles). On the SNAP the pads work the same and F1 to F4 are row, mute, lane and presets; there are no hands, no stick and only PADS mode there (the other nine modes need a finger on a screen or the two depth sensors and are not offered). Double tap exceptions: none. Simulator only: nothing has been heard by ear and nothing has run on a Rove or a SNAP.

## 19. Scribble, the app for the platter

Scribble (app id `scribble`, instrument category) is for the platter, the small motorised disc that takes the joystick's place: it spins by itself, it can be held and turned, and it can push back ([PLATTER.md](PLATTER.md)). In the simulator, while Scribble is on screen the shell draws the platter where the stick was: drag it with the mouse, flick it, turn the scroll wheel over it, or click it and hold the left / right arrow keys. A finger on the disc in the app's own picture turns the platter too (the motor takes it where the finger goes). It opens silent with the motor off; the ring at the top right (SELECT, F3) starts it.

One screen: the modes on a rail at the left (up / down), the platter in the middle, and the same furniture in every mode: eight tiles (the two top rows of pads), four words (the third row), a segmented choice (the bottom row), one stepped choice between chevrons (left / right), MENU (R1). Seven modes are built; five more are planned.

**SCRATCH.** A sound on the platter, read at the platter's angle: one turn is 1.8 s of it, either way, at any speed. PLATTER 33 / 45 / FREE; at 45 it is a third faster and higher. Top tiles: four cue points (a pad with no cue sets it where the sound is; a set one jumps there; L1 + pad sets it anew; hold to empty). Second row: one-shots. CUT, REV, BRAKE, SLIP. The left hand over its sensor is the crossfader (`Scratch fader curve`). SOUND steps through seven built-in sounds and every WAV under `samples/`.

**REEL.** Another app's sound on a tape the platter drives. Choose what it hears with SOURCE. With the motor running, push the platter and the sound runs fast, drag it and it falls behind, hold it and it stops with a falling pitch, throw it back and it plays backwards. CATCH UP: GLIDE (faster until caught up), JUMP (crossfade to the present), STAY. Top tiles: hold to go round the last beat, half, quarter or eighth; second row: step back. LIVE, BRAKE, SPIN, MUTE. With the motor stopped the sound passes through. It acts on one source of the audio bus, which is then heard only through Scribble; it cannot reach the master mix.

**CRANK.** A music box: eight rings of pins on a drum that is the platter. It plays only as the platter turns, at the speed it turns, forwards or backwards. PIN on: a pad sets or removes a pin at the comb. CLEAR, UNDO, HOLD. MOTOR: OFF, HELP (keeps your pace), AUTO (one turn every two bars while the transport runs). Five built-in tunes.

**BOW.** The platter is a bow on a physical model: STRING, GLASS or BOWL. Hold a pad for the note and turn the platter; faster is louder, and the motor adds drag as the note sings. HOLD, DRONE (the motor keeps the bow moving), OCT, MUTE; GRIP is the bow's pressure; the right hand adds space.

**GRAIN.** The platter's angle is a place in the sound and a cloud of grains plays what is there: still is a frozen moment, a slow turn smears. It sounds while a hand is on the platter, a spot's pad is held, or HOLD is on. The pads remember and play spots. REV, OCT, WIDE; MOTOR OFF, DRIFT (1 rpm) or TURN.

**STEP.** Sixteen or thirty-two steps round the circle. Stopped, the platter clicks from step to step and the pads place notes on the step at the playhead. Running, the clock times the notes and the motor turns the platter once round the sequence as the playhead. PLAYS sends the notes to Scribble's own voice or any instrument. CLEAR, ERASE, OCT, MUTE.

**DIAL.** A control wheel for any other app: eight wheels, one a pad, the platter turning the chosen one. Each is a source on the mod bus (`Scribble: Dial 1` to `Dial 8`) that any dial can be given, and TO sends it straight to one input. FEEL: SMOOTH, DETENT, SPRING (back to the middle, for a bend) or STOPS. CENTRE, ZERO, FULL, INVERT.

**JUGGLE.** Two decks of the sound, A and B; one sounds, in time with the transport, and the platter holds the other, stopped (a turn is a bar, a notch marks each bar line). Pull the held deck back to where it should come in and press SWITCH (or pass the left hand over its sensor): on the next beat it sounds and the platter holds the other. Pads: three cue points a deck and SWITCH. LOOP OFF / 1/2 BAR / 1 BAR, CUT, SNAP (in time to the sixteenth), NOW, RESET.

**FLIP.** Dig and chop. The platter reads the sound slowly (ONE TURN: 1, 2 or 4 s), heard as it turns; every hit found in the sound is a fine notch the platter clicks into. A pad with no chop takes the place the platter is at; after that the pad plays its chop (to the next pad's place). Hold a pad and turn the platter to tune it, a semitone a notch. AUTO fills the pads with the eight strongest hits, HOLD plays only while the pad is down, CHOKE lets a new chop silence the others, CLEAR empties the pads.

**ROLL.** Note repeat by wheel. Hold a pad (eight drums made in code) and its hit repeats at the rate the platter is on: one notch a rate, 1/4, 1/8, 1/8T, 1/16, 1/16T, 1/32, 1/64. Turn the platter while holding to run the roll through the rates. The faster the platter is moving at a hit, the louder the hit; the left hand over its sensor raises its pitch. Hits are on the transport's grid when it runs. PADS HELD / LATCH, MUTE, FULL (every hit full), DOWN (the hand lowers the pitch), STOP. The PLAYS chevrons send the roll to any instrument instead of the drums.

**RISER.** The build and the drop, on Scribble's own sound and on the one source it hears (HEARS chevrons): not on the master mix, which no app can reach. Wind the platter forward (three turns is full; the motor pushes back harder as it goes and is a wall at full): a high-pass rises on what it hears, noise sweeps up, the snare roll doubles, a tone rises. Let go and on the next bar line it all stops, an impact plays and the platter spins back by itself. Pads: BUILD (the motor winds it over 1, 2, 4 or 8 bars), DROP, CANCEL, IMPACT. FILTER, NOISE, ROLL, PITCH take each part out. LET GO DROPS / STAYS.

**PHASE.** Two copies of one sequence (Scribble's own, written with the pads, or STEP's pattern). The first is on the transport's sixteenths; the platter is how far ahead the second is: a sixteenth of a turn is a step, with a notch at each step where the two lock and a free platter in between. `Phase drift` lets the motor slide it slowly by itself. LOCK (to the nearest notch), RESET (no offset), HALF / DOUBLE for the second copy, PAN MIDDLE / SPLIT (first copy left, second right).

The SNAP has no platter: Scribble is not offered there. Nobody has heard it yet and no real motor has turned; the simulator's platter has been driven by tests, not by a person at the mouse. See [SCRIBBLE.md](SCRIBBLE.md) section 9 for exactly what was tested and what was not.

## 20. Etch, scratch patterns for the platter

Etch (app id `etch`, instrument category) draws, records and plays scratch patterns on the platter: the platter's position over one to four bars and the fader's gates over the same bars. Played, the motor turns the platter along the curve and the sound is read at the platter's real angle. Description, numbers and what is not known: [ETCH.md](ETCH.md).

One screen: the four modes on a rail at the left (touch, or up / down), eight tools above, the graph (the curve in red, nodes as white-outlined circles, the beat grid, the playhead), the fader lane under it with the gates, six HUMANISE sliders at the bottom and the LIBRARY at the right (BASIC, FADER, COMBO tabs; touch a row to read it, touch it again to load it). REC and PLAY are at the top right; R1 opens the settings.

**DRAW.** Touch the graph to put a node, drag to move it (SNAP 1/4, 1/8, 1/16, 1/32 or off), SHAPE (smooth or linear) for the segment after it, DELETE, CLEAR, UNDO, REDO. On the fader lane touch to make a gate, drag it, pull its ends; LEVEL and FADE (the ramps) are tools.

**REC.** One bar of count-in with a click, then you move the platter and hold L1 for the fader (it cuts or opens, as set). It is kept as nodes and gates you can edit. DUB keeps what the hand did not touch, TAKES chooses one pass, two or until stopped, REDUCE how many nodes are kept.

**PLAY.** The motor performs the pattern. The white line is where the curve says the platter is, the ring is where it really is; if the motor cannot keep up (the torque limit is too low for the pattern, or the pattern is too hard at that tempo) MOTOR CAN'T KEEP UP is shown and the sound follows the platter, not the curve. HUMAN (below), REPEAT (a new take each loop), the torque limit, a four-slot CHAIN and swing are tools.

**EDIT.** Drag on the graph to pick a range, then QUANTISE, STRETCH, SQUASH, REVERSE, COPY, PASTE; MORE shows UP and DOWN (move the position), DOUBLE and HALVE the length, ADD TO CHAIN, SAVE.

**The pads** are sixteen slots: tap recalls, hold saves, a filled slot is lit. The library's twenty-four patterns are original; they copy into the pattern you work on. **HUMANISE** (TIMING, DRIFT, PUSH, FADER LAG, GHOSTS, TIRED HAND) is applied as it plays and never changes the pattern; the same seed is the same take.

**Everything is adjustable.** ADJUST on the rail (DRAW and PLAY) opens eight pages of numbers with a minus and a plus for each: TECH (the numbers of the library pattern you loaded: for BACKSPIN-FORWARD how far the record spins back, how long, its shape, the push before, the hold and when the fader closes and opens; the other patterns have their stroke length, count, clicks, fader level and so on), NODE and GATE (the one you touched, in 1/64 of a beat), TEMPO (and swing, bars, snap), SOUND (and pitch), REC (count-in bars, click level, reduce), EDIT (quantise strength, stretch factor, shift step) and HUMAN (the six sliders and the seed). A change to a library pattern's numbers makes the pattern again, at the next loop if it is playing; if you have drawn on it by hand it says EDITED and asks before it replaces your work. The MOTOR page of the settings holds the motor lead, the lag flag, the platter and motor model (presets for the Constar BO2008 motor). Those motor figures are the drawing's and a calculation; no real motor has turned.

**When the curve's numbers change after you edited it (MERGE EDITS).** A library pattern is PARAMETRIC until you edit it by hand; then it is EDITED (the tag is in the header, beside MENU). On the TECH page, change a number of an EDITED pattern and nothing changes yet: you are offered **KEEP AS EDITED** (forget the new number), **REGENERATE FROM NUMBERS** (throw your edits away; it asks twice) or **MERGE EDITS** (make the curve the new numbers make, then do your edits again on it: a node you moved is moved by the same amount, a node you added is put the same distance off the new curve, a gate you changed is changed the same). If an edit has nothing left to land on, it is listed on the graph for a few seconds as GONE, never dropped silently. A merge is one UNDO.

**The lag flag.** MOTOR CAN'T KEEP UP means one thing: the platter is further from the curve than the LAG FLAG number of degrees (6). It does not mean that the curve asks a lot of the motor.

**The feel of the platter.** Everything on the platter (Scribble and Etch) now feels like a Technics SL-1200 by default: 33 1/3 rpm in 0.7 s, a stop in 1 s, a long coast, steady speed. The real motor is 3.5 % as strong as that deck's, so a finger can stall it where a finger cannot stall a Technics; the speeds are the deck's, the push is not. The MOTOR settings page has a PLATTER FEEL page with the presets TECHNICS SL-1200 and SIM ESTIMATE (OLD) and every number. Nobody has felt this on a real motor.

The SNAP has no platter: Etch is not offered there. Nobody has heard it yet and no real motor has turned; the simulator's platter has been driven by tests, not by a person at the mouse.

## 22. Podcast, record a show

Open **Podcast** from the launcher (it sits with the tape and studio apps). Seven panels (R1 goes to the next one): ON AIR (record, pause, mark, loudness, meters, ducking), MIX (eight tall faders), PADS (four banks of eight pads), PROCESS (per-channel chain), CLEANUP (voice cleanup), SHOW (the last take, mastering to a loudness target, chapters) and RECORD (how the files are written).

Press REC; the take is a folder on the card with a stereo master and one stem per live channel (24-bit, 48 kHz unless you change it on RECORD), your markers in the files and in `chapters.txt`. Stopping needs two presses so a stray touch cannot end the show. Use NAME (on PROCESS) to rename the selected channel with the keyboard; pad names too. Faders move by how far your finger moves, slowly (FADER SPEED on ON AIR), double-tap resets to 0 dB, TOUCH-ARM makes them wait for a short hold. CLEANUP: pick an engine. **CLASSIC (spectral)** is signal processing: LEARN ROOM TONE while the room is quiet, then raise PURIFY. **RNNOISE (learned)** is a small neural network trained on speech and noise; it needs no room tone, PURIFY is how much of it you hear, and it runs on the device (nothing leaves it). It is good on steady noise such as fans and hum, weaker on white hiss, and it struggles with a voice over music (it may treat the music as noise). A/B COMPARE plays the original with either engine, and switching engines or turning them on and off never clicks. Both add 20 ms of delay (the app lines everything up, so the engines match each other). On SHOW, **EXPORT MP3** writes an MP3 beside each WAV (master, final master and, with WITH STEMS, every stem) at 128, 192, 256 or 320 kbps or VBR, with the SHOW name and EPISODE title as tags and your markers as chapters (Apple Podcasts, Overcast and VLC show them); the WAV files are not touched, and the bar shows the progress (tap again to cancel). **The platter rides the fader you last touched**: a quarter turn moves a level by about 5 dB at the default FADER SPEED, hold L1 for five times finer, and it clicks softly at 0 dB. In Podcast the platter does not pan the view; pan with R1, the side strips and the bar at the bottom. **RECORD** sets the quality of the files: VOICE SMALL (16-bit, 44.1 kHz, one mono master file: the smallest), STANDARD (24-bit, 48 kHz, all stems) and HIGH (32-bit float, 96 kHz), or your own mix of depth, rate, stems (all or master only, mono or stereo) and master (stereo or mono). It shows what a minute costs for the channels that are on and how many hours the card holds; under 10 minutes left it warns you, and when the card is nearly full the take stops by itself and keeps every file whole. Note: the desk runs at 48 kHz, so 96 kHz files are the same sound written at a higher rate (bigger, nothing new above 24 kHz). Details and limits: `docs/PODCAST.md`.

## Polish notes (2026-11-07)
- Studio arrangement: each lane has M (mute) and S (solo). The dial bank also edits track name, kind, input, instrument, reverse, warp and clip quantise.
- Drums: the 909 flam has Level and Gap; the 303 panel has a TAP button; there are twelve bass presets; the bass route is saved with the patterns.
- Retro, Neo Geo: player 2 plays from MIDI notes 60 62 64 65 67 69 71 72 (up, down, left, right, A, B, C, D) and 74 (Start). Save data is kept in saves/neogeo/<game>.backup.

## 21. Fathom, tape loops and a slow scene

Fathom (app id `fathom`, instrument category) runs up to six loops of different lengths against each other, so the piece does not repeat exactly, under a scene that moves weather, depth, light and density over 10 to 60 minutes. It opens silent. Description, every setting with range and default, and what is not delivered: [FATHOM.md](FATHOM.md).

Four screens (F1 LOOPS, F2 SCENE, F3 SPACE, F4 PLATTER; L1 and up / down also change screen). **LOOPS:** choose a loop (touch or up / down), the first dial edits the chosen item and the first dial press moves to the next; pads 1 to 8 are the eight score cells of the chosen loop (a tap turns one on or off, the pressure is its chance), pads 9 to 14 cue (tap) or mute (hold) loops 1 to 6, pad 15 is HIT (tap) or BREATH (hold), pad 16 latches the hands. The second dial is the weather. **SCENE:** four lanes and an event row; touch to add a node or an event, drag to move, hold to remove; the sixteen pads are the sixteen scene slots (tap recalls, hold saves). **SPACE:** reverb, three echoes, the tail type, freeze, and how the two hands and the room light move the space. **PLATTER:** RIDE, DRAG, SCRUB and HOLD, the tape speed, and whether pitch follows (VARISPEED) or stays (STRETCH LOCK). SELECT plays and stops; R1 opens the settings sheet with every setting.

A long take (set Long take, then REC on the LOOPS screen) writes a 24-bit 48 kHz WAV of the master, the dry loops or both to the SD card. There is no camera: Room light comes from the patchable input `Fathom: Light`. Nobody has listened to Fathom yet; the tests check that it is finite, audible and quiet enough, not that it is beautiful.

## 23. Busker, a one-person show

Busker (app id `busker`, instrument category) is a guitar rig, a looper, a drummer and **Shadow**, a bass and drums that follow you: the bass plays the root of the chord it hears, the drums open up when you strum harder, and the band stops a beat or two after you stop and comes back on your next strum. Description, every setting with range and default, and the limits: [BUSKER.md](BUSKER.md).

Plug in on the INPUT page (Source; TEST GUITAR plays a built-in strum). The chain is seven Pedalboard pedals (gate, compressor, amp, cabinet, modulation, delay, reverb) kept in three scenes (pads 13 to 15). **Pad 6 or SELECT is the footswitch:** record the first loop (its length sets the tempo), play, overdub, then the next part at the bar line with a fill; a part that records nothing ends the song, and the next stomp starts the next song of the setlist. A quick double stomp stops and takes back what the first began. Pads 1 to 5 jump to INTRO, VERSE, CHORUS, BRIDGE or OUTRO at the bar; pad 7 undoes (hold: clears); pad 8 taps the tempo (hold: resets the set clock); pads 9 to 12 mute tracks 1 to 4 (hold: record the next take there); pad 16 plays a fill. The SAFE page holds the limiter and the feedback hunter, which notches a narrow peak that does not decay. Chords are read as major, minor, 7 or m7 only, about a third of a second after you change; nobody has heard Busker yet, and no real guitar has been through it (the tests use synthetic strums).

## 24. Foundry, avant-garde percussion

Foundry (app id `foundry`, instrument category) strikes eleven synthesized sources (BAR, PLATE, BOWL and SKIN by modal synthesis at their textbook mode ratios, a prepared STRING, DUST clicks, FM METAL, FRICTION: breath, scrape or stick-slip, a SPRING or can, GLITCH, a sub THUMP) on eight lanes, and turns each into rhythm with its own generator: EUCLID or CHANCE, its own length (so lanes drift: polymeter), accents, ratchets, lay-back and humanise, or TEXTURE, a cloud of strikes. Every lane has two rhythms, A and B, and MORPH hands steps from one to the other. The conductor on HOME (DENSITY, CHAOS, TENSION) moves every lane at once; a resonator bank and a reverb are shared. Ten kits; the first seven are HOME's chips. Description, every setting with its range, and what is not delivered: [FOUNDRY.md](FOUNDRY.md).

It is a slide: HOME shows the eight lanes as rows as long as each lane, the hits of the cycle playing and each playhead; then LANE, FEEL, SOURCE, MIX, TEXTURE, GROOVE, SPACE, SCENES, KIT (R1 or K1 to move, D-pad to walk and turn, the platter turns the lit value, a double tap puts a value back to the kit's). SELECT plays. **Pads**, three layers (GRID MODE): PLAY (top two rows strike lanes 1-8 with velocity, a firm hold rolls; bottom two rows mute), SOLO (the bottom rows solo), SCENES (top rows: tap recalls, hold stores; bottom: mutate, mutate all, copy A to B, edit A or B, record, clear, tap tempo, play). With RECORD on, struck pads are written into the nearest step. Notes 36-43 from another app strike the lanes, 48 and up play the picked lane chromatically; HITS TO sends every strike out as a note. Its transport is its own unless TRANSPORT is FOLLOW. Scenes are not saved. Nobody has listened to Foundry yet; the tests check that every source and kit is finite, audible, below 1, without DC, deterministic and allocation free.

## 25. Tectonic, huge evolving bass

Tectonic (app id `tectonic`, instrument category) is a bass synth whose sound keeps moving: a wavetable, three spread saws and a sine sub through a ladder filter and drive, moved over seconds to minutes by eight slow "plates" (random walks, LFOs and a Lorenz attractor). Every setting, its range and what is not delivered: [TECTONIC.md](TECTONIC.md).

The pads are bass keys in the chosen scale, the bottom-left pad the root; a firmer press opens the filter. Hold a note and leave it: HOME draws the last minute of movement as layers of rock. **Pressure** builds tension while it sounds; a **quake** (a stick click, a touch on the layers, the `Tectonic: Quake` input, or by itself with Fault on Auto) lets it go as a sudden opening, a burst of drive and a pitch dive that decay. On HOME the platter scrubs the evolution clock (30 seconds a turn). START or F3 runs the mode on PULSE: a drone, a 16-step pattern with slides and accents, or an arpeggio. Below the Mono crossover the sound is one channel; width lives only above it, and a limiter keeps it under full scale. Ten presets, seven of them as chips on HOME. Nobody has listened to it yet.

## 26. Leviathan, gigantic cinematic low end

Leviathan (app id `leviathan`, instrument category) makes trailer braams, sub drops, risers into impacts and huge sustained beds. Every note is five layers: a pure sub (with its own pitch fall and an 808 boom mode), a braam of 7 to 16 detuned saws through a slowly opening ladder filter and vowel formants, grit (driven, folded and high-passed so small speakers hear it), an air swell and an impact (a falling thump and a crack). Description, every setting with range and default, and what is not delivered: [LEVIATHAN.md](LEVIATHAN.md).

The pads are Root's scale (bottom-left lowest, E1 natural minor by default); pressure opens the filter and grows Size. **L1** drops every sounding note by Drop octaves; a **stick click** starts a riser that lands on a hit; the stick pushes Dread and Size. With **Score** on, hold one pad and an eight-step progression (i VI III VII and five others) plays from it by itself. The **platter** is the tape: slow it and the pitch falls, stop it for a tape stop. Ten screens on the slide (HOME, SUB, BRAAM, HORN, GRIT, AIR, IMPACT, SPACE, SCORE, PLAY; R1 or K1 to move, double tap a slider to reset). The master keeps everything under the crossover (120 Hz) mono and out of the reverb, high-passes at Floor (25 Hz by default, 20 to 40 Hz, always on) to protect speakers from infrasound, and ends in a glue compressor and a true-peak limiter at -1 dBTP. Nobody has listened to it yet.

## 27. App Maker, an app that makes apps

App Maker (app id `app_maker`, utility category) makes new instrument apps from a checklist. Every item is either ticked or left on **auto**: Mood, App type, Sound engine (Analog, Supersaw, FM, Wavetable, Plaits, Physical, String, Noise), Wavetable, Plaits model, Filter, Character, Movement, Modulation FX, Space, Pad behaviour, Envelope, Pad scale, Root note, Controls (about 4, 8 or 16 dials), Visual, Morph, a Name, and ten fine details (brightness, resonance, attack, release, space amount, movement depth and rate, drive, voices, glide time). Turn a row to choose (turning past the last option goes back to auto); tap a row to tick it with a random pick or untick it.

- **MAKE APP** fills every auto item at random, weighted by the mood and type so the result hangs together, builds a real Synth-engine patch for that signal chain, checks that it compiles, trims its level by playing it once offline, and puts it on the pads. Nothing ticked = a random working app in one press.
- **ASK OLLAMA** sends the checklist and a written brief (`saves/app_maker/brief.txt`) to a local Ollama (`ROVE_OLLAMA_HOST`, default `http://127.0.0.1:11434`; `ROVE_OLLAMA_MODEL`, default `qwen2.5-coder:7b`). The model must answer in a JSON schema of the checklist's own fields and options, temperature 0. It fills only the auto items; a value it gets wrong falls back to the random fill. With Ollama off, everything else still works.
- **INSTALL** saves the app as a data-only cartridge in the SD card's `apps/` folder (`made_<name>/manifest.toml` + `patch.json`, played by the Synth engine). It gets its own launcher entry, mixer channel and place in every Plays picker after the next restart.
- **TEST APP** steps through every app App Maker has installed (turn) and loads the picked one onto the pads (tap), with no restart. It also loads that app's checklist, every item ticked: change one, MAKE APP, and INSTALL saves over the same app while its name is unchanged.
- **RUN CMDS** shows ready-to-paste shell commands for the installed or tested app (start the sim; or move it into the repo's `apps/` as a built-in app and draw its launcher picture), prints them to the terminal and saves them as `RUN.txt` beside the app.

- **LEARN SKILL**, **SKILLS** and **ENABLE / DISABLE** handle skills: short notes about a topic that ASK OLLAMA reads. LEARN SKILL turns a few collected references (`research.txt`, from the desktop app's COLLECT PUBLIC REFERENCES) into a note; SKILLS shows one; ENABLE / DISABLE switches it on or off.
- **Bulk learning**: `python3 tools/app_maker_skills/skills.py learn "granular synthesis"` reads far more: up to 20 Wikipedia articles, 25 arXiv abstracts and any `--url` site with its same-site links (robots.txt honoured, one request a second). Its raw text and a source list with licences go to the store (`ROVE_SKILLS_STORE`, else `/Volumes/Modulade/Modulade/rove-skills` when that drive is mounted). The local Ollama then distils the text into a note in the skills folder, in the same format, so SKILLS and ENABLE / DISABLE work on it. It also writes `<name>.votes.json`: while that skill is enabled, MAKE APP leans its random fill toward the checklist options the sources describe (about 70% of the time, so it still surprises). The skills folder is `ROVE_SKILLS_DIR`, else the desktop app's sandbox when it exists, else `saves/skills`. This is reference text the maker reads; it does not retrain the model.
- **Source library**: `python3 tools/app_maker_skills/skills.py library fetch` downloads a curated library (`tools/app_maker_skills/library.json`: Julius O. Smith's four DSP books, Puckette's book, Dattorro's effect papers, Bencina on granular, the Mutable Instruments manuals and firmware, Surge, Vital, Dexed, STK, DaisySP, SuperCollider, Faust, musicdsp and more) to `<store>/library/`, with `LIBRARY.md` listing every source, its licence and whether the copy may be shared. Copyrighted sources (DAFx papers, Zavalishin's VA filter book, Synth Secrets, the Valhalla blog) stay as links. Put your own notes, PDFs and code in `<store>/my-files/`. `learn` then reads your files and the library first, sending Ollama only the passages that mention the topic, and the web fills the rest. With the embedding model installed (`ollama pull nomic-embed-text`) the passages are ranked by meaning instead of keywords (`--no-embed` turns that off). PDF text needs `pdftotext` (`brew install poppler`). `skills.py learn-many tools/app_maker_skills/topics.txt` learns a whole list of topics one after another (about 109 topics; roughly 10 minutes each on a Mac mini), skipping finished ones and carrying on after a failure.

**Mac app.** `tools/install_app_maker_mac.sh` builds the desktop App Maker and puts `ROVE App Maker.app` in `~/Applications` (details in `tools/APP_MAKER_SANDBOX.md`).

Limits: a made app is always an instrument with the Synth's play view (cartridges have no audio input and no screen of their own); Controls sets how many dials it has, not their layout. Not yet heard or seen in the real sim, and ASK OLLAMA has only been tested against a stand-in server.
