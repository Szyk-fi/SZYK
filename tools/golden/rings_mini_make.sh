#!/bin/sh
# Rebuilds the independent C++ reference for Rings Mini-Elements and rewrites tests/golden/rings_mini.out (-O3, like the
# bridge). The sources are Lyle Mills' and Emilie Gillet's, MIT.
set -e
cd "$(dirname "$0")/../.."
OUT=target/golden
mkdir -p "$OUT"
SRC=$(grep -v '^#' vendor/bridge/rings_mini.sources | sed 's#^#vendor/eurorack/#')
c++ -std=c++14 -O3 -w -DTEST -Drings=mrings -Dstmlib=mstmlib -Ivendor/eurorack -Ivendor/alt/mini_elements tools/golden/rings_mini_ref.cc $SRC -o "$OUT/rings_mini_ref"
"$OUT/rings_mini_ref" < tests/golden/rings_mini_cases.in > tests/golden/rings_mini.out
echo "rings_mini golden output rewritten"
