"""ScanCode backend selection; never pull images implicitly."""
import os
import pathlib
import shutil
import subprocess

IMAGE = "rove-scancode-amd64:latest"


def native_executable():
    configured = os.environ.get("ROVE_SCANCODE_EXECUTABLE")
    if configured is not None:
        candidate = pathlib.Path(configured).expanduser()
        if not candidate.is_absolute() or not candidate.is_file() or not os.access(candidate, os.X_OK):
            raise ValueError("ROVE_SCANCODE_EXECUTABLE must be an absolute executable file path")
        return str(candidate)
    on_path = shutil.which("scancode")
    if on_path:
        return on_path
    # Reuse the isolated ScanCode setup without requiring shell activation.
    candidate = pathlib.Path.home() / ".venvs/scancode/bin/scancode"
    if candidate.is_file() and os.access(candidate, os.X_OK):
        return str(candidate)
    return None


def prefix():
    mode = os.environ.get("ROVE_SCANCODE_BACKEND", "auto")
    if mode not in ("auto", "native", "docker"):
        raise ValueError("ROVE_SCANCODE_BACKEND must be auto, native or docker")
    if mode != "native" and shutil.which("docker"):
        try:
            result = subprocess.run(["docker", "image", "inspect", "--format", "{{.Id}}", IMAGE],
                                    capture_output=True, text=True, timeout=15, check=False)
        except (OSError, subprocess.TimeoutExpired) as exc:
            if mode == "docker":
                raise ValueError(f"unable to inspect local ScanCode Docker image: {exc}") from exc
        else:
            image = result.stdout.strip()
            if result.returncode == 0 and image.startswith("sha256:"):
                return ["docker", "run", "--rm", "--pull=never", "--platform", "linux/amd64",
                        "--network=none", "--cap-drop=ALL", "--security-opt=no-new-privileges"], image
    if mode == "docker":
        raise ValueError("local ScanCode Docker image unavailable")
    return [native_executable() or "scancode"], None


def version_command():
    command, image = prefix()
    return [*command, *([image] if image else []), "--version"]


def scan_command(source, output, strip_root=False):
    source = pathlib.Path(source).resolve(strict=True)
    output = pathlib.Path(output).resolve()
    command, image = prefix()
    flags = ["--license", "--copyright"]
    if strip_root:
        flags.append("--strip-root")
    if image:
        for path in (source, output.parent):
            if "," in str(path):
                raise ValueError("Docker mount paths cannot contain commas")
        return [*command, "--mount", f"type=bind,source={source},target=/input,readonly",
                "--mount", f"type=bind,source={output.parent},target=/reports",
                image, *flags, "--json-pp", "/reports/" + output.name, "/input"]
    return [*command, *flags, "--json-pp", str(output), str(source)]
