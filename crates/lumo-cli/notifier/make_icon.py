"""Draw AppIcon.icns, the notifier's icon, from the site's pixel cat.

Run from the repository root on macOS: python3 crates/lumo-cli/notifier/make_icon.py
"""

import pathlib
import re
import subprocess
import tempfile

from PIL import Image, ImageDraw

HERE = pathlib.Path(__file__).parent
SVG = HERE.parents[2] / "site" / "public" / "cat.svg"
BACKGROUND = (27, 21, 48, 255)


SVG_TEXT = SVG.read_text()
W, H = (int(v) for v in re.search(r'viewBox="0 0 (\d+) (\d+)"', SVG_TEXT).groups())


def cat(scale):
    img = Image.new("RGBA", (W * scale, H * scale), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    for x, y, rw, rh, fill in re.findall(
        r'<rect x="(\d+)" y="(\d+)" width="(\d+)" height="(\d+)" fill="(#[0-9a-f]{6})"', SVG_TEXT
    ):
        x, y, rw, rh = int(x), int(y), int(rw), int(rh)
        draw.rectangle(
            [x * scale, y * scale, (x + rw) * scale - 1, (y + rh) * scale - 1], fill=fill
        )
    return img


def icon(size):
    # macOS icons sit in a rounded square with a margin, about 10% of the canvas.
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    margin = size // 10
    ImageDraw.Draw(img).rounded_rectangle(
        [margin, margin, size - margin - 1, size - margin - 1],
        radius=size // 5,
        fill=BACKGROUND,
    )
    inner = size - 2 * margin
    scale = max(1, int(inner * 0.72) // max(W, H))
    c = cat(scale)
    img.alpha_composite(c, ((size - c.width) // 2, (size - c.height) // 2 + scale // 2))
    return img


with tempfile.TemporaryDirectory() as tmp:
    iconset = pathlib.Path(tmp) / "AppIcon.iconset"
    iconset.mkdir()
    for points in (16, 32, 128, 256, 512):
        icon(points).save(iconset / f"icon_{points}x{points}.png")
        icon(points * 2).save(iconset / f"icon_{points}x{points}@2x.png")
    subprocess.run(
        ["iconutil", "-c", "icns", str(iconset), "-o", str(HERE / "AppIcon.icns")], check=True
    )
