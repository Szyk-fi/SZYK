#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ "${1:-}" == "--arm64" ]]; then
    shift
    cargo check --workspace --all-targets --locked --target aarch64-unknown-linux-gnu
    cargo build --release --locked -p rove-runtime --target-dir target --target aarch64-unknown-linux-gnu
    python3 -B simulator/qualify.py --runtime target/aarch64-unknown-linux-gnu/release/rove-runtime --require-arm64 "$@"
else
    python3 -B simulator/test_qualify.py
    python3 harness/check.py fast
    python3 harness/check.py full
    cargo build --release --locked -p rove-runtime --target-dir target
    python3 -B simulator/qualify.py "$@"
fi
