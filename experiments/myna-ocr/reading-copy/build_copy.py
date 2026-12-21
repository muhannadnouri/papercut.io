"""Export one offline reading copy from a pinned Stage 1 Myna PDF conversion."""

import argparse
import base64
from contextlib import closing
from dataclasses import dataclass, field
from hashlib import sha256
from html import escape
from html.parser import HTMLParser
from io import BytesIO
import json
import math
from pathlib import Path
import re
from tempfile import TemporaryDirectory

import pypdfium2 as pdfium


TAGS = set("main article section p h1 h2 h3 h4 h5 h6 ul ol li table thead tbody tfoot tr th td "
           "strong b em i sup sub pre code blockquote br".split())
VOID = set("area base br col embed hr img input link meta param source track wbr".split())
DROP = {"script", "style", "iframe", "svg", "math", "object", "template", "noscript"}
MODEL = "greasebird/myna-ocr@cb972d4a26b23913321752586b580e673c678feb"
MAX_PAGES = 12
MAX_HTML_BYTES = 20 * 1024 * 1024
MAX_PDF_BYTES = 64 * 1024 * 1024

STYLE = """
body {font: 1rem/1.55 system-ui, sans-serif; max-width: 48rem; margin: auto; padding: 1rem}
img {max-width: 100%; height: auto}
table {border-collapse: collapse; max-width: 100%}
th, td {border: 1px solid #888; padding: .35rem; overflow-wrap: anywhere}
figure {margin-inline: 0}
aside {border-inline-start: .2rem solid #986700; padding-inline: .65rem}
"""


@dataclass
class Node:
    tag: str
    children: list = field(default_factory=list)
    attrs: dict = field(default_factory=dict)

    def text(self):
        separator = " " if self.tag in ("table", "thead", "tbody", "tfoot", "tr", "ul", "ol") else ""
        return separator.join(child if isinstance(child, str) else child.text() for child in self.children)

    def html(self):
        content = "".join(escape(child) if isinstance(child, str) else child.html() for child in self.children)
        if not self.tag:
            return content
        attributes = "".join(f' {key}="{escape(value, quote=True)}"' for key, value in self.attrs.items())
        return f"<{self.tag}{attributes}>" + ("" if self.tag in VOID else f"{content}</{self.tag}>")


class Fragment(HTMLParser):
    """Keep the parser's document markup. Papercut separately sanitizes the import."""

    def __init__(self, markup):
        super().__init__()
        self.root = Node("")
        self.stack = [("", self.root)]
        self.stripped = False
        self.feed(markup)
        self.close()
        if len(self.stack) != 1:
            raise ValueError("Myna emitted an unclosed HTML element")

    def handle_starttag(self, tag, attrs):
        if len(self.stack) > 48:
            raise ValueError("Myna markup is nested too deeply")
        parent = self.stack[-1][1]
        node = None
        if parent is not None and tag not in DROP and tag not in VOID - {"br"}:
            safe = {}
            if tag in {"td", "th"}:
                for name, value in attrs:
                    if name in {"colspan", "rowspan"} and value and re.fullmatch(r"[1-9][0-9]?", value):
                        safe[name] = value
            self.stripped |= tag not in TAGS or len(safe) != len(attrs)
            node = Node(tag if tag in TAGS else "", attrs=safe)
            parent.children.append(node)
        elif parent is not None:
            self.stripped = True
        if tag not in VOID:
            self.stack.append((tag, node))

    def handle_startendtag(self, tag, attrs):
        self.handle_starttag(tag, attrs)
        if tag not in VOID:
            self.handle_endtag(tag)

    def handle_endtag(self, tag):
        if tag in VOID:
            return
        if len(self.stack) == 1 or tag != self.stack[-1][0]:
            raise ValueError(f"Myna emitted mismatched HTML end tag: {tag}")
        self.stack.pop()

    def handle_data(self, data):
        parent = self.stack[-1][1]
        if parent is not None:
            parent.children.append(data)


def normalized(text):
    return " ".join(text.split())


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def digest(data):
    return sha256(data).hexdigest()


def block_id(index, key):
    if type(key) is not int or key < 0:
        raise ValueError("Invalid parser block ID")
    return f"p{index + 1}-b{key}"


def validated_box(box, width, height):
    if (not isinstance(box, list) or len(box) != 4
            or not all(isinstance(value, (int, float)) and math.isfinite(value) for value in box)):
        return None
    x0, y0, x1, y1 = box
    if 0 <= x0 < x1 <= width and 0 <= y0 < y1 <= height:
        return box
    return None


def assign_blocks(index, page, root):
    """Associate identical, unambiguous fragment text with an emitted Myna block."""
    by_line = {line["id"]: line for line in page["lines"]}
    by_text = {}
    records = {}
    for block in page["blocks"]:
        key = block_id(index, block["id"])
        if key in records:
            raise ValueError("duplicate parser block ID")
        content = Fragment(block["html"]).root.text() if block.get("html") else block["text"]
        origins = sorted({by_line[line]["source"] for line in block["lines"]})
        bounds = validated_box(block["box"]["px"], page["width"], page["height"])
        records[key] = {
            "page_index": index, "parser_block_id": block["id"], "role": block["label"],
            "text": normalized(content), "origins": origins, "bounds_px": bounds,
            "reading_target": None, "disposition": "unmatched",
        }
        if normalized(content):
            by_text.setdefault(normalized(content), []).append(key)

    candidates = {}

    def collect(node):
        if node.tag in {"p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "table", "pre", "blockquote"}:
            candidates.setdefault(normalized(node.text()), []).append(node)
            # The table has a single source block even though it has many cells.
            return
        for child in node.children:
            if isinstance(child, Node):
                collect(child)

    collect(root)
    nodes = {}
    for value, ids in by_text.items():
        matches = candidates.get(value, [])
        if len(ids) == len(matches) == 1:
            key, node = ids[0], matches[0]
            node.attrs["id"] = key
            nodes[key] = node
            records[key].update(reading_target=key, disposition="shown")
            if node.tag == "li" and node.children and isinstance(node.children[0], str):
                first = node.children[0]
                if first.startswith("• "):
                    node.children[0] = first[2:]
    return records, nodes


def png(image):
    stream = BytesIO()
    image.save(stream, "PNG", optimize=True)
    value = stream.getvalue()
    if len(value) > 768 * 1024:
        raise ValueError("A source preview is above the 768 KiB prototype limit")
    return value


def preview(pdf, index):
    with closing(pdf[index]) as page:
        width, height = page.get_size()
        if not all(math.isfinite(side) and side > 0 for side in (width, height)):
            raise ValueError("Invalid source page dimensions")
        with closing(page.render(scale=min(2, 960 / max(width, height)))) as image:
            return image.to_pil().convert("L"), (width, height)


def embedded_image(data, alt):
    encoded = base64.b64encode(data).decode("ascii")
    return f'<img src="data:image/png;base64,{encoded}" alt="{escape(alt)}">'


def source_link(index, text=None):
    number = index + 1
    return f'<a href="#source-page-{number}">{escape(text or f"Source page {number}")}</a>'


def document(title, language, direction, body, *, style=STYLE):
    return (
        f'<!doctype html><html lang="{language}" dir="{direction}"><head><meta charset="utf-8">'
        '<meta name="viewport" content="width=device-width, initial-scale=1">'
        f'<title>{escape(title)}</title><style>{style}</style></head><body>{body}</body></html>\n'
    )


def note(text):
    return '<aside lang="en" dir="ltr" translate="no"><p>' + escape(text) + "</p></aside>"


def compare(title, pages):
    images = "".join(
        f'<p><a href="original.pdf#page={number}">Open PDF page {number}</a></p>'
        f'<img src="source-page-{number}.png" alt="Original PDF page {number}">'
        for number in range(1, pages + 1)
    )
    parts = [f'<h1>{escape(title)}</h1><main><section><h2>Original PDF</h2><div>{images}</div></section>']
    for label, filename in [
        ("Current Papercut extraction", "current.html"),
        ("Filtered Myna layout", "myna.html"),
        ("Papercut reading copy after import", "comparison-copy.html"),
    ]:
        parts.append(f'<section><h2>{label}</h2><iframe title="{label}" src="{filename}" sandbox></iframe></section>')
    parts.append("</main>")
    return document(title, "en", "ltr", "".join(parts), style="""
body {font: 1rem system-ui, sans-serif; margin: 1rem}
main {display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 19rem), 1fr)); gap: 1rem}
h2 {font-size: 1rem}
main section {min-width: 0}
section div, iframe {width: 100%; height: 72vh; min-height: 24rem; border: 1px solid #888; overflow: auto; box-sizing: border-box}
img {max-width: 100%; height: auto}
""")


def read_conversion(folder, pdf_hash, count):
    conversion = read(folder / "manifest.json")
    source = conversion["source"]
    runtime = conversion["runtime"]
    same_pdf = source["sha256_before"] == pdf_hash == source["sha256_after"]
    pinned_model = conversion["myna_version"] == "1.0.0" and conversion["model"] == MODEL
    fallback_only = runtime["native_loaded"] in (None, []) and not runtime["native_requested"]
    if not (same_pdf and pinned_model and fallback_only):
        raise ValueError("Conversion does not match this source PDF and fallback model")
    if count != conversion["document_pages"]:
        raise ValueError("Conversion does not have a matching PDF page count")
    expected = [entry["index"] for entry in conversion["pages"]]
    if expected != list(range(len(expected))) or len(expected) > count:
        raise ValueError("Conversion page indices are invalid")
    parsed = {}
    for index in expected:
        data = read(folder / f"page-{index + 1:04}/page.json")
        if data["index"] != index or not all(
            isinstance(data[key], (int, float)) and math.isfinite(data[key]) and data[key] > 0
            for key in ("width", "height")
        ):
            raise ValueError("Conversion page metadata is invalid")
        parsed[index] = data
    return conversion, parsed


def audited_node(item, nodes):
    key = item["block"]
    node = nodes.get(key)
    if not node or normalized(node.text()) != item["text"]:
        raise ValueError(f"Source review no longer matches {key}")
    return node


def reviewed_changes(review, records, nodes, roots, images, dimensions):
    following = {}
    for item in review.get("furniture", []):
        node = audited_node(item, nodes)
        node.tag, node.children = "", []
        records[item["block"]].update(reading_target=None, disposition="source-preview-only")

    join = review.get("join")
    if join:
        first, second = (audited_node(item, nodes) for item in join)
        left, right = (item["block"] for item in join)
        first_page, next_page = (records[key]["page_index"] for key in (left, right))
        if first.tag != second.tag or first.tag != "p" or next_page != first_page + 1:
            raise ValueError("A reviewed join needs two paragraphs on successive pages")
        first.children.append(" " + normalized(second.text()))
        second.tag, second.children = "", []
        records[left]["disposition"] = "joined-paragraph"
        records[right].update(reading_target=left, disposition="joined-into-previous-page")
        following[left] = (
            '<nav lang="en" dir="ltr" translate="no"><p>Joined paragraph sources '
            + source_link(first_page) + " · " + source_link(next_page) + "</p></nav>"
        )

    figures = {}
    for figure in review.get("figures", []):
        index = figure["page_index"]
        caption = audited_node(figure["caption"], nodes)
        if caption not in roots[index].children:
            raise ValueError("Reviewed figure caption is not at page level")
        width, height = dimensions[index]
        box = validated_box(figure["bounds_pdf_points"], width, height)
        if not box:
            raise ValueError("Reviewed figure crop lies outside the source page")
        image = images[index]
        crop = image.crop(tuple(round(value * (image.width / width if axis % 2 == 0 else image.height / height))
                                for axis, value in enumerate(box)))
        data = png(crop)
        caption.tag = "figcaption"
        figures[figure["caption"]["block"]] = {
            "data": data, "alt": figure["alt"], "page_index": index, "bounds_pdf_points": box,
            "sha256": digest(data), "provenance": "reviewed fixture crop",
        }
    return following, figures


def build(pdf_path, conversion_path, baseline, review, out):
    language, direction = review["lang"], review["dir"]
    if not re.fullmatch(r"[a-zA-Z0-9-]{1,32}", language) or direction not in {"ltr", "rtl", "auto"}:
        raise ValueError("Invalid language or direction")
    if not 0 < pdf_path.stat().st_size <= MAX_PDF_BYTES:
        raise ValueError("Source PDF must be at most 64 MiB")
    source = pdf_path.read_bytes()
    source_hash = digest(source)
    if review.get("sha256") not in (None, source_hash):
        raise ValueError("Review annotations are for another PDF")
    with closing(pdfium.PdfDocument(source)) as pdf:
        count = len(pdf)
        if not 0 < count <= MAX_PAGES:
            raise ValueError("Reading copy prototype supports at most 12 source pages")
        conversion, parsed = read_conversion(conversion_path, source_hash, count)
        snapshots = [preview(pdf, index) for index in range(count)]

    images, dimensions = zip(*snapshots)
    roots, raw, notes, records, nodes = {}, [], {}, {}, {}
    for index in range(count):
        notes[index] = list(review.get("page_notes", {}).get(str(index), []))
        if index not in parsed:
            roots[index] = Node("")
            continue
        data = parsed[index]
        fragment = Fragment(data["html"])
        raw.append(fragment.root.html())
        roots[index] = fragment.root
        if fragment.stripped:
            notes[index].append("Unsupported parser markup was removed. See the source preview.")
        if not normalized(fragment.root.text()):
            notes[index].append("The parser returned no readable text on this page.")
        notes[index].extend(conversion["pages"][index]["notes"])
        mapped, page_nodes = assign_blocks(index, data, fragment.root)
        if any(block["label"] in {"figure", "equation"} for block in data["blocks"]):
            notes[index].append("Verify equations and graphics using this page's source preview.")
        assigned_lines = {line for block in data["blocks"] for line in block["lines"]}
        if any(line["id"] not in assigned_lines for line in data["lines"]):
            notes[index].append("Some recognized lines are outside the parser's reading order. Verify the source page.")
        if any(record["disposition"] == "unmatched" and record["text"] for record in mapped.values()):
            notes[index].append("Some parser blocks have only a page-level source link.")
        records.update(mapped)
        nodes.update(page_nodes)
    following, figures = reviewed_changes(review, records, nodes, roots, images, dimensions)
    if direction == "rtl":
        for node in nodes.values():
            if node.tag in {"p", "li", "h1", "h2", "h3"}:
                node.attrs["dir"] = "auto"

    missing = sorted(set(range(count)) - parsed.keys())
    status = "partial" if missing or conversion["status"] != "complete" else "needs-review"
    if status == "partial":
        state_message = "Partial conversion. Some source pages have no reconstructed text."
    else:
        state_message = "Experimental reading copy. Check uncertain text and numbers against the source previews."
    body = ["<main>", note(state_message)]
    row_info, pngs = [], {}
    for index in range(count):
        number = index + 1
        body.append(f'<section id="reading-page-{number}">')
        body.append('<nav lang="en" dir="ltr" translate="no"><p>' + source_link(index) + "</p></nav>")
        if index in missing:
            body.append(note(f"Source page {number} was not processed. Open the source preview above."))
        for warning in notes[index]:
            body.append(note(warning))
        for child in roots[index].children:
            if isinstance(child, str):
                body.append(escape(child))
                continue
            key = child.attrs.get("id")
            if child.tag == "table":
                body.append(note("Review this table's values against the source."))
            if key in figures:
                figure = figures[key]
                body.append("<figure>" + embedded_image(figure["data"], figure["alt"]) + child.html() + "</figure>")
            else:
                body.append(child.html())
            body.append(following.get(key, ""))
        body.append("</section>")

        data = png(images[index])
        pngs[f"source-page-{number}.png"] = data
        parser_page = parsed.get(index)
        row_info.append({
            "index": index, "source_target": f"source-page-{number}", "reading_target": f"reading-page-{number}",
            "status": "needs-review" if parser_page else "unprocessed",
            "preview_sha256": digest(data), "pdf_size_points": dimensions[index],
            "parser_page": ({key: parser_page[key] for key in ("width", "height", "rotation", "source")}
                            if parser_page else None),
            "notes": notes[index],
        })
    for index in range(count):
        number = index + 1
        body.append(
            f'<section id="source-page-{number}" lang="en" dir="ltr" translate="no">'
            f'<h2>Source PDF page {number}</h2>'
            + embedded_image(pngs[f"source-page-{number}.png"], f"Original PDF page {number}")
            + f'<p><a href="#reading-page-{number}">Back to reading page {number}</a></p></section>'
        )
    body.append("</main>")
    title = review.get("title", pdf_path.stem)
    exported = document(title, language, direction, "\n".join(body)).encode("utf-8")
    if len(exported) > MAX_HTML_BYTES:
        raise ValueError("Standalone HTML exceeds the prototype's 20 MiB limit")
    evidence = {
        "version": 1, "source": {"file": "original.pdf", "name": pdf_path.name, "sha256": source_hash,
                                  "pages": count},
        "engine": {"version": conversion["myna_version"], "model": conversion["model"], "native_helpers": False},
        "status": status, "conversion_status": conversion["status"], "unprocessed_pages": missing,
        "pages": row_info, "coordinate_frame": "Myna page pixels, top-origin. Each page records its own dimensions and rotation.",
        "blocks": records, "figures": [{key: value for key, value in figure.items() if key != "data"}
                                       for figure in figures.values()],
        "reading_html_sha256": digest(exported),
    }
    current = Fragment(baseline.read_text(encoding="utf-8")).root.html()
    if out.exists():
        raise FileExistsError(f"Use a fresh output folder: {out}")
    out.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=out.parent, prefix=".reading-copy-") as folder:
        staging = Path(folder)
        (staging / "original.pdf").write_bytes(source)
        (staging / "reading.html").write_bytes(exported)
        (staging / "provenance.json").write_text(json.dumps(evidence, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        (staging / "myna.html").write_text(document(title, language, direction, "\n".join(raw)), encoding="utf-8")
        (staging / "current.html").write_text(document(title, language, direction, current), encoding="utf-8")
        (staging / "review.html").write_text(compare(title, count), encoding="utf-8")
        for name, data in pngs.items():
            (staging / name).write_bytes(data)
        if digest(pdf_path.read_bytes()) != source_hash:
            raise ValueError("Source changed while building the reading copy")
        staging.rename(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pdf", type=Path)
    parser.add_argument("--conversion", type=Path, required=True, help="Stage 1 conversion directory")
    parser.add_argument("--baseline", type=Path, required=True, help="Stage 3 escaped plain HTML for comparison")
    parser.add_argument("--review", type=Path, required=True, help="language, direction and reviewed source notes")
    parser.add_argument("--out", type=Path, required=True, help="fresh directory")
    args = parser.parse_args()
    build(args.pdf, args.conversion, args.baseline, read(args.review), args.out)


if __name__ == "__main__":
    main()
