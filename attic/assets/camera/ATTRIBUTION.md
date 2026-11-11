# Camera AI: models, sample pictures and their licences

Everything here is vendored so the camera apps run offline: nothing is downloaded at run time. Licences were
checked on the web on 2026-11-05 (sources named per row). Keep this file beside the models.

## Models (`models/`)

| File | What | Origin | Licence | How checked |
|---|---|---|---|---|
| `palm_detection_mediapipe_2023feb.onnx` | MediaPipe palm detector, 192x192 | opencv_zoo `models/palm_detection_mediapipe` (ONNX export of Google's MediaPipe model) | Apache-2.0 | `LICENSE` in the zoo folder (copied to `licenses/`) and its README: "All files in this directory are licensed under Apache 2.0" |
| `handpose_estimation_mediapipe_2023feb.onnx` | MediaPipe hand landmarks (21 points, 224x224) | opencv_zoo `models/handpose_estimation_mediapipe` | Apache-2.0 | same |
| `person_detection_mediapipe_2023mar.onnx` | MediaPipe person (pose) detector, 224x224 | opencv_zoo `models/person_detection_mediapipe` | Apache-2.0 | same |
| `face_detection_yunet_2023mar.onnx` | YuNet face detector (boxes and 5 points) | opencv_zoo `models/face_detection_yunet`, from Shiqi Yu's libfacedetection.train | MIT (zoo folder `LICENSE`; the upstream repository is BSD-3-Clause) | zoo `LICENSE` and README; github.com/ShiqiYu/libfacedetection.train shows BSD-3-Clause |
| `face_landmarks_mediapipe_converted.onnx` | MediaPipe Face Mesh V2 landmarks (478 3-D points, 256x256) | `face_landmarker.task` from storage.googleapis.com/mediapipe-models/face_landmarker/face_landmarker/float16/1/, its `face_landmarks_detector.tflite`, **converted to ONNX with tf2onnx 1.x (opset 13)**; the converted model's three outputs match the TFLite interpreter on a random input to 7e-4 / 5e-6 / 2e-6 | Apache-2.0 | the "MediaPipe Face Mesh V2" model card (PDF, linked from the Face Landmarker page) says "LICENSED UNDER Apache License, Version 2.0" |

Trained-on data: the MediaPipe cards describe their own training sets (smartphone-camera images for the face mesh).
The opencv_zoo README notes the FreiHAND set was used only to *quantise* the int8 variants; the fp32 files used
here are not those. YuNet is trained on WIDER FACE (see the libfacedetection.train README).

Not vendored on purpose: the zoo's facial-expression model (trained on RAF-DB, whose terms restrict it to
non-commercial research) and the pose-landmark model (no app uses it yet).

## Runtime crates (verified 2026-11-05)

| Crate | Use | Licence | Source of the statement |
|---|---|---|---|
| `tract-onnx` 0.23.9 | runs the networks | MIT OR Apache-2.0 | `cargo info`, and github.com/sonos/tract license section ("licensed under either of Apache 2.0 or MIT"); runs on ARMv6/7/8 (it benchmarks Cortex-A7 to A55 boards) |
| `nokhwa` 0.10.11 | webcam (AVFoundation / V4L2) | Apache-2.0 (the repository lists Apache-2.0 and MIT) | github.com/l1npengtul/nokhwa, `cargo info` |
| `image` 0.25 | decodes JPEG/PNG sample pictures | MIT OR Apache-2.0 | crates.io |

## Sample pictures (`samples/`), used only by the tests and as file sources

| Files | Source | Licence |
|---|---|---|
| `fist.jpg`, `pointing_up.jpg`, `pointing_up_rotated.jpg`, `victory.jpg`, `thumb_up.jpg`, `left_hands.jpg`, `right_hands.jpg`, `right_hands_rotated.jpg`, `woman_hands.jpg`, `portrait.jpg`, `portrait_rotated.jpg`, `pose.jpg` | the MediaPipe project's public test assets, `storage.googleapis.com/mediapipe-assets/` (the same files its Apache-2.0 repository's tests use). `portrait.jpg` is the official White House portrait of Barack Obama by Pete Souza (a US government work, public domain). The others are Google's own test photographs. | MediaPipe is Apache-2.0; the bucket states no separate licence for individual test images, so treat them as Apache-2.0 test data and remove them if that is ever disputed. |
| `crew_artemis2_4.jpg` | NASA, "Artemis 2 Crew Portrait" (Wikimedia Commons, photo Josh Valcarcel), resized to 1024 px | Public domain (NASA) |
| `crew_challenger_7.jpg` | NASA, "Challenger flight 51-L crew" (Wikimedia Commons), resized to 1024 px | Public domain (NASA) |

Ground truth for the counts is the crew size in the caption (4 and 7), not what the models said.
