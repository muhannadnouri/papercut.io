"""Score the native full-page candidate against the pinned Python PDF worker."""

from base64 import b64decode
import argparse
from contextlib import closing
from hashlib import sha256
from pathlib import Path
import shutil
from types import SimpleNamespace
import zipfile

from score import FIXTURES, Markup, descendants, distance, dump, gold_units, myna_order, normalize, read, structure


def prepare(capture, stage3, corpus, manifest):
    """Reuse the 23 benchmark rasters and render the six remaining controls."""
    import pypdfium2

    (capture / "rasters").mkdir(parents=True)
    pdfs = read(stage3 / "browser-pdf.json")
    rasters = read(stage3 / "browser-rasters.json")
    existing = {(page["id"], page["index"]) for page in rasters["pages"]}
    for page in rasters["pages"]:
        shutil.copyfile(stage3 / page["raster"], capture / page["raster"])
    for document in pdfs["documents"]:
        name = document["id"]
        spec = manifest[name]
        source = corpus / spec["path"]
        if sha256(source.read_bytes()).hexdigest() != spec["sha256"]:
            raise ValueError(f"frozen PDF changed: {name}")
        missing = [i for i in range(len(document["nativePages"])) if (name, i) not in existing]
        if not missing:
            continue
        with closing(pypdfium2.PdfDocument(source)) as pdf:
            for index in missing:
                with closing(pdf[index]) as page:
                    width, height = page.get_size()
                    scale = min(300 / 72, (8_950_000 / (width * height)) ** 0.5)
                    raster = f"rasters/{name}-{index}.png"
                    with closing(page.render(scale=scale)) as bitmap:
                        bitmap.to_pil().save(capture / raster)
                rasters["pages"].append({
                    "id": name, "index": index, "raster": raster, "renderer": "PDFium",
                    "raster_sha256": sha256((capture / raster).read_bytes()).hexdigest(),
                })
    shutil.copyfile(stage3 / "browser-pdf.json", capture / "browser-pdf.json")
    dump(capture / "browser-rasters.json", rasters)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("capture", type=Path, help="PDF.js capture and native-pdf-pages.json")
    cli.add_argument("reference", type=Path, help="directory containing the reference myna-pdf folder")
    cli.add_argument("--corpus", type=Path, help="prepare a capture from existing Stage 3 rasters and the frozen PDFs")
    args = cli.parse_args()
    manifest = {row["id"]: row for row in read(FIXTURES / "manifest.json")["fixtures"]}
    if args.corpus:
        prepare(args.capture, args.reference, args.corpus, manifest)
        return
    gold = read(FIXTURES / "ground-truth.json")
    native = read(args.capture / "native-pdf-pages.json")
    rows = []
    for page in native["pages"]:
        name, index = page["id"], page["index"]
        source = args.reference / "myna-pdf" / name / f"page-{index+1:04}" / "page.json"
        reference_page = read(source)
        expected, _, _ = myna_order(reference_page)
        reference_text = normalize(" ".join(line["text"] for line in expected))
        lines = page["lines"] or []
        text = normalize(" ".join(line["text"] for line in lines))
        spec = manifest[name]
        gold_key = spec.get("ground_truth")
        row = {
            "fixture": name, "page": index + 1, "exact": text == reference_text, "error": page["error"],
            "reference_chars": len(reference_text), "distance_to_reference": distance(text, reference_text),
            "ocr_lines": sum(line["source"] == "ocr" for line in lines),
        }
        if gold_key:
            blocks = gold[gold_key]["pages"][spec["pages"][index]]
            target = normalize(" ".join(piece for block in blocks for piece in gold_units(block)))
            row.update(gold_chars=len(target), native_edits=distance(text, target),
                       python_edits=distance(reference_text, target))
            with zipfile.ZipFile(args.capture / "structured" / (name + ".zip")) as archive:
                assert set(archive.namelist()) == {"reading.html", "original.pdf"}
                assert sha256(archive.read("original.pdf")).hexdigest() == spec["sha256"]
                markup = Markup(archive.read("reading.html").decode("utf-8"), ignore_backlinks=True)
            assert not any(node["tag"] in {"script", "iframe", "form"} for node in markup.nodes)
            section = next(node for node in markup.nodes if node["tag"] == "section"
                           and node["attrs"].get("id") == f"page-{index+1}")
            nodes = list(descendants(section, {node["tag"] for node in markup.nodes}))
            links = [node["attrs"]["href"] for node in nodes if node["tag"] == "a"]
            assert set(link for link in links if not link.startswith("#")) == {f"original.pdf#page={index+1}"}
            for node in nodes:
                if node["tag"] == "img":
                    header, jpeg = node["attrs"]["src"].split(",", 1)
                    assert header == "data:image/jpeg;base64"
                    assert b64decode(jpeg, validate=True).startswith(b"\xff\xd8\xff")
                    assert node["attrs"]["alt"]
            ids = [node["attrs"]["id"] for node in markup.nodes if "id" in node["attrs"]]
            assert len(set(ids)) == len(ids), "Duplicate reading-copy anchor"
            assert all(link[1:] in ids for link in links if link.startswith("#"))
            refs = {node["attrs"]["id"]: node["attrs"]["href"][1:] for node in markup.nodes
                    if node["attrs"].get("role") == "doc-noteref"}
            backlinks = {node["attrs"]["href"][1:] for node in markup.nodes
                         if node["attrs"].get("role") == "doc-backlink"}
            assert set(refs) == backlinks, "Each note reference needs a return link"
            for node in nodes:
                if node["tag"] == "a" and node["attrs"]["href"].startswith("original.pdf"):
                    assert node["attrs"]["data-papercut-pdf-link"] == f"{spec['sha256']}:{index+1}"
            row["native_layout"] = structure(SimpleNamespace(nodes=nodes, text=section["text"]), blocks,
                                             heading_offset=2, document_nodes=markup.nodes)
            row["python_layout"] = structure(Markup(reference_page["html"]), blocks)
        if name == "hybrid-cargo":
            row["image_text_recovered"] = "Delivery reference FP 2048".casefold() in text.casefold()
        rows.append(row)
    total = lambda key: sum(page.get(key, 0) for page in rows)
    summary = {
        "page_count": len(rows),
        "exact_count": total("exact"),
        "failed_pages": sum(bool(row["error"]) for row in rows),
        "pooled_native_cer": total("native_edits") / max(1, total("gold_chars")),
        "pooled_python_cer": total("python_edits") / max(1, total("gold_chars")),
        "native_seconds": native["seconds"],
        "pages": rows,
    }
    dump(args.capture / "native-pdf-scores.json", summary)
    print({key: value for key, value in summary.items() if key != "pages"})


if __name__ == "__main__":
    main()
