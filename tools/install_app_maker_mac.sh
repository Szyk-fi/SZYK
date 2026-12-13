#!/bin/bash
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
app="${1:-$HOME/Applications/ROVE App Maker.app}"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
printf '%s\n' "$repo" > "$app/Contents/Resources/repo.txt"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>ROVE App Maker</string>
<key>CFBundleIdentifier</key><string>fi.szyk.rove.appmaker</string>
<key>CFBundleExecutable</key><string>launch</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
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
exec cargo run --release --example slint_home_live -- --app-maker --view pixel-perfect
LAUNCH
chmod +x "$app/Contents/MacOS/launch"
echo "Installed $app (opens App Maker directly in the ROVE simulator)."
