#!/bin/sh
# Rebuilds the independent C++ reference runs and rewrites tests/golden/*.out.
# (c) the vendored sources are Emilie Gillet's, MIT. Run from anywhere.
set -e
cd "$(dirname "$0")/../.."
E=vendor/eurorack
OUT=target/golden
mkdir -p "$OUT"
c++ -std=c++14 -O1 -DTEST -I"$E" tools/golden/tides1_ref.cc "$E/tides/generator.cc" "$E/tides/resources.cc" "$E/stmlib/dsp/units.cc" -o "$OUT/tides1_ref"
"$OUT/tides1_ref" < tests/golden/tides1_cases.in > tests/golden/tides1.out
c++ -std=c++14 -O1 -DTEST -I"$E" tools/golden/frames_ref.cc "$E/frames/keyframer.cc" "$E/frames/poly_lfo.cc" "$E/frames/resources.cc" -o "$OUT/frames_ref"
"$OUT/frames_ref" < tests/golden/frames_cases.in > tests/golden/frames.out
[ -f tools/golden/extra.sh ] && sh tools/golden/extra.sh
echo "golden outputs rewritten"
