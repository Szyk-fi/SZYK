# ROVE performance surfaces — feature parity release gate

Decision (2026-12-10): reduce visible clutter, not capability. DJ, PSYCHE and
LIQUID LIGHT must retain their original scope. The native Slint viewer is the
device UI; preserved browser code is a migration reference, not a substitute
for a native implementation. This ledger is a minimum scope, not an exhaustive
inventory of the legacy source.

## Interaction contract

- Keep the decks / live preview, transport and primary performance gestures
  accessible while changing banks; no nested settings screens for playing.
- Use the existing shared PerformanceRail for direct tap/drag bank selection.
  Only the lower controls change; selecting a bank must not reset engine,
  playback, automation, routes, cue points, presets or parameter values.
- Portrait and landscape must expose identical capabilities. Reflow controls,
  don't remove them. Verify on the actual ROVE logical viewport and touch panel.
- Map physical pads/encoders and any attached DJ controls to the same native
  actions. Do not remove existing mappings while adding touch controls.
- Preserve old preset/session formats and source assets until equivalent
  native functionality and migration have been demonstrated.
- Do not display a nonfunctional control or mark a feature complete merely
  because its legacy source, mock-up or UI exists.

## DJ

Source baseline: apps/dj/README.md, ROVE_DJ.html, dj_core.js, dj_performance.js,
src/apps/dj.rs, examples/slint_common/dj_panel.slint.

| Feature | Native source status | Intended access |
| --- | --- | --- |
| Four PCM decks, A/B and C/D pairs, all four playable | Present | Persistent deck surface |
| Waveform seek, transport, 8 cues/deck, manual loop points | Present | Persistent deck surface |
| Gain, master, crossfader, playback rate, 3-band EQ | Present | Mix + persistent crossfader |
| Equal-power, linear, cut, 10-point custom curve | Present | Curve |
| Manual BPM/grid, one-shot rate/phase matching | Present | Beat |
| Beat loops, beat jump, reverse PCM | Present | Loop |
| Local library, scan, load, page | Present | Library |
| Automatic BPM, beat grid and phrase analysis; sustained sync | Port required | Beat |
| Pitch-preserving time stretch / key lock | Port required | Beat / Mix |
| Audio DNA spectral waveform and musical metadata | Port required | Persistent deck surface / Library |
| Imported stems and independent stem mix | Port required | Stems |
| Sampler and remix sequencer | Port required | Remix |
| Performance capture, recording, arrangement | Port required | Record |
| Scratch/platter engine and external hardware integration | Port required | Persistent deck surface / Scratch |
| Video playback/compositing | Port required | Visual |
| Session persistence, management and media relinking | Port required | Session |

The proposed new banks extend the rail rather than open separate full-screen
menus; names may change during implementation. Do not expose unfinished banks
as if they work. Manual tempo must remain available when analysis is unreliable.

## PSYCHE

Source baseline: apps/psyche/README.md and retained workstation/laboratory
assets, src/apps/psyche.rs, src/apps/psyche/native.rs,
examples/slint_common/psyche_panel.slint.

| Feature | Native source status | Intended access |
| --- | --- | --- |
| Persistent animated preview and touch focal point | Present | Live canvas |
| Motion, scale, detail, temporal memory, color, audio depth | Present | Play |
| Rotation, warp, contrast, exposure, trail zoom, symmetry | Present | Optics |
| Sixteen procedural visual studies, four palettes | Present; not exact legacy engine ports | Engine |
| Three independent signal/target/depth routes; DJ audio bus | Present | Audio |
| 100 legacy visual engines, 12 GPU primitives, 39 CPU generators (151 total) | Full parity required | Engine / Synthesis |
| 72 rack presets and 47 modular factory graphs (119 total) | Full parity required | Presets |
| Modular synthesis and editable signal graph | Port required | Patch |
| Video input, layers and compositing | Port required | Layers |
| Genetic synthesis, breeding and simulation | Port required | Lab |
| Persistent world memory and snapshots | Port required | Memory |
| Shared transport, four 64-step parameter-lock lanes and performance automation | Port required | Motion / Arrange |
| Harmonic analysis, chroma, pitch, chord and harmonic modulation | Port required | Audio / Harmony |
| Visual arrangement and output | Port required | Arrange / Output |

Preserve the exact originals as reference; similar-looking CPU studies do not
count as shader parity. Keep the live canvas visible when selecting engines,
patching or editing performance automation.

## LIQUID LIGHT

Source baseline: tools/liquid-light, src/apps/liquid_light.rs,
examples/slint_common/liquid_panel.slint; native full-depth navigation commit
2145232a7879480faf214098f29a40e55ffe2b17.

- Native source has seven live banks (Play, Shape, Colour, Glass, Audio, Lab,
  Mix) and nine detail banks (Project, Dyes, Pipette, Texture, Lens, Layer B,
  Material, Flow, Stretch). Prior source audit accounted for 107 native rows.
- Preserve the original real projector, shader/solver, 24 dyes, projection
  touch tools, material physics, independent layer and audio controls,
  film/optical effects and physical actions.
- Full studio parity must also account for the original 13 material recipes,
  custom RGB, seven film treatments, virtual lab, gesture and audio modulation,
  video transmission/mask/additive modes, checkpoints, replay, assignable CV,
  shared visual/audio routing, curated compositions and 60-FPS/4K export.
  Source presence is not verification of the full native workflow.

## Definition of done for each feature

1. Locate and inventory its original implementation and state schema.
2. Connect real native engine/action; check that old behavior still works.
3. Expose it on the live canvas, persistent control or shallow performance bank.
4. Test parameter ranges, state retention across banks and orientation changes,
   legacy data migration, and applicable physical actions.
5. Run native Rust regression tests and Slint build, then validate actual
   screen geometry, touch interaction, audio/render latency and hardware.
6. Record evidence and update this ledger. Until then use explicit status:
   present in source / tested native / tested on device / port required.

Start from current main, preserve unrelated work, and merge/push completed
revisions without force. This ledger is a scope and release gate only:
no implementation, compilation or hardware test is claimed by this commit.
