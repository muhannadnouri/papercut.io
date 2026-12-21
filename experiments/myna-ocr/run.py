"""Run one bounded Myna PDF conversion in a disposable Linux worker."""

import argparse
from contextlib import closing
import hashlib
from importlib.metadata import PackageNotFoundError, version
import json
import math
import multiprocessing
import os
from pathlib import Path
import resource
import shutil
import signal
import stat
import sys
import time
import warnings


HERE = Path(__file__).resolve().parent
MIB = 1024 * 1024
MAX_INPUT = 64 * MIB
MAX_OUTPUT = 64 * MIB
MAX_PIXELS = 9_000_000
MAX_WORKER_MEMORY = 4 * 1024 * MIB


def encode_json(value):
    return (json.dumps(value, ensure_ascii=False, indent=2, allow_nan=False) + "\n").encode("utf-8")


def write_json(path, value):
    temporary = path.with_suffix(".tmp")
    temporary.write_bytes(encode_json(value))
    temporary.replace(path)


def source_sha256(path):
    if not path.is_file():
        raise ValueError("source must be a regular file")
    with path.open("rb") as stream:
        info = os.fstat(stream.fileno())
        if not stat.S_ISREG(info.st_mode) or not 0 < info.st_size <= MAX_INPUT:
            raise ValueError("source must be a nonempty PDF of at most 64 MiB")
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify_models(directory):
    manifest = (HERE / "models.sha256").read_text().splitlines()
    snapshot = manifest[0].removeprefix("# ")
    entries = [line.split() for line in manifest[1:]]
    documentation = {".gitattributes", "LICENSE", "NOTICE", "DATA.md", "README.md", "assets", ".cache"}
    expected = {name for _, name in entries}
    unexpected = {path.name for path in directory.iterdir()} - expected - documentation
    if unexpected:
        raise ValueError(f"unexpected files in model directory: {', '.join(sorted(unexpected))}")
    for digest, name in entries:
        path = directory / name
        if not path.is_file():
            raise ValueError(f"missing model file: {name}")
        with path.open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != digest:
                raise ValueError(f"model checksum mismatch: {name}")
    return snapshot


def error_record(error, stage, args, index=None):
    message = str(error)
    for path in (args.pdf, args.models, args.out):
        message = message.replace(str(path), path.name)
    return {"stage": stage, "page_index": index, "type": type(error).__name__, "message": message[:500]}


def loaded_helpers():
    return sorted({
        Path(line.split()[-1]).name
        for line in Path("/proc/self/maps").read_text().splitlines()
        if "/myna_ocr/native/" in line and line.endswith(".so")
    })


def write_page(out, index, data, metrics, remaining):
    serialized = encode_json(data)
    html = data["html"].encode("utf-8")
    metrics_bytes = encode_json(metrics)
    size = len(serialized) + len(html) + len(metrics_bytes)
    if size > remaining:
        raise ValueError("page outputs would exceed the 64 MiB run limit")
    staging = out / ".page.tmp"
    staging.mkdir()
    (staging / "page.json").write_bytes(serialized)
    (staging / "page.html").write_bytes(html)
    (staging / "metrics.json").write_bytes(metrics_bytes)
    staging.rename(out / f"page-{index + 1:04}")
    return size


def convert(args, started):
    signal.signal(signal.SIGINT, signal.SIG_IGN)
    signal.signal(signal.SIGTERM, signal.SIG_DFL)
    stage, index = "startup", None
    try:
        # Inherit no upstream experiment switches from the caller.
        for key in list(os.environ):
            if key.startswith("MYNA_"):
                del os.environ[key]
        os.environ.update(MYNA_NO_NATIVE="0" if args.native else "1",
                          OPENBLAS_NUM_THREADS="1", OMP_NUM_THREADS="1")
        _, hard = resource.getrlimit(resource.RLIMIT_AS)
        memory = MAX_WORKER_MEMORY if hard == resource.RLIM_INFINITY else min(hard, MAX_WORKER_MEMORY)
        resource.setrlimit(resource.RLIMIT_AS, (memory, hard))

        import pypdfium2 as pdfium
        from myna_ocr import Converter
        from myna_ocr.export import page_json
        from myna_ocr.pipeline import DPI, is_pdf

        stage = "preflight"
        if not is_pdf(str(args.pdf)):
            raise ValueError("input is not a PDF")
        with closing(pdfium.PdfDocument(args.pdf)) as pdf:
            count = len(pdf)
            selected = min(count, args.pages)
            write_json(args.out / "plan.json", {"document_pages": count, "selected_pages": selected})
            if not selected:
                raise ValueError("PDF has no pages")
            for index in range(selected):
                with closing(pdf[index]) as page:
                    width, height = page.get_size()
                    if not all(math.isfinite(side) and side > 0 for side in (width, height)):
                        raise ValueError("invalid PDF page dimensions")
                    if math.ceil(width * DPI / 72) * math.ceil(height * DPI / 72) > MAX_PIXELS:
                        raise ValueError(f"PDF page exceeds {MAX_PIXELS:,} render pixels at {DPI:g} DPI")

        stage, index = "model_init", None
        init_started = time.perf_counter()
        converter = Converter(str(args.models), threads=args.threads)
        write_json(args.out / "initialization.json", {"model_init_seconds": time.perf_counter() - init_started})

        stage = "conversion"
        remaining = MAX_OUTPUT
        with closing(converter.convert(str(args.pdf), max_pages=selected)) as pages:
            for index in range(selected):
                page_started = time.perf_counter()
                with warnings.catch_warnings(record=True) as emitted:
                    page_index, page = next(pages)
                    data = page_json(page, page_index)
                if page_index != index:
                    raise ValueError(f"unexpected upstream page index {page_index}")
                notes = sorted({f"{w.category.__name__}: {w.message}"[:250] for w in emitted})[:8]
                if not data["html"].strip() or not any(line["text"].strip() for line in data["lines"]):
                    notes.append("No readable text in HTML or JSON. Confirm the page is blank.")
                if "marks_err" in page.timings:
                    notes.append(f"Upstream mark extraction failed: {page.timings['marks_err']}"[:250])
                metrics = {
                    "index": index, "source": data["source"], "notes": notes,
                    "page_seconds": time.perf_counter() - page_started,
                    "elapsed_seconds": time.perf_counter() - started,
                }
                remaining -= write_page(args.out, index, data, metrics, remaining)
                del page, data

            index = None
            if next(pages, None) is not None:
                raise ValueError("upstream yielded more than the selected pages")

        stage = "native_check"
        helpers = loaded_helpers()
        write_json(args.out / "helpers.json", helpers)
        if args.native != bool(helpers):
            raise RuntimeError("requested helper mode did not match the loaded libraries")
    except Exception as error:
        write_json(args.out / "error.json", error_record(error, stage, args, index))
        raise SystemExit(1)


def read_json(path, default=None):
    return json.loads(path.read_text()) if path.is_file() else default


def stop_worker(worker):
    if worker.is_alive():
        worker.terminate()
        worker.join(2)
    if worker.is_alive():
        worker.kill()
    worker.join()


def interrupted(_signum, _frame):
    raise KeyboardInterrupt


def run(args):
    before = after = model = myna_version = None
    worker_seconds = peak_rss = 0
    status, exit_code, worker_exit = "failed", 1, None
    error = None
    stage = "source"
    signal.signal(signal.SIGTERM, interrupted)
    try:
        before = source_sha256(args.pdf)
        stage = "models"
        model = verify_models(args.models)
        stage = "environment"
        myna_version = version("myna-ocr")
        if myna_version != "1.0.0":
            raise ValueError(f"expected myna-ocr 1.0.0, found {myna_version}")
        stage = "worker"
        started = time.perf_counter()
        worker = multiprocessing.get_context("fork").Process(target=convert, args=(args, started))
        try:
            worker.start()
            worker.join(args.timeout)
            if worker.is_alive():
                status, exit_code = "timed_out", 124
            elif worker.exitcode == 0:
                status, exit_code = "complete", 0
        except KeyboardInterrupt:
            status, exit_code = "cancelled", 130
        finally:
            if worker.pid is not None:
                stop_worker(worker)
            worker_seconds = time.perf_counter() - started
            peak_rss = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
            worker_exit = worker.exitcode
    except KeyboardInterrupt:
        status, exit_code = "cancelled", 130
    except (OSError, ValueError, PackageNotFoundError) as caught:
        error = error_record(caught, stage, args)
    finally:
        if before is not None:
            try:
                after = source_sha256(args.pdf)
                if before != after:
                    raise ValueError("source checksum changed during the run")
            except (OSError, ValueError) as caught:
                status, exit_code = "failed", 1
                error = error_record(caught, "source_verification", args)

    staging = args.out / ".page.tmp"
    if staging.is_dir():
        shutil.rmtree(staging)
    for temporary in args.out.glob("*.tmp"):
        temporary.unlink()
    plan = read_json(args.out / "plan.json", {})
    pages = [read_json(path) for path in sorted(args.out.glob("page-*/metrics.json"))]
    document_pages = plan.get("document_pages")
    selected_pages = plan.get("selected_pages")
    if status == "complete":
        if len(pages) != selected_pages:
            status, exit_code = "failed", 1
            error = {"stage": "worker", "message": "completed page count does not match preflight"}
        elif selected_pages < document_pages:
            status = "limited"
    unprocessed = None
    if document_pages is not None and len(pages) < document_pages:
        unprocessed = [len(pages), document_pages - 1]
    if status == "failed" and error is None:
        error = read_json(args.out / "error.json", {"stage": "worker", "exit_code": worker_exit})

    report = {
        "status": status, "error": error,
        "source": {"sha256_before": before, "sha256_after": after},
        "model": model, "myna_version": myna_version,
        "runtime": {"python": sys.version.split()[0], "platform": os.uname().machine,
                    "threads": args.threads, "timeout_seconds": args.timeout,
                    "memory_limit_mib": MAX_WORKER_MEMORY // MIB,
                    "native_requested": args.native, "native_loaded": read_json(args.out / "helpers.json")},
        "document_pages": document_pages, "selected_pages": selected_pages,
        "unprocessed_inclusive": unprocessed, "pages": pages,
        "worker_seconds": worker_seconds, "worker_peak_rss_kib": peak_rss,
        **read_json(args.out / "initialization.json", {}),
        "output_bytes": sum(path.stat().st_size for path in args.out.glob("page-*/*")),
    }
    write_json(args.out / "manifest.json", report)
    print(f"{status}: {len(pages)} page(s), {worker_seconds:.2f}s, peak RSS {peak_rss / 1024:.1f} MiB")
    if error:
        print(error.get("message") or f"{error['stage']} exited with {worker_exit}", file=sys.stderr)
    return exit_code


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pdf", type=Path)
    parser.add_argument("--models", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True, help="create a fresh output directory")
    parser.add_argument("--pages", type=int, default=12, help="first 1–500 pages (default 12)")
    parser.add_argument("--threads", type=int, default=1, help="ORT threads per session (default 1)")
    parser.add_argument("--timeout", type=float, default=120, help="worker wall time in seconds (default 120)")
    parser.add_argument("--native", action="store_true", help="use optional Myna C helpers")
    args = parser.parse_args()
    within_limits = 1 <= args.pages <= 500 and 1 <= args.threads <= 16
    valid_timeout = math.isfinite(args.timeout) and args.timeout > 0
    if not within_limits or not valid_timeout:
        parser.error("use 1–500 pages, 1–16 threads and a positive finite timeout")
    args.pdf, args.models, args.out = (path.resolve() for path in (args.pdf, args.models, args.out))
    try:
        args.out.mkdir(parents=True)
    except OSError as error:
        parser.error(str(error))
    return run(args)


if __name__ == "__main__":
    raise SystemExit(main())
