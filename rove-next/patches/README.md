# Voice patches: apps built from shared DSP blocks

A voice patch is an instrument assembled from the shared block library in
`crates/rove-audio/src/voice_patch/blocks.rs`, which wraps `rove-dsp`
modules unchanged. Apps reuse those blocks instead of each compiling its own
engine, and any new block added to the library can be used by every patch.

A patch is plain text, validated on the control thread by
`rove_audio::voice_patch::Spec::decode` (format in `spec.rs`). A cartridge
carries it in its `dsp` section with engine `voice_patch` and `mode program`,
like `cartridges/rove_analog_blocks-1.roveapp`. The patch names up to eight
macros; the descriptor's slots `m0`..`m7` take those names on screen, and
the cartridge UI shows exactly the slots the patch wires.

Tools (`cargo run -p rove-runtime -- patch ...`):

```sh
cargo run -p rove-runtime -- patch blocks
cargo run -p rove-runtime -- patch check patches/classic_sub.patch
cargo run -p rove-runtime -- patch audition patches/classic_sub.patch /tmp/classic_sub.wav
cargo run -p rove-runtime -- patch cartridge patches/classic_sub.patch classic_sub "Classic Sub" ice 0=0.45 1=0.35 2=0.6 3=0.15
```

- `blocks` prints the block library as JSON, for prompts and generators.
- `check` plays a chord for a second, releases it, and fails if the patch is
  silent, produces non-finite samples or its voices never end.
- `audition` does the same and writes a WAV.
- `cartridge` prints a cartridge validated exactly as an install would.

## Making patches automatically

`tools/patch_maker.py` makes a checked patch and its cartridge in one go.
Without Ollama it fills a random patch from templates (the brief nudges it:
"pad" gives slow envelopes, "pluck" short ones). With `--ollama` the local
model writes the patch as JSON constrained by a schema built from `patch
blocks`; a failed check is fed back to it twice before falling back to
random, so one press always gives a working instrument.

```sh
python3 tools/patch_maker.py --id night_pad --title "Night Pad" --brief "slow dark pad" --ollama --out cartridges/made
```

Tests: `ROVE_RUNTIME=target/debug/rove-runtime python3 -m unittest tools/test_patch_maker.py`
(a fake Ollama checks the retry and fallback paths).

## Contract

- Blocks are native Rust from `rove-dsp`; a patch cannot run code, touch
  files or reach the network. It only names blocks, settings and wires.
- Limits: 8 voices, 32 blocks, 8 macros, 8 KiB of text. A loop must pass
  through a `z1` block (one-sample delay); any other cycle is refused.
- Every voice owns its blocks, created at prepare. Notes, controls and
  rendering do not allocate (`tests/voice_patch.rs`).
- Voice handling matches the compiled Plaits adapter: retrigger on the same
  key, first free voice, 5 ms control ramps, modulation offsets.

## Evidence

`rove_analog.patch` wires the Plaits virtual-analog block, an ADSR and the
level math of the compiled ROVE Analog engine. Over a script of chords,
retriggers, voice stealing, a control move, modulation and releases it
renders the same samples as `plaits_va::Instrument` bit for bit
(`crates/rove-audio/tests/voice_patch.rs`).

## Examples

- `rove_analog.patch`: ROVE Analog, bit-identical to the compiled engine.
- `classic_sub.patch`: two detuned PolyBLEP oscillators into the Daisy
  ladder with its own filter envelope.
- `feedback_va.patch`: the Plaits VA pair with its output fed back into its
  timbre through `z1`, plus an LFO.

## Block library

Pitch inputs (`note`, `cutoff`) are MIDI semitones; add and scale them with
`add` and `mul`. Frequencies come from stmlib's pitch table.

| Block | Wraps | Inputs | Outputs | Settings |
| --- | --- | --- | --- | --- |
| `plaits.va` | plaits::virtual_analog | note, harmonics, timbre, morph | main, aux | |
| `osc` | oscillator (PolyBLEP) | note, width | out | wave 0 saw, 1 pulse, 2 triangle |
| `ladder` | daisy_ladder | in, cutoff, resonance | out | mode 0-5 (low24, low12, band24, band12, high24, high12), drive |
| `adsr` | envelope::Adsr | gate | env | attack, decay, release (ms), sustain |
| `lfo` | lfo | rate (Hz) | out | shape 0 tri, 1 saw, 2 square, 3 S&H; seed |
| `noise` | stmlib::Random | | out | seed |
| `z1` | one-sample delay | in | out | |
| `mul` | | a, b | out | |
| `add` | | a, b | out | |

Next: the other Plaits models, an SVF, the Daisy and Soundpipe modules, and
blocks Max adds to `rove-dsp`.
