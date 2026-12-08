"""Bake a seamless, repeating version of the app's dot wave for the Cast receiver.

Intent: the TV scrolls the wave left to right forever, so the image must tile
with no seam; the app's own SVG ends differently on each side and cannot. The
Chromecast's CPU is also weak, so the receiver gets ready-made images instead
of rasterizing a 2,500-circle SVG.

Flow: read the app SVG's 31 rows of dots (back to front) and keep, per row,
its dot radius, peak opacity, dot spacing, vertical range and where its trough
sits (the trough moves right with depth, which gives the 3D twist). Redraw each
row as one cosine period across the image width, with the spacing rounded so a
whole number of dots fits, wrapping dots that cross an edge. Fade the dots
out toward the top of the tile, where the passage sits, so the receiver needs
no separate fade layer (one less full-screen blend per frame). Draw 3x
supersampled in each theme's accent at the app's wave opacity (App.css: 0.56
dark, 0.68 light), downscale, flatten onto the theme background and save as
lossless wave-<theme>.webp (lossy WebP smears 2-px dots).

Example (rerun after the app wave or receiver colors change):
    python3 -I scripts/cast/receiver-wave.py \\
        src/assets/desktop-dot-wave.svg site/cast/receiver
"""
import math
import re
import statistics
import sys

from PIL import Image, ImageChops, ImageDraw

# theme: (accent, background, wave opacity); must match receiver.css.
THEMES = {
    'dark': ((0x81, 0x8C, 0xF8), (0x0F, 0x17, 0x2A, 255), 0.56),
    'light': ((0x4F, 0x46, 0xE5), (0xF8, 0xFA, 0xFC, 255), 0.68),
}
# One tile is drawn ~1485 CSS px wide at 1.5x device pixels (1080p Chromecast):
# ~2230 px. Bake wider so it is never upscaled.
OUT_WIDTH = 2560
SUPERSAMPLE = 3
# Dots are hidden above this fraction of the tile height and full below the
# second; smoothstep between. The tile's top half sits behind the passage.
FADE = (0.15, 0.75)


def rows_of(svg: str) -> list[list[tuple[float, float, float, float]]]:
    """Split the SVG's circles into rows: a row restarts when x goes back left.

    Example: the app's desktop wave gives 31 rows of 58-87 (x, y, r, opacity).
    """
    circles = [
        tuple(float(value or 1) for value in match)
        for match in re.findall(r'<circle cx="([\d.]+)" cy="([\d.]+)" r="([\d.]+)"(?: opacity="([\d.]+)")?', svg)
    ]
    rows, row = [], []
    for circle in circles:
        if row and circle[0] < row[-1][0]:
            rows.append(row)
            row = []
        row.append(circle)
    rows.append(row)
    return rows


def periodic_dots(svg: str) -> tuple[float, float, list[tuple[float, float, float, float]]]:
    """The repeating wave in SVG units: (width, height, dots as x, y, r, opacity).

    Trough positions are fitted with a straight line over the rows whose
    deepest point is inside the image (front rows dip off its left edge).
    Example: the desktop wave → (1760, 560, ~2,500 dots), every row periodic.
    """
    width, height = map(float, re.search(r'viewBox="0 0 ([\d.]+) ([\d.]+)"', svg).groups())
    rows = rows_of(svg)
    troughs = []
    for k, row in enumerate(rows):
        deepest = max(row, key=lambda dot: dot[1])
        if deepest[0] > width * 0.25:
            troughs.append((k, deepest[0]))
    mean_k = statistics.mean(k for k, _ in troughs)
    mean_x = statistics.mean(x for _, x in troughs)
    slope = sum((k - mean_k) * (x - mean_x) for k, x in troughs) / sum((k - mean_k) ** 2 for k, _ in troughs)
    dots = []
    for k, row in enumerate(rows):
        xs = [dot[0] for dot in row]
        ys = [dot[1] for dot in row]
        spacing = statistics.median(b - a for a, b in zip(xs, xs[1:]))
        count = max(1, round(width / spacing))
        middle, amplitude = (max(ys) + min(ys)) / 2, (max(ys) - min(ys)) / 2
        trough = mean_x + slope * (k - mean_k)
        radius, opacity = row[0][2], max(dot[3] for dot in row)
        for n in range(count):
            x = n * width / count
            y = middle + amplitude * math.cos(2 * math.pi * (x - trough) / width)
            dots.append((x, y, radius, opacity))
    return width, height, dots


def fade_mask(size: tuple[int, int]) -> Image.Image:
    """Vertical alpha mask: 0 above FADE[0] of the height, 255 below FADE[1].

    Example: fade_mask((2560, 815)) is black in rows 0-122, white from row 611.
    """
    width, height = size
    mask = Image.new('L', (1, height))
    for y in range(height):
        t = min(1.0, max(0.0, (y / height - FADE[0]) / (FADE[1] - FADE[0])))
        mask.putpixel((0, y), round(255 * t * t * (3 - 2 * t)))
    return mask.resize(size)


def bake(source: str, target: str, accent, background, wave_opacity: float) -> None:
    """Rasterize the repeating wave from the SVG at `source` into the WebP at `target`.

    Example: bake('src/assets/desktop-dot-wave.svg', 'wave-dark.webp',
    *THEMES['dark']) writes a 2560x815 tile and prints the dot count and size.
    """
    width, height, dots = periodic_dots(open(source, encoding='utf-8').read())
    scale = OUT_WIDTH / width * SUPERSAMPLE
    tile = round(width * scale)
    image = Image.new('RGBA', (tile, round(height * scale)), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    for x, y, r, opacity in dots:
        alpha = round(255 * opacity * wave_opacity)
        for shift in (-tile, 0, tile):  # wrap dots that cross an edge
            cx, cy, radius = x * scale + shift, y * scale, r * scale
            draw.ellipse((cx - radius, cy - radius, cx + radius, cy + radius), fill=(*accent, alpha))
    image = image.resize((OUT_WIDTH, round(height * OUT_WIDTH / width)), Image.LANCZOS)
    image.putalpha(ImageChops.multiply(image.getchannel('A'), fade_mask(image.size)))
    flat = Image.alpha_composite(Image.new('RGBA', image.size, background), image).convert('RGB')
    flat.save(target, 'WEBP', lossless=True, quality=100, method=6)
    print(target, len(dots), flat.size)


if __name__ == '__main__':
    for name, colors in THEMES.items():
        bake(sys.argv[1], f'{sys.argv[2]}/wave-{name}.webp', *colors)
