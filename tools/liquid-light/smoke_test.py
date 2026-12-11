#!/usr/bin/env python3
"""Native SDL/OpenGL studio smoke test; requires a working graphical session."""
import argparse
import os
import pathlib
import queue
import struct
import subprocess
import tempfile
import threading
import time

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--helper", type=pathlib.Path)
    parser.add_argument("--timeout", type=float, default=30)
    parser.add_argument("--preview-only", action="store_true", help="check for a nonblack real projector frame and clean shutdown only")
    parser.add_argument("--motion-test", action="store_true", help="require a sustained stream of changing native preview frames")
    args = parser.parse_args()
    root = pathlib.Path(__file__).resolve().parent
    helper = (args.helper or root / "build/rove-liquid-light").resolve()
    if not helper.exists():
        # Not a failure: the projector is a separate native program that is only built on a machine with SDL2 + OpenGL.
        print(f"SKIP: projector not built ({helper}); run tools/liquid-light/build.sh")
        raise SystemExit(0)
    with tempfile.TemporaryDirectory(prefix="ll-studio-test-") as directory:
        path = pathlib.Path(directory)
        env = os.environ.copy()
        for key in list(env):
            if key.startswith("ROVE_LIQUID_"):
                del env[key]
        env.update(ROVE_LIQUID_QUALITY="performance",
                   ROVE_LIQUID_WIDTH="640", ROVE_LIQUID_HEIGHT="360",
                   ROVE_LIQUID_SETS=directory, ROVE_LIQUID_TELEMETRY="1")
        with (path / "projector.log").open("w+b") as log:
            proc = subprocess.Popen([str(helper), str(root), "--control"],
                                    stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                    stderr=log, env=env)
            replies = queue.Queue()
            preview = threading.Event()
            motion = threading.Event()
            motion_stats = {"frames": 0, "changes": 0, "max_difference": 0.0}
            def coarse_image(pixels):
                # Average three scanlines per 16x12 tile; suppress fine grain.
                return tuple(sum(sum(pixels[((y+dy)*320+x)*3+c:((y+dy)*320+x+16)*3:3])
                                 for dy in (0, 4, 8))/48.0
                             for y in range(0, 180, 12)
                             for x in range(0, 320, 16) for c in range(3))
            def reader():
                baseline = None
                while True:
                    line = proc.stdout.readline()
                    if not line:
                        return
                    if line.startswith(b"MILKRGB\t"):
                        fields = line.strip().split(b"\t")
                        if len(fields) != 3 or fields[2] != b"172800":
                            replies.put("INVALID PREVIEW")
                            return
                        pixels = proc.stdout.read(172800)
                        if len(pixels) != 172800:
                            return
                        if any(pixels):
                            preview.set()
                            if args.motion_test:
                                sample = coarse_image(pixels)
                                motion_stats["frames"] += 1
                                if baseline is None:
                                    baseline = sample
                                else:
                                    difference = sum(abs(a-b) for a,b in zip(baseline, sample))/len(sample)
                                    motion_stats["max_difference"] = max(motion_stats["max_difference"], difference)
                                    if difference >= 1.0:
                                        motion_stats["changes"] += 1
                                        baseline = sample
                                if motion_stats["frames"] >= 8 and motion_stats["changes"] >= 3:
                                    motion.set()
                    else:
                        replies.put(line.decode("utf-8", "replace").strip())
            worker = threading.Thread(target=reader, daemon=True)
            worker.start()
            def send(commands):
                proc.stdin.write((commands + "\n").encode())
                proc.stdin.flush()
            def expect(prefix):
                deadline = time.monotonic() + args.timeout
                while time.monotonic() < deadline:
                    try:
                        reply = replies.get(timeout=max(.01, deadline-time.monotonic()))
                    except queue.Empty:
                        break
                    if reply.startswith(prefix):
                        return reply
                    raise RuntimeError(f"Unexpected projector response: {reply}")
                raise RuntimeError(f"Timed out awaiting {prefix}")
            try:
                if not preview.wait(args.timeout):
                    raise RuntimeError("No nonblack preview")
                if args.motion_test:
                    if not motion.wait(args.timeout):
                        raise RuntimeError(f"No sustained changing preview: {motion_stats}")
                    send("quit")
                    if proc.wait(timeout=args.timeout):
                        raise RuntimeError("Native helper returned nonzero")
                    print(f"PASS: changing native preview, {motion_stats}")
                    return
                if args.preview_only:
                    send("quit")
                    if proc.wait(timeout=args.timeout):
                        raise RuntimeError("Native helper returned nonzero")
                    print("PASS: nonblack native projector preview reached parent process")
                    return
                send("pause 1\nsetslot 0\nsave")
                expect("LLSTATUS\tSaved plate 1")
                original = (path / "plate-0.lls").read_bytes()
                header, payload = original.split(b"\n", 1)
                assert header.startswith(b"LLS1 256 ")
                assert len(payload) == 2 * 4 * 256 * 256 * 4 * 4
                send("reset")
                expect("LLSTATUS\tPlate reset")
                send("load")
                expect("LLLOADED\t")
                send("setslot 2\nsave")
                expect("LLSTATUS\tSaved plate 3")
                restored = (path / "plate-2.lls").read_bytes()
                assert restored == original, "Frozen material checkpoint was not bit-identical"
                corrupted = bytearray(original)
                struct.pack_into("=f", corrupted, len(header)+1, -5.0)
                (path / "plate-1.lls").write_bytes(corrupted)
                send("setslot 1\nload")
                expect("LLSTATUS\tCheckpoint failed")
                send("setslot 3\nsave")
                expect("LLSTATUS\tSaved plate 4")
                assert (path / "plate-3.lls").read_bytes() == original, "Invalid load changed material"
                send("modamount 0.6\nmodroute 2 0\naudio 1 1 1 1 120 0 0\npause 0")
                time.sleep(2.5)
                send("quit")
                if proc.wait(timeout=args.timeout):
                    raise RuntimeError("Native helper returned nonzero")
                print("PASS: live monitor, checkpoint round trip, corrupt-state rejection, clean exit")
            except Exception:
                log.flush()
                log.seek(0)
                print(log.read().decode("utf-8", "replace"))
                raise
            finally:
                if proc.poll() is None:
                    proc.kill()
                    proc.wait()
                proc.stdin.close()
                worker.join(timeout=2)
                proc.stdout.close()

if __name__ == "__main__":
    main()
