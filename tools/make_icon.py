"""Draw the Sable app icon and write assets/icon.png, icon.ico and icon.icns.

The mark is the same rounded tile with a brush that sits in Sable's header:
a dark rounded square with a white paintbrush angled down to the left.
Run with Pillow installed:  python tools/make_icon.py
"""
import io
import os
import struct
from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ASSETS = os.path.join(ROOT, "assets")

MASTER = 1024          # final master size
SS = 2                 # supersampling factor while drawing
N = MASTER * SS

TILE_TOP = (38, 34, 34)       # #262222
TILE_BOTTOM = (17, 15, 15)    # #110F0F
EDGE = (66, 60, 60)
INK = (255, 255, 255)


def s(*v):
    return [x * N for x in v]


def disc(d, cx, cy, r, fill):
    d.ellipse(s(cx - r, cy - r, cx + r, cy + r), fill=fill)


def stroke(d, x0, y0, x1, y1, w, fill=INK):
    """A thick line with round caps."""
    dx, dy = x1 - x0, y1 - y0
    ln = (dx * dx + dy * dy) ** 0.5
    nx, ny = -dy / ln * w / 2.0, dx / ln * w / 2.0
    d.polygon(s(x0 + nx, y0 + ny, x1 + nx, y1 + ny, x1 - nx, y1 - ny, x0 - nx, y0 - ny), fill=fill)
    disc(d, x0, y0, w / 2.0, fill)
    disc(d, x1, y1, w / 2.0, fill)


def taper(d, x0, y0, w0, x1, y1, w1, fill=INK, steps=24):
    """A stroke from (x0, y0) width w0 to (x1, y1) width w1."""
    for i in range(steps + 1):
        t = i / steps
        disc(d, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, (w0 + (w1 - w0) * t) / 2.0, fill)


def render_master():
    # Tile with a soft vertical gradient, drawn opaque.
    img = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    grad = Image.new("RGBA", (1, N))
    for y in range(N):
        t = y / (N - 1)
        grad.putpixel((0, y), tuple(int(TILE_TOP[i] + (TILE_BOTTOM[i] - TILE_TOP[i]) * t) for i in range(3)) + (255,))
    grad = grad.resize((N, N))
    mask = Image.new("L", (N, N), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, N - 1, N - 1], radius=int(0.225 * N), fill=255)
    img.paste(grad, (0, 0), mask)

    d = ImageDraw.Draw(img)

    # Hairline edge so the tile reads on dark desktops too.
    d.rounded_rectangle(
        s(0.011, 0.011, 0.989, 0.989), radius=int(0.215 * N),
        outline=EDGE + (255,), width=int(0.012 * N),
    )

    # Brush handle: top-right down toward the centre.
    taper(d, 0.795, 0.205, 0.078, 0.462, 0.538, 0.118)
    # Ferrule (the metal band between handle and bristles).
    stroke(d, 0.392, 0.515, 0.488, 0.611, 0.060)
    # Bristle head: a round belly tapering into a pointed tip at lower-left.
    disc(d, 0.332, 0.668, 0.134, INK)
    taper(d, 0.318, 0.684, 0.222, 0.148, 0.854, 0.034)

    return img.resize((MASTER, MASTER), Image.LANCZOS)


def write_icns(master, path):
    """ICNS with PNG payloads for every size Finder and the Dock ask for."""
    chunks = [
        (b"icp4", 16), (b"icp5", 32), (b"icp6", 64),
        (b"ic07", 128), (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024),
        (b"ic11", 32), (b"ic12", 64), (b"ic13", 256), (b"ic14", 512),
    ]
    body = b""
    for tag, size in chunks:
        buf = io.BytesIO()
        master.resize((size, size), Image.LANCZOS).save(buf, format="PNG", optimize=True)
        data = buf.getvalue()
        body += tag + struct.pack(">I", len(data) + 8) + data
    with open(path, "wb") as f:
        f.write(b"icns" + struct.pack(">I", len(body) + 8) + body)


def main():
    os.makedirs(ASSETS, exist_ok=True)
    master = render_master()
    png_path = os.path.join(ASSETS, "icon.png")
    master.resize((512, 512), Image.LANCZOS).save(png_path, optimize=True)
    # Flat RGBA copy for the ICO so every size is generated from the master.
    ico_sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    master.save(os.path.join(ASSETS, "icon.ico"), format="ICO", sizes=ico_sizes)
    write_icns(master, os.path.join(ASSETS, "icon.icns"))
    # Preview sheet for a quick look at small sizes.
    sheet = Image.new("RGBA", (256 + 128 + 64 + 48 + 32 + 16 + 7 * 24, 280), (240, 240, 240, 255))
    x = 12
    for sz in (256, 128, 64, 48, 32, 16):
        sheet.alpha_composite(master.resize((sz, sz), Image.LANCZOS), (x, (280 - sz) // 2))
        x += sz + 24
    sheet.save(os.path.join(ROOT, "docs", "icon-sizes.png"))
    print("wrote assets/icon.png, assets/icon.ico, assets/icon.icns")


if __name__ == "__main__":
    main()
