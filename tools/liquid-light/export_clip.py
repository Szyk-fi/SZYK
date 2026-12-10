#!/usr/bin/env python3
"""Offline LIQUID LIGHT V19 clip export; run with --help for options."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent
FPS = 60
MAX_FRAMES = 1800

def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()

def validate_frames(folder, count, width, height):
    expected = [folder / f"frame_{i:06d}.ppm" for i in range(count)]
    actual = sorted(folder.glob("*.ppm"))
    if actual != expected:
        raise RuntimeError(f"Expected {count} contiguous frames, found {len(actual)}")
    header = f"P6\n{width} {height}\n255\n".encode("ascii")
    hashes = []
    for path in expected:
        with path.open("rb") as f:
            if f.read(len(header)) != header or path.stat().st_size != len(header) + 3 * width * height:
                raise RuntimeError(f"Invalid frame dimensions or size: {path.name}")
        hashes.append(digest(path))
    return hashes

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("output", type=Path, help="new directory for clip and render manifest")
    p.add_argument("--preset", type=int, choices=range(52), default=5, metavar="0..51")
    p.add_argument("--frames", type=int, default=300, help="number of 60 fps frames (1..1800)")
    p.add_argument("--width", type=int, default=1920)
    p.add_argument("--height", type=int, default=1080)
    p.add_argument("--quality", choices=("performance", "balanced", "high"), default="high")
    p.add_argument("--helper", type=Path, default=ROOT / "build/rove-liquid-light")
    p.add_argument("--keep-frames", action="store_true")
    args = p.parse_args()
    if not 1 <= args.frames <= MAX_FRAMES:
        p.error("frames must be 1..1800")
    if any(n < 320 or n > 4096 or n % 2 for n in (args.width, args.height)):
        p.error("width and height must be even and between 320 and 4096")
    helper = args.helper.resolve()
    if not helper.is_file() or not os.access(helper, os.X_OK):
        p.error(f"Build the native projector first: {helper}")
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        p.error("FFmpeg is required for MP4 export")
    output = args.output.resolve()
    output.mkdir(parents=False, exist_ok=False)
    # PPM is uncompressed; reserve headroom for the encoded output.
    raw_bytes = args.frames * (3 * args.width * args.height + 64)
    if shutil.disk_usage(output).free < raw_bytes * 1.1 + 64 * 1024**2:
        raise RuntimeError(f"Insufficient disk space for approximately {raw_bytes / 1e9:.2f} GB of raw frames")
    env = os.environ.copy()
    # Do not let inherited live settings alter the offline recipe.
    for key in list(env):
        if key.startswith("ROVE_LIQUID_"):
            del env[key]
    env.update(ROVE_LIQUID_WIDTH=str(args.width), ROVE_LIQUID_HEIGHT=str(args.height),
               ROVE_LIQUID_CAPTURE_FRAMES=str(args.frames), ROVE_LIQUID_SHOW_PRESET=str(args.preset),
               ROVE_LIQUID_QUALITY=args.quality)
    with tempfile.TemporaryDirectory(prefix="frames-", dir=output) as temp:
        frames = Path(temp)
        env["ROVE_LIQUID_CAPTURE_DIR"] = str(frames)
        with (output / "projector.log").open("wb") as log:
            subprocess.run([str(helper), str(ROOT)], env=env, check=True, stdout=log, stderr=subprocess.STDOUT)
        hashes = validate_frames(frames, args.frames, args.width, args.height)
        clip = output / "clip.partial.mp4"
        cmd = [ffmpeg, "-nostdin", "-v", "error", "-n", "-framerate", str(FPS),
               "-start_number", "0", "-i", str(frames / "frame_%06d.ppm"),
               "-frames:v", str(args.frames), "-an", "-c:v", "libx264",
               "-preset", "medium", "-crf", "16", "-pix_fmt", "yuv420p",
               "-movflags", "+faststart", str(clip)]
        try:
            subprocess.run(cmd, check=True)
            clip.rename(output / "clip.mp4")
        finally:
            clip.unlink(missing_ok=True)
        manifest = {
            "schema": 1, "preset": args.preset, "frames": args.frames, "fps": FPS,
            "width": args.width, "height": args.height, "quality_requested": args.quality,
            "helper_sha256": digest(helper), "raw_frame_sha256": hashes,
            "renderer_assets_sha256": {f.name: digest(f) for f in sorted(ROOT.iterdir())
                                      if f.suffix in (".frag", ".vert") or f.name == "presets.txt"},
            "clip_sha256": digest(output / "clip.mp4"),
            "ffmpeg_version": subprocess.check_output([ffmpeg, "-version"], text=True).splitlines()[0],
            "note": "Fixed-step material-only render. Cross-GPU bit-identical output is not guaranteed."
        }
        (output / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
        if args.keep_frames:
            destination = output / "frames"
            destination.mkdir()
            for f in frames.glob("*.ppm"):
                f.rename(destination / f.name)
    print(output / "clip.mp4")

if __name__ == "__main__":
    main()
