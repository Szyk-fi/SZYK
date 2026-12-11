#!/usr/bin/env python3
"""Regression checks for harmonic analysis and the actual browser companion.
Run with Python + Playwright (and optionally CHROMIUM=/path/to/chromium).
Uses a generated sine WAV; no copyrighted media or native server is required.
"""
import json
import math
import os
import re
import struct
import tempfile
import wave
from pathlib import Path
from playwright.sync_api import sync_playwright

root = Path(__file__).resolve().parent
rust = (root.parent.parent / "src/apps/psyche.rs").read_text()
client = re.search(r'const CLIENT: &str = r#"(.*?)"#;', rust, re.S).group(1)
pairs = [(a.replace("\\'", "'"), b.replace("\\'", "'")) for a, b in
         re.findall(r'\.replacen\("((?:[^"\\]|\\.)*)", "((?:[^"\\]|\\.)*)", 1\)', rust)]
assert len(pairs) == 12
stub = """<script>
window.mockFeatures={rms:.4,bass:.8,mid:.3,high:.1,onset:.6,centroid_hz:4000,source:'Test synthesizer',connected:true,clock_beat:1.75,clock_bpm:120,clock_running:false,clock_epoch:1,clock_bar_beats:4};
window.mockOffline=false;
window.fetch=async()=>{if(window.mockOffline)throw Error('offline');return {ok:true,json:async()=>({...window.mockFeatures})}};
</script>"""
lab = (root / "ROVE_PSYCHE_SYNESTHESIA.html").read_text()
work = (root / "ROVE_PSYCHE_SYNESTHESIA_WORKSTATION.html").read_text()
for i, (a, b) in enumerate(pairs):
    if i == 0 or i == len(pairs)-1:
        assert lab.count(a) == 1
        lab = lab.replace(a,b,1)
    if i != 0:
        assert work.count(a) == 1
        work = work.replace(a,b,1)
scripts = "".join("<script>"+(root/p).read_text()+"</script>" for p in ["performance.js","harmony.js","quick_audio.js"])
lab = lab.replace("</head>",stub+scripts+client+"</head>",1)
work = work.replace("</head>",stub+scripts+client+"</head>",1)

def fixture(notes, serial, length=4096, noise=0):
    seed=5
    x=[]
    for i in range(length):
        seed=(seed*1664525+1013904223)&0xffffffff
        x.append(sum(a*math.sin(math.tau*f*i/48000) for f,a in notes)+noise*(seed/2**32*2-1))
    w=[v*(.5-.5*math.cos(math.tau*i/(length-1))) for i,v in enumerate(x)]
    power=[]
    for k in range(342):
        r=sum(v*math.cos(math.tau*k*i/4096) for i,v in enumerate(w))
        im=sum(v*math.sin(math.tau*k*i/4096) for i,v in enumerate(w))
        power.append((r*r+im*im)/(length*length))
    return dict(harmonic_fft=4096,harmonic_samples=length,nominal_sample_rate=48000,
                harmonic_serial=serial,rms=math.sqrt(sum(v*v for v in x)/length),
                harmonic_power=power)

c=fixture([(261.626,.2),(329.628,.2),(391.995,.2)],1)
a=fixture([(220,.2),(261.626,.2),(329.628,.2)],3)
tone=fixture([(440,.5)],5)
noise=fixture([],6,noise=.4)
short=fixture([(440,.5)],7,length=256)
results={"checks":[],"errors":[]}
with tempfile.TemporaryDirectory() as tmp, sync_playwright() as pw:
    path=Path(tmp)/"A4.wav"
    with wave.open(str(path),"wb") as w:
        w.setparams((1,2,48000,0,"NONE","not compressed"))
        w.writeframes(b"".join(struct.pack("<h",int(.25*32767*math.sin(math.tau*440*i/48000))) for i in range(144000)))
    launch={"headless":True,"args":["--autoplay-policy=no-user-gesture-required"]}
    if os.environ.get("CHROMIUM"):
        launch["executable_path"]=os.environ["CHROMIUM"]
    browser=pw.chromium.launch(**launch)
    page=browser.new_page(viewport={"width":1400,"height":1000})
    page.on("pageerror",lambda e:results["errors"].append(str(e)))
    page.set_content(work,wait_until="domcontentloaded")
    page.wait_for_selector("#psy-harmony-status")
    assert page.evaluate("(q)=>PsycheHarmony.analyze(q).pitch.name",tone)=="A4"
    assert page.evaluate("(q)=>!PsycheHarmony.analyze(q).pitch&&!PsycheHarmony.analyze(q).chord",noise)
    assert page.evaluate("(q)=>!PsycheHarmony.analyze(q).available",short)
    results["checks"].append("Real synthetic spectra: tone, noise and short-window rejection")
    page.evaluate("(q)=>Object.assign(window.mockFeatures,q)",c)
    page.wait_for_function("window.ROVE_PSY_HARMONY?.available===true")
    page.evaluate("window.mockFeatures.harmonic_serial=2")
    page.wait_for_function("window.ROVE_PSY_HARMONY?.chord?.name==='C'")
    assert page.locator("[data-chroma]").count()==12
    results["checks"].append("Mocked bridge: C-major chord and twelve chroma bins")
    page.locator("#graphTab").click()
    page.locator('#graphNodes [data-node="n1"] .gh').click()
    opts=page.locator("#graphMod option").all_text_contents()
    assert all(x in opts for x in ["Pitch Class","Chord Root","Chord Minor","Harmonic Change","Chroma C","Chroma B"])
    results["checks"].append("New harmonic modulation sources in graph inspector")
    page.locator("#graphMod").select_option("Chord Root")
    assert page.evaluate("PsyGraph.validate(JSON.parse(JSON.stringify(graph))).nodes.find(n=>n.id==='n1').mod")=="Chord Root"
    results["checks"].append("Harmony modulation persists through graph validation")
    assert page.locator(".engine").count()==100 and page.locator("#patch option").count()==72 and page.locator("#graphFactory option").count()==47
    results["checks"].append("All 119 presets retained")
    page.evaluate("(q)=>Object.assign(window.mockFeatures,q)",a)
    page.wait_for_function("window.ROVE_PSY_HARMONY?.chroma[9]>.2&&!window.ROVE_PSY_HARMONY.chord")
    page.evaluate("window.mockFeatures.harmonic_serial=4")
    page.wait_for_function("window.ROVE_PSY_HARMONY?.chord?.name==='Am'")
    assert page.evaluate("window.ROVE_PSY_HARMONY.change")==1
    results["checks"].append("C to Am harmonic change pulse")
    page.evaluate("window.mockOffline=true")
    page.wait_for_function("document.querySelector('#psy-harmony-status').textContent==='NO ROVE AUDIO'")
    assert page.evaluate("PsycheHarmony.signal('Chord Root',window.ROVE_PSY_HARMONY)")==.5
    results["checks"].append("Disconnected pitch/root neutral")
    page.close()
    page=browser.new_page(viewport={"width":1400,"height":1000})
    page.on("pageerror",lambda e:results["errors"].append(str(e)))
    page.set_content(lab,wait_until="domcontentloaded")
    page.wait_for_selector("#psy-harmony-status")
    page.locator("#audioFile").set_input_files(str(path))
    page.locator("#audioPlay").click()
    page.wait_for_function("window.ROVE_PSY_HARMONY?.pitch?.name==='A4'",timeout=12000)
    assert abs(page.evaluate("window.ROVE_PSY_HARMONY.pitch.hz")-440)<2
    assert "LOCAL AUDIO" in page.locator("#psy-harmony-info").inner_text()
    results["checks"].append("Actual local WAV analyzed via Web Audio")
    page.locator("#audioPlay").click()
    page.wait_for_function("document.querySelector('#psy-harmony-info').textContent.includes('ROVE BUS')")
    results["checks"].append("Pausing local media returns to ROVE input")
    browser.close()
assert all(e=="WebGL2 required" for e in results["errors"]),results
print(json.dumps(results,indent=2))
