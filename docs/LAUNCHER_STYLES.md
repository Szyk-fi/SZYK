# Launcher styles

The app chooser (Home, then Apps) has six looks. **DECK** is the default. **CLASSIC** is the list that has always been there; **DECK**, **ORBIT**, **WALL**,
**MARQUEE** and **SHELF** are new. Pick one in **Settings > Appearance >
Launcher Style** (left / right changes it, SELECT puts it back to DECK). The choice is kept in the saves folder
(`launcher_style.json`), so it survives a restart; favourites are kept in `launcher_favourites.json` there too.

All five show the same real data as the list: every installed app, its manifest section and description, its preview
picture (`assets/app_previews/<id>.png`) and the colour of its own screen. Nothing is made up. An app that has no preview
picture is drawn as a flat tile with its initials.

## What they have in common

| | |
|---|---|
| Sections | ALL, SOUND (instruments), FX, SEQ, LIB, TOOLS, CV, RECENT and FAVS. Recent is the list's own recent list. |
| Search | FIND opens a letter pad (A-Z, 0-9, SPACE, DEL, CLEAR, DONE). The result spans every section, best match first (name starts with it, a word of the name, anywhere in the name, then description or section). |
| Favourites | **+ FAV** / **- FAV** on the focused app; the FAVS section lists them. Kept in the saves folder. |
| Open | Same path as the list: `on_enter`, the app becomes active, it joins Recent. A style never starts sound; opening an app is silent exactly as before (`registry::tests::no_app_plays_by_itself_when_opened`). |
| Touch | Every target is at least 48 x 48 px (a card half off the edge, cut below 48 px, is not a target; swiping or the keys reach it). Swipe or flick to move (inertia, then a snap onto an app); the wheel steps; tap a neighbour to focus it and tap the focused app (or PLAY) to open. |
| Keys | Left / right and up / down, SELECT opens, L1 / R1 change the section, stick click is FAV, the knob-2 press is FIND; F2 (CATEGORY) and F4 (RECENT) of the footer work as before. While FIND is open the D-pad walks the letters and SELECT types. |

Key map per style (left / right, up / down):

| Style | Left / right | Up / down |
|---|---|---|
| DECK | previous / next app | previous / next section |
| ORBIT | turn the ring | previous / next section |
| WALL | previous / next tile | row up / down |
| MARQUEE | previous / next section | previous / next app (the rail runs up and down) |
| SHELF | previous / next cartridge | previous / next section |

## The five

**DECK.** A row of big cards, the app's own preview picture. The middle card is large, its neighbours are scaled to 70 %
and dimmed, the focused card has a soft accent glow (three layered translucent rounded rectangles; the software renderer
draws no shadows and ignores corner radius on gradients, so nothing is a gradient). Under it: the name, section, position
and a two-line description, and a big PLAY target. Drag with inertia.

**ORBIT.** A ring of square picture tiles (the software renderer cannot clip a picture to a circle) around a glowing hub (four layered translucent discs). The focused app sits at the
top of the ring, larger, and its picture, name and section open in the hub. The ring turns with a drag, the wheel or the
D-pad. A side panel has a section stepper (< name >), the description, PLAY, FIND and FAV.

**WALL.** Six columns of picture tiles with a soft accent glow, section tabs on top, a FAVS row (up to 12 favourites, shown
when there are any and no search is running), a position bar, and FIND. The focused tile is 12 % larger with a stronger
glow and an accent ring. Rows scroll with inertia; the focused row is always kept in view. What scrolls under the top bar
is hidden by a flat black bar (painter's order), not by clipping.

**MARQUEE.** The focused app's preview fills the screen, with one flat translucent dim layer over it and a translucent panel behind
the name, description, PLAY, FIND and FAV so they read on any picture (no gradient, no stacked bands). A black rail on the right has three
tabs: RECENT, FAVS and CATS (the sections), then the list of apps (or of sections). Changing app dips the picture to black
and back (0.3 s), cheap because it is one flat rectangle's alpha.

**SHELF.** Cartridges standing on a shelf, each an original shape: a body tinted with the app's colour, notched
shoulders, grip ridges, a paper label with the app's preview as its picture, the name, contact strip. The focused cartridge
lifts. PLAY (or SELECT, or a tap on the lifted one) lifts it, carries it over the console and slides it down into the slot
(0.55 s); the app opens when it is in. Keys and taps are ignored for those 0.55 s.

## SNAP (320 x 240, keys only)

There is no touch, stick, D-pad or knob on the SNAP; the keys are `-` / `+`, SHIFT, four soft keys and HOME. All five
styles have a compact layout (`Browser::frame` with `compact`): a section label and position along the top, the soft-key
labels along the bottom. `-` / `+` step, SHIFT with them changes the section (or moves a row on the WALL; on the MARQUEE `-` / `+` run up and down the list and SHIFT changes the section), F1 SECTION, F2
FIND, F3 FAV, F4 OPEN; with FIND open, `-` / `+` move over the letters, F1 types one, F2 deletes, F3 clears, F4 is done.
`Browser::snap` is the one place that turns SNAP actions into this. **Nothing here has run on a SNAP**: the simulator has no
SNAP home screen (HOME held opens the deck, which the apps ignore), so this is a layout and a key map, drawn by the
simulator at 320 x 240. Compact limits: ORBIT shows no description (the side panel is 108 px wide); MARQUEE has no rail;
the WALL has four columns and no favourites row.

## How it is built

* `src/launcher_styles.rs` (library, tested): the setting, `filter` (sections, search, recent, favourites), `Browser` (focus,
  inertia, pointer, commands, animation) and `Browser::frame`, which returns a display list of flat rectangles, discs,
  pictures and text plus the touch targets. No Slint, no audio, nothing allocated off the UI thread.
* `examples/slint_common/style_launcher.slint`: paints the display list from a pool of 260 rows and forwards the pointer.
* `examples/slint_common/style_host.rs`: the shell side. It writes only the rows that changed since the last frame, so a
  resting launcher costs nothing.
* `examples/slint_home_live.rs`: when the style is not CLASSIC the Home list branch of the timer feeds the same keys to
  `StyleHost` and opens whatever it returns through the same lines the list uses.
* `PORTAMAX_VERIFY=launch_styles ... --render-display DIR` (`examples/slint_common/launch_styles_check.rs`): real window,
  real pointer events, pictures `launch1-<style>-<state>.png`, timing in `launch1-timing.csv`.

## Measured (release build, desktop Mac, Slint software renderer, 90 frames per style at 800 x 480, panel 764 x 364)

| Style | Build + write display list (mean / max ms) | Software render of the whole window (mean / max ms) |
|---|---|---|
| DECK | 0.08 / 2.40 | 1.10 / 1.21 |
| ORBIT | 0.02 / 0.02 | 1.09 / 1.30 |
| WALL | 0.01 / 0.04 | 1.43 / 1.65 |
| MARQUEE | 0.01 / 0.02 | 1.25 / 1.44 |
| SHELF | 0.03 / 0.08 | 1.47 / 4.26 |

The DECK maximum is the first decode of a preview picture. A resting launcher costs no display-list work at all. The
frame build is also asserted below 3 ms in a library test.

## Known nits

* Pictures are square: no rounded or round clipping is possible in the software renderer.
* The first time a preview is shown it is decoded, which can cost a few ms on that frame.
* SNAP: the MARQUEE header text can sit over the hero picture; in FIND the header line shows the query as well as the pad.
* Typing is the letter pad only.

## Not done, not checked

* Nobody used it on a Rove or a SNAP; nothing was heard (nothing here touches audio, so there is nothing to hear, but the
  open path was not listened to either).
* Typing a name on a computer keyboard is not wired (the letter pad is; the sim has no text path on Home).
* The simulator's own Settings persistence: the other Settings rows are not saved; this one is (a small JSON file).
* Frame times are on a desktop Mac with the software renderer; the device CPU is unmeasured.

## Main menu: Tanaka, and the boot fade (2026-12-03)

The Home tiles (eight cells, four across, two down) are now the TANAKA look, after Ikko Tanaka: paper cells with black rules,
the name set large top left, four hairlines, the number bottom left and one full red circle with the tile's glyph bottom
right (kept clear of the hairlines). The focused cell turns red with a white circle. Code: `examples/slint_common/home_tiles.slint`.

Start-up fades: black, the original SZYK wordmark fades in and out, the original ROVE wordmark fades in and out, then the
menu fades up from black (about 7.9 s; any input skips to the menu). Timeline: `boot_phase` in `examples/slint_home_live.rs`;
overlay: `splash-*` properties in `examples/slint_common/home_ui.rs`. Simulator only: the device's own splash (`os.rs`) is unchanged.
Inner screens (Apps, Files, Mixer, Patch, Keyboard, Settings) keep their existing look.
