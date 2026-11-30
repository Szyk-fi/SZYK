# The attic

Apps taken off the device (Nov 2026) but kept so they can come back.
`attic/apps/<id>/` is each app's manifest folder, exactly as it sat in
`apps/`; `attic/src/apps/<id>.rs` is its source where nothing else on the
device shared it. A few shelved apps' sources stay in `src/apps` because
other code uses them (`hum` for Mouth Drums, `voltage`, `skins`
for the Push 2 layer, `synth`, `teletype` and
`kria` for the note-bus and grid contract tests in `registry.rs`,
`retro` for `app.rs`); only their manifests moved. Prism, Rainmaker and
Sample Drum were deleted outright on 2026-11-30 (source, manifests,
icons); they come back from git history. `src/apps/sample_drum_stretch.rs`
stays: Chop `#[path]`-includes it.

To bring an app back: `git mv attic/apps/<id> apps/<id>` and, if it is
there, `git mv attic/src/apps/<id>.rs src/apps/<id>.rs`. build.rs finds it
on the next build; nothing central to edit. The kids apps also want
`all_kids_worlds_reach_slint` back in `kids_kit.rs` (git history, commit
"Shelve the apps that did not get the overhaul").

`attic/examples/` holds the 27 single-app prototypes that came before the shell (12 `slint_*_live.rs`, 15 `slint_*_poc.rs`; moved here from `examples/` on 2026-11-13, plain move, nothing referenced them) and the live prototypes of shelved apps (`slint_madness_live.rs`, `slint_sequencer_live.rs`): they `#[path]`-include the app's source, which is in `attic/src/apps/`, so they no longer build from `examples/`. To bring one back, move the app (above) and the example back together.
