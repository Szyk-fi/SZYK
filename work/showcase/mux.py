#!/usr/bin/env python3
"""mux.py <slug> <title...>: captions + mastered audio -> tr/<slug>/<slug>.mp4"""
import json, subprocess, sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
slug = sys.argv[1]; d = Path(__file__).parent / "tr" / slug
FONT = "/System/Library/Fonts/Avenir Next.ttc"
tf, lf = ImageFont.truetype(FONT, 38, index=2), ImageFont.truetype(FONT, 30, index=7)
caps = json.load(open(d / "caps.json"))
(d / "cap").mkdir(exist_ok=True)
for i, (a, b, title, line) in enumerate(caps):
    im = Image.new("RGBA", (1920, 120), (0, 0, 0, 0)); dr = ImageDraw.Draw(im)
    tw = dr.textlength(title, font=tf); lw = dr.textlength(line, font=lf); gap = 32
    x = (1920 - (tw + gap + lw)) / 2
    dr.text((x, 38), title, font=tf, fill=(236, 241, 255, 255))
    dr.text((x + tw + gap, 40), line, font=lf, fill=(154, 168, 196, 255))
    im.save(d / "cap" / f"c{i}.png")
dur = max(c[1] for c in caps) + 0.2
ins = ["-i", str(d / "showcase-silent.mp4"), "-i", str(d / "showcase.wav")]
for i in range(len(caps)): ins += ["-i", str(d / "cap" / f"c{i}.png")]
f = "[0:v]scale=1920:863,pad=1920:1080:0:70:color=0x0a0f14[v0]"
prev = "v0"
for i, (a, b, *_ ) in enumerate(caps):
    f += f";[{prev}][{i+2}:v]overlay=0:945:enable='between(t,{a},{b})'[v{i+1}]"; prev = f"v{i+1}"
pre = "highpass=f=30,equalizer=f=180:t=q:w=1:g=-2.5,treble=g=2.5:f=4500,acompressor=threshold=-20dB:ratio=2.5:attack=15:release=200,alimiter=limit=0.7:attack=5:release=60"
m = subprocess.run(["ffmpeg", "-hide_banner", "-nostats", "-i", str(d / "showcase.wav"), "-af", pre + ",ebur128=peak=true", "-f", "null", "-"], capture_output=True, text=True).stderr
lufs = float(m.split("Integrated loudness:")[1].split("I:")[1].split("LUFS")[0])
gain = -17.0 - lufs  # a calm -17 LUFS: the point is a balanced mix, not a loud one
af = f"{pre},volume={gain}dB,alimiter=limit=0.89:attack=3:release=40,afade=t=in:d=0.4"
subprocess.run(["ffmpeg", "-y", "-loglevel", "error", *ins, "-filter_complex", f, "-map", f"[{prev}]", "-map", "1:a", "-af", af,
                "-c:v", "libx264", "-preset", "slow", "-crf", "24", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart", "-t", f"{dur}", str(d / f"{slug}.mp4")], check=True)
print(slug, "->", d / f"{slug}.mp4")
