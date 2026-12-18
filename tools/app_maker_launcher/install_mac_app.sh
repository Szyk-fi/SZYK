#!/bin/bash
# Makes "ROVE App Maker.app" in /Applications (or ~/Applications if that is not writable): double-click it
# and a Terminal window runs tools/app_maker_launcher/run.sh from THIS checkout (Ollama, the skills folder,
# the sim), so the build and any problem stay visible. Run it again after moving the checkout.
set -eu
REPO="$(cd "$(dirname "$0")/../.." && pwd)"
DEST=/Applications
[ -w "$DEST" ] || DEST="$HOME/Applications"
mkdir -p "$DEST"
APP="$DEST/ROVE App Maker.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>ROVE App Maker</string>
  <key>CFBundleIdentifier</key><string>fi.szyk.rove.appmaker</string>
  <key>CFBundleExecutable</key><string>launch</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>1.0</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
</dict></plist>
PLIST
cat > "$APP/Contents/MacOS/launch" <<LAUNCH
#!/bin/bash
osascript -e 'tell application "Terminal" to activate' -e 'tell application "Terminal" to do script "\\"$REPO/tools/app_maker_launcher/run.sh\\""'
LAUNCH
chmod +x "$APP/Contents/MacOS/launch" "$REPO/tools/app_maker_launcher/run.sh"
echo "made $APP"
echo "it runs $REPO/tools/app_maker_launcher/run.sh"
