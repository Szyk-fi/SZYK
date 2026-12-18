"""Offline tests for skills.py: a fake web and a fake Ollama, so they run anywhere.

    python3 -m unittest tools/app_maker_skills/test_skills.py
"""

import json
import os
import sys
import tempfile
import unittest
import urllib.parse

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import skills  # noqa: E402

WIKI_SEARCH = {"query": {"search": [{"title": "Granular synthesis"}]}}
WIKI_PAGE = {"query": {"pages": {"1": {"extract": "Granular synthesis splits sound into grains of 1 to 100 ms. " * 30}}}}
ARXIV = """<feed xmlns="http://www.w3.org/2005/Atom"><entry><id>http://arxiv.org/abs/1</id><title>Grains</title>
<summary>Asynchronous granular synthesis with density 10 to 100 grains per second.</summary></entry></feed>"""
SEED = "<html><title>Grain notes</title><body><nav>menu</nav><p>" + ("Grain size and density shape the cloud. " * 20) + \
       "</p><a href='/two'>next</a><a href='https://other.site/x'>away</a><script>evil()</script></body></html>"
TWO = "<html><body><p>" + ("A freeze control holds the buffer. " * 20) + "</p></body></html>"


def fake_web(log):
    def open_(url, timeout=30):
        log.append(url)
        u = urllib.parse.urlparse(url)
        if u.netloc == "en.wikipedia.org":
            return json.dumps(WIKI_SEARCH if "list=search" in url else WIKI_PAGE)
        if u.netloc == "export.arxiv.org":
            return ARXIV
        if u.path == "/robots.txt":
            return "User-agent: *\nDisallow: /private\n"
        if url == "https://seed.site/":
            return SEED
        if url == "https://seed.site/two":
            return TWO
        raise ValueError("not on the fake web: " + url)
    return open_


def fake_ollama(calls):
    def post(body):
        calls.append(body)
        assert body["stream"] is False and body["options"]["temperature"] == 0
        assert "format" in body and "checklist" in body["format"]["properties"]
        return {"response": json.dumps({
            "techniques": [{"name": "Grain cloud", "how": "many short windowed grains"}],
            "signal_chains": ["buffer -> grain scheduler -> window -> reverb"],
            "parameters": [{"name": "density", "range": "1-100 grains/s", "effect": "sparse to smooth"}],
            "checklist": {"space": ["Cloud"], "movement": ["Drift"], "type": ["Pad", "Drone"]},
        })}
    return post


def read(path):
    with open(path, encoding="utf-8") as fh:
        return fh.read()


class SkillsTest(unittest.TestCase):
    def test_relearning_a_disabled_skill_keeps_it_disabled(self):
        root = tempfile.mkdtemp()
        open(os.path.join(root, "reverb.disabled"), "w").close()
        self.assertEqual(skills.note_path(root, "reverb"), os.path.join(root, "reverb.disabled"))
        self.assertEqual(skills.note_path(root, "chorus"), os.path.join(root, "chorus.md"))

    def test_learn_gathers_stores_and_distils(self):
        root, store = tempfile.mkdtemp(), tempfile.mkdtemp()
        schema = os.path.join(skills.HERE, "checklist_schema.json")
        web, calls = [], []
        f = skills.Fetcher(delay=0, opener=fake_web(web))
        skill = skills.learn("Granular synthesis", root, ["https://seed.site/"], 5, 3, 3, 10, schema, fetcher=f, post=fake_ollama(calls), store=store)
        home = os.path.join(store, "granular_synthesis")
        sources = json.loads(read(os.path.join(home, "sources.json")))
        # Wikipedia, arXiv, the seed page and the same-site page it links to (no <title>, so named by URL);
        # the off-site link is not followed.
        self.assertEqual({s["title"] for s in sources}, {"Granular synthesis", "Grains", "Grain notes", "https://seed.site/two"})
        self.assertNotIn("https://other.site/x", web)
        self.assertTrue(any(u.endswith("/robots.txt") for u in web), "robots.txt is read before a page")
        raw = os.listdir(os.path.join(home, "raw"))
        self.assertEqual(len(raw), len(sources))
        self.assertNotIn("evil()", read(os.path.join(home, "raw", sorted(raw)[-1])), "scripts are not text")
        self.assertGreater(len(calls), 0)
        self.assertEqual(skill["checklist_votes"]["space"][0], {"option": "Cloud", "votes": len(calls)})
        # App Maker's skills folder gets a note in its own format, and the votes beside it.
        note = read(os.path.join(root, "granular_synthesis.md"))
        self.assertTrue(note.startswith("# Granular synthesis\n"))
        self.assertIn("buffer -> grain scheduler", note)
        self.assertIn("Source: https://en.wikipedia.org/wiki/Granular_synthesis", note)
        votes = json.loads(read(os.path.join(root, "granular_synthesis.votes.json")))
        self.assertEqual(votes["checklist_votes"]["space"][0]["option"], "Cloud")
        self.assertEqual(sorted(os.listdir(root)), ["granular_synthesis.md", "granular_synthesis.votes.json"], "bulk stays in the store")
        self.assertEqual(json.loads(read(os.path.join(home, "status.json")))["stage"], "done")

    def test_robots_txt_is_obeyed(self):
        f = skills.Fetcher(delay=0, opener=fake_web([]))
        self.assertIsNone(f.get("https://seed.site/private/page"))

    def test_the_vote_enums_are_app_makers_own(self):
        schema = json.loads(read(os.path.join(skills.HERE, "checklist_schema.json")))
        cs = skills.chunk_schema(schema)
        self.assertIn("Cloud", cs["properties"]["checklist"]["properties"]["space"]["items"]["enum"])
        self.assertEqual(set(cs["properties"]["checklist"]["properties"]), set(skills.VOTED))

    def test_notes_fit_the_prompt(self):
        s = skills.merge("x", [{"techniques": [{"name": f"t{i}", "how": "w" * 300} for i in range(40)], "signal_chains": [], "parameters": [], "checklist": {}}], 1)
        self.assertLessEqual(len(skills.notes(s)), 3500)


if __name__ == "__main__":
    unittest.main()
