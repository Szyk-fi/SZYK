# Native app UI review - 25 selected apps

This work applies to the ROVE simulator and device app interfaces. The website
is unchanged. The ten kids apps retain their separate visual design.

## Common controls

The selected instruments use equal-width parameter cards with larger values,
wrapped names, a clear focus outline and a readable value track. Dragging a card
continues to use the existing parameter editor. Pad layers, menu selection,
expression controls, presets and routing remain available. Existing raster and
firmware displays contain-fit their original proportions; they are not stretched.

## App-by-app changes

| App | Presentation changes |
| --- | --- |
| Beads | Larger grain-mode heading, rounded buffer scope, larger parameter values; actual grain positions and envelopes retained. |
| Anemone | Larger pattern heading, equal-width parameter cards, full labels on two lines; orbital notes, gates and transport retained. |
| Wisp | Rounded selected settings, visible save/load/back buttons aligned with the existing hit regions; original XY surface and toolbar retained. |
| Umbra | Larger algorithm title, stronger category/output captions and parameter-card hierarchy; live processed trace and clip state retained. |
| Chop | Larger action text, pad captions and headings; Cobalt palette, detailed waveform zoom, library, Sync and every view retained. |
| Chordsmith | New native harmony panel, real chord/voicing display, readable settings rail and sixteen held touch pads; physical/MIDI input and routed instruments retained. |
| Clouds | Larger mode heading with readable contrast on the light background; original mode indicators, freeze state and live trace retained. |
| Constellation | Redone 2026-11-17 as a glass-family app (see `docs/CONSTELLATION.md`): soft glowing stars with link lines, the four dial cards on the right, eight settings and three behind MORE. |
| Dexed | New native FM panel: loaded bank/voice, actual algorithm and operator patch levels, active voice count, real audio waveform and output meter. |
| Dream | Larger state labels, clearer parameter cards and status area; direct state controls and generative engine retained. |
| Nebula | Larger, clearer live particle dots plus larger parameter values; gravity wells and capture states retained. |
| Norns | Centred, pixel-exact script screen in a larger padded frame; larger script/state text and readable parameter rail. |
| O&C | Separate input/output/trigger cards below the original firmware display; firmware pixels, keys and encoder behavior retained. |
| Orbit | Larger tempo/probability cards and clearer running/status layout; live orbital lanes and pad gates retained. |
| Plaits | Larger engine heading and model chips, rounded live analyzer, clearer parameters; actual engine bank/voice and signal trace retained. |
| Pulsar | Larger genre heading and drum grid, wider lane labels and clearer parameter cards; slots, locks, rolls, playhead and performance layers retained. |
| Radio | Clear station empty state, stronger source/status layout and larger output controls; station files, stream transport and library retained. |
| Scope | Larger spectral-terrain caption and better status spacing; all existing visual modes, freeze, sources and analysis values retained. |
| Sorter | Stronger selected-view/list contrast and clearer separation from the library canvas; map/list/kit behavior and source metadata retained. |
| Timbre Map | Quarter-grid reference lines, clearer focus ring and a separate guidance card; live neural spectrum, landmarks and movement behavior retained. |
| Teletype | Higher-contrast script text and secondary annotations; editor, scripts, tracker, console, grid and trigger behavior retained. |
| Turing Machine | Larger register cells and bit labels with proper light/dark contrast; write cursor, pulse, CV and probability readouts retained. |
| Vector Filter | Full-height 44px drive strip and larger drive readout; existing XY face, depth gesture, mode and bypass retained. |
| Vistas | New native composer panel: actual chord history/notes, chord/mood/key/mode, five real layer meters and timbre labels. |
| Voltage | Larger synth section labels and parameter values; existing oscillator/filter/envelope/LFO plots and preset controls retained. |

## Implementation boundaries

`StudioExtra` is read-only presentation state for Dexed, Vistas and Chordsmith.
It is populated from existing patch bytes, audio buffers, chord state and meters;
there is no substitute sound engine or animated fake data. Dexed's bars are
explicitly patch output levels, not invented per-operator audio meters.

Chordsmith's native pads add a UI-held input mask to its existing input path.
Releases and app exit clear that mask, preserving MIDI and physical-pad behavior.
The settings rail now reports the actual selected row. Audio algorithms, presets,
file formats, synthesis internals and the website have not been rewritten.

The native preview harness renders every selected app and exercises existing
console controls plus Chordsmith's actual Slint pad press/release callback.
Dedicated regression checks cover the native payload's real audio/patch/chord
values and touch release/app-exit behavior. Chop's touch/audio harness remains.
