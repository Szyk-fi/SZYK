"""Offline tests for library.py: a fake web, a fake git and a fake Ollama.

    python3 -m unittest tools/app_maker_skills/test_library.py
"""

import json
import os
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import library  # noqa: E402
import skills  # noqa: E402
from test_skills import fake_ollama  # noqa: E402

BOOK = "https://book.site/b/"
LIB = {
    "topics": {"granular": ["granular", "grain", "grains"], "reverb": ["reverb", "allpass"], "basics": ["dsp"],
               "oscillators": ["oscillator", "va"]},
    "sources": [
        {"id": "paper", "kind": "pdf", "title": "Grain paper", "url": "https://p.site/g.pdf", "topics": ["granular"], "licence": "author", "share": False},
        {"id": "book", "kind": "site", "title": "A book", "url": BOOK, "topics": ["reverb", "granular"], "licence": "author", "share": False, "pages": 5},
        {"id": "code", "kind": "git", "title": "Some firmware", "url": "https://git.site/fw", "paths": ["clouds"], "topics": ["granular"], "licence": "MIT", "share": True},
        {"id": "only-a-link", "kind": "link", "title": "Papers", "url": "https://l.site/", "topics": ["reverb"], "licence": "authors", "share": False},
    ],
}
PAGES = {
    "https://book.site/robots.txt": "",
    BOOK: "<html><title>Contents</title><p>" + "Chapter list of this book about sound. " * 20 + "</p>"
          "<a href='/b/grains.html'>grains</a><a href='/other/'>not this book</a></html>",
    "https://book.site/b/grains.html": "<html><title>Grains</title><p>" + "A grain is a short windowed slice; granular clouds use many grains. " * 20 + "</p></html>",
}


def web(log):
    def open_(url, timeout=30):
        log.append(url)
        if url in PAGES:
            return PAGES[url]
        raise ValueError("not on the fake web: " + url)
    return open_


def fake_git(calls):
    """Makes the clone a real folder with one source file, as git sparse-checkout would."""
    def run(cmd, cwd=None, capture_output=True, text=True):
        if cmd[0] == "pdftotext":
            return subprocess.CompletedProcess(cmd, 0, "Grains of 20 ms with a Gaussian window.", "")
        calls.append((cmd, cwd))
        if cmd[:2] == ["git", "clone"]:
            os.makedirs(os.path.join(cmd[-1], ".git"))
        if cmd[:2] == ["git", "sparse-checkout"]:
            os.makedirs(os.path.join(cwd, "clouds"))
            with open(os.path.join(cwd, "clouds", "granular_processor.cc"), "w") as fh:
                fh.write("// Each grain gets a Hann window; grain size 40-400 ms, density sets grains per second.\n" * 30)
            with open(os.path.join(cwd, "clouds", "logo.png"), "wb") as fh:
                fh.write(b"\x89PNG")
        return subprocess.CompletedProcess(cmd, 0, "", "")
    return run


class LibraryTest(unittest.TestCase):
    def fetch(self, dest, **kw):
        log, git = [], []
        res = library.fetch(LIB, dest, fetcher=skills.Fetcher(delay=0, opener=web(log)), run=fake_git(git),
                            get_bytes=lambda u: b"%PDF-1.4 grains", log=lambda m: None, **kw)
        return res, log, git

    def test_the_real_library_is_well_formed(self):
        lib = library.load()
        ids = [s["id"] for s in lib["sources"]]
        self.assertEqual(len(ids), len(set(ids)), "ids are folder names, so they must be unique")
        for s in lib["sources"]:
            self.assertIn(s["kind"], ("pdf", "site", "git", "link"), s["id"])
            self.assertTrue(s["url"].startswith(("http://", "https://")), s["id"])
            self.assertTrue(set(s["topics"]) <= set(lib["topics"]), f"{s['id']} uses a topic with no words")
            self.assertIsInstance(s["share"], bool)
            self.assertTrue(s["licence"])
            if s["kind"] == "git":
                self.assertTrue(s["paths"], f"{s['id']}: a sparse clone needs its folders")
        for t in lib["topics"]:
            self.assertTrue(any(t in s["topics"] for s in lib["sources"]), f"topic {t} has no sources")

    def test_a_phrase_finds_its_topics_by_whole_words(self):
        lib = library.load()
        self.assertEqual(library.phrase_topics(lib, "Granular synthesis")[0], "granular")
        self.assertIn("filters", library.phrase_topics(lib, "a resonant ladder filter"))
        self.assertNotIn("oscillators", library.phrase_topics(lib, "wave folding"), "'va' must not match inside 'wave'")
        self.assertTrue(library.matching(lib, "something unheard of"), "an unknown phrase still gets the basics")

    def test_fetch_downloads_each_kind_and_writes_the_list(self):
        dest = tempfile.mkdtemp()
        res, log, git = self.fetch(dest)
        self.assertTrue(all(r["ok"] for r in res), res)
        self.assertTrue(os.path.exists(os.path.join(dest, "paper", "paper.pdf")))
        pages = sorted(os.listdir(os.path.join(dest, "book", "text")))
        self.assertEqual(len(pages), 2)
        self.assertNotIn("https://book.site/other/", log, "a site source stays inside its book")
        self.assertEqual(git[0][0][:5], ["git", "clone", "--depth", "1", "--filter=blob:none"])
        self.assertEqual(git[1][0], ["git", "sparse-checkout", "set", "clouds"])
        meta = json.load(open(os.path.join(dest, "code", "meta.json")))
        self.assertEqual(meta["files"], 1, "only code and docs count, not images")
        self.assertFalse(os.path.exists(os.path.join(dest, "only-a-link")), "links are listed, not downloaded")
        md = open(os.path.join(dest, "LIBRARY.md")).read()
        self.assertIn("[Papers](https://l.site/)", md)
        self.assertIn("link only", md)
        self.assertIn("keep private", md)
        self.assertIn("on disk: code/", md)
        # Fetching again updates the clone and skips what is already here.
        _, log2, git2 = self.fetch(dest)
        self.assertEqual(log2, [])
        self.assertEqual(git2[0][0][:2], ["git", "pull"])

    def test_a_failed_source_costs_only_itself(self):
        dest = tempfile.mkdtemp()
        res = library.fetch(LIB, dest, fetcher=skills.Fetcher(delay=0, opener=web([])), run=fake_git([]),
                            get_bytes=lambda u: b"<html>moved</html>", log=lambda m: None)
        by = {r["id"]: r for r in res}
        self.assertFalse(by["paper"]["ok"])
        self.assertIn("did not return a PDF", by["paper"]["error"])
        self.assertTrue(by["code"]["ok"])
        self.assertIn("failed:", open(os.path.join(dest, "LIBRARY.md")).read())

    def test_learn_reads_your_files_and_the_library_first(self):
        store, root = tempfile.mkdtemp(), tempfile.mkdtemp()
        self.fetch(os.path.join(store, "library"))
        mine = os.path.join(store, "my-files", "notes")
        os.makedirs(mine)
        with open(os.path.join(mine, "grains.md"), "w") as fh:
            fh.write("My granular trick: freeze the grain buffer and drift each grain's pitch. " * 10)
        with open(os.path.join(mine, "shopping.txt"), "w") as fh:
            fh.write("milk eggs bread " * 50)
        calls = []
        orig = library.load
        library.load = lambda path=None: LIB
        try:
            skill = skills.learn("granular", root, [], 0, 0, 0, 10, os.path.join(skills.HERE, "checklist_schema.json"),
                                 fetcher=skills.Fetcher(delay=0, opener=web([])), post=fake_ollama(calls), store=store, run=fake_git([]))
        finally:
            library.load = orig
        titles = [c["prompt"].split("\n")[1] for c in calls]
        self.assertTrue(any("notes/grains.md" in t for t in titles), titles)
        self.assertTrue(any("granular_processor.cc" in t for t in titles), titles)
        self.assertFalse(any("shopping" in t for t in titles), "a file that never mentions the phrase is not sent")
        self.assertGreater(skill["from_library"], 0)
        sources = json.load(open(os.path.join(store, "granular", "sources.json")))
        self.assertIn("your own file", {s["licence"] for s in sources})
        self.assertIn("https://git.site/fw (clouds/granular_processor.cc)", {s["url"] for s in sources})

    def test_pick_prefers_the_passages_about_the_phrase(self):
        d = {"text": "x " * 3000 + "reverb allpass reverb diffusion " * 100, "title": "t"}
        parts = library.pick([d], LIB, "reverb", 6000, 1)
        self.assertIn("allpass", parts[0][1])

    def test_meaning_reorders_the_keyword_shortlist(self):
        # Two passages mention the phrase equally often; the embedder says the second is the one about it.
        a = {"title": "a", "text": ("granular " * 10 + "filler " * 800)[:6000]}
        b = {"title": "b", "text": ("granular " * 10 + "windowed grains overlap " * 200)[:6000]}
        vec = lambda t: [1.0, 0.0] if t.startswith("search_query") or "windowed" in t else [0.0, 1.0]
        got = library.pick([a, b], LIB, "granular", 6000, 1, embed=lambda ts: [vec(t) for t in ts])
        self.assertEqual(got[0][0]["title"], "b")
        # With no embedder, or a broken one, keywords decide and nothing raises.
        def broken(ts):
            raise OSError("model gone")
        self.assertEqual(len(library.pick([a, b], LIB, "granular", 6000, 1, embed=broken)), 1)

    def test_the_embedder_needs_the_model_installed(self):
        def tags(model_names):
            def post(path, body):
                if path == "/api/tags":
                    return {"models": [{"name": n} for n in model_names]}
                return {"embeddings": [[1.0, 0.0] for _ in body["input"]]}
            return post
        self.assertIsNone(library.ollama_embedder("http://x", post=tags(["qwen2.5-coder:7b"])))
        e = library.ollama_embedder("http://x", post=tags(["nomic-embed-text:latest"]))
        self.assertEqual(e(["a", "b", "c"]), [[1.0, 0.0]] * 3)

    def test_learn_many_skips_finished_topics_and_survives_a_failure(self):
        import io, contextlib
        root, store, d = tempfile.mkdtemp(), tempfile.mkdtemp(), tempfile.mkdtemp()
        topics = os.path.join(d, "t.txt")
        with open(topics, "w") as fh:
            fh.write("# comment\ngranular\nreverb\nneverheard\n")
        open(os.path.join(root, "reverb.md"), "w").close()  # already learned
        calls = []
        real = skills.learn
        def fake(topic, *a, **kw):
            calls.append(topic)
            if topic == "granular":
                raise SystemExit("nothing found")
            return {}
        skills.learn = fake
        try:
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                skills.main(["learn-many", topics, "--root", root, "--store", store])
        finally:
            skills.learn = real
        self.assertEqual(calls, ["granular", "neverheard"])
        self.assertIn("learned 1 topics, 1 failed, 1 already had notes", out.getvalue())

    def test_the_topic_list_is_about_a_hundred_unique_lines(self):
        with open(os.path.join(skills.HERE, "topics.txt")) as fh:
            t = [l.strip() for l in fh if l.strip() and not l.startswith("#")]
        self.assertGreaterEqual(len(t), 100)
        self.assertEqual(len(t), len(set(t)))


if __name__ == "__main__":
    unittest.main()
