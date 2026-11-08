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

## Not verified by ear

Levels, categories and distinctness are measurements. Nobody has listened to the Prophet bank yet.
