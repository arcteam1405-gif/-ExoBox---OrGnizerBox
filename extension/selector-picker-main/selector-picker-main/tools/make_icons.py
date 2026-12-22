#!/usr/bin/env python3
"""Generate the extension's PNG icons.

No third-party dependencies (no Pillow): the script draws directly into an RGBA
pixel buffer and encodes a PNG with the standard library (zlib + struct). It
renders a "picker" mark — a rounded square with a crosshair/target — at each
size Manifest V3 needs.

Usage:
    python tools/make_icons.py

Writes icons/icon16.png, icons/icon48.png and icons/icon128.png.
"""
from __future__ import annotations

import os
import struct
import zlib

# Brand colours (RGBA).
BG = (37, 99, 235, 255)        # indigo/blue background
RING = (255, 255, 255, 255)    # white crosshair ring
DOT = (255, 255, 255, 255)     # centre dot
TRANSPARENT = (0, 0, 0, 0)

SIZES = (16, 48, 128)
ICON_DIR = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "icons")


def _blend(dst, src):
    """Alpha-composite src over dst (both RGBA tuples)."""
    sa = src[3] / 255.0
    if sa >= 1.0:
        return src
    if sa <= 0.0:
        return dst
    da = dst[3] / 255.0
    out_a = sa + da * (1 - sa)
    if out_a == 0:
        return TRANSPARENT
    out = [0, 0, 0, 0]
    for i in range(3):
        out[i] = round((src[i] * sa + dst[i] * da * (1 - sa)) / out_a)
    out[3] = round(out_a * 255)
    return tuple(out)


def make_pixels(size):
    """Return a size*size list of RGBA tuples for the icon."""
    px = [[TRANSPARENT for _ in range(size)] for _ in range(size)]
    cx = cy = (size - 1) / 2.0
    radius = size / 2.0
    corner = size * 0.22  # rounded-corner radius

    ring_r = size * 0.34
    ring_w = max(1.0, size * 0.08)
    dot_r = max(1.0, size * 0.10)
    aa = max(0.75, size / 32.0)  # anti-alias softness

    for y in range(size):
        for x in range(size):
            fx, fy = x + 0.5, y + 0.5

            # Rounded-square background mask.
            dx = abs(fx - cx) - (radius - corner)
            dy = abs(fy - cy) - (radius - corner)
            if dx <= 0 and dy <= 0:
                outside = -min(max(dx, dy), 0.0)  # inside straight edges
            else:
                dx = max(dx, 0.0)
                dy = max(dy, 0.0)
                outside = (dx * dx + dy * dy) ** 0.5 - corner
            bg_cov = _coverage(-outside, aa)
            if bg_cov <= 0:
                continue
            color = (BG[0], BG[1], BG[2], round(BG[3] * bg_cov))

            # Crosshair ring (a stroked circle).
            dist = ((fx - cx) ** 2 + (fy - cy) ** 2) ** 0.5
            ring_cov = _coverage(ring_w / 2.0 - abs(dist - ring_r), aa)
            if ring_cov > 0:
                color = _blend(color, (RING[0], RING[1], RING[2], round(RING[3] * ring_cov)))

            # Centre dot.
            dot_cov = _coverage(dot_r - dist, aa)
            if dot_cov > 0:
                color = _blend(color, (DOT[0], DOT[1], DOT[2], round(DOT[3] * dot_cov)))

            # Tick marks reaching out of the ring (top/bottom/left/right).
            tick_cov = _tick_coverage(fx, fy, cx, cy, ring_r, size, aa)
            if tick_cov > 0:
                color = _blend(color, (RING[0], RING[1], RING[2], round(RING[3] * tick_cov)))

            px[y][x] = color
    return px


def _tick_coverage(fx, fy, cx, cy, ring_r, size, aa):
    half = max(0.75, size * 0.045)          # tick half-thickness
    inner = ring_r - size * 0.02
    outer = ring_r + size * 0.14
    # Vertical ticks (above/below centre).
    v = _coverage(half - abs(fx - cx), aa)
    v *= 1.0 if inner <= abs(fy - cy) <= outer else 0.0
    # Horizontal ticks (left/right of centre).
    h = _coverage(half - abs(fy - cy), aa)
    h *= 1.0 if inner <= abs(fx - cx) <= outer else 0.0
    return max(v, h)


def _coverage(signed_dist, aa):
    """Map a signed distance (positive = inside) to 0..1 coverage."""
    if signed_dist >= aa:
        return 1.0
    if signed_dist <= -aa:
        return 0.0
    return (signed_dist + aa) / (2 * aa)


def write_png(path, pixels):
    size = len(pixels)
    raw = bytearray()
    for row in pixels:
        raw.append(0)  # filter type 0 (None)
        for (r, g, b, a) in row:
            raw += bytes((r, g, b, a))

    def chunk(tag, data):
        out = struct.pack(">I", len(data)) + tag + data
        out += struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        return out

    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)  # 8-bit RGBA
    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", ihdr)
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")

    with open(path, "wb") as fh:
        fh.write(png)


def main():
    os.makedirs(ICON_DIR, exist_ok=True)
    for size in SIZES:
        path = os.path.join(ICON_DIR, f"icon{size}.png")
        write_png(path, make_pixels(size))
        print(f"wrote {path}")


if __name__ == "__main__":
    main()
