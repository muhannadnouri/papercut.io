"""Bake the app's dot wave into opaque WebPs for the Cast receiver, one per theme.

Intent: the Chromecast's CPU is weak, so the receiver shows a ready-made
image instead of rasterizing a 2,500-circle SVG mask the way the app does.

Flow: for each theme, parse each <circle> from the app SVG, draw it 3x
supersampled in that theme's accent at the app's wave opacity for the theme
(App.css: 0.56 dark, 0.68 light), downscale to 2560 px wide, flatten onto the
receiver background of the theme and save as lossless wave-<theme>.webp (lossy WebP smears 2-px dots).

Example (rerun after the app wave or receiver colors change):
    python3 -I scripts/cast/receiver-wave.py \
        src/assets/desktop-dot-wave.svg site/cast/receiver
"""
import re
import sys

from PIL import Image, ImageDraw

# theme: (accent, background, wave opacity); must match receiver.css.
THEMES = {
    'dark': ((0x81, 0x8C, 0xF8), (0x0F, 0x17, 0x2A, 255), 0.56),
    'light': ((0x4F, 0x46, 0xE5), (0xF8, 0xFA, 0xFC, 255), 0.68),
}
# The receiver draws the layer ~1490 CSS px wide at 1.5x device pixels (1080p
# Chromecast): ~2230 px. Bake wider so it is never upscaled.
OUT_WIDTH = 2560
SUPERSAMPLE = 3


def bake(source: str, target: str, accent, background, wave_opacity: float) -> None:
    """Rasterize the SVG at `source` into the opaque WebP at `target`.

    Example: bake('src/assets/desktop-dot-wave.svg', 'wave-dark.webp',
    *THEMES['dark']) writes a 2560x815 image and prints the circle count and size.
    """
    svg = open(source, encoding='utf-8').read()
    width, height = map(float, re.search(r'viewBox="0 0 ([\d.]+) ([\d.]+)"', svg).groups())
    scale = OUT_WIDTH / width * SUPERSAMPLE
    image = Image.new('RGBA', (round(width * scale), round(height * scale)), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    circles = re.findall(r'<circle cx="([\d.]+)" cy="([\d.]+)" r="([\d.]+)"(?: opacity="([\d.]+)")?', svg)
    for cx, cy, r, opacity in circles:
        x, y, radius = (float(value) * scale for value in (cx, cy, r))
        alpha = round(255 * float(opacity or 1) * wave_opacity)
        draw.ellipse((x - radius, y - radius, x + radius, y + radius), fill=(*accent, alpha))
    image = image.resize((OUT_WIDTH, round(height * OUT_WIDTH / width)), Image.LANCZOS)
    flat = Image.alpha_composite(Image.new('RGBA', image.size, background), image).convert('RGB')
    flat.save(target, 'WEBP', lossless=True, quality=100, method=6)
    print(target, len(circles), flat.size)


if __name__ == '__main__':
    for name, colors in THEMES.items():
        bake(sys.argv[1], f'{sys.argv[2]}/wave-{name}.webp', *colors)
