# Native stage 4 — PRESETS
Eight user slots store version-1 JSON under saves/psyche/presets (separate
directory per app copy). Four new factory scenes, not legacy preset ports.
Save captures both generators, optics, touch center, named audio source,
all three audio routes, scalar nodes, macros, layer controls, image nodes
and graph output. Recall validates version, bounds and node ordering
before changing live state; missing sources are disconnected and reported.
Transport, orientation and selected bank are retained; feedback buffers
and phase reset on recall. Occupied slots require a second SAVE tap.
Slot selection never recalls automatically. K1 selects user slot and K2
factory scene; explicit touch save/recall. JSON writes use a synced temporary
file and rename on the Linux/macOS target. No GPU or legacy migration yet.
Native build and regression tests not executed here.

# Native modular stage 3 — GRAPH
Four ordered RGB processor slots with independently selectable A/B input
and final output. Sources: primary generator, raw B (black when Layer B
is disabled), original layer composite, previous completed graph frame,
and earlier processor slots. Pass, invert, luminance, threshold, mix,
screen, multiply, luma mask, cross blur and horizontal luminance
displacement operate on actual pixels. Modulate each amount with five audio
features, eight macros or four scalar node outputs. The original LAYERS
bank is unchanged; GRAPH starts bypassed. Explicit previous-frame routing
permits delayed feedback without a same-frame cycle. All graph parameters
survive bank changes. K1/K2 select/edit amount and modulation depth.
Fixed four ordered slots, not free-positioned cables or an unlimited
graph. Full legacy modules/presets, GPU execution, video, persistence
and automation remain outstanding. Native compile/tests not run here.

# Native modular stage 2 — LAYERS
Two independently rendered procedural generators, five pixel blend
operations (Mix, Screen, Add, Multiply, Difference), opacity, one-frame
delayed composite feedback (Echo), and direct Bass-to-opacity modulation.
Layer B has its own engine, palette, motion, scale, detail and color.
Enable the layer explicitly; disabled returns the primary image unchanged.
The seven existing scalar/optical/graph controls and previous banks are
preserved; K1/K2 select/edit the seven layer faders. The preview stays
visible. Clear Trail resets the second generator phase and both composite
buffers; it does not reset user parameters. HOLD does not advance the
composite history. The second CPU renderer doubles generator work when
enabled; actual RK3588 timing is unmeasured.

This is a fixed two-generator image topology, not a freely wired image
graph. Full native module/preset migration, patch persistence, arbitrary
image routing, video, GPU acceleration and sequencing are still pending.
Rust/Slint build and tests added but not executed in this environment.

# Native modular stage 1 — PATCH and MACROS

The native Slint preview stays visible while editing a bounded four-node
scalar modulation graph. Each node reads Bass/Mid/High/Energy/Hit, a 1 Hz
LFO, eight user macros or any earlier node. Pass, multiply, add, invert
and subtract are real operations; depth scales the result. Select NONE
to use a node only as an intermediate or route its output to Motion,
Scale, Detail, Memory or Color. Outputs sum with the existing three
audio routes before clamping. The patch starts bypassed; enable PATCH ON.
Switching banks preserves patch state. K1 selects node or macro; K2 edits
depth or macro value. No global audio changes. Clear resets only the
selected node, not other nodes or the existing visual engine.

This is a scalar modulation foundation, not a full image/synthesis graph:
free-positioned node cables, image generators/filters/mixers, feedback,
patch file compatibility, persistence, full 151-module/119-preset parity,
sequencer, CV/MIDI and arbitrary hardware macros remain outstanding.
Native build and tests have not run in this remote environment.

# PSYCHE — native performance banks

The normal ROVE launcher opens the native Slint surface. The live preview
stays visible and interactive above the bottom horizontal bank selector.
Drag/tap PLAY, OPTICS, AUDIO or ENGINE to change the lower controls without
opening a menu or replacing the picture. The design follows the shared
Beads slide concept and Liquid Light's absolute-touch faders.

- PLAY: motion, scale, detail, temporal memory, color and audio amount.
- OPTICS: rotation, coordinate warp, contrast, exposure, feedback zoom and
  angular symmetry. These change the actual rendered image.
- AUDIO: three independent route slots; each retains its signal,
  destination and depth. Select Bass/Mid/High/Energy/Hit and the target
  parameter, then set the amount. All active routes sum before clamping.
  The preview and source meter remain visible. Tap DJ to choose the
  native DJ bus, or choose another existing source with the arrows.
- ENGINE: drag the engine slider or tap Previous/Next; choose a palette.
  Sixteen CPU-native studies: Filament, Interference, Moiré, Kaleidoscope,
  Contours, Woven, Optical Rings, Crystal, Newton, Apollonian-style
  recursive inversion, Quasicrystal, Cymatic standing-wave study,
  Vortex, Radiolaria, Domain Color and Diffraction study. These are
  bounded procedural renderers, not exact ports of every earlier shader.

Touch the preview to move the focal point. TALL/WIDE keeps the same
interaction pattern. K1/K2 edit the active Play/Optics fader bank;
touch selects the other route/engine controls. Pads 1–8 select the
first eight engines. The browser assets remain untouched as migration
reference, not the normal device interface.

Native parity is incomplete: the original 151 engines/modules and
119 presets, modular graph, video processing, simulation/breeding,
world memory, performance automation and harmony still need full native
migration. The six additional optical controls and three routes are
implemented; no placeholder controls advertise the outstanding functions.
Source integration checks passed; Rust/Slint build, regression tests,
touch, audio and actual frame rate remain unverified here.

## Previous native and browser reference notes

# PSYCHE / native performance surface

Open Utilities > PSYCHE in the latest Slint viewer. The normal launcher
does not start a browser. This is the first native performance revision;
the earlier workstation and laboratory remain preserved below.

## Play directly

The picture stays visible. Touch or drag it to move the focal point.
Choose one of eight native visual studies using the engine keys:
Filament, Interference, Moiré, Kaleidoscope, Contours, Woven, Optical Rings,
Crystal. These are native CPU procedural algorithms, not complete ports
of the similarly named browser shaders. Choose Patina, Silver, Acid or
Ember with one tap. HOLD freezes animation between direct edits; RESET
restores the selected engine's starting controls. TALL/WIDE switches the
same control surface. Screen-only RK3588 simulator requests 540×960 or
960×540 logical viewport; the full enclosure rearranges the panel only.
Physical OS/display rotation is not implemented.

The bottom absolute-touch sliders use the Liquid Light convention:
Motion, Scale, Detail, Memory, Color, Audio. No scrolling or submenus.
The white mark on the routed parameter shows its effective value.
K1 selects a slider and K2 adjusts it. Pads 1–8 select engines, 9–12
palettes, 13 DJ source, 14 hold, 15 reset, 16 next source.

## Make the picture respond to music

1. Play a track in the native DJ app or a different ROVE instrument.
   Pin that app if stop-on-leave would stop its playback.
2. Open PSYCHE. Tap DJ, or choose another audio bus with the source arrows.
3. Choose BASS, MID, HIGH, ENERGY or HIT (positive RMS change estimate).
4. Select the destination (Motion, Scale, Detail, Memory, Color).
5. Drag the AUDIO fader up. The selected signal meter and effective
   target marker show the response. Lower the destination base if it
   is already at maximum.

Silence leaves the base parameter unchanged. A source may be declared
before its app is constructed; NO BUFFER means no published samples.
Audio reads use the existing non-consuming AudioBus peek and try_lock.
They never mute or consume the source or start its transport. Existing
bus snapshots lack timestamps, so stale buffers cannot reliably be
distinguished from a playing source. Analysis assumes nominal 48 kHz,
and HIT is a coarse transient envelope, not beat classification.
One direct audio route is supported in this native revision.

## Implementation and verification

The CPU renderer produces actual 256×144 or 144×256 RGB frames with
temporal feedback, transferred as a Slint image. Updates target about
25 Hz, not a measured frame-rate guarantee. Rendering and analysis
currently execute on the UI thread, not the audio callback. No new
GPU shader, video import, 4K output or native node graph is claimed.
Native build and frame rate on RK3588 have not been tested.

Rust regression tests cover distinct nonempty frames for all eight
modes, audio-driven geometry changes, silence, portrait size, touch
and actual published DJ test samples. The native toolchain was absent
in the integration environment, so these tests were added but not run.
Run in the checkout:

```sh
cargo test --release --lib apps::psyche::
cargo check --release --example slint_home_live
cargo run --release --example slint_home_live -- --view pixel-perfect
```

All prior HTML/JS sources and bridge tests are retained. The explicit
legacy desktop diagnostics (commands 80/81/82 in the app) are not
exposed on the native panel, and are not the device workflow. The full
151 browser modules, 119 factory patches, modular graph, video layers,
genetic breeding, world snapshots, performance locks and harmonic
sources still require native porting. No feature is represented by a
nonfunctional button. The previous documentation below is retained for
the browser reference only, not current launcher instructions.

---

# PSYCHE / SYNESTHESIA (desktop companion)

PSYCHE is installed as a utility in the simulator. The original HTML builds are
bundled byte-for-byte, with 100 visual engines, 12 GPU synthesis primitives,
39 CPU generators, 72 rack presets and 47 modular factory graphs. The browser
companion is experimental; it is not the eventual native renderer.

## Run

From the repository root:

```sh
cargo run --release --example slint_home_live
```

Open Apps > Utilities > PSYCHE. Choose Audio source with the usual menu
adjustment controls (an already playing/pinned instrument or the applicable
published Studio output). Select Workstation for the full WebGL2 application,
or Laboratory for the Canvas2D simulation, genetic synthesis and snapshot
features. These open in the system browser. Keep the simulator running; the
bridge continues when you return to another app. Stop bridge shuts the server
down. If the browser does not open, enter the URL in the Status row manually.
The standalone HTML files can also be opened directly without ROVE, but then
they do not receive ROVE audio features.

If stop-on-leave is enabled, pin the sound-producing app or use a route that
keeps it playing. The PSYCHE monitor does not wake a dormant source and does
not consume/mute the selected source. Local audio imported into the HTML
takes precedence for the original audio analysis controls.

## Integration boundary

The Rust utility serves only the two embedded HTML pages and a small JSON
feature endpoint. It binds to 127.0.0.1 on an ephemeral port, rejects
foreign Host and Origin headers, and exports no raw audio. It reads a
selected AudioBus buffer through peek/try_lock, outside the audio callback.
A 1024-sample Hann-window FFT estimates bass, mid and high energy and
spectral centroid; RMS and a decaying positive RMS-change envelope are
also available. The analysis assumes a nominal 48 kHz sample rate.
The full graph exposes Live RMS, Live Onset and Live Centroid as additional
modulation sources. Live Onset is a coarse transient estimate, not beat,
kick or snare classification. Beat, Step, Triangle, Ramp and Noise modulation can now follow the shared ROVE transport.
The lab uses live bass when there is no locally playing audio. The live
monitor does not implement sample-accurate browser rendering, multi-stem analysis,
native Slint rendering or GPU compute. Local media stays in the browser.

## Verification and next steps

The original lab was browser-tested and the original workstation's editor
was tested independently of its GPU pipeline. The bundled original HTML
Git blob hashes are ca8ee1c0ba0735681298cc0e4b290e67893045d3 and
a6aafe2ab27c4d6cb6ab16d4664fb11ca7e4e32e respectively.

Native Rust compilation and end-to-end live audio need a real simulator
checkout and toolchain. Unit tests for the feature extraction, injection
markers and HTTP header validation are in the app module. Run:

```sh
cargo test --release --lib apps::psyche::tests
cargo test --release --lib registry
cargo run --release --example slint_home_live
```

The next integration stage should use the actual audio sample clock and
multi-source analysis, then move the browser renderer into a native
GPU-backed app surface. Do not confuse this companion with that port.


## Performance timeline (transport integration)

Open MODULAR in the workstation. The new Performance / Parameter Locks
panel follows the device's shared Clock by default, using its beat position,
tempo, running flag, epoch and beats per bar from the feature endpoint.
The original Step source still has 16 steps. Beat, Triangle, Ramp and
Noise use the same quarter-note position. Choose LOCAL TEMPO in the
Performance panel to return to the patch's own BPM and animation clock.
The clock is a read-only follower: PSYCHE cannot start/stop ROVE.

There are four assignable lanes of 64 sixteenth-note steps (16 quarter
notes; four bars in 4/4). Use PREV 16 / NEXT 16 to change pages. Assign a
node and a parameter per lane; tap a step to cycle through an empty lock
and 0/25/50/75/100, or type the desired exact value into the selected
step's number field. Enable LOCKS ON. A blank step uses the existing
parameter; a lock is evaluated before ordinary modulation. If lanes
address the same parameter, the last matching lane wins. Graph exports
include the optional, versioned performance object. Old version-1 graphs
without that object still load. Lane matching includes node id, type and
FX engine id, so a lock does not unintentionally control a replacement FX
engine. Changing the lane's assigned node clears that lane's locks.
Performance edits are not part of the structural graph undo history.

The host clock is driven by the simulator audio callback, but the
companion receives snapshots roughly every 75 ms and extrapolates for
at most 100 ms. On disconnect it holds the last estimated beat; on stop
it holds the received beat. This is beat-following, not sample-accurate
visual output, and latency/jitter remain to be measured with real ROVE.
The timeline loops every 64 sixteenths regardless of time signature.
No shared transport or audio callback files were changed.

Validation: eight isolated JavaScript logic checks passed; the actual
performance.js blob was checked with Node syntax validation and loaded
into the browser workstation with the same Rust injection markers.
Eight Chromium checks passed using mocked features: factory counts,
existing live sources, timeline controls and cursor, parameter lock,
graph round-trip, paging, timing switch, and disconnect hold. WebGL2
was unavailable in that environment, so full rendered playback and
native Cargo compilation remain unverified. Run test_companion.py
for browser regression tests in a checkout.


## Harmonic analysis

The companion now exposes a chroma display (12 pitch classes), dominant
tonal-peak estimation with note/frequency/cents, and conservative major/minor
triad estimates. Twenty additional graph modulation sources are available:
Pitch Class, Pitch Height, Pitch Confidence, Chord Root, Chord Minor,
Chord Confidence, Harmonic Change, Tonal Focus, and Chroma C through B
(including the five sharp pitch classes). Pitch Class and Chord Root
normalize to 0..1, Pitch Height maps MIDI 36..96 into 0..1, and Chord Minor
is 0 for major and 1 for minor. Missing pitch/root/quality map to 0.5
(neutral in the graph's bipolar modulation mapping); confidence, change
and chroma default to zero. Confidence is a heuristic score, not a
calibrated probability. Harmonic Change is a decaying pulse after a
confirmed change between two recognized tonal states. Two successive
distinct analysis serials are needed before displaying a note or chord.
These are estimates of tonal peaks and triads, not key recognition,
stem separation, or arbitrary chord transcription.

The native monitor calculates a second Hann-window transform of the last
up-to-4096 samples of the selected published AudioBus block, with zero
padding to 4096 bins. Only 342 spectral-power values and metadata leave
the process, over the existing local-only endpoint. No raw samples are
sent and no shared audio or clock code changes. The native source assumes
48 kHz. A minimum of 1024 contiguous samples is required for pitch
estimation and 3072 for chords; the lower pitch limit also depends on the
window duration (at least three periods). Ordinary small callback blocks
can therefore report insufficient audio. The bus does not expose a
continuous sample history or publication timestamp; identical or stale
published buffers cannot be distinguished reliably by the monitor.
Never concatenate polled blocks to manufacture continuous audio.

Imported tracks instead use a separate 4096-sample Web Audio AnalyserNode
at the context's real sample rate, without changing the existing small
FFT or audio output path. When local media is actually playing it takes
precedence for harmony analysis; when paused it falls back to the ROVE
source. The local analyzer's window is Blackman rather than Hann.
The laboratory displays harmony; the workstation also exposes the new
graph modulation sources. Both original HTML blobs remain unchanged
and the host injects the additional script. Previous graph presets still
load. Graphs saved with the new modulation names require this release.

Verification: nine synthetic spectral fixtures and an additional
state-machine check passed (pure tone, major/minor triads, overtones,
noise, silence, short blocks, detuning, debounce and reset). Eight
Chromium checks passed using mocked bridge spectra and actual local
generated WAV playback. The exact harmony.js Git blob was syntax checked
with Node. The browser test runner is apps/psyche/test_harmony.py; native
Rust spectrum tests are in the app module. Native compilation, real
ROVE stream analysis and the full WebGL2 renderer are still unverified.
A continuous timestamped non-consuming audio history is the next
necessary shared-system capability for reliable native-source harmony
and multi-stem analysis; coordinate that change before touching shared
audio paths.


## Pinned preview and quick audio modulation

In MODULAR the Program output stays at the top as you scroll. Its display
height is capped to 34% of the viewport (28% on short screens) without
changing the internal render resolution. Rack layout remains unpinned.

Immediately below the preview, Audio → image shows the actual source and
signal levels. Import audio and press PLAY AUDIO, or select a playing source
in ROVE's PSYCHE launcher. Choose a module, parameter, Bass/Mid/Treble/Energy
signal and signed amount, then APPLY AUDIO. This adds or updates an explicit
audio route; existing non-quick routes are not overwritten. Up to three
routes per node remain supported. If all slots are occupied, remove or turn
off a route first. REMOVE ROUTE removes quick audio routes for the selected
parameter only. Export the graph to retain the assignments.

New Audio Bass, Audio Mid, Audio Treble and Audio Energy sources are unipolar:
silence adds zero; 70% depth at 80% signal adds 56 parameter points, bounded
to 0..100 after summing other modulation. Negative depth subtracts.
Legacy bipolar sources retain their previous behavior. Lower the base value
if positive modulation has no room to move. A visible status identifies a
bypassed module, disconnected node or frozen preview. The older rack band
selector still controls the rack's global signal, not these explicit graph
routes. Local playing audio takes precedence over the live ROVE bus.

Ten standalone route/level logic checks and seven checks using the actual
injected graph and modulation functions passed (including all 47 graph
factory presets). Original HTML artifacts remain byte-identical.
Browser scroll/UI regressions were added to test_companion.py but not run
in this environment. Native compilation, real bus audio and GPU rendering
remain unverified. No shared or Liquid Light code changed.
