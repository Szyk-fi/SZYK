# Presets

One preset sheet for every app that has presets. Hold **F2** for half a second (Tessera also opens it from a tap on the patch name) (a tap closes it again) and the sheet opens over
the app: category chips, a paged list, a letter filter, favourites, and **SAVE / INIT / RANDOM / MUTATE**. It looks the same in
every app and needs no panel of its own.

## Keys and touch

The Rove's own controls (code: `src/presets/keys.rs`, pure and tested; the shell only turns a command into a sheet event):

| Control | While the sheet is open |
|---|---|
| D-pad up / down | One row (hold: faster) |
| D-pad left / right | Previous / next page (5 rows a page) |
| L1 + D-pad left / right | Previous / next chip: ALL, MINE, FAV, RECENT one by one, then the categories |
| SELECT | Load the highlighted entry; the sheet stays open so another can be tried |
| L1 + SELECT, R1 | Close |
| Pads 1 to 4 | ALL, MINE, FAV, RECENT |
| Pads 5 to 8 | The four category chips on screen |
| Pads 9 to 13 | The five rows of the page: highlight and load |
| Pads 14 / 15, pad 16 | Previous / next page, SAVE |
| Encoder 1 / 2 (if fitted) | Category arrows / letter filter, as before |
| Tap a row | Select and load it; tap the star to favourite |

**MINE** is always on screen, second after ALL. It lists only the player's own saved entries, newest first (apps whose
store keeps no time list them in reverse save order). The sheet opens on MINE when the player has entries and the
current one is theirs. The title carries a count ("3 boards" in Pedalboard, "3 presets" elsewhere); an empty MINE says
"Nothing saved yet. Press SAVE". The category chips are a window of four that the arrows slide, so a category the
player invented is never unreachable. An entry that does not read back stays in the list greyed with the reason, and
the file it came from is written back as it was (an older or newer build's boards survive a SAVE). RENAME and DELETE
show when one of the player's own entries is highlighted; DELETE asks twice. SAVE of the same name in the same category
replaces it. Rows are 48 px high, chips and buttons at least 48 px, text at least 14 px (the USER tag too).
The sheet takes the keys while open: nothing reaches the app behind it. A play-surface app's L1 is blanked by the shell
except where the app answers `owns_shoulders()`; the sheet's L1 is read raw.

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
| Skyveil | generic, `assets/presets/skyveil.json` (20, from `tools/gen_skyveil.py`); also the last row of the app, PRESET (D-pad left and right, SELECT is the first). The app reads the same bank for the row and the panel's name and line, and writes its own `restore_params` (the `own_restore` arm of `szyk_host_methods!`) so a restored sound is not overwritten by the row's preset. See `docs/SKYVEIL.md`. |
| Monsoon | generic, `assets/presets/monsoon.json` (20 kits, from `tools/gen_monsoon.py`, six groups: Light, Deep, Rhythm, Place, Storm, Strange); also the last row of the app, PRESET (D-pad left and right, SELECT is the first kit), the same arrangement as Skyveil. The kit sets every other row, and the engine glides the room, the wind and the loudness (and applies a per-kit loudness trim, `KIT_TRIM`) so a switch does not click. See `docs/MONSOON.md`. |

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

## Wave 1, group C (branch `preset-w1c`)

| App | Presets | Path | Generator / source | Test |
|---|---|---|---|---|
| Trellis | 121 in 14 categories | generic (`assets/presets/trellis.json`) | `tools/gen_trellis.py` | `apps/trellis/preset_tests.rs`: key 60 held 2 s then released, peak band, per-category rules (pad and strings attack >= 40 ms, plucks and bells decay, organ and texture activity, arp and rhythm onsets, bass-band low energy), labels exist |
| Analog Drums | 116 whole-kit presets in 14 categories | generic (`assets/presets/analog_drums.json`) | `tools/gen_analog_drums.py` | `apps/analog_drums/preset_tests.rs`: a one-bar beat on all 16 voices, peak and RMS band (Utility exempt from the RMS floor), labels valid per kit |
| Pedalboard | 200 chains in 14 categories | native (`apps/pedalboard/presets.rs`, `PedPresets`) | `tools/gen_pedalboard.py` + `tools/pb_boards_{a,b,c,d}.py` (the boards), checked against `tools/pedal_catalogue.txt` (all 121 pedals) | `apps/pedalboard/preset_tests.rs`: the board's demo plucks for 6 s, then 6 s of silence; peak 0.04..0.95, rms >= 0.02, peak/rms <= 20, ring-out, differs from dry, Ambient / Shoegaze leave a tail, parameter and audio distance; a second test replays every board with the input gain 12 dB down and up (finite, bounded, not dead when soft, settles after the input stops) |
| Loom | none | - | - | a Loom preset is a whole project or a pattern, not a sound; see below |

Trellis: labels are the `CTLS` names; the Play Mode and Play Amount pair is set together (strum spread, arp order, pattern, harp rate). Player-owned controls (volume, key, tempo) are not in any preset.
Analog Drums: a preset is a kit choice plus voice dials (TUNE, DECAY, TONE, snap, LEVEL), globals, pan and mutes; loading resets every dial to the kit default first, so presets do not inherit the last one's changes.
Pedalboard: a preset is a whole board (up to 10 pedals in signal order, realistic chains: comp > drive > amp > cab > mod > delay > reverb; each with its controls, bypass state and the board's output level, width and mono switch). `PedPresets` loads one with `Scene::apply`, the same call as the eight scene slots, so the audio thread is untouched. User presets are saved to `<saves>/<save key>/presets_user.json` (per copy of the app, through `save_key`); `init` clears the board, `randomize` builds a 2..4 pedal board from different families, `mutate` nudges the knobs of the current board. Favourites are the shell's.
The effect banks are measured on one input (the plucked guitar), so the audio-distance test cannot hear differences in tail or modulation; two near-duplicates (Delay Into Reverb vs Reverb Into Delay, Fifths Delay vs Harmonised Echo, Harmony Sixths vs Thirds) were dropped rather than relaxed.
Pedalboard categories (200 boards): Country 15, Jangle & Surf 14, Blues 15, Classic Rock 14, Hard & Metal 15, Lead & Solo 14, Funk & Jazz 15, Shoegaze 14, Ambient 15, Psych & Space 14, Bass/Acoustic 14, Synth & Lo-Fi 15, Experimental 14, Looper Tools 12. The Loop Station boards load stopped: set its MODE to REC, then PLAY / DUB. Boards were generated as 235 candidates and pruned by the acceptance tests and by hand (near-duplicates, runaway feedback, a board that never settled); the old 145 boards are gone, user boards are untouched.

Preset sheet pictures for the three: `PORTAMAX_VERIFY=preset_sheet PORTAMAX_PRESET_APPS=trellis,analog_drums,pedalboard PORTAMAX_PRESET_PREFIX=fix18c cargo run --release --example slint_home_live -- --render-display DIR` (without the two variables it renders the original six, `fix16-`).

Loom was not done. Its saved unit is a whole 16-track project (`persist.rs`) and its audio is the instruments it plays over cables; a "preset" that replaces the project would wipe the player's work, and a pattern-level preset needs the sheet to say which track and pattern it loads into and to go through Loom's undo (`ctl.rs`). That is a design decision (pattern library into the selected pattern, with undo, per kit/track kind) before it is authoring work; the harness has no sequencer feature yet (event density per bar is in the plan but not in `features.rs`).

## Clouds and Beads (granular effects)

| App | Bank | Generator | Test |
|---|---|---|---|
| Clouds | 81 presets in 11 categories (`assets/presets/clouds.json`) | `tools/gen_clouds.py`, pruned with `tools/prune_bank.py` | `apps/clouds_preset_tests.rs` |
| Beads | 64 presets in 8 categories (`assets/presets/beads.json`) | `tools/gen_beads.py`, pruned with `tools/prune_bank.py` | `apps/beads_preset_tests.rs` |

Both are generic-path banks. The harness is `presets/granular_harness.rs`: every preset is played through the real processor with three inputs (a plucked riff, two noise bursts, a held chord), 4 s with the input and 6 s of silence, and must keep its peak in band, not lose the burst, release after the input stops, differ from its category neighbours (parameters and mean audio distance over the three inputs), and satisfy a per-category rule (reverbs leave a tail after the chord, loopers repeat the bursts, pitch shifters move the chord's centroid, rhythmic ones repeat the bursts, grain clouds stay busy on a held chord). Beads' Wavetable Synth presets are played by holding SEED with nothing patched. `PRESET_BANK_FILE=x.json cargo test clouds::preset_tests` tests a candidate bank.

Fewer than 100 each, on purpose: 128 (Clouds) and 117 (Beads) candidates were generated and every one that failed was dropped, not relaxed. Categories left with one preset (Beads Rhythmic, Beads Utility) were removed.
Engine facts the generators respect: stock Clouds has a dead zone at Density 0.47..0.53 (no grains, Stretch silent); stock Spectral is silent at low density; Kammerl's Spectral Cloud is silent and its Beat Repeat ignores the knobs (needs a trigger), so neither is used; Freeze and Trigger are performance controls and are not in presets. Presets never set input gain or routing.
Sheet pictures: `PORTAMAX_VERIFY=preset_sheet PORTAMAX_PRESET_APPS=beads,clouds PORTAMAX_PRESET_PREFIX=fix22 cargo run --release --example slint_home_live -- --render-display DIR`.

## Style banks: Rev2 and June-60 (100 each)

Both apps got 100 new presets in six style chips. Each new preset starts from one of the app's own original presets and moves it toward a genre or era; the purpose line says "in the spirit of" an artist or period. None of them is, or claims to be, anyone's actual patch, and none uses an artist's name as a preset name.

| Chip | Rev2 | June-60 | Spirit of |
|---|---|---|---|
| Berlin School | 17 | 17 | 70s sequencer music, long analog soundscapes |
| Synth-pop & New Wave | 17 | 17 | early and mid 80s synth-pop |
| Film & Cinematic | 17 | 17 | epic and dark synth film scores |
| House, Techno & Trance | 17 | 17 | classic club music, 90s trance |
| IDM & Ambient | 16 | 16 | 90s IDM, hazy electronica, ambient |
| Industrial & Dark | 16 | 16 | industrial, dark-wave, dark sci-fi |

- Rev2: `tools/gen_prophet.py` records every preset's settings; `D(base, ...)` copies a base preset and overrides some of them. The bank is now 212 presets (112 + 100). Program Volume of the new presets is set by `calibrate_prophet` as before.
- June-60: `tools/gen_june60.py` keeps the 12 original presets exactly (a test compares them with the old patch table) and appends 100 derived ones, each with the full set of controls. `Level` of the new presets is set by `calibrate_june60` (held peak 0.5). The June-60 has no effects, arpeggiator or second oscillator, so its sequence-style presets are tones meant to be played or sequenced, not self-playing patterns.
- Tests: `apps::prophet::preset_tests` (existing, now over 212) and `presets::wave1a_tests::june60_*` (new): every preset sounds, stays in the level band, falls silent after release, and differs from the others by parameters and, inside one chip, by audio features.
- The six style chips have no per-type rule (a "Bass" check, say), because one chip holds basses, pads, leads and drums together. The per-type rules still apply to the original categories.
- Nothing here has been heard by ear. Levels, release and distinctness are measurements.

## SYLPH (singing synthesizer)

79 presets in 10 categories (`assets/presets/sylph.json`): Lead, Soft, Deep, Child, Robot, Glass, Choir, Snap, Whisper, and Phrases (a voice, one of the 25 built-in sung lines and settings to suit it). Generated by `tools/gen_sylph.py` (syllable and phrase order from `tools/sylph_tables.txt`), checked by `apps/sylph/preset_tests.rs`: every preset is sung (key 60 held 2.5 s, then let go) through the real audio processor and must sound, stay in the level band, release cleanly and differ from the others. Letting go of a Phrases preset means turning Phrase to Off, as a player would. Not heard by ear.

## Emcee (rap-flow generator)
| App | Presets | Made by | Tests |
|---|---|---|---|
| Emcee | 107 in 7 categories (`assets/presets/emcee.json`) | `tools/gen_emcee.py` | generic bank checks (names, categories, labels); `apps::emcee` tests for the engine |

Each preset is a style plus a use (Straight, Pocket Deep, Hype Stack, Gate Machine, Sung Hook, Sparse Verse, Packed Bar). The purpose text is built from the numbers in the preset. Settings only; nothing was heard by ear.

## Plaits: reaching the presets, and Output MIX / SOLO

- **Reaching the 112 presets.** The shell's preset sheet opens from a hold of F2 (500 ms) or, since this change, from the **PRESETS** chip on the play screen of Plaits, Clouds, Beads, Rings, Elements and Braids. The chip sits in the bottom row beside FULL and MENU. It is the Rove screen's existing action chip (`RoveExtra::action = "PRESETS"`), and `slint_home_live` routes a tap on a chip with that text to the same `PresetEv::Open` an F2 hold queues. A simulator in a window, which has no F2 key, uses the chip.
- **What sounds twice.** Measured in `apps::plaits::mix_tests`: one pad press gates exactly one voice slot on every one of the 112 presets (a preset switches on no chord, arp or firmware-fade voice), and the mono and poly paths render the same waveform. What stacks is overlap. Poly is the default voice mode and no preset sets it, so each key owns a voice; slots keep their pitch after release, so the ADSR release and the low-pass gate's decay of the previous key ring under the next one. Playing key 12 then key 14, the old key's tail measured against the new key's own level: Modal Bell 0.10, Sub Saw Low 0.39, String Machine Chord 0.62, Dark Drone Pad 0.94, String Machine Pad 1.02. The second Plaits output is not mixed in (the bridge reads the main output only).
- **Output: MIX / SOLO.** A Plaits control: menu Voice, row Output; also the settings list and knob page 5 (with Voices). It is a saved parameter called `Output` (0 is MIX, 1 is SOLO). MIX is the default and is the signal exactly as before; a test hashes the legato run of six presets against the build that predates the option.
  SOLO lets only the newest key's voice speak: older voices fade out over 8 ms, and the newest key's own release still rings. The Chords layer is not restricted, since several voices are its point.
  In Mono mode the chord voices are left out. With one key at a time, SOLO equals MIX sample for sample. The factory bank carries Output at 0, so loading a factory preset returns to MIX; a preset may set it to 1, and a user preset keeps whatever was on the panel.

## Acid Lab (groovebox)
| App | Presets | Made by | Tests |
|---|---|---|---|
| Acid Lab | 110 in 10 categories (`assets/presets/acidlab.json`) | `tools/gen_acidlab.py` | `apps::acidlab::preset_tests`: every session is played from the top for 8 s through the real processor, stopped, and its tail measured by the shared harness (level 0.25..0.9, ring-out, parameter and audio distance between sessions) |

Acid Lab uses its own preset source (a session is the tempo, every knob, the bass and drum patterns and a song, not just knob
values), so the bank is not a generic bank. Categories: Acid House, Techno, Electro, Breaks, Trance, Hip House, Minimal,
Industrial, Downtempo, Italo Disco. Settings and patterns only; nothing was heard by ear.

## Circuits (a synth built from real parts)
| App | Presets | Made by | Tests |
|---|---|---|---|
| Circuits | 36 in 3 categories (`assets/presets/circuits.json`): each of the twelve collections as a new unit, a thirty-year-old unit and a unit warming up | `tools/gen_circuits.py` | `apps::circuits::preset_tests`: each preset loads through the generic backend, plays A4 through the real processor at a sane level, dies away on the release, and gives the pitch the part model predicts for its unit (measured from the audio, within 0.7 cent) |

A preset is a *unit*: a SERIAL (which physical instrument), an AGE, a TEMP, WARM-UP and CHAOS, and nothing else. It never moves the
level and never stores DRAMA (planned, off after every load). Categories: Fresh 4, Aged 4, Climate 4. The shared acceptance harness is not used at this milestone
because the units differ by cents of tuning, not by timbre; it takes over when the blocks arrive (M3). Settings only; nothing was heard by ear.

## Dread (cinematic synthesizer)
| App | Presets | Made by | Tests |
|---|---|---|---|
| Dread | 285 in 10 categories (`assets/presets/dread.json`) | `tools/gen_dread.py` with the tables in `tools/dread_presets.py` | `apps::dread::preset_tests`: each preset is played for 4 s (a chord for the arpeggios, a low note for drones, basses and impacts), released (a latched drone by its second key press, the three freezes switched off) and its 12 s tail measured by the shared harness (level 0.1..0.9, ring-out, parameter and audio distance within a category) plus a rule per category |

A generic bank: every control is a saved parameter, the bank's `init` names all of them (so a preset never inherits the one
before) and a preset names only what it sets. Categories: Drone 33, Bass 32, Pad 32, Lead 30, Impact 29, Texture 30, Choir 27, Arp 28, Pulse 22 (sequenced basses and arps in ARP mode) and Noir 22
(80s dark-synth and film-score colours: rain-soaked pads, a lonely lead, a distant horn, risers and falls). The generator
reads the control list from `src/apps/dread/params.rs`, so labels, ranges and choice lists cannot drift. The last hundred presets are
written with `N()` in `tools/dread_presets.py`, which refuses a preset whose macros would have nothing to act on (no B bank chosen for
MASS, no LFO or Evolve routed for MOTION, no delay time or Abyss pitch chosen for DEPTH); `P(..., xp={slot: route})` in
`tools/gen_dread.py` sets one of the four expression slots (9 to 12) where a preset wants a hand or the stick to do something else.
`PRESET_REPORT=<file>` writes the feature report with each preset's nearest neighbour in the whole bank. Nothing was heard by ear.

## Colossus (dual-layer polysynth)
| App | Presets | Made by | Tests |
|---|---|---|---|
| Colossus | 134 in 12 categories (`assets/presets/colossus.json`) | `tools/gen_colossus.py` | `apps::colossus::preset_tests`: the shared acceptance harness (sounds, peak 0.25 to 0.9, clean release tail, unique, category rules), no trade names, no inherited state |

A generic parameter bank (all 95 controls per preset). Categories: Brass 16, Strings 13, Pads 13, Keys 12, Leads 11, Bass 11,
Organ 9, Effects 9, Soundscapes 8, Noir 14, Neon 9, Menace 9 (the last three hold the 80s sci-fi noir and horror-score sounds: swelling
brass over strings, split-keyboard bass and lead, stabs and ostinato basses, drones, dissonant clusters). The generator works in plain units; the Master level is trimmed by the ignored test
`calibrate_colossus` so each chord peaks near 0.5 and the generator keeps those values on regeneration. Settings only;
nothing was heard by ear.

## Pomplemouse (twelve-model rack)
| App | Presets | Made by | Tests |
|---|---|---|---|
| Pomplemouse | 150 in 9 categories (`assets/presets/pomplemouse.json`) | `tools/gen_pomplemouse.py` | `apps::pomplemouse::preset_tests`: the shared acceptance harness (sounds, peak 0.15 to 0.9, clean release tail, unique), at least six per model, at least eight Songs with a pattern or arp, no trade names |

A generic parameter bank written in plain units (Hz, seconds, cents, choices by name) and converted with the app's own maths.
Categories: Keys 25, Bass 23, Leads 19, Drums 18, Songs 18, Arps 14, Textures 13, Pads 11, Voices 9. Songs carry a pattern, drum lanes, arp or FX.
Masters are trimmed by the ignored test `trim_the_levels` (held peak near 0.5). Settings only; nothing was heard by ear.
