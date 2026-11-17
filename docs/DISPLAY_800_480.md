# 800 × 480 landscape display

The proposed panel is 5:3. The shared Slint device shell now lays out an
800 × 480 screen, with 40px title, 24px hint and 48px function bar: the
ordinary app body is 800 × 368. Full-screen apps receive 800 × 432 above a persistent 48px touchscreen action bar. Boot logos alone occupy the complete panel.
The 1530 × 664 enclosure view draws the body to scale from the mechanical master (7.4 px per mm, see
[ROVE_BODY](ROVE_BODY.md)): the plate window is the 800 × 480 screen, the pad deck, D-pad, stick, depth sensors and rim keys
sit where the CAD puts them, and the camera is gone. Function actions live in the touchscreen; there is no physical F-button row. Smaller
windows show a centered 5:3 panel without the surrounding enclosure; larger
windows center the enclosure. The native simulator window resizes with
aspect-preserving scaling.

Shared parameter rails show five 44px rows, with selection and ± editing
through the existing app navigation contract. Windowing preserves access to
long menus. Launcher entries are 44px; categories scroll. Dedicated rails
forward the same callbacks. Rev2 has larger actions and section tabs and a
repositioned keyboard. Each app retains its own palette and visual identity.
The special illustrated style remains confined to the existing ten Kids apps.

## Raster content and visualizers

`display::PANEL_WIDTH` / `PANEL_HEIGHT` are 800 / 480. `display::WIDTH` /
`HEIGHT` remain the 640 × 360 **logical app drawing canvas**. Changing those
constants blindly would break existing artwork, pixel-buffer indexing and
pointer contracts throughout the app library.

The native simulator presents that canvas at 800 × 450, uniformly scaled by
1.25, with 15px black bars above and below. Slint raster panels similarly use
`image-fit: contain`, with source dimensions carried from `ScreenExtra` and
the inverse transform used for touch coordinates. Retro retains its source
video dimensions and contain-fit. Slint vector panels lay out using the new
available space; raster artwork is not stretched, cropped or relabeled as
native 800 × 480 artwork. The website mockup uses the same 800 × 480 opening
and proportional 640 × 360 drawing adapter.

This is an intentional compatibility path for all existing pixel-drawn apps,
not a claim that each app's artwork has been redrawn at 800 × 480.

## Touch and hardware limits

The desktop Slint integration currently forwards one pointer gesture per
TouchArea. This change does not implement the FT5426G I²C driver or contact-ID
routing, and does not establish ten-finger performance support. Physical
multitouch, touch calibration, display timings and RGB/backlight wiring must
be validated on target hardware. Existing pads, MIDI and desktop keyboard
remain available. The simulator's RGB565 raster format also remains unchanged;
this work does not claim to configure an RGB888 MCU framebuffer.

## Verification

`cargo check --example slint_home_live`

`cargo test --lib`

`cargo run --example slint_home_live -- --render-display OUTPUT_DIRECTORY`

The display renderer enumerates all 116 installed manifests and captures actual app
play/menu states at 800×480, 1000×600, 1530×664 and 1600×900. It also captures
the launcher and startup logos and writes coverage.csv. Use
`PORTAMAX_RENDER_APP` with comma-separated app names/IDs for a smaller run.
Rendering does not prove every state fits; inspect captures, particularly
expanded menus, long labels, media browsers and loaded games. No synthesized
placeholder screen is substituted for app output.

Launcher previews: the right-hand pane of the Apps list shows `assets/app_previews/<app id>.png` (400x240, palette
PNG, about 10 KB each, 1 MB for all apps), the live app's own 800x480 play screen shrunk by
`tools/gen_app_previews.sh` (`PORTAMAX_PREVIEWS_ONLY=1 ... --render-display`, then `tools/make_app_previews.py`). Run it
after changing an app's screen or flavour (`tools/gen_app_previews.sh sorter,keyboard` for a few), and commit the PNGs.
The images are decoded when an app is first highlighted and cached (`launcher_preview` in slint_home_live.rs), so
scrolling swaps cached images. `manifest::tests::every_app_has_a_tracked_launcher_preview` requires a 400x240 file per
app id (or an entry in its ALLOWED_MISSING list) that git tracks, and no file for an app that is gone.

Console refinement (superseded by the scale drawing above): the older 1420×560 enclosure had 87px pads and a camera lens. The display remains 800×480; the enclosure view is now drawn in millimetres (`src/rove_body.rs`) and finished as the owner's silver reference render (`docs/ROVE_BODY.md`, "Look"); the screen window is still exactly 800×480 and the SZYK speaker slots mentioned below are now thin horizontal slots.

Touchscreen gestures: tap an app to open it; drag the app rows vertically to
browse without launching. The launcher scrollbar also supports click/drag
seeking. Shared play knobs and parameter rows increase on upward drags and
decrease on downward drags; Rev2 retains its direct knob drags. The browser
preview follows the same gesture conventions. SZYK grille now uses 94 larger
6.5px holes; left slots removed, camera up 10px and hand sensors down 10px.

Live touch repair: launcher gestures live on a persistent list surface rather
than repeated rows, surviving model replacement during a press. Open
Application is tappable. Unchanged parameter-name models are retained to
preserve drags. Browser input queues pointer down/up edges so fast taps are
not lost between frames. SZYK grille uses rounded slots rather than holes.

Shared app control coverage: play-column pads emit down/up/cancel gates;
pad-layer chip triggers the existing F2 action; Menu triggers the R1 edge;
on-screen stick and hand controls update the same expression values as the
console. These bindings exist in both ordinary and full-screen play-column
placements. New-app pad widgets now emit release/cancel too. Browser play
kit exposes the equivalent controls, menu row editing and a Play return.
Regression captures include Atlas, Anemone and Plaits at all four display sizes.
