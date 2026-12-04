"""Compare local chat models on the same public passages and optional reviewer controls."""
import argparse
import json
import time
import urllib.request
import xml.etree.ElementTree as ET
from pathlib import Path

FIXTURES = Path(__file__).resolve().parents[2] / "src-tauri/tests/fixtures/translation/reader-trial"
INSTRUCTION = """### Task
Translate the user-facing text within the following HTML data into English.
### Strict Rules
1. Structure Preservation: You MUST preserve the original HTML data structure, nesting, hierarchy, and indentation exactly as they are.
2. Selective Translation: Translate ONLY the visible, user-facing text content/values.
3. Strict Non-Translation: NEVER translate or alter code tags, keys, properties, object names, or variable placeholders. Leave them exactly in their original English/code form.
### Source Data
"""


def complete(port, prompt, limit, *, grammar=None, sampler=None):
    payload = {"messages": [{"role": "user", "content": prompt}], "temperature": 0,
               "seed": 42, "max_tokens": limit, "chat_template_kwargs": {"enable_thinking": False}}
    if sampler is not None:
        payload.update(sampler)
    if grammar is not None:
        payload["grammar"] = grammar
    request = urllib.request.Request(f"http://127.0.0.1:{port}/v1/chat/completions",
                                     json.dumps(payload).encode(), {"Content-Type": "application/json"})
    start = time.monotonic()
    with urllib.request.urlopen(request, timeout=240) as response:
        reply = json.load(response)
    choice = reply["choices"][0]
    return {"output": choice["message"]["content"], "finish": choice["finish_reason"],
            "seconds": round(time.monotonic() - start, 3), "tokens": reply["usage"]["completion_tokens"]}


def passages():
    for lang in ("es", "fr"):
        root = ET.parse(FIXTURES / f"{lang}-article.html")
        for index, p in enumerate(root.findall(".//{*}p")[:2], 1):
            # Pass marker IDs only. Papercut owns destinations and restores them after generation.
            for n, child in enumerate(p.iter()):
                child.tag = child.tag.split("}")[-1]
                child.attrib.clear()
                if n:
                    child.set("data-pc", str(n - 1))
            yield f"{lang}-{index}", ET.tostring(p, encoding="unicode").strip()
    yield "es-limit", '<p>Llegaron <em data-pc="0">solo dos</em> cajas, aunque se habían pedido tres.</p>'
    yield "fr-advice", '<p>Un carton de protection sert de support. Méfiez-vous des moyens de protection de fortune.</p>'


def judge_controls(port):
    # Reverse answer labels so a model that always prefers one letter cannot pass.
    source = 'Elle a livré <em>trois</em> caisses, mais aucune poire.'
    for name, english, correct in [
        ("faithful", 'She delivered <em>three</em> crates, but no pears.', True),
        ("quantity", 'She delivered <em>ten</em> crates, but no pears.', False),
        ("misplaced", 'She delivered three <em>crates</em>, but no pears.', False),
        ("missing-negation", 'She delivered <em>three</em> crates and some pears.', False),
    ]:
        for yes, no in [("A", "B"), ("B", "A")]:
            prompt = (f'Does the English preserve both the meaning and exactly which words are emphasized? '
                      f'Answer only {yes} for yes or {no} for no.\nFrench: {source}\nEnglish: {english}')
            result = complete(port, prompt, 12)
            yield {"case": name, "expected": yes if correct else no, **result}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, required=True)
    parser.add_argument("--judge", action="store_true")
    args = parser.parse_args()
    for name, source in passages():
        print(json.dumps({"case": name, "source": source,
                          **complete(args.port, INSTRUCTION + source, 256)}, ensure_ascii=False), flush=True)
    if args.judge:
        for result in judge_controls(args.port):
            print(json.dumps(result), flush=True)
