# ROVE native 1080p display migration

Target: 1920 x 1080 physical pixels, landscape. A 2x device scale gives 960 x 540 logical pixels. Native Slint components are laid out and rendered at the new size (no scaled 800x480 screenshot). Existing raster/pixel-art apps and 800x432 wide canvas images are still contain-fitted, with their original coordinate space; those need separate vector/high-resolution artwork redesign where desired. DSP, presets, projects and the 141 existing built-in manifests are unchanged.

## Mac: run the full catalog at the target
```sh
cargo run --release --example slint_home_live -- --rk3588-panel
```
The mode sets SLINT_SCALE_FACTOR=2 before window creation and requests a physical 1920x1080 window. Slint winit/linuxkms supports this override; the actual desktop window manager can constrain the request. The console reports the actual physical size and scale at startup. The full enclosure view (--rk3588) remains a desktop compatibility preview.

## Audit every existing application
```sh
cargo run --release --example slint_home_live -- --render-1080p target/rove-1080p
python3 tools/check_rove_1080p.py target/rove-1080p
```
The existing offline renderer builds real app state and renders play and menu views, with 2x DPI dispatched to the software window. It asserts the 960x540 logical viewport and full-panel origin and exports 1920x1080 physical PNGs. For the current catalog that is 282 app captures plus launcher and two boot logos. The Python 3.11+ checker matches the actual built-in manifest IDs, coverage rows and PNG dimensions. A single-app test can use PORTAMAX_RENDER_APP=plaits (the full coverage checker will intentionally fail a partial run). Use an empty output directory to avoid stale PNGs. Existing 800x480 pointer tests remain separate; this audit does not certify hit targets, layout clipping, visual quality, or audio performance. Native app-specific layout review is required.

The shared recorder now reads the actual logical panel rectangle from Slint and uses the window scale to crop; it is available in desktop mode, with no auxiliary recorder window in panel-only mode unless PORTAMAX_RECORD_CHECK is set. No source renderer for raster/legacy wide canvases has been rewritten. No compilation or rendering was executed in the ChatGPT environment. No claim of passing all apps until the audit and individual review actually run.
