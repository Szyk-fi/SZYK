#!/usr/bin/env python3
"""Encode the projector's offline PPM capture; optional endpoint crossfade."""
import argparse
import pathlib
import subprocess

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("frames", type=pathlib.Path)
p.add_argument("output", type=pathlib.Path)
p.add_argument("--loop", type=float, default=0.0, metavar="SECONDS",
               help="Crossfade tail into head; shortens the output, not a periodic fluid-state solve")
a = p.parse_args()
files = sorted(a.frames.glob("frame_*.ppm"))
if not files or any(f.name != f"frame_{i:06d}.ppm" for i, f in enumerate(files)):
    p.error("Expected a contiguous sequence of frame_000000.ppm etc.")
if a.output.exists():
    p.error("Output exists; choose a different filename.")
if not 0 <= a.loop < len(files) / 180:
    p.error("Loop overlap must be nonnegative and shorter than one third of the clip.")
cmd = ["ffmpeg", "-hide_banner", "-n", "-framerate", "60", "-i",
       str(a.frames / "frame_%06d.ppm")]
if a.loop:
    n = len(files)
    k = max(2, round(a.loop * 60))
    if n <= 3 * k:
        p.error("Need more frames for this overlap.")
    # Hold a continuous middle portion, then crossfade the last k frames
    # to the first k. The next repeat begins at frame k.
    graph = (
        f"[0:v]pad=ceil(iw/2)*2:ceil(ih/2)*2,format=yuv420p,fps=60,split=3[mid][tail][head];"
        f"[mid]trim=start_frame={k}:end_frame={n-k},setpts=PTS-STARTPTS[m];"
        f"[tail]trim=start_frame={n-k},setpts=PTS-STARTPTS,fps=60,settb=1/60[t];"
        f"[head]trim=end_frame={k},setpts=PTS-STARTPTS,fps=60,settb=1/60[h];"
        f"[t][h]xfade=transition=fade:duration={(k-1)/60:.8f}:offset=0[x];"
        f"[m][x]concat=n=2:v=1:a=0[v]"
    )
    cmd += ["-filter_complex_threads", "1", "-filter_complex", graph, "-map", "[v]"]
cmd += ["-vf", "pad=ceil(iw/2)*2:ceil(ih/2)*2"] if not a.loop else []
cmd += ["-c:v", "libx264", "-preset", "medium", "-crf", "17",
        "-pix_fmt", "yuv420p", "-r", "60", "-movflags", "+faststart", str(a.output)]
subprocess.run(cmd, check=True)
