#!/usr/bin/env python3
"""ROVE symbol system: single source of truth.

Run:  python3 tools/symbols.py
Writes (all under site/ unless noted):
  assets/symbols.svg            sprite, <use href="assets/symbols.svg#i-pads">, stroke = currentColor
  assets/symbols/<id>.svg       standalone, category colour, for dark grounds
  assets/symbols/<id>-ink.svg   standalone, darker category colour, for paper / print / manuals
  assets/rove-tokens.css        colour tokens + .sym helper
  assets/symbols.json           id, name, category, colours: for manuals and the software UI
  symbols.html                  reference sheet
  ../docs/SYMBOLS.md            the written spec

GEOMETRY (every symbol obeys all of it)
  canvas 24 x 24, live area 20 x 20 (2 px margin on every side), stroke 2, round caps and joins,
  coordinates on whole numbers (or .5 where a 2 px stroke needs it), corner radius 2 on rectangles
  (4 for pills / squircles), no fill except DOTS: "pin" = diameter 2, "signal" = diameter 4, at most one signal dot.
  Keylines: circle 18-20, square 16-18, portrait 12 x 18, landscape 18 x 12. Diagonals at 45 deg or steeper only
  where the drawing needs them (cone, arrows). One idea per symbol. No text inside symbols.
"""
import json, os, re

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
SITE = os.path.join(ROOT, "site")

# ---- colour families --------------------------------------------------------------------------------
#  key: (label, what it is, colour on dark ground, ink on paper)
CATS = {
  "play":   ("Play",   "What your hands touch: pads, platter, screen, keys, the air above it", "#E8917A", "#A8452F"),
  "sound":  ("Sound",  "What you hear: voices, effects, speaker, headphones, microphone",       "#7FB9C9", "#2F6F80"),
  "patch":  ("Patch",  "What you plug in: jacks, cards, signals, links",                        "#A9C792", "#4D6A38"),
  "apps":   ("Apps",   "Software: apps, sequencing, patching, cartridges, open source",         "#B8ABD6", "#665890"),
  "system": ("System", "Power and housekeeping: battery, charging, power",                     "#E3BF72", "#8A6218"),
  "air":    ("Air",    "Wireless: Wi-Fi and Bluetooth LE",                                      "#DBA3B6", "#9A4A68"),
}

# ---- primitives (return svg markup) ------------------------------------------------------------------
def P(d):                      return f'<path d="{d}"/>'
def R(x, y, w, h, r=2):        return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}"/>'
def C(x, y, r):                return f'<circle cx="{x}" cy="{y}" r="{r}"/>'
def PIN(x, y):                 return f'<circle class="dot" cx="{x}" cy="{y}" r="1"/>'
def SIG(x, y):                 return f'<circle class="dot" cx="{x}" cy="{y}" r="2"/>'

# id: (category, name, description, markup)
S = {
 # ---------------- PLAY
 "pads":     ("play","Pads","16 velocity-sensitive pads", R(3,3,7,7)+R(14,3,7,7)+R(3,14,7,7)+R(14,14,7,7)),
 "hand":     ("play","Hand sensing","Time-of-flight sensors reading your hands", P("M12 20 L4 6 M12 20 L20 6 M4 6 A9 9 0 0 1 20 6")+C(12,11,2)+SIG(12,20)),
 "touch":    ("play","Touch","Capacitive touch input", C(12,12,6)+P("M12 2v3 M12 19v3 M2 12h3 M19 12h3")+SIG(12,12)),
 "platter":  ("play","Platter","The platter and its motor. Its red dot always sits between 12 and 3 o'clock", C(12,12,9)+PIN(12,12)+SIG(15.5,8.5)),
 "dpad":     ("play","D-pad","Direction pad", P("M9 3 H15 V9 H21 V15 H15 V21 H9 V15 H3 V9 H9 Z")),
 "shoulder": ("play","L1 / R1","Shoulder keys", R(3,6,18,7,3.5)+P("M8 17h8")),
 "velocity": ("play","Velocity","Pressure and velocity", P("M6 20v-4 M12 20v-9 M18 20V5")),
 "display":  ("play","Display","5-inch 800 x 480 screen", R(3,4,18,13)+P("M8 21h8 M12 17v4")),
 # ---------------- SOUND
 "speaker":  ("sound","Speaker","Built-in speaker", P("M4 9H8L13 5V19L8 15H4Z M16 9A4 4 0 0 1 16 15 M19 6A8 8 0 0 1 19 18")),
 "phones":   ("sound","Headphones","3.5 mm headphone output", P("M4 14V12A8 8 0 0 1 20 12V14")+R(3,14,4,7,1.5)+R(17,14,4,7,1.5)),
 "mic":      ("sound","Microphone","Built-in microphone", R(9,3,6,11,3)+P("M5 11A7 7 0 0 0 19 11 M12 18v3 M9 21h6")),
 "wave":     ("sound","Audio","Audio signal", P("M4 10v4 M8 6v12 M12 3v18 M16 7v10 M20 10v4")),
 "synth":    ("sound","Voice","Oscillator or synth voice", P("M2 12C5 4 9 4 12 12S19 20 22 12")),
 "fx":       ("sound","Effects","Effects and processors", P("M6 4v16 M12 4v16 M18 4v16")+C(6,15,2)+C(12,8,2)+C(18,13,2)),
 # ---------------- PATCH
 "cv":       ("patch","CV","Control voltage", P("M3 18H8V11H13V15H17V6H21")),
 "gate":     ("patch","Gate","Gate and trigger", P("M3 18H7V6H15V18H21")),
 "clock":    ("patch","Clock","Clock and sync", C(12,12,9)+P("M12 7V12L15 14")),
 "midi":     ("patch","MIDI","5-pin DIN MIDI", C(12,12,9)+PIN(17,12)+PIN(15.5,8.5)+PIN(12,7)+PIN(8.5,8.5)+PIN(7,12)),
 "jack":     ("patch","Jack","3.5 mm jack, any role", R(4,4,16,16,4)+C(12,12,3)),
 "plug":     ("patch","Cable","Patch cable", P("M9 3v4 M15 3v4 M12 13v8")+R(6,7,12,6)),
 "card":     ("patch","Card","I/O expansion card", R(6,2,12,15)+P("M9 17v4 M12 17v4 M15 17v4")),
 "in":       ("patch","Input","Signal in", P("M3 12H15 M11 7L16 12L11 17 M20 5V19")),
 "out":      ("patch","Output","Signal out", P("M4 5V19 M8 12H20 M16 7L21 12L16 17")),
 "link":     ("patch","Link","Link port to expanders", R(2,8,12,8,4)+R(10,8,12,8,4)),
 "expander": ("patch","Expander","Eurorack expander modules", R(3,3,18,4,1.5)+R(3,10,18,4,1.5)+R(3,17,18,4,1.5)),
 # ---------------- APPS
 "app":      ("apps","App","An app", R(4,4,16,16,4)+SIG(12,12)),
 "cart":     ("apps","Cartridge","App on microSD", P("M10 3H17A2 2 0 0 1 19 5V19A2 2 0 0 1 17 21H7A2 2 0 0 1 5 19V8Z M9 15v3 M12 15v3 M15 15v3")),
 "code":     ("apps","Open source","Open firmware and toolkit", P("M8 7L3 12L8 17 M16 7L21 12L16 17 M14 4L10 20")),
 "seq":      ("apps","Sequencer","Patterns and steps", PIN(5,8)+PIN(10,8)+PIN(20,8)+PIN(5,16)+PIN(10,16)+PIN(15,16)+PIN(20,16)+SIG(15,8)),
 "matrix":   ("apps","Patch matrix","Route modulation between apps", PIN(5,5)+PIN(12,5)+PIN(19,5)+PIN(5,12)+PIN(19,12)+PIN(5,19)+PIN(12,19)+PIN(19,19)+SIG(12,12)),
 "random":   ("apps","Random","Controlled randomness", R(3,3,18,18,4)+PIN(8,8)+PIN(12,12)+PIN(16,16)),
 # ---------------- SYSTEM
 "battery":  ("system","Battery","Battery level", R(2,7,17,10)+P("M22 11v2 M6 12H11")),
 "usbc":     ("system","USB-C","USB-C port", R(3,8,18,8,4)+P("M8 12H16")),
 "power":    ("system","Power","Power", P("M7 6.5A8 8 0 1 0 17 6.5 M12 3V11")),
 # ---------------- AIR
 "wifi":     ("air","Wi-Fi","Wi-Fi", P("M3 9A13 13 0 0 1 21 9 M6 12.5A9 9 0 0 1 18 12.5 M9 16A5 5 0 0 1 15 16")+SIG(12,20)),
 "radio":    ("air","Bluetooth LE","Low-energy radio link", P("M7 7A7 7 0 0 0 7 17 M17 7A7 7 0 0 1 17 17 M4 4.5A11 11 0 0 0 4 19.5 M20 4.5A11 11 0 0 1 20 19.5")+SIG(12,12)),
}

# ---- colour maths ------------------------------------------------------------------------------------
def lum(h):
    h=h.lstrip("#"); c=[int(h[i:i+2],16)/255 for i in (0,2,4)]
    c=[v/12.92 if v<=.03928 else ((v+.055)/1.055)**2.4 for v in c]
    return .2126*c[0]+.7152*c[1]+.0722*c[2]
def ratio(a,b):
    la,lb=sorted((lum(a),lum(b)),reverse=True); return (la+.05)/(lb+.05)
DARK,PAPER="#17181A","#ECE9E3"

# ---- writers -----------------------------------------------------------------------------------------
G='fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"'
def standalone(markup, colour):
    m = markup.replace('class="dot"', f'class="dot" fill="{colour}" stroke="none"')
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="{colour}" '
            f'stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{m}</svg>\n')

def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w").write(text)

def build():
    A = os.path.join(SITE, "assets")
    # sprite
    syms = "\n".join(f'<symbol id="i-{k}" viewBox="0 0 24 24"><title>{v[1]}</title><g {G}>{v[3]}</g></symbol>' for k, v in S.items())
    write(os.path.join(A, "symbols.svg"),
          f'<svg xmlns="http://www.w3.org/2000/svg" style="display:none"><style>.dot{{fill:currentColor;stroke:none}}</style>\n{syms}\n</svg>\n')
    # individual
    for k, (cat, name, desc, mk) in S.items():
        write(os.path.join(A, "symbols", f"{k}.svg"), standalone(mk, CATS[cat][2]))
        write(os.path.join(A, "symbols", f"{k}-ink.svg"), standalone(mk, CATS[cat][3]))
    # json
    write(os.path.join(A, "symbols.json"), json.dumps({
        "grid": {"canvas": 24, "live": 20, "margin": 2, "stroke": 2, "dotPin": 2, "dotSignal": 4, "radius": 2},
        "categories": {k: {"label": v[0], "meaning": v[1], "dark": v[2], "ink": v[3]} for k, v in CATS.items()},
        "symbols": {k: {"category": v[0], "name": v[1], "meaning": v[2]} for k, v in S.items()}}, indent=1)+"\n")
    # tokens css
    css = ["/* Generated by tools/symbols.py. Do not edit by hand. */", ":root{"]
    for k, v in CATS.items(): css.append(f"  --{k}:{v[2]}; --{k}-ink:{v[3]};")
    css.append("}")
    for k in CATS: css.append(f".c-{k}{{color:var(--{k})}}")
    css.append(".sym{width:1.5em;height:1.5em;flex:none;display:inline-block;vertical-align:middle;fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round;stroke-linejoin:round}")
    css.append(".sym .dot{fill:currentColor;stroke:none}")
    write(os.path.join(A, "rove-tokens.css"), "\n".join(css)+"\n")
    # markdown spec
    md = ["# ROVE symbol and colour system", "",
          "One set of symbols for the website, the manuals and the on-device software. Generated by `tools/symbols.py`; edit that file, not the outputs.", "",
          "## Geometry (every symbol obeys all of it)", "",
          "- **Canvas** 24 x 24. **Live area** 20 x 20, which is a 2 px margin on every side.",
          "- **Stroke** 2 px, round caps, round joins. Stroke only: no filled shapes.",
          "- **Dots** are the only fills, and there are two sizes: *pin* (diameter 2) for points in a pattern, *signal* (diameter 4) for the one live thing. At most one signal dot per symbol.",
          "- **Corners** radius 2 on rectangles; 3.5 to 4 on pills and squircles.",
          "- **Keylines** circle 18 to 20, square 16 to 18, portrait 12 x 18, landscape 18 x 12. Optical size matches across the set: no symbol looks bigger than its neighbours.",
          "- **Grid** points on whole numbers, or on .5 where a 2 px stroke needs the pixel edge.",
          "- One idea per symbol. No letters or numbers inside symbols (labels sit beside them).",
          "- **Platter rule:** wherever the platter is drawn (symbol, drawings, renders, UI), its red dot sits between 12 and 3 o'clock, 1:30 by default, at 0.62 of the radius.",
          "- Minimum size 16 px on screen, 5 mm in print. Below 20 px use the symbol on its own, never with a caption inside it.", "",
          "## Colour families", "",
          "Muted on purpose: colour says *what kind of thing it is*, not how important it is, and it is used sparingly (symbols, small labels, hairlines), never as fills or gradients. Colour is never the only signal: every use pairs the colour with the symbol or a word.", "",
          "| Family | Meaning | On dark | On paper | Contrast on dark / paper |", "|---|---|---|---|---|"]
    for k, v in CATS.items():
        md.append(f"| **{v[0]}** | {v[1]} | `{v[2]}` | `{v[3]}` | {ratio(v[2],DARK):.1f} : 1 / {ratio(v[3],PAPER):.1f} : 1 |")
    md += ["", "Graphite ground is `#17181A`, paper is `#ECE9E3`. Brand red `#CC2C00` is reserved for the platter dot and the ROVE logo; it is not a family.", "",
           "## The set", "", "| Symbol | Name | Family | Means |", "|---|---|---|---|"]
    for k, (cat, name, desc, _) in S.items():
        md.append(f"| `{k}` | {name} | {CATS[cat][0]} | {desc} |")
    md += ["", "## Using it", "",
           "- **Web:** `<svg class=\"sym c-patch\"><use href=\"assets/symbols.svg#i-cv\"/></svg>` and load `assets/rove-tokens.css`.",
           "- **Manuals / print:** use `assets/symbols/<id>-ink.svg` on paper, `assets/symbols/<id>.svg` on dark.",
           "- **Software:** `assets/symbols.json` lists every symbol with its family and both colours; render the SVGs at 16, 24 or 32 px (multiples of 8 keep the 2 px stroke crisp).",
           "- **Adding a symbol:** draw it on the grid in `tools/symbols.py`, pick a family, run the script, check `symbols.html`.", ""]
    write(os.path.join(ROOT, "docs", "SYMBOLS.md"), "\n".join(md))
    # reference sheet
    sheet(A)
    bad = [(k, ratio(v[2], DARK), ratio(v[3], PAPER)) for k, v in CATS.items() if ratio(v[2], DARK) < 7 or ratio(v[3], PAPER) < 4.5]
    print("symbols:", len(S), "families:", len(CATS), "contrast problems:", bad or "none")

def sheet(A):
    use = lambda k, cls="": f'<svg class="sym {cls}" aria-hidden="true"><use href="assets/symbols.svg#i-{k}"/></svg>'
    groups = ""
    for ck, cv in CATS.items():
        cells = "".join(f'<li><div class="big c-{ck}">{use(k)}</div><b>{v[1]}</b><small>{v[2]}</small><code>{k}</code></li>' for k, v in S.items() if v[0] == ck)
        groups += f'<section class="fam" style="--c:var(--{ck}-ink)"><header><h3 class="c-{ck}">{cv[0]}</h3><p>{cv[1]}</p><div class="sw"><i style="background:{cv[3]}"></i><code>{cv[3]} paper</code><i style="background:{cv[2]}"></i><code>{cv[2]} graphite</code></div></header><ul>{cells}</ul></section>'
    k = "midi"; mk = S[k][3]
    grid = "".join(f'<line x1="{i}" y1="0" x2="{i}" y2="24"/><line x1="0" y1="{i}" x2="24" y2="{i}"/>' for i in range(25))
    gc = CATS["patch"][2]
    fig = (f'<svg viewBox="-1 -1 26 26" class="cons"><g stroke="#34363A" stroke-width=".06">{grid}</g>'
           f'<rect x="2" y="2" width="20" height="20" fill="rgba(255,255,255,.035)" stroke="#6b6e72" stroke-width=".1" stroke-dasharray=".5 .4"/>'
           f'<circle cx="12" cy="12" r="10" fill="none" stroke="#6b6e72" stroke-width=".1" stroke-dasharray=".5 .4"/>'
           f'<rect x="3" y="3" width="18" height="18" fill="none" stroke="#4a4d51" stroke-width=".1"/>'
           f'<g {G.replace("currentColor", gc)} >{mk.replace("class=\"dot\"", "class=\"dot\" fill=\"" + gc + "\" stroke=\"none\"")}</g></svg>')
    rows = "".join(f'<tr><td><span class="c-{k}">{v[0]}</span></td><td><i style="background:{v[3]}"></i><code>{v[3]}</code></td><td><i style="background:{v[2]}"></i><code>{v[2]}</code></td><td>{ratio(v[3],PAPER):.1f} : 1</td><td>{ratio(v[2],DARK):.1f} : 1</td></tr>' for k, v in CATS.items())
    sizes = "".join(f'<div><svg class="sym c-sound" style="width:{n}px;height:{n}px" aria-hidden="true"><use href="assets/symbols.svg#i-speaker"/></svg><small>{n}</small></div>' for n in (16, 24, 32, 48, 64))
    pick = ("pads", "hand", "platter", "cv", "gate", "midi", "cart", "wifi", "battery", "phones")
    onpaper = "".join(f'<span class="c-{S[k][0]}">{use(k)}{S[k][1]}</span>' for k in pick)
    ondark = "".join(f'<span style="color:{CATS[S[k][0]][2]}">{use(k)}{S[k][1]}</span>' for k in pick)
    html = f'''<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>ROVE symbols and colour</title><link rel="icon" href="favicon.svg"><link rel="stylesheet" href="assets/rove-tokens.css">
<style>
:root{{color-scheme:light}}*{{box-sizing:border-box}}
.c-play{{color:var(--play-ink)}}.c-sound{{color:var(--sound-ink)}}.c-patch{{color:var(--patch-ink)}}.c-apps{{color:var(--apps-ink)}}.c-system{{color:var(--system-ink)}}.c-air{{color:var(--air-ink)}}
body{{margin:0;background:#ECE9E3;color:#17181A;font:400 1.0625rem/1.6 "Helvetica Neue",Helvetica,Arial,system-ui,sans-serif}}
.w{{width:min(1200px,100% - 40px);margin:0 auto;padding-block:56px 90px}}
h1{{font-weight:500;font-size:clamp(2.4rem,6vw,4.4rem);letter-spacing:-.03em;line-height:1;margin:0 0 16px}}h2{{font-weight:500;font-size:1.8rem;letter-spacing:-.02em;margin:72px 0 14px;border-top:1px solid #17181A;padding-top:18px}}h3{{font-weight:500;font-size:1.5rem;letter-spacing:-.02em;margin:0}}
p{{margin:0 0 12px;color:#5A5C5F;max-width:46em}}code{{font:500 .76rem ui-monospace,Menlo,monospace;color:#5A5C5F}}
.eyebrow{{font:500 .72rem ui-monospace,Menlo,monospace;letter-spacing:.2em;text-transform:uppercase;color:#5A5C5F;margin-bottom:16px}}
.cons{{width:min(520px,100%);background:#17181A;border-radius:2px;display:block}}
.two{{display:grid;gap:36px;grid-template-columns:minmax(0,520px) minmax(0,1fr);align-items:start}}@media(max-width:860px){{.two{{grid-template-columns:1fr}}}}
.rules{{margin:0;padding-left:1.2em;color:#5A5C5F}}.rules li{{margin:8px 0}}.rules b{{color:#17181A;font-weight:500}}
table{{border-collapse:collapse;width:100%;margin-top:14px}}td,th{{text-align:left;padding:12px 10px;border-bottom:1px solid #C8C3B9;font-size:.95rem}}th{{font:500 .7rem ui-monospace,monospace;letter-spacing:.14em;text-transform:uppercase;color:#5A5C5F}}
td i{{display:inline-block;width:18px;height:18px;border-radius:2px;vertical-align:middle;margin-right:8px}}
.fam{{margin-top:44px;border-top:2px solid var(--c);padding-top:18px}}.fam header{{display:grid;gap:6px 40px;grid-template-columns:minmax(0,1fr) auto;align-items:end;margin-bottom:20px}}.fam header p{{margin:0}}.sw{{display:flex;align-items:center;gap:6px 10px;flex-wrap:wrap}}.sw i{{width:16px;height:16px;border-radius:2px;display:inline-block}}
.fam ul{{list-style:none;margin:0;padding:0;display:grid;grid-template-columns:repeat(auto-fill,minmax(150px,1fr));gap:1px;background:#C8C3B9;border:1px solid #C8C3B9}}
.fam li{{padding:16px 14px 14px;background:#F4F2EE;display:flex;flex-direction:column;gap:3px}}.fam li small{{color:#5A5C5F;font-size:.78rem;line-height:1.35;min-height:2.1em}}
.big{{margin-bottom:10px}}.big .sym{{width:48px;height:48px}}
.sizes{{display:flex;align-items:flex-end;gap:30px;margin-top:20px}}.sizes div{{display:flex;flex-direction:column;gap:8px;align-items:center}}.sizes small{{color:#5A5C5F;font:500 .72rem ui-monospace,monospace}}
.strip{{border-radius:2px;padding:22px 26px;margin-top:18px;display:flex;flex-wrap:wrap;gap:16px 30px}}.strip span{{display:inline-flex;align-items:center;gap:8px;font-weight:500}}.strip .sym{{width:28px;height:28px}}
.strip.p{{background:#F4F2EE;border:1px solid #C8C3B9}}.strip.d{{background:#17181A}}
</style></head><body><div class="w">
<p class="eyebrow">ROVE &middot; design system</p>
<h1>Symbols and colour</h1>
<p>{len(S)} symbols in {len(CATS)} quiet colour families. One grid, one stroke, one set of rules, so a symbol means the same thing on the website, in the manual and on the device screen.</p>

<h2>One grid</h2>
<div class="two"><div>{fig}</div>
<ol class="rules">
<li><b>24 &times; 24 canvas, 20 &times; 20 live area.</b> A 2 px margin on every side, so nothing touches the edge.</li>
<li><b>2 px stroke, round caps and joins.</b> No filled shapes.</li>
<li><b>Two dot sizes only.</b> A <i>pin</i> (&oslash;2) for points in a pattern. A <i>signal</i> (&oslash;4) for the one live thing; at most one per symbol.</li>
<li><b>Corners radius 2</b> on rectangles, 3.5&ndash;4 on pills.</li>
<li><b>Shared keylines.</b> Circle 18&ndash;20, square 16&ndash;18, portrait 12 &times; 18, landscape 18 &times; 12, so no symbol looks bigger than its neighbour.</li>
<li><b>Whole-number coordinates</b> (or .5 where the stroke needs it), so lines stay crisp at 16, 24, 32 and 48 px.</li>
<li><b>One idea each, no text inside.</b> Labels sit beside the symbol.</li>
<li><b>Platter rule.</b> Wherever the platter is drawn, its red dot sits between 12 and 3 o&rsquo;clock.</li>
</ol></div>
<div class="sizes">{sizes}</div>

<h2>Six colour families</h2>
<p>Colour says what kind of thing it is, never how important it is, and it never works alone: it always comes with the symbol or a word. Used sparingly: symbols, small labels and hairlines.</p>
<table><tr><th>Family</th><th>On paper</th><th>On graphite</th><th>Contrast, paper</th><th>Contrast, graphite</th></tr>{rows}</table>
<div class="strip p">{onpaper}</div>
<div class="strip d">{ondark}</div>

<h2>The set</h2>
{groups}
</div></body></html>'''
    write(os.path.join(SITE, "symbols.html"), html)

if __name__ == "__main__":
    build()
