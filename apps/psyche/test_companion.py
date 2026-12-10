#!/usr/bin/env python3
"""Optional Playwright test of the actual Rust companion's injected JavaScript.
This mocks the feature endpoint; it does not test the native Rust HTTP server,
audio bus, or WebGL renderer. Install playwright and Chromium to run it.
"""
import json
import os
import re
from pathlib import Path
from playwright.sync_api import sync_playwright

root = Path(__file__).resolve().parent
rust = (root.parent.parent / "src/apps/psyche.rs").read_text()
client = re.search(r'const CLIENT: &str = r#"(.*?)"#;', rust, re.S).group(1)
pairs = [
    (a.replace("\\'", "'"), b.replace("\\'", "'"))
    for a, b in re.findall(r'\.replacen\("((?:[^"\\]|\\.)*)", "((?:[^"\\]|\\.)*)", 1\)', rust)
]
# The final </head> insertion uses a Rust format expression and is not in pairs.
assert len(pairs) == 4, pairs
stub = """<script>
window.mockFeatures={rms:.4,bass:.8,mid:.3,high:.1,onset:.6,centroid_hz:4000,source:'Test synthesizer',connected:true};
window.mockOffline=false;
window.fetch=async()=>{if(window.mockOffline)throw Error('offline');return {ok:true,json:async()=>window.mockFeatures}};
</script>"""
lab = (root / "ROVE_PSYCHE_SYNESTHESIA.html").read_text()
work = (root / "ROVE_PSYCHE_SYNESTHESIA_WORKSTATION.html").read_text()
for i, (a, b) in enumerate(pairs):
    if i == 0:
        assert lab.count(a) == 1
        lab = lab.replace(a, b, 1)
    else:
        assert work.count(a) == 1
        work = work.replace(a, b, 1)
lab = lab.replace("</head>", stub + client + "</head>", 1)
work = work.replace("</head>", stub + client + "</head>", 1)
results = {"checks": [], "errors": []}
with sync_playwright() as pw:
    launch = {"headless": True}
    if os.environ.get("CHROMIUM"):
        launch["executable_path"] = os.environ["CHROMIUM"]
    browser = pw.chromium.launch(**launch)
    page = browser.new_page(viewport={"width": 1400, "height": 1000})
    page.on("pageerror", lambda e: results["errors"].append(str(e)))
    page.set_content(lab, wait_until="domcontentloaded")
    page.wait_for_function("document.querySelector('#rove-live-source')?.textContent.includes('Test synthesizer')")
    page.evaluate("ecoTest.pause()")
    results["checks"].append("Live companion source indicator received JSON")
    assert page.evaluate("""()=>{ecoTest.select('silverhalide');let base=ecoTest.snapshot();
        window.ROVE_PSY_FEATURES={bass:0};ecoTest.advance(45);
        let a=JSON.stringify(ecoTest.snapshot());ecoTest.restoreSnapshot(base);
        window.ROVE_PSY_FEATURES={bass:1};ecoTest.advance(45);
        return a!==JSON.stringify(ecoTest.snapshot())}""")
    results["checks"].append("Live bass changes actual laboratory simulation state")
    page.evaluate("window.mockOffline=true")
    page.wait_for_function("document.querySelector('#rove-live-source').textContent.includes('NO SIGNAL')&&window.ROVE_PSY_FEATURES.bass===0")
    results["checks"].append("Disconnected feature feed zeros stale values")
    page.close()
    page = browser.new_page(viewport={"width": 1400, "height": 1000})
    page.on("pageerror", lambda e: results["errors"].append(str(e)))
    page.set_content(work, wait_until="domcontentloaded")
    page.wait_for_function("document.querySelector('#rove-live-source')?.textContent.includes('Test synthesizer')")
    assert page.locator(".engine").count() == 100
    assert page.locator("#patch option").count() == 72
    assert page.locator("#graphFactory option").count() == 47
    results["checks"].append("All 100 engines and 119 existing factory patches retained")
    page.locator("#graphTab").click()
    page.locator('#graphNodes [data-node="n1"] .gh').click()
    opts = page.locator("#graphMod option").all_text_contents()
    assert all(x in opts for x in ["Live RMS", "Live Onset", "Live Centroid"])
    results["checks"].append("All three live modulation sources visible in graph inspector")
    src = re.search(r'function gSignal\(n\)\{[^\n]*\}', work).group(0)
    vals = page.evaluate("""src=>(new Function(src+
        ';return [gSignal({mod:"Live RMS"}),gSignal({mod:"Live Onset"}),gSignal({mod:"Live Centroid"})]'))()""", src)
    assert vals == [.4, .6, .4], vals
    results["checks"].append("Injected RMS, onset and centroid mapping values")
    browser.close()
assert all(e == "WebGL2 required" for e in results["errors"]), results
print(json.dumps(results, indent=2))
