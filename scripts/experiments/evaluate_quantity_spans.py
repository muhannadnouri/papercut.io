"""Score both offsets of each warning against manually marked occurrences."""
import argparse
from collections import Counter, defaultdict
from decimal import Decimal
import json
from pathlib import Path
import re

from quantity_spans import compare, mentions, sentences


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


def should_abstain(rule, source, draft, language, warning):
    """Filter an existing warning. Offsets refer to the unmarked paragraph."""
    start, end = warning["draft"]
    bounds = next((a, b) for a, b in sentences(draft) if a <= start < end <= b)
    targets = mentions(draft, *bounds, "en")
    target = next(q for q in targets if (q.start, q.end) == (start, end))
    if rule == "repeated-value":
        return any(q is not target and q.dimension == target.dimension
                   and q.daily == target.daily and q.values & target.values for q in targets)

    if rule != "historical-comma":
        raise ValueError(f"Unknown rule: {rule}")
    if language != "fr" or warning["reason"] != "value or unit":
        return False
    start, end = warning["source"]
    comma = re.match(r"([1-9][0-9]{0,2},[0-9]{3})(?![0-9.,])", source[start:end])
    if not comma:
        return False
    original, = mentions(source, start, end, language)
    grouped_value = Decimal(comma[1].replace(",", "")) * original.scale
    return (original.dimension == target.dimension and original.daily == target.daily
            and grouped_value in target.values)


def evaluate(path, rule=None, *, eligible_editions=None):
    """Score exact source/draft occurrence pairs. A correct value at a different offset still misses the highlight."""
    totals = defaultdict(Counter)
    for line in path.read_text().splitlines():
        row = json.loads(line)
        source, left = unmark(row["source"])
        draft, right = unmark(row["draft"])
        expected = Counter(zip(left, right, strict=True))
        result = compare(source, draft, row["language"])
        if rule and (eligible_editions is None or row["edition"] in eligible_editions):
            kept = []
            for warning in result["warnings"]:
                if should_abstain(rule, source, draft, row["language"], warning):
                    pair = (tuple(warning["source"]), tuple(warning["draft"]))
                    outcome = "lost exact hit" if pair in expected else "removed false highlight"
                    print(row["id"], outcome, pair, sep=" | ")
                    result["abstentions"].append(rule)
                else:
                    kept.append(warning)
            result["warnings"] = kept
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
    parser.add_argument("--abstain", choices=("historical-comma", "repeated-value"),
                        help="Withhold ambiguous highlights using one rule at a time")
    args = parser.parse_args()
    evaluate(args.cases, args.abstain)
