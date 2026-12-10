# ROVE RK3588S2 app migration — 01: Plaits

Scope: one app at a time. VCV Rack integration is excluded. No changes to the other apps, the shared live home, manifests, Cargo dependencies, or the DSP.

Run from repository root on Apple Silicon macOS:
```sh
git submodule update --init --recursive
cargo run --release --example rove_plaits_rk3588
# display-only 16:9 preview (keyboard pads):
cargo run --release --example rove_plaits_rk3588 -- --panel-only
# compile/test
cargo test --release --example rove_plaits_rk3588
```

This separate example links the existing PlaitsApp, original C++ Stock and Palette firmware via existing FFI, and CPAL audio host. It pages through the real controller settings, using controller_adjust; the pads deliver real Input gates with simulated pressure. Keyboard 1234 QWER ASDF ZXCV uses row-major pad IDs; lower left is pitch rank zero. Mouse and keyboard held states are merged. ALL OFF releases the pad gates (the real envelope still decays). The initial output master gain is 25%. Audio device failure is reported by the existing host.

BB/AL geometry: 260 x 100 mm front, module 160.9056 x 89.1344 at (5.5472,5.4328), active-area centered study 154.9056 x 87.1344 at (8.5472,6.4328). Native target 1920 x 1080; preview scales to the host window and is not an electrical display test. 16 pads of 20 mm, 21 mm pitch, origin (171,12); right aperture at (247.5,2.5), 5 mm diameter. No platter, speaker, left sensor, or shoulder controls in the new frame. The right sensor is a simulated scalar input only; the app's existing expression assignment determines its effect. No hardware drivers or cartridge protocol changes. Four expansion slots remain a hardware target; not implemented in this app-only view.

This is an isolated app-migration prototype, not a port of the existing wide/slide Plaits UI. Preset browser, routing UI, live visualizer, MIDI input, touch pressure/velocity and keyboard focus-loss handling still require integration; the existing shared simulator remains available unchanged. Use ALL OFF if a key release is lost. No Mac or ARM64 build has been run by ChatGPT; test commands above are the first verification gate. Do not treat this as a bootable OS.
