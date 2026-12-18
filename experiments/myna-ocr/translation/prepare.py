"""Pair the frozen notice gold, Papercut extraction and Stage 4 reading copies."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import shutil
import sys


HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "reading-copy"))
from build_copy import build


def prepare(corpus, stage3, stage4, out):
    manifest = json.loads((HERE.parent / "fixtures/manifest.json").read_text(encoding="utf-8"))
    fixtures = {row["id"]: row for row in manifest["fixtures"]}
    comparisons = []
    for language, family in (("es", "spanish-notice"), ("fr", "french-notice")):
        scan = fixtures[family + "-scan"]
        pdf = corpus / scan["path"]
        reference_path = f"reference/{family}.html"
        reference = corpus / reference_path
        plain = stage3 / "plain-html" / f"{scan['id']}.html"
        assert sha256(pdf.read_bytes()).hexdigest() == scan["sha256"]
        assert sha256(reference.read_bytes()).hexdigest() == manifest["references"][reference_path]
        copied = stage4 / scan["id"]
        if language == "es":
            copied = out / "spanish-reading-copy"
            build(pdf, stage3 / "myna-pdf" / scan["id"], plain, {
                "title": "Aviso del embarcadero — copia de lectura",
                "sha256": scan["sha256"], "lang": language, "dir": "ltr",
            }, copied)
        provenance = json.loads((copied / "provenance.json").read_text(encoding="utf-8"))
        reading = copied / "reading.html"
        assert provenance["source"]["sha256"] == scan["sha256"]
        assert sha256(reading.read_bytes()).hexdigest() == provenance["reading_html_sha256"]
        assert provenance["engine"]["model"].endswith(manifest["evaluation_runtime"]["model_revision"])
        assert provenance["engine"]["native_helpers"] is False
        for arm, input_file in (("reference", reference), ("extraction", plain), ("myna", reading)):
            folder = out / language / arm
            folder.mkdir(parents=True)
            payload = input_file.read_bytes()
            (folder / "input.html").write_bytes(payload)
            comparisons.append({
                "language": language, "arm": arm, "fixture": scan["id"],
                "pdf_sha256": scan["sha256"], "input_sha256": sha256(payload).hexdigest(),
            })
        shutil.copyfile(pdf, out / language / "original.pdf")
        shutil.copyfile(copied / "provenance.json", out / language / "provenance.json")
    (out / "inputs.json").write_text(json.dumps(comparisons, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("corpus", "stage3", "stage4", "out"):
        parser.add_argument("--" + key, type=Path, required=True)
    args = parser.parse_args()
    prepare(args.corpus, args.stage3, args.stage4, args.out)
