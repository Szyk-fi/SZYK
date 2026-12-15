"""Independent worker and input-staging tests; no Rust binary required."""
from pathlib import Path
import tempfile
import unittest

from qualify import Failure, Worker, copy_input, require_arm64_elf, stage_media


class WorkerTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.worker = Worker(Path("/bin/sh"), self.root, timeout=5)

    def test_exit_and_restart(self):
        self.assertEqual(self.worker.run(["-c", "printf ok"]), "ok")
        self.assertEqual(self.worker.run(["-c", "exit 7"], fail=True), "")
        with self.assertRaises(Failure):
            self.worker.run(["-c", "exit 7"])
        self.assertEqual(self.worker.run(["-c", "printf recovered"]), "recovered")

    def test_timeout(self):
        with self.assertRaisesRegex(Failure, "timed out"):
            Worker(Path("/bin/sh"), self.root, timeout=0.2).run(["-c", "exec sleep 10"])
        self.assertEqual(self.worker.run(["-c", "printf recovered"]), "recovered")

    def test_output_limit(self):
        with self.assertRaises(Failure):
            self.worker.run(["-c", "exec head -c 2097152 /dev/zero"])

    def test_media_is_independent_and_bounded(self):
        source = self.root / "source"
        source.mkdir()
        asset = source / "test.wav"
        asset.write_bytes(b"abc")
        stage_media(source, self.root / "media")
        (self.root / "media/test.wav").write_bytes(b"changed")
        self.assertEqual(asset.read_bytes(), b"abc")
        with self.assertRaises(Failure):
            copy_input(asset, self.root / "too-big", 2)
        link = self.root / "link"
        link.symlink_to(asset)
        with self.assertRaises(OSError):
            copy_input(link, self.root / "copy", 10)

    def test_target_header(self):
        candidate = self.root / "target"
        header = bytearray(20)
        header[:6] = b"\x7fELF\x02\x01"
        header[18:20] = (183).to_bytes(2, "little")
        candidate.write_bytes(header)
        require_arm64_elf(candidate)
        header[18:20] = (62).to_bytes(2, "little")
        candidate.write_bytes(header)
        with self.assertRaises(Failure):
            require_arm64_elf(candidate)


if __name__ == "__main__":
    unittest.main()
