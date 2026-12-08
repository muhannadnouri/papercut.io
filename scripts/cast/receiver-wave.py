"""Bake the app's dot wave into an opaque WebP for the Cast receiver.

Intent: the Chromecast's CPU is weak, so the receiver shows a ready-made
image instead of rasterizing a 2,500-circle SVG mask the way the app does.

Flow: parse each <circle> from the app SVG, draw it 3x supersampled in the
receiver accent (#818cf8) at the app's dark-theme wave opacity (0.56),
downscale to 1920 px wide, flatten onto the receiver background (#0f172a)
and save as WebP.

Example (rerun after the app wave or receiver colors change):
    python3 -I scripts/cast/receiver-wave.py \
        src/assets/desktop-dot-wave.svg site/cast/receiver/wave.webp
"""
import re
import sys

from PIL import Image, ImageDraw

ACCENT = (0x81, 0x8C, 0xF8)
BACKGROUND = (0x0F, 0x17, 0x2A, 255)
WAVE_OPACITY = 0.56
OUT_WIDTH = 1920
SUPERSAMPLE = 3


def bake(source: str, target: str) -> None:
    """Rasterize the SVG at `source` into the opaque WebP at `target`.

    Example: bake('src/assets/desktop-dot-wave.svg', 'wave.webp') writes a
    1920x610 image and prints the circle count and size.
    """
    svg = open(source, encoding='utf-8').read()
    width, height = map(float, re.search(r'viewBox="0 0 ([\d.]+) ([\d.]+)"', svg).groups())
    scale = OUT_WIDTH / width * SUPERSAMPLE
    image = Image.new('RGBA', (round(width * scale), round(height * scale)), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    circles = re.findall(r'<circle cx="([\d.]+)" cy="([\d.]+)" r="([\d.]+)"(?: opacity="([\d.]+)")?', svg)
    for cx, cy, r, opacity in circles:
        x, y, radius = (float(value) * scale for value in (cx, cy, r))
        alpha = round(255 * float(opacity or 1) * WAVE_OPACITY)
        draw.ellipse((x - radius, y - radius, x + radius, y + radius), fill=(*ACCENT, alpha))
    image = image.resize((OUT_WIDTH, round(height * OUT_WIDTH / width)), Image.LANCZOS)
    flat = Image.alpha_composite(Image.new('RGBA', image.size, BACKGROUND), image).convert('RGB')
    flat.save(target, 'WEBP', quality=82, method=6)
    print(len(circles), flat.size)


if __name__ == '__main__':
    bake(sys.argv[1], sys.argv[2])
