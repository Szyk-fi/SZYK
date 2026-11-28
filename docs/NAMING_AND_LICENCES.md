# Naming and licences: every app against the product it resembles

> **2026-11-06: the owner reverted every name to the original.** The renames described below (module apps on 2026-11-05, the Plaits chain Fount, Spring, Oasis, and the look-alike apps the same day) are history; the shipped names are the original ones again, with the same ids. Decision and instruction: "Let's revert all the names to the original ones". Nothing below was deleted; read it as the record of what was tried and why.
>
> What changed on 2026-11-06: display names, audio and mod port names ("Plaits: Harmonics", "Mixer: Plaits Level"), factory patches, rigs, docs, manuals, tests, launcher search, the flavour registry, the licence rows and the site sources went back to the original names (only text; the icon family in `assets/mi_icons` and the flavoured screens are unchanged, and icon files keep the file names they have). Saves written in the renamed era are moved back once by `patch::legacy_names` (marker `saves/.names_v5`, backups `*.pre-rename5`); a folder that never saw a rename is left untouched. Not reverted, because they are not app names: in-app vocabulary the look-alike pass reworded (for example the Umbra algorithm names, the O&C firmware names "Original / Twin applets / Extended applets", Rev2 SysEx wording in the Rev2 app), and the descriptions' credit line "Built on open-source firmware by Emilie Gillet".
>
> **Trademark and licence, stated plainly.** "Mutable Instruments" is a registered trademark, and its owner's published guideline for derivative works (`vendor/eurorack/README.md`, "Guidelines for derivative works") asks that derivatives do not use the name "Mutable Instruments" and recommends not keeping the original module name. The names Plaits, Clouds, Rings, Braids and the others are the module names. Using them as app names is therefore against that guideline, and it carries a real risk in any public or commercial release (a takedown request, a store rejection, or worse). The open-source firmware code itself is licensed MIT (STM32 modules) and the hardware designs CC BY-SA 3.0, as documented in `docs/MI_MODULES.md` and shown in Settings > About > Licences; those licences are not affected by the app names and their notices stay. The same applies to the look-alike apps: names such as Rev2, Pam's Workout, Teletype, Ledger, Orca, Singularity, Starlab, Natural Gate and Turing Machine are names of other people's products or projects (the per-app findings are in `docs/NAMING_AND_LICENCES.md`). The owner has decided to use the original names anyway; this is a decision of the owner, not a legal clearance. Before any commercial release: ask for permission or rename again (this page and git history list every string: `git show 28e6fa3`, `6cf439e` and `8658796` are the rename commits, and `patch::legacy_names` already knows both name sets, so a later rename costs one table and one marker). Third-party attribution (Emilie Gillet, Lyle Mills, Matthias Puech and the rest in `assets/third_party/licences.tsv`) stays, and the credits / licence screen is unchanged.
>
> ### Names reverted on 2026-11-06
>
> | id | Name 2026-11-05 | Name since 2026-11-06 |
> |---|---|---|
> | `plaits` | Oasis (Fount, Spring) | **Plaits** |
> | `braids` | Ore | **Braids** |
> | `elements` | Reed | **Elements** |
> | `rings` | Cove | **Rings** |
> | `clouds` | Hail | **Clouds** |
> | `beads` | Mote | **Beads** |
> | `warps` | Shear | **Warps** |
> | `marbles` | Gust | **Marbles** |
> | `streams` | Sluice | **Streams** |
> | `stages` | Tier | **Stages** |
> | `peaks` | Ridge | **Peaks** |
> | `tides` | Spate | **Tides** |
> | `tides1` | Eddy | **Tides 1** |
> | `frames` | Trek | **Frames** |
> | `yarns` | Ford | **Yarns** |
> | `veils` | Mist | **Veils** |
> | `blinds` | Lake | **Blinds** |
> | `shades` | Ebb | **Shades** |
> | `kinks` | Shale | **Kinks** |
> | `links` | Fork | **Links** |
> | `ripples` | Strait | **Ripples** |
> | `shelves` | Terrace | **Shelves** |
> | `blades` | Ravine | **Blades** |
> | `ears` | Owl | **Ears** |
> | `black_hole` | Sinkhole | **Umbra** |
> | `hydra` | Basin | **Hydra** |
> | `june60` | Heath | **June-60** |
> | `ledger` | Furrow | **Ledger** |
> | `natural_gate` | Weir | **Natural Gate** |
> | `orca` | Lichen | **Orca** |
> | `pams` | Rill | **Pam's Workout** |
> | `prophet` | Butte | **Rev2** |
> | `singularity` | Quicksand | **Singularity** |
> | `soundfont` | Quarry | **SoundFont** |
> | `starlab` | Vale | **Starlab** |
> | `tinkertone` | Hearth | **Tinkertone** |
> | `turing_machine` | Oxbow | **Turing Machine** |
> | `kria (attic)` | Sedge | **Kria** |
> | `queen_of_pentacles (attic)` | Squall | **Queen of Pentacles** |
> | `rainmaker (attic)` | Backwater | **Rainmaker** |
> | `teletype (attic)` | Rune | **Teletype** |
>
> Unchanged all along: Norns, Grid, Arc, Arc Knobs, Dexed, O&C (kept at the time), and Mini-Elements is shown as **Mini-Elements** again (it was **Mini**).

Second naming pass (2026-11-05), after [MI_RENAME.md](MI_RENAME.md). The owner wants the product to ship without
look-alike names or trade dress of the things the apps were modelled on. Every manifest (94) and every other app in
`src/apps` was read for evidence and judged; this page is the record: the rule, the table, the names checked, the licence
audit (which apps carry copyleft code, with severity) and what was not done.

**Kept by owner choice.** Six of the apps this pass first renamed keep their original names: **Norns**, **Grid**, **Arc**,
**Arc Knobs**, **Dexed** and **O&C** (an earlier draft had Burrow, Plot, Tarn, Tarn Dials, Fjord and Outcrop). Their
manifests, descriptions, icons (none new), docs, patches, rigs and tests are as before this pass. Every other rename below
stands. The licence findings for Dexed, Norns and O&C (section 6) are unchanged by the decision. A saves folder that a
build with the interim names had already migrated is moved back by the same migration (section 7).

**Manifest ids, save folders (`saves/<id>/`), source file names and Rust identifiers did not change.** Display names,
descriptions, the strings the player reads, icons and the port names derived from the display name did.

## 1. The rule

An app was renamed and redesigned when one of these held, on evidence from its code, header, manifest or docs:

1. its name is a product name, a trademark, or a sound-alike of one (Rev2, June-60, Pam's Workout, Natural Gate; Norns was also judged this way and kept by owner choice);
2. its description names the product it copies ("monome", "Ableton Live", "Ornaments & Crimes", "DX7");
3. it reproduces a specific product's panel, vocabulary or parameter table (the 24-algorithm table of a glitch pedal;
   a module's front panel as the app's picture; a manufacturer's parameter name);
4. a different audio product of the **same category** already carries the exact name (Hydra, Singularity, Umbra).

An app was kept when its name is a descriptive or ordinary word and nothing in it follows a product. A kept name that
is shared with a product of a *different* function is noted in the table (a register search is advised), not changed.
Factual references ("inspired by", compatibility, credits) are allowed in docs, the licence screen and the credit
sentence, not as the app's name or in its launcher description. Open-source credit sentences follow the MI rule:
"Built on the open-source language and engine by ...".

## 2. The new names

Same theme as the module apps: the lay of the land (terrain, water, weather), one or two syllables, nothing that sounds
like the old name, none equal to an existing app, factory patch or dropped candidate. They sit in the launcher's own
categories (the icon frame follows the category).

| id | Old | New | Why this name |
|---|---|---|---|
| `pams` | Pam's Workout | **Rill** | a narrow channel, many of them side by side, each with its own pace |
| `june60` | June-60 | **Heath** | a warm, lush low growth: the chorus pad |
| `prophet` | Rev2 | **Butte** | a flat-topped hill of two layers |
| `orca` | Orca | **Lichen** | letters spreading across a surface, growing by rules |
| `turing_machine` | Turing Machine | **Oxbow** | a river loop that closes on itself, now and then cut off |
| `natural_gate` | Natural Gate | **Weir** | a low wall the water spills over, then falls away |
| `starlab` | Starlab | **Vale** | a valley holding an echo |
| `black_hole` | Umbra (Black Hole) | **Sinkhole** | the ground gives way and things fall in |
| `soundfont` | SoundFont | **Quarry** | where the sound is cut from |
| `ledger` | Ledger | **Furrow** | ploughed rows running to the horizon: pattern rows |
| `tinkertone` | Tinkertone | **Hearth** | the home, the early-80s family keyboard |
| `hydra` | Hydra | **Basin** | many streams run into one bowl |
| `singularity` | Singularity | **Quicksand** | a funnel that pulls the signal under (its fourth process is now **Collapse**) |
| `queen_of_pentacles` (shelved) | Queen of Pentacles | **Squall** | chaos as weather |
| `teletype` (shelved) | Teletype | **Rune** | marks cut into a standing stone |
| `kria` (shelved) | Kria | **Sedge** | stalks of different heights, each loop its own length |
| `rainmaker` (shelved) | Rainmaker | **Backwater** | taps in still water, each quieter |

## 3. Table A: apps renamed in this pass

"Conflict check" is the search of section 5 (KVR Audio, ModularGrid, VCV Rack library, Plugin Boutique); "none found" is
not a trademark clearance. Licence severity: none, low, medium, **HIGH** (see section 6).

| app (id) | modelled on | what resembled | decision | new name | conflict check | licence note |
|---|---|---|---|---|---|---|
| Pam's Workout (`pams`) | Pamela's Pro Workout (eurorack clock/gate/shape module) | name verbatim; the code header calls it "a clone of the core of" the module; channel/shape/logic vocabulary taken from its manual | rename, new icon, new description | **Rill** | none found (fuzzy search, no product named Rill) | clean-room from the manual; no code. none |
| June-60 (`june60`) | Roland Juno-60/106 (DCO polysynth with chorus) | name is a sound-alike of Juno-60; description said Juno-style; chorus I/II, DCO/HPF/VCF section order follow the Juno layout | rename, new icon, new description | **Heath** | none found as a synth | clean-room; the open-source Junos (KR-106, Juno 6 VSTi) are GPL and were deliberately not used. none |
| Rev2 (`prophet`) | Sequential Prophet Rev2 (two-layer polysynth) | name verbatim (a Sequential product name); description, messages and the preset list said Rev2/Sequential; "Osc Slop" is a Sequential parameter name | rename, new icon, new description | **Butte** | none found (Mesa dropped, see section 5) | own audio model; Rev2 SysEx layout is interoperability knowledge. none |
| Orca (`orca`) | Orca by Hundredrabbits (livecoding grid language) | name verbatim; the app runs the project's own engine | rename, new icon, new description | **Lichen** | none found | engine is MIT (vendor/orca), credited in the licence screen and the description. none |
| Turing Machine (`turing_machine`) | Music Thing Modular Turing Machine | name verbatim (a product name); description and code header cite the module; length positions and lock behaviour follow its manual | rename, new icon, new description | **Oxbow** | none found (Meander dropped) | clean-room from the manual. none |
| Natural Gate (`natural_gate`) | Rabid Elephant Natural Gate (dual low-pass gate) | name verbatim; HIT / CTRL vocabulary and the two-channel layout come from the module | rename, new icon, new description | **Weir** | none found | clean-room from the manual and reviews. none |
| Starlab (`starlab`) | Strymon StarLab (time-warped reverberator) | name verbatim up to a case change ("StarLab"); Texture / Infinite / Shimmer / Glimmer vocabulary; Strymon is a trademark | rename, new icon, new description | **Vale** | none found | clean-room from the manual. none |
| Umbra (`black_hole`) | Erica Synths Black Hole DSP 2 (24 algorithms) | the 24-algorithm table was "1:1 with the manual" (names and parameters); its names Hellraiser, Stalker, Ripper, Space Phaser, Havoc, Servo ... are Erica's. "Umbra" (the earlier rename) collides with Isobar Industries Umbra (eurorack), Orchestral Tools Umbra and ZenSound Umbra | rename, new icon, new description | **Sinkhole** | none found for Sinkhole | own DSP. none |
| SoundFont (`soundfont`) | SoundFont (a Creative Technology format name and mark) | an app named after a trademarked format | rename, new icon, new description | **Quarry** | none found as a sampler | TinySoundFont, MIT (credited). none |
| Ledger (`ledger`) | Polyend Tracker (hardware tracker) and the classic tracker format | not derived from Polyend's name or panel (the code header says layout and effects are our own). Renamed because "Ledger" is a well-known mark (Ledger SAS, hardware wallets) in the same class 9 and because the owner asked | rename, new icon, new description | **Furrow** | none found for Furrow | own code. none |
| Tinkertone (`tinkertone`) | Casio MT-40 / Casiotone home keyboards | "-tone" suffix echoes Casiotone; rhythm list follows the MT-40's; the code header says the look is original | rename, new icon, new description | **Hearth** | none found ("Hearth & Hollow", Pianobook/Spitfire, is a different name) | own synthesis. none |
| Hydra (`hydra`) | ASM Hydrasynth (commonly called "Hydra") and Dreadbox Hydra | same category exact-name conflict: three-oscillator wavetable hybrid with mod matrix, macros and arpeggiator | rename, new icon, new description | **Basin** | none found for Basin | own code. none |
| Singularity (`singularity`) | Sinevibes Singularity (multi-effect delay plugin) | same category exact-name conflict (a delay-based multi-effect); the fourth process was also called Singularity (now Collapse) | rename, new icon, new description | **Quicksand** | none found | own code. none |
| Queen of Pentacles (`queen_of_pentacles`) | Endorphin.es Queen of Pentacles (module name) | name verbatim; the app's own header already notes the module is a different thing (a drum voice) | rename, new icon, new description | **Squall** | none found | own code. none |
| Teletype (`teletype`) | monome Teletype (scripting module) | name verbatim; description named monome; ops and script layout (S1-S8, M, I, patterns) follow the module | rename, new icon, new description | **Rune** | none found | firmware is GPL-2.0: not copied; interpreter written from the public manual; scenes ours. low |
| Kria (`kria`) | monome Kria (Ansible) | name verbatim; parameter set and loop/probability model follow it | rename, new icon, new description | **Sedge** | none found | own code. none |
| Rainmaker (`rainmaker`) | Intellijel Rainmaker (16-tap pitched rhythm delay) | name verbatim and the same feature (16-tap pitched delay) | rename, new icon, new description | **Backwater** | none found | own code. none |

Also changed inside the renamed apps (terminology and trade dress):

* **Sinkhole**: the 24-algorithm table copied one manufacturer's manual. Hellraiser Delay is now Riser Delay (parameter Rise),
  Tap Tap Delay Twin Tap Delay, Phazed Delay Phase Delay (Phase Amount), Stalker Reverb Regen Reverb, Havoc Chorus Wild
  Chorus, Servo Flanger Dual Flanger, Ripper Rend (Tear), Space Phaser Twin Phaser, Drone Bank Drone Trio.
* **Vale**: Glimmer (a Strymon term) is now Sparkle (and Sparkle Band).
* **Butte**: Osc Slop is now Osc Drift; SysEx messages say "two-layer" instead of naming the maker.
* **Quicksand**: its fourth process was called Singularity, now Collapse.
  is still printed in the device line because that is what the hardware reports.
* Icons: 17 new icons in `assets/mi_icons/` (same 48-unit grid, one stroke weight, round caps, one colour, the category
  frame; the cv category gets a fifth frame, the diamond), drawn by `tools/make_mi_icons.py` (`ICONS2`), rasterised by
  `tools/rasterize_mi_icons.py`; `contact_sheet.png` shows all of them. Manifests carry `icon = "mi_icons/<id>.svg"`.
* Descriptions rewritten without product names for: the apps above, plus Studio, Retro, Controller and CV Tools.
* Launcher FIND matches names, descriptions and sections only; the old names are not aliases (same decision and reason as
  MI_RENAME.md section 4); a test pins it.

## 4. Table B: apps judged and kept

| app (id) | name | judgement |
|---|---|---|
| `norns` | Norns | kept by owner choice (judged a rename candidate: a monome product name; icon, description and tests unchanged) |
| `grid` | Grid | kept by owner choice (a monome product name, but also an ordinary word) |
| `arc` | Arc | kept by owner choice (a monome product name, but also an ordinary word) |
| `arc_knobs` | Arc Knobs | kept by owner choice |
| `dexed` | Dexed | kept by owner choice (the name of the plugin whose Apache-2.0 engine it runs; the engine is credited) |
| `oc` | O&C | kept by owner choice (the module's abbreviation; see the HIGH licence item in section 6) |
| `adsr` | ADSR | keep: generic term |
| `analog_drums` | Analog Drums | keep: kit names are neutral on screen (docs/DRUMS.md keeps the models); no samples |
| `arp` | ARP | keep: generic term |
| `atlas` | Atlas | keep: original meta-synth; the word is shared with Algonaut Atlas (sample organiser, a different function): low-medium, worth a register search |
| `bebot` | Wisp | keep: an original XY synth (docs/BEBOT.md: concept only, robot artwork original, patches new); already renamed from Bebot. KVR shows a "W^sp" plugin: low |
| `bloom` | Anemone | keep: already renamed from Bloom; no hit on KVR/ModularGrid/VCV |
| `cards` | Cards | keep: describes the I/O cards |
| `chance` | Chance | keep: describes a probability splitter; common word |
| `chop` | Chop | keep: "in the spirit of the SP-404" is only a code comment; the name is a verb; effects are generic |
| `chordsmith` | Chordsmith | keep: descriptive compound |
| `color_motion` | Color Motion | keep: descriptive |
| `constellation` | Constellation | keep: common word, original instrument |
| `controller` | Controller | keep: generic; description no longer names consoles' brands |
| `crowd` | Crowd | keep: descriptive |
| `cv_out` | CV Out | keep: descriptive |
| `cv_tools` | CV Tools | keep: description no longer cites Pam's |
| `dream` | Dream | keep: common word, original instrument |
| `face` | Face | keep: descriptive |
| `field` | Field | keep: descriptive |
| `files` | Files | keep: descriptive |
| `gesture` | Gesture | keep: descriptive |
| `keyboard` | Keyboard | keep: descriptive |
| `looper` | Looper | keep: generic category word |
| `loom` | Loom | keep: original polymetric sequencer; the word is common |
| `master` | Master | keep: descriptive |
| `memories` | Memories | keep: descriptive |
| `midi_learn` | MIDI Learn | keep: descriptive |
| `mixer` | Mixer | keep: descriptive |
| `mouth_drums` | Mouth Drums | keep: descriptive |
| `nebula` | Nebula | keep: original gravity simulation; the word is Acustica Audio's Nebula3/N4 (a convolution plugin, a different function): low-medium, worth a register search |
| `now_playing` | Now Playing | keep: descriptive |
| `orbit` | Orbit | keep: common word, original sequencer |
| `pads` | Pads | keep: descriptive |
| `projects` | Projects | keep: descriptive |
| `radio` | Radio | keep: descriptive |
| `retro` | Retro | keep: the cores are permissive (see section 6); the description no longer lists console brands (the in-app file-type labels still name the systems: functional, not branding) |
| `sample_hunter` | Sample Hunter | keep: descriptive |
| `samples` | Samples | keep: descriptive |
| `scale_snap` | Scale Snap | keep: descriptive |
| `scope` | Scope | keep: descriptive |
| `settings` | Settings | keep: descriptive |
| `slicer` | Slicer | keep: descriptive |
| `sorter` | Sorter | keep: descriptive; the neural nets are ours (tools/npu) |
| `studio` | Studio | keep: description said "a small Ableton Live": rewritten; a clip-launch grid is a feature set, not trade dress; colours are ours |
| `swarm` | Swarm | keep: common word, original instrument |
| `tempo` | Tempo | keep: descriptive |
| `theremin` | Theremin | keep: the instrument's generic name |
| `tuner` | Tuner | keep: descriptive |
| `vector_filter` | Vector Filter | keep: descriptive |
| `vistas` | Vistas | keep: original generative instrument; its header only says it is in the same family as scape libraries |
| `vocoder` | Vocoder | keep: descriptive |

Already renamed in the first pass (MI_RENAME.md; table there): Plaits -> Spring (Fount in the first pass), Braids -> Ore, Elements -> Reed, Rings -> Cove, Clouds -> Hail, Beads -> Mote, Warps -> Shear, Marbles -> Gust, Streams -> Sluice, Stages -> Tier, Peaks -> Ridge, Tides (2018) -> Spate, Tides (2013) -> Eddy, Frames -> Trek, Yarns -> Ford, Veils -> Mist, Blinds -> Lake, Shades -> Ebb, Kinks -> Shale, Links -> Fork, Ripples -> Strait, Shelves -> Terrace, Blades -> Ravine, Ears -> Owl.
Their alternate firmwares keep their authors' own names (Parasite, Sheep, Palette, Kammerl, qiemem, Dead Man's Catch, Mini).

Other apps in `src/apps` with no manifest in `apps/` (shelved in `attic/` or used as libraries): Skins (drum synth; keep, the
TR-808 mention is a code comment), Prism ("in the spirit of" a looper pedal; keep, generic name), Hum, Voltage, Synth,
Sample Drum, Madness, Forge, Oracle (own work, generic names; not judged for conflicts), plus Teletype, Kria, Rainmaker and
Queen of Pentacles above. Attic manifests were renamed and given icons; attic sources had their strings renamed.

## 5. Names checked

Search method as MI_RENAME.md section 3: for each candidate an exact-name search restricted to kvraudio.com,
modulargrid.net, pluginboutique.com and library.vcvrack.com, 2026-11-05 (the search engine is fuzzy; "none found" means no
audio product of that exact name turned up). Not a register search (USPTO, EUIPO, DPMA, PRH classes 9, 15, 41) and not an app
store check: **do that before a commercial release.**

Used (none found): Rill, Heath, Butte, Lichen, Oxbow, Weir, Vale, Sinkhole,
Quarry, Furrow, Hearth, Basin, Quicksand, Squall, Rune, Sedge, Backwater. Closest neighbours, all low risk: "Heath"
are very common words; "Sinkhole" and "Squall" appear only as words in forum text.

Dropped after a hit: **Meander** (PurrSoftware Meander for VCV Rack; Noise Lab Meander module), **Halo** (Behringer Halos),
**Mesa** (4ms Mesa module, Venomode Mesa, Umlaut Audio MESA, the Mesa/Boogie brand), **Glade** (Audio Imperia Glade),
**Thicket** (a polyphonic modular synth "thicket" in beta on KVR), **Switchback** (JHS Switchback pedal), **Undertow** (Ferry
Island Undertow module, Orcas Audio Undertow reverb, Psychic Modulation Undertow), **Maelstrom** (Sognage module, Dark Process
Industries for VCV), **Drizzle** (Likaon Drizzle module), **Cloudburst** (Strymon Cloudburst reverb), and the earlier
**Umbra** (Isobar Industries Umbra module, Orchestral Tools Umbra, ZenSound Umbra).

## 6. Licence audit: what could block a closed commercial release

The code is MIT (`LICENSE`). Nothing below was removed. Severity: **HIGH** blocks a closed release until resolved;
medium needs an action at release; low is a record.

| severity | what | where | detail and what to decide |
|---|---|---|---|
| **HIGH** | Slint GUI toolkit (GPL-3.0-only OR Royalty-free OR commercial) | `Cargo.lock`: slint, i-slint-* 1.18.0 | A closed binary cannot use the GPL option. As far as the licence text read in `licences.tsv` and Slint's published terms go, the Royalty-free option covers desktop, mobile and web apps and an embedded device (this one uses the linuxkms backend) needs Slint's commercial licence. **Verify on slint.dev and choose before shipping.** |
| **HIGH** | O&C: O&C, Hemisphere and Phazerville firmware | `vendor/o_c`, `o_c_hemi`, `o_c_phaz` (`NOTICE.md` in each) | No top-level licence upstream; 35 / 40 / 74 source files have no licence header; the maintainers' own page says the bundle is GPLv3 as shipped (the SH1106 driver is GPL-3.0-derived). The GPL files (`OC_DAC.cpp`, the SH1106 driver, the Grids data) are **not** in this repo and the DrumMap applet is removed, but MIT cannot be shown for the unlabelled files. Ask the maintainers to confirm, or drop O&C from the release. |
| medium | Game_Music_Emu | `vendor/gme` (LGPL-2.1-or-later) | Static linking in a closed binary needs the relinking offer (object files or a shared library) and the notice. |
| medium | Retro emulator cores and MAME-derived tables (Neo Geo core re-checked 2026-11-07: own core on MIT / BSD-3 parts; FBNeo non-commercial, gngeo GPL and MAME as a whole GPL are not used; Geolith BSD-3 is the fallback) | `docs/RETRO.md`, `licences.tsv` core/mame rows | Cores are MIT / Apache / BSD; the Neo Geo tables are BSD-3-Clause files of MAME (MAME as a whole is GPL; only those files were used). The licences are fine; games, BIOS images and console trademarks are the player's and not shipped (`roms/` is not tracked). |
| low | Dexed engine | `vendor/dexed` | Apache-2.0 files only (Dexed); the GPL-3.0 rest of Dexed (plugin shell, Mark I and OPL engines) is not included; keep `NOTICE.md`. |
| low | Rune (Teletype) | `src/apps/teletype.rs`, `teletype/` | The module's firmware is GPL-2.0: no code copied, the interpreter was written from the public manual. Evidence of clean-room is the manual only; scenes are ours. |
| low | Norns | `src/apps/norns/`, `assets/norns/code` | norns software is GPL-3.0: no code included (own host and Lua prelude, own PolyPerc/softcut-like engines); the 133 bundled scripts are ours; a user's scripts keep their own licences. |
| low | Heath (Juno-style) | `src/apps/june60.rs` | The two open-source Junos are GPL; deliberately not used; clean-room. |
| low | Alternate firmwares | `vendor/alt` | Parasites, Kammerl, qiemem, Dead Man's Catch, Mini are MIT; Palette has 8 headerless files that rest on the README's general MIT statement; the GPL-3.0 Grids files of Marbles Truchets/Symbiote are not built. |
| low | Eurorack AVR code | `vendor/eurorack` | The AVR projects are GPL-3.0 and not built; the STM32 modules are MIT; the module hardware designs are CC-BY-SA-3.0 (no code); the apps that model them carry no firmware. |
| low | MPL-2.0 crates | symphonia-*, option-ext | File-level copyleft, no change to the files: notice only. |
| low | Third-party data | `dx7_presets/Giorgio Robino/PERCDANZ.SYX` | A tracked patch bank by a third party with no licence recorded. Find the terms or remove it. |
| low | Neural networks | `assets/npu` (Sorter, Mouth Drums, chords, gesture) | Trained in-house by `tools/npu`; training-data provenance was not audited here. Camera models are Apache-2.0 / MIT (`assets/camera/ATTRIBUTION.md`). |

## 7. Old saves

The saves chain has four steps, each with its marker and backup suffix: `.names_v1` Plaits -> Fount (`.pre-rename`),
`.names_v2` Fount -> Spring (`.pre-rename2`), `.names_v3` Spring -> Oasis (`.pre-rename3`; Plaits, Fount and Spring all map to
Oasis), and this pass, `patch::legacy_names::migrate_root_v4` (marker `saves/.names_v4`, originals kept as
`<file>.pre-rename4`). `migrate_all` runs them in order, so a folder at any earlier stage (Plaits-era, Fount-era, Spring-era,
Oasis-era, or never migrated) ends on the current names in one run. The v4 pass rewrites the old names in every `*.json` under the saves folder, in
values and keys: app boxes, cable ends, mod ports ("Pam's Workout: Ch 1" to "Rill: Ch 1"), Mixer strips, copies
("Ledger 2"), note routes ("Ledger T3"), channels ("Natural Gate Ch2"). Names that are also ordinary words (Orca,
Ledger, Hydra, SoundFont) move bare only in an app field (`app`, `from`, `to`, `copy_of`, `voice`, `instrument`, `mixer_cut`),
so a setting whose value is the word "Grid" is left alone. "Black Hole" (what Umbra replaced) maps to Sinkhole too. The six kept apps are not in the table;
the table also maps the interim names Plot, Tarn, Tarn Dials, Outcrop, Burrow and Fjord back to Grid, Arc, Arc Knobs, O&C, Norns and
Dexed, for a folder an earlier build of this branch had already moved. Tests: `patch::legacy_names::tests` (one per stage). Factory patches and `rigs/*.json` were rewritten in place.

## 8. Not done

* No trademark-register or app-store clearance; the web search is fuzzy (section 5).
* The firmware inside O&C still prints its own splash and menu text ("Ornaments & Crimes", "Hemisphere Suite",
  "Phazerville Suite" in `vendor/o_c*/fw/*`, about six strings) because they are the vendored authors' code; patching them
  is one line each if the owner wants it (add to `vendor/o_c/PATCHES.md`). The on-screen picture is still the module's
  panel (four buttons, two encoders): a trade-dress copy the owner may want redrawn.
* Lichen still speaks the Orca language: its glyphs and operators must stay or existing `.orca` files stop working.
  The kept apps still carry their product-derived names by owner choice (section 3 note).
* Terminology not changed because it is generic or functional: Butte's layer/split/stack, Heath's Chorus I/II, Weir's HIT,
  Vale's Texture/Infinite/Shimmer, Oxbow's Locks, the Retro file-type labels (NES, SNES ...), the Push 2 layer ("Ableton Push 2"
  is the device's USB name), "monome arc 2" device strings.
* Not regenerated or only text-renamed: `site/showcase.html` screenshots (they show the old names and panels) and the
  `site/js` runtime; `site/native/src` and the HTML/py text got the string rename.
* Developer documents keep the old names as provenance (`PROPHET.md`, `REV2_*.md`, `POLYEND.md`, `BEBOT.md`, `RETRO.md`,
  `DRUMS.md`, `MI_*.md`, `AGENTS.md`), as do code comments, file names and identifiers.
* Nebula, Atlas and the other kept names that share a word with a different product were not renamed (section 4).

## 9. Trademark and licence flags for the apps added 2026-11-07

None of these is a legal clearance; each is a flag for the owner before any public or commercial release. Detail lives in the doc named in the last column.

| App | Flag | Risk | What to do before release | Doc |
|---|---|---|---|---|
| Module apps (Plaits, Braids, Clouds ... 24 apps) | "Mutable Instruments" and the module names are trademarks; the maker's derivative guideline asks derivatives not to use them. The firmware (MIT) and hardware (CC BY-SA 3.0) licences are fine, names are not covered. The launcher line "after Mutable Instruments X" is factual attribution and sits behind `manifest::SHOW_ORIGINAL_NOTE`. | high | ask permission or rename again (one table, `patch::legacy_names`) | `MI_RENAME.md` |
| Trellis | Functionally inspired by a chord-keyboard synthesizer ("Orchid"-style). Name, labels, look and 24 sounds are original; the four-plus-four button arrangement and the Simple / Advanced / Free play styles are our reading of a commercial product. | medium (trade dress) | rights review of the pad arrangement; keep the name Trellis; never use the other product's name in UI or store text | `ORCHID_STYLE_PARITY.md` |
| Pedalboard | 36 pedal models "inspired by" named boutique pedals (families of overdrive, fuzz, delay, modulation; several Chase Bliss Audio designs: hidden layers, ramps, sweeps). The UI uses our own model names; the docs name the originals only as inspiration. Control sets of the Chase Bliss-style pedals follow what the maker documents; colourways and enclosures may resemble known trade dress. | medium to high (trade dress, product names in docs) | rights review of the seven enclosures and colourways; keep original product names out of the UI, store text and marketing | `PEDALBOARD.md` (section "Trademark and trade dress") |
| Neural Amp | Guitar amp / neural capture / cabinet-IR rig. Built-in amps are our own filter and waveshaper models "inspired by" classic amps, not captures. Inference uses open-source NAM and RTNeural code (licences in `assets/third_party/licences.tsv`); NAM and AIDA-X model files the user loads keep their own licences. "Neural DSP", "Neural Amp Modeler" and "AIDA-X" are other people's names and appear only in docs as inspiration. | medium | no brand names in UI; check each bundled model and IR for redistribution rights (none are bundled from third parties today; the capture library only reads files the user puts on the card, has no network client, and its `nam/README.txt` tells users that captures carry their own licences, TONE3000 and similar included) | `AGENTS.md` (Neural Amp entry) |
| Retro: Neo Geo | In-house core on MIT / BSD-3 parts (68000 `m68k`, Z80, YM2610 via `ymfm-sys`, MAME `neogeo.cpp` as reference only, no code copied). FBNeo (non-commercial), gngeo and MAME as a whole (GPL) are not used; Geolith (BSD-3) is the fallback. No BIOS or game ROM is bundled or committed; the owner supplies dumps. "Neo Geo" and "SNK" are trademarks and the BIOS and games are copyrighted. | medium | keep shipping without ROMs/BIOS; avoid SNK/Neo Geo logos; explain that users bring their own dumps | `RETRO.md`, `PERMISSIVE_SOURCES.md` |
| Drum machine / acid bass (Analog Drums) | Models of the TR-808 / TR-909 / TB-303 circuits; "Roland", "TR-808", "TR-909", "TB-303" are Roland trademarks. Knob names follow the originals' functional labels; the UI uses our own look. | medium | keep Roland names in docs as descriptions only; no Roland logos or panel copies | `DRUMS_AUDIT.md` |
| Podcast | A podcasting desk (record, pads, cleanup, mastering to a loudness target). In-house DSP: BS.1770-4 loudness (published standard), spectral noise reduction on `rustfft` (MIT / Apache-2.0, already a dependency), WAV via `hound` (Apache-2.0, already a dependency). No model, sample or code from RNNoise, DeepFilterNet, Krisp, Accusonus, iZotope, Adobe or Muse Hub; they are named in the docs as what it is compared with. Factory pads are synthesised. | low | none | `PODCAST.md` |
| Studio | Clip-launch grid and arrangement are feature sets, not trade dress; the description no longer names the product it resembles. | low | none | `STUDIO_AUDIT.md` |

## Neo Geo zip cartridges
The zip reader in src/apps/retro_zip.rs is our own (about 150 lines) on `flate2` (MIT or Apache-2.0, already a dependency for .vgz). No zip crate was added, so nothing new to clear.
