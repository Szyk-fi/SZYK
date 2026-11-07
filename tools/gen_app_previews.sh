#!/bin/sh
# Regenerates assets/app_previews/<app id>.png: the picture the launcher shows in its right-hand pane for the
# highlighted app. Each one is the live app's own play screen (the real Slint UI at 800x480, via
# `--render-display` with PORTAMAX_PREVIEWS_ONLY=1), shrunk to 400x240 and palette-quantised.
# Run it after any change to an app's screen or flavour, then commit assets/app_previews.
#   tools/gen_app_previews.sh              every app
#   tools/gen_app_previews.sh sorter,keys  only these (ids or names, comma separated)
cd "$(dirname "$0")/.." || exit 1
OUT="$(mktemp -d "${TMPDIR:-/tmp}/app-previews.XXXXXX")"
if [ -n "$1" ]; then export PORTAMAX_RENDER_APP="$1"; fi
PORTAMAX_PREVIEWS_ONLY=1 cargo run --release --example slint_home_live -- --render-display "$OUT" >/dev/null || exit 1
python3 tools/make_app_previews.py "$OUT" assets/app_previews && rm -rf "$OUT"
