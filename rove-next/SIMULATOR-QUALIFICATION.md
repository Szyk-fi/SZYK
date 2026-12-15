# Phase 1 — controlled simulator qualification

The fixed device profile is a functional development target, not a model of
RK3588S2 execution speed. No physical prototype is required for these checks.

## One-command local qualification

From the ROVE Next workspace:

```sh
bash simulator/phase1.sh --report /tmp/rove-phase1-report.json
```

This runs the independent supervisor tests, both existing harness gates, a
locked release build and the complete shipped cartridge/author catalogue.
It also starts a private host, exercises performance and virtual peripherals,
exhausts the virtual graphics budget, deliberately exits through the existing
oversized-request guard, and restores a checkpoint in a fresh process. Restored
settings must match while held notes and virtual device state are cleared.
The optional report is create-only. Choose a new filename for repeat runs.

To test a single candidate without installation into the main OS:

```sh
python3 simulator/qualify.py --candidate /path/to/draft.rovesrc
python3 simulator/qualify.py --candidate /path/to/app.roveapp --media-dir /path/to/lab-wavs
```

Each operation uses a new trusted runtime process and private data directory.
Every catalogue audition has its own fresh HOME, working directory and copied
media, preventing one candidate's transient files from affecting another.
Schema 2 reports include SHA-256 fingerprints of the runtime and tested
candidate bytes, so results can be matched to the actual artifacts.
Asset staging copies bounded regular WAV files; it never links them into the
production store. The supervisor enforces CPU time, wall time and file/output
limits, and an 8 GiB address-space ceiling on native Linux workers. That
ceiling is not process RSS or a guarantee of matching target heap usage.
macOS and emulator workers use the logical resource reservations, not the
Linux address-space ceiling. The native App Maker additionally supervises
each author operation with bounded output and a 120-second deadline, stages
its own media copies and retains explicit user-selected export destinations.

This is fault and data isolation for trusted builtins and bounded interpreted
cartridges, not an operating-system security sandbox for arbitrary native code.
The runtime does not admit arbitrary cartridge executables. Production live
instances still share the trusted audio host; per-app OS-level containment is
a separate architecture task.

## AArch64 Linux functional qualification

Use an AArch64 Linux VM on the Mac (no prototype required), or a Linux host
with the AArch64 Rust target and linker already installed:

```sh
bash simulator/phase1.sh --arm64 --report /tmp/rove-arm64-report.json
```

On an x86 Linux host with QEMU user-mode and an AArch64 sysroot:

```sh
bash simulator/phase1.sh --arm64 --qemu /usr/bin/qemu-aarch64 --sysroot /usr/aarch64-linux-gnu
```

The runner checks the actual ELF architecture and executes the same functional
catalogue and host tests. It does not infer a pass from cross-compilation.
An emulator/sysroot and linker are external prerequisites, not new Cargo
dependencies. Host timing and emulated timing are diagnostics only.

## Virtual hardware

Trusted operator commands (not arbitrary cartridge permissions):

- `pads 60 0:100,15:127` and `pads 60 -`: full pad snapshot and release.
- `device hand 250` / `device hand -`: synthetic millimetres / lost target.
- `device hand-connect 0 gain 0.5` / `device hand-disconnect 0 gain`: transient modulation, base controls unchanged.
- `device attach 0 42` / `device detach 0`: synthetic card identity lifecycle.
- `device slot-signal 0 42 1 gate 1`: validate identity and own a target signal input until removal.
- `device status`: sensor reading and four slot identities.
- `device routes`: active hand and expansion routes; `device slot-disconnect 0 42 1 gate` resets and releases an individual input.
- The SESSION screen provides hand routing, signed depth, expansion gate injection and explicit route removal.
- `device gpu-allocate 1 1920 1080 3`: allocate three CPU-backed RGBA8 surfaces (24,883,200 bytes).
- `device gpu-clear 1 0` / `device gpu-release 1`: fill and release a surface handle.
- `resource-detail`: logical DSP RAM plus active virtual surface bytes, graphics budget and interpreted instruction budget.

Graphics allocation is bounded to 64 MiB with actual host-memory backing.
This is not Metal, Vulkan or Mali driver allocation, rendering or performance.
Surface handles, card routes and hand readings are transient, not checkpoints.
Native DSP and decoded sample reservations are partial and conservative;
allocator overhead, temporary peak allocations and physical electrical behavior
are not fully modelled.

## Acceptance

Source implementation and passing functional reports are distinct. Run the
full harness on the exact candidate and retain the generated report. Native
macOS interaction, ARM64 execution, complete memory accounting and measured
GPU/CPU timing must not be marked as passed without their respective evidence.
Physical-driver and target thermal calibration remain deployment tasks.
