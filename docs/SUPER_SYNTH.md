# Super Synth

A native four-part ROVE performance workstation; it hosts no duplicate DSP. Each part routes notes to a real installed NoteBus instrument, including compatible patch instances. The first open chooses Plaits for part A if no routes already exist.

## Native Slint viewer

```sh
cargo run --release --example slint_home_live -- --view pixel-perfect
```

Open **Apps → Instruments → Super Synth**. The bottom pan slider moves between LAYERS, TONE, MIX and PLAY; the scope remains in the header.

- LAYERS: choose each destination with -/+, enable or disable its note feed, and tap TONE to edit that part's native parameters.
- TONE: four parameters at a time, with previous/next banks and value decrement/increment. Parameters are read from NoteBus; not every instrument implements remote editing.
- MIX: control the selected engines' shared mixer levels. Two parts aimed at the same engine share its mixer channel; use separate instances for separate sounds/levels. No additional audio mix is inserted.
- PLAY: per-part transpose and low/high MIDI note split, global pad octave, chromatic touch keyboard. Hardware pads and MIDI keys remain live throughout the canvas.
- Leaving or stopping releases this app's notes without clearing notes from other sources. Changing a destination releases the old destination.

The four source routes appear in Patch. Layer enable, split and transpose are session state for now; a dedicated performance preset format, macro mapping/morphing, effects routing controls and arpeggiator integration are not implemented yet.

## Verification

```sh
cargo test --release --lib apps::super_synth::tests -- --nocapture
cargo check --release --example slint_home_live
```

The tests cover simultaneous routed notes, octave transposition, disabling and releasing parts, rerouting while a key is held, and the RGBA canvas dimensions. On-device touch, portrait layout, real audio and full integration still need a native smoke test.
