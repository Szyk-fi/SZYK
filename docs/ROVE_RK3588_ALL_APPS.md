# ROVE RK3588S2 full application compatibility preview

The repository at the migration base contains 141 built-in manifests (24 Mutable Instruments and 117 others). The new opt-in mode uses the original unified Slint home, Registry, lazy DSP processors, routing, preset and Studio infrastructure for the existing built-in catalog. No app is rewritten, no new app or VCV Rack dependency is added. SD-cartridge manifests are not included in this preview. The previous single-app MI and Plaits examples remain available.

## macOS
```sh
cargo run --release --example slint_home_live -- --rk3588
cargo run --release --example slint_home_live -- --rk3588-panel
cargo run --release --example slint_home_live -- --rk3588-list
```

The first command presents a nominal 260 x 100 mm front, 16 20 mm pads, four illustrative cartridge rim markers and the right sensor only, with a 960 x 540 logical 16:9 panel (1920 x 1080 physical at 2x). Below the case are deliberately labeled desktop compatibility inputs, including a virtual wheel, shift/next, D-pad and volume/restart. These are not physical controls of the new ROVE. They keep old app contracts testable until each app gets a touch-native control mapping. If the window is too small for the enclosure it shows the panel only. The second command requests a 1920 x 1080 logical panel-only window; actual physical pixel dimensions depend on the OS, display scaling and window manager. Native panel mode and full-window mode must be tested separately. The actual AMOLED active area/offset and connector positions remain unapproved. The four markers do not modify the existing cartridge driver or slot configuration.

All existing interfaces are reused, not individually redesigned or validated. Some fixed-size components will require layout work for 16:9, and controls using the removed hardware must be redesigned. Legacy screen recorder is intentionally disabled in this mode because its crop is hard-coded. The standard legacy launch is unchanged. Existing saves/settings are still used by the app; use a separate worktree for development. Mac build, individual apps, performance and ARM64 Linux are unverified. No hardware drivers or OS image are provided.

## Verification
- Run the list command and verify 141 manifests, then launch the profile and check the printed implemented-app count.
- Test normal launcher, preset browser, Studio, mixer and patch workflows.
- Compare each app against its legacy view, verify touch hitboxes, pad release and real audio/transport/utility behavior. Record per-app pass/fail.
- Run the existing lib test suite and compile both the live example and the single-app examples before merging.
- Legacy launch `cargo run --release --example slint_home_live` must remain unaffected.
