#!/usr/bin/env python3
"""Generate the App Maker's original geometric icon, without dependencies."""
import argparse
import math
import struct
import zlib
from pathlib import Path

SVG = '''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">
<rect x="64" y="64" width="896" height="896" rx="208" fill="#14171b"/>
<path d="M288 724V300H485L608 423V510L485 633H400V724Z" fill="#f2f1e9"/>
<path d="M400 402V531H443L507 467L443 402Z" fill="#14171b"/>
<path d="M544 724L668 600L792 724Z" fill="#f2f1e9"/>
<rect x="648" y="300" width="144" height="144" rx="24" fill="#c7ff38"/>
</svg>'''

def inside_polygon(x, y, points):
    inside = False
    for (ax, ay), (bx, by) in zip(points, points[1:] + points[:1]):
        if (ay > y) != (by > y) and x < (bx-ax)*(y-ay)/(by-ay)+ax:
            inside = not inside
    return inside

def rounded(x, y, left, top, right, bottom, radius):
    cx = min(max(x, left+radius), right-radius)
    cy = min(max(y, top+radius), bottom-radius)
    return (x-cx)**2+(y-cy)**2 <= radius**2

OUTLINE = [(288,724),(288,300),(485,300),(608,423),(608,510),(485,633),(400,633),(400,724)]
CUTOUT = [(400,402),(400,531),(443,531),(507,467),(443,402)]
TRIANGLE = [(544,724),(668,600),(792,724)]
BG = (20,23,27,255)
FG = (242,241,233,255)
ACCENT = (199,255,56,255)

def pixel(x, y):
    if not rounded(x,y,64,64,960,960,208):
        return (0,0,0,0)
    if rounded(x,y,648,300,792,444,24):
        return ACCENT
    if inside_polygon(x,y,CUTOUT):
        return BG
    if inside_polygon(x,y,OUTLINE) or inside_polygon(x,y,TRIANGLE):
        return FG
    return BG

def chunk(tag, data):
    return struct.pack(">I",len(data))+tag+data+struct.pack(">I",zlib.crc32(tag+data)&0xffffffff)

def png(size):
    if size not in (16,32,64,128,256,512,1024):
        raise ValueError("unsupported icon size")
    # Render four subpixel samples for antialiasing, alpha-weighted RGB.
    scale = 1024/size
    raw = bytearray()
    for j in range(size):
        raw.append(0)
        for i in range(size):
            samples = [pixel((i+dx)*scale,(j+dy)*scale)
                       for dx,dy in ((.25,.25),(.75,.25),(.25,.75),(.75,.75))]
            total = sum(p[3] for p in samples)
            raw.extend((*[round(sum(p[k]*p[3] for p in samples)/total) if total else 0
                          for k in range(3)],round(total/4)))
    return (b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",size,size,8,6,0,0,0))
            +chunk(b"IDAT",zlib.compress(raw,9))+chunk(b"IEND",b""))

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output",type=Path)
    parser.add_argument("--iconset",action="store_true",help="write macOS iconset files")
    args = parser.parse_args()
    args.output.mkdir(parents=True,exist_ok=True)
    if args.iconset:
        cache = {}
        for base in (16,32,128,256,512):
            for factor in (1,2):
                size = base*factor
                if size not in cache:
                    cache[size] = png(size)
                suffix = "@2x" if factor == 2 else ""
                (args.output/f"icon_{base}x{base}{suffix}.png").write_bytes(cache[size])
    else:
        (args.output/"rove-app-maker.svg").write_text(SVG,encoding="utf-8")
        (args.output/"rove-app-maker.png").write_bytes(png(512))

if __name__ == "__main__":
    main()
