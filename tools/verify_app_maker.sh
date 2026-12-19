#!/usr/bin/env bash
# Validate App Maker without launching ROVE, importing apps or modifying main.
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
cd "$repo"
if [[ $# -gt 1 || ( $# -eq 1 && "$1" != "--python-only" ) ]]; then
    echo "Usage: $0 [--python-only]" >&2
    exit 2
fi
echo "App Maker verification at $(git rev-parse HEAD)"
python3 -c 'import sys; assert sys.version_info >= (3, 11), "Python 3.11+ required"'
python3 -m unittest discover -s tools -p 'test_app_maker_*.py' -v
python3 -m unittest tools/app_maker_skills/test_skills.py tools/app_maker_skills/test_library.py -v
bash -n tools/install_app_maker_mac.sh
if [[ $# -eq 1 ]]; then
    echo "Python package verification complete. Rust not checked."
    exit 0
fi
command -v cargo >/dev/null || { echo "Cargo is required for Rust verification" >&2; exit 1; }
command -v rustc >/dev/null || { echo "rustc is required for Rust verification" >&2; exit 1; }
# Always use a new temporary directory for verification; an inherited Cargo
# target may belong to a production worktree. No GUI or hardware is opened.
scratch="$(mktemp -d "${TMPDIR:-/tmp}/rove-maker-verify.XXXXXXXX")"
trap 'rm -rf -- "$scratch"' EXIT
export CARGO_TARGET_DIR="$scratch/target"
export PORTAMAX_SAVES_DIR="$scratch/saves"
export PORTAMAX_SD_APPS="$scratch/apps"
export ROVE_SKILLS_DIR="$scratch/skills"
export ROVE_APP_MAKER_SANDBOX=1
mkdir -p "$PORTAMAX_SAVES_DIR" "$PORTAMAX_SD_APPS" "$ROVE_SKILLS_DIR"
rustc --version
cargo --version
# Build scripts patch vendored sources; verify only in a dedicated checkout.
test -f vendor/eurorack/plaits/dsp/fm/algorithms.cc || {
    echo "Initialize vendor submodules in this verification checkout: git submodule update --init --recursive" >&2
    exit 1
}
# Yarns needs TEST unset to retain MIDI/SysEx. Its stmlib helper header
# otherwise selects Cortex-M assembly, even on a desktop host.
# Change only the two guard lines in this disposable verification checkout.
python3 - <<'PY'
from pathlib import Path
import re
p = Path("vendor/eurorack/stmlib/dsp/dsp.h")
text = p.read_text()
for helper, return_type in (("Clip16", "int32_t"), ("Sqrt", "float")):
    pattern = rf"(?m)^#ifdef TEST(?=\s*\n\s*inline {return_type} {helper}\()"
    replacement = "#if defined(TEST) || !defined(__arm__)"
    text, count = re.subn(pattern, replacement, text)
    if count != 1 and not re.search(rf"(?m)^#if defined\(TEST\) \|\| !defined\(__arm__\)(?=\s*\n\s*inline {return_type} {helper}\()", text):
        raise SystemExit(f"Unexpected stmlib guard for {helper}; inspect pinned vendor source")
p.write_text(text)
print("Enabled portable stmlib Clip16/ClipU16 and Sqrt on non-ARM32 hosts")
PY
# Catch this exact regression before compiling the native dependency graph.
cat > "$scratch/host_dsp.cc" <<'CPP'
#include "stmlib/dsp/dsp.h"
#ifdef TEST
#error Yarns host compatibility must not enable TEST globally
#endif
int main() {
    return stmlib::Clip16(50000) == 32767 &&
           stmlib::ClipU16(-1) == 0 &&
           stmlib::Sqrt(9.0f) == 3.0f ? 0 : 1;
}
CPP
"${CXX:-c++}" -std=c++14 -I vendor/eurorack "$scratch/host_dsp.cc" -o "$scratch/host_dsp"
"$scratch/host_dsp"
cargo check --locked --example app_maker_desktop --example slint_home_live
cargo test --locked --lib maker_cartridge
cargo test --locked --lib app_maker
cargo test --locked --example app_maker_desktop
echo "App Maker source and regression checks passed; GUI/audio hardware not exercised."
