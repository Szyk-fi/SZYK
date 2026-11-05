#!/bin/sh
# Rebuilds the independent C++ reference for Plaits Palette and rewrites tests/golden/plaits_palette.out. Compiled with -O3 like
# the bridge. The sources are Lyle Mills' and Rubato Audio's (the fork) and Emilie Gillet's, MIT (vendor/alt/palette/NOTICE.md).
set -e
cd "$(dirname "$0")/../.."
OUT=target/golden
mkdir -p "$OUT"
SRC=$(grep -v '^#' vendor/bridge/plaits_palette.sources | sed 's#^#vendor/eurorack/#')
c++ -std=c++14 -O3 -w -DTEST -Dplaits=pplaits -Dstmlib=pstmlib -Wno-c++11-narrowing -Ivendor/eurorack -Ivendor/alt/palette tools/golden/plaits_palette_ref.cc $SRC -o "$OUT/plaits_palette_ref"
"$OUT/plaits_palette_ref" < tests/golden/plaits_palette_cases.in > tests/golden/plaits_palette.out
echo "plaits_palette golden output rewritten"
