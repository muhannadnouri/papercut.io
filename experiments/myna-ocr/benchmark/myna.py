"""Run the pinned fallback on complete PDFs or the browser's common rasters."""

import argparse
from contextlib import closing
import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from run import HERE, source_sha256, verify_models, write_json


def pdfs(args, fixtures):
    out = args.out / "myna-pdf"
    out.mkdir()
    for spec in fixtures:
        source = args.corpus / spec["path"]
        if source_sha256(source) != spec["sha256"]:
            raise ValueError(f"frozen corpus checksum mismatch for {spec['id']}")
        result = subprocess.run([
            sys.executable, str(HERE / "run.py"), str(source),
            "--models", str(args.models), "--out", str(out / spec["id"]),
        ], timeout=150, capture_output=True, text=True)
        manifest = json.loads((out / spec["id"] / "manifest.json").read_text())
        status = manifest["status"]
        if manifest["source"]["sha256_after"] != spec["sha256"]:
            raise ValueError(f"source changed during {spec['id']}")
        if manifest["runtime"]["native_loaded"]:
            raise ValueError("native helpers were loaded")
        print(f"{spec['id']}: {status}", flush=True)
        if result.returncode not in (0, 1) or result.returncode == 1 and status != "failed":
            raise RuntimeError(result.stderr)
        if manifest["error"] and spec["expected"] not in ("invalid-pdf", "password-required"):
            print(manifest["error"], flush=True)


def rasters(args):
    from hashlib import file_digest

    snapshot = verify_models(args.models)
    for key in list(os.environ):
        if key.startswith("MYNA_"):
            del os.environ[key]
    os.environ.update(MYNA_NO_NATIVE="1", OPENBLAS_NUM_THREADS="1", OMP_NUM_THREADS="1")

    matched = json.loads((args.out / "browser-rasters.json").read_text())
    out = args.out / "myna-rasters"
    out.mkdir()
    started = time.perf_counter()
    from myna_ocr import Converter
    from myna_ocr.export import page_json
    from run import loaded_helpers

    init = time.perf_counter()
    converter = Converter(str(args.models), threads=1)
    initialized = time.perf_counter()
    pages = []
    for row in matched["pages"]:
        path = args.out / row["raster"]
        with path.open("rb") as stream:
            if file_digest(stream, "sha256").hexdigest() != row["raster_sha256"]:
                raise ValueError(f"shared raster changed: {row['id']} page {row['index']}")
        record = {key: row[key] for key in ("id", "index", "raster_sha256")}
        record["output"] = f"myna-rasters/{row['id']}-{row['index']}.json"
        page_started = time.perf_counter()
        try:
            with closing(converter.convert(str(path))) as conversion:
                _, page = next(conversion)
                record["seconds"] = time.perf_counter() - page_started
                record["elapsed_seconds"] = time.perf_counter() - started
                assert (page.width, page.height) == (row["pixel_width"], row["pixel_height"])
                write_json(args.out / record["output"], page_json(page, row["index"]))
                del page
        except Exception as error:
            record["error"] = {"type": type(error).__name__, "message": str(error)[:300]}
            print(record["error"], flush=True)
        pages.append(record)
    helpers = loaded_helpers()
    assert not helpers
    write_json(args.out / "myna-rasters.json", {
        "model": snapshot, "native_loaded": helpers,
        "total_seconds": time.perf_counter() - started,
        "model_init_seconds": initialized - init,
        "peak_rss_kib": resource.getrusage(resource.RUSAGE_SELF).ru_maxrss,
        "pages": pages,
    })


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("pdf", "raster"))
    parser.add_argument("--corpus", type=Path, required=True)
    parser.add_argument("--models", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.mode == "pdf":
        fixtures = json.loads((HERE / "fixtures/manifest.json").read_text())["fixtures"]
        pdfs(args, fixtures)
    else:
        rasters(args)


if __name__ == "__main__":
    main()
