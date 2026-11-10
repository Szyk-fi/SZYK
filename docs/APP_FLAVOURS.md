# App flavours: every app its own character

Why: the "one Rove layout for every app" pass made the console consistent and every app look the same. The owner
wants identity back: each app should shine and have its own character, while the chrome (top bar, hint row, F bar)
stays usable and recognisable. This is the system that does it, the design brief behind it, and the plan for all
94 apps. Finished exemplars: **Plaits** (hardware synth, family 1) and **Mixer** (pro tool, family 9).

## 1. Design brief (what to take from Arturia and Native Instruments)

Principles only. No artwork, logo, skin, product name or trademarked layout is copied; every look here is drawn
from scratch.

**Arturia, the hardware-faithful school.** A software instrument that looks like the machine it respects.

* Material first. Brushed and anodised aluminium, walnut cheeks, Bakelite, leather, screws, engraved legends. The
  surface is a character in the piece, so it is rich, lit from the top left, and slightly worn at the edges.
* A colour world per instrument, taken from its era: warm cream and orange, teal and cream, black and red. One lit
  accent colour for things that are on (lamps, the focused knob), never more.
* Knobs are objects: knurled rims, ridged skirts, a pointer, a lit scale around the base. The control looks like
  something you could grip.
* One hero visual, and it is real: a recessed display, a scope, a modulation matrix. It is framed like hardware
  (bezel, glass, phosphor) and shows live state.
* Type is engraved: condensed caps with generous tracking, a light lip below as if cut into the plate. Numbers live
  in small recessed LCD windows.
* Motion is mechanical and quiet: needles settle, lamps glow, nothing bounces.

**Native Instruments, the dark pro-surface school.** A tool you work in for hours.

* Dark graphite, very little chrome. Hairlines instead of boxes, flat panels, tight grids.
* Colour is information. Each channel, instrument or group has its identity colour and it is carried through the
  whole strip (tag, name, fader fill, meter edge). The brand accent only ever marks focus.
* Meters tell the truth in the classic zones (green, amber, red) with peak hold; scales are small, tabular and exact.
* A strict type system: squared technical caps for labels, tabular mono for numbers, nothing decorative.
* Density with clarity: many controls on screen, each aligned to a grid and a consistent hit size.
* Hardware and software share the same language: the colour that lights a pad is the colour of its strip.

**What we do with it.** Ten families (section 4), each with its own *material*, *colour world*, *type pairing*,
*control language* and *layout rhythm*. Rules for keeping them apart:

1. A family is not a recolour. Change the hero visual, the layout rhythm and the control shape, not just the accent.
2. Material over decoration: if a surface has texture, it is a real material (brushed metal, wood, paper, glass).
3. Motion is state. Anything that moves is driven by real level, focus or parameter values (see anim styles below).
4. Legible at the panel's real size: body text 4.5:1, labels 12 px and up, hit targets 36 px and up.
5. The chrome stays recognisable: same geometry, adopts the palette and the type.

## 2. The system

```
src/flavour/mod.rs            registry: Family, FlavourDef, style constants, lookup(id), lookup_by_name, resolve, contrast tests
src/flavour/<family>.rs       one file per family: APPS (ids), BASE look, ENTRIES (apps with a finished flavour)
examples/slint_common/
  flavour.slint               struct Flavour (palette, styles, fonts) and struct RoveState (what a screen shows)
  flavour_fonts.slint         the bundled typefaces (assets/fonts, SIL OFL)
  flavour_backdrops.slint     FlavourBackdrop (8 treatments), FlavourWood
  flavour_dials.slint         FlavourDial (8 styles), FlavourDisc (shaded disc without gradients)
  flavour_kit.slint           FlavourPicture, FlavourLevel (3 meters), FlavourButton (4), FlavourHintRow,
                              FlavourPads, FlavourLeds, FlavourHeader (5), FlavourModSheet
  flavour_screen.slint        FlavourScreen: the drop-in for RoveScreen; dispatches on flavour.family
  flavour_family_<name>.slint one file per family: <Name>Body (hardware_synth, generic, modular, tape_studio,
                              retro_crt, organic, sampler, kids, glass, pro_tool, games) + bespoke panels
  flavour_glue.rs             flavour_to_slint(): FlavourDef -> Slint Flavour (include!d by each example)
examples/flavour_gallery.rs   sketchbook: renders every flavoured look on the real chrome in seconds
```

**How it reaches the screen.** `apply_flavour(ui, app name)` (slint_home_live.rs) sets `live-flavour`; the shell then
recolours itself (`app_palette()` consults the registry first, so `live-bg`, `live-ink`, `live-accent` follow), the
chrome (top bar fill and type, F bar fill and type, hint row) adopts the flavour through `DeviceFrame.flavour`, and
the body picks `FlavourScreen` (a RoveScreen app) or a bespoke flavoured panel (Mixer) instead of the legacy one.
An app with no registry entry keeps the legacy look, byte for byte. Rust state plumbing is untouched: `FlavourScreen`
takes the same properties and callbacks as `RoveScreen` (`RoveExtra` -> `rove-*` properties -> screen).

**Flavour fields** (see `flavour.slint`, `FlavourDef`):

| Field | Meaning |
|---|---|
| `bg`, `ink`, `dim` | screen background, text, secondary text (chrome text too) |
| `panel`, `panel_hi`, `panel_ink`, `panel_dim` | a surface (faceplate, card, strip) and the text on it |
| `edge` | hairlines and bevels |
| `accent`, `accent2`, `signal` | the one focus colour; a second voice (modulation); the lit-signal colour |
| `well`, `trace` | display well (scope glass) and what is drawn on it |
| `material`, `chrome` | wood / leather / tape colour; top bar and F bar fill |
| `backdrop` | 0 flat, 1 brushed metal, 2 wood cheeks, 3 matte grid, 4 paper, 5 gradient, 6 CRT scanlines, 7 glass |
| `dial` | 0 knurled hardware, 1 flat arc glow, 2 Bakelite pointer, 3 LED ring, 4 fader strip, 5 stepped switch, 6 tape reel, 7 minimal dot |
| `header` | 0 engraved caps, 1 tab strip, 2 label plate, 3 terminal, 4 marquee |
| `meter` | 0 smooth bar, 1 segmented LEDs, 2 VU needle |
| `scope` | 0 clean line, 1 phosphor glow, 2 graticule, 3 solid fill |
| `button` | 0 flat chip, 1 raised hardware, 2 outline, 3 lamp pill |
| `anim` | 0 none, 1 level glow, 2 reel spin, 3 focus breathing |
| `radius`, `bevel` | corner language |
| `display_font`, `label_font`, `mono_font` | bundled typefaces only (below) |

**Bundled fonts** (assets/fonts, OFL, embedded by `flavour_fonts.slint`): Barlow Condensed, Barlow, IBM Plex Mono,
Rajdhani, Space Mono, VT323, Press Start 2P, Share Tech Mono, DM Serif Display, Righteous. A test fails for any other
name. To add a typeface: put the static `.ttf` and its licence in `assets/fonts`, import it in `flavour_fonts.slint`,
and add the family name to `BUNDLED_FONTS`.

**Signature animation hooks.** `FlavourScreen.phase` advances only while the output level is above 0.02, in step
with the level, so a tape reel (dial 6) or anything else driven by `phase` is a picture of real output. The VU needle,
meter segments, engine lamps, scope trace and knob scales are bound directly to state. The Mixer's peak hold is a
decay of the real peak. Nothing is faked: do not add time-only loops.

**Slint rules learned the hard way (software renderer).**

* No gradient on a rounded rectangle (the corners are not clipped): use `FlavourDisc` (concentric solid circles) or
  a solid colour. Gradients are fine on plain rectangles (backdrops, glass).
* No `rotation-angle` on rectangles: draw angled things with `Path`. Stroke widths on a `Path` are in px, not in
  viewbox units: scale them (`N * root.px`).
* Colours like `#2ee66b` break the `slint!` macro in a `.rs` file (Rust reads `2e` as an exponent): use `rgb()` there
  (a `.slint` file is fine).
* Components placed inside `DeviceFrame` must size from `root.display-width` / `root.body-height`, not `parent`.
* A layout's minimum size can push siblings out of the body: place the top-level rows of a body by coordinates.
* Hint text uses `font-family: ""` (system default): the arrows in it are not in the bundled fonts.

## 3. How to add a flavour for an app (one new .slint file, one registry entry)

For an app in an existing family (the usual case; the ten family files and their stubs already exist):

1. **Registry entry.** In `src/flavour/<family>.rs` add a static (start from `..BASE`, change what makes this app
   different) and an `Entry { id, name, def }` in `TABLE.entries`. `id` and `name` must match
   `apps/<id>/manifest.toml`; the app must be in that file's `APPS` list (all 94 already are). Tests check the
   assignment, names, contrast (body text 4.5:1 on every surface it sits on, accent 3:1) and that every style number
   and font exists.
2. **The look.** If the family body (`<Name>Body` in `flavour_family_<family>.slint`) already draws what you need,
   you are done. A new body is the one `.slint` file: copy `flavour_family_generic.slint` (the contract: `f`, `s`,
   `phase` in; `dial-edited`, `dial-held`, `surface-touched`, `menu-pressed`, `full-pressed`, `action-pressed` out;
   keep the 28 px `FlavourHintRow` at the foot) and assemble it from the kit. `flavour_family_hardware_synth.slint` is
   the finished reference. One family body can serve all the family's apps (they differ by flavour fields) or branch
   on `f` / `s.kicker` for a different layout per app.
3. **Look at it.** `cargo run --release --example flavour_gallery -- /tmp/renders <App name>` renders 800x480 and
   1600x960 on the real chrome in seconds (add the app's sample data in `flavour_gallery.rs` if it needs more than the
   default). Then the real shell: `PORTAMAX_RENDER_APP=<id> cargo run --release --example slint_home_live --
   --render-display /tmp/renders`.
4. **Keep it reachable.** Run the checks in section 6.

For an app with its own bespoke panel (Mixer, Studio, Sequencer, Chop ...): add a `Flavour` property to that panel
(or write `Flavoured<Panel>` in your family file as `NiMixerBoard` does: same properties and callbacks as the original
plus `f: Flavour`), and switch it in `slint_home_live.rs` beside the original with `root.flavour.on` (see the Mixer
block: the legacy panel gets `&& !root.flavour.on`, the flavoured one `&& root.flavour.on`, both `horizontal-stretch: 1`;
add the kind to `flavour-body` so the container drops its padding). That is the one shared-file edit a bespoke panel
needs; Rove-based apps need none.

For a new family: add `src/flavour/<family>.rs`, a `Family` variant, a `pub mod`, a line in `tables()`, the `if` in
`flavour_screen.slint`, and the body file. Ten families cover everything planned; prefer filling them.

## 4. Families and the concept table (all 94 apps)

Each family has: a **material and colour world**, a **layout rhythm** (where the hero sits and how controls are
arranged), and a **control language** (dial / meter / button style). Within a family each app still gets its own
colourway and hero visual; the table gives one line per app: *palette, hero visual, dial style*. Status: DONE = built;
every app in the tables below is built (see the contact sheets in section 7).

### 1. Hardware synth (11 apps): faceplate, display left, knob cluster right

Brushed aluminium or painted steel, wood or dark cheeks, engraved legends, recessed LCD readouts. Body:
`HardwareSynthBody`. Dials: knurled / Bakelite / stepped / faders.

| id | Name | Concept |
|---|---|---|
| plaits | Plaits | DONE. Silver faceplate and walnut cheeks, amber phosphor engine display with the live scope, engine lamp bank, backlit VU, knurled knobs with lit scale |
| braids | Braids | Black-oxide brushed steel with copper rules; red LED shape readout over a teal dot-matrix glass (wave and spectrum), a 16-segment OUT strip; four LED-ring dials, SHAPE as a stepped switch |
| elements | Elements | Ash planks in a bronze frame; a string soundboard with the real resonator picture, bronze bridges and a felt mallet that strikes with the level; Bakelite dials in pairs, VU window |
| june60 | June-60 | Heath-green enamel with orange, cream and brown stripes; cream patch plate, orange phosphor window, four long faders with LCD values and mod reach (no chorus buttons: the app has none) |
| prophet | Rev2 | Black panel between walnut cheeks; white-on-black OLED patch block, four coloured-cap knobs (red, blue, yellow, grey), a keybed picture under a 40-segment level rail |
| dexed | Dexed | Beige plastic; blue dot-matrix LCD with the six operator levels as bars (OP1..OP6) and the wave, four horizontal sliders with LCD values |
| hydra | Hydra | Brushed blue; a round machined water window with 36 rim lamps and four ripple rings driven by the level, LED-ring dials staggered around it |
| analog_drums | Analog Drums | Charcoal case with steel screws; the app cells redrawn as raised keys, the empty steps tinted red, orange, yellow and cream in groups of four, lit steps in the voice colour; PANEL and ACID views add rotary knobs built from the same rectangles (dotted scale lit to the value, round cap, pointer line) and a 12-key piano row (ivory naturals, ebony sharps) |
| keyboard | Keyboard | Ivory case with brass screws; the keybed is the hero (ivory and ebony keys over the span of the 16 pads, scale tones tinted, pad notes labelled, sounding notes lit in brass), four plates for chord, arp, strum and octave, the selected row underneath. R1 swaps to the settings list; the screen is cells (`HwKeysPanel`, variant 10) |
| vocoder | Vocoder | Silver rack face in a black well; LED band columns lit to each band level, orange markers for the formant-shifted carrier bands, IN and OUT meter strips (the app now sends cells, not a framebuffer) |
| starlab | Starlab | Indigo enamel with brass screws; a brass-bezel star chart with the LFO ring and trace, constellation line, 2x2 Bakelite dial block |
| amp_neural | Neural Amp | Black amp-head faceplate with cream legends: large rotary knobs ringed by 21 amber LEDs, recessed screens, step pickers, scene footswitches, a cab/mic diagram with the IR response bars, a signal-chain strip and an LED tuner (cells drawn by `HwAmpPanel`, variant 13) |

### 2. Modular (22 apps): tall anodised panel, jacks, engraved caps

Matte anodised colourways (one per module), mounting screws, jack sockets, engraved legends, lamps. Layout: panel
strip left with the jacks and legends, the module's live picture beside it. Dials: small knurled, stepped, LED ring,
faders. Meters: segmented. Scope: graticule.

| id | Name | Concept |
|---|---|---|
| rings | Rings | Brushed teal panel, brass-bezel round window of resonator rings, jack rails, knurled dials, lamp bank |
| clouds | Clouds | Sky-blue gradient window of white pillow grains on frosted label plates, graphite strip of LED-ring dials |
| warps | Warps | Slanted red and black split, carrier and modulator on a black glass band, stepped switch dials |
| tides | Tides | Ocean gradient with four layered swells, tide ruler, four drag gauge cards |
| tides1 | Tides 1 | Cream and olive faceplate, serif title band, Bakelite dials, chart-recorder paper strip |
| stages | Stages | Charcoal grid, segment strip, four colour-coded lane bars with lit runs (drag to edit) |
| peaks | Peaks | Slate and amber; two scan-line LCD strips (A over B), four small arc dials with LCD readouts |
| marbles | Marbles | Marbled violet stone; glass run of rolling marbles, probability jar and die (pips = deja vu), bead-ring glass knobs |
| streams | Streams | Petrol teal; two vactrol lamp slots (A and B) with brass arc dials beside each |
| veils | Veils | Frosted lilac glass; violet scope window above four vertical channel faders |
| shades | Shades | Powder-coated orange; dark VU scope, big knurled knobs with bipolar bars |
| kinks | Kinks | Graphite slab under a hazard-stripe cap; amber and cyan rectifier scope, seven output meters; knurled selectors |
| links | Links | Matte black, signal-yellow bus feeding six jack taps with live level bars; knurled selectors |
| blades | Blades | Black with a red slash; filter 1 red and filter 2 white over the real combined response; LED rings |
| blinds | Blinds | Deep lake blue; four venetian-blind windows that open with gain (cyan plus, coral minus); bipolar sliders |
| ears | Ears | Walnut and brass, serif wordmark; audio inside its envelope, envelope and gate eyes; knurled dials |
| frames | Frames | Charcoal and safety orange; film strip of keyframes with a playhead, four gain meters; slate arc dials |
| yarns | Yarns | Midnight cloth with stitched border; four coloured threads, pitch beads that swell on gate; chunky knurled |
| shelves | Shelves | Terraced sand tones; four-band EQ curve hero; arc glow |
| ripples | Ripples | Brushed sea green; resonance ripples around the four-pole response, output lamps; knurled |
| beads | Beads | Pale paper (light ground); grains as beads on a thread, medium-colour beads; arc dials |
| black_hole | Umbra | Black and violet; audio bent into a polar event-horizon ring with photon ring and stars; glowing dot dials |

### 3. Tape and analog studio (8 apps): paper, brass, reels, needles

Cream paper and card, brass, felt, tape brown; serif titles; VU needles and reels. Layout: horizontal deck: reels
or a big meter pair as hero, transport legends below. Dials: tape reel and Bakelite. Meter: VU needle. Anim: reel spin.

| id | Name | Concept |
|---|---|---|
| looper | Looper | Reel-to-reel deck: brushed plate, two reels whose tape pack grows with the layers, layer lamps, 20-LED output meter, reel dials; Rove screen (graph 33), the take drawn in a recessed window |
| studio | Studio | Console keycaps: the real clip launcher and every control kept, re-drawn with keycap edges and Barlow engraving on charcoal (TapeDawPanel); 2026-11-07: welcome card, swing, templates and name-project added inside the same panel |
| master | Master | Brass mastering console: the real scene in a recessed well, segmented PEAK and LOUD meters with dB readouts (TapeCollectionPanel) |
| memories | Memories | Polaroid on the table with film perforations: the real archive scene as the photo, serif caption and state pill (TapeCollectionPanel) |
| radio | Radio | Warm glass dial window with a tick scale, signal needle and level meter (TapeCollectionPanel) |
| now_playing | Now Playing | Record-sleeve rows with a vinyl disc that glows where a source sounds (TapeList; Rust supplies slint_row_shapes) |
| field | Field | Khaki canvas notebook: backlit VU, graph-paper take log with the waveform, dials on masking-tape labels |
| projects | Projects | Manila folders with stamped FOLDER tags (TapeList) |
| rhodes | Rhodes | Mark I suitcase: black vinyl and silver-sparkle plate with chrome legends and the orange badge, on the family's generic body (variant code 69 has no body of its own) |

### 4. Retro computer and CRT (6 apps): phosphor, scanlines, terminal type

Green or amber monochrome, scanlines, VT323 type, character-cell layouts, blinking block cursor (only on real input).
Layout: full-width terminal panes. Dials: minimal dot or bars made of characters. Scope: phosphor.

| id | Name | Concept |
|---|---|---|
| orca | Orca | Green phosphor terminal: the Orca screen in a scanline bezel, state frame with lamp, block-bar dials |
| norns | Norns | The pixel-exact 256x128 script screen in a bezel with corner screws, peak cells, key help (CrtNornsPanel; narrow CrtList) |
| files | Files | Amber terminal file manager: inverse-video block cursor, dotted leaders (CrtList) |
| midi_learn | MIDI Learn | DOS-blue double-line panel with lamp pills and cell gauges (CrtList) |
| cards | Cards | Deck of cream cards over slate: the I/O card list as a card face (CrtGridPanel; narrow CrtList) |
| ledger | Ledger | Ledger paper under baize: serif heading, stamp box, lanes T1-T8, the pattern drawn on the sheet, slide-rule controls |

### 5. Generative and organic (12 apps): soft light, growth, drift

Dark natural gradients (moss, ink, dusk), serif display type, soft glows, round shapes. Layout: the living picture
fills the body, dials float as minimal dots at the edge. Dials: minimal dot, arc glow. Anim: breathing focus.

| id | Name | Concept |
|---|---|---|
| bloom | Anemone | Soft pink rings and glowing chord dots over night moss (no petals); ring dials |
| nebula | Nebula | Violet cosmic gradient, particle wells as hero; arc glow |
| singularity | Singularity | Amber dune light, flowing sand grains; dot dials |
| swarm | Swarm | Black field of green fireflies with trails; dot dials |
| orbit | Orbit | Indigo and gold orbital rings, planets as notes; minimal |
| constellation | Constellation | Star chart with joined stars; thin arcs |
| dream | Dream | Pastel watercolour haze, soft blobs; dot dials |
| vistas | Vistas | Layered mountain horizon with parallax bands; arc glow |
| bebot | Wisp | Bioluminescent teal glow, wisp trails; dot dials |
| pams | Pam's Workout | Teal stream lines flowing with the rhythm; arc glow |
| natural_gate | Natural Gate | River weir: a water-level gate in blue-green stone; minimal |
| turing_machine | Turing Machine | Racing-green enamel register panel with brass bezel and rivets; the shift-register bits are amber lamps; lamp-bank dials |

### 6. Sampler and MPC-style (9 apps): rubber pads, LCD green, encoders

Dark body, an LCD-green display well, big rubber pads, stepped encoders, orange transport. Layout: LCD top, pad grid
below (the pads are real). Dials: stepped / fader. Scope: graticule.

| id | Name | Concept |
|---|---|---|
| chop | Chop | DONE (flavour_sampler_chop.slint). Cobalt LCD waveform with numbered slice flags and amber playheads, raised Rajdhani button, 4x4 rubber pads with row-coloured LED strips |
| slicer | Slicer | DONE (flavour_sampler_seq.slint). Cut-lines: orange slice items on a raised rubber pad board |
| sorter | Sorter | DONE (redone 2026-11-07). Sampler family, glass finish (blue-black well, cyan accent, amber locks, backdrop 7 not drawn by the panel). Own panel `FlavourSorterPanel` (`flavour_sampler_sorter.slint`, kind 51, full-bleed 800x432, data `SorterExtra` from `src/apps/sorter/view.rs`): MAP (island halos, labelled clusters, dots sized by level, minimap, cursor with neighbour lines), LIST (waveform thumbnails, 5 sorts), KIT (16 pad grid, lock/swap/take/export), preview card, kind chips, hint row, menu sheet, empty and listening states |
| samples | Samples | DONE (flavour_pro_tool_list.slint). Library as file and folder cards on the flavoured list |
| sample_hunter | Sample Hunter | DONE. LCD, a 16-pad strip and a 2x2 encoder block. Menu: FlavourHunterPanel (flavour_sampler_hunter.slint), a scrolling source list whose open row is the take card (big waveform, A/B trim handles drag to set the trim), 2x2 dial cells for trim and pitch/gate, toggle pills, action keys, 16 audition pads and the app's real status line. Tapping a source listens to it (pointer code -100-i). Sources show no thumbnail because only one take exists |
| soundfont | SoundFont | DONE. LCD over a strata card of four inline encoders, stone strata backdrop |
| pads | Pads | DONE (flavoured list). A 4x4 rubber pad map with the note each pad plays |
| loom | Loom | DONE (flavour_sampler_seq.slint). Polymetric weave: cells crossed by threads, rounded thread notes |
| sampler | Sampler | Warm sampler rack on the family's generic panel: near-black brown plate, amber display and trace, teal second accent; the app's own screen (zone map over 128 keys, waveform, parameter cells) is the hero |

### 7. Kids and playful (4 apps): daylight, chunky shapes, round type

Light backgrounds, saturated candy colours, Righteous type, big round controls, lamp pill buttons. Layout: one
big picture and two or three huge controls. Dials: arc glow, chunky.

| id | Name | Concept |
|---|---|---|
| mouth_drums | Mouth Drums | Yellow polka-dot room, a purple TV set with rabbit ears showing the live screen, candy pad grid, speech-bubble title; chunky |
| tinkertone | Tinkertone | Toy piano in warm wood and pastel keys; chunky |
| chordsmith | Chordsmith | Pastel brick wall, cream keyboard plate with rivets showing the chord, four toy-brick controls; chunky |
| theremin | Theremin | Two glowing orbs for the hands with rainbow trails |

### 8. Camera, AI and clinical glass (8 apps): translucent panels, hairlines

Cool dark glass, one cyan or violet signal colour, hairline rules, HUD brackets, tabular mono readouts. Layout: a
full-bleed picture with a HUD of readouts on glass cards. Dials: minimal dot. Scope: graticule.

| id | Name | Concept |
|---|---|---|
| color_motion | Color Motion | DONE (src/camera_ai/camlook.rs). Magenta glass; spectrum chips with the live hue lifted and a motion heat map over the real frame |
| crowd | Crowd | DONE (camlook.rs). Amber headcount plate, bracketed heads, 20-pip gauge and a motion bar |
| face | Face | DONE (camlook.rs). Cyan glass: a proximity mesh of the 478 landmarks, brackets on the face and a yaw/pitch/roll HUD |
| gesture | Gesture | DONE (camlook.rs). Glowing hand skeletons, tip trails that fade, gesture plates |
| scope | Scope | DONE. Phosphor-green 10x8 graticule with ticks and timebase knobs |
| tuner | Tuner | DONE (src/apps/tuner.rs painter). Brass name plate, flat/sharp lamps, needle with hub, strobe windows in brass bezels |
| vector_filter | Vector Filter | DONE. XY glass: dotted grid, cutoff/resonance crosshair, drive ring. The R1 menu is its own Slint panel (`flavour_glass_vf_menu.slint`, `SlintExtra::VfMenu`, kind 53) built from the play screen's own pieces: the same backdrop, HUD bar (bracketed legend, filter type in the display face, level meter), glass cards, FlavourDial / FlavourLevel / FlavourButton, Barlow labels and IBM Plex Mono values; the HUD, top bar and F bar are pixel-identical to the play view in the renders. The hardware framebuffer menu (`draw_menu`) is unchanged |
| atlas | Atlas | DONE. Tinted quadrants with a live point, motion/texture rings and a picture strip |

### 9. Utility and pro tool (15 apps): graphite, channel colour, meters

Dark graphite, hairlines, colour as identity, Rajdhani caps, tabular mono. Layout: dense grids and strips.
Dials: faders and arc glow. Meter: segmented.

| id | Name | Concept |
|---|---|---|
| mixer | Mixer | DONE. Graphite console strips, one identity colour per channel, 30-segment meters with peak hold, dB scale, flat-cap faders, M / arm / S buttons |
| settings | Settings | DONE (flavour_pro_tool_panels.slint). Numbered browser tabs, the list in a rubber card, a detail card with a big readout and the colour wheel |
| controller | Controller | DONE (flavour_pro_tool_panels.slint). A pad silhouette: D-pad, face lamps, bumpers, trigger gauges, two live sticks, touchpad |
| adsr | ADSR | DONE (flavoured list). Orange envelope drawn from the four sliders |
| cv_out | CV Out | DONE (flavour_pro_tool_panels.slint). 32 outputs as an 8x4 bank of rising gold meters, MIDI channel pill |
| cv_tools | CV Tools | DONE (flavour_pro_tool_rove.slint). Eight lane chips, picture and stacked cells |
| scale_snap | Scale Snap | DONE (flavoured list). One octave of keys, in-scale keys lit, root marked |
| chance | Chance | DONE (flavoured list). Two dice with A/B probability bars |
| oc | O&C | DONE (flavour_pro_tool_rove.slint). Black OLED bezel with screws and 2x2 A/B/C/D tiles |
| arp | ARP | DONE (flavour_pro_tool_rove.slint). Full-width pattern picture and four cells in hot pink |
| tempo | Tempo | DONE (src/apps/tempo.rs painter). A 270-degree tempo wheel lit to the BPM, a marker circling once per bar, flash on tap |
| grid | Grid | DONE (src/apps/grid.rs painter). Anodised plate with screws; soft silicone keys that glow when lit. Menu (framebuffer, monome_menu.rs helpers): the live key plate with the real LEDs, eight size tiles, row/column steppers, follow and plays selectors, hardware and pads offsets |
| arc | Arc | DONE (src/apps/arc.rs painter). Cut-ring discs with round LEDs and knob collars. Menu: five LED-ring gauge tiles (encoders, follow, plays, hardware, steps per click) over a strip of the live 64-LED rings |
| arc_knobs | Arc Knobs | DONE (src/apps/arc_knobs.rs painter). Sixteen round knob faces with value ring and pointer, four banks. Menu: bank chips A to D, a 4x4 grid of knob cells (value, route), a detail bar to step the route or clear it |
| trellis | Trellis | DONE (flavour_pro_tool_rove.slint, graph 56). Spruce graphite and amber: the chord's notes lit on a key strip over a scope; four dials on the chord pages (Chord Style, Key, Scale, Sound), a status line with the voices and loop |

### 10. Games and retro console (1 app): 8-bit type, saturated primaries, hard edges

Navy, yellow, red and green; Press Start 2P; zero corner radius; arcade bezel around the game picture.

| id | Name | Concept |
|---|---|---|
| retro | Retro | Night-blue console menu: pixel option list, system chips, a CRT in a thick bezel playing the real frame, a cartridge in its slot, chunky arcade buttons (the full-screen game view is untouched; Neo Geo shows its pad map as the hint and asks for the BIOS folder when none is found) |

### 11. Pedalboard (1 app): graphite floor, amber lamps, a picture the app paints itself

Family 11 (`src/flavour/pedalboard.rs`; numbers above 10 use the generic body, the app draws its own full screen). Chrome in
graphite with an amber focus colour; every pedal brings its own enclosure and colourway, drawn by the app.

| id | Name | Concept |
|---|---|---|
| pedalboard | Pedalboard | Ten tiles on a dark floor, each a miniature pedal in its own colours with a lamp, four mini knobs, a level strip and a footswitch; a face view per pedal in one of seven enclosures (wide, compact, slab, tall, rack, boutique, round) with knobs, levers, a footswitch LED and a second switch; EDIT lists every hidden dip and knob with its expression mapping |

## 5. What is built and what is left

Built: the whole system above, the ten family files, the registry with tests, and a finished flavour for every one
of the 94 apps (the tables in section 4 describe what is on screen). The bespoke panels have flavoured versions
(Studio grid, Sequencer, Chop, Norns, Settings, Controller, CV Out, the Retro menu, the Hardware-synth cell panels
for Analog Drums, Keyboard and Vocoder). Names are the original app names everywhere (the interim names are only
known to the old-save migration in `src/patch.rs`).

Left, and legitimate: Home and the launcher tiles, the Patch node view, the Studio sub-views and the on-screen name
keyboard keep the shell look (they are the chrome, not an app). Camera overlays can only be checked by the unit
test and chrome renders (no live camera in the harness). Slint files and components of the hardware-synth, modular and kids families
use the original app names again (`flavour_hardware_synth_rev2.slint`, `Rev2Body`, `flavour_modular_a_clouds.slint`, `CloudsBody` ...; renamed 2026-11-07). Known limits: `ShowcaseStyle` and the showcase stills still draw Plaits in the legacy look
unless they call `apply_flavour`; the Settings colour wheel does not recolour a flavoured app (by design).

## 6. Checklist before you commit a flavour

* `cargo test --release` (bin) and `cargo test --release --example slint_home_live`.
* `PORTAMAX_VERIFY=flavour_touch,rove_dial,app_pointer cargo run --release --example slint_home_live -- --render-display /tmp/r`
  (the pointer walk, including your app's controls); `row_audit` and `docs_audit` run with the bin tests.
* Look at `plaits`-style stills at 800x480 and 1600x960 (`flavour_gallery`), and at the real shell.
* Add a line to AGENTS.md.

## 7. Contact sheets

One sheet per family: every app's play view and menu view side by side at 800x480 (`render-display`, the real shell,
the soft-render of the Rove screen). Regenerate with `--render-display` and a small PIL script (tile 320x192, two
tiles per app, two apps per row).

| family | sheet |
|---|---|
| Hardware synth | ![hardware synth](images/flavours/hardware_synth-800x480.png) |
| Modular | ![modular](images/flavours/modular-800x480.png) |
| Tape and analog studio | ![tape and studio](images/flavours/tape_studio-800x480.png) |
| Retro computer and CRT | ![retro CRT](images/flavours/retro_crt-800x480.png) |
| Generative and organic | ![organic](images/flavours/organic-800x480.png) |
| Sampler and MPC-style | ![sampler](images/flavours/sampler-800x480.png) |
| Kids and playful | ![kids](images/flavours/kids-800x480.png) |
| Camera, AI and clinical glass | ![glass](images/flavours/glass-800x480.png) |
| Utility and pro tool | ![pro tool](images/flavours/pro_tool-800x480.png) |
| Games and retro console | ![games](images/flavours/games-800x480.png) |

## Polish notes (2026-11-07)
Studio: lane M/S on the arrangement. Drums: flam level and gap, TAP, twelve presets. Retro: Neo Geo player 2 and backup save. Sorter: badge spreading and pad colour families. Menus for Sample Hunter, Grid, Arc and Arc Knobs are now flavoured (see their rows).
