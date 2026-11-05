#!/bin/sh
# Rebuilds the independent C++ reference for Julius Kammerl's Clouds and rewrites tests/golden/clouds_kammerl.out. Compiled
# with -O3 like the bridge. The sources are Julius Kammerl's and Emilie Gillet's, MIT.
set -e
cd "$(dirname "$0")/../.."
OUT=target/golden
mkdir -p "$OUT"
SRC=$(grep -v '^#' vendor/bridge/clouds_kammerl.sources | sed 's#^#vendor/eurorack/#')
c++ -std=c++14 -O3 -w -DTEST -Dclouds=kclouds -Dstmlib=kstmlib -Wno-c++11-narrowing -Ivendor/eurorack -Ivendor/alt/kammerl tools/golden/clouds_kammerl_ref.cc $SRC -o "$OUT/clouds_kammerl_ref"
"$OUT/clouds_kammerl_ref" < tests/golden/clouds_kammerl_cases.in > tests/golden/clouds_kammerl.out
echo "clouds_kammerl golden output rewritten"
