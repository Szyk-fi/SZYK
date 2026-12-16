# ScanCode Docker backend

The accelerator prefers the locally built rove-scancode-amd64:latest image
when Docker can inspect it. It runs the inspected image ID, never pulls an
image implicitly, disables networking and drops capabilities. The pinned
source snapshot is mounted read-only and the external report directory is
mounted writable. The scanner command records the image ID for audit evidence.
Native ScanCode remains supported. Set ROVE_SCANCODE_BACKEND=docker to require
the container or =native to require the native executable. Native lookup
uses an explicit `ROVE_SCANCODE_EXECUTABLE` absolute executable path, then
PATH, then `~/.venvs/scancode/bin/scancode`. In auto mode an unavailable or
timed-out Docker inspection falls back to native; forcing Docker instead
reports the inspection failure. No image is pulled.

Run from rove-next:

    ROVE_SCANCODE_BACKEND=docker python3 tools/dsp_smoke.py

The Docker engine must be running and its file sharing must permit the
temporary snapshot and report paths. AMD64 emulation may be slower.
A successful scan is evidence, not license clearance. No production
dependencies or harness rules are changed.
