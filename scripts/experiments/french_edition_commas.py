"""Replay the French punctuation experiment; optionally verify its edition evidence."""
import argparse
from collections import defaultdict
from hashlib import sha256
import json
from pathlib import Path
import posixpath
import re
from zipfile import ZipFile, is_zipfile

from evaluate_quantity_spans import evaluate, unmark

DOCS = Path(__file__).resolve().parents[2] / "docs"
NUMERAL = re.compile(r"(?<![\w.,])[0-9]+(?:[.,][0-9]+)+(?!\w|[.,][0-9])")


def paragraphs(path):
    # BeautifulSoup is needed only to verify the downloaded HTML or EPUB.
    from bs4 import BeautifulSoup

    def prose(soup, prefix, selector):
        for element in soup.select('sup.reference, sup:has(a[href*="cite_note"]), .pagenum, .pgheader, .pgfooter'):
            element.decompose()
        for i, p in enumerate(soup.select(selector), 1):
            text = " ".join(p.get_text().split())
            if text:
                yield f"{prefix}-p{i}", text

    if is_zipfile(path):
        with ZipFile(path) as archive:
            container = BeautifulSoup(archive.read("META-INF/container.xml"), "xml")
            opf = container.rootfile["full-path"]
            package = BeautifulSoup(archive.read(opf), "xml")
            items = {i["id"]: i["href"] for i in package.find_all("item")}
            for i, ref in enumerate(package.find_all("itemref"), 1):
                name = posixpath.join(posixpath.dirname(opf), items[ref["idref"]])
                yield from prose(BeautifulSoup(archive.read(name), "xml"), i, "p")
    else:
        yield from prose(BeautifulSoup(path.read_text(), "html.parser"), "article", "section > p")


def evidence(passages, excluded):
    """Exclude the graded passages so their own punctuation cannot establish the edition convention."""
    counts = {"grouping": 0, "decimal": 0}
    examples = {}
    scanned = 0
    for locator, text in passages:
        if text in excluded:
            continue
        scanned += 1
        for token in NUMERAL.findall(text):
            if re.fullmatch(r"[1-9][0-9]{0,2}(?:,[0-9]{3}){2,}", token):
                kind = "grouping"
            elif re.fullmatch(r"[0-9]+,[0-9]{1,2}|0,[0-9]{3}", token):
                kind = "decimal"
            else:
                continue
            counts[kind] += 1
            examples.setdefault(kind, [locator, token])
    return dict(paragraphs=scanned, counts=counts, first_example=examples)


def convention(counts):
    if counts["grouping"] and counts["decimal"]:
        return "mixed"
    if counts["grouping"]:
        return "grouping"
    return "decimal" if counts["decimal"] else "unresolved"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verify-sources", type=Path, metavar="DIRECTORY",
                        help="Verify original downloads stored under their edition IDs")
    args = parser.parse_args()
    cases = DOCS / "quantity-comma-cases.jsonl"
    originals = defaultdict(dict)
    for row in map(json.loads, cases.read_text().splitlines()):
        if row["cohort"] == "Hy":
            originals[row["edition"]][row["locator"]] = row["source"]
    # Deharme is an archived diagnostic. Its paragraphs never enter the fresh scores.
    archive = DOCS / "quantity-span-holdout.jsonl"
    for row in map(json.loads, archive.read_text().splitlines()):
        if row["id"].startswith("fr-technical-s"):
            locator = row["id"].removeprefix("fr-technical-s")
            originals["deharme"][locator] = unmark(row["source"])[0]
    receipts = json.loads((DOCS / "quantity-comma-editions.json").read_text())
    assert receipts.keys() == originals.keys()
    grouped = set()
    for edition, receipt in receipts.items():
        if args.verify_sources:
            path = args.verify_sources / edition
            assert sha256(path.read_bytes()).hexdigest() == receipt["sha256"], edition
            prose = dict(paragraphs(path))
            targets = originals[edition]
            assert all(prose[loc] == text for loc, text in targets.items()), edition
            assert evidence(prose.items(), set(targets.values())) == receipt["evidence"], edition
        result = convention(receipt["evidence"]["counts"])
        print(edition, result, receipt["evidence"]["counts"])
        if result == "grouping":
            grouped.add(edition)
    for label, rule, editions in (("Frozen baseline", None, None),
                                  ("Historical comma", "historical-comma", None),
                                  ("Edition evidence", "historical-comma", grouped)):
        print(label)
        evaluate(cases, rule, eligible_editions=editions)


if __name__ == "__main__":
    main()
