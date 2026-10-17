#!/bin/bash
# usage: analyze.sh track  -> solo stems + full mix stats
t=$1; cd /Users/max/Developer/Modulade/portamax-sim
BIN=./target/debug/examples/slint_home_live
SHOWCASE_TRACK=$t SHOWCASE_AUDIO_ONLY=1 $BIN --render-showcase work/showcase/tr >/dev/null 2>&1
W=work/showcase/tr/$t/showcase.wav
dur=$(ffprobe -v error -show_entries format=duration -of csv=p=0 $W | cut -d. -f1)
ss=$((dur*55/100)); len=$((dur*25/100))
echo "== $t (${dur}s) window ${ss}s+${len}s"
for a in $(grep -o 'm("[A-Za-z]*"' examples/slint_common/showcase.rs | sed 's/m("//;s/"//' | sort -u); do :; done
for a in Pulsar Chop Voltage Dexed Plaits Anemone; do
  SHOWCASE_TRACK=$t SHOWCASE_SOLO=$a SHOWCASE_AUDIO_ONLY=1 $BIN --render-showcase work/showcase/tr/solo-$a >/dev/null 2>&1
  r=$(ffmpeg -hide_banner -nostats -ss $ss -t $len -i work/showcase/tr/solo-$a/$t/showcase.wav -af "astats=metadata=0:reset=0" -f null - 2>&1 | grep -E "RMS level dB|Peak level dB" | head -2 | sed 's/.*: //' | tr '\n' ' ')
  echo "  $a: peak/rms $r"
done
ffmpeg -hide_banner -nostats -i $W -af "ebur128=peak=true" -f null - 2>&1 | grep -A12 Summary | grep -E "I:|Peak:" | tr '\n' ' '; echo
for band in "lowpass=f=150" "highpass=f=150,lowpass=f=800" "highpass=f=800,lowpass=f=3000" "highpass=f=3000,lowpass=f=8000" "highpass=f=8000"; do echo -n "  $band: "; ffmpeg -hide_banner -nostats -ss $ss -t $len -i $W -af "$band,astats=metadata=0:reset=0" -f null - 2>&1 | grep -E "RMS level dB" | head -1 | sed 's/.*: //'; done
