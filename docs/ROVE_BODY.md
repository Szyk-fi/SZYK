# The Rove body in the simulator

The enclosure view of the simulator (a window of 1530 x 664 px or more; smaller windows show only the 800 x 480 screen) draws
the Rove's front, rim keys and depth sensors from the mechanical master, not from a sketch, and since 2026-11-17 (evening) in the
finish of the owner's reference render (`progress-shots/body-reference.png`, see "Look" below).

**Source of truth:** `ROVE KICAD/Rove_Mainboard/case/v15b/scripts/rove_mech.py`, mech **v15o** (file dated 17 Nov 2026,
22:01) for main board **rev B**. Its port insert files (`laser/v15n/ROVE_v15o_PORT_INSERT_x3.*`) and `print/v15n/` are the
newest in the folder. Where the master and older notes disagree the master wins:

| Older note (v15k, 2 Nov) | Master now (rev B, v15o) | Drawn |
|---|---|---|
| HDMI on the top wall at x 150 | no HDMI; **power key** on the top wall at x 150 | power cap at x 150 |
| right-edge keys Power / Fn / Vol+ / Vol- | right-edge keys **Vol+ / Vol- / Prog 1 / Prog 2** at y 20 / 26 / 32 / 38 | those four |
| camera in the plate | camera, module and flex removed | no camera |
| 6 LEDs beside the sensors | 2 hand LEDs (WS2812B-2020), one beside each sensor, plus 2 status LEDs | those four LEDs |
| stick opening 18.3 mm | 16.9 mm (travel 1.0, clearance 0.2; the script's comment is stale) | 16.9 mm |
| jack bezel strips | full-height port insert per card (tongue and groove) | marks on the rim |

Same as v15k except the stick opening: body 199.7 x 84.0 mm, corner radius 5 mm; 16 pads 11.7 mm at 12.4 mm pitch (grid x 147.53 to 196.43,
y 17.55 to 66.45); D-pad of four 5.4 mm square keys 6 mm from a 4.8 mm round centre key (centre x 15.07, y 33.08); stick cap
14.5 mm in a 16.9 mm opening (cap + 2 x (1.0 travel + 0.2 clearance); rev B cut the travel from 1.6 and the clearance from 0.3, so
the 18.3 mm of v15k, which the script's own comment still quotes, is out of date) at (15.07, 59.0); L1 at x 5.3 to 34.35 and R1 at x 164.0 to 194.7 on the top wall; display
and window moved 1.0 mm left, window 108.2 x 65.0 mm at x 32.28, y 10.04; speaker 30 x 10 mm at (171.35, 73.12) drawn
as six thin horizontal slots, as in the reference render (the master's `GRILLE` switch also has plain slots; the laser file keeps the SZYK
pattern, which the simulator no longer draws).

Scale: 7.4 px per mm, so the window is 800 x 480 px and the body 1478 x 622 px. The numbers live in `src/rove_body.rs`; its
tests read `examples/slint_common/device_frame.slint` and fail if the drawing drifts from them.

## Look (reference render, 17 Nov evening)

The owner chose the style of a CAD render (a light silver aluminium body, rounded corners, thick side wall, display left of centre,
pads right). Geometry, scale and touch boxes are unchanged from the master; only the finish changed. Matched in the flat view:

| Reference | Simulator |
|---|---|
| light silver body with a bright edge highlight | face #c8ccd0 (flat: the software renderer ignores corner radius on gradients), 2 px bright edge, a faint chamfer line inside |
| thick visible side wall, right and underside | the body shape pushed 14 px right and 8 px down in a darker aluminium gradient (a flat suggestion; no real perspective) |
| blue-grey glass bezel round the display | lens plate #26323d with a #8196aa rim; the 800 x 480 screen is untouched |
| D-pad directly on the plate, no panel | the dark mat is gone; four light keys with a soft shadow, round centre |
| round stick, light cap | light ring opening and a light cap that slides 1 mm |
| two tiny LEDs and a slot top left, one LED and a slot top right | status LEDs 7 px; slots 4.2 x 2.0 mm; the hand LED is a faint dot until a hand is present, then it glows green |
| white square pads with small plate gaps | #f8f8f8 faces on a grey shadow edge, 0.7 mm gaps; pad numbers kept very faint; pad colours still light them |
| speaker grille of thin horizontal slots | six slots 30 mm wide in the 30 x 10 mm speaker area; no SZYK logo |
| four small stacked keys on the right edge | light caps standing 1.6 mm out of the right wall |
| top-wall keys | light caps; L1, R1 and PWR labels in grey on the rim |

The large HAND L / HAND R boxes are gone. The sensors are still interactive: each has an invisible 48 px box, a hint pill ("HAND L:
drag up/down") on hover or while pressed, and a reading (name and bar) under the sensor while a hand is present.

What a flat 2D view cannot match: the render is seen at an angle (perspective, a real thick right wall, the keys' height, soft
reflections on the glass and aluminium). The wall, bevels and shadows here are drawn cues, not geometry.

## What does what

| Part | In the simulator |
|---|---|
| 16 pads | press and release, row-major IDs, light with the app's pad colours |
| D-pad (4 square keys, round centre) | up / right / down / left with hold-to-repeat (250 ms, then 100 ms, speeding up); centre is SELECT, held 0.5 s resets |
| Stick | drag inside the opening (26 px = full deflection), springs back; a click without a drag is a stick click |
| L1 / R1 | caps on the top wall; L1 latches on and off, R1 is momentary |
| Depth sensors | press the invisible 48 px box over a sensor and drag up (closer) or down (away); letting go removes the hand. The LED beside each lights with the hand, and a reading sits under it |
| **Vol+ / Vol-** | move the master volume 5 % a step (0 to 100 %), repeating every 100 ms while held, and show `VOLUME nn%` on the shell's top line. It is the one master volume the audio engine reads, the Mixer app's Master Volume row shows and changes, and Push 2 moves (see the 23 Nov update) |
| **Power** | a tap **restarts the simulator from cold** (see the 23 Nov update) |
| Prog 1, Prog 2 | **drawn, not clickable.** Nothing in the repository says what the two programmable keys do |
| Status LEDs | drawn dark; nothing in the simulator drives them |
| Port inserts (3 cards x 2 jacks), microSD, phones, mic, USB-C | the three top-wall card inserts are marked on the rim; the bottom-wall parts cannot be seen from the front and are not drawn |

There is no computer-keyboard mapping on the Rove shell: the pads, D-pad, stick and keys are the on-screen body (mouse or
touch), a MIDI controller, or a game controller (`docs/USER_MANUAL.md` section 9).

## Touch boxes

Every clickable part is at least 48 px in both directions. The D-pad's arm boxes are pushed outward so they do not overlap the
centre box; the Vol+ and Vol- boxes (6 mm apart, 44 px) meet on the line midway between them. The L1 / R1 and sensor boxes
reach 12 px above the rim or 24 px either side of the sensor and clear each other by 2 px. These are the only places the
8 px gap rule of `docs/LAYOUT_STABILITY.md` is not kept; a picture of hardware cannot be spaced further than the hardware is.

## Not verified

Nothing here has been checked against a physical unit; proportions come from the script's numbers, the finish from the reference picture by eye (no colour was sampled with a tool beyond looking at the pictures). The
Prog keys' function needs a decision from the owner (the Power key restarts the simulator since 23 Nov).

## Update 22 Nov 2026: the frame follows case v22

Geometry from `rove_mech_v16.py` (the v22 scripts are not on the Mac), speaker, finish and legends from the 21 Nov design notes. This
supersedes the rows above where they differ.

- Finish: front plate matte black (#151515), frame / back plate / side wall #0f0f0f, platter and speaker matte black; flat colours,
  no brushing (the owner dropped brushed aluminium on 21 Nov). Corner radius 1 mm (was 5), 0.2 mm chamfers as a faint lighter edge.
- Side keys and L1 / R1 are white with legends engraved 0.2 mm on the cap: power symbol, +, -, 1, 2, L1, R1. Power moved to the right
  edge at y 14 (v16 `FKEYS`), drawn, not clickable; the top wall at x 150 now shows the link-only USB-C (9.4 x 3.7 mm). L1 spans
  x 1.3 to 34.35, R1 x 164.0 to 198.4.
- Platter: 23.0 mm disc in a 23.2 mm hole at (15.07, 59.0); dot #CC2C00, 3.2 mm at 0.62 of the radius; strobe ring and pointer scaled.
- Speaker at the top right, plate (158.85, 8.25): 25 x 6 mm stadium opening with 31 hexagons (R 0.95, pitch 2.245) in 3 rows of 10 / 11 / 10.
- Depth sensors: 6.0 x 2.8 mm rounded slots at (17.45, 9.25) and (185.65, 8.45); hand LEDs unchanged at x 21.5 / 180.4, y 8.385.
- Not drawn: the SZYK engraving (on the left end face, not visible from the front) and the ROVE front decal (no position in the sources).

## Update 23 Nov 2026: owner's corrections to the viewer

Looks (all in `examples/slint_common/device_frame.slint`; `rove_body::the_shell_draws_these_numbers` has the needles, and now also lists what must NOT be drawn any more):

- **D-pad**: back to the dark grey it had before the 18 Nov silver restyle (commit d47e810): keys #222528 (pressed #4b5055), centre #1b1e21 (pressed #3b4045), centre dot #44494e, arrows #858b90, no outline. The silver (#dbdee1 keys, #d1d4d8 centre) is gone. For reference, the owner's render has its keys at #444445 on a #2a2a2b body.
- **ROVE logo**: four rounded-square tiles in the mid grey #555557 with the letters R O V E in #353535 (both sampled from the owner's reference render, not by eye), each tile the size of a pad (11.7 mm) at a 13.0 mm pitch, 50.7 mm wide, right under the pad block (x 147.53, y 69.2 mm). In the render the tiles are 63 x 65 px at 72 px pitch against pads of 63 px at 66 px pitch. The red #CC2C00 tiles are gone.
- **Speaker grille**: the oval (stadium outline) round the 31 hexagons is not drawn; the honeycomb stays.
- **Platter dot**: #FF5A1F, the orange of the ToF dots in the owner's render (they are #FF5A1F, 21 pixels each). The render's own platter dot is a redder #FF3B12 (it is lit); say if the platter should have that instead. The apps' own accent (Etch, Scribble: #CC2C00) is untouched, it is the app's colour on the screen.
- **No screen protector glass**: the lens plate (#26323d with a #8196aa rim) and the blue-grey edge of the display's frame are gone; the 800 x 480 screen sits in a black frame in the plate.
- **Flat**: the dark copy of the body pushed 14 px right and 8 px down (the "side wall", #0f0f0f) is gone. Nothing is offset behind the body now; the 2 px edge and the faint inner chamfer line stay (they are equal on all four sides).
- **Hand sensor hint**: the pill ("HAND L: drag up/down") sits above the sensor (its top 18 px above the touch box, bottom 8 px above the slot), not over the level bar that appears under it.

Behaviour:

- **Power** (the key on the right wall at y 14): a 48 px box (1 px clear of Vol+'s) with `power-pressed`; the host starts the same executable again with the same arguments (`rove_body::restart_command`) and closes the running window. That is a true cold start: the launcher boot splash, no app open, every app's state, the audio engine and its threads, the MIDI and gamepad listeners, the platter bench, master volume (100 %) and the settings as at launch; the old process's threads end with it, so nothing leaks. Nothing on disk is touched (saved patches, presets, settings, the SD folder). If the executable cannot be started the shell says `RESTART FAILED` and keeps running. A second window appears for a moment on slow machines while the first closes.
- **Vol+ / Vol-**: `rove_body::apply_volume_steps` on the `master_volume` atomic (`Arc<AtomicF32>`) that `audio::MixBus` reads on the audio thread, `apps::mixer` shows and edits, and Push 2 moves: a lock-free store from the UI thread, 5 % a step (`VOLUME_STEP`), clamped to 0 to 100 %. The Mixer's own row goes to 150 %: above 100 % Vol+ leaves it and Vol- steps down from there. **The master volume is not saved**: every start (and a Power restart) begins at 100 %, as before. A held key repeats one step every 100 ms (it no longer speeds up).
