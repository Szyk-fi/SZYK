#!/usr/bin/env python3
"""Compare pinned upstream DaisySP CSV fixtures with a Python math model.
This does not execute Rust or qualify a processor. Run with a full ROVE
checkout and the CSV emitted by daisy_reference.cpp.
"""
import argparse
import csv
import math
import pathlib
import re
import struct

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("reference", type=pathlib.Path)
args = parser.parse_args()
root = pathlib.Path(__file__).resolve().parents[2] / "crates/rove-dsp/src"
def f32(x): return struct.unpack('<f',struct.pack('<f',x))[0]
def frombits(i): return struct.unpack('<f',struct.pack('<I',i))[0]
def load_table(path, count):
    values = [frombits(int(x.replace("_", ""), 16))
              for x in re.findall(r"0x[0-9a-fA-F_]+", path.read_text())]
    if len(values) != count:
        raise ValueError(f"{path}: unexpected table length")
    return values

sine = load_table(root / "plaits/sine/table/sine_data.rs", 641)
hi = load_table(root / "stmlib/units/high_data.rs", 256)
lo = load_table(root / "stmlib/units/low_data.rs", 256)
def wave(x):
    phase=f32(x)
    pos=f32((phase-int(phase))*512)
    i=int(pos); return f32(sine[i]+f32(f32(sine[i+1]-sine[i])*(pos-i)))
def sine_direct(x):
    pos=f32(x*512); i=int(pos); return f32(sine[i]+f32(f32(sine[i+1]-sine[i])*(pos-i)))
def ratio(x):
    x=f32(x); scale=1
    while x>120: x=f32(x-120); scale*=1024
    while x< -120: x=f32(x+120); scale/=1024
    pitch=f32(x+128); i=int(pitch); j=int(f32((pitch-i)*256)); return f32(scale*f32(hi[i]*lo[j]))
def wrap(x): return x-1 if x>=1 else x
def clamp(x,a,b): return min(b,max(a,x))
with args.reference.open(encoding="utf-8", newline="") as stream:
    data = list(csv.reader(stream))
groups = {name: [row for row in data if row and row[0] == name]
          for name in ("sample", "fade", "wah")}
if len(data) != 53 or any(len(groups[name]) != count for name, count in
                         (("sample", 24), ("fade", 20), ("wah", 9))):
    raise ValueError("unexpected reference row counts")
expected_keys = {
    "sample": [(str(i),) for i in range(24)],
    "fade": [(str(law), str(i)) for law in range(4) for i in range(5)],
    "wah": [(str(i),) for i in (0, 63, 127, 255, 511, 1023, 2047, 2111, 4095)],
}
for name, width, keys in (("sample", 8, 1), ("fade", 5, 2), ("wah", 3, 1)):
    rows = groups[name]
    if [tuple(row[1:1+keys]) for row in rows] != expected_keys[name]:
        raise ValueError(f"{name}: unexpected row indices")
    if any(len(row) != width or not all(math.isfinite(float(x)) for x in row[1+keys:])
           for row in rows):
        raise ValueError(f"{name}: malformed or nonfinite reference")
carrier=formant=shift=next_sample=0
vc=v1=v2=0
phase=held=prev=rn=0
center=f32(4000/48000); bandwidth=f32(1200/48000)
d=2*sine_direct(center*.5)**2-1; t=sine_direct(bandwidth*.5)/sine_direct(bandwidth*.5+.25); c=(t-1)/(t+1); a=d*(1-c); s1=s2=0
err=[0.0]*6
for row in [r for r in data if r[0]=='sample']:
    i=int(row[1]); ref=list(map(float,row[2:]))
    current=next_sample; n=0; carrier+=.125
    if carrier>=1:
        carrier-=1; t=carrier/.125; before=wave(formant+(1-t)*.1875+shift+(.125-shift)*(1-t)+2); after=wave(.125+2); delta=after-before; current+=delta*.5*t*t; n-=delta*.5*(1-t)**2; formant=t*.1875
    else: formant=wrap(formant+.1875)
    shift=.125; next_sample=n+wave(formant+shift+2)
    vc+=.125
    if vc>=1: vc-=1; t=vc/.125; v1=t*.1875; v2=t*.0625
    else: v1=wrap(v1+.1875); v2=wrap(v2+.0625)
    car=wave(vc*.5+.25+2)+1; reset=.75-.25*.25; resetamp=wave(reset+2)
    vosim=car*(wave(v1+reset+2)+wave(v2+reset+2)-2*resetamp)*.25+resetamp
    x=(i%7-3)*.125; reduced=rn; n=0; phase+=.375
    if phase>=1: phase-=1; t=phase/.375; sample=prev+(x-prev)*(1-t); delta=sample-held; reduced+=delta*.5*t*t; n-=delta*.5*(1-t)**2; held=sample
    rn=n+held; prev=x
    x=float(i==0); allpass=f32(-c*x+s1); s1,s2=a*x-a*allpass+s2,x+c*allpass
    bp=(x-allpass)*.5; br=(x+.99*allpass)*.5
    fir=[.25,.5,-.125,.375][i] if i<4 else 0
    values=[current,vosim,reduced,bp,br,fir]
    err=[max(old,abs(v-r)) for old,v,r in zip(err,values,ref)]
if not all(e <= t for e, t in zip(err, [.0002, .0002, .000002, .0005, .0005, .000002])):
    raise ValueError("sample reference mismatch")
fade_err=0
for row in [r for r in data if r[0]=='fade']:
    law,i=map(int,row[1:3]); p=i*.25; g=p if law==0 else p*p if law==3 else ratio(239.17882*(p-1))
    v=[sine_direct(.25*(1-p)),sine_direct(.25*p)] if law==1 else [1-g,g]
    fade_err=max(fade_err,*(abs(x-float(y)) for x,y in zip(v,row[3:])))
if fade_err > .0002:
    raise ValueError("fade reference mismatch")
refs={int(r[1]):float(r[2]) for r in data if r[0]=='wah'}
def exp_neg(x): return 1-x*(1-x*(.5-x*(1/6-x/24)))
peak=env=a1=a2=g=y1=y2=0
fast=exp_neg(100/48000); slow=exp_neg(10/48000); scale=1413.72/48000
wah_err=0
for i in range(4096):
    x=.5 if i<2048 else -.25; m=abs(x); peak=max(m,peak*slow+(1-slow)*m);env=clamp(fast*env+(1-fast)*peak,0,1)
    sweep=ratio(f32(27.6*env)); rad=clamp(1-scale*ratio(f32(51.6*env-36)),0,.999999)
    cosine=wave(scale*sweep/math.pi+.25)
    a1=.999*a1-.002*rad*cosine; a2=.999*a2+.001*rad*rad;g=.999*g+.0001*ratio(24*env)
    y=.8*.6*g*x-a1*y1-a2*y2; o=.75*(y-y1)+(2-.8-.75)*x;y2,y1=y1,y
    if i in refs: wah_err=max(wah_err,abs(o-refs[i]))
if wah_err > .002:
    raise ValueError("wah reference mismatch")
print('Maximum absolute error vs compiled upstream C++ (independent math model):')
for n,e in zip(['formant','vosim','reducer','soap bandpass','soap reject','FIR'],err): print(n,e)
print('fade',fade_err,'wah',wah_err)
print('All 193 scalar reference comparisons within declared Rust test tolerances.')
