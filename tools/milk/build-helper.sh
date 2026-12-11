#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
deps="${ROVE_MILK_DEPS:-$HOME/.cache/rove-milk}"
prefix="$deps/install"
mkdir -p "$deps"
if [[ ! -d "$deps/projectm/.git" ]]; then
  git clone --depth 1 --branch v4.1.8 --recurse-submodules https://github.com/projectM-visualizer/projectm.git "$deps/projectm"
fi
if [[ "$(git -C "$deps/projectm" describe --tags --exact-match 2>/dev/null || true)" != "v4.1.8" ]]; then
  echo "Expected projectM v4.1.8 in $deps/projectm; choose a fresh ROVE_MILK_DEPS directory." >&2
  exit 1
fi
cmake -S "$deps/projectm" -B "$deps/projectm-build" \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$prefix" \
  -DENABLE_SYSTEM_PROJECTM_EVAL=OFF -DENABLE_INSTALL=ON \
  -DBUILD_SHARED_LIBS=ON -DENABLE_PLAYLIST=OFF -DENABLE_SDL_UI=OFF
cmake --build "$deps/projectm-build" --parallel 4
cmake --install "$deps/projectm-build"
search="$prefix"
if command -v brew >/dev/null 2>&1; then
  search="$search;$(brew --prefix);$(brew --prefix sdl2)"
fi
cmake -S "$here" -B "$here/build" -DCMAKE_BUILD_TYPE=Release -DCMAKE_PREFIX_PATH="$search"
cmake --build "$here/build" --parallel 4
echo "MILK helper: $here/build/rove-milk"
