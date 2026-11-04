#!/bin/sh
# Rebuilds the independent C++ reference for the Tides Parasite and rewrites tests/golden/tides1p.out.
# (c) the vendored sources are Emilie Gillet's and Matthias Puech's, MIT.
set -e
cd "$(dirname "$0")/../.."
E=vendor/eurorack
P=vendor/alt/parasites
OUT=target/golden
mkdir -p "$OUT"
c++ -std=c++14 -O3 -w -DTEST -Dtides=ptides -Dstmlib=pstmlib -I"$E" -I"$P" tools/golden/tides1p_ref.cc "$P/ptides/generator.cc" "$P/ptides/resources.cc" "$P/pstmlib/dsp/units.cc" "$P/pstmlib/utils/random.cc" -o "$OUT/tides1p_ref"
"$OUT/tides1p_ref" < tests/golden/tides1p_cases.in > tests/golden/tides1p.out
echo "tides1p golden output rewritten"
