#!/bin/bash
# Test the real launch script's path/argument behavior, not audio or Swift.
# Stand-ins never compile or access devices; CI separately checks native code.
set -euo pipefail
launcher="$(cd "$(dirname "$0")" && pwd)/run.sh"
fixture="$(mktemp -d)"
trap 'rm -rf "$fixture"' EXIT
export HOME="$fixture/home" TMPDIR="$fixture/tmp"
mkdir -p "$HOME" "$TMPDIR" "$fixture/bin"
export PATH="$fixture/bin:$PATH"

cat > "$fixture/bin/uname" <<'STUB'
#!/bin/bash
if [[ "${1:-}" == -m ]]; then printf 'arm64\n'; else printf 'Darwin\n'; fi
STUB
cat > "$fixture/bin/cargo" <<'STUB'
#!/bin/bash
set -eu
while [[ "$1" != --target-dir ]]; do shift; done
target="$2"
mkdir -p "$target/release"
cat > "$target/release/rove-runtime" <<'RUNTIME'
#!/bin/bash
set -eu
[[ "$1" == cartridge && "$2" == install ]]
id="$(awk 'NR == 2 && $1 == "id" { print $2 }' "$4")"
release="$(awk 'NR == 3 && $1 == "release" { print $2 }' "$4")"
cp "$4" "$3/$id-$release.roveapp"
RUNTIME
chmod +x "$target/release/rove-runtime"
STUB
cat > "$fixture/bin/xcrun" <<'STUB'
#!/bin/bash
set -eu
case "$*" in
    "swiftc --version") printf '%s\n' "${ROVE_TEST_COMPILER:-Swift test version}"; exit 0 ;;
    "--show-sdk-path") printf '/test/sdk\n'; exit 0 ;;
    "--show-sdk-version") printf '26.0\n'; exit 0 ;;
esac
printf 'compile\n' >> "$HOME/compile-count"
while [[ "$1" != -o ]]; do shift; done
cat > "$2" <<'PREVIEW'
#!/bin/bash
set -eu
[[ -x "$1" && -d "$2" ]]
printf '%s\n' "$2"
PREVIEW
chmod +x "$2"
STUB
cat > "$fixture/bin/open" <<'STUB'
#!/bin/bash
set -eu
[[ "$1" == -n && "$2" == -W && "$3" == -a ]]
app="$4"
[[ -f "$app/Contents/Info.plist" ]]
[[ "$5" == --stdout && "$7" == --stderr && "$9" == --args ]]
[[ "$6" == "$8" ]]
touch "$6"
"$app/Contents/MacOS/rove-preview" "${10}" "${11}"
STUB
chmod +x "$fixture/bin/"*

default="$HOME/Library/Application Support/ROVE Next Preview/cartridges"
[[ "$(bash "$launcher")" == "$default" ]]
[[ -f "$default/reference_poly-1.roveapp" ]]
printf 'sentinel\n' > "$default/reference_poly-1.roveapp"
printf 'user preset\n' > "$default/../keep.txt"

first="$(bash "$launcher" --isolated)"
second="$(bash "$launcher" --isolated)"
[[ "$first" != "$second" && "$first" != "$default" && "$second" != "$default" ]]
for store in "$first" "$second"; do
    case "$store" in "$TMPDIR"/rove-next-lab.*/cartridges) ;; *) exit 1 ;; esac
    [[ -f "$store/reference_poly-1.roveapp" ]]
    [[ -x "$store/../build/ROVE Next.app/Contents/MacOS/rove-preview" ]]
    [[ -f "$store/../startup.log" ]]
    [[ "$(cat "$store/reference_poly-1.roveapp")" != sentinel ]]
done
[[ "$(cat "$default/reference_poly-1.roveapp")" == sentinel ]]
[[ "$(cat "$default/../keep.txt")" == 'user preset' ]]
[[ "$(wc -l < "$HOME/compile-count" | tr -d ' ')" == 1 ]]
ROVE_TEST_COMPILER="Swift changed" bash "$launcher" --isolated >/dev/null
[[ "$(wc -l < "$HOME/compile-count" | tr -d ' ')" == 2 ]]
printf 'first run only\n' > "$first/../draft.txt"
[[ ! -e "$second/../draft.txt" ]]
bash "$launcher" --help >/dev/null
if bash "$launcher" --unknown >/dev/null 2>&1; then exit 1; fi
if bash "$launcher" --isolated extra >/dev/null 2>&1; then exit 1; fi
printf 'Default and isolated launch paths verified.\n'
