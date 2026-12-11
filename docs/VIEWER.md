# The second viewer (4K)

The ROVE's SoC can drive a 4K display or projector besides the built-in
1080p panel. The built-in panel stays the control surface; the viewer shows
the work (clips, waveforms, visualisers, Liquid Light) on a wall or monitor.

- Panel: `display::PANEL_*` = 1920x1080. Apps still draw a 640x360 canvas,
  exactly 3x (no bars, no change to any app).
- Viewer: `viewer::WIDTH/HEIGHT` = 1920x1080 logical canvas, 2x to the
  3840x2160 output (`ViewerFrame::output_buffer`).
- Every app works on the viewer already: `App::viewer_draw` defaults to
  `false`, and the viewer then mirrors the app's normal screen
  (`ViewerFrame::mirror`).
- `ViewerMode`: `Off`, `Follow` (app design, else mirror), `Mirror`.

## Adding a full-screen design for an app

Put it in `src/viewer_designs/<app_id>.rs` and implement
`App::viewer_draw` for the app by calling that module. Draw on the 1920x1080
canvas, keep per-frame work allocation-free, and never block: the viewer is
drawn on the UI thread. Register the id in `viewer_designs::DESIGNED` so the
launcher can mark apps that have one. Done so far: Liquid Light (full-screen projection, `viewer_designs/liquid_light.rs`, reads
`apps::liquid_light::latest_frame()`). Planned next: DJ (decks and waveforms), Studio (clip grid),
Synth (scope and modulation map).
