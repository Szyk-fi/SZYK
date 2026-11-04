# Rove patch book

Five patches from the "rove-patch-book/1" file (`docs/patch_book_source.json`, kept as received), built as real
saved Patches on the real apps. The source names Mutable-style modules as placeholders; this page says which real
app stands in for each, and what could not be mapped or set.

Bundled files: `assets/factory_patches/*.json` (made by `factory_patches::regenerate` with the Patch model:
`add_at`, `add_copy`, `Patch::link`, so every cable was accepted by the real buses). Source and tests:
`src/factory_patches.rs`.

## How they reach the user

`PatchBook::load()` (the shell's start) calls `patch::seed_factory(saves/patches)` once per folder: each bundled
patch is written as an ordinary file (`garden.json`, `acid-line.json`, ...; a free name is picked if one exists, a
patch of yours is never overwritten) and its id is recorded in `saves/patches/.factory-seeded`. The record is what
keeps a deleted patch deleted: a patch is written once, never again. A rename or edit is yours. To get one back,
remove its line from `.factory-seeded` (or all of them) and restart. Seeding is skipped when `PORTAMAX_SAVES_DIR`
is set (tests and the display audit use scratch folders and keep an empty start). `saves/` is git-ignored, so the
bundled copies live in `assets/` (compiled in with `include_str!`).

## Placeholder to real app

| Placeholder | Real app | Notes |
|---|---|---|
| Marbles | Marbles | real |
| Branches | Marbles T1-T3 (Coin Toss T model) in Garden; Pam's Workout channels in Beat Factory and Orch Shredder | no probability-splitter app; Pam's gives clock lanes with logic, Marbles gives random gates |
| Stages | Stages (copy) | Garden: Free LFO preset; Drift: Sequencer preset. Master clock and swing of Beat Factory: not mapped (Tempo owns the clock and has no saved settings) |
| Quantizer | none | no standalone quantizer app. Marbles and Turing Machine quantise their own notes; Plaits has Root/Scale (set to D Dorian in Garden). O&C has quantizers but is not used |
| Plaits | Plaits (copy) | real |
| Rings | Rings (copy) | real. It has no audio input, so "resonator on a stem" is not possible; used as a struck voice |
| Peaks | Peaks (copy) | Garden, Acid Line: A and B as envelopes. Beat Factory: A bass drum, B snare drum. One Peaks holds both processors, so "Peaks x2" is one app |
| Tides | Tides (copy) | LFO source, range Slow |
| Veils | the `Level` jack of each voice | every instrument has a `<App>: Level` CV input (a VCA); envelopes are cabled into it |
| Clouds | Clouds (copy) | Acid Line uses Looping Delay |
| Mixer | the device Mixer (a route, not a box) | cuts only: envelope and LFO apps are taken off the Mixer. Pan, stereo spread and "return at 30%" are not patch settings |
| Pad Sequencer | Turing Machine | a self-running sequencer with notes, pulses and an expander. Loom or Ledger are the real step sequencers, but they start empty, so they would be silent |
| Braids | Braids (copy) | real |
| Ripples | Vector Filter (copy) | resonant low-pass |
| Warps | Warps (copy) | real; only its carrier input (port 0) can be cabled from the map |
| Grids | Pam's Workout | clock/gate channels; no pattern-map generator (X/Y/density) exists |
| Elements | Elements (copy) | real |
| Frames | Tides (copy) | slow four-output CV in place of keyframes |
| Streams | not used | the real Streams app has no audio input, so it cannot compress or follow a bus |
| Stem Player | Slicer | needs a clip loaded from the SD card; none is bundled |

## The patches

Left to right in the map; every cable is real. Copies are numbered so no two patches share a name (`Plaits 2`, `Clouds 3`, ...).

**Garden** (generative): Marbles notes play Plaits 2 (Root D, Scale Dorian). Marbles T1/T3 trigger Peaks 2 (A to Plaits 2 Level, B to Rings 2 Level), T3 also triggers Rings 2 with X2 as its V/Oct, T2 is the Clouds 2 freeze gate. Tides 2 Out 1 and 2 drift Plaits Morph and Timbre, Stages 2 (Free LFO) drifts Clouds Position. Plaits goes through Clouds 2 (wet 0.40); Rings goes to the Mixer. Peaks, Tides, Stages are off the Mixer.

**Acid Line**: Turing Machine notes play Braids 2 (Csaw, Timbre 45%). Its Pulse triggers Peaks 3 (A to the filter cutoff, B to Braids Level); Exp CV adds to the cutoff. Braids goes to Warps 2 (Crossfold, internal oscillator off), which feeds Vector Filter 2 (Cutoff, Resonance, Drive set) and, as a return, Clouds 3 (Looping Delay, wet only, feedback 0.45).

**Beat Factory**: Pam's Workout channels fire the drums: Ch 1 Peaks 4 bass drum, Ch 2 and Ch 4 (fill lane) the snare, Ch 3 Plaits 3 (Hi-Hat engine, decay 0.25). Marbles X1 sets the hat level (ghost notes), Tides 3 breathes the hat decay. Peaks goes through Clouds 4 (wet 0.20, size 0.30).

**Drift Cathedral**: Marbles notes play Elements 2 (Bow 40%, Contour 60%), swelled by Marbles Y on its Level; it goes through Warps 3 (Crossfade) into Clouds 5 (Texture 0.60, Reverb 0.85, wet 0.50). Braids 3 (Sine/Triangle, Decay 90%) is triggered by Marbles T1 with Stages 3 (Sequencer) as V/Oct; Rings 3 (Damping 30%) is struck by T2. Tides 4 moves the Warps timbre and the Clouds position.

**Orch Shredder** (16 characters is the name limit): Slicer is cut by Pam's Workout (Ch 1 on Trig, Ch 2 on Level, the chop and mute gates) and fans out to three effects: Warps 4 (Vocoder, internal Saw carrier), Clouds 6 (Density 0.65, position scanned by Tides 5) and Vector Filter 3 (Resonance up, the brass resonance stand-in). Load stems into Slicer to hear it.

## Could not be mapped or set

- Starting settings are saved only for copies of apps (`PBox.params`, restored by `restore_params`). The installed apps Marbles, Turing Machine, Pam's Workout, Slicer have no copies, so Jitter 55%, Deja Vu 30%, Probability, the grid X/Y/density, BPM 128 and swing are not applied.
- Unit values the apps do not expose in their saved parameters were not applied: 40 s / 17 s / 29 s / 20 s / 45 s / 90 s cycle times, Peaks decay times in ms, ripple "30%" cutoff is only a position (shown as 241 Hz), Streams release, Rings "Chord 4" (Polyphony 4 was set), Braids "slow FM", Elements to Braids cross-fade amount (Warps' second input cannot be cabled from the map).
- Not in any app: Quantizer, Branches, Grids, Frames, Veils (Level jacks used), Ripples (Vector Filter), Stem Player (Slicer), Streams as bus compressor/follower, stereo panning, Mixer send/return levels.
- Found while building: a Vector Filter that feeds another effect goes silent (its Mixer level is its output gain, and an insert sets it to 0), so in Acid Line it ends the chain. A cable from a stopped Tides/Stages (or a never-opened source) used to carry nothing; `Patch::link` now builds and starts the source, as a note cable does.
- Orch Shredder is silent until a clip is loaded; the tests say so.
