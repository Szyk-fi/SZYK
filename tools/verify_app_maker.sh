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
cargo check --locked --example app_maker_desktop --example slint_home_live
cargo test --locked --lib maker_cartridge
cargo test --locked --lib app_maker
cargo test --locked --example app_maker_desktop
echo "App Maker source and regression checks passed; GUI/audio hardware not exercised."
