# Generates site/assets/rove-technical.svg from the v22 case notes.
# Positions are plate coordinates (mm from top-left of the front plate), from the body master (rove_mech v22, 22 Nov 2026,
# see docs/ROVE_BODY.md and the project notes). Indicative, not a manufacturing drawing.
# Platter rule: the red dot always sits between 12 and 3 o'clock (drawn at 1:30).
import math, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from symbols import CATS
S=4.6; FX=132; TY=64
FY=TY+20.8*S+90      # layout follows the owner's CAD sheet (third angle): top edge above the front view, right end to its right
W,H=199.7,84.0
T=20.8             # body thickness
ZF,ZB=10.15,-10.625 # front/back plate outer faces
LINE="#D9C48B"; DIM="#9C8E62"   # light aged gold linework (was white / grey)
ZMID=(10.15+(-10.625))/2  # wall centre, z -0.2375
RED="#CC2C00"; BG="#17181A"
o=[]
def f(v): return f"{v:.2f}"
def X(m): return FX+m*S
def Y(m): return FY+m*S
def rect(x,y,w,h,r=0,cls="d",extra=""):
    o.append(f'<rect class="{cls}" pathLength="1" x="{f(x)}" y="{f(y)}" width="{f(w)}" height="{f(h)}" rx="{f(r)}" {extra}/>')
def circ(cx,cy,r,cls="d",extra=""):
    o.append(f'<circle class="{cls}" pathLength="1" cx="{f(cx)}" cy="{f(cy)}" r="{f(r)}" {extra}/>')
def line(x1,y1,x2,y2,cls="c"):
    o.append(f'<line class="{cls}" x1="{f(x1)}" y1="{f(y1)}" x2="{f(x2)}" y2="{f(y2)}"/>')
def text(x,y,t,anchor="middle",cls="t",size=None):
    st=f' font-size="{size}"' if size else ""
    o.append(f'<text class="{cls}" x="{f(x)}" y="{f(y)}" text-anchor="{anchor}"{st}>{t}</text>')
def arrow(x,y,dx,dy):  # arrowhead pointing along (dx,dy)
    a=7;b=2.6; ang=math.atan2(dy,dx)
    p=[(x,y),(x-a*math.cos(ang)+b*math.sin(ang),y-a*math.sin(ang)-b*math.cos(ang)),(x-a*math.cos(ang)-b*math.sin(ang),y-a*math.sin(ang)+b*math.cos(ang))]
    o.append('<polygon class="ar" points="'+" ".join(f"{f(a)},{f(b)}" for a,b in p)+'"/>')
def hdim(x1,x2,y,label,e1,e2):
    line(x1,e1,x1,y-6,"x"); line(x2,e2,x2,y-6,"x")
    line(x1,y,x2,y,"x"); arrow(x1,y,-1,0); arrow(x2,y,1,0)
    text((x1+x2)/2,y-8,label,cls="dm")
def vdim(x,y1,y2,label,e1,e2):
    line(e1,y1,x-6,y1,"x"); line(e2,y2,x-6,y2,"x")
    line(x,y1,x,y2,"x"); arrow(x,y1,0,-1); arrow(x,y2,0,1)
    o.append(f'<text class="dm" transform="translate({f(x-8)},{f((y1+y2)/2)}) rotate(-90)" text-anchor="middle">{label}</text>')
FAM={n:LINE for n in range(1,10)}   # everything gold except the platter dot (owner, 24 Nov)
CR=11   # bubble radius
def call(n,bx,by,tx,ty):
    """Numbered bubble at (bx,by) with a hairline leader to a dot on the feature at (tx,ty). The leader leaves the bubble along the line
    between the two centres, so it is a clean vertical or horizontal wherever the bubble sits straight off the feature."""
    d=math.hypot(tx-bx,ty-by); ux,uy=(tx-bx)/d,(ty-by)/d
    c=FAM[n]
    o.append(f'<line x1="{f(bx+ux*CR)}" y1="{f(by+uy*CR)}" x2="{f(tx)}" y2="{f(ty)}" stroke="{c}" stroke-width="0.8"/>')
    o.append(f'<circle cx="{f(tx)}" cy="{f(ty)}" r="2" fill="{c}"/>')
    o.append(f'<circle class="cb" cx="{f(bx)}" cy="{f(by)}" r="{CR}" style="stroke:{c}"/>')
    o.append(f'<text class="cn" x="{f(bx)}" y="{f(by+4)}" style="fill:{c}">{n}</text>')

# ---------- FRONT ----------
o.append("@@G Front")
text(FX,FY-52,"FRONT",anchor="start",cls="vt")
rect(FX,FY,W*S,H*S,1.0*S)                       # body, R1.0
# display window: 108.2 x 65.0 at (32.28, 10.04)
rect(X(32.28),Y(10.04),108.2*S,65.0*S,1.5*S)
line(X(32.28),Y(10.04),X(140.48),Y(75.04),"c"); line(X(32.28),Y(75.04),X(140.48),Y(10.04),"c")
text(X(86.38),Y(75.04)-14,"5.0&#8243; TOUCH &#183; 800 &#215; 480",cls="t")
# 16 pads: 11.7 mm at 12.4 mm pitch, grid x 147.53-196.43, y 17.55-66.45
P=12.4
for j in range(4):
    for i in range(4):
        cx=153.38+i*P; cy=23.40+j*P
        rect(X(cx-5.85),Y(cy-5.85),11.7*S,11.7*S,1.2*S)
        circ(X(cx),Y(cy),0.45*S,"d")
# D-pad: four 5.4 mm keys, 6 mm from a 4.8 mm round centre key, centre (15.07, 33.08)
dc=(15.07,33.08)
for dx,dy in ((0,-6),(6,0),(0,6),(-6,0)):
    rect(X(dc[0]+dx-2.7),Y(dc[1]+dy-2.7),5.4*S,5.4*S,1.0*S)
circ(X(dc[0]),Y(dc[1]),2.4*S)
# platter: 23 mm, centre (15.07, 59.0); red dot at 0.62 R, always between 12 and 3 o'clock (1:30)
pc=(15.07,59.0); R=11.5
circ(X(pc[0]),Y(pc[1]),R*S); circ(X(pc[0]),Y(pc[1]),R*S*0.72,"c2")
circ(X(pc[0]),Y(pc[1]),2.15*S,"d")
ang=math.radians(45); rd=0.62*R
o.append(f'<circle cx="{f(X(pc[0]+rd*math.sin(ang)))}" cy="{f(Y(pc[1]-rd*math.cos(ang)))}" r="{f(1.3*S)}" fill="{RED}"/>')
line(X(pc[0])-R*S-10,Y(pc[1]),X(pc[0])+R*S+10,Y(pc[1])); line(X(pc[0]),Y(pc[1])-R*S-10,X(pc[0]),Y(pc[1])+R*S+10)
# ToF slots 6.0 x 2.8 at (17.45, 9.25) and (185.65, 8.45)
for tx,ty in ((17.45,9.25),(185.65,8.45)):
    rect(X(tx-3.0),Y(ty-1.4),6.0*S,2.8*S,1.4*S)
# speaker 28 x 9 at (158.85, 8.25); only the 25 x 6 honeycomb is drawn, no outline around it of 31 hexes (10 / 11 / 10)
sx,sy=158.85,8.25
hp=2.4; hr=1.0
for n,yo in ((10,-hp*0.866),(11,0.0),(10,hp*0.866)):
    x0=sx-(n-1)*hp/2
    for k in range(n):
        cx,cy=X(x0+k*hp),Y(sy+yo)
        pts=" ".join(f"{f(cx+hr*S*math.cos(math.radians(60*i+30)))},{f(cy+hr*S*math.sin(math.radians(60*i+30)))}" for i in range(6))
        o.append(f'<polygon class="x" points="{pts}" opacity="0.7"/>')
# callouts: bubbles sit outside the body in one row above it (and one to the right and one below), leaders run straight onto the feature
CY=FY-24
call(5,X(9.07),CY,X(9.07),Y(33.08-2.7))                  # D-pad, left key
call(3,X(86.38),CY,X(86.38),Y(10.04))                    # touchscreen, top edge of the window
call(6,X(158.85),CY,X(158.85),Y(8.25-3.0))               # speaker grille, top of the honeycomb
call(2,X(185.65),CY,X(185.65),Y(8.45-1.4))               # right ToF slot (hand sensing)
call(1,FX+W*S+22,Y(42),X(196.43),Y(42))                  # pads, right edge of the grid
call(4,X(15.07),FY+H*S+24,X(15.07),Y(59+11.5))           # platter, bottom of the rim
# dimensions
hdim(FX,FX+W*S,FY+H*S+54,"199.7",FY+H*S,FY+H*S)
vdim(FX-40,FY,FY+H*S,"84.0",FX,FX)
# ---------- TOP / BOTTOM elevations ----------
o.append("@@G Top")
# TY (top elevation origin) is set with the layout constants above
def Z(z,oy): return oy+(ZF-z)*S
text(FX,TY-14,"TOP",anchor="start",cls="vt")
rect(FX,TY,W*S,T*S,1.0*S)
# L1 / R1 span the CAD sheet's top-edge caps: x 1.3-34.35 and 164-198.4 (the jacks at x 39.7 and up clear them)
for (x1,x2) in ((1.3,34.35),(164.0,198.4)):
    rect(X(x1),Z(5.139,TY),(x2-x1)*S,(5.139+6.114)*S,1.2*S)
rect(X(150-4.7),Z(-1.59+1.85,TY),9.4*S,3.7*S,1.85*S)   # link USB-C: same 9.4 x 3.7 stadium as the bottom one
# card jacks, measured from the owner's 1:1 top-edge section (rove_top_cards.png, 24 Nov): jack axes at x 42.4, 60.4, 78.4, 96.4, 114.4, 132.4
# (pairs centred 51.4 / 87.4 / 123.4, 18 mm inside a pair, 36 mm between cards), axis z -6.425, 5.3 mm holes
for cxm in (51.4,87.4,123.4):
    for d in (-9.0,9.0): circ(X(cxm+d),Z(-6.425,TY),2.65*S)
# bracket across the six card jacks, bubble 7 above its middle; 8 on both shoulder keys, 9 on the link port
line(X(42.4),TY-8,X(132.4),TY-8,'x'); line(X(42.4),TY-8,X(42.4),TY-2,'x'); line(X(132.4),TY-8,X(132.4),TY-2,'x')
call(7,X(87.4),TY-26,X(87.4),TY-8)
call(8,X(17.8),TY-26,X(17.8),Z(5.139,TY))
call(8,X(181.2),TY-26,X(181.2),Z(5.139,TY))
call(9,X(150),TY-26,X(150),Z(-1.59+1.85,TY))
BY=FY+H*S+144
o.append("@@G Bottom")
text(FX,BY-14,"BOTTOM",anchor="start",cls="vt")
rect(FX,BY,W*S,T*S,1.0*S)
circ(X(61.85),Z(-6.425,BY),0.9*S)                                  # mic
rect(X(95.85-7.5),Z(-4.5+1.3,BY),15*S,2.6*S,0.8*S)                 # microSD
circ(X(129.85),Z(-6.425,BY),2.65*S)                                 # phones
rect(X(177-4.7),Z(-1.72+1.85,BY),9.4*S,3.7*S,1.85*S)                 # USB-C
for (xm,lab) in ((61.85,"MIC"),(95.85,"microSD"),(129.85,"PHONES"),(177,"USB-C")):
    text(X(xm),BY+T*S+16,lab,cls="t")
# ---------- RIGHT side ----------
o.append("@@G Right")
SX=1100
text(SX,FY-52,"RIGHT",anchor="start",cls="vt")
rect(SX,FY,T*S,H*S,1.0*S)
for yk,lab in ((14.0,"PWR"),(23.5,"V+"),(29.5,"V&#8722;"),(35.5,"P1"),(41.5,"P2")):
    rect(SX+(ZF-3.3)*S,Y(yk-2.0),6.6*S,4.0*S,1.2*S)
    text(SX+T*S+8,Y(yk)+3,lab,anchor="start",cls="t")
vdim(SX+T*S+46,FY,FY+H*S,"84.0",SX+T*S,SX+T*S)
hdim(SX,SX+T*S,FY+H*S+30,"20.8",FY+H*S,FY+H*S)
text(SX,FY+H*S+52,"22.0 INCL. KEYS",anchor="start",cls="t")
# ---------- legend + title block ----------
o.append("@@G Key and title block")
LX=1090; LY=FY+H*S+90
o.append(f'<text class="vt" x="{LX}" y="{LY}">KEY</text>')
items=["1 &#183; 16 VELOCITY PADS","2 &#183; HAND SENSING","3 &#183; 5&#8243; TOUCHSCREEN","4 &#183; PLATTER","5 &#183; D-PAD","6 &#183; SPEAKER","7 &#183; EXPANSION CARDS (TOP)","8 &#183; L1 / R1 SHOULDER KEYS","9 &#183; LINK PORT (USB-C)"]
for k,it in enumerate(items): o.append(f'<text class="t" x="{f(LX)}" y="{f(LY+26+k*20)}" style="fill:{FAM[k+1]}">{it}</text>')
BX,BYY,BW,BH=FX,BY+T*S+52,1250-FX,70
rect(BX,BYY,BW,BH,0,"b")
line(BX+300,BYY,BX+300,BYY+BH,"b"); line(BX+820,BYY,BX+820,BYY+BH,"b")
text(BX+16,BYY+30,"ROVE",anchor="start",cls="tt")
text(BX+16,BYY+54,"BY SZYK &#183; TAMPERE, FINLAND",anchor="start",cls="t")
text(BX+316,BYY+26,"DIMENSIONS IN MM &#183; SCALE APPROX. 4.6 : 1 ON SCREEN",anchor="start",cls="t")
text(BX+316,BYY+46,"FEATURE POSITIONS FROM BODY MASTER v22 (22 NOV 2026), INDICATIVE.",anchor="start",cls="t")
text(BX+316,BYY+62,"NOT A MANUFACTURING DRAWING.",anchor="start",cls="t")
text(BX+836,BYY+30,"SHEET 1 / 1",anchor="start",cls="t")
text(BX+836,BYY+54,"SZYK.FI",anchor="start",cls="t")
# registration marks
VH=BYY+BH+36
svg=f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 {f(VH)}" role="img" aria-labelledby="ttl">
<title id="ttl">ROVE technical drawing: front, top, bottom and right-side views</title>
<style>
.d{{fill:none;stroke:{LINE};stroke-width:1.4;stroke-linejoin:round;animation:draw 2.6s cubic-bezier(.5,0,.2,1) backwards}}
.c,.c2{{fill:none;stroke:{DIM};stroke-width:.9;stroke-dasharray:6 4;opacity:.8}}
.c2{{stroke-dasharray:none;stroke:{LINE};opacity:.55}}
.x{{stroke:{DIM};stroke-width:.8;fill:none}}
.ar{{fill:{DIM}}}
.b{{fill:none;stroke:{DIM};stroke-width:1}}
.t{{font:500 11px ui-monospace,Menlo,Consolas,monospace;letter-spacing:.08em;fill:{DIM}}}
.vt{{font:500 13px ui-monospace,Menlo,Consolas,monospace;letter-spacing:.2em;fill:{LINE}}}
.tt{{font:700 24px "Helvetica Neue",Arial,sans-serif;letter-spacing:.12em;fill:{LINE}}}
.dm{{font:500 12px ui-monospace,Menlo,Consolas,monospace;fill:{LINE};text-anchor:middle}}
.cb{{fill:{BG};stroke:{LINE};stroke-width:1.2}}
.cn{{font:600 12px ui-monospace,Menlo,Consolas,monospace;fill:{LINE};text-anchor:middle}}
.t,.vt,.dm,.cn{{animation:fade 1.2s ease 1.6s backwards}}
@keyframes draw{{from{{stroke-dasharray:1;stroke-dashoffset:1}}to{{stroke-dasharray:1;stroke-dashoffset:0}}}}
@keyframes fade{{from{{opacity:0}}to{{opacity:1}}}}
@media (prefers-reduced-motion:reduce){{*{{animation:none!important}}}}
</style>
<rect width="1280" height="{f(VH)}" fill="{BG}"/>
{chr(10).join(x for x in o if not x.startswith("@@G"))}
</svg>'''
open(__import__("os").path.join(__import__("os").path.dirname(__file__),"..","site","assets","rove-technical.svg"),"w").write(svg)
print("ok",len(svg),VH)


# ---------- editable export (Illustrator) ----------
# No CSS, no animation, no pathLength: every element carries plain presentation attributes, and each view is its own named group
# (Illustrator shows the ids as layer names). Text stays live text; set the fonts if your machine lacks them.
import re
MONO='Menlo, Consolas, Courier New, monospace'; SANS='Helvetica Neue, Helvetica, Arial, sans-serif'
ATTR={
 "d":f'fill="none" stroke="{LINE}" stroke-width="1.4" stroke-linejoin="round"',
 "c":f'fill="none" stroke="{DIM}" stroke-width="0.9" stroke-dasharray="6 4" opacity="0.8"',
 "c2":f'fill="none" stroke="{LINE}" stroke-width="0.9" opacity="0.55"',
 "x":f'fill="none" stroke="{DIM}" stroke-width="0.8"',
 "ar":f'fill="{DIM}"',
 "b":f'fill="none" stroke="{DIM}" stroke-width="1"',
 "t":f'font-family="{MONO}" font-size="11" font-weight="500" letter-spacing="0.9" fill="{DIM}"',
 "vt":f'font-family="{MONO}" font-size="13" font-weight="500" letter-spacing="2.6" fill="{LINE}"',
 "tt":f'font-family="{SANS}" font-size="24" font-weight="700" letter-spacing="2.9" fill="{LINE}"',
 "dm":f'font-family="{MONO}" font-size="12" font-weight="500" fill="{LINE}" text-anchor="middle"',
 "cb":f'fill="{BG}" stroke="{LINE}" stroke-width="1.2"',
 "cn":f'font-family="{MONO}" font-size="12" font-weight="600" text-anchor="middle"',
}
def flat(el):
    m=re.search(r'class="(\w+)"',el)
    if not m: return el
    el=el.replace(m.group(0),ATTR[m.group(1)],1)
    el=el.replace(' pathLength="1"','')
    # inline style="fill:#xxx" on callout numbers / key text becomes a fill attribute; stroke:.. likewise
    el=re.sub(r' style="stroke:([^"]+)"',r' stroke="\1"',el)
    el=re.sub(r' style="fill:([^"]+)"',r' fill="\1"',el)
    el=re.sub(r' style="stroke-width:1"','',el)
    # explicit attributes (e.g. a callout's own fill, a text-anchor) override the class defaults: keep the last of each
    m=re.match(r'(<\w+)((?:\s+[\w-]+="[^"]*")*)(\s*/?>)(.*)',el,re.S)
    if m:
        seen={}
        for k,v in re.findall(r'([\w-]+)="([^"]*)"',m.group(2)): seen[k]=v
        el=m.group(1)+"".join(f' {k}="{v}"' for k,v in seen.items())+m.group(3)+m.group(4)
    return el
def build_groups():
    groups=[];cur=None
    for e in o:
        if e.startswith("@@G "): cur=[e[4:],[]]; groups.append(cur)
        elif cur: cur[1].append(flat(e))
    return groups
def svg_of(vb,names=None,title="ROVE technical drawing"):
    x,y,w,h=vb
    body=""
    for n,els in build_groups():
        if names and n not in names: continue
        gid=n.replace(" ","_")
        body+=f'<g id="{gid}">\n'+"\n".join(els)+"\n</g>\n"
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{f(x)} {f(y)} {f(w)} {f(h)}" width="{f(w)}" height="{f(h)}">\n<title>{title}</title>\n'
            f'<rect id="Background" x="{f(x)}" y="{f(y)}" width="{f(w)}" height="{f(h)}" fill="{BG}"/>\n{body}</svg>\n')
outdir=os.path.join(os.path.dirname(os.path.abspath(__file__)),"..","site","assets","drawings"); os.makedirs(outdir,exist_ok=True)
views={
 "rove-technical-all":((0,0,1280,VH),None),
 "rove-front":((70,FY-40,1030,H*S+90),["Front"]),
 "rove-top":((60,TY-40,1040,T*S+70),["Top"]),
 "rove-bottom":((60,BY-40,1040,T*S+86),["Bottom"]),
 "rove-right":((1075,FY-40,210,H*S+110),["Right"]),
}
for name,(vb,names) in views.items():
    open(os.path.join(outdir,name+".svg"),"w").write(svg_of(vb,names))
print("editable:",", ".join(views))
