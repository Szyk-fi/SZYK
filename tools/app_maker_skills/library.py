"""The skills source library: a curated list of DSP books, papers, manuals and source code (library.json), a
downloader that keeps real copies on the expansion drive, and the reader LEARN uses before it touches the web.

    python3 tools/app_maker_skills/skills.py library list
    python3 tools/app_maker_skills/skills.py library fetch
    python3 tools/app_maker_skills/skills.py library fetch --topic granular
    python3 tools/app_maker_skills/skills.py library fetch --only mi-eurorack --only dattorro-1

Layout under <store>/library/ (one folder per source, named by its id):
    <id>/meta.json     what was fetched, when, from where, the licence, and whether it may be shared
    <id>/<id>.pdf      kind pdf: the file itself; <id>/text/<id>.txt is its text (needs pdftotext, from poppler)
    <id>/text/*.txt    kind site: one file per page of the book or manual
    <id>/repo/         kind git: a shallow, sparse clone of just the DSP folders; `fetch` again pulls updates
    LIBRARY.md         the curated list with links, licences and what is on disk

Your own files go in <store>/my-files/ (any depth): .txt, .md, .pdf and source code. LEARN reads them first.

Why a curated list and not a bigger crawl: Wikipedia says what granular synthesis is; the Clouds and Beads
source says how a working one picks grain sizes, windows and densities, and that is what an app needs.
Standard library only (git and pdftotext are run as programs when present).
"""

from __future__ import annotations

import datetime as _dt
import json
import os
import re
import shutil
import subprocess
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
LIBRARY = os.path.join(HERE, "library.json")
# Files worth reading in a clone: code and docs. Build files, images and binaries are skipped.
TEXT_EXT = {".h", ".hpp", ".hh", ".c", ".cc", ".cpp", ".cxx", ".rs", ".dsp", ".lib", ".md", ".txt", ".rst",
            ".py", ".sc", ".schelp", ".ipp", ".inl", ".js"}
MAX_FILE = 400_000  # characters read from one file: a generated table is not knowledge


def load(path: str = LIBRARY) -> dict:
    with open(path) as fh:
        return json.load(fh)


def now() -> str:
    return _dt.datetime.now().isoformat(timespec="seconds")


# ----------------------------------------------------------------- matching a phrase to sources


def phrase_topics(lib: dict, phrase: str) -> list[str]:
    """Topics whose words appear in the phrase, whole words only ("va" must not match "wave")."""
    p = " " + re.sub(r"[^a-z0-9]+", " ", phrase.lower()) + " "
    return [t for t, words in lib["topics"].items() if any(f" {w} " in p for w in [t] + words)]


def matching(lib: dict, phrase: str) -> list[dict]:
    topics = set(phrase_topics(lib, phrase)) or {"basics"}
    return [s for s in lib["sources"] if topics & set(s["topics"])]


def terms(lib: dict, phrase: str) -> list[str]:
    """Words that mark a passage as about the phrase: its own words plus its topics' words."""
    own = [w for w in re.findall(r"[a-z0-9]+", phrase.lower()) if len(w) >= 3]
    for t in phrase_topics(lib, phrase):
        own += [w for w in lib["topics"][t] if len(w) >= 3]
    return sorted(set(own))


def score(text: str, words: list[str], phrase: str) -> int:
    low = text.lower()
    return sum(low.count(w) for w in words) + 5 * low.count(phrase.lower())


EMBED_MODEL = os.environ.get("ROVE_EMBED_MODEL", "nomic-embed-text")
SHORTLIST = 150  # passages embedded per learn: keywords cut 2000 documents down, meaning picks among these
EMBED_CHARS = 2000  # nomic-embed-text reads about 2k tokens; the start of a passage says what it is about


def ollama_embedder(host: str, model: str = EMBED_MODEL, post=None):
    """A function texts -> vectors using Ollama's /api/embed, or None when the model is not installed
    (`ollama pull nomic-embed-text`). `post` replaces the HTTP call in tests."""
    def call(path: str, body: dict | None):
        if post is not None:
            return post(path, body)
        req = urllib.request.Request(host.rstrip("/") + path, data=json.dumps(body).encode() if body else None,
                                     method="POST" if body else "GET", headers={"Content-Type": "application/json"})
        with urllib.request.urlopen(req, timeout=120) as r:
            return json.loads(r.read())
    try:
        names = [m.get("name", "") for m in call("/api/tags", None).get("models", [])]
    except Exception:
        return None
    if not any(n == model or n.startswith(model + ":") for n in names):
        return None

    def embed(texts: list[str]) -> list[list[float]]:
        out = []
        for i in range(0, len(texts), 16):
            out += call("/api/embed", {"model": model, "input": [t[:EMBED_CHARS] for t in texts[i:i + 16]]})["embeddings"]
        return out
    return embed


def cosine(a: list[float], b: list[float]) -> float:
    dot = sum(x * y for x, y in zip(a, b))
    na, nb = sum(x * x for x in a) ** 0.5, sum(y * y for y in b) ** 0.5
    return dot / (na * nb) if na and nb else 0.0


def pick(docs: list[dict], lib: dict, phrase: str, size: int, limit: int, embed=None) -> list[tuple[dict, str]]:
    """The `limit` chunks of `size` characters that best match the phrase. A 500-page book has a few pages
    on any one topic; sending the model only those is what makes a library usable with a 7B model.
    Keywords shortlist; with `embed`, meaning (cosine similarity to the phrase) orders the shortlist."""
    words = terms(lib, phrase)
    scored = []
    for d in docs:
        t = d["text"]
        for i in range(0, len(t), size):
            part = t[i:i + size]
            s = score(part, words, phrase)
            if s >= 3:
                scored.append((s, len(scored), d, part))
    scored.sort(key=lambda x: (-x[0], x[1]))
    if embed is not None and len(scored) > limit:
        short = scored[:SHORTLIST]
        try:
            vecs = embed([f"search_query: {phrase}"] + [f"search_document: {part}" for _, _, _, part in short])
        except Exception:
            vecs = None  # the embedding model failed: keywords alone still work
        if vecs:
            sims = [cosine(vecs[0], v) for v in vecs[1:]]
            order = sorted(range(len(short)), key=lambda i: (-sims[i], i))
            return [(short[i][2], short[i][3]) for i in order[:limit]]
    return [(d, part) for _, _, d, part in scored[:limit]]


# ----------------------------------------------------------------- reading what is on disk


def _read(path: str, run=subprocess.run) -> str:
    if path.lower().endswith(".pdf"):
        if not shutil.which("pdftotext"):
            return ""
        r = run(["pdftotext", "-layout", path, "-"], capture_output=True, text=True)
        return r.stdout if r.returncode == 0 else ""
    with open(path, errors="replace") as fh:
        return fh.read(MAX_FILE)


def _walk(root: str, exts: set[str]):
    for d, dirs, files in os.walk(root):
        dirs[:] = sorted(x for x in dirs if not x.startswith("."))
        for f in sorted(files):
            if os.path.splitext(f)[1].lower() in exts:
                yield os.path.join(d, f)


def docs(dest: str, lib: dict, phrase: str, own: str | None = None, run=subprocess.run) -> list[dict]:
    """Documents for a phrase: your own files first, then every fetched library source tagged with its topics."""
    out = []
    if own and os.path.isdir(own):
        for p in _walk(own, TEXT_EXT | {".pdf"}):
            t = _read(p, run)
            if t.strip():
                out.append({"url": p, "title": os.path.relpath(p, own), "licence": "your own file", "text": t})
    for s in matching(lib, phrase):
        home = os.path.join(dest, s["id"])
        if not os.path.exists(os.path.join(home, "meta.json")):
            continue  # not fetched yet; a failed fetch may still have left usable files, so it is read
        roots = [os.path.join(home, "text")] if s["kind"] in ("pdf", "site") else [os.path.join(home, "repo")]
        for root in roots:
            for p in _walk(root, TEXT_EXT):
                t = _read(p, run)
                if t.strip():
                    rel = os.path.relpath(p, home)
                    out.append({"url": s["url"] if s["kind"] != "git" else f"{s['url']} ({rel.removeprefix('repo/')})",
                                "title": f"{s['title']}: {rel}", "licence": s["licence"], "text": t, "file": p})
    return out


# ----------------------------------------------------------------- fetching


def _get_bytes(url: str, user_agent: str, timeout: float = 60) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": user_agent})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.read(200_000_000)


def _git(run, *args, cwd=None):
    r = run(["git", *args], cwd=cwd, capture_output=True, text=True)
    if r.returncode != 0:
        raise RuntimeError(f"git {' '.join(args[:2])}: {(r.stderr or r.stdout).strip()[-300:]}")


def fetch_one(s: dict, dest: str, fetcher, run=subprocess.run, get_bytes=None, user_agent: str = "ROVE") -> dict:
    home = os.path.join(dest, s["id"])
    os.makedirs(home, exist_ok=True)
    meta = {k: s[k] for k in ("id", "title", "kind", "url", "licence", "share", "topics")} | {"fetched": now(), "files": 0}
    kind = s["kind"]
    if kind == "pdf":
        data = (get_bytes or (lambda u: _get_bytes(u, user_agent)))(s["url"])
        if not data.startswith(b"%PDF"):
            raise RuntimeError("the link did not return a PDF")
        pdf = os.path.join(home, s["id"] + ".pdf")
        with open(pdf, "wb") as fh:
            fh.write(data)
        os.makedirs(os.path.join(home, "text"), exist_ok=True)
        text = _read(pdf, run)
        meta["files"] = 1
        meta["bytes"] = len(data)
        if text.strip():
            with open(os.path.join(home, "text", s["id"] + ".txt"), "w") as fh:
                fh.write(text)
        else:
            meta["note"] = "no text yet: install pdftotext (brew install poppler) and fetch again"
    elif kind == "site":
        import skills  # the crawler lives there; imported late so each module stays usable alone
        pages = skills.crawl(fetcher, [s["url"]], s.get("pages", 50), prefix=s["url"])
        if not pages:
            raise RuntimeError("no pages could be read (offline, or robots.txt says no)")
        tdir = os.path.join(home, "text")
        os.makedirs(tdir, exist_ok=True)
        index = []
        for i, p in enumerate(pages):
            name = f"{i:03d}_{skills.slug(p['title'])[:40]}.txt"
            with open(os.path.join(tdir, name), "w") as fh:
                fh.write(f"{p['title']}\n{p['url']}\n\n{p['text']}")
            index.append({"file": name, "url": p["url"], "title": p["title"]})
        with open(os.path.join(home, "pages.json"), "w") as fh:
            json.dump(index, fh, indent=1)
        meta["files"] = len(pages)
    elif kind == "git":
        repo = os.path.join(home, "repo")
        if os.path.isdir(os.path.join(repo, ".git")):
            _git(run, "pull", "--depth", "1", "--ff-only", cwd=repo)
        else:
            _git(run, "clone", "--depth", "1", "--filter=blob:none", "--sparse", s["url"], repo)
            _git(run, "sparse-checkout", "set", *s["paths"], cwd=repo)
        meta["files"] = sum(1 for _ in _walk(repo, TEXT_EXT))
        meta["paths"] = s["paths"]
    meta["ok"] = True
    return meta


def fetch(lib: dict, dest: str, only: list[str] | None = None, topics: list[str] | None = None, force: bool = False,
          fetcher=None, run=subprocess.run, get_bytes=None, log=print) -> list[dict]:
    """Download every source (or those named / tagged), skipping ones already on disk unless force or git
    (a git source is cheap to update). One failure costs that source, not the run."""
    import skills
    f = fetcher or skills.Fetcher()
    os.makedirs(dest, exist_ok=True)
    results = []
    for s in lib["sources"]:
        if only and s["id"] not in only:
            continue
        if topics and not set(topics) & set(s["topics"]):
            continue
        path = os.path.join(dest, s["id"], "meta.json")
        if s["kind"] == "link":
            results.append({"id": s["id"], "ok": True, "kind": "link"})
            continue
        if os.path.exists(path) and not force and s["kind"] != "git":
            with open(path) as fh:
                old = json.load(fh)
            if old.get("ok") and not old.get("note"):
                log(f"{s['id']}: already here ({old.get('files', 0)} files)")
                results.append(old)
                continue
        log(f"{s['id']}: fetching {s['kind']} {s['url']}")
        try:
            meta = fetch_one(s, dest, f, run=run, get_bytes=get_bytes, user_agent=skills.USER_AGENT)
            with open(path, "w") as fh:
                json.dump(meta, fh, indent=1)
            log(f"{s['id']}: ok, {meta['files']} files" + (f" ({meta['note']})" if meta.get("note") else ""))
        except Exception as e:
            meta = {"id": s["id"], "ok": False, "error": str(e), "fetched": now()}
            log(f"{s['id']}: failed: {e}")
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w") as fh:
                json.dump(meta, fh, indent=1)
        results.append(meta)
    write_index(lib, dest)
    return results


def write_index(lib: dict, dest: str) -> str:
    """LIBRARY.md: the curated list itself, by topic, with what is on disk. Readable without any tool."""
    lines = ["# ROVE skills source library", "", f"Updated {now()}. Sources marked 'keep private' may be read and "
             "learned from, but the downloaded copy is not yours to pass on.", ""]
    for t in lib["topics"]:
        rows = [s for s in lib["sources"] if t in s["topics"]]
        if not rows:
            continue
        lines += [f"## {t}", ""]
        for s in rows:
            meta_p = os.path.join(dest, s["id"], "meta.json")
            if s["kind"] == "link":
                state = "link only"
            elif os.path.exists(meta_p):
                with open(meta_p) as fh:
                    m = json.load(fh)
                state = f"on disk: {s['id']}/ ({m.get('files', 0)} files)" if m.get("ok") else f"failed: {m.get('error', '')[:80]}"
            else:
                state = "not fetched"
            share = "may be shared" if s["share"] else "keep private"
            lines.append(f"- [{s['title']}]({s['url']}): {s['kind']}, {s['licence']}, {share}. {state}")
        lines.append("")
    path = os.path.join(dest, "LIBRARY.md")
    with open(path, "w") as fh:
        fh.write("\n".join(lines))
    return path
