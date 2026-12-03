"""Test local French length equivalences on independently marked reader occurrences."""
import argparse
from collections import Counter
from decimal import Decimal
from hashlib import sha256
import json
from pathlib import Path
import re

from evaluate_quantity_spans import unmark

CASES = Path(__file__).resolve().parents[2] / "docs/quantity-paired-measurements.jsonl"
SCALE = {name: Decimal(factor) for factor, names in [
    ("1", "m mètre mètres meter meters"), ("1000", "km kilomètre kilomètres kilometer kilometers"),
    ("0.01", "cm centimètre centimètres centimeter centimeters"),
    ("1609.344", "mile miles mille milles"), ("0.9144", "yard yards verge verges"),
    ("0.3048", "foot feet"),
] for name in names.split()}
METRIC = r"(?:centimètres?|kilomètres?|mètres?|km|cm|m)"
PRIMARY = re.compile(rf"(?<![\w.,+−-])([1-9][0-9]{{0,2}},[0-9]{{3}})\s*({METRIC})\b", re.I)
FR_NUMBER = r"[0-9]+(?:[ \u00a0\u202f][0-9]{3})*(?:,[0-9]+)?"
FR_UNIT = rf"(?:{METRIC}|milles?|miles?|verges?|yards?|pieds? anglais)"
REF = rf"{FR_NUMBER}\s*{FR_UNIT}(?:(?:,\s*|\s+et\s+){FR_NUMBER}\s*(?:yards?|verges?))?"
PREFIX = r"(?:environ\s+)?"
AFTER = re.compile(rf"^\s*\(\s*{PREFIX}({REF})\s*\)", re.I)
# A comma after the reference can introduce the ambiguous primary quantity.
BEFORE = re.compile(rf"(?<![\w.,+−-])({REF})(?:\s*\(en anglais miles\))?\s*,\s*soit\s*$", re.I)
IN_PARENS = re.compile(rf"(?<![\w.,+−-])({REF})\s*\(\s*$", re.I)
AFTER_SOIT = re.compile(rf"^\s*,\s*soit\s+{PREFIX}({REF})(?=[.;!?]|$)", re.I)
PART = re.compile(rf"({FR_NUMBER})\s*({FR_UNIT})\b", re.I)
NON_LENGTH = re.compile(r"^\s*(?:[/²³]|par\s|carré|cube|à l.heure)", re.I)
ENGLISH = re.compile(r"([0-9]{1,3}(?:,[0-9]{3})+|[0-9]+)(\.[0-9]+)?\s*([A-Za-z]+)")


def interval(raw, scale):
    """Treat the final printed digit as rounded to its place before converting to metres."""
    value = Decimal(raw)
    center = value * scale
    half = Decimal(1).scaleb(value.as_tuple().exponent) * scale / 2
    return center - half, center + half


def reference_range(expression):
    parts = PART.findall(expression.lower())
    total = Decimal(0)
    for i, (raw, unit) in enumerate(parts):
        if re.fullmatch(r"[1-9][0-9]{0,2},[0-9]{3}", raw):
            return None  # An equally ambiguous reference cannot anchor the reading.
        scale = Decimal("0.3048") if unit.endswith(" anglais") else SCALE[unit]
        number = re.sub(r"\s", "", raw).replace(",", ".")
        low, high = interval(number, scale)
        if i:
            if parts[0][1] not in ("mile", "miles", "mille", "milles") or Decimal(number) >= 1760:
                return None
        # In a compound distance only the final component supplies the rounding precision.
        total += (low + high) / 2
    half = (high - low) / 2
    return total - half, total + half


def primary_lengths(text):
    for match in PRIMARY.finditer(text):
        # A three-digit suffix in e.g. "5 410,713 km" is not a standalone ambiguous number.
        if re.search(r"[0-9][ \u00a0\u202f]$", text[:match.start()]) or NON_LENGTH.match(text[match.end():]):
            continue
        yield match


def resolve(text, primary):
    """Return the uniquely supported reading and its interval in metres."""
    before, after = text[:primary.start()], text[primary.end():]
    anchors = [AFTER.match(after), AFTER_SOIT.match(after), BEFORE.search(before)]
    if after.lstrip().startswith(")"):
        anchors.append(IN_PARENS.search(before))
    refs = [reference_range(m[1]) for m in anchors if m]
    if not refs or None in refs:
        return None

    raw, unit = primary.groups()
    candidates = []
    for number in (raw.replace(",", "."), raw.replace(",", "")):
        low, high = interval(number, SCALE[unit.lower()])
        for rlow, rhigh in refs:
            low, high = max(low, rlow), min(high, rhigh)
        if low < high:
            candidates.append((Decimal(number) * SCALE[unit.lower()], (low, high)))
    return candidates[0] if len(candidates) == 1 else None


def verdict(resolution, target):
    if resolution is None:
        return "abstain"
    match = ENGLISH.fullmatch(target)
    if not match or match[3].lower() not in SCALE:
        return "abstain"
    raw = match[1].replace(",", "") + (match[2] or "")
    if Decimal(raw) == 0:
        return "abstain"  # A positive length rounded away entirely is uninformative.
    low, high = interval(raw, SCALE[match[3].lower()])
    left, right = resolution[1]
    return "faithful" if max(low, left) < min(high, right) else "changed"


def replay():
    totals = Counter()
    comparisons = Counter()
    for row in map(json.loads, CASES.read_text().splitlines()):
        source, [span] = unmark(row["source"])
        draft, [(start, end)] = unmark(row["draft"])
        # The experiment supplies the English occurrence. No cross-language aligner is scored.
        primary, = [m for m in primary_lengths(source) if m.span() == span]
        result = resolve(source, primary)
        assert bool(result) == row["corroborated"], row["id"]
        if result:
            assert result[0] == Decimal(str(row["metres"])), row["id"]
        actual = verdict(result, draft[start:end])
        totals[row["origin"], actual] += 1
        if result:
            assert actual == row["grade"], row["id"]
            raw = primary[1].replace(",", ".")
            scale = SCALE[primary[2].lower()]
            decimal_only = (Decimal(raw) * scale, interval(raw, scale))
            trials = {"Hy": draft[start:end], **row["controls"]}
            for kind, target in trials.items():
                gold = row["grade"] if kind == "Hy" else "faithful" if kind == "valid" else "changed"
                for arm, reading in (("decimal only", decimal_only), ("paired", result)):
                    comparisons[arm, kind, gold, verdict(reading, target)] += 1
        for kind, target in row.get("controls", {}).items():
            actual = verdict(result, target)
            totals[kind, actual] += 1
            assert actual == ("faithful" if kind == "valid" else "changed"), (row["id"], kind)
        print(row["id"], result[0] if result else "unresolved", verdict(result, draft[start:end]))
    for key, count in sorted(totals.items()):
        print(*key, count)
    for key, count in sorted(comparisons.items()):
        print(*key, count, sep=" | ")


def coverage(directory):
    from french_edition_commas import paragraphs

    receipts = json.loads((CASES.parent / "quantity-comma-editions.json").read_text())
    hashes = {name: row["sha256"] for name, row in receipts.items()}
    hashes.update({
        "indy.html": "46f86efdc7f1eed4bdd94311c39dd86408035491e3c182eca6f34a537abf98de",
        "panama.epub": "07cac690e6356459f26e5fd833eb7765ae45c6409afa65ba86426a224beeb43f",
    })
    for name, digest in hashes.items():
        path = directory / name
        assert sha256(path.read_bytes()).hexdigest() == digest, name
        seen = resolved = 0
        for _, text in paragraphs(path):
            for primary in primary_lengths(text):
                seen += 1
                resolved += resolve(text, primary) is not None
        print(name, resolved, seen)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--coverage-dir", type=Path, help="Scan the nine original downloads by edition ID")
    args = parser.parse_args()
    replay()
    if args.coverage_dir:
        coverage(args.coverage_dir)
