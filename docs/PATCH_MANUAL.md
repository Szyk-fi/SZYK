# Patch manual

The PATCH tile on the home screen opens the patch map: an infinite canvas of app boxes joined by cables. This manual describes what the code does today.

## 1. Patches

- A patch is a set of boxes (one per app or copy, with position and saved settings) and cables.
- The strip above the map holds only buttons (no row of patch names): **AUTO ROUTE** (section 15), **+ NEW PATCH** starts one (section 13), **ALL** shows every patch as a card and is where you choose which patch to open (section 14), **NAME** opens the keyboard to rename (16 characters maximum), **DELETE** asks for confirmation. All are 48 px tall and always on screen. The patch you are on is still open as before: the D-pad edge steps to the next patch, and ALL lists them all.
- Patches are saved as JSON in `saves/patches`. Saves are atomic (written to a temporary file, then renamed). A file over 4 MB is ignored on load.
- Moves are saved 600 ms after you stop; other edits save at once. A move that is still waiting is written before the open patch changes (a tab, + NEW PATCH, ALL, leaving the map), so switching quickly never saves it to the wrong patch.

## 2. The map

- Each box is 150 x 150. Colours: AUDIO, NOTES and MOD cables each have their own colour (legend at the bottom).
- **Drag** a box to move it. **Drag from a port** to start a cable; compatible ports glow when a box is selected.
- **Tap or hold** a box to zoom into its page (section 3).
- **Zoom**: bottom bar `-` / `%` / `+` / **FIT** (steps of x1.25 and x0.8), mouse wheel, or pinch. Range 25% to 250%.
- Cables of different kinds between the same two boxes run together through one handle (a bundle): they leave their own ports and meet at the handle, whose number is every link between the pair. Tapping the handle opens its wire list. The Pads node starts with a default cable to dim.

## 3. The node page

Zooming into a box shows one scrolling page with the sections **OUTPUTS**, **INPUTS**, **PARAMETERS** and **+ OTHER INPUTS (n)**.

- **OPEN APP** (36 px pill in the header, always on screen, it does not scroll) opens the box's own full screen; the same as MORE > OPEN FULL APP. It works for copies ("Plaits 2" opens that copy). F1 (labelled MAP while you are in the app) comes back to the node page where you left it.
- Opening a page loads an app that has never been opened, so its real settings are listed (a dial that is not one of the app's settings and has no cable folds into **+ OTHER INPUTS**).
- An app with several audio or notes outputs shows the first as the main line and the rest under **+ MORE OUTPUTS (n)**; open it and every audio output has its own scope and every notes output its own strip. Each of those outputs has its own cables: tap its line and choose where it goes, and the cable leaves THAT output (a cable list shows "Audio out 3"). Connecting by dragging from an app with several outputs asks which one. Old patch files have no output number and mean the first output.
- Tap an output line: UNPLUG, SEND TO / CUT FROM THE MIXER (audio), or TO <box> for every other box that can take it (notes, modulation).
- Drag a slider to set a parameter (saved in the patch). The drag is relative: the value starts from where the bar is and moves by how far your finger moves, so touching a slider never makes it jump, and a refresh of the page while you drag does not move the bar under your finger. A tap on a selected slider sets that value. Narrow side lists do the same (touch to set, drag to adjust).
- A dial's fill adds the live CV to where you set it, unless the app's manifest declares the input `"scale"` in `port_kinds` (then the CV multiplies the dial: set x (1 + CV)). The gain dials of Veils, Blinds and Shades and the Mixer level of every Mutable analog module (Veils, Blinds, Shades, Kinks, Links, Ripples, Shelves, Blades, Ears) scale. A stepped pick with names (Plaits Voice Mode, Chord Type, Root note...) is drawn as segments where its app declares the items.
- Tap a chip to re-route or open its menu: swap, unplug, add source, depth 25/50/75/100%, invert. Hold a chip to unplug.
- A dial accepts up to 8 modulation sources.

## 4. The F-bar

| Key | On the map | Zoomed into a box |
|---|---|---|
| F1 | BACK | MAP |
| F2 | ADD | MORE |
| F3 | BUS | LINK |
| F4 | MIXER | MIXER |

- **ADD** opens the palette: category chips, **+ NEW PATCH**, app rows and "<App> x" COPY rows.
- **BUS** is the modulation list: tick sources and dials, **CONNECT n x m**; **WIRED** edits depth, invert, remove.
- **MORE** menu: OPEN FULL APP, DUPLICATE (a copy of this app, when the app can be copied), REMOVE FROM THIS PATCH, then information rows.
- **LINK** from a box returns to that box when you press BACK.
- On the ALL PATCHES screen the bar reads MAP / NEW / FILTER / MIXER (section 14).
- The four keys are all taken on the map, so the two new actions are chords: **L1 + F2** starts a new empty patch and **L1 + F3** shows all patches (touching L1 also nudges the zoom one step, as it always does).

## 5. Cables

- **Audio** cables connect an output to an input. Audio outputs can be sent to or cut from the Mixer.
- **The cable rule.** A cable carries the source's RAW output at unity, taken before the Mixer. Neither the source's Mixer fader, a mute or solo, a Mixer-level modulation, nor the dry send changes what the effect hears. An audio cable into an effect is an insert: it closes the source's **dry send**, so you hear only the effect; the fader is not moved. The source's Mixer strip then reads **TO FX**. **SEND TO THE MIXER** on the output opens the dry send again (the strip reads **+FX**: dry sound at the fader's level beside the effect). The dry send is separate from the fader and from the cable; with several cables from one source it stays closed until the last cable is removed, and removing the last cable opens it. The effect's own strip is a normal strip. An app that publishes its audio after its own Mixer level (a few older instruments, see AGENTS.md) still scales its cable by that fader.
- **Notes** cables carry note events between apps.
- **Mod** cables have depth, invert and a lane; up to 8 sources can stack on one dial.

## 6. Copies

You can add a second instance of an app: palette copy rows or DUPLICATE. Limits: 20 copies per app and 64 per patch; beyond that a refusal message appears. Apps that cannot be copied have no DUPLICATE row. Saved parameters are applied to copies when they start.

## 7. Missing apps

If a patch names an app that is not installed, its cables are kept (dormant). The box is drawn dim labelled **MISSING APP**, and the message "X is not installed: its cables wait for it" is shown. Saving keeps those cables, so installing the app later restores them.

## 8. Saved parameters

Each box stores its parameters. They are applied when you open the patch or switch to its tab.

The pattern players (Ledger, Orca, Kria, Skins, Analog Drums, Rev2) save their **Transport** pick (Own or Follow) per box like any other parameter, so a copy and a reopened patch come back as you left them. A new box is **Own**: it plays only when started in that app and is not started by Studio, Loom or Tempo; set a box to **Follow** to make it play with the device clock (see the user manual, section 5.1). An Own Analog Drums box also saves its own tempo.

## 9. Limits

| Item | Limit |
|---|---|
| Boxes per patch | 256 (enforced when a file is loaded) |
| Cables per patch | 1024 (enforced when a file is loaded; adding more in the editor is not blocked, but extra cables are dropped on reload) |
| Copies | 20 per app, 64 per patch |
| Mod sources per dial | 8 |
| Parameters per box | 64 |
| Name | 16 characters |
| Zoom | 25% - 250% |

## 10. Factory patches

Five are created once in `saves/patches`: Garden, Acid Line, Beat Factory, Drift Cathedral and Orch Shredder. A deleted factory patch is not recreated. Nothing is seeded when `PORTAMAX_SAVES_DIR` is set.

## 11. Hardware controls

D-pad moves focus. SELECT pins a box and zooms or connects. BACK walks the wires. L1 / R1 zoom (previous/next box when zoomed). Stick click fits the view. Moving past the edge goes to the next patch. L1 + F2 starts a new patch, L1 + F3 shows all patches (sections 13 and 14).

### Stopping and leaving

A patch is intentional, so the app switch never touches it: a source with a cable out (audio, notes, modulation), an effect with its input set and a pinned app keep playing when you leave them, and the dry send and the shared clock are not changed by it. The apps that are not in the patch fade out when you leave them (Settings, Controls: Stop Sound On Leave, default on).

**STOP** (hold MIXER half a second) silences the app on screen even if it is patched: the cable then carries silence until you touch the app again. **PANIC** (hold MIXER two seconds, or Settings) silences every box and stops the clock. Neither changes a cable, a dry send or a saved patch.

## 12. Troubleshooting

- **A box is dim and says MISSING APP**: install that app; its cables are intact.
- **No DUPLICATE**: the app cannot be copied, or a copy limit has been reached.
- **Instrument silent after a cable**: audio into an effect closes the source's dry send (strip shows TO FX); the effect still hears it. Use SEND TO THE MIXER on the output to hear the dry sound as well.
- **Patch missing after restart**: files over 4 MB are ignored.

## 13. NEW PATCH

- **+ NEW PATCH** sits in the button strip above the map and is always on screen. One touch makes an empty patch named `Patch N` (the first N no patch has), writes it to `saves/patches` at once, opens it in a new tab and focuses that tab. The Add palette's **+ NEW PATCH** row does the same.
- **Press and hold** it (about 0.6 s) for the sheet **START A NEW PATCH FROM**: **EMPTY PATCH**, **COPY OF <this patch>** and **FROM FACTORY: <name>** for each of the five factory patches. Nothing is made until you pick a row, and CANCEL leaves it.
- A copy keeps every app and every cable of its source, with the saved settings. The name is the source's name, with " 2", " 3"... on the end when a patch already has it (cut so it still fits 16 characters). A copy of an app ("Plaits 2") that another patch already uses gets the next number nobody uses, because a copy's name is its identity. A modulation cable keeps its CV lane: the new patch and its source name the same live cable, as any two patches that name the same cable do, and deleting one of them leaves that cable alone for the other.
- A factory patch started this way is a copy: the original stays as it is. A factory patch that was deleted comes back from the sheet or from ALL PATCHES.
- Hardware: **L1 + F2** starts an empty patch. In ALL PATCHES **F2** (NEW) opens the sheet.
- SNAP (no touch): **F1** NEW starts an empty patch, **SHIFT + F1** (NEW FROM) opens the sheet; `-` / `+` and the pads pick a row, **F1** starts it, **F4** goes back.

## 14. ALL PATCHES

The map has no row of patch names, so every patch is chosen here. **ALL** (or **L1 + F3**) opens a screen with every patch as a card, three to a row, scrolling vertically. **MAP** (or BACK, or F1) returns.

- **Which patches.** Every patch on the card (badge OPEN, or RUNNING when one of its apps is running right now), then each factory patch that is not on the card (badge **NOT ON THE CARD**; opening one writes a copy to the card). A factory patch on the card shows FACTORY. A patch counts as a factory patch when it has a factory patch's name and the same apps; a renamed one is yours.
- **A card** shows the name, a picture of the patch's real boxes (coloured by the app's category, at their real places) and real cables (audio, notes, modulation each in their colour), how many apps and cables, a glyph for each category it uses, when it was last written (JUST NOW, 5 MIN AGO, 3 H AGO, 2 DAYS AGO, then a date) and the badge. The picture is made from the saved patch, not drawn by hand, and is rebuilt about once a second.
- **Choosing.** Touch a card to choose it (it glows and breathes); touch the chosen card again to open it. The buttons under the chips act on the chosen card: **OPEN**, **+ NEW** (the sheet of section 13, with COPY OF the chosen patch), **COPY** (a copy of it, opened), **NAME** (the keyboard, 16 characters), **DELETE** (asks: "DELETE <name> FOR GOOD" or KEEP IT; a patch's file is gone for good, a factory patch can be brought back from the shelf). A card on the shelf cannot be deleted or renamed; COPY and OPEN put it on the card.
- **Chips** filter: **ALL**, **OPEN** (on the card), **MINE** (not factory) and **FACTORY** (on the card or on the shelf), each with its count. **SORT** steps RECENT (last written first; a patch never written counts as newest, shelf cards last), NAME and OPEN FIRST.
- **Keys.** D-pad: left / right walk the cards (through the rows), up / down move a row; SELECT opens; L1 + SELECT deletes (asks first); BACK or F1 returns. F2 is NEW (the sheet), F3 FILTER steps the chips, L1 + F3 steps SORT.
- **Unsaved work.** A moved box is written before ALL PATCHES opens and before any tab changes. New patches, copies and names are written at once. Delete asks first and removes only the cables no other patch holds.
- **SNAP** (320 x 240, no touch, sixteen pads, `-` / `+`, F1 to F4, HOME, SHIFT): on the map screen **F1** NEW, **F2** ALL, **F3** COPY, **F4** DELETE, `-` / `+` the tab before / after. On the cards screen six cards per page (two across, three down), the pads numbered 0, 1, 4, 5, 8 and 9 (counting from 0, row by row) choose a card and **SHIFT + pad** opens it, `-` / `+` walk the cards (the page turns by itself), **SHIFT + `-` / `+`** goes a row, **F1** OPEN, **F2** NEW, **F3** FILTER, **F4** SORT, SHIFT + F1 COPY, SHIFT + F2 DELETE, SHIFT + F3 NEW FROM, SHIFT + F4 MAP; HOME toggles the map and the cards. Delete asks: **F1** DELETE, **F4** KEEP IT. These screens exist as a tested model (`src/patch_home.rs`, `HomeSnap`) and as simulator pictures; the repository has no SNAP shell yet, so nothing runs them on a device.

## 15. AUTO ROUTE and the look

- **AUTO ROUTE** is the left-most button of the strip above the map (AUTO ROUTE OFF / AUTO ROUTE ON). It is **off** the first time. One touch turns it on and writes the choice to `saves/map_settings.json`, so it is still on after a restart; a second touch turns it off.
- **On:** an app you add from the Add palette is cabled to its obvious neighbours with the same plans a tap on two ports makes: its notes input from the newest app that sends notes, its notes output into the first app that takes notes and has none yet, an effect takes the newest app's sound, and a sound source feeds the first effect that has nothing in. Only plans with one answer count: several outputs (a drum machine), several inputs or dials are left to you, a notes or audio input that already has a cable is never taken over, and no modulation cable is made. The status line says how many cables it put on; they are ordinary cables and can be changed or removed.
- **Off:** nothing is cabled for you, as before. (Either way an added sound source still sends its audio to the Mixer.)
- **Moving a box** never changes a cable, because a cable follows its apps, so there is nothing to re-route on a move and the setting does not act on moves.
- **The look:** the map and the cards screen sit on the plain background (black on the default flavour), no gradients; the warmth comes from the colours of the boxes, glyphs and the glow on the selected box and on signals. Text inside a box scales a little less with the zoom than before and never goes below 14 px.
