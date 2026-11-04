#!/bin/sh
# Rebuilds the independent C++ reference for Sheep (Tides built with WAVETABLE_HACK) and rewrites
# tests/golden/tides1s.out. Reuses tides1_ref.cc (the driver does not change; only the generator does).
# (c) the vendored sources are Emilie Gillet's, MIT.
set -e
cd "$(dirname "$0")/../.."
E=vendor/eurorack
OUT=target/golden
mkdir -p "$OUT"
c++ -std=c++14 -O3 -w -DTEST -DWAVETABLE_HACK -I"$E" tools/golden/tides1_ref.cc "$E/tides/generator.cc" "$E/tides/resources.cc" "$E/stmlib/dsp/units.cc" "$E/stmlib/utils/random.cc" -o "$OUT/tides1s_ref"
"$OUT/tides1s_ref" < tests/golden/tides1s_cases.in > tests/golden/tides1s.out
echo "tides1s golden output rewritten"
