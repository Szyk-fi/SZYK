#!/bin/sh
# Rebuilds the independent C++ reference for qiemem's Stages firmware and rewrites tests/golden/qstages.out. Compiled with
# -O3 like the bridge. The sources are Bryan Head's, joeSeggiola's and Emilie Gillet's, MIT.
set -e
cd "$(dirname "$0")/../.."
OUT=target/golden
mkdir -p "$OUT"
SRC=$(grep -v '^#' vendor/bridge/qstages.sources | sed 's#^#vendor/eurorack/#')
c++ -std=c++14 -O3 -w -DTEST -Dstages=qstages -Dstmlib=qstmlib -Dtides=qtides -Dplaits=qplaits -Ivendor/eurorack -Ivendor/alt/qstages tools/golden/qstages_ref.cc $SRC -o "$OUT/qstages_ref"
"$OUT/qstages_ref" < tests/golden/qstages_cases.in > tests/golden/qstages.out
echo "qstages golden output rewritten"
