"""Screen optional upstream layout graphs using fixed native line recognition.

Native output currently exposes line boxes, not word boxes. Approximate
word positions from character offsets. This is a screening experiment, not
a measure of upstream layout quality with its own word geometry.
"""
import argparse
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import re
import resource
import time
import zipfile

import numpy as np
from myna_ocr.document import Seg
from myna_ocr.layout import order_blocks
from myna_ocr.ordernet import OrderNet
from myna_ocr.structure import Structure
from myna_ocr.tables import TableReader

from score import FIXTURES, Markup, descendants, distance, gold_units, normalize, read, table_rows


def segments(lines):
    result = []
    for index, line in enumerate(lines):
        text = line["text"]
        x0, y0, x1, y1 = line["bounds"]
        words = []
        rtl = sum("\u0600" <= ch <= "\u06ff" for ch in text) > sum(
            ch.isascii() and ch.isalpha() for ch in text
        )
        for match in re.finditer(r"\S+", text):
            a, b = match.start() / len(text), match.end() / len(text)
            if rtl:
                a, b = 1 - b, 1 - a
            box = np.array([x0 + (x1 - x0) * a, y0, x0 + (x1 - x0) * b, y1], np.float32)
            words.append((box, match[0]))
        result.append(Seg(text, np.array(line["bounds"], np.float32), max(1, y1 - y0),
                          words=words, source=line["source"], line=index))
    return result


def tables(html):
    return [table_rows(node) for node in Markup(html or "").nodes if node["tag"] == "table"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("capture", type=Path)
    parser.add_argument("models", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    hashes = dict(reversed(line.split()) for line in
                  (FIXTURES.parent / "models.sha256").read_text().splitlines()[1:] if line.strip())
    for name in ("wordgraph_mt.onnx", "wordgraph_tab.onnx", "order.onnx", "tab.onnx"):
        if sha256((args.models / name).read_bytes()).hexdigest() != hashes[name]:
            raise ValueError(f"Model checksum mismatch: {name}")
    # The upstream loader resolves this virtual filename to the task-specific
    # session of wordgraph_mt.onnx.
    started = time.perf_counter()
    graph = Structure(str(args.models / "wordgraph.onnx"), 1)
    order = OrderNet(str(args.models / "order.onnx"), 1)
    tabnet = TableReader(str(args.models / "tab.onnx"), 1)
    order_calls, order_failures = 0, 0

    def checked_order(*inputs):
        # The upstream ordering helper falls back to XY on inference failure.
        nonlocal order_calls, order_failures
        order_calls += 1
        try:
            return order(*inputs)
        except Exception:
            order_failures += 1
            raise

    startup = time.perf_counter() - started
    gold = read(FIXTURES / "ground-truth.json")
    manifest = {f["id"]: f for f in read(FIXTURES / "manifest.json")["fixtures"]}
    documents = {d["id"]: d for d in read(args.capture / "browser-pdf.json")["documents"]}
    rows = []
    for page in read(args.capture / "native-pdf-pages.json")["pages"]:
        name, index = page["id"], page["index"]
        spec = manifest[name]
        if not spec.get("ground_truth") or not page["lines"]:
            continue
        expected = gold[spec["ground_truth"]]["pages"][spec["pages"][index]]
        target = normalize(" ".join(piece for block in expected for piece in gold_units(block)))
        segs = segments(page["lines"])
        geometry = documents[name]["pages"][index]
        width, height = geometry["width"], geometry["height"]
        start = time.perf_counter()
        blocks = graph.blocks(segs, width, height)
        graph_seconds = time.perf_counter() - start
        start = time.perf_counter()
        xy = order_blocks(blocks, segs, width, height)
        learned = order_blocks(blocks, segs, width, height, net=checked_order)
        order_seconds = time.perf_counter() - start
        start = time.perf_counter()
        graph_tables, ensemble_tables = [], []
        for block in blocks:
            if block.label == "table":
                table_segments = [segs[i] for i in block.segs]
                graph.tab_ens = None
                graph_tables.extend(tables(graph.table_html(table_segments)))
                graph.tab_ens = tabnet
                ensemble_tables.extend(tables(graph.table_html(table_segments)))
        table_seconds = time.perf_counter() - start
        expected_tables = [[[(tag, value, *(spans or [1, 1])) for tag, value, *spans in row]
                            for row in content] for _, role, content, *_ in expected if role == "table"]
        with zipfile.ZipFile(args.capture / "structured" / (name + ".zip")) as archive:
            markup = Markup(archive.read("reading.html").decode("utf-8"), ignore_backlinks=True)
        section = next(node for node in markup.nodes if node["attrs"].get("id") == f"page-{index+1}")
        native_tables = [table_rows(node) for node in descendants(section, {"table"})]

        def edits(sequence):
            return distance(normalize(" ".join(segs[i].text for block in sequence for i in block.segs)), target)

        rows.append({
            "fixture": name, "page": index + 1, "chars": len(target),
            "native_edits": distance(normalize(" ".join(s.text for s in segs)), target),
            "graph_xy_edits": edits(xy), "graph_order_edits": edits(learned),
            "gold_roles": dict(Counter(block[1] for block in expected)),
            "graph_roles": dict(Counter(block.label for block in blocks)),
            "gold_tables": len(expected_tables),
            "native_exact_tables": sum(table in native_tables for table in expected_tables),
            "graph_exact_tables": sum(table in graph_tables for table in expected_tables),
            "ensemble_exact_tables": sum(table in ensemble_tables for table in expected_tables),
            "native_tables": len(native_tables), "graph_tables": len(graph_tables),
            "ensemble_tables": len(ensemble_tables),
            "graph_seconds": graph_seconds, "order_seconds": order_seconds, "table_seconds": table_seconds,
        })
    totals = {key: sum(row[key] for row in rows) for key in (
        "chars", "native_edits", "graph_xy_edits", "graph_order_edits", "gold_tables",
        "native_exact_tables", "graph_exact_tables", "ensemble_exact_tables",
        "native_tables", "graph_tables", "ensemble_tables", "graph_seconds", "order_seconds", "table_seconds",
    )}
    summary = {"page_count": len(rows), "startup_seconds": startup,
               "peak_rss_kib": resource.getrusage(resource.RUSAGE_SELF).ru_maxrss,
               "ordernet_calls": order_calls, "ordernet_failures": order_failures, **totals}
    args.output.write_text(json.dumps({"summary": summary, "pages": rows}, indent=2) + "\n")
    print(summary)


if __name__ == "__main__":
    main()
