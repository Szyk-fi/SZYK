# Patch manual

The PATCH tile on the home screen opens the patch map: an infinite canvas of app boxes joined by cables. This manual describes what the code does today.

## 1. Patches and tabs

- A patch is a set of boxes (one per app or copy, with position and saved settings) and cables.
- A tab bar lists your patches. **NAME** opens the keyboard to rename (16 characters maximum). **DELETE** asks for confirmation.
- Patches are saved as JSON in `saves/patches`. Saves are atomic (written to a temporary file, then renamed). A file over 4 MB is ignored on load.
- Moves are saved 600 ms after you stop; other edits save at once.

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

D-pad moves focus. SELECT pins a box and zooms or connects. BACK walks the wires. L1 / R1 zoom (previous/next box when zoomed). Stick click fits the view. Moving past the edge goes to the next patch.

### Stopping and leaving

A patch is intentional, so the app switch never touches it: a source with a cable out (audio, notes, modulation), an effect with its input set and a pinned app keep playing when you leave them, and the dry send and the shared clock are not changed by it. The apps that are not in the patch fade out when you leave them (Settings, Controls: Stop Sound On Leave, default on).

**STOP** (hold MIXER half a second) silences the app on screen even if it is patched: the cable then carries silence until you touch the app again. **PANIC** (hold MIXER two seconds, or Settings) silences every box and stops the clock. Neither changes a cable, a dry send or a saved patch.

## 12. Troubleshooting

- **A box is dim and says MISSING APP**: install that app; its cables are intact.
- **No DUPLICATE**: the app cannot be copied, or a copy limit has been reached.
- **Instrument silent after a cable**: audio into an effect closes the source's dry send (strip shows TO FX); the effect still hears it. Use SEND TO THE MIXER on the output to hear the dry sound as well.
- **Patch missing after restart**: files over 4 MB are ignored.
