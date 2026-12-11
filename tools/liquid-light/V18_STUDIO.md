# LIQUID LIGHT Studio — V14–V18 development build

The native projector now has thirteen material recipes (including Molten Copper, Chemical Ocean, Silver Nitrate, Psychedelic Reversal and Indian Ink), twenty-four premixed dyes, custom RGB, seven film grades, and 52 generated starting configurations (13 recipes × 4 styles).

## Standalone test
From the repository root, build the existing SDL/OpenGL helper:

```sh
cmake -S tools/liquid-light -B tools/liquid-light/build
cmake --build tools/liquid-light/build --parallel
ROVE_LIQUID_SHOW_PRESET=33 tools/liquid-light/build/rove-liquid-light tools/liquid-light
```

FFmpeg must be on PATH for video input and export. Example: 
```sh
ROVE_LIQUID_VIDEO=/absolute/path/clip.mp4 tools/liquid-light/build/rove-liquid-light tools/liquid-light
```

F5/F9 save/load the selected material checkpoint; F6 toggles a continuous pour; F7 toggles modulation (requires live control data); F8 cycles video blend; F10 cycles the generated show presets. J cycles base recipes; Tab selects plate; Shift-click or middle-click injects dye. Use the ROVE lab page for temperature, surfactant, secondary pressure and tilt, and the live page for modulation, video and checkpoint controls. Master-audio analysis sends four envelope bands, clock tempo, right-hand distance and MIDI modulation/aftertouch from the host. This is not instrument/stem separation.

The control stream also accepts `pressure2 x y`, `squeeze2 -1..1`, `tilt x y`, `showpreset 0..51`, `setslot 0..7`, `save` and `load`. Checkpoints store both material fields and selected optical settings, not complete host state or an event timeline. Checkpoints require matching simulation resolution. Store directory defaults to tools/liquid-light/sets; override with ROVE_LIQUID_SETS. Saving and loading can stall rendering during texture transfer.

## Offline export
Use a new empty directory. Example for 10 seconds at 60 fps:
```sh
ROVE_LIQUID_CAPTURE_DIR=/tmp/ll-frames ROVE_LIQUID_CAPTURE_FRAMES=600 \
ROVE_LIQUID_WIDTH=1920 ROVE_LIQUID_HEIGHT=1080 ROVE_LIQUID_SHOW_PRESET=33 \
tools/liquid-light/build/rove-liquid-light tools/liquid-light
python3 tools/liquid-light/export_video.py /tmp/ll-frames liquid.mp4 --loop 0.5
```
Capture size follows actual drawable size (including HiDPI). Raw RGB frames at 1080p require approximately 3.73 GB for 600 frames. Avoid resizing while capturing. This is offline fixed-step capture, not a real-time synchronized audio/video recorder; endpoint crossfade shortens the output and is not a periodic physical simulation. Live video input is wall-clock-paced, so offline export with video input is not deterministic. The decoder loops a file and uploads the latest 640×360 RGB frame; capture devices and network input require additional integration.

## Validation and release limitations
Isolated OpenGL recipe rendering and circular aperture tests passed; the FFmpeg crossfade encode was checked at 60 fps using synthetic frames. These tests are not a complete native C++/Rust/Slint build or an RK3588 benchmark. Validate shader/driver behavior on the target, host integration and synchronization, checkpoint round-trip, full UI layout, video input, actual sensors, and sustained frame pacing before treating this as production. The full cross-application visual bus, assignable CV, live camera selector, performance recording/replay and individually curated artist library are still outstanding.
