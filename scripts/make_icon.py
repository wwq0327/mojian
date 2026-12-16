#!/usr/bin/env python3
"""生成 mojian 的应用图标（128x128 RGBA PNG），只用标准库，不依赖 Pillow。

用法：python3 scripts/make_icon.py [输出路径]
默认输出 src-tauri/icons/icon.png
"""
import struct
import sys
import zlib
from pathlib import Path

SIZE = 128
INK = (36, 41, 47)  # GitHub 正文墨色 #24292f
PAPER = (255, 255, 255)
BARS = [(34, 30, 94, 38), (34, 50, 94, 58), (34, 70, 94, 78), (34, 90, 70, 98)]


def inside_round_rect(x, y, x0, y0, x1, y1, r):
    if x < x0 or x > x1 or y < y0 or y > y1:
        return False
    cx = min(max(x, x0 + r), x1 - r)
    cy = min(max(y, y0 + r), y1 - r)
    return (x - cx) ** 2 + (y - cy) ** 2 <= r * r


def pixel(x, y):
    if not inside_round_rect(x, y, 8, 8, 119, 119, 22):
        return (0, 0, 0, 0)
    for x0, y0, x1, y1 in BARS:
        if inside_round_rect(x, y, x0, y0, x1, y1, 4):
            return INK + (255,)
    return PAPER + (255,)


def chunk(tag, data):
    body = tag + data
    return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)


def main():
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "src-tauri/icons/icon.png")
    out.parent.mkdir(parents=True, exist_ok=True)
    raw = bytearray()
    for y in range(SIZE):
        raw.append(0)  # 每行的过滤器类型：None
        for x in range(SIZE):
            raw.extend(pixel(x, y))
    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")
    out.write_bytes(png)
    print(f"wrote {out} ({len(png)} bytes)")


if __name__ == "__main__":
    main()
