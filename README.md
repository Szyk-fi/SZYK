# ROVE by SZYK

**A portable, modular music workstation — instruments, sampling, sequencing, effects and performance in one device.**

ROVE is a hardware and software project building a dedicated creative environment for musicians, producers and live performers. Rather than a fixed-function groovebox, ROVE is designed around interchangeable software cartridges that share a real-time audio engine, modulation, routing and a consistent physical control surface.

> **Development status:** Active development. Desktop simulation and cartridge development are underway; production hardware and target-device acceptance are not yet complete.

## ROVE Next — current development

The next-generation architecture is developed in [the ROVE Next workspace](https://github.com/Szyk-fi/SZYK/tree/gpt/rove-next/rove-next). The default branch retains the earlier simulator as a reference and feature-migration baseline.

| Target | Design specification |
| --- | --- |
| Processor | Rockchip RK3588S2, ARM64 |
| Memory | 8 GiB LPDDR5 |
| Operating system | Dedicated Linux-based environment |
| Display | 1920 × 1080 at 60 Hz; AMOLED preferred |
| Audio | Initial engine contract: 48 kHz, 128 frames |
| Controls | 4 × 4 performance pad grid and dedicated physical controls |
| Expansion | Modular accessory ecosystem |

These are design targets, not verified production specifications.

### Creative environment

- Synthesizers, drum machines, samplers, recorders and sequencers.
- Shared audio routing, effects and modulation across cartridges.
- Cartridge Studio and desktop development tools for building and testing instruments independently of the main environment.
- Live performance, DJ workflows and visual synthesis.
- Integration of established open-source DSP engines, with upstream attribution and license tracking.

### Engineering approach

ROVE Next uses a harness-first Rust architecture with explicit subsystem boundaries, real-time audio safety checks, regression tests and controlled dependency approvals. Existing instruments and presets are migrated behind adapters rather than discarded. Desktop testing supports development before prototypes arrive; it does not replace hardware performance and acceptance testing.

| Area | Status |
| --- | --- |
| Rust runtime and cartridge architecture | In development |
| macOS development lab | Available for development and testing |
| DSP and legacy feature migration | Ongoing |
| Dependency security and automated quality gates | Ongoing |
| Production Linux device service and compositor | Planned / not complete |
| Hardware prototypes and device acceptance | Pending |

### Start developing ROVE Next

```sh
git clone --branch gpt/rove-next --recurse-submodules https://github.com/Szyk-fi/SZYK.git
cd SZYK/rove-next
python3 harness/check.py full
```

See the [architecture](https://github.com/Szyk-fi/SZYK/blob/gpt/rove-next/rove-next/ARCHITECTURE.md), [roadmap](https://github.com/Szyk-fi/SZYK/blob/gpt/rove-next/rove-next/ROADMAP.md), [macOS lab guide](https://github.com/Szyk-fi/SZYK/blob/gpt/rove-next/rove-next/simulator/macos/README.md) and [acceptance criteria](https://github.com/Szyk-fi/SZYK/blob/gpt/rove-next/rove-next/simulator/macos/ACCEPTANCE.md).

## Legacy simulator — reference implementation

The following documentation describes the earlier simulator on the default branch, not the current hardware target. It remains useful for feature parity, DSP reference and migration testing.

### Quickstart

```sh
git clone --recurse-submodules https://github.com/Szyk-fi/SZYK.git portamax-sim
cd portamax-sim
cargo run
```

`--recurse-submodules` matters — `vendor/eurorack` (Emilie Gillet's open-source
eurorack firmware) is a git submodule. If you already cloned without it:

```sh
git submodule update --init
```

`cargo run` launches the main simulator: an `embedded_graphics`/`minifb`
window standing in for the device's real screen, driven by keyboard, a
connected MIDI controller, or (macOS only) a PS5 DualSense controller. There's
also a Slint-based UI preview of the same underlying app logic:

```sh
cargo run --example slint_home_live
```

The first `cargo run` will take a while — it's building the whole DSP
engine plus several vendored C++ libraries via `cxx`. Subsequent builds are
incremental.

#### Running the tests

```sh
cargo test
```

### Controls

- **Keyboard**: arrow keys navigate, `[`/`]` and `,`/`.` are the two
  encoders, `\` and `/` are their clicks, number/letter keys `1234 QWER
  ASDF ZXCV` are the 4x4 pad grid, `F1`-`F4` are the top row.
- **Push 2**: native support starts automatically in the simulator and full
  Slint app. Eight encoders edit paged parameters; Page buttons or Swing browse
  banks, and all 64 pads can play keyboard layouts. The display shows controls
  and values. See [the Push 2 guide](docs/PUSH2.md).
  Other MIDI controllers use the note/CC map in `src/controller.rs`.
- **Play one app, edit another**: choose the playing instrument in the
  **MIDI ARM** selector below ROVE's console. Every installed MIDI instrument
  is available. On Push, lower display button 2 arms/disarms the instrument;
  Shift + that button opens the target picker. **Disarm** stops keyboard/pad
  input; **Follow screen** restores automatic routing. The framebuffer
  simulator uses F5/F6.
- **PS5 DualSense (macOS only)**: D-pad navigates and edits values, face
  buttons and shoulders map to select/back/F2/F3/Mixer/Home, right stick
  browses (left stick is intentionally unused — see `src/gamepad.rs` for
  why). Needs `GameController.framework`, which is macOS 11.3+ only; no
  gamepad support on other platforms yet.

Full navigation semantics (what each button does in which context) are in
[docs/USER_MANUAL.md](docs/USER_MANUAL.md#1-navigation-basics).

### Platform support

Developed and tested on macOS (Apple Silicon) only.

**Confirmed macOS-only**: gamepad support (`src/gamepad.rs`). It's built on
Apple's `GameController.framework` and hard-gated behind
`#[cfg(target_os = "macos")]`, with its `objc2`/`objc2-game-controller`
dependencies correctly scoped to macOS in `Cargo.toml` — on another platform
those dependencies simply aren't pulled in and the gamepad thread never
spawns. Keyboard and MIDI control aren't affected by this and keep working
regardless.

**Architecturally cross-platform, but never run or tested anywhere but this
Mac**: everything else. Audio (`cpal`), the window/framebuffer (`minifb`),
and MIDI (`midir`) are genuine cross-platform crates with real Linux/Windows
backends, and the vendored C++ DSP (compiled via `build.rs` using the `cc`
crate) has no Apple-specific flags or frameworks linked — it should build
anywhere with a working C++ toolchain, but that toolchain requirement itself
(Xcode Command Line Tools vs. `build-essential` vs. MSVC) is untested
friction on other platforms. In short: nothing but the gamepad is *known* to
be macOS-only, but nothing except the gamepad is *verified* elsewhere either.
If you try another platform, please report what breaks (or what works).

### The Retro app and ROMs

One app, **Retro**, is a multi-console emulator front end (NES, SNES, Game
Boy/Color, a fixed set of classic arcade boards, and an in-progress Neo Geo
core). No ROMs, BIOS files, or copyrighted sample content ship with this
repo — `roms/` and `saves/` are entirely gitignored, and you supply your own
legally-owned dumps under `roms/<console>/`. See
[docs/USER_MANUAL.md](docs/USER_MANUAL.md) for the exact folder layout each
console expects. Controls, save states, per-game settings, patch ports and the
licence of every emulator crate are in [docs/RETRO.md](docs/RETRO.md); the
Files app also opens a `.nes`/`.sfc`/`.gb` file in Retro.

**Current known limitation**: the Neo Geo core is real but incomplete — it
needs a user-supplied BIOS dump to make any progress past boot, and even
with one supplied, a real cartridge currently stalls before producing
visible video (documented in detail in `Console::NeoGeo`'s own doc comment
in [src/apps/retro.rs](src/apps/retro.rs)). Every other console in Retro
runs real games end-to-end.

### Known issues / what's still in progress

This is a testing build, not a finished product. Notable rough edges:

- Neo Geo emulation (see above) — boots, doesn't yet render.
- Portal's patch matrix doesn't persist patches across sessions yet.
- Some apps' bespoke visualizers haven't been ported into the connected
  Slint shell (`slint_home_live`) yet — they render generic parameter
  lists there instead of their own screen.

If you hit something that looks broken and isn't listed here, it probably
is a bug — please report it (see below).

### Reporting issues

Open an issue on this repo: <https://github.com/Szyk-fi/SZYK/issues>.
Include what you were doing, what you expected, and — if it's a crash —
whatever the terminal printed.

### License

MIT — see [LICENSE](LICENSE). This covers ROVE's own code only; bundled
third-party DSP sources (the `vendor/eurorack` submodule, vendored crates)
keep their own original licenses.


#### PSYCHE visual synthesis (experimental desktop companion)

See [PSYCHE setup and testing](apps/psyche/README.md). Open PSYCHE in Utilities to monitor a playing app and launch the bundled browser workstation or Canvas2D lab.


#### Unified ROVE BB simulator (1080p)

The current `main` contains the 960 × 540 logical / 1920 × 1080 physical panel viewer. Launch `cargo run --release --example slint_home_live -- --view pixel-perfect` (also the default when no arguments are passed). Other modes: `--view compact`, `--view large`, `--view fullscreen`, `--view device`; add `--software` for diagnosis without WGPU. See [target profile](docs/ROVE_SIM_TARGET.md) and [1080p migration](docs/ROVE_NATIVE_1080P.md).

Build the native helpers for MILK and LIQUID LIGHT before entering those apps. PSYCHE remains a desktop browser companion launched by its ROVE app. Prism 3D uses Slint's shared WGPU device. See [integration notes](docs/ROVE_UNIFIED_VIEWER.md).


#### DJ native performance panel

Open Utilities → DJ for the [native four-deck performance surface](apps/dj/README.md). Load audio from the local media library, use the fixed bottom slider bank and switch TALL/WIDE directly. The previous browser suite remains a reference, not the normal launch path.
