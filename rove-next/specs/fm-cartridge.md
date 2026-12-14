# FM Six cartridge, revision 1

ROVE FM Six exposes the scalar six-operator MSFA engine through the trusted
registry, standard cartridge UI, persistent host, MIDI note bus, mixer and
gain CV modulation. The engine is compiled into the runtime once; authored
packages are immutable data, not dynamically loaded executable code.

## Parameters and behavior

- 147 controls: gain, factory selection, 126 operator parameters, 19 global
  parameters. Operator pages are labelled 6 through 1 (packed DX7 order).
- Factory indices 0 through 7 select Glass Keys, Deep Core, Velvet Pad,
  Alloy Bell, Sine Stack, Ion Lead, Pluck Wire and Orbital.
- Every patch field uses -1 to inherit the current factory value. Other
  finite values round to the nearest original integer. Algorithm is raw
  0 through 31 and transpose is raw 0 through 48 (24 = no transpose).
- Overrides remain when the factory changes. Individual control updates
  affect future notes only, preserving existing voices and release tails.
  The generic cartridge action API rebuilds the instance, so named factory
  buttons restart its DSP. Gain is smoothed and accepts normalized CV.
- The scalar pool supports 16 voices per instance, not 16 per MIDI channel.
  Its 64-frame cache gives note events up to 63 samples of control latency.
- Sessions and presets preserve selected factory and all overrides, not
  active notes, oscillators or envelope tails.

## Import and deployment

From the workspace:

```sh
cargo run --locked -p rove-runtime -- fm cartridge INPUT.syx 0 my_fm OUTPUT.roveapp
cargo run --locked -p rove-runtime -- author test OUTPUT.roveapp
```

Import reads a validated single voice or bulk bank index, carries all 145
numeric parameters as normalized author defaults, and publishes only after
the existing isolated audition checks succeed. The imported printable patch
name becomes the cartridge title; raw name bytes are not retained in the
runtime state. Existing SysEx inspection/extract/edit tools still preserve
the original format. No external files or native code are required at
cartridge launch. The output is create-only.

The bundled `cartridges/fm_six.roveapp` is discovered by the existing simulator
launcher and `app-maker/examples/fm_six.rovesrc` is its editable source.
Both use the standard bottom-page UI, not a bespoke algorithm diagram.
The contract tests cover import, state isolation, round-trip, host audio,
recovery and allocation-free patch updates; hardware timing, listening,
native graphical interaction, per-voice continuous editing, MIDI pitch
bend host routing and exact original DX7 calibration remain unverified.
