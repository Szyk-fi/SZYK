# Selected app UI review - October 2026

The showcase selection is Beads, Anemone, Wisp, Umbra, Chop, Chordsmith,
Clouds, Constellation, Dexed, Dream, Nebula, Norns, O&C, Orbit, Plaits, Pulsar,
Radio, Scope, Sorter, Timbre Map, Teletype, Turing Machine, Vector Filter,
Vistas and Voltage.

## Presentation

`ShowcaseStyle` opts the selection into native parameter cards with a subtle
accent selection, left focus stripe, larger labels/values and defined step
buttons. Shared play controls use rounded dial/pad cards and taller layer/dial
rows. Each app keeps its own palette, parameter mapping and DSP. Anemone retains
its orbital layout; Norns centres its pixel-exact original screen. Collection
scenes and Vector Filter use rounded outlined surfaces. Wisp, Sorter, Timbre
Map and O&C receive local palette/contrast adjustments; original canvas and
firmware pixels are preserved. The ten kids apps retain their separate style.

The expanded native pass is documented app by app in
[NATIVE_APP_UI_REVIEW.md](NATIVE_APP_UI_REVIEW.md). Dexed, Vistas and
Chordsmith now have dedicated native panels; all 25 received presentation work. Routing, sound engines,
presets, gestures, native aspect ratios and existing feature availability stay.

## Website

Max clarified that this request concerns the native app GUIs. The added
website catalog, screenshot assets, screen dialog and nine-app launcher filter
were removed. The website retains its previous device demo and app selection.
Native GUI improvements and Chop corrections remain installed for review.

## Chop corrections

A full-width slice detail sheet provides adaptive waveform peaks, time guides,
zoom, overview panning and exact one-source-frame nudges. Every waveform gesture
is mapped to source time, independent of magnification; Apply retains its existing
explicit commit behavior. The source is not stretched or modified by zoom.

The library recursively scans both roots, removes canonical path aliases and
byte-identical copies, and retains same-name different-content files. Hashing is
streamed with bounded memory on the UI thread and cached by path, size and mtime;
matching hashes are checked byte-for-byte before suppressing copies. Originals
in samples are preferred; files are never removed. First scans of very large
libraries can still take time and are not an audio-thread operation.
