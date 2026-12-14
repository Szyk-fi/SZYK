#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."
workspace="$PWD"
usage() {
    printf '%s\n' 'Usage: bash simulator/macos/run.sh [--isolated]' \
        'Default: persistent ROVE Next preview store.' \
        '--isolated: fresh temporary lab data and build; retained for inspection.'
}
if [[ $# -gt 1 ]]; then
    usage >&2
    exit 2
fi
case "${1:-}" in
    --help|-h) usage; exit 0 ;;
    --isolated|"") ;;
    *) usage >&2; exit 2 ;;
esac
if [[ "$(uname -s)" != Darwin ]]; then
    echo "The native cartridge lab currently uses macOS system frameworks." >&2
    exit 1
fi
if [[ "${1:-}" == --isolated ]]; then
    root="$(mktemp -d "${TMPDIR:-/tmp}/rove-next-lab.XXXXXXXX")"
else
    root="$HOME/Library/Application Support/ROVE Next Preview"
fi
printf 'ROVE Next lab data: %s\n' "$root" >&2
store="$root/cartridges"
build="$root/build"
mkdir -p "$store" "$build"
cargo build --release --locked -p rove-runtime --target-dir "$build/rust"
runtime="$build/rust/release/rove-runtime"
for package in "$workspace"/cartridges/*.roveapp; do
    id="$(basename "$package" .roveapp)"
    if [[ ! -e "$store/$id-1.roveapp" && ! -L "$store/$id-1.roveapp" ]]; then
        "$runtime" cartridge install "$store" "$package"
    fi
done
xcrun swiftc -O -parse-as-library "$workspace/simulator/macos/Preview.swift" "$workspace/simulator/macos/LiveAudio.swift" "$workspace/simulator/macos/PerformanceState.swift" "$workspace/simulator/macos/MidiInput.swift" "$workspace/simulator/macos/SpectrumView.swift" "$workspace/simulator/macos/RackDraft.swift" "$workspace/simulator/macos/RackBuilder.swift" "$workspace/simulator/macos/CartridgePages.swift" "$workspace/simulator/macos/AuthorDraft.swift" "$workspace/simulator/macos/AuthorRunner.swift" "$workspace/simulator/macos/AuthorEditor.swift" "$workspace/simulator/macos/AuthorSource.swift" "$workspace/simulator/macos/CartridgeVisuals.swift" "$workspace/simulator/macos/CartridgeArtwork.swift" "$workspace/simulator/macos/ArtworkCanvas.swift" "$workspace/simulator/macos/SessionPipe.swift" "$workspace/simulator/macos/SessionStudio.swift" -o "$build/rove-preview"
exec "$build/rove-preview" "$runtime" "$store"
