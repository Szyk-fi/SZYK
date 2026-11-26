# Highlight colours (THEME)

The owner can change the highlight colour of the whole device, and of any one app. Out of the box nothing is set, so
every app looks exactly as it was drawn.

## What the owner sees

- **Settings > Appearance.** The accent wheel and the Hue, Saturation and Brightness rows were already there. New:
  **Highlight Preset** (twelve curated colours; left / right steps through them, press resets to the default) and
  **Highlight In Apps** (*Own look*, the default: each app keeps the highlight it was drawn with; *Every app*: they
  all wear the accent). The choices are saved (`<saves>/theme.txt`) and come back after a restart.
- **COLOUR sheet, in any app.** Hold the app's name at the top of the screen for half a second, or hold **L1** and
  press K1 (the first dial). A sheet opens over the app with four rows:
  - **FOLLOW THE SHARED HIGHLIGHT** (switch). On: the app has no colour of its own. Off: it has one; switching it
    off starts from what is on screen, so nothing jumps.
  - **Twelve swatches** (the same twelve as the preset row).
  - **HUE** and **LIGHT** tracks for any other colour (drag, or step with the dials).
  Every change is live on the app behind the sheet. D-pad up/down moves between rows, left/right and either dial
  step the focused row, a K2 press toggles FOLLOW on its row and closes anywhere else, R1 and a K1 press
  close. **DONE** closes by touch. The sheet is shell-level, like ASSIGN and the preset sheet, so every app has it
  and no app needs code for it.

## The rules

1. **Order.** The app's own colour, else the shared accent if *Highlight In Apps* is on, else the design's own.
2. **A colour belongs to the app.** "Peaks 2" is a copy of "Peaks"; a copy and its original share the colour (a
   hand-painted app cannot tell which of its copies it is drawing).
3. **Legible.** A colour the owner picks for an app is nudged, never in hue, until it stands out from the screen it
   sits on by a contrast ratio of 3:1 (WCAG's figure for graphics and controls); the sheet says so
   ("BRIGHTENED SO IT STANDS OUT"). The shared accent is nudged the same way before it is drawn (the wheel shows
   what was chosen). The text on a block of highlight is black or white, whichever reads better (`theme::on_accent`,
   at least 4.5:1 for every colour).
4. **Saved.** `theme.txt` holds the accent, the background, the follow switch and one line per app colour. It is
   written once a change has stopped moving for 0.8 s. A damaged line is skipped; the rest still loads. Nothing
   saved: nothing changes.

## How an app uses it

The shell does it for every Slint-drawn app: `apply_flavour` and `app_palette` put the resolved colour where the app's
design colour was, and an app with no flavour gets it as the live accent. Nothing to do.

A hand-painted app (one that draws its own picture with `ui_kit`) names its design colour `NATIVE_ACCENT` and paints
with `accent()`:

```rust
pub const NATIVE_ACCENT: u32 = 0xCC2C00;
pub fn accent() -> u32 { crate::theme::accent_for("Etch", NATIVE_ACCENT) }
```

`accent_for(name, native)` is `theme::resolve` against the shared accent the shell publishes every frame. Use the
manifest name. `src/theme_audit.rs` fails the build for a file that still declares its own `ACCENT: u32` number, or a
`NATIVE_ACCENT` that never reaches `accent_for`.

## What follows the theme today

- Every flavoured app and every unflavoured Slint app, through the shell (the accent in the chrome, dials, tiles,
  lists).
- Hand-painted apps on the theme: Etch, FATHOM, Scribble, Phrase, Chisel, Vantage.

## Left alone, and why

- **Category and signal colours** (the four lane colours of `ui_kit::LANE_RGB`, level meters, warning reds, the
  second accent `accent2` and `signal` of a flavour): they carry meaning, not highlight.
- **The embedded-graphics device renderer** (`os.rs`, `paramlist.rs`, the `Rgb565` `ACCENT` constants of older apps such
  as Dexed's list, Ledger, Voltage, Turing Machine): this binary does not read the wheel today either (see the note in
  `main.rs`). They move to the theme if that renderer ever does.
- **Apps on other branches** (Dexed's new panels, Studio, Colossus and the wide-canvas conversions): they adopt
  `NATIVE_ACCENT` / `accent()` when those branches merge.
- **The launcher styles** (`launcher_styles.rs`): they paint from the entry's accent, which the shell already takes from
  `app_palette`.

## Not done

Nothing was seen on a Rove or a SNAP. The long press on the name and the L1 + left-dial gesture were driven by tests
and pictures, not by a hand. The hardware gesture is a proposal: L1 + a press of K1 was free in every app
(ASSIGN uses L1 + stick click), but an app that reads that combination itself would lose it while L1 is held.
