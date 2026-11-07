# Retro

Retro plays your own games on the device: NES, SNES, Game Boy / Game Boy Color, a fixed set of classic
arcade boards, and Neo Geo (the BIOS now boots to the cartridge; see Status). It is a normal installed app (`apps/retro/manifest.toml`,
`src/apps/retro.rs`) in the launcher's **Utilities** section. It was shelved on 2026-11-02 (commit
`208ef34`, "Shelve the apps that did not get the overhaul") and is back with the overhaul rules applied.

## The legal note: ROMs and BIOS files

**Nothing in this repository is a game.** No ROM, no BIOS, no cover art and no dump of any kind is bundled,
and none may be added. `roms/` and `saves/` are gitignored; keep them that way.

* You supply your own legally obtained dumps (a cartridge you own, a homebrew game whose author lets you
  play it). Retro does not download, search for or convert games.
* The **Neo Geo** needs a BIOS dump from your own hardware, in `roms/neogeo/bios/`. It is not shipped and
  must not be.
* The default tests use only cartridges written for the test file: a 16 KB NES program, a 32 KB Game Boy
  program and a 32 KB SNES program, built byte by byte in `src/apps/retro.rs` (`nes_rom`, `gb_rom`,
  `snes_rom`), and a 2 KB Neo Geo header with a counting loop in `neogeo_core.rs` (`homebrew_cartridge`).
  Arcade boards are run "bare" (no ROM), which the `phosphor-machines` registry offers. A plain
  `cargo test` opens nothing from `roms/`. A few tests look at the owner's own dumps and are **opt-in**:
  `PORTAMAX_USER_ROMS=1 cargo test --release` (they skip silently when no dump is there; with the variable
  set they open whatever is in `roms/`, so only set it on your own machine). `PORTAMAX_NEOGEO_DIAG=1` runs
  the Neo Geo BIOS boot diagnostic (below). No game is ever copied, bundled or committed.
* Zipped ROMs are not read; unzip them (an arcade set is a folder of chip files named as in MAME).

## Where games go

Each root holds one folder per system: `nes` (`.nes`), `snes` (`.sfc .smc .swc .fig`), `gb` (`.gb .gbc`),
`arcade` (one folder per game, named as MAME names it) and `neogeo` (one folder per cartridge with its
`p1.rom`, `s1.rom`, `m1.rom`, `c*.rom`, `v*.rom`).

| Root | What it is |
|---|---|
| `roms/` in the project | your development library (gitignored) |
| `<SD card>/roms/` | the SD card (`sd/roms/` in the simulator, or `PORTAMAX_SD_DIR`) |

Both are listed together; the same game name on both appears once. The **Files** app also opens a game: press
a `.nes`, `.sfc`/`.smc`/`.swc`/`.fig`, `.gb` or `.gbc` file and Retro starts it (the file may be anywhere on
the card).

## Screens and menus

Retro has three screens, and every one of them leads somewhere:

1. **Menu** (rows below). Up/Down or the knob moves, Left/Right edits, a press does the row.
2. **Library**: `Back`, then every game of the chosen system. The cursor selects the game under it (so its
   settings are the ones shown); a press or Right plays it, `Back` or Left returns to the menu. A search
   (`slint_library_search`) filters the list; an empty result shows "No game matches" and loads nothing.
3. **Game**: the picture fills the 800x480 panel. Knob 1 press or a stick click opens the menu; **Home**
   leaves the app; **F3** pauses and resumes.

| Row | Edit (Left/Right) | Press |
|---|---|---|
| System | NES, SNES, Arcade, Game Boy, Neo Geo | next system |
| Library | Right opens | opens the Library |
| Play | previous / next game | plays the selected game, or returns to it if it is the one running |
| Save Slot | slot 1..4 | next slot |
| Save | | saves the running game to the slot |
| Load | | loads the slot ("slot N is empty", or "could not be loaded", and the game goes on) |
| Reset | | starts the game again |
| Scale (per game) | Fit, Integer, Stretch, 4:3 | next |
| Filter (per game) | Sharp, Smooth, Scanlines, LCD grid | next |
| Volume (per game) | 0..100 % | |
| Speed (per game) | 50, 100, 150, 200 % (game sound is muted off 100 %) | |
| Turbo Rate (per game) | 5, 7.5, 10, 15, 30 Hz | |
| On Leaving | Pause / Keep playing | toggles |
| Touch Controls | Auto, On, Off | next (global, not per game) |

The menu has 14 rows (the status line sits under the picture so the last row does not touch it).

### Touch

The menu: the system tabs and the GAME VIEW / LOAD SELECTED buttons of the panel (`slint_pointer_pick` codes
0..4, 20, 21), and a tap on any row (select and press). Code 20 also leaves the library.

The full-screen game has a touch area, `RetroGameView` in `examples/slint_common/retro_panel.slint` (it
replaced the inline picture; the Slint file only draws what Rust gives it and reports touches as one `action`
code through `theme-wheel-picked(x, y)` -> `slint_pointer_pick(x, ...)`). The layout is computed in Rust
(`touch_layout`, so tests can check it): a menu button, a pause button, the D-pad on the left and the face
buttons (and Select / Start, or Coin / Start on a board) on the right, for the running system. **Every touch
target is at least 36 px** on the 800x480 panel, none leaves the panel and none overlaps another (tested for
every system and for paused / running).

| Code | Meaning |
|---|---|
| 100 + n / 200 + n | press / release pad n (0..15); a pad touched this way is held until released |
| 300 | menu (same as knob 1 press) |
| 301 | a tap on the picture itself: shows the overlay again (Auto) or opens the menu (Off) |
| 302 | pause / resume |
| 310 | release everything (finger left the panel) |

**Touch Controls** is the mode: *Auto* (default) shows the buttons until a key, pad or stick is used and hides
them after, a tap on the picture brings them back; *On* always shows them; *Off* never, and a tap on the
picture opens the menu. Touch presses are merged with the hardware pads and are dropped while the menu is on
screen, so a finger left down never keeps a button held in the menu.

## Controls (the Rove mapping)

All input arrives as the 16 pads, the joystick and the shoulders; `effective_pad` merges them.

| Control | Meaning |
|---|---|
| pads 1-4 (D-pad on a gamepad) | Up, Down, Left, Right |
| joystick (past 50 %) | also the D-pad |
| pad 5 / 6 | B / A |
| pad 7 / 8 | Y / X (on NES and Game Boy: the same as B / A, so four face keys work) |
| pad 9 / 10 and the shoulders L1 / R1 | L / R |
| pad 11 / 12 (Create / Options on a gamepad) | Select / Start |
| pad 13 / 14 | Turbo A / Turbo B: press A / B at the Turbo Rate (not on arcade boards) |
| pad 15 / 16 | arcade: Coin / Start |
| Neo Geo | A, B = pads 6, 5; C, D = pads 8, 7; Start, Select(Coin) = pads 12, 11 |
| arcade | D-pad on pads 1-4, the board's own buttons on pads 5-14 in the order it declares them |

Opposite directions cancel. Player 2 and analog controls (spinner, trackball) are not mapped. The mod bus can
press buttons too (below). Earlier versions put Select / Start on pads 7 / 8 for the NES; they are on 11 / 12
for every system now.

## Save states and per-game settings

Files live in `saves/<system>/` (gitignored):

* `<game>.slot0.state` ... `slot3.state`: a full state for every system (written to a temporary file and
  renamed, so a crash cannot leave half a state). The state belongs to the game that is running, not the
  system the menu shows.
  * **Game Boy**: a snapshot of the whole machine (CPU, memory, video, timers, cartridge RAM and mapper) from
    `rboy`'s serde support, written with `ciborium`. The sound unit is `#[serde(skip)]` in `rboy`, so a loaded
    state restarts the four sound channels silent and they pick up as the game writes them again (a note that
    was already sounding is not restored). A slot written by the earlier version (raw cartridge RAM only)
    still loads, as battery RAM.
  * **Neo Geo**: a `ciborium` snapshot (`NG_STATE_MAGIC`) of the 68000 (the `m68k` crate's `serde` feature),
    the Z80 (its plain-data struct, copied byte for byte), the YM2610 (`ymfm`'s own save / restore), work RAM,
    video RAM and palette, the bank, the sound latch and the backup RAM. The ROMs are not in it: a state is
    only valid with the cartridge it came from (a size check refuses anything else). Tested by running a
    machine, saving, running on, loading and checking both run the same way.
* `<game>.settings.json`: Scale, Filter, Volume, Speed and Turbo Rate of that game. A file that is damaged or
  holds out-of-range numbers is brought back into range (or ignored).
* `saves/retro.json`: the last system, the last game on each system, On Leaving.

Game names are made safe before they become file names.

## Picture

`retro_video.rs`: the frame (256x240 NES, 160x144 Game Boy, 512x448 SNES, 320x224 Neo Geo ...) is placed on the
800x480 panel by **Scale** and drawn with the **Filter**. Integer is the largest whole-number zoom (black
border), Fit keeps square pixels, Stretch fills, 4:3 is a television. Scanlines and the LCD grid need room
(zoom of 2 or 3) and are plain Sharp below that. The composed frame goes to the Slint front end already at
800x480; the raster `draw()` composes at its own size. Look at it:

```sh
PORTAMAX_RETRO_STILLS=$PWD/work/retro-stills cargo test --release --bin portamax-sim -- apps::retro
```

That writes the menu, the library, and the game view for NES and Game Boy in every scale mode and every filter
(`game_<system>_<scale>_<filter>.png`, `filters_*.png`). The test ROMs draw a test card (colour bars, a grey
ramp, a diagonal hatch and a one-pixel diagonal), because a flat colour cannot show a scale or filter
mistake. Last looked at on 2026-11-05 at 800x480: all four scale modes and four filters are right (Fit and
Integer keep the pixel shape, Stretch fills, 4:3 is a television, the LCD grid and scanlines only show above
a zoom of 2), and the 14-row menu and the library fit. The folder is not gitignored: delete it afterwards.

## Ports (patching)

Audio out: `Retro` (a mixer channel and an audio source for any effect). Mod inputs and outputs are in the
manifest and `docs/APP_PORTS.md`.

| Port | Kind | What |
|---|---|---|
| Retro: Up, Down, Left, Right, A, B, Select, Start | gate in | hold the pad while the gate is high (a sequencer plays the game) |
| Retro: Pause | gate in | holds the game while high |
| Retro: Reset | trig in | starts the game again |
| Retro: Volume | CV in | multiplies the game's volume (unpatched: 1) |
| Retro: Level | CV out | how loud the game is (peak follower) |
| Retro: Sound Trig | trig out | a sound onset: a jump, a shot, a drum hit |
| Retro: Luma | CV out | brightness of the picture |
| Retro: Buttons | CV out | how many buttons are held |

The gates work when Retro is not on screen if the game is running (On Leaving: Keep playing).

## Real time

The audio callback never allocates and never takes a blocking lock: the emulator (UI thread) writes
interleaved stereo into a fixed ring of atomics (`retro_audio.rs`), the callback reads it, publishes the audio
bus buffer with `try_lock`, and drives the two audio mod outputs with lock-free `ModBus::set_source`. The
ring, the allocation test (`the_audio_thread_never_allocates...`) and the registry-wide `rt_audit` hold it.
Emulation itself runs on the UI thread in `tick` (and in `background_tick` when the game keeps playing while
you are in another app), paced by the wall clock, at most 8 frames per tick; a crashing core is caught and
reported ("emulation error, reload the game") instead of taking the simulator down.

## Licences of every emulator crate

Checked 2026-11-05 against the crate metadata (`cargo metadata`) and the licence files in the cargo caches.

| Crate | Used for | Version / source | Licence | Evidence |
|---|---|---|---|---|
| `tetanes-core` | NES | 0.17.0, crates.io | MIT OR Apache-2.0 | crate metadata |
| `super-sabicom` | SNES | 0.2.0, crates.io | MIT | metadata + `LICENSE` (H. Tanaka) |
| `meru-interface` | SNES core interface | 0.3.0, crates.io | MIT | metadata |
| `phosphor-core`, `phosphor-machines`, `phosphor-macros` | arcade boards | 0.1.0, git `patsoffice/phosphor-emulator` @ `70c8eea` | MIT (repository `LICENSE`, (c) 2026 Patrick Lawrence). The crates' `Cargo.toml` have no `license` field. | `LICENSE`; `THIRD-PARTY.md` carries the MartyPC (MIT) notice for the 8088 core that is linked in |
| `rboy` | Game Boy / Color | 0.2.0, git `mvdnes/rboy` @ `4aa8f62` | MIT ((c) 2014 Mathijs van de Nes). No `license` field in `Cargo.toml`. | `LICENSE` |
| `m68k` | Neo Geo 68000 | 0.14.3, crates.io | MIT | metadata |
| `z80` | Neo Geo Z80 | 2.0.0, crates.io | MIT | metadata |
| `ymfm-sys` (wraps Aaron Giles' `ymfm`) | Neo Geo YM2610 | 0.2.0, crates.io | BSD-3-Clause | metadata + `LICENSE` of the crate and of `components/ymfm` |

All the emulator cores are permissive and compatible with this project being open source; none is GPL.

### The licence screen (Settings > About > Licences)

The device lists every third-party licence of the **whole project**, not only Retro, in Settings > About >
Licences (`src/apps/settings_licences.rs`; the About tab is the fifth tab of Settings). Each entry shows the
name, version, licence (SPDX), holder, where the licence text is, and a note; opening one shows its full text.

* `tools/gen_licences.py` builds the list. Inputs: `cargo metadata` (every crate in `Cargo.lock`), the
  `vendor/` trees, `docs/MI_MODULES.md` and `docs/MI_ALT_FIRMWARE.md` (the Mutable Instruments modules that are
  built), the cores in this file, and the MAME table in the script. Outputs, both committed:
  `assets/third_party/licences.tsv` (one row per component, 833 rows) and `assets/third_party/NOTICES.txt` (the
  licence texts that must travel with a binary: MIT and BSD-3 require the copyright and licence text with
  **binary** distributions; 255 distinct texts). Both are embedded in the binary.
* Regenerate after changing a dependency: `python3 tools/gen_licences.py` from the repository root (needs cargo
  and the registry cache; a crate that is not cached is looked up on crates.io, and results are cached in the
  previous tsv).
* **The tests fail when a dependency has no recorded licence** (`settings_licences.rs`): every line has seven
  columns and a licence; every package in `Cargo.lock` has a row with a real licence (not empty, not
  `UNKNOWN`); every folder in `vendor/` and every built eurorack-firmware app has a row; the emulator
  cores and the MAME files are listed with their holders; nothing GPL is listed without a `REVIEW:` note; and
  the detail text fits the screen.

### MAME-derived files: re-verified 2026-11-05

The Neo Geo CMC42 tables and decryption (`neogeo_cmc42_tables.rs`, `neogeo_core.rs` `cmc42`) and the NEO-SMA
Metal Slug 3 protection (`neogeo_core.rs` `sma_*`) were transcribed or reimplemented from MAME. The current
headers on `master` of `github.com/mamedev/mame` were fetched and read:

| File | Header | Holders |
|---|---|---|
| `src/devices/bus/neogeo/prot_cmc.cpp` | `license:BSD-3-Clause` | S. Smith, David Haywood, Fabio Priuli |
| `src/devices/bus/neogeo/prot_sma.cpp` | `license:BSD-3-Clause` | S. Smith, David Haywood, Fabio Priuli, Razoola, Mr.K |
| `src/mame/snk/neogeo.cpp` (reference only, no code copied) | `license:BSD-3-Clause` | Bryan McPhail, Ernesto Corvi, Andrew Prime, Zsolt Vasvari |

MAME as a whole is GPL-2.0-or-later and its top-level `COPYING` says individual files carry their own
licence; these three say BSD-3-Clause, which **is compatible with closed commercial distribution** provided
the copyright notice, the conditions and the disclaimer ship with the binary (they are in `NOTICES.txt` and
on the licence screen) and the holders' names are not used to endorse the product. Result: no MAME-derived
file is incompatible. Two caveats to keep in mind: the header is MAME's statement and the tables came from
other people's reverse engineering (the SMA header thanks Razoola and Mr.K), and a header can change, so
re-check before a release (the script records the commit that last touched each file).

### REVIEW before a commercial release (closed distribution)

These are in the licence list with a `REVIEW:` note and need a person's decision; none blocks the open-source
build.

* **Slint 1.18** (the UI toolkit; `slint`, `i-slint-*`): GPL-3.0-only **or** the Slint Royalty-free licence
  (desktop, mobile and web, with attribution) **or** the paid Slint Software licence. The project's own
  source being open satisfies the GPL option; a **closed commercial embedded device needs the paid licence**.
* **`vendor/gme`** (Game_Music_Emu 0.6.6, Blargg): **LGPL-2.1-or-later**. Static linking in a closed product
  needs the relinking offer (object files or a shared library) plus the notice.
* **`vendor/o_c`, `o_c_hemi`, `o_c_phaz`** (Ornaments & Crimes and applets): MIT as declared, but about 35
  upstream files have no licence header and the project has no top-level licence file (see
  `vendor/o_c/NOTICE.md`). Ask the maintainers or drop them before a commercial release.
* Not built in, not a problem: the GPL-3.0 eurorack AVR projects (branches, edges, grids ...) are
  not part of the product; the GPL rest of Dexed is not included (`vendor/dexed` is the Apache-2.0 msfa engine).
* GPL code is not linked. If a core is added, check its licence first (MAME itself, FCEUX and Snes9x variants
  carry non-commercial or GPL terms).

## Status and limits

* **NES, SNES, Game Boy, arcade**: run end to end on cartridges written for the tests, and on real dumps
  the owner has tried before.
* **Neo Geo** (2026-11-07): runs a real commercial cartridge end to end with a user-supplied BIOS: title, attract
  mode and demo play of the owner's Metal Slug 3 dump render correctly at 320x224 with the YM2610 sound, save
  states and input (see "Neo Geo" below). Verified only on that one cartridge; other games, the raster IRQ,
  player 2 and the memory card are untested or missing.
* SNES and the heavier arcade boards are the real-time risk on the target microcontroller; unverified.
* The launcher has no Games section. Retro is filed under Utilities (`category = "utility"`); the old
  `category = "game"` was not a known category and fell into Utilities by accident.
* Not done: per-game controller maps, cover art, favourites, player 2, a long-press overlay, rewind, cheats,
  zipped ROMs.

### Neo Geo: what runs (2026-11-07)

Core choice and licence: the in-house core (`neogeo_core.rs`) over `m68k` (MIT), `z80` (MIT), `ymfm-sys` (BSD-3-Clause)
and two MAME files (BSD-3-Clause). Alternatives looked at: **Geolith** (BSD-3-Clause for its own code per the
packager metadata, with MIT / MIT-0 parts; C, would be a second core to carry), **FBNeo** (non-commercial licence:
not usable in a product that is sold), **gngeo** (GPL), **MAME** (GPL-2.0+ as a whole, individual files BSD-3).
Nothing GPL or non-commercial is linked. No core is loaded as a plug-in.

What was fixed to get a real game to its picture (earlier the video stage drew wrong layouts and the sound chip was
never given its clock):

* Video: sprite attributes decoded per the hardware (SCB1 odd word: palette 15-8, tile bits 19-16 in 7-4,
  auto-animation 3 and 2, vertical flip 1, horizontal flip 0, **per tile**), sticky chains, Y and height, X
  wrap, shrink; the fix layer read by column ($7000 + column * 32 + row, palette 15-12), rows 2-29 visible;
  two palette banks (`$3A000F` / `$3A001F`); the backdrop colour; fix ROM selection (`$3A000B` / `$3A001B`);
  320x224 output. The sprite tile layout in a C ROM pair was settled against real data: the four 16-byte blocks of
  a tile are top-right, bottom-right, top-left, bottom-left and pixels are least significant bit first (every
  pair of the owner's C ROMs joins smoothly across both seams of a tile only with that order).
* Sound: the YM2610's timers and interrupt line (`set_timer`, `advance_clock`, `update_irq` of `ymfm`) are driven,
  the chip is stepped in lock-step with the Z80 (one sample per 72 Z80 clocks) so register writes land at the right
  time, and the Z80's INT is asserted from it. Before, the driver waited for a timer that never ran: silence.
* Input: Select is also COIN1 in `REG_STATUS_A`.
* The BIOS start-up is run ahead of the clock (up to 24 frames per tick) and silent.
* Cost: 1.0 ms per frame (68000 + Z80 + YM2610 + 320x224 render) on the M2 Mac mini in a release build against a
  16.9 ms frame; the audio thread only reads the ring (no allocation, no lock).

Approximations still in: vertical shrink is linear without `000-lo.lo`; horizontal shrink drops columns evenly;
no 96-sprites-per-line limit; the frame is drawn once at the end of the frame (no per-line effects); no raster IRQ.

Test it on your own machine (nothing is stored): `PORTAMAX_USER_ROMS=1 PORTAMAX_NEOGEO_RUN=1
PORTAMAX_NEOGEO_FRAMES=900 PORTAMAX_NEOGEO_STILLS=<dir> cargo test --release --bin portamax-sim -- headless_real
--nocapture` (frames hashed, audio peak, ms per frame, PNG stills, a save-state round trip), and
`PORTAMAX_USER_ROMS=1 PORTAMAX_NEOGEO_STILLS=<dir> cargo test --release --bin portamax-sim -- a_users_neogeo`
(through the whole app: 800x480 panel, a 1600x900 composed picture, sound in the ring, a state round trip).

### Neo Geo: why real cartridges stalled, and what was done

Diagnosis (with `PORTAMAX_NEOGEO_DIAG=1 cargo test --release --bin portamax-sim -- bios_boot_diagnostic --nocapture`,
which boots the owner's BIOS with a homebrew header and prints where the 68000 is, the fix layer as text, the
hardware the BIOS touches and the last video accesses; `PORTAMAX_NEOGEO_BIOS=<part of file name>` picks the
BIOS, `..._START`, `..._CLEAR_A/B/DIP` press or clear inputs, `..._FREEZE_PC` stops the trace at an address):

1. The core skipped the BIOS and jumped to the cartridge's entry. Every real cartridge calls into the BIOS
   (SYSTEM_INT1, the sound handshake, the backup RAM) and was waiting on things that were not there.
2. Hardware the BIOS needs and the core lacked or got wrong: the vector overlay at power-on ($3A0003 /
   $3A0013, BIOS vectors first then the cartridge's); backup RAM at $D00000 with its lock ($3A000D /
   $3A001D); the video RAM read buffer (a read returns the word latched when the address was set or last
   written, and VRAM mod moves the address after writes only; the BIOS's own "VIDEO RAM ERROR" test failed
   on this); the raster counter at $3C0006; the status bits at $320001; and the **calendar chip** (uPD4990A,
   `Rtc` in `neogeo_core.rs`: data / clock / strobe at $380051, time pulse and data out at $320001), without
   which the BIOS stops at "CALENDAR ERROR".
3. The BIOS then tests the Z80: it sends command 1 and 3 and waits for the acknowledge byte 1. A real
   cartridge's M1 driver answers; the homebrew stand-in is 16 bytes of Z80.
4. The BIOS checks the cartridge: the string `NEO-GEO` at $100 and the **security code** (the long at $182
   points to a block that must equal the BIOS's own copy). A cartridge that fails is dropped into the BIOS's
   test menu ("CROSS HATCH TEST", "RED GREEN BLUE WHITE"), which looked like a hang. The diagnostic takes the
   code out of the BIOS dump at run time; it is never stored in the repository (a real cartridge carries its
   own).
5. A cartridge's vector table must point the vertical-blank and timer interrupts at the BIOS (SYSTEM_INT1
   $C00438, SYSTEM_INT2 $C0043E); the BIOS's wait for the next frame never ends otherwise.
6. Press Start (the BIOS in MVS mode waits for it in its test menu); not needed once the cartridge is accepted.

After these the BIOS runs to the cartridge's USER routine at $122 at about frame 270-370. The machine runs
202,753 68000 cycles per frame (12 MHz at 59.18 Hz) with the Z80 interleaved.
