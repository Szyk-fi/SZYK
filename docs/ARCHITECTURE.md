# Architecture: a map of the simulator

For someone new to the code. A generated map of the same ground (every app, the buses it uses, the host apps, the 10-app set) is [ARCH_MAP.md](ARCH_MAP.md), with a browsable diagram in `arch_map.html`; it is rewritten by `tools/gen_arch_map.py`. It says where things live, how the parts meet, and what to run. The rules
for one app are in [ADDING_AN_APP.md](ADDING_AN_APP.md) and [../CLAUDE.md](../CLAUDE.md); who may edit
what is in [../AGENTS.md](../AGENTS.md). The last section lists the known problems, ranked.

Written 2026-11-13 from `main` at d884986. Numbers that are not generated (line counts, timings) are
from that day.

## 1. What it is

`portamax-sim` is one Rust crate that simulates the Rove handheld (an STM32N6 device that does not
exist yet): <!--n:total-->152<!--/n--> installed apps on one audio engine, one set of buses and one control surface
(4x4 pads, D-pad, two knobs, F1 to F4, stick, two depth sensors). <!--n:shelved-->53<!--/n--> more apps are shelved in
`attic/`.

There are two front ends over the same code:

| Front end | Entry | Draws with | Use |
|---|---|---|---|
| The binary | [`src/main.rs`](../src/main.rs) (thin), [`src/os.rs`](../src/os.rs) | `embedded_graphics` into a `minifb` window | the firmware-shaped path, and every test |
| The shell | [`examples/slint_home_live.rs`](../examples/slint_home_live.rs) | Slint, 800x480 | what the owner runs and judges: launcher, play views, flavours, Patch map, preset and ASSIGN sheets |

Both link one library, [`src/lib.rs`](../src/lib.rs), which holds every module of the simulator (60 `pub mod`). The shell is a Cargo
*example*; Slint is a dev-dependency, so only examples and tests build it.

## 2. Layout

```
apps/<id>/manifest.toml   one folder per installed app: name, category, ports, icon (data, not code)
src/                      the crate (about 350,000 lines, 507 files)
  app.rs                  the App trait, Input, RowShape, and every app's SlintExtra payload
  apps/                   the apps: one file or one folder each (about 278,000 lines)
  audio.rs                MixBus: the audio callback's mixer
  app_runtime.rs          LazyApp + DeferredProcessor: lazy build, sleep, STOP, stop on leave
  registry.rs manifest.rs instances.rs   install, build, copies
  audio_bus.rs modbus.rs note_bus.rs mixer_bus.rs player_bus.rs clock.rs   the buses
  play_kit.rs assign.rs assign_menu.rs defaults.rs touch_range.rs          shared play layer
  presets/                the shared preset system
  flavour/                each app's look, as data (read by the shell only)
  synthesis/              the patch-graph synth engine (Atlas)
  patch.rs patch_map.rs rig.rs factory_patches.rs                          the Patch map
  *_audit.rs patch_stress.rs                                               registry-wide tests
  push2.rs remote.rs io_cards.rs gamepad*.rs midi_*.rs led_output.rs       hardware and I/O
examples/
  slint_home_live.rs      the shell (10,400 lines)
  slint_common/           its .slint files (about 110) and Rust helpers
  flavour_*gallery*.rs, slint_new_apps.rs   contact sheets and the concept study (the 27 single-app
                          prototypes are in attic/examples)
assets/                   presets/ (factory banks), icons, fonts, NPU models, app pictures
vendor/                   third-party C and C++: eurorack (git submodule), bridge/ (our FFI shims),
                          airwindows, o_c*, gme, dexed, tinysoundfont, orca
build.rs                  compiles vendor/ and generates the app module list
tools/                    generators (gen_<app>.py write assets/presets/<app>.json), golden-file makers
tests/                    golden/ (alternate-firmware reference output), fixtures/, data/
attic/                    shelved apps: manifests, sources, examples, docs
docs/                     one file per subject; USER_MANUAL.md is the player's view
saves/ sd/ samples/ media/ roms/   the player's own data; not in git
```

## 3. How an app is found and built

Nothing central lists the apps.

1. **Code.** [`build.rs`](../build.rs) `generate_app_modules` reads `src/apps`, writes `apps_gen.rs`
   into `OUT_DIR` with a `pub mod` per file or folder, and a `FACTORIES` table of every module that has
   `pub fn create(ctx: &crate::app::AppContext, id: &str) -> Box<dyn App>`. A file that another module
   pulls in with `#[path]` or `include!` is that module's private part and is left out.
   [`src/apps/mod.rs`](../src/apps/mod.rs) is one `include!`.
2. **Data.** [`src/manifest.rs`](../src/manifest.rs) `discover` reads every `apps/<id>/manifest.toml`
   (and the SD card's app folder). A manifest names its module with `module = "..."` (default: its id),
   so several manifests can share one module (the `collection` apps do).
3. **Join.** [`src/registry.rs`](../src/registry.rs) `Registry::build` matches the two, declares each
   app's ports on the buses from the manifest, and wraps every app in a `LazyApp`.
4. **Lazy.** [`src/app_runtime.rs`](../src/app_runtime.rs): `LazyApp` builds the real app the first
   time something needs it (opened, a note arrives, a cable is patched). Its `DeferredProcessor` is in
   the mix from the start and costs nothing while the app sleeps.

A source file in `src/apps` with no manifest is compiled but never installed. Nine shelved apps are
kept that way because other code uses them (see `attic/README.md`).

## 4. The App trait

[`src/app.rs`](../src/app.rs). Two required methods (`tick`, `draw`), about sixty optional ones in
groups:

- sound: `audio_processor`, `needs_background_audio`, `silence`;
- menu: `slint_rows`, `slint_selected`, `slint_row_shapes`, `instrument_settings`, `adjust_setting`;
- transport: `running`, `toggle_running`, `self_running`, `transport_action`;
- state: `instance_params`, `restore_params`, `presets`;
- patching: `set_audio_input`, `set_cv_lane` and friends;
- picture for the shell: `slint_extra` (a `SlintExtra` variant), `play_column`, pad LEDs.

`LazyApp` implements the same trait and forwards, adding what is the same for every app: bus notes
arriving as keys, ASSIGN, double-tap defaults, STOP and PANIC, stop on leave, the scope tap.

## 5. Audio and the real-time rules

[`src/audio.rs`](../src/audio.rs): `MixBus` owns one `ProcessorSlot` per app and runs them in a fixed
order inside the `cpal` callback. A processor that panics is caught; eight panics in a row switch it
off. Sleeping apps are skipped before any buffer work.

Inside `AudioProcessor::process`: no allocation, no free, no blocking lock, no I/O, no panic. State
shared with the UI thread is atomics (`util::AtomicF32`) or a `try_lock`. Enforced by
[`src/rt_audit.rs`](../src/rt_audit.rs) (a counting allocator over every installed app, cold, idle
and playing) and `firmware_audit.rs` (switching firmware on the audio thread).

Buses, all lock-free on the audio side:

| Bus | Carries | File |
|---|---|---|
| AudioBus | one mono block per source, tapped pre-fader by effects; also STOP, PANIC and pins (`SoundCtl`) | [`audio_bus.rs`](../src/audio_bus.rs), [AUDIO_PATHS.md](AUDIO_PATHS.md) |
| ModBus | named modulation inputs and outputs (CV, gates) | [`modbus.rs`](../src/modbus.rs) |
| NoteBus | notes from sequencers and keyboards to instruments | [`note_bus.rs`](../src/note_bus.rs) |
| MixerBus | one fader per app | [`mixer_bus.rs`](../src/mixer_bus.rs) |
| PlayerBus | the raw controls, for the Pads node | [`player_bus.rs`](../src/player_bus.rs) |
| Clock | the shared transport | [`clock.rs`](../src/clock.rs) |

Port names are strings (`"Plaits: Timbre"`). The manifest lists them, the app registers them, and
`port_audit.rs` checks the two agree and that each one does something.

## 6. Shared layers an app can use

- **Play kit** ([`src/play_kit.rs`](../src/play_kit.rs), [PLAY_KIT.md](PLAY_KIT.md)): the play view,
  pad layers (Controls, Moments, Throws), hero dials. An app implements `PlayHost`.
- **ASSIGN** ([`src/assign.rs`](../src/assign.rs), [ASSIGN.md](ASSIGN.md)): stick, depth sensors, mod
  wheel, aftertouch and pad pressure pushing any parameter. Play-kit apps use the engine directly;
  every other app is covered through its menu rows by `assign_menu::MenuHost`, inside `LazyApp`.
- **Presets** ([`src/presets/`](../src/presets/mod.rs), [PRESETS.md](PRESETS.md)): *generic* (a bank in
  `assets/presets/<app>.json` applied through `instance_params` / `restore_params`, no Rust in the app)
  or *native* (the app answers `App::presets` with its own store). `features.rs` is the acceptance
  harness every bank must pass: level window, release, and neighbours that differ.
- **Flavour** ([`src/flavour/`](../src/flavour/mod.rs), [APP_FLAVOURS.md](APP_FLAVOURS.md)): a
  `FlavourDef` per app id, one Rust file per family, drawn by `examples/slint_common/flavour*.slint`.
- **Copies** ([`src/instances.rs`](../src/instances.rs)): "Plaits 2" on the Patch map is the same
  constructor run inside a `util::instance` scope that renames what it registers. Anything a copy
  saves must go under `util::instance::save_key("<id>")`, or two copies share one file.
- **Defaults and touch** ([`defaults.rs`](../src/defaults.rs), [`touch_range.rs`](../src/touch_range.rs),
  [TOUCH_CONTROLS.md](TOUCH_CONTROLS.md)): double tap to default, one drag rule for every dial.

## 7. Wrapped C and C++

`build.rs` compiles each engine named by `vendor/bridge/<name>.sources` (plus `.includes`,
`.defines`) with its `<name>_bridge.cc` into a static library; the Rust side is plain `extern "C"`.
Object files are cached by content. `vendor/eurorack` is an upstream submodule, so the one fix it
needs is reapplied by `apply_vendor_patches` on every build (`vendor/PATCHES.md`).

Two things follow from the engines being firmware:

- several keep **process-wide state** (`stmlib::Random`, the whole Yarns firmware, O&C). Two
  instances, or two tests on two threads, share it;
- alternate firmwares are checked against **golden files** (`tests/golden`, made by `tools/golden`).

## 8. Tests

Everything is unit tests inside the library (`src/lib.rs`; `src/main.rs` keeps two tests of its own):

```
cargo test --release --lib            # all, about 3,060 tests, 5 minutes after the build
cargo test --release --lib stop_audit # one audit
```

Plain `cargo test` also builds every example; use `--lib`. The audits walk every installed app, so
a new app is covered by adding its manifest:

| Audit | Holds every app to |
|---|---|
| `manifest`, `registry` | manifests parse; ports declared equal ports registered; the control contract |
| `docs_audit` | doc links resolve; launcher text fits; generated counts are current (`tools/gen_counts.sh`) |
| `row_audit` | every numeric menu row has a slider shape |
| `port_audit` | every declared port has code behind it; writes [APP_PORTS.md](APP_PORTS.md) |
| `stop_audit` | STOP, PANIC, stop on leave; self-running apps keep playing ([STOP_SOUND_AUDIT.md](STOP_SOUND_AUDIT.md)) |
| `app_walk_audit` | a seeded storm of input: no panic, bounded audio, sane rows |
| `rt_audit`, `firmware_audit` | no allocator call on the audio thread |
| `instances`, `patch_stress` | copies and the Patch map: no leaks, persistence, every port wired |
| `defaults`, `assign_menu`, `trigger_buttons`, `transport_audit`, `layout_stability_audit`, `audio_paths_audit` | their one rule each |
| `presets::*`, `apps::*::preset_tests` | every factory preset sounds, releases and differs |

The shell's picture checks are not tests: `cargo run --release --example slint_home_live -- --render-display <dir>`
and `PORTAMAX_VERIFY=<name>` (see `examples/slint_common/display_preview.rs`).

## 9. The shell and the other examples

`slint_home_live.rs` re-exports the library's modules (`pub use portamax_sim::{app, audio, ...};`, so
`crate::app::...` paths in its helpers keep working) and holds `main` (1,260 lines) and the small helpers. The rest
is split by screen. The Rust is in `examples/slint_home_live/` (cargo would take a `.rs` file beside the example for
another example, so each is a `#[path]` module of the root, which `use super::*`):
`map.rs` (the PATCH map: events, state, `map_frame`), `rove_graph.rs`, `visuals.rs` (flavours and
`apply_instrument_visual`), `modsheet.rs`, `presets_ui.rs`, `assign_ui.rs`, `dials.rs`, `states.rs`. The two `slint!`
blocks (4,300 lines) are `examples/slint_common/home_ui.rs`, next to the `.slint` files they import. An app with its
own screen returns a `SlintExtra` variant; the shell copies it into Slint properties and shows the panel whose
`active-kind` matches. The root's private helpers are visible to the modules (they are children); what the modules
define is `pub(crate)` so `main` and the other modules can use it.

The 12 `slint_*_live.rs` and 15 `slint_*_poc.rs` single-app prototypes that came before the shell
are in `attic/examples/` (they carry their own `#[path]` lists, which no longer resolve from there; move one
back to `examples/` to revive it). The six `flavour_*gallery*.rs` render contact sheets.

## 10. Known issues and recommendations

Findings from a read-through on 2026-11-13 (full suite: 2,978 passed, 17 failed, 67 ignored, 5 minutes).
Evidence is file and line or the actual failure text. Ranked by value over risk; effort is for one person.

### 10.1 The long-standing test failures

| Failure | Verdict | Evidence | State |
|---|---|---|---|
| 15 `sample_drum` tests | **Environment.** `samples/` is the player's own library and is not in git (`.gitignore`: `samples/**/*.wav`). A fresh checkout or worktree has only `samples/Samples/ROVE Pack/samples.json`, so `scan_samples` finds nothing. | `assertion failed: !app.params.samples.is_empty()` (`sample_drum.rs`, one per test); `index out of bounds: the len is 0 but the index is 0` | **Fixed.** Under `cfg(test)` the app reads one generated two-second loop (`tests::fixture_dir`). All 32 `sample_drum` tests (31 old, 1 new) pass with no library. The shipped app still reads `samples/`. |
| `stop_audit` Yarns: "stopped by leaving although it plays by itself" and "leave_blockers does not name it" | **Test bug (race), not an app bug.** Yarns is one firmware per process. `yarns_reset()` in other tests (`assign_menu`, `defaults`, the Yarns tests) stops its transport. `stop_audit` held only `instances::TURN`, not `yarns::tests::TURN`. `leave_blockers()` correctly omits "playing by itself" once the transport has stopped, so both messages are one fact. Adding Yarns to a `leave_blockers` list would be wrong: the entry is computed from `self_running()`. | failure text in `src/stop_audit.rs:529-530`; `src/app_runtime.rs:175` | **Fixed.** The test now takes both locks, in the order `port_audit` already uses. Passed alone 2 of 3 runs; the third failed on Norns, see below. |
| `app_walk` "selected row 4 of 1" (Norns) | **Real bug, small.** `slint_selected` returned the raw `param_sel`; the list shrinks when the script thread republishes its params or Plays steps to an instrument with fewer settings. `render_params` already clamped; `slint_selected` did not. | `src/app_walk_audit.rs:83`, `src/apps/norns/mod.rs` `slint_selected` | **Fixed**, with a test that sets `param_sel = 999`. |
| `beads` preset peak: "Crushed Cloud peak 0.959 on the chord outside 0.08..0.95", "Random Octaves 0.972" | **Threshold flake, order-dependent.** The grain engines draw from `stmlib::Random`, one static for the whole process, which parallel tests advance in whatever order they run. Alone the test passed 3 of 3; in the full run it failed. The peaks sit 1 to 2 percent over the 0.95 limit. | `src/apps/beads_preset_tests.rs:67`; `vendor/eurorack/beads/dsp/trigger_generator.cc:110,168` | **Fixed** (10.2 item 1): each test thread has its own firmware random generator. |
| `plaits` "String Pluck" peak 0.100 (and any other near-threshold preset test) | **Same cause.** The test's low limit is 0.1 (`wave1a_tests.rs:189`), String Pluck's level is a noise-excited pluck. Alone `plaits_every_preset_sounds_releases_and_differs` passed 3 of 3, and the clouds, elements and rings preset tests passed in every isolated run. Only the Plaits 0.100 reading comes from another agent's log (`AGENTS.md`, Circuits entry); it did not recur in the full run here, where beads failed instead. | `src/presets/wave1a_tests.rs:189`, `tools/gen_plaits.py:74` | **Fixed**, same change. |
| `stop_audit` self-running: "Norns: stopped sounding after the leave" | **Timing flake.** A Norns script plays on the wall clock; the test renders audio faster than real time and counts windows of audio, so a sparse script rests in some windows (`[0.19, 0, 0, 0, 0, 0.118]`). Seen once in 3 runs, under load from other builds on the same Mac. | `src/stop_audit.rs` | **Fixed** with a per-app allowance: Norns and Yarns get three laps before the audit calls it a failure. |

The `oc` module test `a_process_that_exits_with_a_module_running_does_not_terminate` re-runs the test binary
(`current_exe`) and is slow; it passes. Tests are not fully hermetic about the machine: `led_output.rs:161`
connects to real MIDI ports and prints "Connected to MIDI output (LEDs)" from inside `cargo test` (11 lines in the
full run).

### 10.2 Recommendations, ranked

1. **Make the preset tests deterministic. Done.** `stmlib::Random` now has a switch (`Random::SetPerThread`, patched in by
   `build.rs`, listed in `vendor/PATCHES.md`, off in the shipped app). The preset harnesses call `test_rng::isolate()`
   first, so each test thread has its own generator starting at the same value: a test's sound no longer depends on
   what else runs. No shared lock was needed. The full suite passed 3 runs of 3 (3,056 passed, 0 failed, 67 ignored).
   The Yarns and Norns `stop_audit` flakes are handled by a retry allowance.
2. **Add a real library target. Done.** `src/lib.rs` holds the 60 modules (`pub mod`); `src/main.rs` is the thin
   binary (`use portamax_sim::*;`, plus its two tests); the shell and the six galleries re-export the modules they used
   to include by `#[path]` (`pub use portamax_sim::{...}`), so `crate::app::...` paths in them are unchanged. Only
   visibility changed in `src/` (5 `pub(crate)` items the examples call became `pub`). Tests now run with
   `cargo test --release --lib` (3,121 tests: 3,053 pass, 67 ignored; `--bin portamax-sim` holds 2).
   Compile time, release, `-j2`, touching `src/util.rs` first (wall clock; the Mac was shared with another agent's
   build, load 5 to 6, so read the CPU times):

   | Target | Before | After |
   |---|---|---|
   | test build | 187 s (312 s CPU) | 162 s (277 s CPU) |
   | `flavour_gallery` | 132 s (211 s CPU) | 115 s (186 s CPU), after the library is built |
   | the shell, after a change in `src/` | 416 s (661 s CPU) | 545 s (732 s CPU): library plus shell |
   | the shell, after a change in the shell only | 416 s | 328 s (503 s CPU) |
   | the binary | 182 s (323 s CPU) | 122 s (211 s CPU) after the library; the library alone is 101 s |

   The shell's own `slint!` expansion is most of its build (about 5.5 minutes), so the library helps most when the
   shell is edited and when several targets are built together (the module tree is compiled once, not once per
   target). A crude check (`grep SlintExtra::<Name>` in `src/`, outside `app.rs`) finds no constructor for 27 of the
   53 `SlintExtra` variants. Some are live apps (Plaits, Clouds, Beads, Atlas) that must build theirs another way,
   so this is a list to look at, not a list of dead code.
3. **Split the shell. Done, as a move of code.** 10,461 lines became 1,822 (root) + 4,337 (`home_ui.rs`, the
   `slint!` blocks) + 1,762 (`map.rs`) + 873 + 820 + 245 + 240 + 132 + 98 + 93. Nothing was rewritten: whole
   top-level items moved, fields and methods got `pub(crate)`, the two `slint!` blocks' relative imports (`slint_common/`,
   `../assets`) were rebased for their new folder. Checked by rendering the preview of every app with the old and the
   new example binary and comparing the PNGs byte for byte. The Slint stayed inline (a `slint!` macro in
   a Rust file) rather than moving to `.slint` files: that needs `slint-build` or `include_modules!`, a change of
   build, not of layout. `main` is still one 1,260 line function.
4. **Retire or delete the single-app prototypes. Done: moved to `attic/examples/`.** 27 files, about 5,000 lines, that
   predate the shell: `slint_*_poc.rs` (15) and `slint_*_live.rs` (12). Each carries its own copy of the
   `#[path]` list. If nobody runs them, move them to `attic/examples`.
5. **Test hygiene (medium value, 1 day).** (a) one place for the process-global firmware locks (`instances::TURN`,
   `yarns::tests::TURN`, O&C `LOCK`) so a test cannot take one and forget the other; (b) `led_output` and other
   device-touching code should be off under `cfg(test)`; (c) a hermetic fixture folder for tests that want
   samples, as done for `sample_drum`; (d) pace or exempt wall-clock scripts (Norns) in the self-running audit.
6. **Warnings. Done, 268 down to about 55 distinct.** `cargo fix` (65 machine-fixable), then about 60 dead functions,
   constants and methods were deleted when nothing referenced them and put under `#[cfg(test)]` when only tests did,
   and unused imports and needless `mut` were removed. No blanket `#![allow]` was added. What is left (check with
   `cargo check --lib --tests --bins --examples`): never-read fields of DSP structs and parsed files (`amp_neural`,
   `tessera`, `trellis`, `pomplemouse`, `sylph/songs.rs`), a few unused methods kept as API (`reset`, `latency`),
   `plaits_ffi` items that only the `plaits_smoke` bin leaves unused, two unreachable patterns (`now_playing.rs:144`,
   `pedalboard/mod.rs:419`), two dead assignments (`osc_wt.rs:101`, `display_preview.rs:3894`), and the Slint
   `viewport-height` and `slint_new_apps` deprecations. **Caveat:** now that the modules are in a library, rustc no
   longer reports unused `pub` items, so the dead-code count understates what is unused; CI should still fail on new
   warnings. The files that carry `#![allow(dead_code)]` (`play_kit.rs`, `assign.rs`, `io_cards.rs`, `dread/`,
   `emcee/`) were not touched.
7. **Saves paths. Done.** `util::saves_dir()` (`PORTAMAX_SAVES_DIR`, else `<manifest>/saves`) is the one place that builds
   the folder; 20 modules that built `CARGO_MANIFEST_DIR/saves` by hand now call it, including the four that ignored the
   variable (`kria`, `voltage`, `controller_map`, `io_cards`). The test `util::saves_dir_tests` fails if a module builds
   the literal again. The per-copy keys (`util::instance::save_key`) are unchanged.
8. **Oversized app files (medium value, per file 1 day).** `collection.rs` 5,105, `kids_kit.rs` 5,011,
   `chop.rs` 4,095, `retro.rs` 3,945, `teletype.rs` 3,938, `bloom.rs` 3,729, `plaits.rs` 3,644, `prism.rs` 3,339.
   Several already have sub-modules by `#[path]`; the rest should follow the `circuits/`, `emcee/`, `loom/`
   folder pattern (a `mod.rs` plus parts), which `build.rs` already supports. `app.rs` (2,232 lines) mixes the
   trait with 50 payload structs; the payloads belong in `app/extras.rs`.
9. **Two patterns for one job (medium value, 2 days).** Persistence is `instance_params`/`restore_params` in 55
   apps but hand-rolled JSON in others; menus are the play kit in 56 apps and `slint_rows` in the rest;
   presets are generic in 20 banks and native in 7 apps. Pick the generic path as the default in
   `docs/ADDING_AN_APP.md` and list the exceptions with reasons.
10. **Dependencies (low risk).** `ureq` was unused (only the shelved Oracle needed it); removed in this branch
    (9 crates: `ring`, `rustls`, `webpki-roots` and friends). `gilrs` is compiled on every platform but
    `src/gamepad.rs` replaces it on macOS (6 crates, used by `gamepad_gilrs.rs` only); `minifb` is only the
    desktop window of the binary. Both can move behind a target or feature gate. `image` is used only in
    `pedalboard/tests*.rs` and could be a dev-dependency. `slint` is a dev-dependency, which is why plain
    `cargo test` builds 35 examples: use `--lib`.

### 10.3 Other findings

- **Camera and attic.** The vision engine is gone: no `tract` or `onnx` in `Cargo.toml` or `src/` code (only
  comments in `amp_neural/neural.rs:3` and `neural.rs:5`). Nothing in `src/` or `examples/` references `attic/`
  except the documented sources kept for other code. Leftovers: `assets/npu/*.onnx` and `*.pmxn` (gesture,
  hum, mouth, sorter, timbre, chords) belong to shelved apps; the `SlintExtra` variants for shelved apps
  (`Oracle`, `Pulsar`, `Forge`, `Tonestack`, `Visualizer`, ...) and `OracleExtra` (`app.rs:1259-1275`) are shell
  code for them; `docs/APP_FLAVOURS.md:282` still has a family "Camera, AI and clinical glass (8 apps)" and
  `docs/USER_MANUAL.md:250` still says "The camera is ..." (check the sentence against the device).
- **Same file in two places.** `src/apps/looper.rs` (1,314 lines, installed, a different app) and
  `attic/src/apps/looper.rs` (1,406 lines, the old four-loop app) share a name; a restore from the attic would
  overwrite the live app. Rename one.
- **Dead files in `src/apps`.** `forge_analysis.rs` (51 lines) and `sequencer_drums.rs` (395) are referenced only
  from `attic/`; `template.rs` is intentional. Nine apps have source and no manifest (`hum`, `kria`, `prism`,
  `rainmaker`, `sample_drum`, `skins`, `synth`, `teletype`, `voltage`), as `attic/README.md` explains.
- **Repository weight.** `work/` had 4,933 tracked files, 2.9 GB, of which 4,654 are `.wav` (`work/showcase/tr`
  alone is 4,397). `vendor/` is 134 MB, `site/` 54 MB, `attic/` 34 MB, `progress-shots/` 22 MB. Everything in
  `work/` is generated output: the `.wav` and `.mp4` files are now untracked (`git rm --cached`, ignored in
  `.gitignore`, files kept on disk), which stops new churn but leaves them in history; rewriting history or moving them to
  release assets is still open. `git count-objects`
  reports garbage objects (`tmp_obj_*`) in the main repo: `git gc` there.
- **Build time.** Measured: the `--no-run` test build took 6 min 04 s with a cold crate and a warm C++ cache
  (2 jobs, release); the shell example's rustc alone ran 4 min 35 s. `build.rs` re-runs whenever anything in
  `src/apps` changes (`rerun-if-changed=src/apps`) and checks about 30 C++ libraries against stamp files
  (`compile_cached`); the O&C firmwares (`compile_o_c_firmwares`) and Airwindows (one library from `vendor/airwindows`,
  1,576 tracked files) keep their own stamps. I did not time a cold C++ build, so which unit is slowest is not
  measured.
- **Documentation.** `CLAUDE.md` and `README.md` are current (generated counts). `docs/app-independence.md` and
  `docs/reliability-review.md` are older audits; `APP_FLAVOURS.md` still says "all 94 apps" while the install
  count is 102. `AGENTS.md` is 2,900 lines of work log: the log is useful, but sections 1 to 4 should be split off
  from it so a new contributor reads 150 lines, not 2,900.
- **`#[path]` includes of tests.** `*_preset_tests.rs`, `plaits_mix_tests.rs` and `port_audit.rs` are pulled in
  with `#[path]` to keep files small; `build.rs` recognises this. That is a good pattern and should be the
  documented one for splitting an app file.
