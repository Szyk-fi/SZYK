#!/usr/bin/env python3
"""Regenerates assets/third_party/licences.tsv (the list the device shows in Settings > About > Licences) and
assets/third_party/NOTICES.txt (the licence texts that must travel with a binary).

Sources, all read from the repository (run it from the repository root, on a machine with cargo and the
registry cache; crates that are not in the local cache are looked up on crates.io):
  * `cargo metadata`  -> every Rust crate in Cargo.lock (licence, authors, repository)
  * vendor/*          -> the vendored C/C++ trees (table VENDOR below, checked by a test against the folders)
  * docs/MI_MODULES.md and docs/MI_ALT_FIRMWARE.md -> the eurorack-module apps and firmwares that are built (shown under their own names, see docs/MI_RENAME.md)
  * docs/RETRO.md     -> the emulator cores (their crates are in Cargo.lock; git crates whose Cargo.toml has no
                         licence field are in OVERRIDES with the evidence)
  * MAME              -> the Neo Geo files that were transcribed from MAME (table MAME below)

`cargo test` (src/apps/settings_licences.rs) fails when a crate in Cargo.lock, a folder in vendor/ or a built MI
module has no row, so a new dependency cannot ship without a recorded licence.
Columns: kind, name, version, licence (SPDX), holder, source, note. A note starting REVIEW: is a licence
question that needs a person before a commercial release.
"""
import hashlib, json, os, re, subprocess, sys, time, urllib.request, glob

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "assets", "third_party")

CORES = {"tetanes-core", "super-sabicom", "super-sabicom-macro", "meru-interface", "phosphor-core", "phosphor-machines",
         "phosphor-macros", "rboy", "m68k", "z80", "ymfm-sys"}

# Git crates whose Cargo.toml has no `license` field: (licence, holder, evidence)
OVERRIDES = {
    "phosphor-core": ("MIT", "Patrick Lawrence", "LICENSE of github.com/patsoffice/phosphor-emulator @ 70c8eea; THIRD-PARTY.md also carries the MartyPC (MIT) notice for the 8088 core"),
    "phosphor-machines": ("MIT", "Patrick Lawrence", "LICENSE of github.com/patsoffice/phosphor-emulator @ 70c8eea"),
    "phosphor-macros": ("MIT", "Patrick Lawrence", "LICENSE of github.com/patsoffice/phosphor-emulator @ 70c8eea"),
    "rboy": ("MIT", "Mathijs van de Nes", "LICENSE of github.com/mvdnes/rboy @ 4aa8f62"),
}

# (name, licence, holder, source, note)
VENDOR = [
    ("airwindows", "MIT", "Chris Johnson (Airwindows)", "vendor/airwindows/LICENSE", ""),
    ("alt", "MIT", "Matthias Puech (Parasites firmwares)", "vendor/alt/parasites", "Parasite firmwares for Hail / Eddy / Spate; built on open-source firmware by Emilie Gillet (MIT)"),
    ("bridge", "MIT", "Portamax", "vendor/bridge", "first-party glue between the C++ engines and Rust"),
    ("dexed", "Apache-2.0", "Google Inc. (Raph Levien), Pascal Gauthier (Dexed msfa engine)", "vendor/dexed/LICENSE-APACHE-2.0", "Fjord's FM engine: only the msfa engine; the GPL-3.0 rest of Dexed is not included; Apache NOTICE requirements in vendor/dexed/NOTICE.md"),
    ("eurorack", "MIT", "Emilie Gillet", "vendor/eurorack/README.md", "STM32 module code and stmlib are MIT. The AVR projects (branches, edges, grids, avrlib, avrlibx) are GPL-3.0 and are NOT built into the product; the hardware designs are CC-BY-SA-3.0 (no code)"),
    ("gme", "LGPL-2.1-or-later", "Shay Green (Blargg), Game_Music_Emu 0.6.6", "vendor/gme/LICENSE-LGPL-2.1", "REVIEW: LGPL-2.1. Closed commercial distribution with static linking needs the LGPL relinking offer (object files or a shared library) and the notice; decide before shipping"),
    ("o_c", "MIT", "mxmxmx, Patrick Dowling, Tim Churches, Emilie Gillet, PJRC", "vendor/o_c/NOTICE.md", "Outcrop (Original firmware). REVIEW: about 35 upstream files carry no licence header and the project has no top-level licence file (see vendor/o_c/NOTICE.md); ask the maintainers or drop it before a commercial release"),
    ("o_c_hemi", "MIT", "Hemisphere applets for Ornaments & Crimes (Logarhythm, Jason Justian and others)", "vendor/o_c_hemi/NOTICE.md", "Outcrop (Twin applets). REVIEW: same upstream licensing gap as o_c, see its NOTICE.md"),
    ("o_c_phaz", "MIT", "O&C Phazerville firmware contributors", "vendor/o_c_phaz/NOTICE.md", "Outcrop (Extended applets). REVIEW: same upstream licensing gap as o_c, see its NOTICE.md"),
    ("orca", "MIT", "Hundredrabbits", "vendor/orca/LICENSE.md", "Lichen runs this engine (the livecoding language and C implementation by Hundredrabbits)"),
    ("tinysoundfont", "MIT", "Bernhard Schelling", "vendor/tinysoundfont/LICENSE", "Quarry's synth; includes the sfzero / stb_vorbis parts under their own permissive notices"),
]

MAME = [
    ("MAME src/devices/bus/neogeo/prot_cmc.cpp (CMC42/CMC40 tables and graphics decryption)", "BSD-3-Clause", "S. Smith, David Haywood, Fabio Priuli", "github.com/mamedev/mame (header checked 2026-11-05, last changed 023dc919e7)", "transcribed into src/apps/neogeo_cmc42_tables.rs and neogeo_core.rs (cmc42); keep this notice with binaries"),
    ("MAME src/devices/bus/neogeo/prot_sma.cpp (NEO-SMA, Metal Slug 3 bank and decrypt tables)", "BSD-3-Clause", "S. Smith, David Haywood, Fabio Priuli, Razoola, Mr.K", "github.com/mamedev/mame (header checked 2026-11-05, last changed 0fb0e9d242)", "reimplemented in src/apps/neogeo_core.rs (sma_*); keep this notice with binaries"),
    ("MAME src/mame/snk/neogeo.cpp (memory map and register behaviour used as reference)", "BSD-3-Clause", "Bryan McPhail, Ernesto Corvi, Andrew Prime, Zsolt Vasvari", "github.com/mamedev/mame (header checked 2026-11-05)", "documentation reference for addresses and behaviour; MAME as a whole is GPL, individual files are BSD-3-Clause as their headers say"),
]


def cargo_metadata():
    out = subprocess.run(["cargo", "metadata", "--format-version", "1", "--offline"], cwd=ROOT, capture_output=True, text=True)
    if out.returncode != 0:
        out = subprocess.run(["cargo", "metadata", "--format-version", "1", "--filter-platform", "aarch64-apple-darwin", "--offline"], cwd=ROOT, capture_output=True, text=True)
    if out.returncode != 0:
        print(out.stderr, file=sys.stderr)
        sys.exit(1)
    return json.loads(out.stdout)


def lock_packages():
    pk, cur = [], {}
    for line in open(os.path.join(ROOT, "Cargo.lock")):
        line = line.strip()
        if line == "[[package]]":
            if cur:
                pk.append(cur)
            cur = {}
        m = re.match(r'(name|version|source) = "(.*)"', line)
        if m:
            cur[m.group(1)] = m.group(2)
    if cur:
        pk.append(cur)
    return pk


def crates_io(name, version):
    time.sleep(1.1)
    req = urllib.request.Request(f"https://crates.io/api/v1/crates/{name}/{version}", headers={"User-Agent": "portamax-licence-generator (github.com/portamax)"})
    try:
        v = json.load(urllib.request.urlopen(req, timeout=30))["version"]
        return v.get("license") or "", ((v.get("published_by") or {}).get("name") or "")
    except Exception as e:
        print("crates.io lookup failed for", name, version, e, file=sys.stderr)
        return "", ""


def license_files(manifest_path):
    d = os.path.dirname(manifest_path)
    found = []
    for pat in ("LICENSE*", "LICENCE*", "COPYING*", "license*", "UNLICENSE*", "NOTICE*"):
        found += glob.glob(os.path.join(d, pat))
    return sorted(set(f for f in found if os.path.isfile(f)))


def previous():
    """Rows of the last run, so crates.io is only asked about crates it has not answered yet."""
    cache = {}
    try:
        for line in open(os.path.join(OUT, "licences.tsv")):
            c = line.rstrip("\n").split("\t")
            if len(c) == 7 and c[0] in ("crate", "core") and c[3] != "UNKNOWN":
                cache[(c[1], c[2])] = c
    except OSError:
        pass
    return cache


def main():
    os.makedirs(OUT, exist_ok=True)
    cache = previous()
    meta = cargo_metadata()
    by_key = {(p["name"], p["version"]): p for p in meta["packages"]}
    rows, texts = [], {}
    root_name = "portamax-sim"
    for lp in lock_packages():
        name, ver = lp["name"], lp["version"]
        if name == root_name:
            continue
        p = by_key.get((name, ver))
        kind = "core" if name in CORES else "crate"
        lic, holder, src = "", "", lp.get("source", "")
        if p:
            lic = p.get("license") or ""
            holder = ", ".join(a.split("<")[0].strip() for a in (p.get("authors") or []))[:120]
            src = p.get("repository") or src
            if not lic and p.get("license_file"):
                lic = "see " + os.path.basename(p["license_file"])
            for f in license_files(p["manifest_path"]):
                try:
                    t = open(f, errors="replace").read()
                except OSError:
                    continue
                h = hashlib.sha1(t.strip().encode()).hexdigest()
                texts.setdefault(h, (t.strip(), []))[1].append(f"{name} {ver}")
        if name in OVERRIDES and not lic:
            lic, holder, ev = OVERRIDES[name]
            src = (src + " " if src else "") + "(" + ev + ")"
        if not lic and (name, ver) in cache:
            lic, holder = cache[(name, ver)][3], holder or cache[(name, ver)][4]
        if not lic:
            lic, who = crates_io(name, ver)
            holder = holder or who
        note = ""
        if "Slint" in lic:
            note = "REVIEW: Slint is GPL-3.0, or the Slint Royalty-free licence (desktop, mobile and web; needs attribution), or the paid Slint Software licence. A closed commercial device (embedded) needs the Software licence, or the product must be GPL-3.0"
        rows.append((kind, name, ver, lic or "UNKNOWN", holder, src, note))
    for name, lic, holder, source, note in VENDOR:
        rows.append(("vendor", name, "", lic, holder, source, note))
    for name, lic, holder, source, note in MAME:
        rows.append(("mame", name, "", lic, holder, source, note))
    # The module apps that are built, under the names they ship as (docs/MI_RENAME.md); the product name of the
    # upstream modules is not used, the author is credited by name.
    NEW = {"Beads": "Mote", "Blades": "Ravine", "Blinds": "Lake", "Braids": "Ore", "Clouds": "Hail", "Ears": "Owl", "Elements": "Reed",
           "Frames": "Trek", "Kinks": "Shale", "Links": "Fork", "Marbles": "Gust", "Peaks": "Ridge", "Plaits": "Spring", "Rings": "Cove",
           "Ripples": "Strait", "Shades": "Ebb", "Shelves": "Terrace", "Stages": "Tier", "Streams": "Sluice", "Veils": "Mist",
           "Warps": "Shear", "Yarns": "Ford", "Tides (2013, `tides`)": "Eddy", "Tides (2018, `tides2`)": "Spate", "Tides (2013)": "Eddy"}
    mi = open(os.path.join(ROOT, "docs", "MI_MODULES.md")).read().splitlines()
    for line in mi:
        c = [x.strip() for x in line.strip().strip("|").split("|")]
        if len(c) >= 4 and re.match(r"(ported|modelled)", c[3]):
            lic = c[2]
            if lic.startswith("hardware"):
                lic = "CC-BY-SA-3.0 (hardware design; no firmware code)" if "cc-by-sa" in lic else lic
            firm = not lic.startswith("CC-BY-SA")
            note = ("Built on open-source firmware by Emilie Gillet" if firm else "Modelled from the published behaviour of an open-source hardware design by Emilie Gillet; no firmware code") + " (docs/MI_RENAME.md)"
            rows.append(("mi", NEW[c[0]], "", lic, "Emilie Gillet", "vendor/eurorack (docs/MI_MODULES.md)", note))
    alt = open(os.path.join(ROOT, "docs", "MI_ALT_FIRMWARE.md")).read().splitlines()
    for line in alt:
        c = [x.strip() for x in line.strip().strip("|").split("|")]
        if len(c) >= 8 and "**BUILT**" in c[7]:
            rows.append(("mi", f"{NEW.get(c[0], c[0])} {re.sub(r'[*]', '', c[1]).replace('Mini-Elements', 'Mini')}", "", c[4].split(" (")[0], c[2].replace(" (Mutable Instruments)", ""), c[3], "alternate firmware (docs/MI_ALT_FIRMWARE.md)"))
    order = {"core": 0, "mame": 1, "vendor": 2, "mi": 3, "crate": 4}
    rows.sort(key=lambda r: (order[r[0]], r[1].lower(), r[2]))
    with open(os.path.join(OUT, "licences.tsv"), "w") as f:
        for r in rows:
            f.write("\t".join(x.replace("\t", " ").replace("\n", " ") for x in r) + "\n")
    with open(os.path.join(OUT, "NOTICES.txt"), "w") as f:
        f.write("Third-party licence texts shipped with Portamax (generated by tools/gen_licences.py).\nThe list with versions is licences.tsv.\n")
        for h, (t, who) in sorted(texts.items(), key=lambda kv: kv[1][1][0].lower()):
            f.write("\n" + "=" * 78 + "\nUsed by: " + ", ".join(sorted(set(who))[:40]) + (" ..." if len(set(who)) > 40 else "") + "\n" + "=" * 78 + "\n" + t + "\n")
    unknown = [r for r in rows if r[3] == "UNKNOWN"]
    print(f"{len(rows)} rows, {len(texts)} distinct licence texts, {len(unknown)} UNKNOWN")
    for r in unknown:
        print("  UNKNOWN:", r[1], r[2])


main()
