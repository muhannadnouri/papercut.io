"""Offline SimAlign worker. Read canonical source markup and English text as JSON lines."""

import json
import os
import re
import sys
import xml.etree.ElementTree as ET
from html import escape

WORDS = re.compile(r"\w+(?:[’'-]\w+)*|[^\w\s]", re.UNICODE)


def project(source, english, align):
    """Require a contiguous target range supported exclusively by the source mark."""
    tree = ET.fromstring(source)
    parts, spans = [], []
    offset = 0

    def append(text):
        nonlocal offset
        if text:
            parts.append(text)
            offset += len(text)

    def visit(node, depth):
        start = offset
        append(node.text)
        for child in node:
            visit(child, depth + 1)
            append(child.tail)
        if node is not tree:
            spans.append((node, start, offset, depth))

    visit(tree, 0)
    src = list(WORDS.finditer("".join(parts)))
    tgt = list(WORDS.finditer(english))
    links = align([t[0] for t in src], [t[0] for t in tgt]) if spans and src and tgt else set()
    projected, events = 0, {}
    for node, begin, end, depth in spans:
        covered = {i for i, t in enumerate(src) if t.end() > begin and t.start() < end}
        if not covered or any(src[i].start() < begin or src[i].end() > end for i in covered):
            continue
        inside = {(i, j) for i, j in links if i in covered}
        js = {j for i, j in inside}
        if {i for i, j in inside} != covered or not js:
            continue
        if len(js) != max(js) - min(js) + 1 or any(i not in covered and j in js for i, j in links):
            continue
        projected += 1
        left, right = tgt[min(js)].start(), tgt[max(js)].end()
        events.setdefault(left, []).append((1, depth, f'<{node.tag} data-pc="{int(node.attrib["data-pc"])}">'))
        events.setdefault(right, []).append((0, -depth, f'</{node.tag}>'))

    draft = None
    if projected == len(spans):
        chunks, cursor = ["<p>"], 0
        for offset in sorted(events):
            chunks.append(escape(english[cursor:offset], quote=False))
            chunks.extend(tag for _, _, tag in sorted(events[offset]))
            cursor = offset
        chunks.extend([escape(english[cursor:], quote=False), "</p>"])
        draft = "".join(chunks)
    return {"projected": projected, "total": len(spans), "draft": draft}


def main():
    import torch
    from simalign import SentenceAligner
    from transformers import BertTokenizer

    torch.set_num_threads(3)
    # Run the same projector with denser links to grade strict refusals separately.
    method = os.environ.get("PAPERCUT_TEST_ALIGNMENT_METHOD", "inter")
    matching = {"inter": "a", "itermax": "i", "fallback": "ai"}[method]
    model = SentenceAligner(model=os.environ["PAPERCUT_TEST_ALIGNMENT_MODEL"], matching_methods=matching, device="cpu")
    # SimAlign uses the BERT tokenizer for its standard mBERT checkpoint. A
    # local checkpoint path otherwise selects AutoTokenizer in SimAlign 0.4.
    tokenizer = BertTokenizer.from_pretrained(os.environ["PAPERCUT_TEST_ALIGNMENT_MODEL"], local_files_only=True)
    model.embed_loader.tokenizer = tokenizer

    for line in sys.stdin:
        source, english = json.loads(line)
        # Both matchers use the same embeddings. Keep any successful strict placement.
        links = {}
        def align(src, tgt):
            if not links:
                limit = model.embed_loader.emb_model.config.max_position_embeddings
                if any(len(tokenizer(words, is_split_into_words=True)["input_ids"]) > limit for words in (src, tgt)):
                    return set()
                links.update(model.get_word_aligns(src, tgt))
            return links["inter" if method == "fallback" else method]

        result = project(source, english, align)
        if method == "fallback" and result["draft"] is None and links:
            result = project(source, english, lambda *_: links["itermax"])
        print(json.dumps(result), flush=True)


if __name__ == "__main__":
    main()
