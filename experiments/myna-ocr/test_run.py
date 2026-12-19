"""Exercise bounded-run bookkeeping without installing models."""

from argparse import Namespace
import hashlib
import io
import json
import os
from pathlib import Path
import signal
import tempfile
import time
import unittest
from contextlib import redirect_stdout
from unittest.mock import patch

import run


def incomplete_conversion(args, _started):
    signal.signal(signal.SIGTERM, signal.SIG_DFL)
    run.write_json(args.out / "plan.json", {"document_pages": 3, "selected_pages": 3})
    run.write_page(args.out, 0, {"html": "<p>First page</p>"}, {"index": 0}, run.MAX_OUTPUT)
    (args.out / ".page.tmp").mkdir()
    if args.native:
        os.kill(os.getppid(), signal.SIGTERM)
    time.sleep(30)


class HarnessTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.addCleanup(signal.signal, signal.SIGTERM, signal.getsignal(signal.SIGTERM))

    def test_model_manifest_rejects_mutations_and_extras(self):
        models = self.root / "models"
        models.mkdir()
        weights = models / "det.onnx"
        weights.write_bytes(b"original")
        digest = hashlib.sha256(b"original").hexdigest()
        (self.root / "models.sha256").write_text(f"# pinned\n{digest}  det.onnx\n")
        with patch.object(run, "HERE", self.root):
            self.assertEqual(run.verify_models(models), "pinned")
            weights.write_bytes(b"modified")
            with self.assertRaisesRegex(ValueError, "checksum mismatch"):
                run.verify_models(models)
            weights.unlink()
            with self.assertRaisesRegex(ValueError, "missing model file"):
                run.verify_models(models)
            (models / "unexpected.onnx").touch()
            with self.assertRaisesRegex(ValueError, "unexpected files"):
                run.verify_models(models)

    def check_interruption(self, cancelled, status, exit_code):
        source = self.root / "source.pdf"
        source.write_bytes(b"%PDF smoke")
        out = self.root / "out"
        out.mkdir()
        args = Namespace(pdf=source, models=self.root, out=out, timeout=1,
                         threads=1, native=cancelled)
        with (patch.object(run, "verify_models", return_value="pinned"),
              patch.object(run, "version", return_value="1.0.0"),
              patch.object(run, "convert", incomplete_conversion),
              redirect_stdout(io.StringIO())):
            self.assertEqual(run.run(args), exit_code)
        manifest = json.loads((out / "manifest.json").read_text())
        self.assertEqual(manifest["status"], status)
        self.assertEqual(manifest["unprocessed_inclusive"], [1, 2])
        self.assertEqual(manifest["source"]["sha256_before"], manifest["source"]["sha256_after"])
        self.assertEqual(len(manifest["pages"]), 1)
        self.assertEqual((out / "page-0001/page.html").read_text(), "<p>First page</p>")
        self.assertFalse((out / ".page.tmp").exists())

    def test_timeout_preserves_completed_page(self):
        self.check_interruption(False, "timed_out", 124)

    def test_cancellation_preserves_completed_page(self):
        self.check_interruption(True, "cancelled", 130)


if __name__ == "__main__":
    unittest.main()
