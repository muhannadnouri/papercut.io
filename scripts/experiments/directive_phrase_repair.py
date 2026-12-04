"""Offline trial of one Spanish request-to-order repair on marked English drafts."""
import argparse
import json
from pathlib import Path
import re
import xml.etree.ElementTree as ET


REQUEST = re.compile(r"\bhan pedido la evacuación\b", re.I)
ORDER = re.compile(r"\bhave ordered the (?=(?:immediate (?:and preventive )?)?evacuation\b)", re.I)
AMBIGUOUS = re.compile(
    r"[«»“”\"¿?]|\b(?:no|nunca|ni|según|dijo|negó|pero|orden\w*|aconsej\w*|recomend\w*)\b", re.I
)


def repair(source, draft):
    """Splice a single visible verb. A tag boundary or ambiguous occurrence vetoes the edit."""
    if len(REQUEST.findall(source)) != 1 or AMBIGUOUS.search(source):
        return draft
    try:
        root = ET.fromstring(draft)
    except ET.ParseError:
        return draft
    if root.tag != "p":
        return draft
    matches = list(ORDER.finditer(draft))
    if len(matches) != 1:
        return draft
    match = matches[0]
    if sum(len(ORDER.findall(text)) for text in root.itertext()) != 1:
        return draft
    start = match.start() + len("have ")
    return draft[:start] + "requested" + draft[start + len("ordered"):]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("panel", type=Path)
    parser.add_argument("log", type=Path)
    args = parser.parse_args()
    rows = json.loads(args.panel.read_text())
    drafts = [json.loads(s[6:]) for s in args.log.read_text().splitlines() if s.startswith("draft=")]
    for (_, source), draft in zip(rows, drafts, strict=True):
        edited = repair(source, draft) if draft else None
        print(json.dumps(dict(source=source, baseline=draft, candidate=edited), ensure_ascii=False))
