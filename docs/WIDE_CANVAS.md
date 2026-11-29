# WIDE CANVAS

An app's picture can be wider than the 800 x 432 screen. The screen is a window onto a side-scrolling canvas of **panels**, and the shell does the scrolling. Dexed was the first app on it (five panels, `docs/DEXED.md`); Studio (`docs/STUDIO.md`), Colossus (seven panels, `docs/COLOSSUS.md` section 11) Acid Lab (eleven panels, `docs/ACID_LAB.md`) Pomplemouse (eleven panels, `docs/POMPLEMOUSE.md`) Dread (sixteen screens, modal, its own palette, `docs/DREAD.md`) Plaits (thirteen screens, one slide, light and dark palettes, `src/apps/plaits_wide*.rs`) and Pedalboard (seven panels, `docs/PEDALBOARD.md`) followed. `src/ui_kit/wide_kit.rs` is the shared widget kit for the apps that follow: one widget list drawn and hit-tested together, sliders with fine adjust, buttons, custom graphs, the pan rows and an audit of the touch map. Code: `src/ui_kit/pan.rs` (the whole mechanism), the `App` trait defaults in `src/app.rs`, the wiring in `examples/slint_home_live.rs`. Concept and pictures: `concepts/sidescroll/`.

## What the app does and what the shell does

An app opts in with `fn wide(&self) -> Option<&'static WideSpec>` (panels with a name and a width, the gap and the margin). Everything else has a default, so an app that is not wide never sees any of it.

| App provides | Shell provides |
|---|---|
| `paint_window(view_x, w, h)`: the 800 x 432 RGBA window of its canvas, shifted left by `view_x`. It paints only what shows, never the whole canvas | the pan itself (platter, slider, finger, D-pad), momentum and snapping |
| `slint_pointer_wide(x, y, view_x)`: a touch in window pixels with the view offset latched when the finger came down. True when it landed on a control | the edge indicators (a dimmed 48 px strip with a chevron where another panel is, a 2 px hairline at the ends) and the slider along the bottom |
| `focus_panel()`: a panel it wants in view (a tap that opens something elsewhere) | the platter priority rule and the motor command for the detents |
| `take_panel_hop()`: a D-pad left or right it had no use for | the per-app panel memory for the session |
| `wide_modal()`: true while a keyboard covers the whole window (no slider, no strips, no pan) | |
| `pan_settings()`: the four pan settings | |

Layout in canvas pixels: panel pitch 704 + 16 gap = 720, so at rest a panel sits centred with 32 px of its neighbour showing at each side (offset `720 k - 48`, range -48 to 2832 for five panels). Header (y 0 to 48) and slider strip (y 380 to 428) are fixed; the app's content band is y 52 to 372.

## Moving

* **Platter**: relative, `dx = dtheta / (TAU / n) * 720` with `n` the "Pan: Detents" setting, default 4, so a quarter turn per panel. The direction is natural by default (turn right, the canvas moves as if the platter dragged it) and reversible. On release the platter's angular velocity carries on (time constant 0.25 s, stops under 60 px/s; a flick above 300 px/s goes at least one panel in its direction) and then settles on a panel with a critically damped spring. "Pan: Momentum" off snaps straight to the nearest panel.
* **Slider** (inside the picture, y 380 to 428): a thumb at least 48 px tall that is the visible share of the canvas, with the panel names under it at the snap positions. Drag the thumb with a finger (a press on the empty track takes the thumb to the finger), tap a name to go there, or flick the thumb: its speed carries on (same momentum and settle as the background and the platter) unless the finger paused for 0.1 s before it lifted. The "Pan: Momentum" setting turns the carry-on off for all of them.
* **Finger on the background**: a press that lands on no control drags the canvas (with a little slop before it starts), with the same momentum.
* **D-pad left / right**: the play view uses it to turn the focused dial. Dexed hops a panel only when the D-pad turned nothing (the dial is at its end), so no function is lost.
* Per-app panel memory: reopening the app returns to the panel it was left on (for the session; it is not saved).

## The platter belongs to one owner at a time

1. a finger on the slider
2. the hold-modifier (not wired, see below)
3. the **platter-mode tile** set to PAN (only an app that keeps the platter has the tile)
4. an app that returns `platter()` from its own `App` impl (Scribble, Etch and FATHOM-style apps keep it)
5. a wide app without `platter()`: the shell pans

`platter_owner_with(wide, slider, modifier, toggled, app_keeps)` (and `platter_owner` without the tile) is the whole rule and is unit tested, along with a test that Scribble, Etch and FATHOM (not wide) are never touched by the shell. When the shell owns the platter the app's input reads "no hand" so it does not also react. The shell's old jog behaviour (an app with no motor sees the platter as a stick for scrolling) is suppressed for wide apps so it cannot also drive Dexed's stick routing.

### The platter-mode tile (an app that keeps the platter)

The concept called for the leftmost menu button as a hold-modifier. That button is F1 = **Home** (`docs/CONTROL_CONTRACT.md` 4.4: "Home always works") and no other button is free, so the owner chose an on-screen switch. An app that returns `platter()` gets a tile at the right end of the bar (`TOGGLE_W` 128 px, the track gives up that width and an 8 px gap): `PLATTER / APP USES` (flat) or `PLATTER / PANS VIEW` (accent). A tap flips it (`WideShell::toggle_platter`, state per app name, session only). While it is on PAN the shell owns the platter (`Owner::Toggle`): the app's input reads no hand and the shell commands the detents; the motor command of the shell wins over the app's (`examples/slint_home_live.rs`). The edge strips, the D-pad hop, the slider and the background finger work whatever the tile says. `WideShell::set_modifier` (a held button) is still there, tested, and unused. **Podcast is the first wide app that keeps the platter** (it rides the focused fader, `docs/PODCAST.md`, "The platter"), so the tile is live there: `APP USES` (the platter rides the control, the view is panned with R1, the strips, the bar and the background) or `PANS VIEW` (the shell pans, Podcast sees no hand). The picture `dexed2-10-tile-pans.png` shows the tile on another app.

## The haptic detents (estimates, never felt)

While the shell commands the platter it asks for `Haptic::Detents { count, strength 1.5 mN m }` between the panels, and `Haptic::Stops { strength 3.0 mN m }` within half a panel pitch of either end, torque limited to 4 mN m. The simulator's motor model has these numbers; **nobody has felt them on a real motor**, and the swap between detents and stops is unverified. "Pan: Detents" off turns the motor command off (the platter is then free). The detents are absolute in the motor model (the first at angle 0), so the shell re-bases the anchor to the nearest notch at rest.

## Settings

Four extra rows after the app's controls (they are not kit controls, so the pad layers and the assign routing keep their counts): `Pan: Turns per panel` (1/1 to 1/8 turn, default 1/4), `Pan: Direction` (Natural / Reversed), `Pan: Momentum` (on), `Pan: Detents` (on). Labels are stable and saved with the instance; a save with none of them leaves the defaults.

## What the audio thread does

Nothing here runs on the audio thread. The pan, the platter reading and the painting are on the UI timer; the app's audio code is unchanged.

## Tested

`src/ui_kit/pan.rs` tests: snapping, offset clamps, momentum decay, thumb mapping both ways, label hit-testing, platter priority (with and without the tile), the tile through the shell's pointer path (toggle, per app, the app's hand hidden while it pans, the track shortened, the tile drawn in both states), the thumb following a finger, a flick on the thumb coasting, a stopped finger not flicking. `src/apps/dexed/tests.rs`: the pointer offset latching, the D-pad hop, every panel driven headless, Scribble / Etch / FATHOM unchanged, the pan settings round trip. The shell wiring itself (`examples/slint_home_live.rs`) is not covered by a test: it is exercised by the pictures (`PORTAMAX_VERIFY=dexed`) and by hand.

Pedalboard draws its PEDAL and BOARD panels as stompboxes with patch cables (`src/apps/pedalboard/board_view.rs`): a good example of `Kind::Custom { touch: true }` surfaces that draw and hit-test from one geometry (the strip and the board take taps and drags, each dial takes a vertical drag, the footswitch a tap), with the app keeping the drag state (`BDrag`). Out::Touch fractions are clamped to the widget, so a drag that must go further than the widget is relative (the dial) rather than absolute.

## Plaits (thirteen screens)
One slide of 13 screens of 800 px: HOME, ENGINES, TONE, ENV, VOICE, RATE, DEPTH, TARGET, ARP, ASSIGN, RANGE, KEYS, SCOPE. The app draws its own position-only bar (`wide_modal`), a half-moon theme key (system default, kept in `theme.txt` in the app's save folder) and a NOTE key that plays the touch pad. The platter turns the lit value (L1 is fine, notches for choices and stepped sliders); R1 goes to the next screen, K1 turns screens, the D-pad walks the lit list. Live pictures use the real analyser, modulators, ADSR and held pads. Drawing is anti-aliased throughout. Code: `src/apps/plaits_wide.rs`, `plaits_wide_draw.rs`; tests in `plaits_wide_tests.rs` (`PLAITS_PICS=<dir>` writes the 26 pictures).

## Anti-aliasing: all vector lines are anti-aliased

Max's rule (29 Nov 2026): every line, curve, polyline, envelope, scope, waveform, graph, polygon and circle an app draws is anti-aliased, with blended flat colours (no gradients, no glow). The rule lives in the shared primitives, so an app only has to call them.

- `src/raster.rs`: the maths (distance-based line coverage with a real thickness, exact polygon area coverage, a per-row span so a long line is not scanned over its bounding box).
- The wide canvas (`apps/pedalboard/canvas.rs`): `line`, `line_a`, `polyline` (one blend per pixel, so a joint is not darker), `fill_poly`, `fill_poly_clip`, `fill_under` (the area under a curve, exact at the top edge), `rect_f` (a rectangle on fractional edges), `circle_a`.
- The 640 x 360 device frame (`display.rs`): `aa::line`, `polyline`, `disc`, `ring`, `poly`, `rrect`, `rrect_line` and the `Soft` trait; `kids_kit` `round_rect`, `outline`, `circle`, `ring`, `line`, `triangle` and `star` use them.
- Slint shell: `Path` is rasterised with 8-bit coverage and rounded `Rectangle` is anti-aliased; nothing to do.
- Norns: slanted and curved strokes and fills are anti-aliased (`screen.aa(0)` turns it off for a script that wants the hard pixel look); axis-aligned lines and rects stay crisp.

Kept crisp on purpose: axis-aligned bars, grids, ticks, peak columns, text and bitmap fonts; pixel-art launcher icons and the retro app; the chiptune and LED-matrix looks; the OLED emulations (`oc`, Push 2); hit-test and layout geometry (unchanged). A kids outline is inset by half its thickness so it stays on whole pixels. Plaits, Dread and Dexed own their drawing and were not changed.

Tests: `raster.rs`, `canvas.rs` and `display.rs` (intermediate coverage on diagonals, endpoints, thickness, off-frame and NaN safety, determinism). Pictures for a review: `PORTAMAX_PICS=/dir PORTAMAX_PICS_TAG=after cargo test --lib aa_pictures -- --ignored --nocapture` (`src/aa_pictures.rs`, also prints the paint time per frame).
