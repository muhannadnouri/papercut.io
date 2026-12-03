"""Score both offsets of each warning against manually marked occurrences."""
import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
import re

from quantity_spans import compare


def unmark(text):
    clean = []
    ranges = []
    start = 0
    for m in re.finditer(r"⟦([^⟦⟧]+)⟧", text):
        clean.append(text[start:m.start()])
        offset = m.start() - 2 * len(ranges)
        ranges.append((offset, offset + len(m[1])))
        clean.append(m[1])
        start = m.end()
    clean.append(text[start:])
    result = "".join(clean)
    if "⟦" in result or "⟧" in result:
        raise ValueError("Unpaired annotation marker")
    return result, ranges


def evaluate(path):
    totals = defaultdict(Counter)
    for line in path.read_text().splitlines():
        row = json.loads(line)
        source, left = unmark(row["source"])
        draft, right = unmark(row["draft"])
        expected = Counter(zip(left, right, strict=True))
        result = compare(source, draft, row["language"])
        actual = Counter((tuple(w["source"]), tuple(w["draft"])) for w in result["warnings"])
        matched = (actual & expected).total()
        false = (actual - expected).total()
        missed = (expected - actual).total()
        abstained = bool(result["abstentions"])
        totals[row["cohort"]].update(passages=1, gold=expected.total(), exact=matched,
                                     false=false, missed=missed, abstained=int(abstained))
        if false or missed or abstained:
            print(row["id"], f"false={false} missed={missed}", *result["abstentions"], sep=" | ")
    for cohort, counts in totals.items():
        print(cohort, dict(counts))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cases", type=Path, nargs="?",
                        default=Path(__file__).resolve().parents[2] / "docs" / "quantity-span-cases.jsonl")
    evaluate(parser.parse_args().cases)
