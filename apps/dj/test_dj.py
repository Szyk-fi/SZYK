#!/usr/bin/env python3
"""Run locally with Playwright and Chromium; no external audio or server."""
import math, struct, tempfile, wave
from pathlib import Path
from playwright.sync_api import sync_playwright
root=Path(__file__).resolve().parent
with tempfile.TemporaryDirectory() as tmp, sync_playwright() as pw:
    path=Path(tmp)/"test.wav"
    with wave.open(str(path),"wb") as w:
        w.setparams((1,2,48000,0,"NONE","not compressed"))
        w.writeframes(b"".join(struct.pack("<h",int(.25*32767*math.sin(math.tau*440*i/48000))) for i in range(48000*8)))
    browser=pw.chromium.launch(headless=True)
    page=browser.new_page(viewport={"width":1200,"height":850})
    errors=[]
    page.on("pageerror",lambda e: errors.append(str(e)))
    page.set_content((root/"ROVE_DJ.html").read_text())
    for d in ["a","b"]:
        page.locator("#"+d+"file").set_input_files(str(path))
        page.wait_for_function("(id)=>deck.find(d=>d.id===id).peaks?.length===700",arg=d)
        page.locator("#"+d+"play").click()
        page.wait_for_function("(id)=>!deck.find(d=>d.id===id).audio.paused",arg=d)
    page.wait_for_function("deck.every(d=>d.audio.currentTime>.2)")
    page.locator("#abpm").fill("120")
    page.locator("#bbpm").fill("126")
    page.locator("#amatch").click()
    assert abs(page.evaluate("deck[0].audio.playbackRate")-1.05)<1e-6
    page.locator("#acue0").click()
    assert page.evaluate("deck[0].cues[0]") is not None
    page.locator("#cross").evaluate("(e)=>{e.value=0;e.dispatchEvent(new Event('input'))}")
    page.wait_for_function("deck[1].chain.cross.gain.value<.01")
    page.locator("#orientation").click()
    assert page.locator("#app").evaluate("(e)=>e.classList.contains('portrait')")
    page.locator("#panic").click()
    assert page.evaluate("deck.every(d=>d.audio.paused)")
    assert not errors,errors
    browser.close()
print("DJ browser integration checks passed")
