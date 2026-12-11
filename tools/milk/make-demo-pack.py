#!/usr/bin/env python3
"""Generate original MILK demo media; no downloads or third-party samples."""
import argparse
import array
import math
import os
from pathlib import Path
import random
import shutil
import subprocess
import sys
import wave

RATE = 48000
TAU = math.tau
TRACKS = [
    ("01-neon-drive-128bpm.wav", 128, 0),
    ("02-acid-orbit-140bpm.wav", 140, 1),
    ("03-afterhours-110bpm.wav", 110, 2),
]

def music(path, bpm, style):
    beat_sec = 60 / bpm
    frames = round(32 * beat_sec * RATE)
    rng = random.Random(800 + style)
    data = array.array("h")
    notes = [
        [0, 0, 12, 0, 3, 0, 7, 10, 0, 0, 12, 7, 3, 3, 10, 7],
        [0, 12, 0, 7, 0, 3, 10, 0, 12, 0, 7, 3, 0, 10, 3, 7],
        [0, 0, 7, 0, 3, 3, 10, 0, 0, 12, 7, 0, 5, 3, 10, 7],
    ][style]
    root = [55, 49, 41.2034][style]
    phase = arp_phase = low = resonant = 0.0
    for i in range(frames):
        t = i / RATE
        beat = t / beat_sec
        step = int(beat * 4)
        b = int(beat)
        k = (beat % 1) * beat_sec
        step_t = (beat * 4) % 1
        # Original drum synthesis and stereo melodic voices.
        kick = math.sin(TAU * (47*k + 2.3*(1-math.exp(-45*k)))) * math.exp(-13*k)
        noise = rng.uniform(-1, 1)
        low += .13 * (noise-low)
        hat = (noise-low) * math.exp(-11*((beat*2+.5)%1))
        snare = (noise*.7+math.sin(TAU*170*k)*.3)*math.exp(-23*k) if b%4 in (1,3) else 0
        freq = root * 2**(notes[step%16]/12)
        phase = (phase+freq/RATE)%1
        amp = min(1,step_t*30)*math.exp(-2.2*step_t)*(1-.72*math.exp(-22*k))
        tone = math.sin(TAU*phase) + (.36 if style==1 else .17)*math.sin(TAU*phase*3)
        if style==1:
            resonant += (.04+.19*math.exp(-4*step_t))*(tone-resonant)
            tone = resonant
        arp_phase = (arp_phase+root*4*2**(notes[(step//2)%16]/12)/RATE)%1
        arp = (math.sin(TAU*arp_phase)+.25*math.sin(TAU*arp_phase*2))*min(1,step_t*40)*math.exp(-4*step_t)
        pad = (math.sin(TAU*root*2*t)+math.sin(TAU*root*2*2**(3/12)*t)+math.sin(TAU*root*2*2**(7/12)*t))/3
        dry = .38*kick+.18*tone*amp+.095*snare+.085*hat+.065*arp+(.07 if style==2 else .025)*pad
        side = .035*arp+.015*hat*math.sin(TAU*.5*t)
        fade = min(1, i/240, (frames-1-i)/240)
        for v in (dry+side,dry-side):
            data.append(round(max(-1,min(1,math.tanh(v*1.35)*.8*fade))*32767))
    if sys.byteorder != "little":
        data.byteswap()
    tmp = path.with_suffix(".tmp.wav")
    with wave.open(str(tmp),"wb") as w:
        w.setnchannels(2);w.setsampwidth(2);w.setframerate(RATE);w.writeframes(data.tobytes())
    os.replace(tmp,path)

def video(path, index, ffmpeg):
    # Analytic periodic fields; 8-second seamless time phase. Render smaller
    # then upscale for fast installation and bounded decoder workload.
    x="(X/W-0.5)*1.77778"
    y="(Y/H-0.5)"
    r=f"hypot({x},{y})"
    a=f"atan2({y},{x})"
    p="(2*PI*T/8)"
    fields=[
        f"sin(40*{r}-3*{p}+3*sin(6*{a}+{p}))",
        f"sin(25*({x})+4*sin(12*({y})+{p})+2*{p})",
        f"cos(12*{a}+2*{p})*sin(48*{r}-2*{p})",
        f"sin(26*({x})+{p})*cos(22*({y})-2*{p})",
        f"sin(25*{r}+7*sin(4*{a}-{p})+3*{p})",
        f"cos(18*({x})+2*{p})+sin(18*({y})+3*{p})",
        f"sin(35*{r}-4*{p})*sin(8*{a}+{p})",
        f"sin(20*({x})+6*cos(10*({y})+{p}))*cos(17*({y})-2*{p})",
    ]
    f=fields[index]
    # Dark backgrounds and isolated highlights are useful for screen/luma mixing.
    channels=[f"255*pow(0.5+0.5*sin(2*({f})+{p}+{offset}),4)" for offset in (index*.6,2.1+index*.6,4.2+index*.6)]
    vf="format=gbrp,geq=" + ":".join(f"{c}='{v}'" for c,v in zip("rgb",channels)) + ",scale=960:540:flags=bicubic,format=yuv420p"
    tmp=path.with_suffix(".tmp.mp4")
    subprocess.run([ffmpeg,"-hide_banner","-loglevel","error","-y","-f","lavfi","-i","nullsrc=s=480x270:r=30","-t","8","-an","-filter_threads","4","-vf",vf,"-c:v","libx264","-preset","fast","-crf","20","-movflags","+faststart",str(tmp)],check=True)
    os.replace(tmp,path)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root",type=Path,default=Path.home()/"Developer"/"milk-demo")
    parser.add_argument("--force",action="store_true")
    args=parser.parse_args()
    ffmpeg=shutil.which(os.environ.get("ROVE_MILK_FFMPEG","ffmpeg"))
    if not ffmpeg: parser.error("FFmpeg required (macOS: brew install ffmpeg)")
    audio=args.root/"audio";videos=args.root/"videos"
    audio.mkdir(parents=True,exist_ok=True);videos.mkdir(parents=True,exist_ok=True)
    for name,bpm,style in TRACKS:
        path=audio/name
        if args.force or not path.exists():
            print("Synthesizing",name,flush=True);music(path,bpm,style)
    names=["neon-rings","liquid-ribbons","radial-lattice","pixel-field","vortex","interference","orbital-grid","chromatic-flow"]
    for i,name in enumerate(names):
        path=videos/f"{i+1:02d}-{name}.mp4"
        if args.force or not path.exists():
            print("Rendering",path.name,flush=True);video(path,i,ffmpeg)
    (args.root/"README.txt").write_text("Original procedural demo media. No third-party recordings or video. Audio: stereo 48 kHz PCM16, eight bars. Videos: eight seconds, 960x540, 30 fps, silent. You may use, modify and redistribute these generated assets.\n",encoding="utf-8")
    print("Demo pack ready:",args.root)
if __name__=="__main__":main()
