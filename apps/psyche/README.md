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
