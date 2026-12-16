"""ScanCode backend selection; never pull images implicitly."""
import os
import pathlib
import shutil
import subprocess

IMAGE = "rove-scancode-amd64:latest"


def prefix():
    mode = os.environ.get("ROVE_SCANCODE_BACKEND", "auto")
    if mode not in ("auto", "native", "docker"):
        raise ValueError("ROVE_SCANCODE_BACKEND must be auto, native or docker")
    if mode != "native" and shutil.which("docker"):
        result = subprocess.run(["docker", "image", "inspect", "--format", "{{.Id}}", IMAGE],
                                capture_output=True, text=True, timeout=15, check=False)
        image = result.stdout.strip()
        if result.returncode == 0 and image.startswith("sha256:"):
            return ["docker", "run", "--rm", "--pull=never", "--platform", "linux/amd64",
                    "--network=none", "--cap-drop=ALL", "--security-opt=no-new-privileges"], image
    if mode == "docker":
        raise ValueError("local ScanCode Docker image unavailable")
    return ["scancode"], None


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
