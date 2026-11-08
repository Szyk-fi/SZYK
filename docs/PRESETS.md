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

## Wave 1, group C (branch `preset-w1c`)

| App | Presets | Path | Generator / source | Test |
|---|---|---|---|---|
| Trellis | 121 in 14 categories | generic (`assets/presets/trellis.json`) | `tools/gen_trellis.py` | `apps/trellis/preset_tests.rs`: key 60 held 2 s then released, peak band, per-category rules (pad and strings attack >= 40 ms, plucks and bells decay, organ and texture activity, arp and rhythm onsets, bass-band low energy), labels exist |
| Analog Drums | 116 whole-kit presets in 14 categories | generic (`assets/presets/analog_drums.json`) | `tools/gen_analog_drums.py` | `apps/analog_drums/preset_tests.rs`: a one-bar beat on all 16 voices, peak and RMS band (Utility exempt from the RMS floor), labels valid per kit |
| Pedalboard | 145 chains in 12 categories | native (`apps/pedalboard/presets.rs`, `PedPresets`) | `tools/gen_pedalboard.py`, checked against `tools/pedal_catalogue.txt` | `apps/pedalboard/preset_tests.rs`: the board's demo plucks for 6 s, then 6 s of silence; peak 0.04..0.95, rms >= 0.02, peak/rms <= 20, ring-out, differs from dry, Space / Delay / Ambient leave a tail, parameter and audio distance |
| Loom | none | - | - | a Loom preset is a whole project or a pattern, not a sound; see below |

Trellis: labels are the `CTLS` names; the Play Mode and Play Amount pair is set together (strum spread, arp order, pattern, harp rate). Player-owned controls (volume, key, tempo) are not in any preset.
Analog Drums: a preset is a kit choice plus voice dials (TUNE, DECAY, TONE, snap, LEVEL), globals, pan and mutes; loading resets every dial to the kit default first, so presets do not inherit the last one's changes.
Pedalboard: a preset is a whole board (up to 10 pedals in signal order, each with its controls, bypass state and the board's output level, width and mono switch). `PedPresets` loads one with `Scene::apply`, the same call as the eight scene slots, so the audio thread is untouched. User presets are saved to `<saves>/<save key>/presets_user.json` (per copy of the app, through `save_key`); `init` clears the board, `randomize` builds a 2..4 pedal board from different families, `mutate` nudges the knobs of the current board. Favourites are the shell's.
The effect banks are measured on one input (the plucked guitar), so the audio-distance test cannot hear differences in tail or modulation; two near-duplicates (Delay Into Reverb vs Reverb Into Delay, Fifths Delay vs Harmonised Echo, Harmony Sixths vs Thirds) were dropped rather than relaxed.
Preset sheet pictures for the three: `PORTAMAX_VERIFY=preset_sheet PORTAMAX_PRESET_APPS=trellis,analog_drums,pedalboard PORTAMAX_PRESET_PREFIX=fix18c cargo run --release --example slint_home_live -- --render-display DIR` (without the two variables it renders the original six, `fix16-`).

Loom was not done. Its saved unit is a whole 16-track project (`persist.rs`) and its audio is the instruments it plays over cables; a "preset" that replaces the project would wipe the player's work, and a pattern-level preset needs the sheet to say which track and pattern it loads into and to go through Loom's undo (`ctl.rs`). That is a design decision (pattern library into the selected pattern, with undo, per kit/track kind) before it is authoring work; the harness has no sequencer feature yet (event density per bar is in the plan but not in `features.rs`).
