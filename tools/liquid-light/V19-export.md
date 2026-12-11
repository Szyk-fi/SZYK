# LIQUID LIGHT V19 — repeatable material clip export

This supplements the existing V19 performance-hardening work in V19.md.

From repository root (SDL2, desktop OpenGL, CMake, Python 3.8+ and FFmpeg with libx264 required):

```sh
cmake -S tools/liquid-light -B tools/liquid-light/build
cmake --build tools/liquid-light/build --parallel 4
python3 tools/liquid-light/export_clip.py liquid-test --frames 60 --width 640 --height 360 --quality performance
python3 tools/liquid-light/export_clip.py liquid-film --preset 5 --frames 300 --width 1920 --height 1080 --quality high
```

Choose new output directories. Each contains clip.mp4, manifest.json with SHA-256 provenance, and projector.log. Use --keep-frames to retain raw PPMs. The 300-frame 1080p example needs approximately 1.87 GB temporary raw storage plus headroom. Quality profiles select 256 (performance), 512 (balanced) or 1024 (high) material resolution, independent of output resolution. H.264 output is silent, 8-bit 4:2:0; raw frames preserve the RGB readback.

The offline path disables live control, asynchronous video, fullscreen, resizing and high-DPI scaling. It uses fixed simulation steps and frame-indexed film finish. A graphical SDL/OpenGL session is still needed. This is repeatable preset-driven export, not live recording or exact checkpoint replay. Cross-GPU bit-identical output is not guaranteed.

Source reviewed; native compilation, exporter execution and RK3588 tests not yet performed. Run the 60-frame smoke export twice with separate output directories and compare raw_frame_sha256 arrays on the same host. Verify frame count with ffprobe and run the existing smoke_test.py separately. Timestamped audio/video replay and lossless production masters remain follow-on work.
