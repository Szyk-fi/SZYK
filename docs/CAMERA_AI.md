# Camera AI: Gesture, Face, Crowd, Color/Motion

The sim and the handheld have a front camera. These four apps turn what it sees into modulation (ModBus
outputs), gates, triggers and notes. Everything runs on-device on real pixels with neural networks that are
compiled into the program: **there is no network access at run time, and no frame is ever written to disk or sent
anywhere.** Code: `src/camera_ai/` (shared) and `src/apps/{gesture,face,crowd,color_motion}.rs`.
Licences of every model, crate and sample picture: `assets/camera/ATTRIBUTION.md` (checked 2026-11-05).

## Pipeline

```
 source thread           vision thread                      audio thread
 webcam / y4m / images -> Analyzer (hands, face, people,  -> CamProcessor reads Bank atomics,
 (newest-frame queue)      colour, motion) -> subscribers      writes ModBus sources / note bus
                           write Bank atomics                   (no allocation, no locks)
```

* `source.rs`: `SourceSpec::Webcam(index)` (nokhwa: AVFoundation on macOS, V4L2 on Linux; opened inside the
  capture thread because the camera object is not `Send`), `SourceSpec::Path` for a `.y4m` video, a folder of
  JPEG/PNG frames, or one picture. File sources are for tests, headless runs and demos and need no permission.
  A synthetic pattern exists only inside unit tests (`#[cfg(test)]`).
* `hub.rs`: one global `Hub`. Apps take a `WantGuard` for the analyses they need (hands, face, people, scene); the
  vision thread only runs wanted analyses, and the camera is closed when nothing wants it or the permission is off.
  Controls (all visible in each app's settings rows): resolution 320x240 / 640x480 / 1280x720, frame-rate cap
  (5 to 60), queue (newest frame only, or 4 frames for files so none is skipped), and measured fps and latency.
* `analysis.rs`: the per-frame result. `bank.rs`: per-output calibration (lo/hi range, invert, smoothing, learn
  min/max from live values, gate threshold with hysteresis) kept in atomics so the audio side only reads.
* `camapp.rs`: the generic app (`CamApp<Kind>`): 640x360 live preview with overlays, big touch buttons
  (>= 36 px), a calibration page, row sliders, saved mappings (JSON, named, copyable), and the privacy switch.

## Models and runtime

Runtime: `tract-onnx` 0.23 (pure Rust, MIT OR Apache-2.0; runs on ARMv7/ARMv8 Cortex-A with no C++ dependency).
Models are ONNX files embedded with `include_bytes!` from `assets/camera/models/` (about 25 MB).

| Job | Model | Input | Licence |
|---|---|---|---|
| Hand finding | MediaPipe palm detector (opencv_zoo) | 192x192 | Apache-2.0 |
| 21 hand landmarks + handedness | MediaPipe hand landmarks (opencv_zoo) | 224x224 | Apache-2.0 |
| Face finding, 5 points | YuNet (opencv_zoo, libfacedetection) | 640x640 | MIT / BSD-3 |
| 478 face landmarks | MediaPipe Face Mesh V2, TFLite converted to ONNX by us (`tf2onnx`), outputs checked against the TFLite interpreter | 256x256 | Apache-2.0 |
| People (headcount) | MediaPipe person detector (opencv_zoo) | 224x224 | Apache-2.0 |

Hands follow the MediaPipe scheme: the palm detector finds a hand, landmarks run on a rotated crop, and while the
landmark confidence stays high the next frame's crop comes from the last landmarks (the detector is skipped, which
is most of the saving). Faces use the same idea (YuNet box -> mesh crop, then tracked from the mesh).
Not vendored: the zoo's facial-expression model (RAF-DB terms are non-commercial). Expression is instead measured
geometrically from the mesh (smile, mouth, brows), which is also what makes it usable as a continuous control.

## What each app outputs (ModBus ports; "gate"/"trigger" are listed in each manifest's `[port_kinds]`)

* **GESTURE**: per hand (L, R): X, Y, Depth (apparent size), Pinch, Spread, per-finger curl (Thumb, Index,
  Middle, Ring, Little), gates Fist, Point, Peace, Thumbs Up, Pinching, Palm; triggers Swipe Left/Right/Up/Down;
  Hands (count). Gestures also play notes into the note bus ("Gesture" note output): pinch edges and swipes
  (root, fifth, octave, third). Left/right is the picture as the user sees it (mirrored view).
* **FACE**: Yaw, Pitch, Roll (head pose from mesh), Mouth, Smile, Brows (0..1), X, Y, Depth; gates Mouth Open,
  Smiling, Brows Up.
* **CROWD**: Headcount (person boxes plus faces the person net missed, median of 5), Motion energy, Flow X/Y,
  Centre X/Y, Tempo (from headcount and motion), gate Busy, triggers Arrive and Leave, Clock trigger (60 to 180 BPM
  following Tempo).
* **COLOR/MOTION**: Hue, Saturation, Value, Red, Green, Blue (dominant colour from a 4-bit histogram),
  Brightness, Contrast, Motion, Flow X/Y (2-level Lucas-Kanade on 80x60 luma, 8x6 grid), Speed; gates Moving and
  Bright; trigger Hit (sudden change).

Any output can be wired to any dial of any app in patch mode like any other ModBus source (the output names are
`Gesture: R Pinch`, `Face: Yaw`, ...), or mapped from the app's own calibration page.

## Privacy

* The camera switch is **off at every start** and is not saved. Turning it on is an explicit touch, and on macOS
  the OS asks as well (the first run needs "camera" granted to the terminal or the app).
* While the webcam is open each camera app shows a red CAMERA ON indicator. The camera is closed again as soon as
  no app wants it or the switch goes off. File sources never touch the camera.
* Frames live in memory only (a queue of at most 4 frames, overwritten). Nothing is saved, logged or sent; the only
  thing stored is the mapping JSON (ranges, names), never pixels.
* There is no global indicator across other apps yet (open item).

## Accuracy tests (`src/camera_ai/vision_tests.rs`, real pictures in `assets/camera/samples/`)

Photos from the MediaPipe test set and two NASA crew portraits, plus rotated copies, and a Y4M video built from
them. Checked: hand found and 21 landmarks in the right place on every hand picture; fist / point / peace /
thumbs-up / open classified correctly; left vs right; face detection, head pose sign, mouth/brow/smile values;
headcount equals the caption (4 and 7); optical flow matches a known shift of a real photo (within 20% for shifts of 8 to 30 px on a 358 px wide
picture, and 0.5 to 1.2x, right direction, for a 60 px jump); colour of known patches. Tests are plain `cargo test`.

## Performance

Measured on the dev Mac (see the work-log entry in AGENTS.md for the numbers and the machine). The nets are run
single-threaded by tract. On a Cortex-A53/A55 class handheld expect roughly 5 to 10 times slower per model; the
hub drops frames instead of queueing (newest-frame mode), and the frame-rate cap and resolution setting are the
two knobs. Hands only (tracking) is the cheapest; the people detector is the most expensive and runs once every
few frames.

## Limits, honestly

* Depth is apparent size, not real distance (the hardware depth sensors are separate; they are not read here).
* The webcam path was written against nokhwa's API and compiled; see AGENTS.md for whether it was run live.
* Face expression other than smile, mouth, brows is not provided. Pose (body skeleton) is not used.
* Not tested: poor light, backlit or very small hands (the test pictures are well lit and the hands fill a good
  part of the frame); a pinch needs the thumb and index tips visible.
