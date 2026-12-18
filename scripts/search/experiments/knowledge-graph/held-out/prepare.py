"""Prepare the frozen held-out public HTML excerpts for the native evaluator."""

import hashlib
import json
import re
import sys
from html import escape
from pathlib import Path

from lxml import html

HERE = Path(__file__).parent
BOOK_MARKERS = {
    "liberty-mill": "prevent harm to others",
    "liberty-locke": "preserve and enlarge freedom",
    "liberty-federalist": "Liberty is to faction",
}
RFC_MARKERS = {
    "dns-negative": "MINIMUM field of the SOA",
}
STOP_HEADINGS = {"references", "see also", "external links", "مراجع", "وصلات خارجية",
                 "انظر أيضًا", "referencias", "véase también", "enlaces externos"}


def text(node):
    return " ".join(node.text_content().split())


def passage_blocks(tree, identifier):
    if identifier in RFC_MARKERS:
        parts = [" ".join(s.split()) for block in tree.xpath("//pre")
                 for s in re.split(r"\n\s*\n", block.text_content())]
        marker = RFC_MARKERS[identifier].casefold()
        index = next(i for i, s in enumerate(parts) if marker in s.casefold())
        return [("p", s) for s in parts[max(0, index - 3):index + 12] if len(s) > 60]

    region = (tree.xpath("//main//article|//main[not(.//article)]") or [tree])[0]
    blocks = []
    for node in region.xpath(".//h2|.//h3|.//h4|.//p|.//ul/li|.//ol/li"):
        if node.xpath("ancestor::nav|ancestor::aside|ancestor::footer|ancestor::header|ancestor::table|ancestor::figure"):
            continue
        if node.tag == "li" and node.xpath(".//li|.//p"):
            continue
        value = text(node)
        if node.tag.startswith("h") and value.casefold() in STOP_HEADINGS:
            break
        if len(value) < (45 if node.tag in {"p", "li"} else 3):
            continue
        blocks.append((node.tag, value))

    if identifier in BOOK_MARKERS:
        marker = BOOK_MARKERS[identifier].casefold()
        index = next(i for i, (_, value) in enumerate(blocks) if marker in value.casefold())
        return blocks[max(0, index - 3):index + 10]
    return blocks[:36]


def prepare(snapshots):
    documents = []
    for row in (HERE / "sources.tsv").read_text().splitlines():
        identifier, language, sha256, url = row.split("\t")
        raw = (snapshots / f"{identifier}.html").read_bytes()
        if hashlib.sha256(raw).hexdigest() != sha256:
            raise ValueError(f"Snapshot checksum mismatch for {identifier}")
        # The saved HTTP responses in this manifest are UTF-8.
        tree = html.fromstring(raw.decode("utf-8", errors="strict"))
        for embedded in tree.xpath("//script|//style|//noscript|//template"):
            embedded.drop_tree()
        title = text(tree.xpath("//title")[0]) if tree.xpath("//title") else identifier
        blocks = passage_blocks(tree, identifier)
        if not any(tag in {"p", "li"} for tag, _ in blocks):
            raise ValueError(f"No body evidence for {identifier}")
        direction = "rtl" if language == "ar" else "ltr"
        body = "".join(f"<{tag}>{escape(value)}</{tag}>" if tag != "li"
                       else f"<ul><li>{escape(value)}</li></ul>" for tag, value in blocks)
        documents.append({
            "id": identifier, "domain": "public", "language": language, "source": url,
            "html": f'<html lang="{language}" dir="{direction}"><title>{escape(title)}</title>'
                    f'<body><h1>{escape(title)}</h1>{body}</body></html>',
        })
    protocol = json.loads((HERE / "protocol.json").read_text())
    queries = [{key: task[key] for key in ("id", "query")} for task in protocol["tasks"]]
    return {"documents": documents, "queries": queries}


if __name__ == "__main__":
    snapshots, output = map(Path, sys.argv[1:])
    corpus = prepare(snapshots)
    with output.open("x") as stream:
        json.dump(corpus, stream, ensure_ascii=False)
