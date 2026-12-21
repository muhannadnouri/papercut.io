"""Score Stage 3 artifacts against the frozen source gold."""

import argparse
from collections import Counter
import csv
from html import escape
from html.parser import HTMLParser
from itertools import combinations
import json
import math
from pathlib import Path
import re
from statistics import median
import unicodedata


HERE = Path(__file__).resolve().parent
FIXTURES = HERE.parent / "fixtures"
BLOCKS = {"p", "div", "section", "article", "header", "footer", "aside", "ul", "ol", "li",
          "table", "thead", "tbody", "tr", "th", "td", "figure", "figcaption", "pre", "br",
          "h1", "h2", "h3", "h4", "h5", "h6"}
NUMBER = re.compile(r"\d+(?:[.,:/٫-]\d+)*")
MARKS = re.compile("[\u0610-\u061a\u064b-\u065f\u0670\u06d6-\u06ed]")
BIDI_CONTROLS = re.compile("[\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]")


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def dump(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def normalize(text):
    return " ".join(BIDI_CONTROLS.sub("", unicodedata.normalize("NFC", text)).split())


def anchors(text):
    return " ".join(re.findall(r"[^\W_]+", MARKS.sub("", normalize(text)).casefold(), re.UNICODE))


def distance(a, b):
    while a and b and a[0] == b[0]:
        a, b = a[1:], b[1:]
    while a and b and a[-1] == b[-1]:
        a, b = a[:-1], b[:-1]
    if len(a) < len(b):
        a, b = b, a
    current = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        previous, current = current, [i]
        for j, y in enumerate(b, 1):
            current.append(min(current[-1] + 1, previous[j] + 1, previous[j - 1] + (x != y)))
    return current[-1]


class Markup(HTMLParser):
    def __init__(self, html, ignore_backlinks=False):
        super().__init__()
        self.ignore_backlinks = ignore_backlinks
        self.parts = []
        self.stack = []
        self.nodes = []
        self.feed(html)
        self.close()

    @property
    def text(self):
        return "".join(self.parts)

    def handle_data(self, text):
        if self.ignore_backlinks and any(node["attrs"].get("role") == "doc-backlink" for node in self.stack):
            return
        self.parts.append(text)
        for node in self.stack:
            node["text"] += text

    def handle_starttag(self, tag, attrs):
        if tag in BLOCKS:
            self.handle_data("\n")
        parent = self.stack[-1] if self.stack else None
        node = {"tag": tag, "attrs": dict(attrs), "text": "", "children": []}
        self.nodes.append(node)
        if parent is not None:
            parent["children"].append(node)
        if tag not in {"br", "hr", "img", "input", "meta", "link", "source", "wbr"}:
            self.stack.append(node)

    def handle_endtag(self, tag):
        for index in range(len(self.stack) - 1, -1, -1):
            if self.stack[index]["tag"] == tag:
                del self.stack[index:]
                break
        if tag in BLOCKS:
            self.handle_data("\n")


def gold_units(block, furniture=True):
    _, role, content, *_ = block
    skip_furniture = not furniture and role in ("header", "footer")
    if role == "figure" or skip_furniture:
        return []
    if role == "list":
        return content
    if role == "table":
        return [cell[1] for row in content for cell in row]
    return [content]


def myna_order(page):
    by_id = {line["id"]: line for line in page["lines"]}
    seen = set()
    order = []
    duplicates = 0
    for block in sorted(page["blocks"], key=lambda block: block["order"]):
        for key in block["lines"]:
            if key in seen:
                duplicates += 1
            else:
                seen.add(key)
                order.append(by_id[key])
    # Order follows emitted blocks; report unassigned lines so layout loss is visible.
    return order, len(by_id.keys() - seen), duplicates


def geometry(words, width, height):
    valid, total = 0, 0
    for text, (x0, y0, x1, y1), _ in words:
        count = sum(not char.isspace() for char in text)
        total += count
        # Permit a one-pixel rounding difference at the page edges.
        finite = all(map(math.isfinite, (x0, y0, x1, y1)))
        inside_page = -1 <= x0 < x1 <= width + 1 and -1 <= y0 < y1 <= height + 1
        if finite and inside_page:
            valid += count
    return valid, total


def layer_words(layer):
    if not layer:
        return []
    words = []
    for block in layer["blocks"]:
        x, y, w, h = block["bounds"]
        words.append((block["text"], (x, y, x + w, y + h), block["confidence"]))
    return words


def region_hits(words, width, height, regions, blocks):
    if not regions:
        return None
    # Each target is a unique gold word with a declared envelope. Duplicate
    # predictions are ambiguous and excluded from the center-in-envelope check.
    targets = {}
    repeated = set()
    for block in blocks:
        key = block[0]
        if key not in regions:
            continue
        for token in anchors(" ".join(gold_units(block, furniture=False))).split():
            if token in targets:
                repeated.add(token)
            targets[token] = regions[key]
    predicted = {}
    duplicated = set()
    for text, (x0, y0, x1, y1), _ in words:
        tokens = anchors(text).split()
        if len(tokens) == 1 and tokens[0] in targets and tokens[0] not in repeated:
            token = tokens[0]
            if token in predicted:
                duplicated.add(token)
            predicted[token] = ((x0 + x1) / 2 / width, (y0 + y1) / 2 / height)
    correct, matched = 0, 0
    for token in predicted.keys() - duplicated:
        left, top, right, bottom = (value / (432 if i % 2 == 0 else 576)
                                    for i, value in enumerate(targets[token]))
        x, y = predicted[token]
        matched += 1
        correct += left - 0.003 <= x <= right + 0.003 and top - 0.003 <= y <= bottom + 0.003
    return [correct, matched]


def confidence(words, gold, allow_arabic_base=False):
    from difflib import SequenceMatcher

    tokens = []
    for text, _, conf in words:
        if conf is not None:
            tokens.extend((token, conf) for token in normalize(text).split())
    if not tokens:
        return {}
    predicted = [token for token, _ in tokens]
    gold = normalize(gold).split()
    if allow_arabic_base:
        predicted = [MARKS.sub("", token) for token in predicted]
        gold = [MARKS.sub("", token) for token in gold]
    pairs = SequenceMatcher(a=predicted, b=gold, autojunk=False).get_matching_blocks()
    correct = {index for start, _, count in pairs for index in range(start, start + count)}
    result = {}
    for index, (_, conf) in enumerate(tokens):
        key = "low" if conf < .5 else "middle" if conf < .8 else "high"
        record = result.setdefault(key, {"count": 0, "correct": 0, "score_sum": 0.0})
        record["count"] += 1
        record["correct"] += index in correct
        record["score_sum"] += conf
    return result


def grade(text, gold_blocks, arabic=False):
    gold = normalize(" ".join(item for block in gold_blocks for item in gold_units(block)))
    actual = normalize(text)
    words, expected = actual.split(), gold.split()
    missing = Counter(expected) - Counter(words)
    extra = Counter(words) - Counter(expected)
    gold_numbers, emitted_numbers = Counter(NUMBER.findall(gold)), Counter(NUMBER.findall(actual))
    candidates = [anchors(unit) for block in gold_blocks for unit in gold_units(block, furniture=False)]
    candidates = [unit for unit in candidates if len(unit) >= 4]
    known = Counter(candidates)
    candidates = [unit for unit in candidates if known[unit] == 1]
    haystack = " " + anchors(actual) + " "
    hits, repeated = [], 0
    for unit in candidates:
        needle = " " + unit + " "
        if needle in haystack:
            hits.append(haystack.index(needle))
        if haystack.count(needle) > 1:
            repeated += 1
    pairs = len(candidates) * (len(candidates) - 1) // 2
    matched_pairs = len(hits) * (len(hits) - 1) // 2
    metrics = {
        "characters": len(gold), "char_errors": distance(actual, gold),
        "words": len(expected), "word_errors": distance(words, expected),
        "missing_tokens": missing.total(), "extra_tokens": extra.total(),
        "missing_numbers": (gold_numbers - emitted_numbers).total(),
        "extra_numbers": (emitted_numbers - gold_numbers).total(),
        "gold_numbers": gold_numbers.total(),
        "anchor_hits": len(hits), "anchor_count": len(candidates), "repeated_anchors": repeated,
        "order_correct": sum(left < right for left, right in combinations(hits, 2)),
        "order_matched_pairs": matched_pairs, "order_expected_pairs": pairs,
        "empty": not bool(actual), "text": actual,
    }
    if arabic:
        base, base_gold = MARKS.sub("", actual), MARKS.sub("", gold)
        metrics.update(base_chars=len(base_gold), base_errors=distance(base, base_gold))
    return metrics


def baseline_html(cases, directory):
    directory.mkdir(exist_ok=True)
    for doc in cases:
        if not doc["current"]["pages"]:
            continue
        html = ['<!doctype html><meta charset="utf-8"><article>']
        for page in doc["current"]["pages"]:
            html.append(f'<section data-page="{page["index"]}">')
            html.extend(f"<p>{escape(line.strip())}</p>" for line in page["text"].splitlines() if line.strip())
            html.append("</section>")
        html.append("</article>")
        (directory / (doc["id"] + ".html")).write_text("\n".join(html) + "\n", encoding="utf-8")


def descendants(node, tags):
    for child in node["children"]:
        if child["tag"] in tags:
            yield child
        yield from descendants(child, tags)


def table_rows(node):
    return [
        [(cell["tag"], normalize(cell["text"]), int(cell["attrs"].get("rowspan", "1")),
          int(cell["attrs"].get("colspan", "1"))) for cell in descendants(row, {"td", "th"})]
        for row in descendants(node, {"tr"})
    ]


def structure(markup, blocks, heading_offset=0, document_nodes=None):
    nodes = markup.nodes
    document_nodes = nodes if document_nodes is None else document_nodes
    tables = [table_rows(node) for node in nodes if node["tag"] == "table"]
    expected_tables = [content for _, role, content, *_ in blocks if role == "table"]
    checks = {}
    for index, (key, role, content, *meta) in enumerate(blocks):
        if role in ("h1", "h2", "p"):
            tag = f"h{int(role[1]) + heading_offset}" if role.startswith("h") else "p"
            checks[key] = {"role": role, "exact": any(
                node["tag"] == tag and normalize(node["text"]) == normalize(content) for node in nodes
            )}
        elif role == "list":
            items = [[normalize(item["text"]).lstrip("• ").strip() for item in node["children"]
                      if item["tag"] == "li"] for node in nodes if node["tag"] in {"ol", "ul"}]
            checks[key] = {"role": role, "exact": [normalize(item) for item in content] in items}
        elif role == "table":
            cells = [[(tag, value, *(spans or [1, 1])) for tag, value, *spans in row] for row in content]
            grid = [[(tag, rowspan, colspan) for tag, _, rowspan, colspan in row] for row in cells]
            checks[key] = {
                "role": role, "exact": cells in tables,
                "grid_exact": any(grid == [[(tag, rs, cs) for tag, _, rs, cs in row] for row in table]
                                  for table in tables),
                "exact_cells": max((
                    sum(expected == emitted for expected_row, emitted_row in zip(cells, table)
                        for expected, emitted in zip(expected_row, emitted_row)) for table in tables
                ), default=0),
                "cells": sum(map(len, cells)),
            }
        elif role == "footnote":
            text_present = normalize(content) in normalize(markup.text)
            target_ids = {node["attrs"].get("id") for node in nodes
                          if normalize(node["text"]) == normalize(content)}
            linked = any(node["tag"] == "a" and node["attrs"].get("href", "")[1:] in target_ids
                         and node["attrs"].get("href", "").startswith("#") for node in document_nodes)
            checks[key] = {"role": role, "exact": text_present, "linked": linked}
        elif role == "figure":
            after = blocks[index + 1:index + 2]
            expected = normalize(after[0][2]) if after and after[0][1] == "caption" else None
            checks[key] = {"role": role, "exact": any(
                node["tag"] == "figure"
                and any(image["attrs"].get("src") for image in descendants(node, {"img"}))
                and (expected is None or any(normalize(caption["text"]) == expected
                                             for caption in descendants(node, {"figcaption"})))
                for node in nodes
            )}
        elif role == "caption":
            checks[key] = {"role": role, "exact": any(
                node["tag"] == "figcaption" and normalize(node["text"]) == content for node in nodes
            ), "literal": content in normalize(markup.text)}
        elif role == "equation":
            formula = (meta[0] if meta else {}).get("latex", content)
            checks[key] = {"role": role, "exact": any(
                normalize(value).replace(" ", "") in normalize(markup.text).replace(" ", "")
                for value in (formula, content)
            )}
    return {"checks": checks, "spurious_tables": max(0, len(tables) - len(expected_tables))}


def run(out, corpus):
    manifest = read(FIXTURES / "manifest.json")
    gold = read(FIXTURES / "ground-truth.json")
    abstract_geometry = read(corpus / "reference/geometry.json")
    cases = {spec["id"]: spec for spec in manifest["fixtures"]}
    browser = read(out / "browser-rasters.json")
    raster_myna = read(out / "myna-rasters.json")
    rust = {doc["id"]: doc for doc in read(out / "papercut-projections.json")}
    pdf_browser = {doc["id"]: doc for doc in read(out / "browser-pdf.json")["documents"]}
    assert set(cases) == set(rust) == set(pdf_browser)
    baseline_html(rust.values(), out / "plain-html")
    dirs = out / "myna-html"
    dirs.mkdir(exist_ok=True)
    warm = []
    shared_results = []

    def from_myna(page):
        if page is None:
            return "", [], 0, 0
        lines, unassigned, duplicates = myna_order(page)
        words = [(word["text"], word["box"]["px"], line["conf"]) for line in lines for word in line["words"]]
        return "\n".join(line["text"] for line in lines), words, unassigned, duplicates

    for left, right in zip(browser["pages"], raster_myna["pages"], strict=True):
        index = left["index"]
        key = left["id"]
        assert (key, index, left["raster_sha256"]) == (right["id"], right["index"], right["raster_sha256"])
        spec = cases[key]
        for_engine = gold[spec["ground_truth"]]["pages"][spec["pages"][index]]
        arabic = spec["language"].startswith("ar")
        regions = abstract_geometry.get(key, [{}] * len(spec["pages"]))[index]
        pix = left["pixel_width"], left["pixel_height"]
        layer = left.get("layer")
        tess_words = layer_words(layer)
        if layer:
            xscale = pix[0] / layer["width"]
            yscale = pix[1] / layer["height"]
            tess_words = [(text, (x0 * xscale, y0 * yscale, x1 * xscale, y1 * yscale), conf)
                          for text, (x0, y0, x1, y1), conf in tess_words]
        tess_text = "".join(word for word, _, _ in tess_words)
        page = read(out / right["output"]) if not right.get("error") else None
        myna_text, myna_words, unassigned, duplicated = from_myna(page)
        if key == "historical-basmala":  # The archival gold records base letters only.
            tess_text, myna_text = MARKS.sub("", tess_text), MARKS.sub("", myna_text)
        row = {"id": key, "index": index, "degradation": spec["degradation"], "language": spec["language"],
               "tess": grade(tess_text, for_engine, arabic), "myna": grade(myna_text, for_engine, arabic)}
        reference = " ".join(unit for block in for_engine for unit in gold_units(block))
        for name, words, timer in (("tess", tess_words, left), ("myna", myna_words, right)):
            row[name]["bounds"] = geometry(words, *pix)
            row[name]["region"] = region_hits(words, *pix, regions, for_engine)
            row[name]["seconds"] = timer.get("seconds")
            row[name]["runtime_error"] = timer.get("error")
            row[name]["confidence"] = confidence(words, reference, allow_arabic_base=key == "historical-basmala")
        row["myna"]["unassigned_lines"], row["myna"]["repeated_line_ids"] = unassigned, duplicated
        if not left["cold"] and left.get("seconds") is not None and right.get("seconds") is not None:
            warm.append([left["seconds"], right["seconds"]])
        shared_results.append(row)

    whole_pages, document_controls = [], []
    for key, spec in cases.items():
        root = out / "myna-pdf" / key
        run_manifest = read(root / "manifest.json")
        papercut = pdf_browser[key]
        document_controls.append({
            "id": key, "expected": spec["expected"], "myna_status": run_manifest["status"],
            "myna_error": run_manifest["error"], "myna_notes": [p["notes"] for p in run_manifest["pages"]],
            "myna_worker_seconds": run_manifest["worker_seconds"], "myna_peak_rss_kib": run_manifest["worker_peak_rss_kib"],
            "papercut_import": papercut.get("importStatus"), "papercut_final": papercut.get("finalStatus"),
            "papercut_failures": papercut["importFailures"], "papercut_issues": papercut.get("issues"),
            "papercut_recognition_error": papercut.get("recognitionError"),
            "papercut_ocr_pages": [p["pageIndex"] for p in papercut["pages"]
                                   if any(b["confidence"] is not None for b in p["blocks"])],
            "papercut_seconds": papercut["importSeconds"] + papercut.get("recognitionSeconds", 0),
        })
        if spec["expected"] in ("invalid-pdf", "password-required"):
            continue
        assert len(papercut["pages"]) == len(spec["pages"]), key
        assert len(run_manifest["pages"]) == len(spec["pages"]), key
        snippets = []
        for index, gold_index in enumerate(spec["pages"]):
            blocks = gold[spec["ground_truth"]]["pages"][gold_index]
            page = read(root / f"page-{index + 1:04}" / "page.json")
            reading, _, _, _ = from_myna(page)
            markup = Markup(page["html"])
            snippets.append(page["html"])
            assert (rust[key]["native"]["pages"][index]["index"]
                    == rust[key]["current"]["pages"][index]["index"] == page["index"] == index)
            row = {"id": key, "index": index, "language": spec["language"],
                   "degradation": spec["degradation"], "myna_source": page["source"]}
            current_text = rust[key]["current"]["pages"][index]["text"]
            plain = Markup("\n".join(f"<p>{escape(line.strip())}</p>"
                                     for line in current_text.splitlines() if line.strip()))
            row["structure"] = {"plain": structure(plain, blocks), "myna": structure(markup, blocks)}
            for name, content in (
                ("native", rust[key]["native"]["pages"][index]["text"]),
                ("current", current_text),
                ("myna_lines", reading),
                ("myna_html", markup.text),
            ):
                if key == "historical-basmala":
                    content = MARKS.sub("", content)
                row[name] = grade(content, blocks, spec["language"].startswith("ar"))
            whole_pages.append(row)
        # These are raw fragments, combined for inspection as in the Myna CLI.
        (dirs / (key + ".html")).write_text("\n".join(snippets) + "\n", encoding="utf-8")

    retry = []
    diagnostic = out / "browser-retry.json"
    if diagnostic.is_file():
        for row in read(diagnostic)["pages"]:
            spec = cases[row["id"]]
            index = row["index"]
            blocks = gold[spec["ground_truth"]]["pages"][spec["pages"][index]]
            content = "".join(block["text"] for block in row["layer"]["blocks"])
            retry.append({"id": row["id"], "index": index,
                          "auto": grade(content, blocks, spec["language"].startswith("ar"))})
    dump(out / "scores.json", {"matched": shared_results, "whole_pdf": whole_pages, "documents": document_controls,
                             "tesseract_auto_diagnostic": retry,
                             "warm_median_seconds": [median(values) for values in zip(*warm)]})
    with (out / "text-scores.csv").open("w", newline="", encoding="utf-8") as file:
        writer = csv.writer(file)
        writer.writerow(("comparison", "fixture", "page_index", "language", "slice", "engine", "characters",
                         "cer_edits", "words", "wer_edits", "empty", "anchor_hits", "anchor_count",
                         "order_correct", "order_matched_pairs", "order_expected_pairs"))
        for comparison, rows, engines in (
            ("matched", shared_results, ("tess", "myna")),
            ("whole_pdf", whole_pages, ("native", "current", "myna_lines", "myna_html")),
        ):
            for row in rows:
                for engine in engines:
                    value = row[engine]
                    writer.writerow([comparison, row["id"], row["index"], row["language"], row["degradation"], engine,
                                     *[value[k] for k in ("characters", "char_errors", "words", "word_errors", "empty",
                                                          "anchor_hits", "anchor_count", "order_correct",
                                                          "order_matched_pairs", "order_expected_pairs")]])
    print(f"Matched-raster scoring: {len(shared_results)} pages. Whole-PDF scoring: {len(whole_pages)} pages.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("corpus", type=Path)
    args = parser.parse_args()
    assert distance("kitten", "sitting") == 3 and distance(["a", "b"], ["a", "c", "b"]) == 1
    assert normalize(Markup("<p>A <b>word</b></p><p>Next</p>").text) == "A word Next"
    run(args.out, args.corpus)
