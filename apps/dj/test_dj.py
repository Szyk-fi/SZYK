#!/usr/bin/env python3
"""Run the actual browser suite locally with Playwright/Chromium."""
import math, struct, tempfile, wave
from pathlib import Path
from playwright.sync_api import sync_playwright
root=Path(__file__).resolve().parent
html=(root/"ROVE_DJ.html").read_text()
for script in ["dj_core.js","dj_performance.js"]:
    tag='<script src="'+script+'"></script>'
    assert html.count(tag)==1
    html=html.replace(tag,"<script>"+(root/script).read_text()+"</script>")
with tempfile.TemporaryDirectory() as tmp, sync_playwright() as pw:
    path=Path(tmp)/"test.wav"
    with wave.open(str(path),"wb") as w:
        w.setparams((1,2,48000,0,"NONE","not compressed"))
        w.writeframes(b"".join(struct.pack("<h",int(.25*32767*math.exp(-((i/48000)%.5)*30)*math.sin(math.tau*100*i/48000))) for i in range(48000*12)))
    browser=pw.chromium.launch(headless=True)
    page=browser.new_page(viewport={"width":1200,"height":850},accept_downloads=True)
    errors=[]
    page.on("pageerror",lambda e: errors.append(str(e)))
    page.set_content(html)
    page.wait_for_function("window.RoveDJ?.version==='performance-2'")
    assert page.locator(".deck").count()==4
    for d in ["a","b","c","d"]:
        page.locator("#"+d+"file").set_input_files(str(path))
        page.wait_for_function("(id)=>deck.find(d=>d.id===id).dna?.peaks.length===700",arg=d)
        assert page.evaluate("(id)=>Math.abs(+deck.find(d=>d.id===id).e('bpm').value-120)<3",d)
    for d in ["a","b"]:
        page.locator("#"+d+"play").click()
        page.wait_for_function("(id)=>!deck.find(d=>d.id===id).audio.paused",arg=d)
    page.wait_for_function("deck.slice(0,2).every(d=>d.audio.currentTime>.2)")
    page.locator("#abpm").fill("120")
    page.locator("#bbpm").fill("126")
    page.locator("#amatch").click()
    assert abs(page.evaluate("deck[0].audio.playbackRate")-1.05)<1e-6
    page.locator("#acue7").click()
    assert page.evaluate("deck[0].cues[7]") is not None
    page.locator("#cross").evaluate("(e)=>{e.value=0;e.dispatchEvent(new Event('input'))}")
    page.wait_for_function("deck[1].chain.cross.gain.value<.01")
    assert page.evaluate("RoveDJ.sessionObj().decks.length") == 4
    for name in ["LIBRARY","STEMS","REMIX","ARRANGE","VIDEO","HARDWARE","PERFORM"]:
        page.locator('[data-view="'+name+'"]').click()
        assert page.locator('[data-view="'+name+'"]').evaluate("(e)=>e.classList.contains('active')")
    page.locator('[data-view="REMIX"]').click()
    page.locator("#dj-tools .dj-panel:not([hidden]) .dj-mini input[type=file]").first.set_input_files(str(path))
    # The 12-second fixture must be rejected by the 10-second sampler limit.
    page.wait_for_function("document.querySelector('#dj-tools').textContent.includes('shorter than 10 seconds')")
    page.locator('[data-view="PERFORM"]').click()
    page.locator("#orientation").click()
    assert page.locator("#app").evaluate("(e)=>e.classList.contains('portrait')")
    page.locator("#panic").click()
    assert page.evaluate("deck.every(d=>d.audio.paused)")
    assert not errors,errors
    browser.close()
print("DJ browser integration checks passed")
