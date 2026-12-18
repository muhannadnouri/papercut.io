"""Prepare an offline evaluation corpus from the checksum-listed public HTML."""

import hashlib
import json
import re
import sys
from html import escape
from pathlib import Path

from lxml import html

manifest = json.loads(Path(__file__).with_name("manifest.json").read_text())
if len(sys.argv) not in (3, 4):
    raise SystemExit("Usage: prepare.py HTML_SNAPSHOT_DIRECTORY OUTPUT_JSON [EXTENSION_MANIFEST]")
directory, output = map(Path, sys.argv[1:3])
if len(sys.argv) == 4:
    extension = json.loads(Path(sys.argv[3]).read_text())
    manifest["sources"] += extension["sources"]
    manifest["queries"] = extension["queries"]
documents = []
for source in manifest["sources"]:
    key, domain, url = (source[field] for field in ("key", "domain", "url"))
    raw = (directory / f"{key}.html").read_bytes()
    if hashlib.sha256(raw).hexdigest() != source["sha256"]:
        raise ValueError(f"{key} differs from the evaluated snapshot")
    tree = html.fromstring(raw)
    if domain == 'pg':
        section = tree.xpath('//*[@id="docContent"]/*[contains(@class,"sect1") or contains(@class,"refentry") or contains(@class,"chapter")]')[0]
        title = re.sub(r'^PostgreSQL: Documentation: 17: (?:Chapter )?(?:[0-9.]+\s+)?', '', ' '.join(tree.xpath('string(//title)').split()))
        body = section
    else:
        h1 = tree.xpath('//h1')[0]
        title = ' '.join(h1.text_content().split())
        legacy = tree.xpath('//*[contains(concat(" ", normalize-space(@class), " "), " span8 ") and contains(concat(" ", normalize-space(@class), " "), " pad5 ")]')
        regions = legacy or h1.getparent().xpath('.//*[contains(concat(" ", normalize-space(@class), " "), " col-md-9 ")]')
        if not regions:
            regions = tree.xpath('//*[contains(concat(" ", normalize-space(@class), " "), " col-md-9 ")]')
        body = regions[0] if regions else h1.getparent()
    # Preserve authored heading, prose and list text. Exclude navigation,
    # related-link sidebars, transcript widgets, media and code blocks.
    tags = []
    for node in body.xpath('.//h2|.//h3|.//h4|.//p|.//li'):
        if node.get('id') == 'transcript':
            break
        if node.xpath('ancestor::nav|ancestor::video|ancestor::figure|ancestor::footer|ancestor::aside|ancestor::table|ancestor::*[contains(@class,"card")]'):
            continue
        if node.tag == 'li' and node.xpath('.//p|.//li'):
            continue
        text = ' '.join(node.text_content().split())
        if len(text) < (25 if node.tag in ('p', 'li') else 2):
            continue
        tag = node.tag if node.tag in ('h2','h3','h4') else 'p'
        tags.append(f'<{tag}>{escape(text)}</{tag}>')
    assert tags, key
    documents.append(dict(
        id=source["id"], domain=domain, source=url,
        html=f"<title>{escape(title)}</title><h1>{escape(title)}</h1>" + "".join(tags),
    ))

with output.open("x") as stream:
    json.dump(dict(documents=documents, queries=manifest["queries"]), stream, ensure_ascii=False)
