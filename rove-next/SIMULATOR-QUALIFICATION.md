# Simulator qualification

The fixed target is RK3588S2, AArch64 Linux, 8 GiB RAM, 1920×1080 at 60 Hz,
48 kHz audio and 128-frame blocks. Host timing is not target silicon timing.

## Virtual peripherals

Trusted host operator commands (not cartridge permissions):

- `pads 60 0:100,15:127` replaces the performance note snapshot.
- `pads 60 -` releases it.
- `device hand 250` supplies synthetic distance in millimetres.
- `device hand -` simulates loss of target.
- `device attach 0 1` inserts synthetic card identity 1 into slot 0.
- `device detach 0` removes it.
- `device status` reports hand distance and four slot identities, with
  absent values represented by a dash.

Peripheral state is transient and independent of project recovery. Slot
identities do not grant capabilities or model electrical hotplug. Sensor
readings are not yet modulation sources. Desktop pads use the merged note
bus so MIDI ownership is preserved.

## Build qualification

On a Linux machine with Rust's aarch64-unknown-linux-gnu target and an
appropriate AArch64 linker installed, run from rove-next:

```sh
python3 harness/check.py fast
python3 harness/check.py full
cargo check --workspace --all-targets --locked --target aarch64-unknown-linux-gnu
cargo build --release --locked -p rove-runtime --target aarch64-unknown-linux-gnu
```

Execute the resulting runtime on AArch64 Linux (or a suitable user-mode
emulator) and compare device-profile with the fixed target. Cross-checking
alone does not establish runtime correctness. No cross-build result is
claimed here.

## Remaining qualification

Native engine heap accounting, GPU allocator integration, peripheral
routing to cartridges, physical bus simulation, crash isolation and
target execution still require implementation or validation. Existing
resource reservations do not measure process RSS.
