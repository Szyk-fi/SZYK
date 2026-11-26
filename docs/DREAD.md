# Dread

An experimental synthesizer for enormous sounds: drones, basses, pads, leads, impacts, textures, choirs and arpeggios.
The screen is black, white and grey with thin lines and chamfered corners; the only colour is the neon visualiser, which
is drawn from the real output (spectrum, scope, phase, spiral, particles), as a medium window on PLAY and full screen on
its own page. It is laid out for a 5 inch 800x480 touch screen (about 186 ppi, so 48 px is 6.5 mm): few big controls per
screen, never a small one.

## Screen
Top to bottom, the same on every page:
1. **Tabs** (50 px tall): PLAY, SOUND, TONE, MOVE, SPACE, VIZ.
2. **Preset bar** (52 px): previous (64 px wide), the preset name in 32 px type with its category (tap it for the browser), a
   favourite star (one smooth anti-aliased five-point star, an outline when off, filled and bevelled when on; the same drawing is used in the browser rows and on the FAVS chip), next, and a seven-segment level meter. A dot at the left of the name means the sound was changed since the
   preset loaded. Previous and next step inside the category chosen in the browser (or on PLAY) and wrap round.
3. **Card chips** (48 px): a page is split into cards of at most eight big tiles; a chip picks the card. A page remembers its card.
4. **The card.** Tiles are 64x56 px or bigger (mostly 190x104 or 256x104): a title in 20 px strong, bright type (smooth, emboldened, light grey on the dark tile, near-black when selected), the value in 24 px type, a bar.
5. **The focus dock** (72 px, on every card with parameters): tap a tile to select it (it inverts) and the dock shows its name and
   value with a big strip (368x72), big - and + buttons (72x72) and a COARSE / FINE switch. The strip drags a continuous value
   (COARSE: the strip's width is the whole range, FINE: a fifth of that) or picks a choice by position; - and + step 5 % (COARSE) or
   1 % (FINE), or one choice. Dragging the tile itself is the quick edit; a tap on an already selected choice tile steps it; a double
   tap on a tile or on the strip resets the control.

| Page | Cards (chips) |
|---|---|
| **PLAY** (default) | **PERFORM**: five big vertical faders (MASS, DARK, MOTION, HEAT, DEPTH), MODE (one tap steps it), ARPEGGIATOR on/off (goes back to the mode it came from), the category selector and the visualiser (tap to expand). **VOICE**: level, mode, voices, glide, transpose, drift. **KEYS**: scale, root, octave and the 16 touch pads. **ARP**: rate, direction, octaves, gate, pattern, swing. **SOURCES** and **EFFECTS**: the signal chain as seven big blocks each; tap a block to mute it or bring it back (FILTER opens its card). |
| **SOUND** | OSC A, A WARP (table, pulse width, FM, ratio), OSC B, B WARP, SUB/NOISE, CHOIR (with the formant picture), METAL. |
| **TONE** | FILTER (with the live response curve), FILTER 2, DRIVE (drive, fold, impact, grit, with the transfer curve). |
| **MOVE** | AMP ENV, ENV 2, ENV 3 (each with its drawn envelope), LFO 1, LFO 2/EVO, and the matrix as MAT 1-3, 4-6, 7-9, 10-12: three rows at a time, each row source > target > amount (64 px tall). |
| **SPACE** | ENS+FRZ (ensemble and spectral freeze), DELAY, HALL, ABYSS, OUTPUT (width, ceiling and the limiter meter). |
| **VIZ** | Full screen visualiser with BACK and five big view buttons; tap the picture for the next view. |

Every control of `params.rs` is on a card (a test proves it).

## The wide canvas (default layout)

Dread is on the side-scrolling canvas (`docs/WIDE_CANVAS.md`): fifteen panels of 704 px. The preset bar (previous, the preset name, FAV, next, the level and the voice count) stays put at the top of every panel; tap the name for the browser.

| Panel | What is on it |
|---|---|
| PERFORM | the five macros (MASS, DARK, MOTION, HEAT, DEPTH), the play mode, the ARP key, the category key, and the small visualiser (tap it for the big one) |
| VOICE | level, play mode, voices, glide, transpose, drift, scale, root, octave and the seven arpeggiator controls, with the ARP and CATEGORY keys |
| CHAIN | the fourteen blocks of the signal chain; tap one to mute it or bring it back (FILTER has no switch: it takes you to the filter panel) |
| OSC A / OSC B | every control of the bank, and the unison fan |
| TEXTURE | sub, noise, choir and metal with their pictures (sub wave, noise slope, formants, comb) |
| FILTER / DRIVE | both filters with the live response curve; drive, fold, impact and grit with the transfer curve |
| ENVELOPES / LFO | the three envelopes with their shapes and four sliders each; the LFOs and the evolve with their pictures |
| MATRIX / MATRIX 2 | the twelve modulation slots, source, target and amount on one row each |
| SPACE | ensemble, freeze, delay, hall, abyss, width and ceiling with the limiter picture, all 23 controls on one panel |
| VIZ | the full-screen visualiser (tap it for the next view) and the five view keys |
| PRESETS | the twelve category chips, three rows of the list (tap to load, FAV on the right), PG UP, PG DN, RANDOM, INIT, USER / SAVE and AUDITION |

Every control of the app is on a slider (>= 48 px both ways) or a button. A finger held still on a slider drops into fine adjust (`ui_kit::fine`), a double tap puts a slider back to its default. **R1** hops to the next panel, the D-pad walks the controls of the panel (and hops when it runs off the end), K2 turns the one it stands on, K2 click resets it. **K1 click** brings the preset browser in from any panel and takes you back; in the browser K1 and the D-pad step the presets, K2 steps the category, K2 click stars. **Stick click** goes to the visualiser and back. L1 + K1 steps presets anywhere. The last four rows of the settings are the pan rows; the row before them, **Layout**, switches to the **Classic** 800 x 480 picture (page tabs, cards and the focus dock, `src/apps/dread/ui.rs`), which is kept as it was.

Code: `src/apps/dread/wide.rs` (the panels as one list of widgets, drawn and hit-tested from the same list; the curves are the classic picture's own `Ui::paint_extra`), `src/ui_kit/wide_kit.rs`, the hooks in `mod.rs`. Tests: `src/apps/dread/wide_tests.rs` (every control on a panel, the touch map passes the audit, every panel paints and differs, a finger sets every slider, the buttons and the browser, double tap, R1 / D-pad / knobs / Layout and its save, the sound is bit-exact while painting). Pictures: `DREAD_PICS=<dir> cargo test --release --lib dread::wide_tests::pictures`. Not on the wide canvas: the on-screen pad keys of the classic KEYS card (the sixteen hardware pads play as before), and the classic list's drag scrolling (PG UP / PG DN and K1 take its place).

## Presets on the screen
- **Preset bar** on every page except the full-screen VIZ (which prints the name on the picture): previous, name, star, next.
  Loading a preset by hand (a tap, PREV / NEXT, RANDOM) is silent by default. Switch **AUDITION** on in the browser and a load or a step
  plays a short chord (a single low note for Bass, Pulse and Arp) unless you are holding notes.
- **Browser** (tap the name, or press K1): category chips (ALL, FAVS and the ten categories), a list of 64 px rows (name, category,
  a brightness and a level hint from the preset's cutoff and level, a star), scrolled by dragging (it coasts on) or by PG UP /
  PG DN; a tap loads the row (and plays it when AUDITION is on); the loaded preset is inverted. RANDOM picks inside the chosen category, INIT loads a blank
  patch, USER/SAVE opens the shell's own preset sheet (user presets and saving live there; DREAD does not duplicate them), and AUDITION ON / OFF
  is the persistent switch for the audition chord (default OFF).
- **Favourites** are kept in the shell's preset store for the app (`saves/presets/dread/favorites.json`, with `recent.json`), the same files
  the shell's sheet uses, so a star set on either shows on both. The last loaded preset comes back at the next start, and so does the AUDITION setting (`settings.json` in the same folder; a missing or damaged file means off).
- A preset loaded from the shell's sheet is recognised too (the bar compares the controls with the bank).

## Hardware
K1 turns the page (PLAY, SOUND, TONE, MOVE, SPACE); **L1 held + K1 steps presets from any page**; **K1 click opens the browser** (and closes
it); R1 walks the cards (every chip of every page, then on); K2 edits the selected tile (L1 held = coarse), K2 click resets it; the
D-pad up and down move the selection; the stick click opens or leaves VIZ (K1 changes the view there). In the browser K1 and D-pad up/down step
the list and load, K2 changes the category, K2 click toggles the star, R1 / stick click / K1 click go back.

## Sound
- **Oscillators.** Two banks (A, B), each 1 to 16 detuned unison voices with per-voice drift and stereo spread. Wave: saw,
  pulse (with width), table (a bank of 16 original generated wavetables morphed by position) or FM (ratio and amount, limited
  so the sidebands stay band-limited). Every wave is band-limited (mipmapped additive tables; aliasing is measured by a test).
- **Layers.** Sub (with an octave stack), noise (brown to blue), a formant choir (vowel and shift) and a struck-metal comb
  resonator.
- **Filters.** A 24 dB / 12 dB ladder, band-pass, high-pass or notch with drive, plus a second formant or comb filter.
- **Shaping.** Drive and a sine wavefolder (2x oversampled), bit and rate crush, and Impact (a sub-harmonic octave that
  follows the low band's envelope).
- **Motion.** Three envelopes (attack, decay, release up to 120 s), two LFOs (sine, triangle, saw, square, S&H, smooth; free
  or key-synced), a slow random Evolve, a 12-slot matrix (16 sources, 23 destinations) and five macros.
- **Space.** Ensemble, tempo-synced multitap delay, a hall (8-line feedback network with freeze), the Abyss (shimmer with a
  pitch-shifted feedback, freeze), a spectral freeze (a frozen spectrum with random phases), width and a look-ahead limiter.
- **Playing.** Poly, mono, legato, drone (a key press latches, the next press lets go), arp (eight patterns, six directions,
  gate, swing) and hit (one-shot). Velocity, aftertouch, mod wheel, pitch bend, the stick, both hands and pad pressure are
  mod sources.

## Macros
MASS widens, detunes and thickens; DARK closes the filter and the colour; MOTION adds drift, ensemble and movement; HEAT adds
drive, fold and resonance; DEPTH pushes it into the hall, the Abyss and the delay. The five macros are the faders of PLAY.

## Wiring
Audio: **Dread** on the Mixer and the audio bus (the bus carries the voice before the fader). Notes: an instrument on the note
bus. Modulation in: Cutoff, Mass, Dark, Motion, Heat, Depth (and the Mixer level). Modulation out: Env, LFO 1, LFO 2, Evolve,
Level, Gate. ASSIGN is not offered: the app reads the stick and hands itself (they are sources in its matrix).

## Real time
Nothing is allocated or locked on the audio thread (a test counts allocator calls in every play mode with every effect on).
Measured by `cpu_cost_is_measured_and_inside_the_budget` on the development host (one core): worst case (8 voices x 32
oscillators, every layer and effect) about 16 % of real time, a typical patch (4 voices, 7 unison, hall and ensemble) about
4.5 %, idle about 1.5 %. An 800 MHz-class core is slower than the host; a rough scale-up is in `AGENTS.md`.

## Presets
285 original presets in ten categories: Drone 33, Bass 32, Pad 32, Lead 30, Impact 29, Texture 30, Choir 27, Arp 28, Pulse 22 (relentless
sequenced basses and arps in ARP mode) and Noir 22 (80s dark-synth and film-score pads, leads, a distant horn, risers and falls).
The last hundred use the parts of the engine the first bank left alone (the band-pass, high-pass and notch filter modes, the comb and
formant second filter, the B bank in other octaves and intervals, latched DRONE mode, key-synced LFOs, RANDOM, KEY, velocity and
aftertouch in the matrix, the hands in the expression slots) and each is set up so the five macros have something to act on: a
B bank chosen for MASS to bring in, an LFO or Evolve routed for MOTION, a delay time and an Abyss pitch chosen for DEPTH.
Settings only; none was heard by ear.

## Files
`src/apps/dread/`: `dsp.rs` (tables, filters, envelopes, LFOs), `fx.rs` (effects), `params.rs` (every control), `voice.rs`,
`engine.rs`, `viz.rs`, `ui.rs` (the screen), `browse.rs` (the preset bank view), `mod.rs` (app glue), tests in `dsp_tests.rs`, `tests.rs`, `preset_tests.rs`. Presets:
`tools/gen_dread.py`, `tools/dread_presets.py`, `assets/presets/dread.json`.
