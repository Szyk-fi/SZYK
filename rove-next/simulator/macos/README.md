# ROVE OS native cartridge lab (macOS)

From the rove-next workspace run:

```sh
bash simulator/macos/run.sh
```

For a clean, independent test run:

```sh
bash simulator/macos/run.sh --isolated
```

This creates a unique temporary root and prints its exact location. Each run has separate starter cartridges, native/Rust build outputs, presets, arrangements, source/export defaults and session checkpoints. The normal preview store is not used or copied. The directory is deliberately retained for inspecting failures and exported artifacts; remove it only after the preview has quit and evidence is no longer needed. File dialogs can still select other files by explicit user choice. This is data-directory isolation, not OS-level security isolation. See [manual acceptance](ACCEPTANCE.md) for the next gate.

Requires Rust stable and Xcode command line tools with macOS SDK. The script builds the trusted Rust runtime in a separate build directory, installs starter packages in ~/Library/Application Support/ROVE Next Preview/cartridges, compiles a native SwiftUI test window and launches it. The original ROVE installation is not touched. Select an installed cartridge, adjust normalized controls, choose a MIDI note and audition. Effects receive a short deterministic tone burst; instruments receive a note for 500 ms; ADSR receives a gate for 500 ms and displays real CV without audible sound. Each preview is a new two-second offline DSP render. The waveform shows 250 min/max bins; audio plays through the OS default output via AVAudioPlayer. Temporary WAV is removed after data is read. INSTALL opens the native file chooser for data-only .roveapp packages. Builtin packages use trusted engines; executable program cartridges use the bounded ROVE-DSP interpreter, not arbitrary native code.

This is a functional native **test utility**, not the production Slint compositor or real-time audio service. Offline controls apply on the next audition; the later sections describe live preview, MIDI, background processing, custom cartridge UI and persistence already implemented. Resize for portrait/landscape layout. OS-level isolation, target performance and exact hardware display pixel mapping remain unverified. System frameworks avoid changes to the current Cargo dependency approval policy. Production Slint/CPAL integration needs a separately reviewed dependency and architecture update. No device or listening test can be inferred from CI compilation.

A Rust integration test checks the actual CLI and WAV; on macOS a separate test type-checks the native source using the installed SDK.

## Live preview mode

LIVE starts a persistent Rust subprocess and AVAudioEngine player. Eight latching pads send held-note snapshots (tap again to release); RELEASE ALL releases all held notes, STOP tears down the stream. Effects receive a gently gated test tone, ADSR receives a binary gate, synth receives polyphonic note events. Controls are applied to the prepared instance on the next pull; prepare-only changes rebuild effect state. The original AUDITION mode remains available. Stream requests and reads occur on a serial worker, not inside a render callback. Audio is scheduled in 1024-frame packets at 48 kHz, with at most three queued and one in flight. UI waveform and meters reflect generated, not necessarily already played, samples. This is a buffered simulator transport, not a measured low-latency service; underflow, actual device latency, physical MIDI and production Slint remain unverified. No new Rust dependency or quality policy change.

## Performance inputs

Select one CoreMIDI input from the device picker, then press LIVE. The source list refreshes once per second; a missing source disconnects and clears MIDI-owned notes. MIDI 1.0 UMP note on/off, velocity-zero note off, CC120 and CC123 are supported. Group/channel ownership is retained in the input layer and merged into one preview channel using maximum velocity per pitch; no MPE, sustain pedal, pitch bend or CC mapping yet. Physical MIDI input is inactive when not live. The computer keyboard uses physical ANSI key positions A W S E D F T G Y H U J K for a chromatic octave from the chosen MIDI base note. Key repeats do not add notes, and key release follows the original pitch even after the base note changes. Keyboard notes clear when focus is lost; RELEASE ALL, STOP and app switch clear all owners. Pads remain latching. CoreMIDI callback messages are generation-checked after source switching. Live transport accepts key:velocity snapshots; a note pressed and released entirely between pulls may be missed, and velocity changes at an already held pitch retrigger rather than implement aftertouch. Device, hot-unplug and end-to-end timing still need manual tests. macOS CI type-checks CoreMIDI and runs independent Swift ownership/parser tests; Rust tests check velocity-dependent output.

## Presets and live analysis

SAVE PRESET and LOAD PRESET use native file dialogs and a separate presets directory next to the cartridge store. User preset files contain exact cartridge ID/release and the complete validated engine state. Save is create-only: choose a different filename instead of overwriting. Load validates all fields before replacing displayed control values; wrong cartridge/release/schema and malformed files are rejected. Opening dialogs stops preview playback to avoid blocking stream scheduling. Restart LIVE to hear the loaded settings. Neither operation modifies the installed package. The live SPECTRUM view shows left-channel single-sided amplitude in dBFS (Hann, 1024 samples, 46.875 Hz bin spacing, excludes DC, log frequency). It is not a calibrated SPL, loudness or PSD measurement. Analysis runs in the Rust preview subprocess and is appended to ROV2 PCM packets; legacy ROV1 requests remain supported. CV cartridges retain their time-domain display. Offline AUDITION remains a waveform-only preview. No actual GUI or listening test is implied by SDK type-checking.

## Four-cartridge rack

OPEN FOUR-CARTRIDGE RACK on the home screen launches a fixed test patch using the four installed starter releases (version 1). Press LIVE or tap a pad. MIDI and keyboard play Reference Poly and gate ADSR; ADSR modulates synth gain, then the audio passes through delay and reverb. Use the module selector to edit controls while all four keep running. Base gain starts at zero so the envelope controls amplitude. Only live-editable controls are exposed; reverb preparation controls remain at their installed defaults. STOP/HOME/RESET intentionally stop the patch. Waveform and spectrum represent the combined output. No arbitrary routing, rack preset UI, or simultaneous independent foreground views yet. This uses the shared persistent preview protocol, not the finished low-latency OS service.

## Configurable arrangements

Save the fixed rack or a loaded arrangement with SAVE ARRANGEMENT; use OPEN SAVED ARRANGEMENT on the home screen. Current live-control values are saved with exact package IDs/releases, instance IDs, graph connections and all prepare-only values. The native view shows the actual route list and a dynamic module picker; switching the picker does not reset DSP. Saving and opening stop playback. Files are create-only and stored separately from cartridge releases. An arrangement can be constructed or edited using the runtime CLI (see specs/arrangement.md). The native view does not yet have graphical cable editing or add/remove controls. Missing or incompatible package releases and graph errors prevent opening. A rack may contain up to 16 modules in this preview, including multiple instances of one cartridge. One held-note snapshot fans out to all instruments and unpatched gate inputs. Runtime events are bounded; oversized snapshots are rejected, not partially applied. Continuous audio still uses buffered preview playback, not the production OS service.

## Graphical arrangement builder

NEW ARRANGEMENT opens an offline draft editor. Choose an exact installed release, add up to 16 modules (duplicates allowed), connect audio, typed CV/gate/trigger ports or supported modulation destinations, choose signed modulation depth or explicit delayed edges, select stereo output, then SAVE & OPEN. The UI rejects incompatible ports, duplicate routes and undelayed cycles; Rust validates the complete graph against actual processors before create-only publication. Removing a draft module clears its incident connections, and draft IDs are remapped to persistent file IDs on save. Invalid saves retain the draft. Existing saved arrangements can be opened and their live parameters edited/saved as a new file, but topology editing of an existing file is still CLI-only. Editing is offline, not hot-patching. The builder is a picker-based graphical routing interface, not yet a drag-and-drop cable canvas or production Slint UI.

## Cartridge-defined pages and actions

ADSR Performance is a V2 starter cartridge. Select it from the home screen and use the bottom page strip to switch Onset/Tail without interrupting playback. Pluck, Swell and Longer Tail are package-defined bounded control actions, executed by the Rust host off the UI/audio scheduling thread. The UI applies only validated returned changes on the next live pull; results are discarded if the user switches applications, stops playback or changes controls during evaluation. V1 cartridges retain generated controls. This first renderer integration applies to single-cartridge preview; arrangement module views still use generic controls. No arbitrary native code, sandbox process ABI, custom shaders or production Slint rendering is added by V2.

## Persistent session / mixer

Open PERSISTENT SESSION / MIXER to launch multiple independent instances and hear the direct stereo mix. Focus/home does not suspend engines. The panel exposes A4 note on/off, normalized encoder increments, per-instance fader/mute/solo, suspend/resume/close, orientation contract and whole-session checkpoint save/load. Restart the host before loading an existing checkpoint. The trusted operator pipe pulls eight 128-frame stereo blocks per 1024-frame AVAudioPlayer buffer, at most three queued, with one request in flight. UI/IPC is not a real-time device callback, and audible latency/GUI operation require manual verification. The panel is an initial preview, not production Slint or legacy Mixer parity. CV instruments and effects need appropriate routing through the separate arrangement host.

## Native window startup

The launcher now builds a development `.app` bundle and opens it through Launch Services with a separate instance. An explicit AppKit window hosts the existing SwiftUI root; the Dock icon is generated using AppKit. Startup stages are logged to the printed `startup.log` path. The launcher waits for the application to quit. Native Swift uses `-Onone` for faster debug builds; Rust remains optimized. Actual window visibility and playback require manual confirmation. A shared native executable cache in ~/Library/Caches/ROVE Next Preview/native is keyed by source content, compiler, SDK and architecture. Each lab receives its own copy of the binary. Cartridge data and Rust build outputs remain independent. Cache entries are not automatically pruned.

## Session recovery

SAVE RECOVERY writes a separate rolling snapshot without replacing named sessions. Enable Automatic recovery to coalesce changes while the session is running. RESTORE RECOVERY starts a fresh host (confirm if replacing a live session), restores settings and leaves notes released. An unresponsive host request stops preview audio after five seconds and offers explicit restart/recovery. Automatic recovery is off by default and resets on restart. The preview is not a real-time crash supervisor; see specs/host-recovery.md.

## Mobile session shell

Inside PERSISTENT SESSION / MIXER, the bottom strip opens Home (installed releases/search), Apps (open/suspend/resume/close), Controls (eight-slot encoder banks and cartridge actions), Mixer, and Session (orientation and checkpoints). Returning Home clears focus only; background instances continue. Controls has a separate bottom page strip, with a 4-column landscape or 2-column portrait grid driven by the runtime orientation. Header reports running/open counts and static interpreted DSP instruction usage, not CPU utilization. Exit Lab stops the host. This is the Mac preview slice; hardware encoder input and production Slint/GPU remain separate.

Focused Controls now renders cartridge-authored vector, bitmap, reactive and animated artwork in the persistent session. The Rust host supplies exact-release artwork and all normalized parameters; meters explicitly use the protected master mix. The animation clock follows generated PCM, not playback timestamps. Existing isolated audition artwork remains unchanged. This is native Canvas rendering, not the production GPU compositor.

## Shared performance

PLAY is a separate bottom surface with 16 latching pads (MIDI notes 60–75), selectable CoreMIDI input, explicit per-instrument routing and Release All. Pads and MIDI share the existing source ownership model; disconnect/overflow releases MIDI ownership without cancelling pads. Complete snapshots are coalesced while a request is outstanding and applied when audio is buffered; short transients can be lost and latency is not measured. Routes are independent of focus and never saved in session checkpoints. This does not connect the direct mixer to the routed Arrangement graph, implement hardware pad/encoder input, or provide sample-accurate MIDI.

## Persistent stereo patch bay

PATCH connects existing audio cartridges to effects without reconstructing the session. Use the source and destination selectors; the runtime validates ports and rejects cycles. Sends are pre-fader, so lower the direct source mixer level for wet-only processing. Connections persist in named and rolling session checkpoints. Closing an instance removes its edges; suspending retains them. CV and modulation still use Arrangement. Graph edits are block-boundary preview edits, not de-clicked hardware graph swaps.

The PATCH surface also exposes CV source/parameter selectors, bipolar depth, manual signal gate on/off, and modulation removal. Modulation uses the last rendered block's CV sample; the stored base parameter is not overwritten. v3 checkpoints store routes, not held gates or envelope phase. Full sample-rate cross-domain routing remains in Arrangement.

## Selectable Super Synth layers

Open SUPER SYNTH / SELECTABLE LAYERS from Home. Choose one to three
entries from the 24-engine catalog, including duplicates. The runtime
builds a fresh independent workspace with a shared Texture → Morph →
Spectral chain and master control. Layer 1 is subscribed to performance
notes by default; enable additional layers on their own bottom pages.
Controls use the existing ROV1/ROV2 buffered stream and the ordinary
host's validation and output protection. Changing pages preserves DSP
state. Changing the engine selection creates a new workspace rather
than hot-swapping voices. The original fixed Super Synth (with its
macros and envelope) remains available and unchanged. Dynamic layer
configuration is not yet a persistent project format.

The same preview bridge exposes super slots, super plaits-describe STORE
SLOTS and super plaits-stream STORE SLOTS, where SLOTS is a comma-separated
list of one to three zero-based catalog indices. The native picker uses
these exact runtime identities. Full Rust tests, macOS SDK typechecking,
manual playback and UI acceptance remain pending.


## Hierarchical library navigation

The native preview uses a shared LibraryIndex and LibraryBrowser for
installed cartridges, Super Synth engine selection, App Maker engine
and action-control selection, Arrangement cartridge and destination
selection, and persistent-session CV, hand modulation and expansion
gate destinations. The browsing hierarchy is display-only:
engine family/category, exact installed release or active instance,
parameter group and individual control. Search spans all choices
available to that particular selector, including paths and stable IDs.

Compatibility filtering is still supplied by each existing caller.
The browser never creates a route or changes a selection until the
user chooses a leaf. Unknown engines and controls remain selectable
through Other/Unclassified or Other controls. Instance IDs, package
release keys, control IDs, existing routes and saved projects are
unchanged. No Rust runtime protocol or cartridge format change.

The initial catalog classification is a shared Swift lookup and the
parameter grouping is based on control-ID tokens. This is a migration
stage, not an authoritative engine-authored semantic catalog. Future
production navigation should consume explicit engine category, tags,
parameter group, display order and compatibility metadata from the
shared runtime catalog. Favorites, recents and encoder/D-pad navigation
should use the same stable identities. Keep search available at every
level, and avoid requiring users to browse the upstream library name.

LibraryIndexTests exercises 240 distinct endpoints, repeated labels,
version-pinned release IDs, global search, category traversal and unknown
fallbacks. The macOS qualification suite includes the test and the
SwiftUI source files. Production Slint navigation, actual macOS UI
behavior and full harness qualification are still pending.


### Inspect before loading

Cartridge choices open a read-only preview sheet with icon, description,
category and exact release/engine information. Arrangement choices also
show available audio and signal ports and the modulation-target count.
Back dismisses without launching; Load or Select revalidates the exact
choice before calling the existing handler. Parameter selections remain
direct. The preview is catalog metadata, not a running processor, audio
audition or screenshot of the cartridge UI.

Favorites and recent confirmed selections use durable release/schema
keys and a bounded JSON file beside the cartridge store, so isolated labs
retain separate history. Active instance endpoint IDs are intentionally
excluded from persistent history. Missing releases remain unavailable
rather than silently resolving to another version. Favorites cap at 256,
recents at 32. Persistence is best-effort; metadata and UI tests still
require exact-revision macOS qualification. Future work: render the
actual cartridge artwork, sandbox audio audition, explicit engine-authored
metadata and hardware navigation.


### Rich cartridge preview and independent audition

For installed cartridge releases, the confirmation sheet now requests
the existing preview describe and ui protocols using a private copy of
the exact versioned package. The existing artwork parser and canvas
render its actual factory artwork, when present, with normalized
factory controls. The first page shows up to eight control indicators
and the sheet lists the remaining page names and control count.
This is a read-only miniature, not a screenshot or interactive editor.

Audition is opt-in. A selectable note triggers the existing deterministic
two-second preview render in a fresh trusted worker. The worker stages
bounded copies of lab WAV media and the selected immutable release, uses
a private HOME/TMPDIR and limits its runtime and protocol output. The
original store and active session pipe are not passed to the subprocess.
The sheet displays the resulting waveform and protected peak/RMS metrics;
signal-only cartridges display a control trace without playback. Audio
uses a separate low-volume AVAudioPlayer, stopped on dismissal or load.
Closing the sheet discards pending worker results; an already-running
detached worker may finish privately within its timeout. This is process
and data isolation for trusted runtime code, not an OS security sandbox.
No package is installed, routed or loaded by an inspect/audition action.
Missing artwork or unsupported inspection leaves catalog information
available; errors are displayed rather than fabricated.

LibraryPreviewTests adds exact-release validation, malformed descriptor
and waveform rejection, and a mock worker fixture that deliberately
changes its staged package and verifies that the installed source stays
unchanged. The native qualification test builds these Foundation files
and runs the regressions on macOS. Full exact-revision compilation and
interactive playback verification are still pending. CPU measurements and
per-cartridge resource estimates are not yet shown by this sheet.


### Resource inspection and saved sound library

The versioned preview resources command reports existing runtime resource
reservations and validated capabilities without creating a live processor.
The sheet cross-checks these against the descriptor and artwork/action
layout. Accounted RAM includes known state, interpreter storage and selected
native buffers; unknown allocations remain unaccounted. Neither native
storage nor interpreter instruction counts represent measured CPU usage.

Load Preset now opens the shared category/search browser for saved sounds
in the lab's preset directory. Subfolders define groups; discovery checks
the exact cartridge ID and release in a bounded header read, skips symbolic
links, and limits the scan to 4096 entries, four levels and 1024 choices.
The existing full runtime preset decoder remains authoritative. Opening
the browser or cancelling does not stop audio. Only a successfully validated
load stops playback and applies the complete candidate control state.
The original file-picker path remains available for external presets.
Preset paths are not persisted to cartridge history.

Native regression sources cover resource row validation, exact release
matching, folder grouping and link rejection. A Rust integration test
checks the resource command against the runtime's existing accounting.
Full macOS and Rust qualification remains pending. Semantic sound tags,
preset audition, complete target resource accounting and measured CPU
profiling remain open.


### Saved sound audition and snapshot confirmation

The compatible-preset browser now attaches a transient exact-release
identity and user-selected file URL to each choice. Opening its preview
captures a bounded regular-file snapshot (maximum 64 KiB, no symbolic
links). The private worker copies the snapshot and validates it using
the existing full runtime preset decoder, then displays its saved
normalized control values with the cartridge's artwork and resources.

Audition renders the saved controls rather than factory defaults.
A fresh worker validates its own snapshot copy and passes the emitted
normalized f32 values to the existing deterministic render command.
The same protected audio/CV preview, note selector and independent
player are used. No new runtime command or dependency is required.
Back discards the snapshot, and audition does not stop the active patch.
Confirmation checks whether the selected file changed; on a mismatch
it requires reopening the preview. The confirmed snapshot itself is
then copied into a private temporary directory and passed to the existing
validated preset loader, so a later source-file change cannot substitute
different bytes. Playback stops only after successful full validation.
External presets loaded through the explicit file picker retain the
existing direct validation path.

Native fixture regressions verify the normalized saved control reaches
the render command, 250 waveform points are returned, original preset
and cartridge bytes survive deliberate staged-copy mutations, and linked
preset files are rejected. A local Linux Swift smoke test of the worker
logic with stand-in layout/process helpers passed. It is not a full
exact-revision native suite, real DSP render or macOS playback test.
Full Rust and macOS qualification remains open.

### User-authored saved sound tags

An optional sibling `Warm.rovepreset.tags.json` associates searchable
descriptors with `Warm.rovepreset`, for example:

```json
{"version":1,"id":"rove_test","release":"2","tags":["Ambient","Dark","Bass"]}
```

Discovery accepts regular non-linked sidecars of at most 4096 bytes,
with exact cartridge ID and release, up to 12 nonempty tags of at most
64 UTF-8 bytes each, no control characters, and case/diacritic-insensitive
deduplication. Malformed or missing metadata is ignored without hiding
the preset. Tags appear in the existing browser row and preview facts;
global search matches tag text along with existing folder/name metadata.
Tags are display-only and never change preset bytes, routing, audition
or the validated load path. Move a sidecar together with its preset.
The initial format is manually authored; automatic sound classification,
tag editing and dedicated tag facets are not implemented.

LibraryIndexTests now includes discovery/search and malformed metadata
regressions. A standalone Linux Swift smoke executable using the new tag
reader passed 11 parser checks; the complete exact-revision macOS
suite and Rust harness still require qualification.
