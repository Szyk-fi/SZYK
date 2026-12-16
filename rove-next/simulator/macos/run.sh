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
printf 'Building Rust runtime...\n' >&2
cargo build --release --locked -p rove-runtime --target-dir "$build/rust"
runtime="$build/rust/release/rove-runtime"
for package in "$workspace"/cartridges/*.roveapp; do
    # Source names may include release suffixes. Installed identity is
    # defined by the manifest, not by the source filename.
    id="$(awk 'NR == 2 && $1 == "id" && NF == 2 { print $2 }' "$package")"
    release="$(awk 'NR == 3 && $1 == "release" && NF == 2 { print $2 }' "$package")"
    if [[ ! "$id" =~ ^[a-zA-Z0-9_-]+$ || ! "$release" =~ ^[1-9][0-9]*$ ]]; then
        printf 'Invalid cartridge identity: %s\n' "$package" >&2
        exit 1
    fi
    if [[ ! -e "$store/$id-$release.roveapp" && ! -L "$store/$id-$release.roveapp" ]]; then
        ROVE_MEDIA_STORE="$root/media" "$runtime" cartridge install "$store" "$package"
    fi
done
app="$build/ROVE Next.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$workspace/simulator/macos/Info.plist" "$app/Contents/Info.plist"
# Cache only the native binary, never a package, preset or runtime state.
# Source content, compiler version, SDK and architecture all enter the key.
sources=("$workspace/simulator/macos/LibraryIndex.swift" "$workspace/simulator/macos/LibraryBrowser.swift" "$workspace/simulator/macos/LibraryPreviewWorker.swift" "$workspace/simulator/macos/LibraryPreviewSheet.swift" "$workspace/simulator/macos/LibraryPresets.swift" "$workspace/simulator/macos/Preview.swift" "$workspace/simulator/macos/LiveAudio.swift" "$workspace/simulator/macos/PerformanceState.swift" "$workspace/simulator/macos/MidiInput.swift" "$workspace/simulator/macos/SpectrumView.swift" "$workspace/simulator/macos/RackDraft.swift" "$workspace/simulator/macos/RackBuilder.swift" "$workspace/simulator/macos/CartridgePages.swift" "$workspace/simulator/macos/AuthorDraft.swift" "$workspace/simulator/macos/AuthorRunner.swift" "$workspace/simulator/macos/AuthorWorker.swift" "$workspace/simulator/macos/AuthorEditor.swift" "$workspace/simulator/macos/AuthorAssetEditor.swift" "$workspace/simulator/macos/PlaitsLayerPicker.swift" "$workspace/simulator/macos/SpeechPhraseEditor.swift" "$workspace/simulator/macos/AuthorSource.swift" "$workspace/simulator/macos/CartridgeVisuals.swift" "$workspace/simulator/macos/CartridgeArtwork.swift" "$workspace/simulator/macos/ArtworkCanvas.swift" "$workspace/simulator/macos/SessionPipe.swift" "$workspace/simulator/macos/SessionStudio.swift" "$workspace/simulator/macos/SampleBankDraft.swift" "$workspace/simulator/macos/SamplerStudio.swift" "$workspace/simulator/macos/RhythmDraft.swift" "$workspace/simulator/macos/RhythmStudio.swift")
cache="$HOME/Library/Caches/ROVE Next Preview/native"
mkdir -p "$cache"
key="$({
    xcrun swiftc --version
    xcrun --show-sdk-path
    xcrun --show-sdk-version
    uname -m
    printf '%s\n' '-Onone -parse-as-library'
    for source in "${sources[@]}" "$workspace/simulator/macos/Info.plist"; do
        shasum -a 256 "$source"
    done
} | shasum -a 256 | cut -d ' ' -f 1)"
cached="$cache/$key"
if [[ ! -x "$cached" ]]; then
    printf 'Building native window and icon...\n' >&2
    stage="$(mktemp -d "$cache/.compile.XXXXXXXX")"
    trap 'rm -rf "$stage"' EXIT
    xcrun swiftc -Onone -parse-as-library "${sources[@]}" -o "$stage/rove-preview"
    # Publish a complete binary; concurrent builds of the same key are harmless.
    mv -f "$stage/rove-preview" "$cached"
    rmdir "$stage"
    trap - EXIT
else
    printf 'Reusing cached native window build...\n' >&2
fi
cp "$cached" "$app/Contents/MacOS/rove-preview"
log="$root/startup.log"
printf 'Opening ROVE Next.app; startup log: %s\n' "$log" >&2
open -n -W -a "$app" --stdout "$log" --stderr "$log" --args "$runtime" "$store"
printf 'ROVE Next closed; startup log: %s\n' "$log" >&2
