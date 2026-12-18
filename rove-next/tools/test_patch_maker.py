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

    def test_ollama_patch_is_checked_and_a_broken_one_gets_the_error_back(self):
        server = http.server.HTTPServer(("127.0.0.1", 0), FakeOllama)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        os.environ["ROVE_OLLAMA_HOST"] = f"http://127.0.0.1:{server.server_port}"
        good = patch_maker.random_patch(random.Random(5), "")
        broken = dict(good, end="nope")
        FakeOllama.answers = [broken, good]
        FakeOllama.prompts = []
        out, stdout, _ = make("--ollama", "--brief", "bright bass")
        server.shutdown()
        self.assertIn("ollama:", stdout)
        self.assertEqual(len(FakeOllama.prompts), 2)
        self.assertIn("bright bass", FakeOllama.prompts[0]["prompt"])
        self.assertIn("failed with", FakeOllama.prompts[1]["prompt"])
        self.assertIn("format", FakeOllama.prompts[0])
        with open(os.path.join(out, "made.patch"), encoding="utf-8") as f:
            self.assertEqual(f.read(), patch_maker.to_text(good))


if __name__ == "__main__":
    unittest.main()
