#!/usr/bin/env bash
# Builds the Liquid Light projector (tools/liquid-light/build/rove-liquid-light).
# Needs cmake, a C++17 compiler, SDL2 and OpenGL. macOS: brew install cmake sdl2.
# Debian/Ubuntu: apt install cmake g++ libsdl2-dev libgl-dev.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
cmake -S "$here" -B "$here/build" -DCMAKE_BUILD_TYPE=Release
cmake --build "$here/build" --parallel
echo "built: $here/build/rove-liquid-light"
