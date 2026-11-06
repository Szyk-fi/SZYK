# Mutable Instruments modules in the simulator

> **Names.** Since 2026-11-06 the apps carry the module names again (Plaits, Braids, Elements, Rings, Clouds, Beads, Warps, Marbles, Streams, Stages, Peaks, Tides, Tides 1, Frames, Yarns, Veils, Blinds, Shades, Kinks, Links, Ripples, Shelves, Blades and Ears: the owner reverted the 2026-11-05 renames, `docs/MI_RENAME.md`). Their icons stay the project's own drawings. The firmware credit to Emilie Gillet is in every app description and in Settings > About > Licences. This page names the upstream modules because it says where each port comes from; ids (`plaits`, `clouds`, ...) never changed.

Every Mutable Instruments Eurorack module that has a directory under `vendor/eurorack` (the repository
github.com/pichenettes/eurorack) is listed here with what it is, the licence of its source, whether it is
in the simulator, and what "the same as the original" means for it. The licence column is read from the
statement in the source files, not assumed: `vendor/eurorack/README.md` says "Code (AVR projects): GPL3.0.
Code (STM32F projects): MIT license. Hardware: cc-by-sa-3.0", and each file header agrees (checked with
`grep -l "GNU General Public"` and `grep -l "Permission is hereby granted"` over every module directory).

| Module | Type | Source licence | Status | "Same as the original" means |
| --- | --- | --- | --- | --- |
| Beads | STM32 digital | MIT | ported (`beads`) | the vendored C++ runs unchanged |
| Braids | STM32 digital | MIT | ported (`braids`) | the vendored C++ runs unchanged |
| Clouds | STM32 digital | MIT | ported (`clouds`) | the vendored C++ runs unchanged |
| Elements | STM32 digital | MIT | ported (`elements`) | the vendored C++ runs unchanged |
| Frames | STM32 digital | MIT | ported (`frames`) | the vendored `Keyframer` / `PolyLfo` run unchanged; golden test; the VCA is the V2164 law |
| Marbles | STM32 digital | MIT | ported (`marbles`) | the vendored C++ runs unchanged |
| Peaks | STM32 digital | MIT | ported (`peaks`) | the vendored C++ runs unchanged |
| Plaits | STM32 digital | MIT | ported (`plaits`) | the vendored C++ runs unchanged |
| Rings | STM32 digital | MIT | ported (`rings`) | the vendored C++ runs unchanged |
| Stages | STM32 digital | MIT | ported (`stages`) | the vendored C++ runs unchanged |
| Streams | STM32 digital | MIT | ported (`streams`) | the vendored C++ runs unchanged |
| Tides (2018, `tides2`) | STM32 digital | MIT | ported (`tides`) | the vendored C++ runs unchanged |
| Tides (2013, `tides`) | STM32 digital | MIT | ported (`tides1`) | the vendored `Generator` runs unchanged; golden test |
| Warps | STM32 digital | MIT | ported (`warps`) | the vendored C++ runs unchanged |
| Yarns | STM32 digital | MIT | ported (`yarns`) | the vendored `Multi`, `Part`, `Voice`, `Oscillator`, `Settings`, `MidiHandler` run unchanged; the front-panel menu is the firmware's settings table |
| Veils | analog | hardware cc-by-sa-3.0 (no firmware) | modelled (`veils`) | the CV laws in the manual; tests per law |
| Blinds | analog | hardware cc-by-sa-3.0 | modelled (`blinds`) | `Vout = Vin * (knob + amount * Vmod)`, +5 V normal, gain +-2 |
| Shades | analog | hardware cc-by-sa-3.0 | modelled (`shades`) | three attenuverters, outputs summed down the chain |
| Kinks | analog | hardware cc-by-sa-3.0 | modelled (`kinks`) | rectifiers, max/min, noise sigma 1.8 V, S&H |
| Links | analog | hardware cc-by-sa-3.0 | modelled (`links`) | 1:3 multiple, 2:2 summer, 3:1 mixer at 1/3 |
| Ripples | analog | hardware cc-by-sa-3.0 | modelled (`ripples`) | four-pole ladder: LP2, BP2, LP3, LP4 |
| Shelves | analog | hardware cc-by-sa-3.0 | modelled (`shelves`) | two shelves and two parametric sections, 20 Hz..20 kHz, +-15 dB |
| Blades | analog (V2164) | hardware cc-by-sa-3.0 | modelled (`blades`) | two 2-pole state-variable filters with overdrive and routing |
| Ears | analog | hardware cc-by-sa-3.0 | modelled (`ears`) | gain 0..+40 dB, envelope follower, +8 V gate |
| Volts | analog (power) | hardware cc-by-sa-3.0 | not applicable | a +5 V power supply module: nothing to play |
| Branches | AVR digital | GPL-3.0-or-later | blocked by licence | see below |
| Edges | AVR digital | GPL-3.0-or-later | blocked by licence | see below |
| Grids | AVR digital | GPL-3.0-or-later | blocked by licence | see below |

`vendor/eurorack` also holds the shared libraries (`stmlib` MIT, `avrlib` and `avrlibx` GPL, the bootloaders)
and the `tools` scripts; none of them is a module. Mutable Instruments' other instruments (Shruthi-1,
Ambika, Anushri) are separate repositories and are not vendored here.

## Digital modules: how faithfulness is checked

`vendor/bridge/<m>_bridge.cc` + `<m>.sources` compile the real files into a static library; the Rust app
only supplies what the hardware does outside the DSP (the ADC scaling, the panel). Golden tests build the
same C++ a second way (`tools/golden/<m>_ref.cc`, `tools/golden/make_golden.sh`), write `tests/golden/<m>.out`
and require the Rust path to match exactly (integer DAC codes, levels and colours are hashed; audio is
compared sample for sample). Tolerance is zero. Firmware globals are zero-initialised in the module, so the
reference zeroes its object too (`new (&obj) T` over `memset`), or the hashes would differ on uninitialised
members.

| Module | Golden | What is compared |
| --- | --- | --- |
| Tides 1 | `tests/golden/tides1.out` | 16 mode/range/sync/shape cases, each 4 outputs hashed over 2048 samples |
| Frames | `tests/golden/frames.out` | keyframes made through the panel path (knob, sliders, ADD/DELETE presses) and swept; the poly LFO |
| Yarns | the app tests | 49-entry settings table, middle C = +2 V (default calibration, 5133 codes/V), 4M parts, arpeggiator, oscillator |

Yarns keeps its state in globals (one `multi` per process), so it is on the never-copy list in
`src/instances.rs`. Its flash storage is a RAM stand-in (`vendor/bridge/yarns_shim/yarns/storage_manager.h`
with the same `StorageManager` interface); everything else is the real code.

## Analog modules: how they are modelled

There is no firmware to compile, and Eagle `.sch` files under `hardware_design` are binary. The models rest
on the manuals (pichenettes.github.io/mutable-instruments-documentation, CC BY-SA 3.0), the module
specification pages and the BOMs. Every number below is quoted from them unless it is marked
approximate. All inputs are DC-coupled and run at audio rate; the bus unit is 1.0 = 5 V. Jacks of the real
panel are jacks here (signal jacks are audio sources picked in the menu, CV jacks are mod inputs named
`<App>: <jack>`, outputs are audio sources and mod outputs `<App>: <output>`), plus the device's standard
`V/Oct` (filters), `Trig` (Kinks) and `Level` (all). `Monitor` selects the speaker output (a simulator
choice); the speaker feed has a 4 Hz DC blocker, because an unpatched Blinds or Shades channel is a DC level by design
(the +5 V normal) and must not reach the speaker (the audio sources and mod outputs keep the true DC). Volts (power draw) is not modelled.

| Module | Equations | Source | Approximate |
| --- | --- | --- | --- |
| Veils | `c = clamp(knob + CV/8 V)`; `gain = (1-r) * 10^(-(1-c) * 120/20) + r * c`; `out_k = sum(ch_1..ch_k)` | V2164 33 mV/dB (from Frames' linearisation table); manual | 15 dB/V exponential span; unity maximum gain |
| Blinds | `gain = clamp(A + B * Vmod, -2, 2)`; `Vout = Vin * gain`; unpatched Vin = +5 V; outputs sum down the chain | modules/blinds | none beyond the manual's own image-only equation (read from its text) |
| Shades | `Vout = Vin * knob` (+-1); chain sums | BOM, module design | normalled voltage (`Normalled to` +5 V / +10 V, default +5 V) |
| Kinks | `inv=-x`, `half=max(x,0)`, `full=abs(x)`, `max(a,b)`, `min(a,b)`, noise sigma 1.8 V, S&H on a rising edge, droop < 0.8 mV/s | modules/kinks | S&H trigger level (+2 V); droop direction |
| Links | `out_1..3 = in`; `sum = a + b` on both outputs; `mix = (a + b + c)/3` | modules/links | none |
| Ripples | four TPT one-poles with zero-delay feedback `k = 4.2 * res`; `LP2 = y2`, `LP3 = y3`, `LP4 = y4`, `BP2 = 2 (y1 - y2)`; input saturation `2 tanh(u/2)` | module design | frequency range (8 Hz..18 kHz as Blades), BP2 definition, saturation, gain law |
| Shelves | low shelf `x + (G-1) lp`; peak `x + (G-1) k bp`, `k = 1/Q`; high shelf `x + (G-1) hp`; gain CV 3 dB/V on the shelves, clamp -40..+15 dB; freq 20 Hz..20 kHz, 1 V/oct global | modules/shelves | section order, first-order shelf shape |
| Blades | TPT state-variable, `k = 2 (1 - 1.08 res)`; mode LP-BP-HP morph; drive `(d/0.57)^2`, tanh to `sin(sin x)`; single / parallel / series routing; coupling offsets filter 2 by `(knob - 0.5) * 11.14` octaves | modules/blades | fold curve, mode and routing CV scaling, drive CV scaling |
| Ears | gain 0..+40 dB; follower one-pole with attack/release per preset; Schmitt gate, output +8 V | modules/ears | follower times, gate thresholds, clip level; no microphone (the `Input` source) |

Measurement-style tests are in `src/apps/mi_analog.rs` (CV laws, -6 dB at the LP2 cutoff, 12/18/24 dB per
octave slopes, 1 V/oct, self-oscillation frequency and constant amplitude, shelf and peak gains, the 3 dB/V
CV, chain sums, ring modulation, noise statistics, S&H hold, envelope time constants, gate hysteresis).

## Modules blocked by licence

The AVR firmware of Branches, Edges and Grids is GPL-3.0-or-later (`vendor/eurorack/branches/branches.cc`,
`vendor/eurorack/edges/*.cc`, `vendor/eurorack/grids/*.cc`: "GNU General Public License as published by the
Free Software Foundation, either version 3 of the License, or (at your option) any later version"; the
repository README: "Code (AVR projects): GPL3.0"). The simulator links none of it and copies none of its
tables. The clean-room descriptions below are from the published manuals and are what an independent
implementation would be built from. Whether a GPL app may live in this project is the owner's decision
(it would make the combined binary GPL).

- **Branches** (dual Bernoulli gate). Two channels; each takes a gate, and on every rising edge sends it to
  output A or output B, chosen at random with the probability set by the channel's knob (counter-clockwise
  always A, clockwise always B, noon one in two). A switch makes the channel toggle between the outputs on
  each edge instead of drawing. A normalled input pairs channel 2 with channel 1's gate. Clean-room source:
  modules/branches in the documentation.
- **Edges** (quad chiptune digital oscillator, README: "Quad chiptune digital oscillator"). Four digital
  voices that make the classic 8-bit-console timbres (pulse waves, noise, stepped waveforms) with deliberately
  coarse resolution, played from MIDI or CV. The exact waveform set and the MIDI behaviour are in the GPL
  firmware and the module page (modules/edges); an independent implementation must be written from that
  page and from listening to the hardware, not from `digital_oscillator.cc`.
- **Grids** (topographic drum sequencer). Three drum lines (kick, snare, hi-hat) taken from a map of
  patterns: the X and Y knobs choose a point on the map, the pattern at that point is the blend of the
  neighbouring stored patterns, and each line's density knob sets the level a step must exceed to fire;
  randomness perturbs the levels, outputs are three triggers plus an accent and a clock, and the resolution
  is 32 steps per bar (some documented modes use a Euclidean generator). Clean-room source: modules/grids in
  the documentation. The pattern map itself is data in the GPL firmware (`resources`) and would have to be
  authored again, not copied.

## Apps

| Id | Module | Category | Jacks beyond the panel's |
| --- | --- | --- | --- |
| `tides1`, `frames`, `yarns` | `src/apps/<id>.rs` | sequencer, utility, utility | V/Oct, Trig, Level (Tides 1, Yarns note source) |
| `veils`, `blinds`, `shades`, `kinks`, `links`, `ripples`, `shelves`, `blades`, `ears` | `src/apps/mi_analog.rs` (`module = "mi_analog"`) | utility or effect | V/Oct (Ripples, Shelves, Blades), Trig (Kinks), Level (all) |
