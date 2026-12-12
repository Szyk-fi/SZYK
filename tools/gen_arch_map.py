#!/usr/bin/env python3
"""Regenerates the ROVE OS architecture map: docs/ARCH_MAP.md and docs/arch_map.html.

Nothing in the map is typed by hand except tools/arch_map.json (which modules make up each OS layer, the
10-app set, and one sentence per host app). The rest is scanned on every run:

- the apps: every apps/<id>/manifest.toml (name, category, ports), joined to its code the same way build.rs
  does it (a file or folder in src/apps with `pub fn create(ctx: &crate::app::AppContext`, `module = ...`
  in the manifest, files pulled in by #[path] or include! belong to the module that pulls them in);
- what each app uses: plain text patterns in its own source files (comments and test files ignored), e.g.
  reading a published audio output, sending notes, following the clock, drawing its own 4K viewer picture,
  and which other apps' code it reuses (`crate::apps::<other>`);
- each OS layer's one-line description: the first sentence of the module's own `//!` doc comment.

Usage (from anywhere):
    python3 tools/gen_arch_map.py            rewrite both files
    python3 tools/gen_arch_map.py --check    exit 1 if either file is stale (what `cargo test` runs)

The output is deterministic (sorted, no dates), so a merge conflict in either file is resolved by running
this again. It needs only the Python standard library (3.8 or later), no cargo build.
"""
import html
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MD_OUT = os.path.join(ROOT, "docs", "ARCH_MAP.md")
HTML_OUT = os.path.join(ROOT, "docs", "arch_map.html")


# ---- manifests ------------------------------------------------------------------------------------------

def parse_toml(text):
    """The subset of TOML the manifests use: key = "str" | true/false | number | [ "a", "b" ] (may span lines),
    and [section] tables of "quoted key" = value. Enough for apps/*/manifest.toml, nothing more."""
    out, table = {}, None
    lines = text.splitlines()
    i = 0
    while i < len(lines):
        line = lines[i].strip()
        i += 1
        if not line or line.startswith("#"):
            continue
        if line.startswith("[") and not line.startswith("[["):
            table = line.strip("[]").strip()
            out.setdefault(table, {})
            continue
        if "=" not in line:
            continue
        key, val = line.split("=", 1)
        key = key.strip().strip('"')
        val = val.strip()
        if val.startswith("[") and val.count("[") > val.count("]"):
            while i < len(lines) and val.count("[") > val.count("]"):
                val += " " + lines[i].strip()
                i += 1
        dest = out[table] if table else out
        dest[key] = parse_value(val)
    return out


def parse_value(val):
    val = strip_toml_comment(val)
    if val.startswith("["):
        return re.findall(r'"((?:[^"\\]|\\.)*)"', val)
    if val.startswith('"'):
        m = re.match(r'"((?:[^"\\]|\\.)*)"', val)
        return m.group(1).encode().decode("unicode_escape") if m else ""
    if val in ("true", "false"):
        return val == "true"
    try:
        return int(val)
    except ValueError:
        return val


def strip_toml_comment(val):
    q = False
    for k, c in enumerate(val):
        if c == '"' and (k == 0 or val[k - 1] != "\\"):
            q = not q
        elif c == "#" and not q:
            return val[:k].strip()
    return val.strip()


def load_manifests():
    apps = []
    adir = os.path.join(ROOT, "apps")
    for name in sorted(os.listdir(adir)):
        p = os.path.join(adir, name, "manifest.toml")
        if os.path.isfile(p):
            with open(p, encoding="utf-8") as f:
                m = parse_toml(f.read())
            if "id" in m:
                apps.append(m)
    return apps


# ---- code discovery (mirrors build.rs generate_app_modules) ----------------------------------------------

def read(path):
    try:
        with open(path, encoding="utf-8") as f:
            return f.read()
    except (OSError, UnicodeDecodeError):
        return ""


def discover_modules():
    adir = os.path.join(ROOT, "src", "apps")
    modules = {}
    for e in sorted(os.listdir(adir)):
        p = os.path.join(adir, e)
        if os.path.isdir(p) and os.path.isfile(os.path.join(p, "mod.rs")):
            modules[e] = os.path.join(p, "mod.rs")
        elif e.endswith(".rs") and e != "mod.rs":
            modules[e[:-3]] = p
    private = set()
    for path in modules.values():
        for line in read(path).splitlines():
            l = line.strip()
            if l.startswith("#[path") or l.startswith("include!("):
                parts = l.split('"')
                if len(parts) > 1:
                    private.add(os.path.basename(parts[1])[:-3] if parts[1].endswith(".rs") else parts[1])
    modules = {k: v for k, v in modules.items() if k not in private}
    factories = set()
    for k, path in modules.items():
        compact = re.sub(r"\s+", "", read(path))
        if "pubfncreate(ctx:&crate::app::AppContext" in compact:
            factories.add(k)
    return modules, factories


def module_files(entry):
    """Every source file of one module: its folder (if any), the sibling folder of a file module (dj.rs + dj/),
    and whatever it pulls in by #[path] or include!, transitively."""
    seen, todo = [], [entry]
    stem_dir = entry[:-3] if not entry.endswith("mod.rs") else os.path.dirname(entry)
    if os.path.isdir(stem_dir):
        for dp, _, fs in sorted(os.walk(stem_dir)):
            todo += [os.path.join(dp, f) for f in sorted(fs) if f.endswith(".rs")]
    while todo:
        f = os.path.normpath(todo.pop(0))
        if f in seen or not os.path.isfile(f):
            continue
        seen.append(f)
        for m in re.finditer(r'#\[path\s*=\s*"([^"]+)"\]|include!\(\s*"([^"]+)"', read(f)):
            rel = m.group(1) or m.group(2)
            todo.append(os.path.join(os.path.dirname(f), rel))
    return seen


def is_test_file(path):
    b = os.path.basename(path)
    return "test" in b or "/tests/" in path.replace(os.sep, "/")


def code_text(files):
    """Code of the files without // comments and without #[cfg(test)] modules at the end of a file."""
    out = []
    for f in files:
        if is_test_file(f):
            continue
        t = read(f)
        cut = t.find("#[cfg(test)]")
        if cut >= 0:
            t = t[:cut]
        t = re.sub(r"//[^\n]*", "", t)
        out.append(t)
    return "\n".join(out)


# ---- what an app uses ------------------------------------------------------------------------------------

# Key -> (label, regex over the app's code). Manifest-declared facts are added in scan_app.
CODE_SIGNALS = {
    "reads_audio": ("reads a published audio output (Source row)",
                    r"\bcycle_live\b|\bcycle_excluding\b|ReaderScope|audio_bus\.get\(|\bbus\.get\(|\bNO_SOURCE\b|\bsource_opt\b"),
    "note_out": ("sends notes on the note bus", r"\bNoteOut\b|note_bus::NoteRoute|\bNoteRoute\b"),
    "clock": ("follows or drives the shared clock", r"crate::clock\b"),
    "player": ("reads the player bus (raw pads and hands)", r"\bPlayerBus\b|player_bus\b"),
    "viewer_own": ("draws its own 4K viewer picture", r"fn\s+viewer_draw(_output)?\b"),
    "liquid": ("reads Liquid Light frames", r"liquid_light::(latest_frame|take_preview)"),
    "midi": ("talks to MIDI devices directly", r"\bmidi_devices\b|\bmidir::"),
    "audio_dev": ("talks to audio devices directly", r"\baudio_devices\b|\bcpal::"),
    "background": ("runs a background tick off screen", r"fn\s+background_tick\b"),
    "ffi": ("runs C/C++ DSP through FFI", r"_ffi::|\bcxx::"),
    "transport": ("has a start/stop transport (F3)", r"fn\s+toggle_running\b"),
    "mod_code": ("registers or writes mod bus values in code", r"\bModBus\b|modbus::"),
}

BUSES = [
    # key, title, file, how an app joins it (manifest or code), what the count means
    ("audio", "Audio bus", "src/audio_bus.rs"),
    ("notes", "Note bus", "src/note_bus.rs"),
    ("mod", "Mod bus", "src/modbus.rs"),
    ("mixer", "Mixer bus", "src/mixer_bus.rs"),
    ("clock", "Clock", "src/clock.rs"),
    ("player", "Player bus", "src/player_bus.rs"),
    ("viewer", "4K viewer", "src/viewer.rs"),
    ("liquid", "Light frames", "src/apps/liquid_light.rs"),
]


def panel_files():
    d = os.path.join(ROOT, "examples", "slint_common")
    try:
        return sorted(f[:-len("_panel.slint")] for f in os.listdir(d) if f.endswith("_panel.slint"))
    except OSError:
        return []


def designed_viewers():
    t = read(os.path.join(ROOT, "src", "viewer_designs", "mod.rs"))
    m = re.search(r"DESIGNED\s*:\s*&\[&str\]\s*=\s*&\[([^\]]*)\]", t)
    return set(re.findall(r'"([^"]+)"', m.group(1))) if m else set()


def scan(manifests, modules, factories):
    panels = panel_files()
    designed = designed_viewers()
    mod_to_ids = {}
    for m in manifests:
        mod_to_ids.setdefault(m.get("module", m["id"]), []).append(m["id"])
    app_modules = {k for k in modules if k in factories}
    files_of = {k: module_files(v) for k, v in modules.items()}
    code_of = {k: code_text(v) for k, v in files_of.items()}
    apps = []
    for m in manifests:
        mod = m.get("module", m["id"])
        code = code_of.get(mod, "")
        a = {
            "id": m["id"], "name": m.get("name", m["id"]), "category": m.get("category", "?"),
            "module": mod, "has_code": mod in factories,
            "files": [os.path.relpath(f, ROOT).replace(os.sep, "/") for f in files_of.get(mod, [])],
            "audio_out": m.get("audio_outputs", []),
            "audio_in": bool(m.get("audio_in", False)) or bool(m.get("audio_in_ports")),
            "audio_in_ports": m.get("audio_in_ports", []),
            "notes_in": bool(m.get("notes_in", False)),
            "note_outputs": m.get("note_outputs", []),
            "mod_in": [x for x in m.get("mod_inputs", []) if not x.startswith("Mixer: ")],
            "mod_out": m.get("mod_outputs", []),
            "mixer": any(x.startswith("Mixer: ") for x in m.get("mod_inputs", [])) or "MixerBus" in code or "mixer_bus" in code,
            "studio_tag": m.get("studio_tag", ""),
            "shared_module": len(mod_to_ids.get(mod, [])) > 1,
        }
        for key, (_, rx) in CODE_SIGNALS.items():
            a[key] = bool(re.search(rx, code))
        a["viewer"] = a["viewer_own"] or m["id"] in designed
        stem = next((p for p in panels if p == m["id"] or m["id"].startswith(p + "_") or p == mod), None)
        a["panel"] = stem + "_panel.slint" if stem else ""
        reuse, kits = set(), set()
        for r in re.findall(r"crate::apps::([a-z_0-9]+)", code):
            if r == mod or r.startswith(mod + "_"):
                continue
            ids = mod_to_ids.get(r, [])
            if r in app_modules and len(ids) == 1:
                reuse.add(ids[0])
            elif r in app_modules and ids:
                # one module behind several manifests (collection, mi_analog): the code is shared, not one app
                kits.add(r)
            elif r in modules or os.path.exists(os.path.join(ROOT, "src", "apps", r + ".rs")):
                kits.add(r)
        a["reuses"] = sorted(reuse)
        a["kits"] = sorted(kits)
        a["buses"] = bus_keys(a)
        apps.append(a)
    return apps


def bus_keys(a):
    k = []
    if a["audio_out"] or a["audio_in"] or a["reads_audio"]:
        k.append("audio")
    if a["notes_in"] or a["note_outputs"] or a["note_out"]:
        k.append("notes")
    if a["mod_in"] or a["mod_out"]:
        k.append("mod")
    if a["mixer"]:
        k.append("mixer")
    for key in ("clock", "player", "viewer", "liquid"):
        if a[key]:
            k.append(key)
    return k


def first_sentence(path, symbol=None):
    t = read(os.path.join(ROOT, path))
    if not t:
        return None
    lines = []
    if symbol:
        # the comment block right above `fn symbol` (build.rs keeps its doc as // lines at the top of the file)
        src = t.splitlines()
        for idx, l in enumerate(src):
            if re.search(r"fn\s+" + re.escape(symbol) + r"\b", l):
                j = idx - 1
                while j >= 0 and src[j].strip().startswith("//"):
                    lines.insert(0, src[j].strip().lstrip("/").strip())
                    j -= 1
                break
        if not lines:
            for l in src:
                if l.startswith("//"):
                    lines.append(l.lstrip("/").strip())
                elif lines:
                    break
    else:
        for l in t.splitlines():
            s = l.strip()
            if s.startswith("//!"):
                lines.append(s[3:].strip())
            elif s.startswith("//") and path.endswith((".cpp", ".hpp")):
                lines.append(s[2:].strip())
            elif lines or (s and not s.startswith("#")):
                break
    text = " ".join(x for x in lines if x)
    text = re.sub(r"\s+", " ", text).strip()
    if not text:
        return ""
    m = re.match(r"(.+?(?<!e\.g)(?<!i\.e)\.)(\s+[A-Z(`]|$)", text)
    s = m.group(1) if m else text
    if len(s) > 240:
        s = s[:240].rsplit(" ", 1)[0].rstrip(",;:-") + " ..."
    return s if s.endswith((".", "...")) else s + "."


# ---- building the model ----------------------------------------------------------------------------------

def build():
    with open(os.path.join(ROOT, "tools", "arch_map.json"), encoding="utf-8") as f:
        cfg = json.load(f)
    manifests = load_manifests()
    modules, factories = discover_modules()
    apps = scan(manifests, modules, factories)
    by_id = {a["id"]: a for a in apps}

    layers = []
    for L in cfg["layers"]:
        parts = []
        for p in L["parts"]:
            exists = os.path.exists(os.path.join(ROOT, p["file"]))
            parts.append({"name": p["name"], "file": p["file"], "exists": exists,
                          "about": first_sentence(p["file"], p.get("symbol")) if exists else None,
                          "uses": p.get("uses", ""), "feeds": p.get("feeds", [])})
        layers.append({"name": L["name"], "parts": parts})

    bus_users = {}
    for key, title, path in BUSES:
        users = [a["id"] for a in apps if key in a["buses"]]
        bus_users[key] = users

    hosts = []
    for h in cfg["hosts"]:
        a = by_id.get(h["app"])
        hosts.append({"app": h["app"], "role": h["role"], "exists": a is not None,
                      "name": a["name"] if a else h["app"],
                      "evidence": evidence(a) if a else [],
                      "reuses": a["reuses"] if a else []})

    core = []
    for c in cfg["core_set"]:
        app = c.get("app")
        if app:
            status = "built" if app in by_id else "MISSING"
        elif c.get("file"):
            status = "shell" if os.path.exists(os.path.join(ROOT, c["file"])) else "MISSING"
        else:
            status = "planned"
        today = c.get("today")
        core.append({"name": c["name"], "app": app, "status": status, "note": c.get("note", ""),
                     "today": today if today in by_id else None, "file": c.get("file")})
    core_ids = {c["app"] for c in core if c["app"]} | {c["today"] for c in core if c["today"]}
    host_ids = {h["app"] for h in hosts}

    reused_by = {}
    for a in apps:
        for r in a["reuses"]:
            reused_by.setdefault(r, []).append(a["id"])

    cats = {}
    for a in apps:
        cats[a["category"]] = cats.get(a["category"], 0) + 1

    return {"apps": apps, "layers": layers, "bus_users": bus_users, "hosts": hosts, "core": core,
            "core_ids": sorted(core_ids), "host_ids": sorted(host_ids), "reused_by": reused_by,
            "categories": dict(sorted(cats.items())),
            "audio_sources": sum(len(a["audio_out"]) for a in apps),
            "mod_inputs": sum(len(a["mod_in"]) for a in apps),
            "mod_outputs": sum(len(a["mod_out"]) for a in apps),
            "no_code": [a["id"] for a in apps if not a["has_code"]]}


def kit_users(apps):
    u = {}
    for a in apps:
        for k in a["kits"]:
            u.setdefault(k, []).append(a["id"])
    return u


def evidence(a):
    e = []
    if a["audio_out"]:
        e.append("publishes audio (" + ", ".join(a["audio_out"]) + ")")
    if a["reads_audio"]:
        e.append("reads published audio outputs")
    if a["audio_in"]:
        e.append("takes audio in" + (" (" + ", ".join(a["audio_in_ports"]) + ")" if a["audio_in_ports"] else ""))
    if a["note_outputs"] or a["note_out"]:
        e.append("plays other instruments over the note bus")
    if a["notes_in"]:
        e.append("is played over the note bus")
    if a["mod_out"]:
        e.append("publishes %d mod outputs" % len(a["mod_out"]))
    if a["mod_in"]:
        e.append("takes %d mod inputs" % len(a["mod_in"]))
    if a["clock"]:
        e.append("on the shared clock")
    if a["viewer"]:
        e.append("own 4K viewer picture")
    if a["liquid"]:
        e.append("shows Liquid Light")
    if a["reuses"]:
        e.append("embeds code from " + ", ".join(a["reuses"]))
    if a["kits"]:
        e.append("uses shared modules " + ", ".join(a["kits"]))
    return e


# ---- markdown --------------------------------------------------------------------------------------------

def yes(b):
    return "x" if b else ""


def link(path, text=None, base="docs"):
    rel = os.path.relpath(os.path.join(ROOT, path), os.path.join(ROOT, base)).replace(os.sep, "/")
    return "[%s](%s)" % (text or ("`%s`" % path), rel)


def render_md(M):
    apps = M["apps"]
    by_id = {a["id"]: a for a in apps}
    o = []
    w = o.append
    w("# ROVE OS architecture map\n")
    w("Generated by `tools/gen_arch_map.py` from the manifests and the code. Do not edit by hand: change the code,")
    w("a manifest, or `tools/arch_map.json` (layers, the 10-app set, host roles) and run the script. A browsable")
    w("version with a diagram is [arch_map.html](arch_map.html). The narrative tour is [ARCHITECTURE.md](ARCHITECTURE.md).\n")
    w("```sh\npython3 tools/gen_arch_map.py\n```\n")
    w("`tools/gen_counts.sh` and `tools/gen_app_ports.sh` run it too, and `cargo test` fails")
    w("(`docs_audit::tests::the_architecture_map_is_generated_and_current`) when an app was added or changed and the map was not regenerated.\n")
    w("%d apps installed (%s); %d published audio outputs; %d mod inputs and %d mod outputs declared.\n" % (
        len(apps), ", ".join("%d %s" % (n, c) for c, n in M["categories"].items()),
        M["audio_sources"], M["mod_inputs"], M["mod_outputs"]))

    w("## The layers\n")
    w("```mermaid\nflowchart TB")
    for i, L in enumerate(M["layers"]):
        w('  subgraph L%d["%s"]' % (i, L["name"]))
        for j, p in enumerate(L["parts"]):
            w('    L%dP%d["%s"]' % (i, j, p["name"]))
        w("  end")
    w('  H["Host apps: %s"]' % ", ".join(h["name"] for h in M["hosts"]))
    w('  C["10-app set"]')
    w('  O["%d other apps"]' % (len(apps) - len(set(M["core_ids"]) | set(M["host_ids"]))))
    w("  L0 --> L1 --> L2\n  L2 --> H\n  L2 --> C\n  L2 --> O\n  L3 --- L2\n  H --> C\n```\n")
    for L in M["layers"]:
        w("### %s\n" % L["name"])
        w("| Part | Code | What it is (from the module's own doc) |\n|---|---|---|")
        for p in L["parts"]:
            code = link(p["file"]) if p["exists"] else "`%s` **MISSING**" % p["file"]
            w("| %s | %s | %s |" % (p["name"], code, (p["about"] or "").replace("|", "\\|")))
        w("")

    w("## The shared buses\n")
    w("Nothing is hardwired between apps: they meet only on these. Counts are apps that use each one.\n")
    w("| Bus | Code | Apps | Who |\n|---|---|---|---|")
    for key, title, path in BUSES:
        users = M["bus_users"][key]
        shown = ", ".join(users) if len(users) <= 12 else ", ".join(users[:12]) + ", and %d more (see the app table)" % (len(users) - 12)
        w("| %s | %s | %d | %s |" % (title, link(path), len(users), shown))
    w("")
    nreaders = [a["id"] for a in apps if a["reads_audio"]]
    w("Apps that **read** other apps' published audio (a Source row): %s.\n" % ", ".join(nreaders))
    nsrc = [a["id"] for a in apps if a["note_outputs"]]
    w("Note sources (`note_outputs`, they play other instruments): %s.\n" % ", ".join(nsrc))

    w("## Host apps\n")
    w("Apps that hold other apps' sound, notes or code inside them.\n")
    for h in M["hosts"]:
        a = by_id.get(h["app"])
        w("### %s (`%s`)%s\n" % (h["name"], h["app"], "" if h["exists"] else " **MISSING**"))
        w(h["role"] + "\n")
        if a:
            w("- Code: " + ", ".join(link(f, "`%s`" % os.path.relpath(f, "src/apps")) for f in a["files"][:1]) +
              (" and %d more files" % (len(a["files"]) - 1) if len(a["files"]) > 1 else ""))
            w("- Scanned: " + ("; ".join(h["evidence"]) or "nothing on the buses") + ".")
            w("")

    w("## The 10-app set\n")
    w("| App | Status | Code today | Note |\n|---|---|---|---|")
    for c in M["core"]:
        if c["app"] and c["status"] == "built":
            code = "`%s` (%s)" % (c["app"], by_id[c["app"]]["name"])
        elif c["file"]:
            code = link(c["file"])
        elif c["today"]:
            code = "closest today: `%s` (%s)" % (c["today"], by_id[c["today"]]["name"])
        else:
            code = "`%s`" % c["app"] if c["app"] else ""
        w("| %s | %s | %s | %s |" % (c["name"], c["status"], code, c["note"]))
    w("")

    w("## Code reuse between apps\n")
    w("`crate::apps::<other>` in an app's code: it builds parts of another app inside itself.\n")
    w("| App | Embeds |\n|---|---|")
    for a in apps:
        if a["reuses"]:
            w("| %s | %s |" % (a["id"], ", ".join(a["reuses"])))
    w("")
    w("Shared code modules (not one app) used by apps: " + "; ".join(
        "`%s` by %s" % (k, ", ".join(sorted(v))) for k, v in sorted(kit_users(apps).items())) + ".")
    w("")

    w("## Every app\n")
    w("Columns: audio outputs published, reads others' audio, audio in, played by notes, sends notes, mod inputs / outputs, mixer channel, clock, 4K viewer picture, bespoke Slint panel.\n")
    w("| App | Name | Category | Out | Reads | In | Notes in | Notes out | Mod in/out | Mixer | Clock | Viewer | Panel |")
    w("|---|---|---|---|---|---|---|---|---|---|---|---|---|")
    for a in apps:
        w("| %s | %s | %s | %d | %s | %s | %s | %s | %d/%d | %s | %s | %s | %s |" % (
            a["id"] if a["has_code"] else a["id"] + " (no code)", a["name"].replace("|", "/"), a["category"],
            len(a["audio_out"]), yes(a["reads_audio"]), yes(a["audio_in"]), yes(a["notes_in"]),
            yes(a["note_outputs"] or a["note_out"]), len(a["mod_in"]), len(a["mod_out"]), yes(a["mixer"]),
            yes(a["clock"]), yes(a["viewer"]), yes(a["panel"])))
    w("")
    w("How each column is found: manifest fields (`audio_outputs`, `audio_in`, `notes_in`, `note_outputs`, `mod_inputs`, `mod_outputs`)")
    w("and text patterns in the app's own source files, test files and comments left out (see `CODE_SIGNALS` in the script). A pattern")
    w("match says the app's code uses the thing, not that a person has heard it work.")
    return "\n".join(o) + "\n"


# ---- html ------------------------------------------------------------------------------------------------

def render_html(M):
    data = json.dumps({
        "apps": [{k: a[k] for k in ("id", "name", "category", "audio_out", "reads_audio", "audio_in", "notes_in",
                                     "note_outputs", "note_out", "mod_in", "mod_out", "mixer", "clock", "viewer",
                                     "liquid", "panel", "reuses", "kits", "buses", "files", "studio_tag", "player",
                                     "ffi", "transport", "background", "midi", "audio_dev")} for a in M["apps"]],
        "layers": M["layers"], "bus_users": M["bus_users"], "hosts": M["hosts"], "core": M["core"],
        "buses": [{"key": k, "title": t, "file": p} for k, t, p in BUSES],
        "categories": M["categories"], "core_ids": M["core_ids"], "host_ids": M["host_ids"],
        "reused_by": M["reused_by"],
    }, sort_keys=True, separators=(",", ":")).replace("</", "<\\/")
    n = len(M["apps"])
    return HTML_TEMPLATE.replace("@@DATA@@", data).replace("@@N@@", str(n)).replace(
        "@@SVG@@", render_svg(M))


def esc(s):
    return html.escape(str(s), quote=True)


def render_svg(M):
    """The layered diagram, drawn here so the page needs no layout library."""
    W = 1200
    y = 20
    out = []
    rows = []

    def row(title, items, kind):
        nonlocal y
        h = 64
        out.append('<text x="20" y="%d" class="lt">%s</text>' % (y + 14, esc(title)))
        y += 24
        gap = 12
        bw = (W - 40 - gap * (len(items) - 1)) / max(1, len(items))
        boxes = []
        for i, (label, sub, key, cls) in enumerate(items):
            x = 20 + i * (bw + gap)
            out.append('<g class="node %s" data-key="%s" tabindex="0"><rect x="%.1f" y="%d" width="%.1f" height="%d" rx="10"/>'
                       '<text x="%.1f" y="%d" class="nt">%s</text><text x="%.1f" y="%d" class="ns">%s</text></g>' % (
                           cls, esc(key), x, y, bw, h, x + 12, y + 26, esc(label), x + 12, y + 46, esc(sub)))
            boxes.append((key, x + bw / 2, y, y + h))
        rows.append(boxes)
        y += h + 46
        return boxes

    L = M["layers"]
    bu = M["bus_users"]
    hw = row(L[0]["name"], [(p["name"], short(p), "file:" + p["file"], "hw" + ("" if p["exists"] else " missing")) for p in L[0]["parts"]], "hw")
    core = row(L[1]["name"], [(p["name"], short(p), "file:" + p["file"], "os" + ("" if p["exists"] else " missing")) for p in L[1]["parts"]], "os")
    bus_items = [("Mix engine", "audio.rs", "engine", "bus")]
    for k, t, _ in BUSES:
        bus_items.append((t, "%d app%s" % (len(bu[k]), "" if len(bu[k]) == 1 else "s"), k, "bus"))
    buses = row("Engine and shared buses", bus_items, "bus")
    hosts = row("Host apps", [(h["name"], h["app"], "app:" + h["app"], "host" + ("" if h["exists"] else " missing")) for h in M["hosts"]], "host")
    core_items = []
    for c in M["core"]:
        sub = c["app"] if c["status"] == "built" else ("in the shell" if c["status"] == "shell" else c["status"])
        key = "app:" + (c["app"] or c["today"] or "")
        core_items.append((c["name"], sub, key, "core " + c["status"].lower()))
    core_row = row("The 10-app set", core_items, "core")
    others = len(M["apps"]) - len(set(M["core_ids"]) | set(M["host_ids"]))
    cat_items = [(c.capitalize(), "%d apps" % n, "cat:" + c, "cat") for c, n in M["categories"].items()]
    row("All %d installed apps by category (%d outside the set above)" % (len(M["apps"]), others), cat_items, "cat")

    # edges: each device to the buses it feeds, and each host to the buses it uses
    edges = []
    bus_x = {k: x for (k, x, _, _) in buses}
    bus_top, bus_bot = buses[0][2], buses[0][3]
    for p, (k, x, top, bot) in zip(L[0]["parts"], hw):
        for f in p["feeds"]:
            if f in bus_x:
                edges.append((x, bot, bus_x[f], bus_top, "dev"))
    host_pos = {k: (x, top) for (k, x, top, _) in hosts}
    for h in M["hosts"]:
        a = next((a for a in M["apps"] if a["id"] == h["app"]), None)
        if not a:
            continue
        hx, htop = host_pos["app:" + h["app"]]
        for b in a["buses"]:
            if b in bus_x:
                edges.append((bus_x[b], bus_bot, hx, htop, "host"))
    e_svg = []
    for (x1, y1, x2, y2, cls) in edges:
        my = (y1 + y2) / 2
        e_svg.append('<path class="edge %s" d="M%.1f %d C%.1f %.1f %.1f %.1f %.1f %d"/>' % (cls, x1, y1, x1, my, x2, my, x2, y2))
    return ('<svg id="map" viewBox="0 0 %d %d" role="img" aria-label="ROVE OS layers: devices, shell and core, the shared buses, '
            'host apps, the 10-app set and every app by category">' % (W, y - 20)) + "".join(e_svg) + "".join(out) + "</svg>"


def short(p):
    return p["file"].split("/")[-1] if p["exists"] else "MISSING " + p["file"]


HTML_TEMPLATE = r"""<!DOCTYPE html>
<!-- Generated by tools/gen_arch_map.py. Do not edit by hand. -->
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>ROVE OS architecture map</title>
<meta name="claude:search" content="A generated map of the ROVE groovebox operating system: hardware and devices, the shell and app runtime, the shared audio, note, modulation and mixer buses, host apps and every installed app. Click a bus or app to see what connects to it, or filter the app table. A dark layered architecture diagram with an explorer table.">
<link rel="preconnect" href="https://fonts.googleapis.com"><link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=Space+Grotesk:wght@500;700&family=Inter:wght@400;600&display=swap" rel="stylesheet">
<style>
:root{color-scheme:dark;--bg:#0c0d10;--panel:#16181d;--line:#2a2e37;--ink:#ecebe6;--dim:#9a9ca3;--acc:#ff5a2b;--bus:#1d2b3a;--busb:#4f8cc9;--host:#2b1d17;--core:#1c2a22;--coreb:#5bbf8a}
:root[data-theme=light]{color-scheme:light;--bg:#f4f3ef;--panel:#ffffff;--line:#d5d3cc;--ink:#15161a;--dim:#5d5f66;--bus:#e3eef9;--busb:#2f6aa5;--host:#fbe9e2;--core:#e2f3ea;--coreb:#2d8a5c}
*{box-sizing:border-box;min-width:0}
body{margin:0;background:var(--bg);color:var(--ink);font:16px/1.55 Inter,system-ui,sans-serif;overflow-x:clip}
main{max-width:1240px;margin:0 auto;padding:28px 18px 60px}
h1{font:700 clamp(32px,5vw,50px)/1.05 "Space Grotesk",system-ui,sans-serif;margin:0 0 10px}
h2{font:700 26px/1.15 "Space Grotesk",system-ui,sans-serif;margin:44px 0 12px}
p{max-width:70ch}.lead{color:var(--dim);margin:0 0 18px}
.figs{display:flex;flex-wrap:wrap;gap:28px;margin:18px 0 22px}.figs b{display:block;font:700 34px/1 "Space Grotesk",sans-serif;color:var(--acc)}.figs span{color:var(--dim);font-size:14px}
figure{margin:0;background:var(--panel);border:1px solid var(--line);border-radius:14px;padding:10px}
figcaption{color:var(--dim);font-size:14px;padding:8px 6px 2px}
svg{width:100%;height:auto;display:block}
.lt{fill:var(--dim);font:600 13px Inter,sans-serif}
.node rect{fill:var(--panel);stroke:var(--line);stroke-width:1.2}
.node.bus rect{fill:var(--bus);stroke:var(--busb)}
.node.host rect{fill:var(--host);stroke:var(--acc)}
.node.core rect{fill:var(--core);stroke:var(--coreb)}
.node.core.planned rect{fill:none;stroke-dasharray:5 4}
.node.missing rect{stroke:#e5484d;stroke-dasharray:3 3}
.node{cursor:pointer}.node:focus{outline:none}.node:focus rect,.node:hover rect,.node.on rect{stroke:var(--acc);stroke-width:2.5}
.nt{fill:var(--ink);font:700 14px "Space Grotesk",sans-serif}.ns{fill:var(--dim);font:12px Inter,sans-serif}
.edge{fill:none;stroke:var(--dim);stroke-width:1.3;opacity:.45}.edge.host{stroke:var(--acc);opacity:.6}
#detail{margin-top:14px;background:var(--panel);border:1px solid var(--line);border-radius:14px;padding:16px 18px;min-height:90px}
#detail h3{margin:0 0 6px;font:700 20px "Space Grotesk",sans-serif}#detail p{margin:6px 0}
.chips{display:flex;flex-wrap:wrap;gap:6px;margin-top:8px}
.chip{font:13px Inter,sans-serif;border:1px solid var(--line);background:transparent;color:var(--ink);border-radius:999px;padding:6px 11px;cursor:pointer;min-height:32px}
.chip:hover,.chip:focus-visible{border-color:var(--acc);outline:none}
.controls{display:flex;flex-wrap:wrap;gap:10px;align-items:center;margin:8px 0 12px}
input,select{font:16px Inter,sans-serif;background:var(--panel);color:var(--ink);border:1px solid var(--line);border-radius:10px;padding:10px 12px;min-height:44px}
input:focus-visible,select:focus-visible{outline:2px solid var(--acc)}
.scroll{overflow-x:auto;border:1px solid var(--line);border-radius:14px}
table{border-collapse:collapse;width:100%;font-size:14px}
th,td{padding:8px 10px;border-bottom:1px solid var(--line);text-align:left;white-space:nowrap}
th{position:sticky;top:0;background:var(--panel);font-weight:600;color:var(--dim)}
td.c{text-align:center}tr.app{cursor:pointer}tr.app:hover td{background:var(--panel)}
.dot{display:inline-block;width:9px;height:9px;border-radius:50%;background:var(--acc)}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,280px),1fr));gap:14px}
.card{background:var(--panel);border:1px solid var(--line);border-radius:14px;padding:14px 16px}
.card h3{margin:0 0 4px;font:700 18px "Space Grotesk",sans-serif}.card p{margin:4px 0;font-size:15px}.muted{color:var(--dim)}
code{font-size:14px;overflow-wrap:anywhere}pre{overflow-x:auto;background:var(--panel);border:1px solid var(--line);border-radius:10px;padding:12px}
figure{overflow-x:auto}@media(max-width:700px){svg#map{min-width:900px}}
</style></head><body><main>
<h1>ROVE OS architecture map</h1>
<p class="lead">Generated from the code and the @@N@@ app manifests by <code>tools/gen_arch_map.py</code>. Apps meet only on the shared buses; host apps hold other apps' sound, notes or code. Click any box, bus or app.</p>
<div class="figs" id="figs"></div>
<figure>@@SVG@@<figcaption>Devices feed the engine's buses; every app joins the buses it uses. Grey lines: the buses each device feeds. Orange lines: the buses each host app is on.</figcaption></figure>
<div id="detail" aria-live="polite"><p class="muted">Pick a box above or an app below to see its connections.</p></div>
<h2>Host apps</h2><div class="grid" id="hosts"></div>
<h2>The 10-app set</h2><div class="grid" id="core"></div>
<h2>Every app</h2>
<div class="controls"><input id="q" type="search" placeholder="Search apps" aria-label="Search apps">
<select id="bus" aria-label="Filter by bus"><option value="">Any bus</option></select>
<select id="cat" aria-label="Filter by category"><option value="">Any category</option></select><span id="count" class="muted"></span></div>
<div class="scroll"><table><thead><tr><th>App</th><th>Category</th><th>Out</th><th>Reads</th><th>In</th><th>Notes in</th><th>Notes out</th><th>Mod in/out</th><th>Clock</th><th>Viewer</th><th>Embeds</th></tr></thead><tbody id="rows"></tbody></table></div>
<h2>Regenerate</h2>
<p>Run after adding or changing an app. <code>cargo test</code> fails while the map is stale.</p>
<pre>python3 tools/gen_arch_map.py</pre>
<script id="data" type="application/json">@@DATA@@</script>
<script>
{
const D=JSON.parse(document.getElementById('data').textContent);
const $=s=>document.querySelector(s);
const e=s=>String(s).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const byId=Object.fromEntries(D.apps.map(a=>[a.id,a]));
const busT=Object.fromEntries(D.buses.map(b=>[b.key,b.title]));
const tick=v=>v?'<span class="dot" aria-label="yes"></span>':'';
$('#figs').innerHTML=[[D.apps.length,'apps installed'],[D.apps.filter(a=>a.audio_out.length).length,'publish audio'],[D.apps.filter(a=>a.reads_audio).length,'read others\' audio'],[D.apps.filter(a=>a.notes_in).length,'played by notes'],[D.apps.filter(a=>a.reuses.length).length,'embed another app']].map(([n,l])=>`<div><b>${n}</b><span>${l}</span></div>`).join('');
const chip=id=>`<button class="chip" data-app="${e(id)}">${e(byId[id]?byId[id].name:id)}</button>`;
function showApp(id){const a=byId[id];if(!a)return;
 const facts=[];
 if(a.audio_out.length)facts.push('Publishes audio: '+a.audio_out.map(e).join(', '));
 if(a.reads_audio)facts.push('Reads other apps\' published audio (Source row)');
 if(a.audio_in)facts.push('Takes audio in');
 if(a.notes_in)facts.push('Played over the note bus');
 if(a.note_outputs.length||a.note_out)facts.push('Sends notes'+(a.note_outputs.length?': '+a.note_outputs.map(e).join(', '):''));
 if(a.mod_in.length)facts.push(a.mod_in.length+' mod inputs');
 if(a.mod_out.length)facts.push(a.mod_out.length+' mod outputs');
 if(a.clock)facts.push('On the shared clock');
 if(a.viewer)facts.push('Own 4K viewer picture');
 if(a.liquid)facts.push('Shows Liquid Light frames');
 if(a.panel)facts.push('Bespoke Slint panel: '+e(a.panel));
 if(a.ffi)facts.push('C/C++ DSP through FFI');
 if(a.background)facts.push('Background tick');
 const rb=D.reused_by[id]||[];
 $('#detail').innerHTML=`<h3>${e(a.name)} <span class="muted">${e(a.id)} · ${e(a.category)}</span></h3><p>${facts.join(' · ')||'Uses no shared bus.'}</p>`+
 (a.reuses.length?`<p>Embeds code from:</p><div class="chips">${a.reuses.map(chip).join('')}</div>`:'')+
 (rb.length?`<p>Embedded by:</p><div class="chips">${rb.map(chip).join('')}</div>`:'')+
 `<p class="muted">${a.files.length} source files, first <code>${e(a.files[0]||'none')}</code></p>`;}
function showKey(k){
 if(k.startsWith('app:'))return showApp(k.slice(4));
 if(k.startsWith('cat:')){const c=k.slice(4);$('#cat').value=c;render();$('#detail').innerHTML=`<h3>${e(c)}</h3><div class="chips">${D.apps.filter(a=>a.category===c).map(a=>chip(a.id)).join('')}</div>`;return;}
 if(k.startsWith('file:')){let p=null;D.layers.forEach(L=>L.parts.forEach(x=>{if('file:'+x.file===k)p=x}));const f=k.slice(5);
  const fe=p&&p.feeds&&p.feeds.length?'<p>Feeds: '+p.feeds.map(x=>e(busT[x]||'Mix engine')).join(', ')+'</p>':'';
  $('#detail').innerHTML=`<h3>${e(p?p.name:f)}</h3><p>${e(p&&p.about||'')}</p>${fe}<p class="muted"><code>${e(f)}</code></p>`;return;}
 if(k==='engine'){let p=null;D.layers.forEach(L=>L.parts.forEach(x=>{if(x.file==='src/audio.rs')p=x}));$('#detail').innerHTML=`<h3>Mix engine</h3><p>${e(p&&p.about||'')}</p><p class="muted"><code>src/audio.rs</code></p>`;return;}
 const u=D.bus_users[k];if(u){let p=null;D.layers.forEach(L=>L.parts.forEach(x=>{if(x.uses===k)p=p||x}));
  $('#bus').value=k;render();
  $('#detail').innerHTML=`<h3>${e(busT[k]||k)} <span class="muted">${u.length} apps</span></h3><p>${e(p&&p.about||'')}</p><div class="chips">${u.map(chip).join('')}</div>`;return;}
 $('#detail').innerHTML=`<p class="muted">${e(k)}</p>`;}
document.querySelectorAll('.node').forEach(n=>{const go=()=>{document.querySelectorAll('.node.on').forEach(x=>x.classList.remove('on'));n.classList.add('on');showKey(n.dataset.key)};n.addEventListener('click',go);n.addEventListener('keydown',ev=>{if(ev.key==='Enter'||ev.key===' '){ev.preventDefault();go()}})});
document.addEventListener('click',ev=>{const b=ev.target.closest('[data-app]');if(b){showApp(b.dataset.app);$('#detail').scrollIntoView({block:'nearest'})}});
$('#hosts').innerHTML=D.hosts.map(h=>`<div class="card"><h3>${e(h.name)}</h3><p>${e(h.role)}</p><p class="muted">${e(h.evidence.join('; '))}</p>${h.exists?chip(h.app):'<p>MISSING</p>'}</div>`).join('');
$('#core').innerHTML=D.core.map(c=>`<div class="card"><h3>${e(c.name)}</h3><p>${c.status==='built'?'Built: '+chip(c.app):c.status==='shell'?'Part of the shell: <code>'+e(c.file)+'</code>':c.status==='planned'?'Planned'+(c.today?'; closest today '+chip(c.today):''):'MISSING '+e(c.app||'')}</p><p class="muted">${e(c.note||'')}</p></div>`).join('');
D.buses.forEach(b=>$('#bus').insertAdjacentHTML('beforeend',`<option value="${e(b.key)}">${e(b.title)}</option>`));
Object.keys(D.categories).forEach(c=>$('#cat').insertAdjacentHTML('beforeend',`<option value="${e(c)}">${e(c)}</option>`));
function render(){const q=$('#q').value.toLowerCase(),b=$('#bus').value,c=$('#cat').value;
 const rows=D.apps.filter(a=>(!q||(a.id+' '+a.name).toLowerCase().includes(q))&&(!b||a.buses.includes(b))&&(!c||a.category===c));
 $('#count').textContent=rows.length+' of '+D.apps.length;
 $('#rows').innerHTML=rows.map(a=>`<tr class="app" data-app="${e(a.id)}"><td><b>${e(a.name)}</b> <span class="muted">${e(a.id)}</span></td><td>${e(a.category)}</td><td class="c">${a.audio_out.length||''}</td><td class="c">${tick(a.reads_audio)}</td><td class="c">${tick(a.audio_in)}</td><td class="c">${tick(a.notes_in)}</td><td class="c">${tick(a.note_outputs.length||a.note_out)}</td><td class="c">${a.mod_in.length}/${a.mod_out.length}</td><td class="c">${tick(a.clock)}</td><td class="c">${tick(a.viewer)}</td><td>${e(a.reuses.join(', '))}</td></tr>`).join('');}
['#q','#bus','#cat'].forEach(s=>$(s).addEventListener('input',render));
render();
}
</script></main></body></html>
"""


def main():
    check = "--check" in sys.argv[1:]
    M = build()
    outs = {MD_OUT: render_md(M), HTML_OUT: render_html(M)}
    stale = []
    for path, text in outs.items():
        old = read(path)
        if old != text:
            if check:
                stale.append(os.path.relpath(path, ROOT))
            else:
                with open(path, "w", encoding="utf-8", newline="\n") as f:
                    f.write(text)
                print("wrote", os.path.relpath(path, ROOT))
    if stale:
        print("The architecture map is stale (%s): run python3 tools/gen_arch_map.py" % ", ".join(stale))
        return 1
    if check:
        print("architecture map is current")
    return 0


if __name__ == "__main__":
    sys.exit(main())
