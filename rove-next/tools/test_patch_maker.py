"""Tests for patch_maker.py. Needs a built rove-runtime:
ROVE_RUNTIME=target/debug/rove-runtime python3 -m unittest tools/test_patch_maker.py
"""
import http.server
import io
import json
import os
import random
import sys
import tempfile
import threading
import unittest
from contextlib import redirect_stderr, redirect_stdout

sys.path.insert(0, os.path.dirname(__file__))
import patch_maker  # noqa: E402

RUNTIME = os.environ.get("ROVE_RUNTIME", patch_maker.DEFAULT_RUNTIME)


class FakeOllama(http.server.BaseHTTPRequestHandler):
    answers = []
    prompts = []

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        FakeOllama.prompts.append(body)
        answer = FakeOllama.answers.pop(0)
        data = json.dumps({"response": json.dumps(answer)}).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *args):
        pass


def make(*extra):
    out = tempfile.mkdtemp()
    stdout, stderr = io.StringIO(), io.StringIO()
    with redirect_stdout(stdout), redirect_stderr(stderr):
        patch_maker.main(["--id", "made", "--title", "Made", "--out", out,
                          "--runtime", RUNTIME, *extra])
    return out, stdout.getvalue(), stderr.getvalue()


class PatchMakerTest(unittest.TestCase):
    def test_random_patches_pass_the_check_for_every_mood(self):
        for seed in range(12):
            for brief in ("", "slow pad", "pluck"):
                text = patch_maker.to_text(patch_maker.random_patch(random.Random(seed), brief))
                ok, why = patch_maker.check(RUNTIME, text)
                self.assertTrue(ok, f"seed {seed} {brief!r}: {why}\n{text}")

    def test_ollama_off_still_makes_a_cartridge(self):
        os.environ["ROVE_OLLAMA_HOST"] = "http://127.0.0.1:9"
        out, stdout, stderr = make("--ollama", "--seed", "3")
        self.assertIn("random:", stdout)
        self.assertIn("ollama unavailable", stderr)
        self.assertTrue(os.path.exists(os.path.join(out, "made-1.roveapp")))

    def test_ollama_fills_the_design_and_bad_answers_fall_back_per_item(self):
        server = http.server.HTTPServer(("127.0.0.1", 0), FakeOllama)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        os.environ["ROVE_OLLAMA_HOST"] = f"http://127.0.0.1:{server.server_port}"
        answer = {"source": "two_oscillators", "wave_a": "saw", "wave_b": "pulse",
                  "filter": "low24", "filter_lfo": "laser", "attack": "instant",
                  "length": "pluck", "release": "short", "voices": 6, "drive": 9}
        FakeOllama.answers = [answer]
        FakeOllama.prompts = []
        out, stdout, _ = make("--ollama", "--brief", "bright acid bass", "--seed", "4")
        server.shutdown()
        self.assertIn("ollama:", stdout)
        self.assertIn("bright acid bass", FakeOllama.prompts[0]["prompt"])
        self.assertEqual(FakeOllama.prompts[0]["format"], patch_maker.schema())
        design = patch_maker.clean_design(answer, random.Random(4), "bright acid bass")
        self.assertEqual(design["source"], "two_oscillators")
        self.assertEqual(design["filter"], "low24")
        self.assertIn(design["filter_lfo"], patch_maker.DESIGN["filter_lfo"])
        self.assertTrue(0.8 <= design["drive"] <= 1.6)
        with open(os.path.join(out, "made.patch"), encoding="utf-8") as f:
            self.assertEqual(f.read(), patch_maker.to_text(patch_maker.build(design)))

if __name__ == "__main__":
    unittest.main()
