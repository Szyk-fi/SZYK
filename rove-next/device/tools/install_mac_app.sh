#!/bin/bash
# Put ROVE.app in ~/Applications: a double-clickable launcher for the device
# app in this checkout, with its own icon. It builds a release binary first
# when the sources are newer, then starts it; output goes to
# ~/Library/Logs/ROVE/rove.log. Run it again after moving the checkout.
#
# Needs: cargo, and ImageMagick (`magick`) plus iconutil for the icon. Without
# magick the app still installs, with the default icon.
set -euo pipefail

device="$(cd "$(dirname "$0")/.." && pwd)"
app="$HOME/Applications/ROVE.app"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
printf '%s\n' "$device" > "$app/Contents/Resources/device.txt"

cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>ROVE</string>
    <key>CFBundleDisplayName</key><string>ROVE</string>
    <key>CFBundleIdentifier</key><string>fi.szyk.rove</string>
    <key>CFBundleExecutable</key><string>launch</string>
    <key>CFBundleIconFile</key><string>ROVE</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>0.1</string>
    <key>LSMinimumSystemVersion</key><string>12.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSMicrophoneUsageDescription</key><string>ROVE listens to its audio inputs.</string>
</dict>
</plist>
PLIST

cat > "$app/Contents/MacOS/launch" <<'LAUNCH'
#!/bin/bash
set -uo pipefail
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
device="$(cat "$(dirname "$0")/../Resources/device.txt")"
mkdir -p "$HOME/Library/Logs/ROVE"
log="$HOME/Library/Logs/ROVE/rove.log"
{
    echo "=== ROVE $(date)"
    cd "$device" || exit 1
    # cargo decides whether anything changed; an up-to-date build is quick.
    if ! cargo build --release --bin rove-device; then
        /usr/bin/osascript -e 'display alert "ROVE could not build" message "See ~/Library/Logs/ROVE/rove.log."'
        exit 1
    fi
    target="$(cargo metadata --format-version 1 --no-deps | /usr/bin/python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"
    exec "$target/release/rove-device"
} >> "$log" 2>&1
LAUNCH
chmod +x "$app/Contents/MacOS/launch"

# Icon: the 4x4 pad grid on a dark rounded square, one pad lit.
if command -v magick >/dev/null && command -v iconutil >/dev/null; then
    base="$work/base.png"
    draw=(-fill '#0d0f12' -draw 'roundrectangle 64,64 960,960 200,200')
    for row in 0 1 2 3; do
        for col in 0 1 2 3; do
            x=$((232 + col * 150)); y=$((232 + row * 150))
            colour='#23272e'
            if [[ $row == 1 && $col == 2 ]]; then colour='#39d0d8'; fi
            if [[ $row == 3 && $col == 0 ]]; then colour='#ffb547'; fi
            draw+=(-fill "$colour" -draw "roundrectangle $x,$y $((x + 110)),$((y + 110)) 22,22")
        done
    done
    magick -size 1024x1024 xc:none "${draw[@]}" "$base"
    set_dir="$work/ROVE.iconset"
    mkdir -p "$set_dir"
    for size in 16 32 128 256 512; do
        magick "$base" -resize "${size}x${size}" "$set_dir/icon_${size}x${size}.png"
        magick "$base" -resize "$((size * 2))x$((size * 2))" "$set_dir/icon_${size}x${size}@2x.png"
    done
    iconutil -c icns "$set_dir" -o "$app/Contents/Resources/ROVE.icns"
fi

# Finder caches icons; touching the bundle makes it look again.
touch "$app"
echo "Installed $app (runs $device)"
