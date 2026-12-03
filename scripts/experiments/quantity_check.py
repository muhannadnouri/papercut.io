"""Offline ES/FR → EN benchmark. Read one JSON object per line with source and draft strings."""
from collections import Counter
from decimal import Decimal, InvalidOperation
import json
import re
import sys

# Only quantities expressed in digits with an adjacent supported unit count.
VALUE = re.compile(r"(?<![\w.,])([0-9]+(?:[.,][0-9]+|[ \u00a0\u202f][0-9]{3}\b)*)\s*"
                   r"(kil[oó]m[eè]t(?:er|re|ro)s?|km|m[eè]t(?:er|re|ro)s?|m|kilogram(?:me|o)?s?|kg)\b", re.I)
DAILY = re.compile(r"\s*(?:diari[oa]s?|par jour|al día|por día|daily|per day|a day|/day)\b", re.I)


def quantities(text, language):
    found = Counter()
    for match in VALUE.finditer(text):
        raw, unit = match.groups()
        raw = re.sub(r"\s", "", raw)
        grouping, decimal = {"es": (".", ","), "fr": (" ", ","), "en": (",", ".")}[language]
        try:
            number = Decimal(raw.replace(grouping, "").replace(decimal, "."))
        except InvalidOperation:
            continue
        unit = unit.lower()
        mass = unit == "kg" or unit.startswith("kilogram")
        if not mass and unit.startswith("k"):
            number *= 1000
        found[(number, "kg" if mass else "m", bool(DAILY.match(text, match.end())))] += 1
    return found


def missing(source, draft, language):
    """Count missing source occurrences; extra draft quantities fall outside this omission metric."""
    return quantities(source, language) - quantities(draft, "en")


if __name__ == "__main__":
    assert missing("7.000 kg diarios", "7,000 kg", "es")
    assert not missing("7.000 kg diarios", "7,000 kilograms per day", "es")
    assert not missing("42,195 km", "42,195 meters", "es")
    assert not missing("42 195 mètres", "42.195 km", "fr")
    for line in sys.stdin:
        row = json.loads(line)
        gaps = missing(row["source"], row["draft"], row["language"])
        print(json.dumps([{"value": str(n), "unit": u, "daily": d, "missing": count}
                          for (n, u, d), count in gaps.items()]))
