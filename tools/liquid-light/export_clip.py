#!/usr/bin/env python3
"""Offline LIQUID LIGHT V34 clip export; run with --help for options."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from audio_modulation import generate_audio_tape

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
    p.add_argument("--tape", type=Path, help="LLT1 performance control tape")
    p.add_argument("--video", type=Path, help="video source, synchronized from frame zero")
    p.add_argument("--audio", type=Path, help="audio source, synchronized from time zero")
    p.add_argument("--audio-react", action="store_true", help="derive frame-locked modulation from the audio source")
    p.add_argument("--bpm", type=float, default=120.0, help="tempo for audio modulation, 20..300")
    p.add_argument("--mod-amount", type=float, default=0.6, help="audio modulation master amount, 0..1")
    p.add_argument("--loop-video", action="store_true", help="loop short video sources")
    p.add_argument("--surface", choices=("combined","a","b","dual","triple"), default="combined")
    p.add_argument("--optics", type=float, default=0.65, help="enhanced meniscus optics amount, 0..1")
    p.add_argument("--contact", type=float, default=0.75, help="conservative contact reconstruction, 0..1")
    p.add_argument("--morphology", type=float, default=0.8, help="irregular initial dish geometry, 0..1")
    p.add_argument("--rounding", type=float, default=0.85, help="blend contact sharpening toward curvature relaxation, 0..1")
    p.add_argument("--settling", type=float, default=0.0, help="experimental pigment settling, 0..1")
    p.add_argument("--drainage", type=float, default=0.0, help="experimental film resistance and drainage, 0..1")
    p.add_argument("--surface-flow", type=float, default=0.0, help="experimental surface activity flow, 0..1")
    p.add_argument("--interference", type=float, default=0.0, help="experimental thin-film transmission, 0..1")
    p.add_argument("--extension", type=float, default=0.0, help="experimental extensional flow, -1..1")
    p.add_argument("--stretch-angle", type=float, default=0.0, help="stretch angle in degrees, -180..180")
    p.add_argument("--stretch-radius", type=float, default=0.25, help="stretch radius as fraction of plate width, .06..45")
    p.add_argument("--detail-transport", type=float, default=1.0, help="limited pigment reconstruction during Darcy and extension transport, 0..1")
    p.add_argument("--dish-density", type=float, default=0.85, help="large bubble packing on initialization, 0..1; zero restores fine legacy dish")
    args = p.parse_args()
    if not 1 <= args.frames <= MAX_FRAMES:
        p.error("frames must be 1..1800")
    if any(n < 320 or n > 4096 or n % 2 for n in (args.width, args.height)):
        p.error("width and height must be even and between 320 and 4096")
    if not all(0 <= v <= 1 for v in (args.optics, args.contact, args.morphology, args.rounding, args.settling, args.drainage, args.surface_flow, args.interference, args.detail_transport, args.dish_density)):
        p.error("material controls must be 0..1")
    if not -1 <= args.extension <= 1 or not -180 <= args.stretch_angle <= 180 or not .06 <= args.stretch_radius <= .45:
        p.error("extension must be -1..1, angle -180..180 and radius .06..45")
    if args.audio_react and not args.audio:
        p.error("--audio-react requires --audio")
    if not 20 <= args.bpm <= 300 or not 0 <= args.mod_amount <= 1:
        p.error("bpm must be 20..300 and mod-amount 0..1")
    if args.loop_video and not args.video:
        p.error("--loop-video requires --video")
    sources = {}
    for key in ("tape", "video", "audio"):
        src = getattr(args, key)
        if src is not None:
            src = src.resolve()
            if not src.is_file():
                p.error(f"Missing {key} source: {src}")
            setattr(args, key, src)
            sources[key] = {"filename": src.name, "sha256": digest(src)}
    helper = args.helper.resolve()
    if not helper.is_file() or not os.access(helper, os.X_OK):
        p.error(f"Build the native projector first: {helper}")
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        p.error("FFmpeg is required for MP4 export")
    output = args.output.resolve()
    output.mkdir(parents=False, exist_ok=False)
    # PPM is uncompressed; reserve headroom for the encoded output.
    raw_bytes = args.frames * (3 * args.width * args.height + 64 + (640 * 360 * 3 if args.video else 0) + (3200 if args.audio_react else 0))
    if shutil.disk_usage(output).free < raw_bytes * 1.1 + 64 * 1024**2:
        raise RuntimeError(f"Insufficient disk space for approximately {raw_bytes / 1e9:.2f} GB of raw frames")
    env = os.environ.copy()
    # Do not let inherited live settings alter the offline recipe.
    for key in list(env):
        if key.startswith("ROVE_LIQUID_"):
            del env[key]
    env.update(ROVE_LIQUID_WIDTH=str(args.width), ROVE_LIQUID_HEIGHT=str(args.height),
               ROVE_LIQUID_CAPTURE_FRAMES=str(args.frames), ROVE_LIQUID_SHOW_PRESET=str(args.preset),
               ROVE_LIQUID_QUALITY=args.quality,
               ROVE_LIQUID_SURFACE=str(("combined","a","b","dual","triple").index(args.surface)),
               ROVE_LIQUID_OPTICS=str(args.optics),
               ROVE_LIQUID_CONTACT=str(args.contact), ROVE_LIQUID_NATURAL_INIT=str(args.morphology), ROVE_LIQUID_ROUNDING=str(args.rounding), ROVE_LIQUID_SETTLING=str(args.settling), ROVE_LIQUID_DRAINAGE=str(args.drainage), ROVE_LIQUID_SURFACE_FLOW=str(args.surface_flow), ROVE_LIQUID_INTERFERENCE=str(args.interference), ROVE_LIQUID_EXTENSION=str(args.extension), ROVE_LIQUID_STRETCH_ANGLE=str(args.stretch_angle * 3.141592653589793 / 180), ROVE_LIQUID_STRETCH_RADIUS=str(args.stretch_radius), ROVE_LIQUID_DETAIL_TRANSPORT=str(args.detail_transport), ROVE_LIQUID_DISH_DENSITY=str(args.dish_density))
    if args.tape:
        env["ROVE_LIQUID_REPLAY"] = str(args.tape)
    with tempfile.TemporaryDirectory(prefix="frames-", dir=output) as temp:
        scratch = Path(temp)
        frames = scratch / "frames"
        frames.mkdir()
        generated_tape = None
        if args.audio_react:
            generated_tape = generate_audio_tape(ffmpeg, args.audio, args.frames, scratch,
                                                 args.bpm, args.mod_amount, args.tape)
            env["ROVE_LIQUID_REPLAY"] = str(generated_tape)
            shutil.copyfile(generated_tape, output / "modulation.llt")
        if args.video:
            raw = scratch / "source.rgb"
            decode = [ffmpeg, "-nostdin", "-v", "error", "-n"]
            if args.loop_video:
                decode += ["-stream_loop", "-1"]
            decode += ["-i", str(args.video), "-map", "0:v:0", "-an",
                       "-vf", "setpts=PTS-STARTPTS,fps=60,scale=640:360:force_original_aspect_ratio=decrease,pad=640:360:(ow-iw)/2:(oh-ih)/2,setsar=1",
                       "-frames:v", str(args.frames), "-pix_fmt", "rgb24", "-f", "rawvideo", str(raw)]
            subprocess.run(decode, check=True)
            if raw.stat().st_size != args.frames * 640 * 360 * 3:
                raise RuntimeError("Video source too short; use --loop-video or a shorter clip")
            env["ROVE_LIQUID_RAW_VIDEO"] = str(raw)
        env["ROVE_LIQUID_CAPTURE_DIR"] = str(frames)
        with (output / "projector.log").open("wb") as log:
            subprocess.run([str(helper), str(ROOT)], env=env, check=True, stdout=log, stderr=subprocess.STDOUT)
        hashes = validate_frames(frames, args.frames, args.width, args.height)
        clip = output / "clip.partial.mp4"
        cmd = [ffmpeg, "-nostdin", "-v", "error", "-n", "-framerate", str(FPS),
               "-start_number", "0", "-i", str(frames / "frame_%06d.ppm"),
               ]
        if args.audio:
            cmd += ["-i", str(args.audio), "-map", "0:v:0", "-map", "1:a:0",
                    "-af", "asetpts=PTS-STARTPTS,apad", "-c:a", "aac", "-b:a", "256k",
                    "-t", f"{args.frames / FPS:.9f}"]
        else:
            cmd += ["-an"]
        cmd += ["-frames:v", str(args.frames), "-c:v", "libx264",
                "-preset", "medium", "-crf", "16", "-pix_fmt", "yuv420p",
                "-movflags", "+faststart", str(clip)]
        try:
            subprocess.run(cmd, check=True)
            clip.rename(output / "clip.mp4")
        finally:
            clip.unlink(missing_ok=True)
        manifest = {
            "schema": 12, "dish_model": "v34-macro-contact-films", "darcy_pigment_model": "v33-limited-diffusion-budget", "dish_density": args.dish_density, "extension_model": "v32-reference256-film-limited-pigment", "detail_transport": args.detail_transport, "extension": args.extension, "stretch_angle_deg": args.stretch_angle, "stretch_radius": args.stretch_radius, "surface_flow": args.surface_flow, "interference": args.interference, "settling": args.settling, "drainage": args.drainage, "rounding": args.rounding, "contact": args.contact, "morphology": args.morphology, "audio_react": args.audio_react, "bpm": args.bpm, "mod_amount": args.mod_amount,
            "generated_tape_sha256": digest(generated_tape) if generated_tape else None, "surface": args.surface, "optics": args.optics, "sources": sources, "loop_video": args.loop_video, "preset": args.preset, "frames": args.frames, "fps": FPS,
            "width": args.width, "height": args.height, "quality_requested": args.quality,
            "helper_sha256": digest(helper), "raw_frame_sha256": hashes,
            "renderer_assets_sha256": {f.name: digest(f) for f in sorted(ROOT.iterdir())
                                      if f.suffix in (".frag", ".vert") or f.name == "presets.txt"},
            "clip_sha256": digest(output / "clip.mp4"),
            "ffmpeg_version": subprocess.check_output([ffmpeg, "-version"], text=True).splitlines()[0],
            "note": "Fixed-step render with optional control replay and synchronized media. Audio modulation is generated only when audio_react is enabled. Cross-GPU bit-identical output is not guaranteed."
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
