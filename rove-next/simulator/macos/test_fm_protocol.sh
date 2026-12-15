#!/bin/bash
# Compile the production Foundation-only state models, without launching audio.
set -euo pipefail
root="$(cd "$(dirname "$0")" && pwd)"
temp="$(mktemp -d)"
trap 'rm -rf "$temp"' EXIT
# The session process and artwork parser depend on the macOS UI; this
# contiguous section of the real source has no UI or process dependencies.
awk '/^struct IntegerControlRange \{/{copy=1} /^struct SessionViewInfo \{/{copy=0} copy' \
    "$root/SessionPipe.swift" > "$temp/Models.swift"
swiftc -parse-as-library "$temp/Models.swift" "$root/FmProtocolTests.swift" -o "$temp/fm-tests"
"$temp/fm-tests"
