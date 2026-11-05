#!/bin/sh
# Rebuilds the independent C++ reference for Dead Man's Catch and rewrites tests/golden/peaks_dmc.out. Compiled with -O3
# like the bridge (some of these processors have optimisation-dependent undefined behaviour). The sources are Tim
# Churches' and Emilie Gillet's, MIT.
set -e
cd "$(dirname "$0")/../.."
D=vendor/alt/dmc
OUT=target/golden
mkdir -p "$OUT"
SRC=$(grep -v '^#' vendor/bridge/peaks_dmc.sources | sed 's#^#vendor/eurorack/#')
c++ -std=c++14 -O3 -w -DTEST -Dpeaks=dpeaks -Dstmlib=dstmlib -Ivendor/eurorack -I"$D" tools/golden/peaks_dmc_ref.cc $SRC -o "$OUT/peaks_dmc_ref"
"$OUT/peaks_dmc_ref" < tests/golden/peaks_dmc_cases.in > tests/golden/peaks_dmc.out
echo "peaks_dmc golden output rewritten"
