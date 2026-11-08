# Presets

One preset sheet for every app that has presets. Hold **F2** for half a second (Tessera also opens it from a tap on the patch name) (a tap closes it again) and the sheet opens over
the app: category chips, a paged list, a letter filter, favourites, and **SAVE / INIT / RANDOM / MUTATE**. It looks the same in
every app and needs no panel of its own.

## Keys and touch

| Input | While the sheet is open |
|---|---|
| D-pad up / down | Move the selection (it loads when you press knob 2, or tap the row) |
| D-pad left / right | Previous / next page (7 rows a page) |
| Knob 1 turn | Previous / next category (ALL, FAV, RECENT, then the app's categories) |
| Knob 2 turn | Letter filter (ANY, A..Z) |
| Knob 2 press | Load the selected preset |
| Knob 1 press, R1, CLOSE | Close |
| Tap a row | Select and load it; tap the `+` / star to favourite |

Every target is at least 36 px high. The sheet takes the keys while open: nothing reaches the app behind it.

## Where things live (code)

* `src/presets/`: `mod.rs` (Session: native or generic backend), `bank.rs` (bank JSON, `label -> normalised value`), `browser.rs`
  (the list model: chips, paging, letter filter, favourites, recents), `store.rs` (per-copy user presets and favourites under
  `saves/presets/<copy>/`), `generic.rs` (drives any app through `instance_params` / `restore_params`), `features.rs` (the
  acceptance harness), `export.rs` (test helper that writes a bank from an app's current state).
* `assets/presets/<app>.json`: factory banks. Each preset carries a `category`, a `character` and a one-line `purpose`.
* `App::presets() -> Option<&mut dyn PresetSource>` is the native hook (Prophet, Hydra, Tessera). Apps without it are driven
  generically from their `instance_params`, so a bank only needs the labels the app already exposes. `base_id(shell_name)` maps an
  app's display name to its bank id (`Wisp` -> `wisp`, `June-60` -> `june_60`).
* Shell: `PresetSheet` in `examples/slint_common/preset_sheet.slint`; state and events (`PresetUi`, `PresetEv`, `preset_frame`) in
  `examples/slint_home_live.rs`.

## Migrated apps

| App | Source |
|---|---|
| Rev2 (Prophet) | native, `assets/presets/prophet.json` (112 presets) plus its 16 starting points, imported programs and user saves |
| Hydra | native wrapper over its own library, folders and favourites (stores not moved) |
| Tessera | native wrapper over its 330 programs and 16 user slots (stores not moved); each program has a derived character and purpose line (`apps/tessera/describe.rs`); the play screen's patch bar (name, prev/next, star) opens the sheet with a tap |
| Vocoder, June-60, Wisp (Bebot) | generic, `assets/presets/{vocoder,june_60,wisp}.json`; the original values are kept (tests assert equality with the old tables) |

User presets: SAVE stores the sound on the panel under the category being browsed (Prophet: one `.syx` per preset under
`saves/<copy>-presets/<category>/`). RANDOM and MUTATE never move loudness, pan or tuning.

## Prophet bank

| Category | Presets |
|---|---|
| Bass | 10 |
| Lead | 10 |
| Pad | 10 |
| Strings & Ensemble | 8 |
| Keys | 9 |
| Brass & Winds | 8 |
| Pluck | 9 |
| Bells & Mallets | 8 |
| Arpeggio | 10 |
| Texture & Drone | 8 |
| FX & Noise | 8 |
| Percussion | 8 |
| Organ | 6 |
| **Total** | **112** |

Original sounds written for this engine; none copies Sequential factory content. Regenerate with
`python3 tools/gen_prophet.py assets/presets/prophet.json`, then `cargo test calibrate_prophet -- --ignored` (sets each
Program Volume), then the acceptance test.

## Acceptance harness (`crate::presets::features`)

Each preset is played through the real audio path (held, then released). A preset fails when its peak is outside 0.1 to 0.9, it
does not release cleanly, it is too close to another preset in both parameter distance and audio-feature distance (a missing label
counts 0.5), or it breaks its category rule (for the Prophet: Bass centroid < 2200 Hz, Lead > 300 Hz, Pad attack >= 60 ms,
Percussion decay < 1.5 s, Pluck < 2 s, Arpeggio >= 2 onsets a second, Drone active >= 90 % of the time). New banks add a rules
function and call `features::violations`.

## Verify

`PORTAMAX_VERIFY=preset_sheet cargo run --release --example slint_home_live -- --render-display DIR` opens the sheet in six apps,
checks that it lists presets, that a tap on a row loads that preset, that the category arrow changes the category and that CLOSE
closes it, and renders 800x480 and 1600x900 pictures (`PORTAMAX_PRESET_DIR`, files `fix16-presets-<app>-<w>x<h>.png`).

## Wave 1B: Elements, Rings, Atlas (branch `preset-w1b`)

* **Elements** (`assets/presets/elements.json`, 100 presets, 12 categories) and **Rings** (`rings.json`, 68, 9 categories) use the generic
  path. Both are written by `tools/gen_<app>.py`. Elements' exciter levels are trimmed by `cargo test calibrate_elements -- --ignored`
  (re-run it after regenerating). Their tests are `elements::preset_tests` and `rings::preset_tests`, with per-category rules measured
  from the audio (ring-off ratios, bass centroid, and so on).
* Dropped on purpose, not padded: Elements' breath exciter (level changed 0.2 to 0.97 between identical renders), its Ominous model
  (never releases), and bowed or very quiet presets that missed the band; Rings' Mini-Elements bow, blow and waveform modes (they sustain
  after release), and resonators too quiet for a control-less level (Rings has no level knob, so its band is 0.08 to 0.95).
* **Atlas** (`assets/atlas/bank.json`, 103 patches built by `tools/gen_atlas.py` from a few architectures, plus the 7 original factory
  patches = 110) is native: `atlas_sheet.rs` is its `PresetSource`. The sheet lists factory, bank and the user's saved patch files
  (`saves/<key>/presets`, per copy). RANDOM and MUTATE skip level, gain, pan, tune and transpose. The level of each patch is its own
  `level` setting; `cargo test calibrate_atlas -- --ignored` trims it (run it, rebuild, then test). Test: `atlas::preset_tests`.
* `PORTAMAX_PRESET_APPS=a,b` and `PORTAMAX_PRESET_PREFIX` let the `preset_sheet` check cover other apps and name the pictures.

## Not verified by ear

Levels, categories and distinctness are measurements. Nobody has listened to the Prophet bank yet.

## Wave 1A: Braids, Plaits, Dexed

| App | Presets | Categories |
|---|---|---|
| Braids | 103 | Bass 11, Lead 12, Pad & Swell 10, Pluck & Keys 10, Bell & Mallet 10, Voice 9, Drums & Percussion 12, Noise & FX 10, Lo-fi & Digital 10, Wavetable 9 |
| Plaits | 112 | Bass 10, Lead 10, Pad & Strings 10, Keys & Plucks 10, Bells & Mallets 9, Voice & Speech 9, Chords 9, Drums 12, Noise & Texture 10, Arp & Rhythm 9, FM Patches 14 |
| Dexed | 96 factory (+ every other bank's voices as "Imported") | Keys, Mallets & Bells, Plucked, Bass, Organ, Strings & Pads, Brass & Winds, Leads, Percussion |

- Generators: `tools/gen_braids.py`, `tools/gen_plaits.py` (+ `tools/plaits_fm_picks.json`), `tools/make_dx7_extra.py` (also writes `assets/presets/dexed.json`).
- Bank field `first`: labels applied before the rest, in order. Plaits needs `["Firmware", "Engine"]` because the engine renames Harmonics/Timbre/Morph; without it the restore (alphabetical) would set the knobs under the wrong labels.
- Braids has no level control, so its peak band is 0.1 to 1.05 instead of 0.1 to 0.9. Braids ignores note-off, so every preset is a percussive envelope and passes the clean-release check; sustained drones are not offered.
- Plaits covers the stock firmware (24 engines, 14 of the 96 6-OP FM patches picked by measured difference). Arp presets keep a decay shorter than the step so each step retriggers.
- Dexed is a native `PresetSource` (`DexedApp`): Bank and Voice norms depend on the banks on disk, so a generic bank would break. The sheet lists the 96 factory voices by bank name and voice index (and checks the name), and the rest under Imported. Two new original banks (`dx7_presets/Factory ROVE Voices 2|3`, 32 voices each) were added next to the 32 of bank 1; the voices are FM recipes, not copies. A third-party bank in `dx7_presets/` appears under Imported.
- Dexed acceptance: audio-distance floor 0.01 (FM voices on one note differ in ways the seven features barely see); each voice is its own bank-and-voice label, and `make_dx7_extra.py` asserts that no two new voices share all their operator bytes.
- Tests: `src/presets/wave1a_tests.rs`. Verify: `preset_sheet` now also covers braids, plaits and dexed (`PORTAMAX_PRESET_IDS`, `PORTAMAX_PRESET_PREFIX`); pictures `progress-shots/fix18a-presets-*`.
- Not verified by ear: everything. Levels, categories and distinctness are measured only.
