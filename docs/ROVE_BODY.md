# The ROVE body in the simulator

The simulator window draws the device in one of two ways. A window smaller than 1660 x 820 px (or `--view` panel modes)
shows only the screen; a larger one (`--view device`) shows the whole front with the desktop test inputs below it.

## What the device is (as drawn, 11 Dec 2026)

- 7" 1080p AMOLED, native 1080 x 1920 portrait, used landscape as **1920 x 1080**. Active area 154.9056 x 87.1344 mm.
- The shell's logical screen is **960 x 540 px**, drawn at 2x on the panel. Apps draw a 640x360 canvas, scaled 3x (`src/display.rs`).
- **16 pads**, 20 mm square at 21 mm pitch, right of the panel.
- **One depth sensor**, top right, with a hand LED. Drag up in its box to bring a hand closer.
- **Three cartridge slots** on the top wall, 40 mm wide each (centres 28, 84, 140 mm), and **MIDI in** as a 3.5 mm TRS-A jack beside them (centre 205 mm).
- 2S battery. **No speaker, no left sensor, no F-keys, no platter, no shoulders on the device.**
- No bottom bar. A small corner menu (bottom-left of the screen, `frame_chrome.slint`) lists the four soft actions the app
  supplies (`bar`, slots 0 to 3: Settings or Home, the app's second and third action, Mixer); empty slots are not shown. Apps
  will own their other actions as on-screen buttons (UI redo).

The body is 260 x 100 mm, a simulator layout rather than a mechanical drawing; nothing here is checked against a unit.

## Where it lives

| Part | File |
|---|---|
| Window, properties, geometry of the screen | `examples/slint_common/device_frame.slint` |
| Plate: pads, sensor, cartridge slots, MIDI jack, bezel | `examples/slint_common/frame_body.slint` |
| Title row, hint, soft keys, MIDI picker | `examples/slint_common/frame_chrome.slint` |
| Desktop test inputs (D-pad, L1/R1, platter, volume, restart) | `examples/slint_common/frame_desktop.slint` |
| Shared list column | `examples/slint_common/param_list_column.slint` |
| Press-and-hold widgets | `examples/slint_common/frame_widgets.slint` |
| The numbers, and tests that read the Slint | `src/rove_body.rs` |

The desktop test inputs exist only because some apps still read the D-pad, shoulders and platter; they are labelled as not on
the device. `PORTAMAX_VERIFY=rove_body` (`rove_body_check.rs`) drives the pads, the sensor and the volume keys with real
pointer events at the positions `src/rove_body.rs` gives.
