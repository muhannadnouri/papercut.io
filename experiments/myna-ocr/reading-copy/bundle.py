"""Package the review examples and verify source and preview hashes."""

import argparse
from hashlib import sha256
from html import escape
import json
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile


def review_bundle(root):
    config = Path(__file__).with_name("examples.json")
    cases = json.loads(config.read_text(encoding="utf-8"))
    links, files = [], {}
    for name, review in cases.items():
        folder = root / name
        provenance = json.loads((folder / "provenance.json").read_text(encoding="utf-8"))
        if provenance["source"]["sha256"] != review["sha256"]:
            raise ValueError(f"{name}: source does not match reviewed fixture")
        expected = {"original.pdf": review["sha256"], "reading.html": provenance["reading_html_sha256"]}
        expected.update({
            f"source-page-{row['index'] + 1}.png": row["preview_sha256"]
            for row in provenance["pages"]
        })
        for filename, digest in expected.items():
            if sha256((folder / filename).read_bytes()).hexdigest() != digest:
                raise ValueError(f"{name}: checksum mismatch for {filename}")
        filenames = [*expected, "myna.html", "current.html", "papercut.html", "review.html",
                     "comparison-copy.html", "provenance.json",
                     "import-check.json", "browser-check.json", "comparison.png", "reader.png", "reader-source.png"]
        files.update({f"{name}/{filename}": (folder / filename).read_bytes() for filename in filenames})
        links.append(
            f'<li><a href="{name}/review.html">{escape(review["title"])}</a> · '
            f'<a href="{name}/reading.html">Importable HTML</a> · '
            f'<a href="{name}/reader.png">Narrow reader screenshot</a> · '
            f'<a href="{name}/reader-source.png">Source preview in reader</a> · '
            f'<a href="{name}/provenance.json">Provenance</a></li>'
        )
    index = """<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Myna reading copy review</title>
<style>body{font:1rem/1.6 system-ui,sans-serif;max-width:52rem;margin:auto;padding:1rem}</style>
<h1>Myna reading copy review</h1>
<p>Open a comparison to see the original PDF, current extraction, Myna output and Papercut's sanitized copy.
Each source preview links to its PDF page. The documents and previews work from a local folder.</p>
<ul>""" + "\n".join(links) + "</ul>\n"
    files["index.html"] = index.encode("utf-8")
    repo = config.resolve().parents[3]
    files["LICENSE.md"] = (repo / "LICENSE.md").read_bytes()
    manifest = json.loads((config.parent.parent / "fixtures" / "manifest.json").read_text(encoding="utf-8"))
    ids = {review["fixture"] for review in cases.values()}
    fixtures = [fixture for fixture in manifest["fixtures"] if fixture["id"] in ids]
    source_ids = {source for fixture in fixtures for source in fixture["sources"]}
    fixture_details = {"fixtures": fixtures, "sources": {
        key: source for key, source in manifest["sources"].items() if key in source_ids
    }}
    files["fixtures.json"] = (json.dumps(fixture_details, indent=2) + "\n").encode("utf-8")
    (root / "index.html").write_bytes(files["index.html"])
    archive = root / "stage4-review.zip"
    with ZipFile(archive, "w", ZIP_DEFLATED) as bundle:
        for name, content in files.items():
            bundle.writestr(name, content)
    with ZipFile(archive) as bundle:
        if bundle.testzip() or any(bundle.read(name) != content for name, content in files.items()):
            raise ValueError("Review archive failed round-trip verification")
    print(f"Verified {len(cases)} sources and {len(files)} archive entries. Open {root / 'index.html'}.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    review_bundle(parser.parse_args().directory)
