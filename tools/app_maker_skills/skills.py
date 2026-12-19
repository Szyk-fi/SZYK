#!/usr/bin/env python3
"""App Maker skills: learn a phrase ("granular synthesis") from open sources and distil it into a skill pack.

    python3 tools/app_maker_skills/skills.py learn "granular synthesis"
    python3 tools/app_maker_skills/skills.py learn "spring reverb" --url https://example.org/springs --crawl 20
    python3 tools/app_maker_skills/skills.py list
    python3 tools/app_maker_skills/skills.py library fetch     (download the curated library first: see library.py)

Two folders. The skills folder (--root) holds what App Maker reads: one note per skill, <slug>.md, in the
same format as the app's own LEARN SKILL notes (so SKILLS and ENABLE / DISABLE work on it), plus
<slug>.votes.json. The store (--store) holds the bulk: raw text, the source list and progress, which can be
large, so by default it goes on the expansion drive.

What it does, in order (progress goes to <store>/<slug>/status.json):

1. Gather: Wikipedia articles that match the phrase (search API, plain-text extracts), arXiv paper abstracts
   (Atom API), and any --url pages, following same-site links up to --crawl pages. Every arbitrary page is
   checked against the site's robots.txt and fetched at most once a second with an honest user agent.
2. Store: raw text under <store>/<slug>/raw/, with sources.json listing every URL, its title, when it was
   fetched and its licence where known (Wikipedia: CC BY-SA 4.0; arXiv abstracts: the author's licence).
3. Distil: each chunk of text goes to the local Ollama (same client shape as OrthoPilot's ollama.py:
   /api/generate, stream false, temperature 0, `format` = a JSON schema) and comes back as techniques,
   signal chains, parameter ranges and votes for App Maker's checklist options (the schema is App Maker's
   own: checklist_schema.json, generated from the Rust code). The answers are merged into <store>/<slug>/
   skill.json, the note <root>/<slug>.md (ASK OLLAMA reads it) and <root>/<slug>.votes.json (MAKE APP's
   random fill leans on it while the skill is enabled).

This is retrieval, not training: the model's weights never change. A skill pack is reusable notes the
maker reads, which is what a 7B model on a Mac mini can actually use. Standard library only.
"""

from __future__ import annotations

import argparse
import datetime as _dt
import html.parser
import json
import os
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import urllib.robotparser
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_HOST = os.environ.get("ROVE_OLLAMA_HOST", "http://127.0.0.1:11434")
DEFAULT_MODEL = os.environ.get("ROVE_OLLAMA_MODEL", "qwen2.5-coder:7b")
USER_AGENT = "ROVE-AppMaker-skills/1.0 (personal research tool; respects robots.txt)"
CHUNK = 6000
# Checklist items a skill votes on: the ones whose meaning comes from a technique, not taste.
VOTED = ["type", "engine", "table", "filter", "character", "movement", "modfx", "space", "envelope", "mood"]


def slug(phrase: str) -> str:
    s = re.sub(r"[^a-z0-9]+", "_", phrase.lower()).strip("_")
    return s or "skill"


# The desktop App Maker's sandbox (examples/app_maker_desktop/workspace.rs) keeps its skills here.
DESKTOP_SKILLS = os.path.expanduser("~/Library/Application Support/SZYK/ROVE App Maker/Sandbox/skills")
# Max's expansion drive. Bulk source text goes here when it is mounted.
EXPANSION = "/Volumes/Modulade/Modulade/rove-skills"


def default_root() -> str:
    """Where App Maker looks for skills: ROVE_SKILLS_DIR, else the desktop app's sandbox, else the repo's saves."""
    if os.environ.get("ROVE_SKILLS_DIR"):
        return os.environ["ROVE_SKILLS_DIR"]
    if os.path.isdir(DESKTOP_SKILLS):
        return DESKTOP_SKILLS
    return os.path.normpath(os.path.join(HERE, "..", "..", "saves", "skills"))


def default_store(root: str) -> str:
    if os.environ.get("ROVE_SKILLS_STORE"):
        return os.environ["ROVE_SKILLS_STORE"]
    if os.path.isdir(EXPANSION):
        return EXPANSION
    return os.path.join(root, "_sources")


# ----------------------------------------------------------------- fetching


class Fetcher:
    """GETs with a user agent, a polite delay per host and a robots.txt check for arbitrary pages."""

    def __init__(self, delay: float = 1.0, opener=None):
        self.delay = delay
        self.last: dict[str, float] = {}
        self.robots: dict[str, urllib.robotparser.RobotFileParser | None] = {}
        self.open = opener or self._urlopen

    def _urlopen(self, url: str, timeout: float = 30) -> str:
        req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
        with urllib.request.urlopen(req, timeout=timeout) as r:
            raw = r.read(4_000_000)
            charset = r.headers.get_content_charset() or "utf-8"
        return raw.decode(charset, errors="replace")

    def allowed(self, url: str) -> bool:
        p = urllib.parse.urlparse(url)
        base = f"{p.scheme}://{p.netloc}"
        if base not in self.robots:
            rp = urllib.robotparser.RobotFileParser()
            try:
                rp.parse(self.open(base + "/robots.txt").splitlines())
            except Exception:
                rp = None  # no robots.txt reachable: the site set no rules
            self.robots[base] = rp
        rp = self.robots[base]
        return rp is None or rp.can_fetch(USER_AGENT, url)

    def get(self, url: str, check_robots: bool = True) -> str | None:
        if check_robots and not self.allowed(url):
            return None
        host = urllib.parse.urlparse(url).netloc
        wait = self.last.get(host, 0) + self.delay - time.monotonic()
        if wait > 0:
            time.sleep(wait)
        self.last[host] = time.monotonic()
        try:
            return self.open(url)
        except (urllib.error.URLError, TimeoutError, ConnectionError, ValueError):
            return None


class _Text(html.parser.HTMLParser):
    SKIP = {"script", "style", "nav", "footer", "header", "noscript", "svg", "form"}

    def __init__(self, base: str):
        super().__init__(convert_charrefs=True)
        self.base = base
        self.parts: list[str] = []
        self.links: list[str] = []
        self.title = ""
        self._skip = 0
        self._in_title = False

    def handle_starttag(self, tag, attrs):
        if tag in self.SKIP:
            self._skip += 1
        if tag == "title":
            self._in_title = True
        if tag == "a":
            href = dict(attrs).get("href")
            if href:
                self.links.append(urllib.parse.urljoin(self.base, href.split("#")[0]))
        if tag in ("p", "br", "li", "h1", "h2", "h3", "h4", "tr", "div"):
            self.parts.append("\n")

    def handle_endtag(self, tag):
        if tag in self.SKIP and self._skip:
            self._skip -= 1
        if tag == "title":
            self._in_title = False

    def handle_data(self, data):
        if self._in_title:
            self.title += data
        elif not self._skip:
            self.parts.append(data)


def html_to_text(page: str, base: str) -> tuple[str, str, list[str]]:
    p = _Text(base)
    p.feed(page)
    text = re.sub(r"[ \t]+", " ", "".join(p.parts))
    text = re.sub(r"\n\s*\n+", "\n\n", text).strip()
    return p.title.strip(), text, p.links


def wikipedia(f: Fetcher, phrase: str, limit: int) -> list[dict]:
    api = "https://en.wikipedia.org/w/api.php?"
    q = urllib.parse.urlencode({"action": "query", "list": "search", "srsearch": phrase, "srlimit": limit, "format": "json"})
    raw = f.get(api + q, check_robots=False)  # the API is the sanctioned way in; robots.txt covers pages
    if not raw:
        return []
    out = []
    for hit in json.loads(raw).get("query", {}).get("search", []):
        title = hit["title"]
        q = urllib.parse.urlencode({"action": "query", "prop": "extracts", "explaintext": 1, "titles": title, "format": "json", "redirects": 1})
        page = f.get(api + q, check_robots=False)
        if not page:
            continue
        for p in json.loads(page).get("query", {}).get("pages", {}).values():
            text = p.get("extract", "")
            if len(text) > 400:
                out.append({"url": "https://en.wikipedia.org/wiki/" + urllib.parse.quote(title.replace(" ", "_")), "title": title,
                            "licence": "CC BY-SA 4.0 (Wikipedia)", "text": text})
    return out


def arxiv(f: Fetcher, phrase: str, limit: int) -> list[dict]:
    q = urllib.parse.urlencode({"search_query": f'all:"{phrase}"', "max_results": limit})
    raw = f.get("https://export.arxiv.org/api/query?" + q, check_robots=False)
    if not raw:
        return []
    ns = {"a": "http://www.w3.org/2005/Atom"}
    out = []
    try:
        root = ET.fromstring(raw)
    except ET.ParseError:
        return []
    for e in root.findall("a:entry", ns):
        title = " ".join((e.findtext("a:title", "", ns) or "").split())
        summary = " ".join((e.findtext("a:summary", "", ns) or "").split())
        url = e.findtext("a:id", "", ns)
        if summary:
            out.append({"url": url, "title": title, "licence": "arXiv abstract (author's licence)", "text": f"{title}\n\n{summary}"})
    return out


def crawl(f: Fetcher, seeds: list[str], limit: int, prefix: str | None = None) -> list[dict]:
    """Seed pages and same-site links from them, breadth first, robots.txt respected. With prefix, only links
    that start with it are followed (one book on a big site, not the whole site)."""
    out, seen, queue = [], set(), list(seeds)
    while queue and len(out) < limit:
        url = queue.pop(0)
        if url in seen or not url.startswith(("http://", "https://")):
            continue
        seen.add(url)
        page = f.get(url)
        if not page:
            continue
        title, text, links = html_to_text(page, url)
        if len(text) > 400:
            out.append({"url": url, "title": title or url, "licence": "unknown: check the site before sharing", "text": text})
        host = urllib.parse.urlparse(url).netloc
        queue += [l for l in links if urllib.parse.urlparse(l).netloc == host and l not in seen
                  and (prefix is None or l.startswith(prefix))]
    return out


# ----------------------------------------------------------------- distilling


def chunk_schema(checklist: dict) -> dict:
    props = checklist.get("properties", {})
    votes = {k: {"type": "array", "items": {"type": "string", "enum": props[k]["enum"]}, "maxItems": 3} for k in VOTED if k in props}
    return {
        "type": "object",
        "properties": {
            "techniques": {"type": "array", "maxItems": 6, "items": {"type": "object", "properties": {"name": {"type": "string"}, "how": {"type": "string"}}, "required": ["name", "how"]}},
            "signal_chains": {"type": "array", "maxItems": 4, "items": {"type": "string"}},
            "parameters": {"type": "array", "maxItems": 8, "items": {"type": "object", "properties": {"name": {"type": "string"}, "range": {"type": "string"}, "effect": {"type": "string"}}, "required": ["name", "range", "effect"]}},
            "checklist": {"type": "object", "properties": votes},
        },
        "required": ["techniques", "signal_chains", "parameters", "checklist"],
    }


def loaded_context(host: str, model: str) -> int | None:
    """The context size the model is loaded with now, if it is (Ollama's /api/ps)."""
    try:
        with urllib.request.urlopen(host.rstrip("/") + "/api/ps", timeout=10) as r:
            for m in json.loads(r.read()).get("models", []):
                if m.get("name") == model or m.get("model") == model:
                    return int(m["context_length"]) if m.get("context_length") else None
    except (OSError, ValueError, KeyError):
        pass
    return None


def generate_json(prompt: str, schema: dict, system: str, host: str = DEFAULT_HOST, model: str = DEFAULT_MODEL, post=None):
    # Ollama reloads the model whenever a request asks for a different context size than it is loaded
    # with. Other tools on the Mac use the same model at 32768, so a fixed size here made the two
    # take turns reloading it, and one reload hung for 10 minutes. Ask for whatever is loaded; when
    # nothing is, 8192 holds a 6000-character chunk, the schema and the answer.
    ctx = (loaded_context(host, model) if post is None else None) or 8192
    body = {"model": model, "prompt": prompt, "system": system, "stream": False, "format": schema, "keep_alive": "10m",
            "options": {"temperature": 0, "num_ctx": ctx, "num_predict": 1500}}
    if post is None:
        req = urllib.request.Request(host.rstrip("/") + "/api/generate", data=json.dumps(body).encode(), method="POST",
                                     headers={"Content-Type": "application/json"})
        with urllib.request.urlopen(req, timeout=300) as r:
            reply = json.loads(r.read())
    else:
        reply = post(body)
    return json.loads(reply.get("response", ""))


SYSTEM = ("You read source text about sound design and synthesis and extract what an instrument designer can use. "
          "Only state what the text supports. Short, concrete answers: technique names, how they work, signal chains "
          "written as A -> B -> C, parameter names with typical ranges and units. For the checklist, vote for the "
          "options that best realise what the text describes; leave a list empty when the text says nothing about it.")


def chunks(docs: list[dict], size: int = CHUNK):
    for d in docs:
        text = d["text"]
        for i in range(0, len(text), size):
            yield d, text[i:i + size]


def merge(phrase: str, answers: list[dict], n_sources: int) -> dict:
    techniques, chains, params, votes = {}, [], {}, {}
    for a in answers:
        for t in a.get("techniques", []):
            k = t.get("name", "").strip().lower()
            if k and k not in techniques:
                techniques[k] = {"name": t["name"].strip(), "how": t.get("how", "").strip()}
        for c in a.get("signal_chains", []):
            c = c.strip()
            if c and c not in chains:
                chains.append(c)
        for p in a.get("parameters", []):
            k = p.get("name", "").strip().lower()
            if k and k not in params:
                params[k] = {"name": p["name"].strip(), "range": p.get("range", "").strip(), "effect": p.get("effect", "").strip()}
        for item, opts in a.get("checklist", {}).items():
            for o in opts:
                votes.setdefault(item, {}).setdefault(o, 0)
                votes[item][o] += 1
    ranked = {item: sorted(v.items(), key=lambda kv: (-kv[1], kv[0])) for item, v in votes.items()}
    return {
        "phrase": phrase,
        "made": _dt.datetime.now().isoformat(timespec="seconds"),
        "sources": n_sources,
        "techniques": list(techniques.values())[:16],
        "signal_chains": chains[:8],
        "parameters": list(params.values())[:20],
        # Each item's options by how many chunks voted for them, most first: App Maker's random fill leans on these.
        "checklist_votes": {item: [{"option": o, "votes": n} for o, n in r[:3]] for item, r in ranked.items()},
    }


def notes(skill: dict, limit: int = 3500) -> str:
    """The short text App Maker adds to the model's prompt: densest first, cut to fit a 7B model's context.
    Its own knowledge() reads at most 1800 characters of a note, so the densest lines come first."""
    lines = [f"Learned from {skill['sources']} sources."]
    if skill["signal_chains"]:
        lines.append("Signal chains: " + "; ".join(skill["signal_chains"]))
    for t in skill["techniques"]:
        lines.append(f"- {t['name']}: {t['how']}")
    for p in skill["parameters"]:
        lines.append(f"- {p['name']} ({p['range']}): {p['effect']}")
    v = skill["checklist_votes"]
    if v:
        lines.append("Suggested choices: " + "; ".join(f"{k} {', '.join(o['option'] for o in opts)}" for k, opts in v.items() if opts))
    out = "\n".join(lines)
    return out if len(out) <= limit else out[:limit].rsplit("\n", 1)[0]


# ----------------------------------------------------------------- the command


def status(path: str, **kw):
    # The terminal shows the same progress, so a long run never looks stuck.
    step = f" {kw['done']}/{kw['total']}" if kw.get("total") else ""
    print(f"{kw.get('phrase', '')}: {kw.get('stage', '')}{step}", file=sys.stderr, flush=True)
    with open(os.path.join(path, "status.json"), "w") as fh:
        json.dump({"updated": _dt.datetime.now().isoformat(timespec="seconds"), **kw}, fh)


def note_path(root: str, name: str) -> str:
    """Re-learning a skill the player disabled updates it and keeps it disabled."""
    off = os.path.join(root, name + ".disabled")
    return off if os.path.exists(off) else os.path.join(root, name + ".md")


def learn(phrase: str, root: str, urls: list[str], crawl_pages: int, wiki: int, papers: int, max_chunks: int,
          schema_path: str, fetcher: Fetcher | None = None, post=None, store: str | None = None,
          library_dir: str | None = None, own_dir: str | None = None, run=None, embed="auto") -> dict:
    """Your own files and the downloaded library come first (their best-matching passages, up to two thirds of
    max_chunks); the web (Wikipedia, arXiv, --url pages) fills the rest."""
    import library as lib_mod
    f = fetcher or Fetcher()
    store = store or default_store(root)
    home = os.path.join(store, slug(phrase))
    os.makedirs(os.path.join(home, "raw"), exist_ok=True)
    status(home, phrase=phrase, stage="reading the library", done=0, total=0)
    lib = lib_mod.load()
    kw = {"run": run} if run else {}
    local = lib_mod.docs(library_dir or os.path.join(store, "library"), lib, phrase,
                         own=own_dir or os.path.join(store, "my-files"), **kw)
    if embed == "auto":
        embed = lib_mod.ollama_embedder(DEFAULT_HOST)
        print("passages ranked by meaning (nomic-embed-text)" if embed else
              "passages ranked by keywords (ollama pull nomic-embed-text ranks them by meaning)", file=sys.stderr)
    local_parts = lib_mod.pick(local, lib, phrase, CHUNK, (max_chunks * 2) // 3 if (urls or wiki or papers) else max_chunks, embed=embed or None)
    status(home, phrase=phrase, stage="gathering", done=0, total=0)
    docs = wikipedia(f, phrase, wiki) + arxiv(f, phrase, papers) + (crawl(f, urls, crawl_pages) if urls else [])
    sources = []
    for i, d in enumerate(docs):
        name = f"{i:03d}_{slug(d['title'])[:40]}.txt"
        with open(os.path.join(home, "raw", name), "w") as fh:
            fh.write(d["text"])
        sources.append({k: d[k] for k in ("url", "title", "licence")} | {"file": name, "fetched": _dt.datetime.now().isoformat(timespec="seconds")})
    used = []
    for d, _ in local_parts:
        if d not in used:
            used.append(d)
    sources = [{"url": d["url"], "title": d["title"], "licence": d["licence"], "file": d.get("file", d["url"])} for d in used] + sources
    with open(os.path.join(home, "sources.json"), "w") as fh:
        json.dump(sources, fh, indent=1)
    if not docs and not local_parts:
        status(home, phrase=phrase, stage="failed", error="nothing found (offline, or no matching sources)")
        raise SystemExit(f"nothing found for {phrase!r}")

    with open(schema_path) as fh:
        schema = chunk_schema(json.load(fh))
    parts = (local_parts + list(chunks(docs)))[:max_chunks]
    answers = []
    for i, (d, text) in enumerate(parts):
        status(home, phrase=phrase, stage="distilling", done=i, total=len(parts))
        prompt = f"Topic: {phrase}\nSource: {d['title']}\n\n{text}"
        try:
            answers.append(generate_json(prompt, schema, SYSTEM, post=post))
        except Exception as e:  # one bad chunk (timeout, invalid JSON) costs that chunk, not the skill
            print(f"chunk {i}: {e}", file=sys.stderr)
    skill = merge(phrase, answers, len(sources))
    skill["from_library"] = len(used)
    with open(os.path.join(home, "skill.json"), "w") as fh:
        json.dump(skill, fh, indent=1)
    os.makedirs(root, exist_ok=True)
    listed = "\n".join(f"Source: {s['url']} ({s['licence']})" for s in sources[:16])
    with open(note_path(root, slug(phrase)), "w") as fh:
        fh.write(f"# {phrase}\n\n{notes(skill)}\n\n## Collected sources\n{listed}\n\nFull text and source list: {home}\n")
    with open(os.path.join(root, slug(phrase) + ".votes.json"), "w") as fh:
        json.dump({"phrase": phrase, "checklist_votes": skill["checklist_votes"]}, fh, indent=1)
    status(home, phrase=phrase, stage="done", done=len(parts), total=len(parts), sources=len(sources))
    return skill


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    l = sub.add_parser("learn", help="learn a phrase into a skill pack")
    l.add_argument("phrase")
    l.add_argument("--root", default=default_root(), help="App Maker's skills folder (notes and votes)")
    l.add_argument("--store", help="where raw text goes; default ROVE_SKILLS_STORE, else the expansion drive if mounted")
    l.add_argument("--url", action="append", default=[], help="a page to read (repeatable); same-site links are followed")
    l.add_argument("--crawl", type=int, default=15, help="most pages read from --url sites")
    l.add_argument("--wiki", type=int, default=20, help="most Wikipedia articles")
    l.add_argument("--papers", type=int, default=25, help="most arXiv abstracts")
    l.add_argument("--max-chunks", type=int, default=40, help="most text chunks sent to Ollama (about 10-30 s each)")
    l.add_argument("--schema", default=os.path.join(HERE, "checklist_schema.json"))
    l.add_argument("--no-embed", action="store_true", help="rank library passages by keywords only")
    l.add_argument("--library", help="downloaded library folder; default <store>/library")
    l.add_argument("--mine", help="folder of your own files; default <store>/my-files")
    ls = sub.add_parser("list", help="list skill packs")
    ls.add_argument("--root", default=default_root())
    lm = sub.add_parser("learn-many", help="learn every topic in a file, one after another (skips finished ones)")
    lm.add_argument("topics", help="a text file, one topic per line; # lines are comments")
    lm.add_argument("--root", default=default_root())
    lm.add_argument("--store")
    lm.add_argument("--max-chunks", type=int, default=24)
    lm.add_argument("--wiki", type=int, default=8)
    lm.add_argument("--papers", type=int, default=8)
    lm.add_argument("--redo", action="store_true", help="learn topics again even if their note exists")
    lm.add_argument("--schema", default=os.path.join(HERE, "checklist_schema.json"))
    lb = sub.add_parser("library", help="the curated source library: list it, or download it to the drive")
    lb.add_argument("action", choices=["list", "fetch"])
    lb.add_argument("--dest", help="default <store>/library")
    lb.add_argument("--only", action="append", default=[], help="a source id (repeatable)")
    lb.add_argument("--topic", action="append", default=[], help="only sources with this topic (repeatable)")
    lb.add_argument("--force", action="store_true", help="download again even if already on disk")
    a = ap.parse_args(argv)
    if a.cmd == "learn":
        s = learn(a.phrase, a.root, a.url, a.crawl, a.wiki, a.papers, a.max_chunks, a.schema, store=a.store,
                  library_dir=a.library, own_dir=a.mine, embed=None if a.no_embed else "auto")
        print(f"learned {s['phrase']!r} from {s['sources']} sources ({s['from_library']} from your files and the library): "
              f"{len(s['techniques'])} techniques, {len(s['parameters'])} parameters")
        print(note_path(a.root, slug(a.phrase)))
    elif a.cmd == "learn-many":
        with open(a.topics) as fh:
            todo = [l.strip() for l in fh if l.strip() and not l.lstrip().startswith("#")]
        done = failed = 0
        for i, topic in enumerate(todo, 1):
            if not a.redo and (os.path.exists(os.path.join(a.root, slug(topic) + ".md"))
                               or os.path.exists(os.path.join(a.root, slug(topic) + ".disabled"))):
                continue
            print(f"[{i}/{len(todo)}] {topic}", flush=True)
            try:
                learn(topic, a.root, [], 0, a.wiki, a.papers, a.max_chunks, a.schema, store=a.store)
                done += 1
            except (Exception, SystemExit) as e:  # one topic failing (Ollama busy, nothing found) must not end the night
                failed += 1
                print(f"  failed: {e}", flush=True)
        print(f"learned {done} topics, {failed} failed, {len(todo) - done - failed} already had notes")
    elif a.cmd == "library":
        import library as lib_mod
        lib = lib_mod.load()
        dest = a.dest or os.path.join(default_store(default_root()), "library")
        if a.action == "list":
            for src in lib["sources"]:
                print(f"{src['id']:22} {src['kind']:5} {', '.join(src['topics'][:4]):40} {src['url']}")
        else:
            res = lib_mod.fetch(lib, dest, only=a.only, topics=a.topic, force=a.force, log=lambda m: print(m, flush=True))
            bad = [r["id"] for r in res if not r.get("ok")]
            print(f"{len(res) - len(bad)} of {len(res)} sources ready in {dest}" + (f"; failed: {', '.join(bad)}" if bad else ""))
            print(os.path.join(dest, "LIBRARY.md"))
    else:
        for name in sorted(os.listdir(a.root)) if os.path.isdir(a.root) else []:
            stem, ext = os.path.splitext(name)
            if ext in (".md", ".disabled"):
                voted = os.path.exists(os.path.join(a.root, stem + ".votes.json"))
                print(f"{stem}: {'on' if ext == '.md' else 'off'}{', leans MAKE APP' if voted else ''}")


if __name__ == "__main__":
    main()
