# The module apps: names, icons, attribution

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

The 24 apps that began as eurorack-module firmware (or as a model of a module) used to carry the module's product
names and the module's logo tiles. They now ship under one family of names and one family of icons made for this
project. This page is the record: the theme, every old and new name, the checks, the licence rule, what the code
does with old saves, and what is not done.

**Ids never changed.** `plaits` is still `plaits` in `apps/`, in `saves/<id>/`, in `vendor/`, in the source. Only the
display name, the description, the icon and the strings the player reads changed.

## 1. The theme: the lay of the land

Rove is a pocket instrument you roam with. Every module app is a place or a force in the country you walk through:
a spring, a cave, a hailstorm, a ford, a ridge. The name says what the app does by what that thing does in the
landscape (a gate holds water back, a strait pinches a flow, a terrace is a shelf cut into a hill), each is one or
two syllables, reads at 16 px in a list, and none is a sound-alike or a translation of the old name.

| Group | Landscape | Apps |
|---|---|---|
| Voices (instrument) | where sound comes from | Oasis, Ore, Reed, Cove |
| Textures and shapers (effect) | weather and rock | Hail, Mote, Shear, Sluice, Strait, Terrace, Ravine |
| Moving water (sequencer) | things that flow and come round again | Gust, Spate, Eddy |
| Ground and trail (utility) | the ground you stand on, and the way across it | Tier, Ridge, Trek, Ford, Mist, Lake, Ebb, Shale, Fork, Owl |

The groups are the launcher's own categories, so the icon frame (section 5) and the name group agree.

## 2. The mapping

"Conflict check" is the result of the search described in section 3. "none found" means no audio product of that
name turned up in the searches; it is not a trademark clearance.

| id | Old name | New name | Function | Why this name | Conflict check |
|---|---|---|---|---|---|
| `plaits` | Plaits (then Fount, then Spring) | **Oasis** | macro oscillator, 24 engines | green ground where water comes up: one source, many voices | no synth, oscillator or eurorack module of this name found; the band Oasis and a few unrelated audio items exist, see section 3b |
| `braids` | Braids | **Ore** | macro oscillator, 47 models | raw material you shape into a timbre | none found (a short name: "OR", "Ore-Some Volts" are unrelated) |
| `elements` | Elements | **Reed** | bowed, blown, struck physical model | the thing you blow, bow or strike | none found as a product (moForte sells "Reeds" bundles, plural) |
| `rings` | Rings | **Cove** | modal / string / FM resonator | a hollow that rings when struck | none found |
| `clouds` | Clouds | **Hail** | granular processor | grains falling, no two alike | none found |
| `beads` | Beads | **Mote** | granular, delay, wavetable | a speck with its halo and echoes | none found |
| `warps` | Warps | **Shear** | cross-modulation of two sources | two layers sliding on each other | no product; "Shear Electronic" is a vendor name, low risk |
| `marbles` | Marbles | **Gust** | random rhythm and melody | chance in bursts | none found |
| `streams` | Streams | **Sluice** | dual dynamics gate, compressor | a gate that holds water back | none found |
| `stages` | Stages | **Tier** | six-segment envelope / LFO / sequencer | stacked levels, one per stage | none found |
| `peaks` | Peaks | **Ridge** | two function generators, drums | two summits on one line | none found; "Ridge Sound" is a vendor, low risk |
| `tides` | Tides (2018) | **Spate** | four related slopes | a sudden rise, then the fall | none found (an uncommon word; see section 6) |
| `tides1` | Tides (2013) | **Eddy** | one slope generator, four outputs | a current winding round on itself | none found |
| `frames` | Frames | **Trek** | keyframer, four-channel VCA mixer | a path through waypoints | none found |
| `yarns` | Yarns | **Ford** | MIDI to CV, polyphonic | the crossing between two banks | none found in audio; Ford is a famous car mark in another field |
| `veils` | Veils | **Mist** | quad VCA | density thinning out, four at once | none found |
| `blinds` | Blinds | **Lake** | quad polarizer, ring modulator | a reflection that inverts | none found |
| `shades` | Shades | **Ebb** | triple attenuverter | level falling away and through zero | none found; Synthfox "EBB & FLOW" is a different name, low risk |
| `kinks` | Kinks | **Shale** | rectifier, logic, noise, sample and hold | broken, stepped, layered rock | none found |
| `links` | Links | **Fork** | multiple, summer, mixer | one stream, three ways | none found |
| `ripples` | Ripples | **Strait** | four-pole resonant filter | a pinched channel with the resonance in it | none found |
| `shelves` | Shelves | **Terrace** | equalizer, shelves and bands | a shelf cut into a hillside | none found |
| `blades` | Blades | **Ravine** | dual filter with overdrive and folding | two cliffs and the cut between them | none found; "Ravine DSP" is a vendor, low risk |
| `ears` | Ears | **Owl** | contact mic, envelope follower, gate | it listens | none found |

Alternate-firmware names are unchanged except the one that carried a module name: **Parasite**, **Sheep**, **Palette**,
**Kammerl**, **qiemem**, **Dead Man's Catch** are their authors' own names. Lyle Mills' firmware, released as
"Mini-Elements", is listed as **Mini** (the row, the mode names, the licence screen); the credit to Lyle Mills stays.

### Names looked at and dropped

Found in the same searches, so not used: **Lode** (a free Lode synth for Ableton Live and Push 3), **Grotto** (Grotto,
The Lower Rhythm, KVR), **Scree** ("Scree Swarm" synth beta on KVR), **Swell** (Intellijel Swells reverb, one letter
away), **Dawn** (Dawn reverb, Wave Alchemy), **Gorge** (Gorge Bass Resonance, Austral Tone), **Gravel** (gravel bit
crusher, Taiga DSP), **Contour** (several plugins), **Relief** (Relief, Feld Audio; Relief EQ), **Cairn** (Instruo
carn module), **Canyon** (After Later Audio Canyon), **Delta** (many modules), **Fault** (Unfiltered Audio Fault),
**Silt** (Silt synth, Tunary Instruments), **Fog** (Fog Convolver, AudioThing), **Trail** (Trails modules by Earthlink
and Bela, Fracture Sounds), **Ferry** (knob.farm Ferry module), **Flume** (the artist), **Cascade** (NullPath Cascade),
**Rapids** (RAPID synthesizer, Parawave), **Waymark** (Waymaker, Aqeel Aadam Sound). Also avoided: any name that is
already a factory patch (Dusk, Flint, Haze, Echo, Ember, Tide) so a patch and an app never share a name.

## 3. How the names were checked, and the limits

For every candidate a web search was run against the places an audio product of that name would show up (KVR Audio,
ModularGrid, the VCV Rack library, Plugin Boutique, plus an open web search), 2026-11-05. A hit on the exact name for a
synth, effect or eurorack module made the name drop out (list above). What this is not: a search of a trademark
register (USPTO, EUIPO, DPMA, PRH in classes 9, 15 and 41), a check of app stores, or a check of what the words mean
in languages other than English. **Do that before a commercial release.** A short list of names the searches could
not tell apart from noise is in section 6.

## 3b. The name Oasis

The owner renamed the Plaits app from **Spring** to **Oasis** on 2026-11-05 (id `plaits` unchanged; Plaits, Fount and
Spring all map to Oasis in old saves, section 6). Searched 2026-11-05 with an open web search for the places an audio
product of that name would turn up (KVR Audio, ModularGrid, the VCV Rack library, Reason Rack Extensions, general
synth/plugin/eurorack terms). The search tool returns mostly loosely related pages, so "found nothing" is weak evidence:

* **No synth, oscillator, plugin or eurorack module named just "Oasis" turned up** in any of those places.
* **Things that carry the word, none of them a competing voice product:**
  * the band **Oasis** (the Manchester band), by far the best-known use of the word; it matters for search noise and
    for any marketing that touches music, not as a product in the same class;
  * **Frequency Oasis**, a developer name on KVR Audio and itch.io (the word is part of a studio name, the products
    carry other names);
  * **Oasis 0.14**, an old BeOS audio program (an archive listing, no sign it is maintained or sold);
  * **Gator Frameworks "Synth Oasis 32"**, a keyboard stand/case product (accessory, a keyboard-support item, not an instrument);
  * **Parsec 2 "Dream Oasis"**, a Reason ReFill sound set (the word inside a longer name).
* **Inside this project** nothing else is called Oasis (no app, patch, block or factory patch).

**Risk: low to medium.** The word is common, has a clear meaning (water in dry ground) that fits the theme in section 1
and suits the icon, and no direct audio-product conflict showed up. The weak points are search noise (the band; people
searching "Oasis" for music will find the band first) and that a common English word is a weak trademark and may
well be registered by someone in classes 9, 15 or 41 by a party the web search cannot see. The word was also not run
through a trademark register or app stores. Accepted for now; do the register search in section 3 before a commercial
release. If it must change again, `git show` of the Spring to Oasis commit lists every touched file.

**The icon.** `assets/mi_icons/plaits.svg` (ring frame, water welling up from one source and fanning out) still fits
an oasis: a source of water in open ground. Kept as is, name comment updated.

## 3a. The name Spring (superseded by Oasis, section 3b)

The owner renamed the Plaits app from **Fount** to **Spring** on 2026-11-05 (id `plaits` unchanged); the same day the owner chose **Oasis** instead (section 3b). Kept as the record of why Spring was dropped as a display name: it is the standard word for a spring reverb. Searched the same
way as section 3 (KVR, ModularGrid, VCV Rack library, an open web search):

* **No synth, oscillator or eurorack module is named just "Spring".** No macro oscillator or voice product turned up.
* **"Spring" is the standard word for a spring reverb**, and products carry it in their names: Befaco Spring Reverb,
  Doepfer A-199 Spring Reverb, Erica Synths Black Spring Reverb, Music Thing Modular Spring Reverb, Behringer Spring
  Reverberation 636/646, Eventide H9 "Spring" and Spring Reverb plugin, AudioThing Springs, Physical Audio Dual Spring
  Reverb, OSC Audio Springverb. These are descriptive names of a different kind of product (an effect), not a product
  called Spring that makes oscillator sound.
* **Inside this project** `spring` is also the id of a spring-reverb block in the synthesis platform
  (`src/synthesis/blocks.rs`, `docs/SYNTH_PLATFORM.md`). It is a block id in the patch builder, not an app name, and
  never shown as an app, so nothing collides in code; a reader of the docs may need the distinction.

**Acceptable risk, and why.** The app is a source-of-sound voice, not a reverb, and it sits in the launcher's
Instrument group, so the word does not mislead a player; the water-spring meaning (a source, welling up) is the one the
theme (section 1) uses. The cost is search noise: someone looking for "Spring" will find spring reverbs first, and a
future reverb app called "Spring" would clash in the launcher. Accepted for now; reconsider before a commercial release
together with the trademark search in section 3 (a common word in classes 9 and 41 is weaker as a mark, and likely to
meet prior users of the word for reverbs). If it must change, the icon and every string are in one place (the
rename script history is in git: the Fount to Spring commit shows all touched files).

## 4. Attribution: what the licence needs, and what the trademark asks

**The code.** The STM32 module firmware in `vendor/eurorack` is MIT-licensed. The licence says "The above copyright
notice and this permission notice shall be included in all copies or substantial portions of the Software." Every
file keeps its own header ("Copyright 2012 Emilie Gillet." and so on); `assets/third_party/NOTICES.txt` carries the
notice texts and Settings > About > Licences lists every built app with its licence, holder and source. Nothing in
the licence requires the module's product name; it requires the notice.

**The trademark.** The upstream README (`vendor/eurorack/README.md`, "Guidelines for derivative works") says:

> **Mutable Instruments is a registered trademark.**
> The name "Mutable Instruments" should not be used on any of the derivative works you create from these files.
> We do not recommend you to keep the original name of the Mutable Instruments module for your derivative works.
> For example, your 5U adaptation of Mutable Instruments Clouds can be called "Foobar Modular - Particle Generator".

So: no module app is called by the brand or by the old module name, and no screen or manifest uses either as a
product name.

**The rule the code follows.**

1. The credit is to the author by personal name: *"Built on open-source firmware by Emilie Gillet."* That sentence is
   in the description of every app that runs her firmware (`apps/*/manifest.toml`, shown in the launcher detail
   panel). The nine analog apps and Shear run no firmware code; theirs says *"Modelled from the published behaviour
   of an open-source eurorack design by Emilie Gillet."*
2. Settings > About > Licences has one row per app under its own name, holder Emilie Gillet, licence MIT (or
   CC BY-SA 3.0 for the hardware design that the analog models follow, with no firmware code), source
   `vendor/eurorack`. Alternate firmwares are listed as "<new name> <firmware>" with their own authors.
3. The brand is never a product name. Naming the upstream *repository* (`vendor/eurorack`, `pichenettes/eurorack`),
   the copyright holder, and the old names in developer documents that say where a port came from
   (`docs/MI_MODULES.md`, `docs/MI_ALT_FIRMWARE.md`, this page, `AGENTS.md`) is a factual reference, not a product
   name, and is kept.
4. A test (`manifest::module_apps_ship_under_their_own_names_with_the_author_credited`) fails if a module app's name
   or description contains the brand or an old name, or lacks the author's name; another
   (`settings_licences`) fails if a built app has no licence row.

**Search aliases: not kept.** The launcher's FIND matches names, descriptions and sections. The old names are not
hidden keywords. Reason: the guideline asks derivatives not to keep the module name, and a hidden keyword is the
module name still used to bring this product up, which is the use the guideline is about. What finds an app is what
it does (the descriptions carry the functional words: "macro oscillator", "granular", "resonator", "envelope",
"equalizer", "MIDI-to-CV"); a test pins both (`launcher::tests`: the old names find nothing, "macro oscillator"
finds Oasis and Ore). If the owner decides a descriptive alias is fine ("works like ..."), put it in the description
text, not in a hidden field.

## 5. The icons

`assets/mi_icons/<id>.svg`, drawn by hand as geometry in `tools/make_mi_icons.py`: circles, lines, arcs, polygons.
Nothing is traced, extracted or derived from the module logos or panel art; they are original work for this project
(licence as the rest of the repository). `assets/mi_icons/contact_sheet.png` shows all 24 at 150 px and 30 px.

* **One grid and one weight.** 48 x 48 units, 3 unit safe margin, one stroke weight (3.2 units: 2 px at the 30 px list
  size, 10 px at 150 px), round caps and joins, one colour (`currentColor`, the launcher tints it), no letters.
* **One frame per launcher category.** Instrument: ring. Effect: rounded square. Sequencer: arch. Utility: hexagon.
  The frame is the family resemblance; the glyph inside is the subject of the name, built from strokes plus a few solid
  shapes (the solid shapes carry weight at 30 px, the strokes carry detail at 150 px).
* **Distinct at 30 px.** Each icon has its own silhouette; the contact sheet and a 30 px strip were rendered and looked
  at, and the ones that failed were redrawn (Sluice, Ebb, Ford and Lake changed after the first look).
* **Pipeline.** `python3 tools/make_mi_icons.py` writes the SVGs; `python3 tools/rasterize_mi_icons.py [--sheet]`
  writes `png/<id>.png` (360 px, detail panel) and `png/<id>_s.png` (64 px, list rows), white on transparent, exactly
  where `AppManifest::icon_file` looks. The small PNG is the same drawing at 64 px (the tiles needed an erosion step,
  these do not). Manifests say `icon = "mi_icons/<id>.svg"`.

**The old tiles.** The 24 logo tiles and the panel ornaments were CC BY-SA 3.0 adaptations of the module artwork, so a
build that shipped them had to be share-alike and keep their ATTRIBUTION. They are removed from the shipped path:
`assets/mi_symbols/` moved to `attic/mi_symbols_cc_by_sa/` with its ATTRIBUTION.md and the extraction tools (not
referenced by any code, manifest or test; `attic/` is not part of the product). Delete the folder when nobody wants the
history. `ATTRIBUTION.md` is therefore not in `assets/`: nothing shipped needs it.

## 6. Old saves

Patches, rigs, note routes, Studio projects and copies ("Plaits 2") save an app by its display name and its ports
("Plaits: Harmonics", "Mixer: Plaits Level"). `patch::legacy_names` reads every `*.json` under the saves folder once
(marker `saves/.names_v1`, now also `.names_v2` and `.names_v3`), rewrites the old names to the new ones in values and keys, and keeps
each original as `<file>.pre-rename`. Plaits was renamed three times (Plaits, then Fount, then Spring, then Oasis); the table maps Plaits, Fount
and Spring, with their ports ("Plaits: ...", "Fount: ...", "Spring: ...", "Mixer: Spring Level"), to Oasis. A folder that
the Fount-era build already migrated (`.names_v1` present, `.names_v2` absent) gets a pass that rewrites
Fount to Oasis, keeping the Fount-era file as `<file>.pre-rename2` and leaving the first `.pre-rename` alone; a folder
the Spring-era build migrated (`.names_v2` present, `.names_v3` absent) gets a pass that rewrites Spring to Oasis,
keeping the Spring-era file as `<file>.pre-rename3` and leaving the older backups alone; a folder never migrated goes
straight from Plaits to Oasis in one pass with `.pre-rename`. Every pass writes all three markers. It touches only strings that are exactly an old app name, a port of it, a copy number or
"(Aux)"/"Level" form, so a patch the player called "Plaits and Clouds" or a clip named "My Plaits riff" is left alone.
It runs at start-up in `main` and in the Slint front end, and on first use of the saves folder. Factory patches and
`rigs/*.json` were rewritten in place (`factory_patches::regenerate`). Tests: `patch::legacy_names::tests` (including the Fount-era, Spring-era and Plaits-era folders).

## 6b. Saves, 2026-11-06: back to the original names (the v5 pass)

`patch::legacy_names` now has one pass, v5 (marker `saves/.names_v5`, backups `<file>.pre-rename5`), with one table (`LEGACY_V5`) that maps every interim name there ever was to the original: Oasis, Fount and Spring to Plaits; Ore, Reed, Cove, Hail, Mote, Shear, Gust, Sluice, Tier, Ridge, Spate (Tides), Eddy (Tides 1), Trek, Ford, Mist, Lake, Ebb, Shale, Fork, Strait, Terrace, Ravine, Owl to the module names; Sinkhole and Black Hole to Umbra; Rill, Squall, Oxbow, Weir, Heath, Butte, Vale, Hearth, Basin, Quicksand, Lichen, Furrow, Rune, Sedge, Backwater, Quarry to Pam's Workout, Queen of Pentacles, Turing Machine, Natural Gate, June-60, Rev2, Starlab, Tinkertone, Hydra, Singularity, Orca, Ledger, Teletype, Kria, Rainmaker, SoundFont; and the naming-pass interim names Tarn, Tarn Dials, Plot, Outcrop, Burrow, Fjord to Arc, Arc Knobs, Grid, O&C, Norns, Dexed. The Rings setting texts "Mini", "Mini + Exciter", "Cove" and "Cove + Waveform" (labels Firmware and Mini Mode) go back to "Mini-Elements", "Mini-Elem. + Exciter", "Rings" and "Rings + Waveform".

The passes v1 to v4 are no longer run (their markers and backups are left alone): v5 knows every interim name, so a folder from any era (original, Fount, Spring, Oasis, look-alike, naming-pass) ends on the original names in one run. The original names are not in the table, so a folder that never saw a rename is read and left byte for byte as it was (only the marker is written). Names that are also ordinary words (Mist, Lake, Ore, Spring, ...) move bare only where the file says "this is an app" (`app`, `from`, `to`, `copy_of`, `voice`, `instrument`, `effects`, `mixer_cut`), with a port, a copy number or a Level suffix always. A patch's own name and the player's text are not touched. Tests: `patch::legacy_names::tests`, one per era.

## 7. What is not done

* **No legal clearance.** Web search is not a trademark search; see section 3. Names to look at hardest: Oasis (a common word and a famous band, section 3b), Spate (rare
  word, no hit), Ford (a car mark, other classes), Owl, Mist and Lake (very common words), Shear and Ridge (vendor
  names close by).
* The developer documents (`docs/MI_MODULES.md`, `docs/MI_ALT_FIRMWARE.md`, `AGENTS.md`, `vendor/`, code comments and
  file names such as `src/apps/plaits.rs`, `plaits_ffi.rs`, `mi_kit.rs`) still use the module names as provenance.
  Renaming files and Rust identifiers changes nothing the player sees.
* `site/showcase.html` and the generated `site/` pages were not regenerated; `site/native/src` got the same
  string-level rename as `src/` but the web build was not run.
* Hardware: any panel print, packaging or store text that says the old names is outside this repository.
* Old saves outside the saves folder (a copy on an SD card the app does not open) are not migrated.
* The `Mini` firmware row is the author's firmware under a shorter display name; if Lyle Mills asks for his name for it
  back, it is one string in `src/apps/rings.rs`.

> Second naming pass (product-name and trade-dress look-alikes, licence audit): see [NAMING_AND_LICENCES.md](NAMING_AND_LICENCES.md).
