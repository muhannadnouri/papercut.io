"""Create a small repeatable native/scan/hybrid smoke PDF from repository fixtures."""

import argparse
from contextlib import closing
from io import BytesIO
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont
import pypdfium2 as pdfium


ROOT = Path(__file__).resolve().parents[2]
NATIVE = ROOT / "scripts/fixtures/pdf/extraction-inline-columns.pdf"
SCAN = ROOT / "docs/fixtures/screenshots/East Pier Scan.pdf"


def build(out):
    with closing(pdfium.PdfDocument(NATIVE)) as native, closing(pdfium.PdfDocument(SCAN)) as scan:
        with closing(pdfium.PdfDocument.new()) as hybrid, closing(pdfium.PdfDocument.new()) as smoke:
            hybrid.import_pages(native, pages=[0])
            with closing(hybrid[0]) as page:
                image = Image.new("RGB", (1040, 260), "white")
                pen = ImageDraw.Draw(image)
                font = ImageFont.load_default(size=49)
                pen.text((38, 42), "Raster cargo list", font=font, fill="black")
                pen.text((38, 128), "Delivery reference FP 2048", font=font, fill="black")
                # Store the scan in the lower half of the native page.
                with BytesIO() as jpeg:
                    image.save(jpeg, format="JPEG", quality=95)
                    jpeg.seek(0)
                    obj = pdfium.PdfImage.new(hybrid)
                    obj.load_jpeg(jpeg, inline=True, autoclose=False)
                    obj.set_matrix(pdfium.PdfMatrix(410, 0, 0, 102.5, 72, 150))
                    page.insert_obj(obj)
                    page.gen_content()
            for _ in range(2):
                for source in (native, scan, hybrid):
                    smoke.import_pages(source, pages=[0])
            # Exclusive creation keeps the fixture generator from overwriting any PDF.
            with out.open("xb") as stream:
                smoke.save(stream)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    build(parser.parse_args().out)


if __name__ == "__main__":
    main()
