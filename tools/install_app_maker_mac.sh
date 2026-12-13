#!/bin/bash
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
app="${1:-$HOME/Applications/ROVE App Maker.app}"
cd "$repo"
# Do not share the main ROVE build target, even when the shell exports one.
export CARGO_TARGET_DIR="$HOME/Library/Application Support/SZYK/ROVE App Maker/Build"
mkdir -p "$CARGO_TARGET_DIR"
target="$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"
cargo build --release --example app_maker_desktop
binary="$target/release/examples/app_maker_desktop"
test -x "$binary"
# Render the bundled icon in temporary storage before changing the app bundle.
icon_tmp="$(mktemp -d "${TMPDIR:-/tmp}/rove-maker-icon.XXXXXXXX")"
trap 'rm -rf -- "$icon_tmp"' EXIT
python3 tools/app_maker_icon.py "$icon_tmp/AppMaker.iconset" --iconset
/usr/bin/iconutil -c icns "$icon_tmp/AppMaker.iconset" -o "$icon_tmp/AppMaker.icns"
test -s "$icon_tmp/AppMaker.icns"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$icon_tmp/AppMaker.icns" "$app/Contents/Resources/AppMaker.icns"
printf '%s\n' "$binary" > "$app/Contents/Resources/binary.txt"
printf '%s\n' "$repo" > "$app/Contents/Resources/repo.txt"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>ROVE App Maker</string>
<key>CFBundleIdentifier</key><string>fi.szyk.rove.appmaker</string>
<key>CFBundleExecutable</key><string>launch</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>2</string>
<key>CFBundleIconFile</key><string>AppMaker.icns</string>
</dict></plist>
PLIST
cat > "$app/Contents/MacOS/launch" <<'LAUNCH'
#!/bin/bash
set -euo pipefail
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
repo="$(cat "$(dirname "$0")/../Resources/repo.txt")"
mkdir -p "$HOME/Library/Logs/ROVE"
exec >> "$HOME/Library/Logs/ROVE/app-maker.log" 2>&1
cd "$repo"
binary="$(cat "$(dirname "$0")/../Resources/binary.txt")"
if [[ ! -x "$binary" ]]; then
    /usr/bin/osascript -e 'display alert "ROVE executable missing" message "Run the App Maker installer from the repository again."'
    exit 1
fi
if ! "$binary"; then
    /usr/bin/osascript -e 'display alert "ROVE startup failed" message "See ~/Library/Logs/ROVE/app-maker.log for details."'
    exit 1
fi
LAUNCH
chmod +x "$app/Contents/MacOS/launch"
/usr/bin/plutil -lint "$app/Contents/Info.plist"
touch "$app"
echo "Installed $app (isolated App Maker desktop sandbox)."
if ! python3 -c "import tomllib" 2>/dev/null; then
    echo "App Library save/import requires Python 3.11+ on PATH." >&2
fi
