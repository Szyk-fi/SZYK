#!/bin/bash
# Starts everything App Maker needs, then the ROVE sim: the Ollama server (and the model, pulled once),
# the skills folder on the expansion drive, and slint_home_live. Used by "ROVE App Maker.app" (see
# install_mac_app.sh) and fine to run by hand. Settings, all optional:
#   ROVE_OLLAMA_MODEL  default qwen2.5-coder:7b
#   ROVE_OLLAMA_HOST   default http://127.0.0.1:11434
#   ROVE_SKILLS_DIR    default /Volumes/Modulade/Modulade/rove-skills (the external drive), else saves/app_maker/skills
set -u
REPO="$(cd "$(dirname "$0")/../.." && pwd)"
export ROVE_OLLAMA_MODEL="${ROVE_OLLAMA_MODEL:-qwen2.5-coder:7b}"
export ROVE_OLLAMA_HOST="${ROVE_OLLAMA_HOST:-http://127.0.0.1:11434}"
if [ -z "${ROVE_SKILLS_DIR:-}" ]; then
  if [ -d /Volumes/Modulade/Modulade ]; then
    ROVE_SKILLS_DIR=/Volumes/Modulade/Modulade/rove-skills
  else
    ROVE_SKILLS_DIR="$REPO/saves/app_maker/skills"
  fi
fi
export ROVE_SKILLS_DIR
mkdir -p "$ROVE_SKILLS_DIR"
PATH="/opt/homebrew/bin:/usr/local/bin:$HOME/.cargo/bin:$PATH"

up() { curl -sf "$ROVE_OLLAMA_HOST/api/version" >/dev/null 2>&1; }

echo "== ROVE App Maker"
echo "repo:   $REPO"
echo "skills: $ROVE_SKILLS_DIR"
if up; then
  echo "ollama: already running"
elif command -v ollama >/dev/null 2>&1; then
  echo "ollama: starting"
  if [ -d /Applications/Ollama.app ]; then
    open -g -a Ollama
  else
    nohup ollama serve >"$HOME/Library/Logs/rove-ollama.log" 2>&1 &
  fi
  for _ in $(seq 1 30); do up && break; sleep 1; done
  up && echo "ollama: up" || echo "ollama: did not start (App Maker still works; ASK OLLAMA and LEARN need it)"
else
  echo "ollama: not installed (brew install ollama); App Maker still works without it"
fi
if up && ! ollama list 2>/dev/null | awk '{print $1}' | grep -qx "$ROVE_OLLAMA_MODEL"; then
  echo "ollama: pulling $ROVE_OLLAMA_MODEL (once)"
  ollama pull "$ROVE_OLLAMA_MODEL"
fi
cd "$REPO" || exit 1
echo "sim:    building and starting (App Maker is under Utilities)"
exec cargo run --release --example slint_home_live
