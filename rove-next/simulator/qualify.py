#!/usr/bin/env python3
"""ROVE functional qualification using trusted, disposable runtime workers."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import resource
import signal
import stat
import struct
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
RAM = 8 * 1024**3
GPU = 64 * 1024**2
MAX_PACKAGE = 65536
MAX_OUTPUT = 2 * 1024**2
MAX_MEDIA = 512 * 1024**2
MAX_WAV = 1_048_576 * 8 + 65_536


class Failure(RuntimeError):
    pass


def require(condition, message):
    if not condition:
        raise Failure(message)


def copy_input(source, destination, maximum):
    """Regular bounded files only; copy, never link into the lab."""
    fd = os.open(source, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as src:
        meta = os.fstat(src.fileno())
        require(stat.S_ISREG(meta.st_mode) and meta.st_size <= maximum,
                f"invalid or oversized input: {source}")
        data = src.read(maximum + 1)
    require(len(data) <= maximum, f"input too large: {source}")
    with destination.open("xb") as dst:
        dst.write(data)
    return len(data)


def stage_media(source, target):
    target.mkdir(mode=0o700)
    if source is None:
        return
    require(source.is_dir() and not source.is_symlink(), "invalid media directory")
    total = 0
    for index, asset in enumerate(sorted(source.glob("*.wav"))):
        require(index < 1024, "media count limit")
        total += copy_input(asset, target / asset.name, min(MAX_WAV, MAX_MEDIA - total))


class Worker:
    def __init__(self, executable, lab, timeout=120, emulator=()):
        require(math.isfinite(timeout) and 0 < timeout <= 120, "invalid timeout")
        self.command = [*emulator, str(executable)]
        self.lab = lab
        self.timeout = timeout
        self.emulated = bool(emulator)

    def limits(self):
        # Single-threaded POSIX supervisor; no preexec callback in a GUI process.
        def limit(kind, value):
            _, hard = resource.getrlimit(kind)
            if hard != resource.RLIM_INFINITY:
                value = min(value, hard)
            resource.setrlimit(kind, (value, value))
        limit(resource.RLIMIT_CORE, 0)
        limit(resource.RLIMIT_CPU, math.ceil(self.timeout) + 1)
        limit(resource.RLIMIT_FSIZE, MAX_OUTPUT)
        if sys.platform.startswith("linux") and not self.emulated:
            limit(resource.RLIMIT_AS, RAM)

    def run(self, args, stdin=b"", fail=False):
        require(len(stdin) <= MAX_OUTPUT, "request too large")
        env = {"HOME": str(self.lab), "TMPDIR": str(self.lab),
               "PATH": "/usr/bin:/bin", "LANG": "C",
               "ROVE_MEDIA_STORE": str(self.lab / "media")}
        with tempfile.TemporaryFile(dir=self.lab) as out, tempfile.TemporaryFile(dir=self.lab) as err:
            with subprocess.Popen([*self.command, *map(str, args)], cwd=self.lab,
                                  env=env, stdin=subprocess.PIPE, stdout=out, stderr=err,
                                  start_new_session=True, preexec_fn=self.limits) as child:
                try:
                    child.communicate(stdin, timeout=self.timeout)
                except subprocess.TimeoutExpired as error:
                    try:
                        os.killpg(child.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    child.communicate()
                    raise Failure("worker timed out") from error
                status = child.returncode
            out.seek(0)
            err.seek(0)
            stdout = out.read(MAX_OUTPUT + 1)
            stderr = err.read(MAX_OUTPUT + 1)
        require(len(stdout) < MAX_OUTPUT and len(stderr) < MAX_OUTPUT, "worker output limit")
        if fail:
            require(status != 0, f"expected worker failure: {args[0]}")
        else:
            require(status == 0, f"worker failed ({status}): {stderr.decode(errors='replace')[:2000]}")
        return stdout.decode("utf-8", errors="strict")


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def isolated_audition(executable, parent, timeout, emulator, path):
    # A fresh HOME, media copy, and working directory for every candidate.
    # No worker can leave stale state for the next audition.
    with tempfile.TemporaryDirectory(prefix="candidate-", dir=parent) as temporary:
        lab = Path(temporary).resolve()
        stage_media(parent / "media", lab / "media")
        worker = Worker(executable, lab, timeout, emulator)
        return audition(worker, path)


def profile(worker):
    lines = worker.run(["device-profile"]).splitlines()
    require(lines and lines[0] == "ROVE-DEVICE 1", "invalid profile version")
    fields = dict(line.split("=", 1) for line in lines[1:])
    expected = {"soc": "RK3588S2", "arch": "aarch64", "performance_cores": "4",
                "efficiency_cores": "4", "performance_max_mhz": "2400",
                "efficiency_max_mhz": "1800", "gpu": "Mali-G610 MC4",
                "ram_bytes": str(RAM), "gpu_lab_bytes": str(GPU), "width": "1920",
                "height": "1080", "fps": "60", "audio_rate": "48000",
                "audio_frames": "128", "audio_deadline_ns": "2666666", "pads": "16",
                "expansion_slots": "4"}
    require(len(fields) == len(lines) - 1 and all(fields.get(k) == v for k, v in expected.items()),
            "device profile differs from acceptance contract")
    return fields


def audition(worker, path):
    name = "candidate" + path.suffix
    candidate = worker.lab / name
    copy_input(path, candidate, MAX_PACKAGE)
    try:
        fingerprint = sha256(candidate)
        operation = "check" if path.suffix == ".rovesrc" else "test"
        fields = worker.run(["author", operation, candidate]).strip().split("\t")
        require(len(fields) == 6 and fields[0] == "tested" and fields[1] == "96000"
                and fields[2] in ("audio", "cv"), f"invalid audition report: {path.name}")
        peak, rms = map(float, fields[3:5])
        actions = int(fields[5])
        require(math.isfinite(peak) and 0 <= peak <= 0.950001 and math.isfinite(rms)
                and 0 <= rms <= 1 and actions >= 0, "invalid audio metrics")
        require(fields[2] != "cv" or peak == 0, "signal cartridge produced audio")
        require(sha256(candidate) == fingerprint, "worker modified candidate")
        return {"file": path.name, "sha256": fingerprint,
                "domain": fields[2], "frames": 96000,
                "peak": peak, "rms": rms, "actions": actions}
    finally:
        candidate.unlink()


def pcm(reply):
    require(reply.startswith("ok pcm1 48000 128 "), "PCM header")
    payload = bytes.fromhex(reply.split()[4])
    require(len(payload) == 1024, "PCM size")
    samples = struct.unpack("<256f", payload)
    require(all(math.isfinite(v) and abs(v) <= 1 for v in samples), "invalid PCM")
    return samples


def host_scenario(worker):
    store = worker.lab / "cartridges"
    checkpoints = worker.lab / "checkpoints"
    for name in ("reference_poly", "adsr"):
        source = ROOT / "cartridges" / (name + ".roveapp")
        worker.run(["cartridge", "install", store, source])
    args = ["host", store, checkpoints]
    commands = [
        ("launch reference_poly 1", "ok instance 0"),
        ("launch adsr 1", "ok instance 1"),
        ("set 0 gain 0.25", "ok ok"),
        ("set 1 attack 0", "ok ok"),
        ("set 1 release 0", "ok ok"),
        ("performance-target 0 1", "ok ok"),
        ("pads 60 0:100,15:127", "ok ok"),
        ("device hand-connect 0 gain 0.5", "ok ok"),
        ("device hand 500", "ok ok"),
        ("device routes", "ok device-routes 0:gain:0.5 |"),
        ("device hand-connect 0 gain -0.5", "error "),
        ("device hand 0", "error "),
        ("render-pcm", "ok pcm1 48000 128 "),
        ("device hand -", "ok ok"),
        ("render-pcm", "ok pcm1 48000 128 "),
        ("device hand-disconnect 0 gain", "ok ok"),
        ("state 0", "ok state gain=0.25"),
        ("device attach 0 42", "ok ok"),
        ("device attach 1 43", "ok ok"),
        ("device slot-signal 0 42 1 gate 1", "ok ok"),
        ("device slot-signal 1 43 1 gate 1", "error "),
        ("device slot-signal 0 999 1 gate 1", "error "),
        ("device slot-signal 0 42 1 gate NaN", "error "),
        ("device routes", "ok device-routes | 0:1:gate"),
        ("render", "ok peak "),
        ("mod-value 1 envelope", "ok mod-value "),
        ("device detach 0", "ok ok"),
        ("device slot-signal 0 42 1 gate 1", "error "),
        *[("render", "ok peak ")] * 8,
        ("mod-value 1 envelope", "ok mod-value "),
        ("device slot-signal 1 43 1 gate 1", "ok ok"),
        ("device slot-disconnect 1 43 1 gate", "ok ok"),
        ("device routes", "ok device-routes |"),
        ("device detach 1", "ok ok"),
        ("device gpu-allocate 1 1920 1080 3", "ok ok"),
        ("device gpu-clear 1 127", "ok ok"),
        ("device gpu-allocate 2 1920 1080 3", "ok ok"),
        ("device gpu-allocate 3 1920 1080 3", "error "),
        ("device gpu-allocate 1 1 1 1", "error "),
        ("device gpu-allocate 4 0 1080 3", "error "),
        ("device gpu-allocate 4 4294967295 4294967295 4", "error "),
        ("resource-detail", "ok resource-detail "),
        ("device gpu-release 2", "ok ok"),
        ("device gpu-release 2", "error "),
        ("device gpu-allocate 3 1920 1080 3", "ok ok"),
        ("device gpu-release 3", "ok ok"),
        ("save-recovery", "ok ok"),
    ]
    # Deliberately terminate the worker through its existing oversized request
    # guard after a recovery snapshot. No production fault-injection command.
    raw = ("\n".join(c for c, _ in commands) + "\n" + "x" * 4097 + "\n").encode()
    replies = worker.run(args, raw, fail=True).splitlines()
    require(len(replies) == len(commands), "worker stopped before recovery checkpoint")
    envelope = []
    for (command, prefix), reply in zip(commands, replies):
        require(reply.startswith(prefix), f"{command}: {reply[:120]}")
        if command == "render-pcm":
            require(any(v != 0 for v in pcm(reply)), "performance produced silence")
        if command == "resource-detail":
            require(int(reply.split()[4]) == 49_766_400, "GPU accounting mismatch")
        if command == "mod-value 1 envelope":
            envelope.append(float(reply.split()[2]))
    require(len(envelope) == 2 and envelope[0] > 0.01 and 0 <= envelope[1] < 0.001,
            "expansion removal did not release its envelope")
    restored = worker.run(args, b"load-recovery\nstate 0\nperformance-routes\ndevice status\nresource-detail\nrender-pcm\nquit\n").splitlines()
    require(len(restored) == 6 and restored[0] == "ok ok"
            and restored[1] == "ok state gain=0.25"
            and restored[2] == "ok performance-routes 0:0"
            and restored[3] == "ok device - - - - -"
            and int(restored[4].split()[4]) == 0,
            "recovery retained transient state or lost settings")
    require(all(v == 0 for v in pcm(restored[5])), "recovered held notes")
    return {"commands": len(commands), "forced_protocol_exit": True,
            "recovery": True, "virtual_gpu_limit": True, "peripheral_ownership": True}


def require_arm64_elf(executable):
    with executable.open("rb") as binary:
        header = binary.read(20)
    require(len(header) == 20 and header[:6] == b"\x7fELF\x02\x01"
            and int.from_bytes(header[18:20], "little") == 183,
            "target executable must be a little-endian AArch64 ELF64 binary")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtime", type=Path, default=ROOT / "target/release/rove-runtime")
    inputs = parser.add_mutually_exclusive_group()
    inputs.add_argument("--candidate", type=Path, help="test one .roveapp or .rovesrc")
    inputs.add_argument("--host-only", action="store_true", help="run the host recovery scenario only")
    parser.add_argument("--media-dir", type=Path, help="explicit WAV assets to copy into the lab")
    parser.add_argument("--timeout", type=float, default=120)
    parser.add_argument("--require-arm64", action="store_true")
    parser.add_argument("--qemu", type=Path, help="optional qemu-aarch64 executable")
    parser.add_argument("--sysroot", type=Path)
    parser.add_argument("--report", type=Path, help="create-only JSON report")
    options = parser.parse_args()
    executable = options.runtime.resolve(strict=True)
    if options.require_arm64 or options.qemu:
        require_arm64_elf(executable)
    require(not options.sysroot or options.qemu, "--sysroot requires --qemu")
    emulator = [str(options.qemu.resolve(strict=True))] if options.qemu else []
    if options.sysroot:
        emulator += ["-L", str(options.sysroot.resolve(strict=True))]
    with tempfile.TemporaryDirectory(prefix="rove-qualify-") as temporary:
        lab = Path(temporary).resolve()
        stage_media(options.media_dir, lab / "media")
        worker = Worker(executable, lab, options.timeout, emulator)
        report = {"schema": 2, "runtime_sha256": sha256(executable),
                  "profile": profile(worker), "arm64_elf_checked": bool(options.require_arm64 or options.qemu),
                  "emulated": bool(emulator), "hardware_timing_qualified": False, "auditions": []}
        if options.candidate:
            require(options.candidate.suffix in (".roveapp", ".rovesrc"), "unsupported candidate type")
            paths = [options.candidate]
        elif options.host_only:
            paths = []
        else:
            paths = sorted((ROOT / "cartridges").glob("*.roveapp"))
            paths += sorted((ROOT / "app-maker/examples").glob("*.rovesrc"))
            require(bool(paths), "empty catalogue")
        for path in paths:
            report["auditions"].append(isolated_audition(
                executable, lab, options.timeout, emulator, path))
        if not options.candidate:
            report["host"] = host_scenario(worker)
    result = json.dumps(report, indent=2, allow_nan=False) + "\n"
    if options.report:
        with options.report.open("x", encoding="utf-8") as output:
            output.write(result)
    print(result, end="")


if __name__ == "__main__":
    try:
        main()
    except (Failure, OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"Qualification failed: {error}", file=sys.stderr)
        sys.exit(1)
