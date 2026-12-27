#!/usr/bin/env python3
"""Build assets/app.ico from assets/logo.png.

Recipe (validated 2026-12-27): premultiplied RGBa LANCZOS downscale,
6% transparent margin, alpha floor 16 (removes resampling fringe
specks), BMP/DIB entries below 128px and PNG at 128/256, every
payload < 65,536 bytes (rcedit 2.0.0 truncates its 16-bit group
size field above that). Run from the repo root: python scripts\build_icon.py
"""
import struct
from io import BytesIO
import numpy as np
from PIL import Image

SRC = r"assets\logo.png"
OUT = r"assets\app.ico"
SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
MARGIN = 0.06
ALPHA_FLOOR = 16

im = Image.open(SRC).convert("RGBA")
a = np.array(im)
a[a[..., 3] == 0, :3] = 0
im = Image.fromarray(a, "RGBA")
im = im.crop(im.getchannel("A").getbbox())
sw, sh = im.size


def render(S):
    m = max(1, round(S * MARGIN))
    box = S - 2 * m
    w = box
    h = max(1, round(sh * w / sw))
    if h > box:
        h = box
        w = max(1, round(sw * h / sh))
    small = im.convert("RGBa").resize((w, h), Image.Resampling.LANCZOS).convert("RGBA")
    tile = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    tile.paste(small, ((S - w) // 2, (S - h) // 2))
    b = np.array(tile)
    b[b[..., 3] < ALPHA_FLOOR] = 0
    return Image.fromarray(b, "RGBA")


def payload(tile, S):
    arr = np.array(tile, dtype=np.uint8)
    if S >= 128:
        buf = BytesIO()
        tile.save(buf, format="PNG", optimize=True)
        return buf.getvalue()
    # 32-bpp DIB: BITMAPINFOHEADER + bottom-up BGRA XOR + 1-bpp AND mask.
    xor = np.ascontiguousarray(arr[::-1, :, [2, 1, 0, 3]]).tobytes()
    trans = np.packbits((arr[::-1, :, 3] < 128), axis=1, bitorder="big")
    row = ((S + 31) // 32) * 4
    and_mask = np.zeros((S, row), dtype=np.uint8)
    and_mask[:, :trans.shape[1]] = trans
    and_bytes = and_mask.tobytes()
    header = struct.pack(
        "<IiiHHIIiiII", 40, S, 2 * S, 1, 32, 0,
        len(xor) + len(and_bytes), 0, 0, 0, 0,
    )
    return header + xor + and_bytes


items = [(S, payload(render(S), S)) for S in SIZES]
out = bytearray(struct.pack("<HHH", 0, 1, len(items)))
off = 6 + 16 * len(items)
for S, p in items:
    d = 0 if S == 256 else S
    assert len(p) < 65536, (S, len(p))
    out += struct.pack("<BBBBHHII", d, d, 0, 0, 1, 32, len(p), off)
    off += len(p)
for _, p in items:
    out += p
with open(OUT, "wb") as f:
    f.write(out)
print("wrote", OUT, len(out), "bytes")

# Self-verification (agent's checks): corners transparent, no
# alpha 1-15 specks, >=1px transparent margin at every size.
from io import BytesIO as _B
d = open(OUT, "rb").read()
n = struct.unpack_from("<H", d, 4)[0]
assert n == 9, n
for i in range(n):
    w, h, _, _, planes, bpp, size, off = struct.unpack_from("<BBBBHHII", d, 6 + 16 * i)
    W = w or 256
    p = d[off:off + size]
    is_png = p[:8] == b"\x89PNG\r\n\x1a\n"
    assert bpp == 32 and size < 65536 and is_png == (W >= 128), (W, bpp, size, is_png)
    if is_png:
        img = Image.open(_B(p)).convert("RGBA")
    else:
        one = struct.pack("<HHH", 0, 1, 1) + struct.pack(
            "<BBBBHHII", w, h, 0, 0, planes or 1, bpp, size, 22) + p
        img = Image.open(_B(one)).convert("RGBA")
    al = np.asarray(img)[..., 3]
    assert all(al[y, x] == 0 for y, x in [(0, 0), (0, W - 1), (W - 1, 0), (W - 1, W - 1)]), W
    assert not ((al > 0) & (al < 16)).any(), W
    ys, xs = np.where(al > 0)
    assert xs.min() >= 1 and ys.min() >= 1 and xs.max() <= W - 2 and ys.max() <= W - 2, W
print("ICO PASS", n, len(d))
