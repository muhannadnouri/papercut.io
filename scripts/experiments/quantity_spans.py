"""Read ES/FR source + English draft JSONL; return half-open Unicode code-point ranges."""
from dataclasses import dataclass
from decimal import Decimal
import json
import re
import sys

from quantity_check import DAILY, VALUE

OTHER_RATE = re.compile(r"\s*(?:/|(?:per hour|par heure|por hora)\b)", re.I)
BREAK = re.compile(r"(?<=[.!?])\s+")
DETACHED_RATE = re.compile(r"\b(?:daily|every day|each day|per day|a day|chaque jour|par jour|"
                           r"al día|por día|cada día|diariamente|diari[oa]s?)\b", re.I)


@dataclass
class Mention:
    start: int
    end: int
    values: set
    dimension: str
    scale: int
    daily: bool


def readings(raw, lang):
    # Some Spanish texts use both dot grouping and a decimal point.
    group, decimal = {"es": (".", ","), "fr": (" ", ","), "en": (",", ".")}[lang]
    raw = re.sub(r"\s", " ", raw)
    values = set()
    for separator in {group, " "}:
        grouped = rf"(?:[0-9]+|[0-9]{{1,3}}(?:{re.escape(separator)}[0-9]{{3}})+)"
        if re.fullmatch(grouped + rf"(?:{re.escape(decimal)}[0-9]+)?", raw):
            values.add(Decimal(raw.replace(separator, "").replace(decimal, ".")))
    if lang == "es" and re.fullmatch(r"[0-9]+\.[0-9]+", raw):
        values.add(Decimal(raw))
    return values


def mentions(text, start, end, lang):
    found = []
    for m in VALUE.finditer(text, start, end):
        raw, unit = m.groups()
        unit = unit.lower()
        mass = unit.startswith(("kg", "kilogram"))
        scale = 1000 if unit.startswith("k") and not mass else 1
        daily = DAILY.match(text, m.end(), end)
        values = {v * scale for v in readings(raw, lang)}
        if (m.start() and text[m.start() - 1] in "-−+") or (not daily and OTHER_RATE.match(text, m.end(), end)):
            values.clear()  # Signs and other denominators need a different span.
        found.append(Mention(m.start(), daily.end() if daily else m.end(),
                             values, "mass" if mass else "length", scale, bool(daily)))
    # A parenthetical equivalent can resolve the source's separator convention locally.
    for a, b in zip(found, found[1:]):
        if (text[a.end:b.start].strip() == "(" and text[b.end:end].lstrip().startswith(")")
                and a.dimension == b.dimension and a.scale != b.scale and a.daily == b.daily):
            shared = a.values & b.values
            if len(shared) == 1:
                a.values = b.values = shared
    return found


def sentences(text):
    start = 0
    for m in BREAK.finditer(text):
        yield start, m.start()
        start = m.end()
    yield start, len(text)


def detached(text, bounds, items):
    start, end = bounds
    return any(not any(q.start <= m.start() and m.end() <= q.end for q in items)
               for m in DETACHED_RATE.finditer(text, start, end))


def compare(source, draft, language):
    """Pair quantities by sentence and order. Abstain when that pairing cannot isolate one changed occurrence."""
    warnings = []
    abstentions = []
    src, tgt = list(sentences(source)), list(sentences(draft))
    if len(src) != len(tgt):
        return {"warnings": [], "abstentions": ["sentence count"]}
    for i, (s, t) in enumerate(zip(src, tgt), 1):
        left = mentions(source, *s, language)
        right = mentions(draft, *t, "en")
        if len(left) != len(right) or any(not q.values for q in left + right):
            abstentions.append(f"sentence {i}: unmatched or unsupported quantity")
            continue
        uncertain_rate = detached(source, s, left) or detached(draft, t, right)
        differences = []
        for a, b in zip(left, right):
            if a.dimension != b.dimension or not a.values & b.values:
                differences.append((a, b, "value or unit"))
            elif a.daily != b.daily:
                if uncertain_rate:
                    abstentions.append(f"sentence {i}: detached rate")
                else:
                    differences.append((a, b, "daily rate"))
        if len(differences) == 1:
            a, b, reason = differences[0]
            warnings.append({"source": [a.start, a.end], "draft": [b.start, b.end], "reason": reason})
        elif differences:
            abstentions.append(f"sentence {i}: multiple differences or reordering")
    # Positional sentence pairing cannot distinguish moved facts from changed facts.
    if len(warnings) > 1:
        warnings.clear()
        abstentions.append("differences across multiple sentences")
    return {"warnings": warnings, "abstentions": abstentions}


if __name__ == "__main__":
    for line in sys.stdin:
        row = json.loads(line)
        print(json.dumps(compare(row["source"], row["draft"], row["language"])))
