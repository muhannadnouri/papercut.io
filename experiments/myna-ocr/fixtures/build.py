"""Build and verify the frozen Myna fixture corpus without running OCR."""

import argparse
import base64
from contextlib import closing
from hashlib import file_digest
from html import escape
from io import BytesIO
import json
from pathlib import Path
from random import Random
from shutil import copyfile

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont, ImageOps
import pypdfium2 as pdfium
from reportlab.lib.styles import ParagraphStyle
from reportlab.lib.utils import ImageReader
from reportlab.lib.pdfencrypt import StandardEncryption
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.pdfgen.canvas import Canvas
from reportlab.platypus import Paragraph


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
LATIN = (432, 576)
ARABIC = (864, 1152)
PASSWORD = "papercut-fixture"
FIGURE = (("dawn", 22), ("noon", 37), ("dusk", 55))


def sha256(path):
    with path.open("rb") as source:
        return file_digest(source, "sha256").hexdigest()


def inline(text, attributes):
    result = escape(text)
    for tag, word in attributes.get("emphasis", {}).items():
        word = escape(word)
        result = result.replace(word, f"<{tag}>{word}</{tag}>", 1)
    return result


def figure_png():
    image = Image.new("RGB", (280, 120), "white")
    draw = ImageDraw.Draw(image)
    draw.line((10, 102, 270, 102), fill="black", width=2)
    for i, (_, bar) in enumerate(FIGURE):
        x = 28 + i * 85
        draw.rectangle((x, 102 - int(1.55 * bar), x + 42, 102), fill="#28699d")
    stream = BytesIO()
    image.save(stream, format="PNG")
    return base64.b64encode(stream.getvalue()).decode("ascii")


def reference_html(path, document):
    language = document["language"]
    blocks = [block for page in document["pages"] for block in page if block[1] not in ("header", "footer")]
    fragments = []
    i = 0
    while i < len(blocks):
        key, role, content, *meta = blocks[i]
        attrs = meta[0] if meta else {}
        if role == "p" and i + 1 < len(blocks) and blocks[i + 1][0] == key:
            content += " " + blocks[i + 1][2]
            i += 1
        if role == "list":
            fragments.append("<ul>" + "".join(f"<li>{escape(item)}</li>" for item in content) + "</ul>")
        elif role == "table":
            rows = []
            for row in content:
                cells = []
                for tag, value, *span in row:
                    spans = f' rowspan="{span[0]}" colspan="{span[1]}"' if span else ""
                    cells.append(f"<{tag}{spans}>{escape(value)}</{tag}>")
                rows.append("<tr>" + "".join(cells) + "</tr>")
            header_rows = 2 if len(content[0][0]) > 2 else 1
            fragments.append("<table><thead>" + "".join(rows[:header_rows]) + "</thead><tbody>"
                             + "".join(rows[header_rows:]) + "</tbody></table>")
        elif role == "figure":
            caption = escape(blocks[i + 1][2])
            alt = escape(attrs["alt"])
            fragments.append(f'<figure><img alt="{alt}" src="data:image/png;base64,{figure_png()}">'
                             f"<figcaption>{caption}</figcaption></figure>")
            i += 1
        elif role == "footnote":
            note = escape(content)
            fragments.append(f'<aside id="{key}" role="doc-footnote" epub:type="footnote"><p>{note}</p></aside>')
        else:
            body = inline(content, attrs)
            body = body.replace("[1]", '<a href="#note-1" role="doc-noteref">[1]</a>')
            tag = "p" if role == "equation" else role
            fragments.append(f"<{tag}>{body}</{tag}>")
        i += 1
    title = escape(next(block[2] for block in blocks if block[1] == "h1"))
    lines = [f'<!doctype html><html lang="{language}"><head><meta charset="utf-8"><title>{title}</title>',
             "</head><body>", *fragments, "</body></html>"]
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def pdf_canvas(path, size=LATIN, **options):
    return Canvas(str(path), pagesize=size, invariant=1, pageCompression=1, **options)


def raster_pdf(path, images, size=LATIN, rotation=0, misleading=None, credit=None):
    canvas = pdf_canvas(path, size[::-1] if rotation in (90, 270) else size)
    if credit:
        canvas.setAuthor(credit["author"])
        canvas.setSubject(credit["subject"])
    for image in images:
        canvas.setPageRotation(rotation)
        canvas.drawImage(ImageReader(image), 0, 0, *size)
        if misleading:
            text = canvas.beginText(38, size[1] - 100)
            text.setFont("Atkinson", 11)
            text.setTextRenderMode(3)
            text.textLines(misleading)
            canvas.drawText(text)
        canvas.showPage()
    canvas.save()


def paragraph(canvas, content, style, x, y, width):
    block = Paragraph(content, style)
    _, height = block.wrap(width, LATIN[1])
    block.drawOn(canvas, x, y - height)
    return height


def table(canvas, rows, x, y, width):
    columns = sum(cell[3] if len(cell) > 2 else 1 for cell in rows[0])
    first = width * 0.46
    widths = [first, *[(width - first) / (columns - 1)] * (columns - 1)]
    occupied = set()
    for row_index, row in enumerate(rows):
        column = 0
        for tag, text, *span in row:
            while (row_index, column) in occupied:
                column += 1
            rowspan, colspan = span or (1, 1)
            for r in range(row_index, row_index + rowspan):
                for c in range(column, column + colspan):
                    occupied.add((r, c))
            left = x + sum(widths[:column])
            top = y - row_index * 23
            canvas.rect(left, top - 23 * rowspan, sum(widths[column:column + colspan]), 23 * rowspan)
            canvas.setFont("Atkinson-Bold" if tag == "th" else "Atkinson", 10)
            canvas.drawString(left + 6, top - 15, text)
            column += colspan
    return 23 * len(rows)


def latin_pdf(path, document, raster_text=False, encrypted=False):
    options = {"encrypt": StandardEncryption(PASSWORD, ownerPassword="fixture-owner",
               strength=128)} if encrypted else {}
    canvas = pdf_canvas(path, **options)
    body = ParagraphStyle("body", fontName="Atkinson", fontSize=12, leading=17)
    heading = ParagraphStyle("heading", fontName="Atkinson-Bold", fontSize=21, leading=26)
    subheading = ParagraphStyle("subheading", fontName="Atkinson-Bold", fontSize=14, leading=18)
    small = ParagraphStyle("small", fontName="Atkinson", fontSize=9, leading=13)
    page_boxes = []
    for page in document["pages"]:
        y = 532
        column_top = None
        active_column = None
        boxes = {}
        for key, role, content, *meta in page:
            attrs = meta[0] if meta else {}
            left, width = 36, 360
            column = attrs.get("column")
            if column:
                if column != active_column:
                    column_top = y if column_top is None else column_top
                    y = column_top
                    active_column = column
                left, width = (36 if column == "left" else 225), 171
            top = y
            if role == "footer":
                top = 29
                height = paragraph(canvas, escape(content), small, left, top, width)
            elif raster_text and attrs.get("source") == "raster":
                stamp = Image.new("L", (720, 54), 246)
                pen = ImageDraw.Draw(stamp)
                pen.text((16, 0), content, fill=18, font=ImageFont.truetype(str(FONTS["Atkinson"]), 36))
                height = 27
                canvas.drawImage(ImageReader(stamp), left, top - height, width, height)
            elif role == "table":
                height = table(canvas, content, left, top, width)
            elif role == "list":
                height = 0
                for text in content:
                    height += paragraph(canvas, "• " + escape(text), body, left + 14, top - height, width - 14)
            elif role == "figure":
                height = 105
                width = 250
                canvas.line(left, top - 100, left + width, top - 100)
                for i, (_, bar) in enumerate(FIGURE):
                    canvas.setFillColorRGB(0.16, 0.41, 0.62)
                    canvas.rect(left + 17 + i * 78, top - 100, 41, bar * 1.55, fill=1, stroke=0)
                canvas.setFillColorRGB(0, 0, 0)
            else:
                style = {"h1": heading, "h2": subheading, "header": small, "caption": small,
                         "footnote": small}.get(role, body)
                height = paragraph(canvas, inline(content, attrs), style, left, top, width)
            assert top - height > (0 if role == "footer" else 45), f"content overflow in {path.name}"
            boxes[key] = [left, LATIN[1] - top, left + width, LATIN[1] - top + height]
            y -= height + 13
        page_boxes.append(boxes)
        canvas.showPage()
    canvas.save()
    return page_boxes


def pdf_rasters(path):
    images = []
    with closing(pdfium.PdfDocument(path)) as pdf:
        for index in range(len(pdf)):
            with closing(pdf[index]) as page, closing(page.render(scale=2)) as bitmap:
                images.append(bitmap.to_pil().copy().convert("L"))
    return images


def arabic_images(document):
    images, page_boxes = [], []
    for page in document["pages"]:
        image = Image.new("L", ARABIC, 255)
        draw = ImageDraw.Draw(image)
        boxes = {}
        for i, (key, role, content, *meta) in enumerate(page):
            direction = meta[0]["direction"] if meta else "rtl"
            font_file = FONTS["Atkinson"] if key == "latin-control" else FONTS["Noto"]
            font = ImageFont.truetype(str(font_file), 67 if role == "h1" else 48,
                                       layout_engine=ImageFont.Layout.RAQM)
            point = (74 if direction == "ltr" else 790, 90 + 118 * i if role != "footer" else 1000)
            anchor = "lt" if direction == "ltr" else "rt"
            opts = {"font": font, "direction": direction, "anchor": anchor}
            box = draw.textbbox(point, content, **opts)
            assert 0 <= box[0] < box[2] <= ARABIC[0] and 0 <= box[1] < box[3] <= ARABIC[1], (key, box)
            draw.text(point, content, fill=13, **opts)
            boxes[key] = [v / 2 for v in box]
        images.append(image)
        page_boxes.append(boxes)
    return images, page_boxes


def degrade(image, seed, phone=False):
    width, height = image.size
    if phone:
        image = image.transform(image.size, Image.Transform.PERSPECTIVE,
                                (1.03, .075, -27, -.067, 1.11, 22, .000030, -.000062),
                                Image.Resampling.BICUBIC, fillcolor=188)
    else:
        image = image.resize((width * 3 // 5, height * 3 // 5), Image.Resampling.LANCZOS)
        image = image.resize((width, height), Image.Resampling.BICUBIC)
        image = image.rotate(-1.6, Image.Resampling.BICUBIC, fillcolor=229)
    image = image.filter(ImageFilter.GaussianBlur(0.75 if phone else 0.65))
    gradient = Image.linear_gradient("L").rotate(90).resize(image.size)
    shade = gradient.point(lambda value: 220 + value * 35 // 255)
    image = ImageChops.multiply(image.point(lambda value: value * 3 // 4 + 52), shade)
    noise = Image.frombytes("L", image.size, Random(seed).randbytes(width * height))
    noisy = ImageChops.add(image, noise.point(lambda value: value // (13 if phone else 22)), offset=-6)
    stream = BytesIO()
    noisy.save(stream, "JPEG", quality=66 if phone else 55)
    stream.seek(0)
    with Image.open(stream) as compressed:
        return compressed.copy()


FONTS = {
    "Atkinson": ROOT / "public/fonts/reader/atkinson-hyperlegible/AtkinsonHyperlegible-Regular.ttf",
    "Atkinson-Bold": ROOT / "public/fonts/reader/atkinson-hyperlegible/AtkinsonHyperlegible-Bold.ttf",
    "Atkinson-Italic": ROOT / "public/fonts/reader/atkinson-hyperlegible/AtkinsonHyperlegible-Italic.ttf",
    "Noto": ROOT / "public/fonts/reader/noto-naskh-arabic/NotoNaskhArabic.ttf",
}


def build(out, sources, gold):
    for name, source in FONTS.items():
        if name != "Noto":
            pdfmetrics.registerFont(TTFont(name, str(source)))
    pdfmetrics.registerFontFamily("Atkinson", normal="Atkinson", bold="Atkinson-Bold", italic="Atkinson-Italic")
    pdfs = out / "pdf"
    refs = out / "reference"
    pdfs.mkdir()
    refs.mkdir()
    geometry = {}
    for name in ("native-columns", "native-unicode", "east-pier"):
        copyfile(sources[name], pdfs / f"{name}.pdf")
    with Image.open(sources["arabic-source-ocr"]) as image:
        raster_pdf(pdfs / "arabic-source-ocr.pdf", [image.convert("RGB")], size=(480, 66))

    geometry["english-operations"] = latin_pdf(pdfs / "english-operations.pdf", gold["english-operations"])
    english = pdf_rasters(pdfs / "english-operations.pdf")
    raster_pdf(pdfs / "english-operations-scan.pdf", english)
    raster_pdf(pdfs / "english-phone-simulated.pdf", [degrade(english[0], 7231, phone=True)])
    raster_pdf(pdfs / "rotated-scan.pdf", [english[0]], rotation=90)
    raster_pdf(pdfs / "misleading-text.pdf", [english[0]], misleading=(
        "Weekly warehouse bulletin for the central district.\n"
        "The dispatch office published its usual delivery schedule on Monday.\n"
        "Accounting reported that all shipments arrived before noon.\n"
        "Supervisors will review these orders with the evening team."
    ))
    wrap = sources["native-unicode"].read_bytes()
    old = b"<80> <2010> <81> <2011> <82> <D83DDE00>"
    assert wrap.count(old) == 1
    (pdfs / "corrupt-tounicode.pdf").write_bytes(wrap.replace(old, b"<80> <0058> <81> <0058> <82> <00410041>"))
    geometry["hybrid-cargo"] = latin_pdf(pdfs / "hybrid-cargo.pdf", gold["hybrid-cargo"], raster_text=True)
    geometry["academic-columns"] = latin_pdf(pdfs / "academic-columns.pdf", gold["academic-columns"])

    for name in ("arabic-book", "arabic-mixed"):
        images, geometry[name] = arabic_images(gold[name])
        raster_pdf(pdfs / f"{name}.pdf", images)
        if name == "arabic-book":
            raster_pdf(pdfs / "arabic-book-degraded.pdf",
                       [degrade(image, 7110 + i) for i, image in enumerate(images)])

    for name in ("spanish-notice", "french-notice"):
        path = pdfs / f"{name}.pdf"
        geometry[name] = latin_pdf(path, gold[name])
        raster_pdf(pdfs / f"{name}-scan.pdf", pdf_rasters(path))
    for name in ("english-operations", "spanish-notice", "french-notice"):
        reference_html(refs / f"{name}.html", gold[name])

    for name in ("historical-alice", "historical-basmala"):
        with Image.open(sources[name]) as image:
            chart = Image.new("RGB", image.size, "white")
            rgba = image.convert("RGBA")
            chart.paste(rgba, mask=rgba.getchannel("A"))
            raster_pdf(pdfs / f"{name}.pdf", [chart], size=tuple(pixel * .9 for pixel in image.size))
    with Image.open(sources["phone-title-page"]) as image:
        crop = ImageOps.exif_transpose(image).crop((0, 100, 1792, 1010)).convert("RGB")
        raster_pdf(pdfs / "phone-title-page.pdf", [crop], size=(432, 432 * crop.height / crop.width),
                   credit={"author": "Photo by Sgconlaw (Wikimedia Commons), text by Samuel Squire",
                           "subject": ("Cropped from the 2014 iPhone 5 photograph. CC BY-SA 4.0. "
                                       "See the Papercut fixture manifest for source and attribution.")})

    blank = pdf_canvas(pdfs / "blank.pdf")
    blank.showPage()
    blank.save()
    (pdfs / "malformed.pdf").write_bytes(b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog")
    latin_pdf(pdfs / "encrypted.pdf", gold["spanish-notice"], encrypted=True)
    geometry["english-operations-scan"] = geometry["english-operations"]
    geometry["spanish-notice-scan"] = geometry["spanish-notice"]
    geometry["french-notice-scan"] = geometry["french-notice"]
    (refs / "geometry.json").write_text(json.dumps(geometry, indent=2) + "\n", encoding="utf-8")


def load_sources(manifest, archive):
    sources = {}
    for key, spec in manifest["sources"].items():
        source = ROOT / spec["path"] if "path" in spec else archive / spec["filename"]
        if sha256(source) != spec["sha256"]:
            raise ValueError(f"source checksum mismatch for {key}")
        sources[key] = source
    return sources


def validate_pdf(path, spec, gold):
    expected = spec["expected"]
    if expected in ("invalid-pdf", "password-required"):
        detail = "Data format" if expected == "invalid-pdf" else "Incorrect password"
        try:
            with closing(pdfium.PdfDocument(path)):
                raise ValueError(f"expected PDF open failure for {path.name}")
        except pdfium.PdfiumError as error:
            if detail not in str(error):
                raise
        if expected == "invalid-pdf":
            return 0

    password = PASSWORD if expected == "password-required" else None
    with closing(pdfium.PdfDocument(path, password=password)) as pdf:
        pages = spec["pages"]
        document_gold = gold[spec["ground_truth"]]
        assert len(pdf) == len(pages) and spec["language"] == document_gold["language"], spec["id"]
        assert len(set(pages)) == len(pages) and all(0 <= i < len(document_gold["pages"]) for i in pages)
        for index in range(len(pdf)):
            with closing(pdf[index]) as page, closing(page.get_textpage()) as text:
                count = text.count_chars()
                layer = text.get_text_range(0, count) if count else ""
                objects = {obj.type for obj in page.get_objects()}
                rotation = 90 if spec["degradation"] == "rotation-90" else 0
                assert page.get_rotation() == rotation, spec["id"]
                mode = spec["input"]
                if mode == "blank":
                    assert not layer and not objects, spec["id"]
                elif mode == "scan":
                    assert not layer and objects == {pdfium.raw.FPDF_PAGEOBJ_IMAGE}, spec["id"]
                else:
                    assert layer.strip() and pdfium.raw.FPDF_PAGEOBJ_TEXT in objects, spec["id"]
                if mode in ("hybrid", "misleading"):
                    assert pdfium.raw.FPDF_PAGEOBJ_IMAGE in objects, spec["id"]
                if mode == "hybrid":
                    assert "The manifest was signed" in layer and "FP 2048" not in layer
                if mode == "misleading":
                    assert "Weekly warehouse bulletin" in layer and "North Pier Operations" not in layer
                if spec["degradation"] == "corrupt-tounicode":
                    assert "Prefix AA StraightforX" in layer and "😀" not in layer
        return len(pdf)


def verify(out, manifest, gold):
    specs = {spec["path"]: spec for spec in manifest["fixtures"]}
    references = manifest["references"]
    expected = {**{name: spec["sha256"] for name, spec in specs.items()}, **references}
    actual = {path.relative_to(out).as_posix() for path in out.rglob("*") if path.is_file()}
    if actual != expected.keys():
        raise ValueError(f"unexpected or missing corpus paths: {sorted(actual ^ expected.keys())}")
    for name, digest in expected.items():
        if sha256(out / name) != digest:
            raise ValueError(f"fixture checksum mismatch for {name}")
    pages = sum(validate_pdf(out / name, spec, gold) for name, spec in specs.items())

    pdf = out / "pdf"
    scan = pdf_rasters(pdf / "english-operations-scan.pdf")[0]
    rotated = pdf_rasters(pdf / "rotated-scan.pdf")[0]
    false_layer = pdf_rasters(pdf / "misleading-text.pdf")[0]
    assert rotated.size == scan.size[::-1] and rotated.tobytes() == scan.transpose(Image.Transpose.ROTATE_270).tobytes()
    assert false_layer.tobytes() == scan.tobytes()
    clean_wraps = pdf_rasters(pdf / "native-unicode.pdf")
    corrupt_wraps = pdf_rasters(pdf / "corrupt-tounicode.pdf")
    assert [page.tobytes() for page in clean_wraps] == [page.tobytes() for page in corrupt_wraps]
    print(f"Verified {len(specs)} PDFs, {pages} pages including the password control, and {len(references)} references.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sources", type=Path, required=True, help="folder with the external images")
    parser.add_argument("--out", type=Path, required=True, help="fresh corpus directory")
    args = parser.parse_args()
    manifest = json.loads((HERE / "manifest.json").read_text(encoding="utf-8"))
    sources = load_sources(manifest, args.sources)
    gold = json.loads(sources["ground-truth"].read_text(encoding="utf-8"))
    args.out.mkdir(parents=True)
    build(args.out, sources, gold)
    verify(args.out, manifest, gold)


if __name__ == "__main__":
    main()
