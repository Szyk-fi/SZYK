#!/usr/bin/env python3
"""Measure LIQUID LIGHT live frame/solver throughput on a graphical Linux/macOS host."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import time

ROOT = Path(__file__).resolve().parent
PERF = re.compile(r"LIQUID PERF ([\d.]+) swap/s, ([\d.]+) sim steps/s, worst frame work\+swap ([\d.]+) ms, (\d+) backlog drops, drawable (\d+)x(\d+)")
GPU = re.compile(r"LIQUID GPU ([\d.]+) ms mean / ([\d.]+) ms peak \((\d+) completed, (\d+) skipped samples\)")

def run_case(helper, output, quality, layout, seconds, width, height, video):
    env = {k: v for k, v in os.environ.items() if not k.startswith("ROVE_LIQUID_")}
    env.update(ROVE_LIQUID_QUALITY=quality, ROVE_LIQUID_WIDTH=str(width),
               ROVE_LIQUID_HEIGHT=str(height), ROVE_LIQUID_TELEMETRY="1")
    if video:
        env["ROVE_LIQUID_VIDEO"] = str(video)
    log = output / f"{quality}-{layout}.log"
    with log.open("wb") as stream:
        process = subprocess.Popen([str(helper), str(ROOT), "--control"],
                                   stdin=subprocess.PIPE, stdout=subprocess.DEVNULL,
                                   stderr=stream, env=env)
        try:
            # Preview is disabled to isolate renderer + solver cost.
            # Composite has both plates active; dual packs each plate independently.
            commands = (f"preview 0\nrecipe 4\nfilmlook 1\nfilmamount 1\n"
                        f"halation 0.3\noptics 0.7\nlayer {0 if layout=='single' else 0.65}\n"
                        f"surface {3 if layout=='dual' else 0}\n"
                        "view 1\nmodamount 0\n")
            process.stdin.write(commands.encode())
            process.stdin.flush()
            start = time.monotonic()
            while time.monotonic() - start < seconds:
                if process.poll() is not None:
                    raise RuntimeError(f"Projector exited early; inspect {log}")
                time.sleep(.2)
            process.stdin.write(b"quit\n")
            process.stdin.flush()
            if process.wait(timeout=15):
                raise RuntimeError(f"Projector failed; inspect {log}")
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()
            process.stdin.close()
    report = log.read_text(encoding="utf-8", errors="replace")
    matches = PERF.findall(report)
    # First interval includes shader initialization / warmup.
    steady = matches[1:]
    if not steady:
        raise RuntimeError(f"Not enough telemetry intervals; inspect {log}")
    gpu = GPU.findall(report)[1:]
    return {"quality": quality, "layout": layout, "intervals": len(steady),
            "min_swaps_per_s": min(float(x[0]) for x in steady),
            "min_sim_steps_per_s": min(float(x[1]) for x in steady),
            "max_work_plus_swap_ms": max(float(x[2]) for x in steady),
            "backlog_drops": sum(int(x[3]) for x in steady),
            "gpu_mean_max_ms": max((float(x[0]) for x in gpu), default=None),
            "gpu_peak_max_ms": max((float(x[1]) for x in gpu), default=None),
            "gpu_completed_samples": sum(int(x[2]) for x in gpu),
            "gpu_skipped_samples": sum(int(x[3]) for x in gpu),
            "drawable": [int(steady[-1][4]), int(steady[-1][5])],
            "log": log.name}

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("output", type=Path)
    p.add_argument("--helper", type=Path, default=ROOT / "build/rove-liquid-light")
    p.add_argument("--seconds", type=float, default=12)
    p.add_argument("--width", type=int, default=1920)
    p.add_argument("--height", type=int, default=1080)
    p.add_argument("--video", type=Path)
    p.add_argument("--quality", nargs="+", choices=("performance","balanced","high"),
                   default=["performance","balanced","high"])
    args = p.parse_args()
    if not 6 <= args.seconds <= 600:
        p.error("seconds must be 6..600")
    if not all(320 <= x <= 4096 for x in (args.width, args.height)):
        p.error("dimensions must be 320..4096")
    output = args.output.resolve()
    output.mkdir(exist_ok=False)
    results = []
    for quality in args.quality:
        for layout in ("single", "combined", "dual"):
            result = run_case(args.helper.resolve(), output, quality, layout,
                              args.seconds, args.width, args.height,
                              args.video.resolve() if args.video else None)
            results.append(result)
            (output / "benchmark.json").write_text(json.dumps(results, indent=2) + "\n")
            print(json.dumps(result), flush=True)

if __name__ == "__main__":
    main()
