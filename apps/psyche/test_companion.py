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
assert len(pairs) == 12, pairs
stub = """<script>
window.mockFeatures={rms:.4,bass:.8,mid:.3,high:.1,onset:.6,centroid_hz:4000,source:'Test synthesizer',connected:true,clock_beat:1.75,clock_bpm:120,clock_running:false,clock_epoch:1,clock_bar_beats:4};
window.mockOffline=false;
window.fetch=async()=>{if(window.mockOffline)throw Error('offline');return {ok:true,json:async()=>window.mockFeatures}};
</script>"""
lab = (root / "ROVE_PSYCHE_SYNESTHESIA.html").read_text()
work = (root / "ROVE_PSYCHE_SYNESTHESIA_WORKSTATION.html").read_text()
for i, (a, b) in enumerate(pairs):
    if i == 0:
        assert lab.count(a) == 1
        lab = lab.replace(a, b, 1)
    elif i == len(pairs) - 1:
        assert lab.count(a) == work.count(a) == 1
        lab = lab.replace(a, b, 1)
        work = work.replace(a, b, 1)
    else:
        assert work.count(a) == 1
        work = work.replace(a, b, 1)
performance = "<script>" + (root / "performance.js").read_text() + "</script>"
harmony = "<script>" + (root / "harmony.js").read_text() + "</script>"
lab = lab.replace("</head>", stub + performance + harmony + client + "</head>", 1)
quick = "<script>" + (root / "quick_audio.js").read_text() + "</script>"
work = work.replace("</head>", stub + performance + harmony + quick + client + "</head>", 1)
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
    page.wait_for_function("document.querySelector('#psy-perf-status').textContent.includes('HOLD')")
    assert page.locator(".perflane").count() == 4
    assert page.locator("[data-perf-step]").count() == 64
    assert page.locator(".playhead").count() == 4
    assert page.locator(".playhead").first.get_attribute("data-perf-step") == "7"
    results["checks"].append("Four lane UI and clock-aligned playhead")
    lane = page.locator(".perflane").first
    lane.locator("select").nth(0).select_option("n1")
    lane.locator("select").nth(1).select_option("0")
    page.get_by_role("button", name="LOCKS OFF", exact=True).click()
    lane = page.locator(".perflane").first
    lane.get_by_role("button", name="Lane 1 step 8", exact=True).click()
    lane.locator("input").fill("87")
    lane.locator("input").press("Tab")
    assert page.evaluate("graph.performance.lanes[0].values[7]") == 87
    assert page.evaluate("PsychePerformance.locked(graph.performance,graph.nodes[0],0,1.75,42)") == 87
    results["checks"].append("Lock editing affects effective parameter")
    assert page.evaluate("PsyGraph.validate(JSON.parse(JSON.stringify(graph))).performance.lanes[0].values[7]") == 87
    results["checks"].append("Graph round-trip retains automation")
    page.get_by_role("button", name="NEXT 16", exact=True).click()
    assert page.locator("[data-perf-step]").first.get_attribute("data-perf-step") == "16"
    page.get_by_role("button", name="PREV 16", exact=True).click()
    results["checks"].append("Timeline paging works")
    page.get_by_role("button", name="ROVE SYNC", exact=True).click()
    assert page.evaluate("PsychePerformance.beat(6.5)") == 6.5
    page.get_by_role("button", name="LOCAL TEMPO", exact=True).click()
    assert page.evaluate("PsychePerformance.beat(6.5)") == 1.75
    results["checks"].append("Sync/local switch works")
    page.evaluate("window.mockFeatures.clock_beat=6.25;window.mockFeatures.clock_running=false")
    page.wait_for_function("PsychePerformance.beat(99)===6.25")
    page.evaluate("window.mockOffline=true")
    page.wait_for_function("document.querySelector('#rove-live-source').textContent.includes('NO SIGNAL')")
    assert page.evaluate("PsychePerformance.beat(99)") == 6.25
    results["checks"].append("Disconnect holds clock")
    # Reconnect the mocked audio feed and check the new quick-route editor.
    page.evaluate("window.mockOffline=false")
    page.wait_for_function("window.ROVE_PSY_FEATURES.connected===true")
    page.locator("#psy-quick-node").select_option("n1")
    page.locator("#psy-quick-target").select_option("0")
    page.locator("#psy-quick-source").select_option("Audio Bass")
    page.locator("#psy-quick-apply").click()
    assert page.evaluate("[graph.nodes[0],...(graph.nodes[0].routes||[])].some(r=>r.mod==='Audio Bass'&&r.target===0)")
    assert page.evaluate("PsyGraph.validate(JSON.parse(JSON.stringify(graph))).nodes.length") > 0
    assert page.evaluate("PsycheQuick.delta({mod:'Audio Bass',depth:70},0)") == 0
    assert page.evaluate("Math.abs(PsycheQuick.delta({mod:'Audio Bass',depth:70},.8)-56)<1e-8")
    page.wait_for_function("document.querySelector('#psy-quick-level').textContent==='80%'")
    assert page.evaluate("getComputedStyle(document.querySelector('#psy-pinned-preview')).position") == "sticky"
    page.evaluate("window.scrollTo(0,600)")
    assert abs(page.locator("#psy-pinned-preview").bounding_box()["y"]) < 2
    results["checks"].append("Quick audio route, graph persistence, signal meter and sticky monitor")
    page.locator("#psy-quick-remove").click()
    assert page.evaluate("![graph.nodes[0],...(graph.nodes[0].routes||[])].some(r=>r.mod==='Audio Bass'&&r.target===0)")
    results["checks"].append("Quick route removal")
    browser.close()
assert all(e == "WebGL2 required" for e in results["errors"]), results
print(json.dumps(results, indent=2))
