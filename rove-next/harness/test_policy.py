#!/usr/bin/env python3
import unittest

import agent_gate
import ratchet

class PolicyTests(unittest.TestCase):
    def event(self, tool, **args):
        return {"tool_name": tool, "cwd": str(agent_gate.ROOT), "tool_input": args}

    def test_normal_source_edit_allowed(self):
        self.assertIsNone(agent_gate.guard(self.event("Edit", file_path="crates/rove-dsp/src/lib.rs")))

    def test_protected_direct_edits(self):
        for path in ["harness/check.py", "crates/rove-dsp/Cargo.toml",
                     ".codex/hooks.json", "../.github/workflows/rove-next.yml"]:
            self.assertIsNotNone(agent_gate.guard(self.event("Edit", file_path=path)), path)

    def test_patch_and_shell(self):
        self.assertIsNotNone(agent_gate.guard(self.event("apply_patch", command="*** Begin Patch\n*** Update File: harness/check.py\n*** End Patch")))
        self.assertIsNotNone(agent_gate.guard(self.event("Bash", command="echo bad > Cargo.toml")))
        self.assertIsNone(agent_gate.guard(self.event("Bash", command="python3 harness/check.py fast")))

    def test_normalized_paths(self):
        self.assertTrue(agent_gate.protected("crates/../harness/check.py", agent_gate.ROOT))
        self.assertTrue(agent_gate.protected(str(agent_gate.ROOT / "Cargo.lock"), agent_gate.ROOT))

    def test_ratchet_rejects_bad_source(self):
        for source in ["#[allow(dead_code)]", "#[expect(dead_code)]", "#[ignore]", "unsafe { }", "\n" * 401]:
            self.assertTrue(ratchet.violations(source), source)
        self.assertEqual(ratchet.violations("pub fn valid() {}"), [])

if __name__ == "__main__":
    unittest.main()
