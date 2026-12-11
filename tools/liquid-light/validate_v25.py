#!/usr/bin/env python3
"""Native render acceptance checks. Requires SDL/OpenGL helper, FFmpeg and ffprobe."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--helper", type=Path, default=ROOT / "build/rove-liquid-light")
    args = p.parse_args()
    if not args.helper.exists():
        print(f"SKIP: projector not built ({args.helper}); run tools/liquid-light/build.sh")
        return 0
    ffmpeg, ffprobe = shutil.which("ffmpeg"), shutil.which("ffprobe")
    if not ffmpeg or not ffprobe:
        p.error("FFmpeg and ffprobe required")
    with tempfile.TemporaryDirectory(prefix="ll-v25-native-") as directory:
        root = Path(directory)
        video, audio, tape = root / "test.mp4", root / "tone.wav", root / "take.llt"
        subprocess.run([ffmpeg, "-nostdin", "-v", "error", "-f", "lavfi", "-i",
                        "testsrc2=size=320x180:rate=60:duration=1", "-an", "-c:v",
                        "libx264", "-pix_fmt", "yuv420p", str(video)], check=True)
        subprocess.run([ffmpeg, "-nostdin", "-v", "error", "-f", "lavfi", "-i",
                        "sine=frequency=60:sample_rate=48000:duration=0.5",
                        str(audio)], check=True)
        tape.write_text("LLT1 60\n0\tview 1\n0\tlayer 0.65\n5\tblackout 1\n10\tblackout 0\n12\tcv 4 0.9\n13\tcv 4 0\n", encoding="utf-8")
        manifests = []
        for take in ("a", "b"):
            output = root / take
            subprocess.run([sys.executable, str(ROOT / "export_clip.py"), str(output),
                            "--helper", str(args.helper.resolve()), "--frames", "24",
                            "--width", "640", "--height", "360", "--quality", "performance",
                            "--video", str(video), "--audio", str(audio), "--audio-react",
                            "--tape", str(tape), "--surface", "dual", "--optics", "0.7",
                            "--keep-frames"], check=True)
            data = json.loads((output / "manifest.json").read_text())
            manifests.append(data)
            meta = json.loads(subprocess.check_output([ffprobe, "-v", "error", "-count_frames",
                  "-show_streams", "-of", "json", str(output / "clip.mp4")], text=True))
            v = next(s for s in meta["streams"] if s["codec_type"] == "video")
            a = next(s for s in meta["streams"] if s["codec_type"] == "audio")
            assert (v["width"], v["height"], int(v["nb_read_frames"])) == (640, 360, 24)
            assert abs(float(a["duration"]) - 24/60) < .06, a["duration"]
            header = b"P6\n640 360\n255\n"
            black = (output / "frames/frame_000007.ppm").read_bytes()
            visible = (output / "frames/frame_000016.ppm").read_bytes()
            assert black.startswith(header) and not any(black[len(header):])
            assert visible.startswith(header) and any(visible[len(header):])
        assert manifests[0]["raw_frame_sha256"] == manifests[1]["raw_frame_sha256"], "Same-host repeatability failure"
        assert manifests[0]["generated_tape_sha256"] == manifests[1]["generated_tape_sha256"]
        print("PASS: native dual surface, media export, blackout, audio duration, replay and same-host frame hashes")

if __name__ == "__main__":
    main()
