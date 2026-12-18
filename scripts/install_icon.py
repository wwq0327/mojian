#!/usr/bin/env python3
"""把一张透明底的图标原图裁切、缩放成项目要用的 icon.png（纯标准库）。

用法：python3 scripts/install_icon.py <透明底 PNG> [输出目录]
默认输出 src-tauri/icons/

做法：按 alpha 找出主体包围盒，裁成方形并留一圈边，再做面积加权的下采样
（预乘 alpha，避免透明边缘发灰），输出 icon.png（128）与 icon-512.png（512）。
"""
import struct
import sys
import zlib
from pathlib import Path

MARGIN = 0.04      # 主体四周留白占比
ALPHA_FLOOR = 8    # alpha 低于此值视为透明


def read_png(path):
    """读 8 位、非隔行的 RGB / RGBA PNG，返回 (宽, 高, 每像素字节数, 像素字节串)。"""
    data = path.read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit("不是 PNG：%s" % path)
    pos, idat = 8, bytearray()
    width = height = ctype = None
    while pos < len(data):
        length = struct.unpack(">I", data[pos:pos + 4])[0]
        tag = data[pos + 4:pos + 8]
        body = data[pos + 8:pos + 8 + length]
        if tag == b"IHDR":
            width, height, depth, ctype, _c, _f, interlace = struct.unpack(">IIBBBBB", body)
            if depth != 8 or ctype not in (2, 6) or interlace != 0:
                raise SystemExit("只支持 8 位、非隔行的 RGB/RGBA PNG")
        elif tag == b"IDAT":
            idat += body
        elif tag == b"IEND":
            break
        pos += 12 + length
    bpp = 3 if ctype == 2 else 4
    raw = zlib.decompress(bytes(idat))
    stride = width * bpp
    out = bytearray(width * height * bpp)
    prev = bytearray(stride)
    p = 0
    for y in range(height):
        ftype = raw[p]
        p += 1
        line = bytearray(raw[p:p + stride])
        p += stride
        if ftype == 1:
            for i in range(bpp, stride):
                line[i] = (line[i] + line[i - bpp]) & 255
        elif ftype == 2:
            for i in range(stride):
                line[i] = (line[i] + prev[i]) & 255
        elif ftype == 3:
            for i in range(stride):
                a = line[i - bpp] if i >= bpp else 0
                line[i] = (line[i] + ((a + prev[i]) >> 1)) & 255
        elif ftype == 4:
            for i in range(stride):
                a = line[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[i] = (line[i] + pr) & 255
        out[y * stride:(y + 1) * stride] = line
        prev = line
    return width, height, bpp, out


def alpha_bounds(px, width, height, bpp):
    """返回 alpha 高于阈值的包围盒 (x0, y0, x1, y1)，右下为开区间。"""
    if bpp != 4:
        raise SystemExit("原图没有 alpha 通道，先抠掉背景再来")
    x0, y0, x1, y1 = width, height, 0, 0
    for y in range(height):
        row = y * width * 4
        for x in range(width):
            if px[row + x * 4 + 3] > ALPHA_FLOOR:
                if x < x0:
                    x0 = x
                if x >= x1:
                    x1 = x + 1
                if y < y0:
                    y0 = y
                if y >= y1:
                    y1 = y + 1
    if x1 <= x0 or y1 <= y0:
        raise SystemExit("整张图都是透明的")
    return x0, y0, x1, y1


def crop_square(px, width, bpp, box):
    """按包围盒裁出方形区域（预乘 alpha），返回 (边长, 预乘像素)。"""
    x0, y0, x1, y1 = box
    cx, cy = (x0 + x1) / 2.0, (y0 + y1) / 2.0
    side = int(round(max(x1 - x0, y1 - y0) * (1 + 2 * MARGIN)))
    sx0, sy0 = int(round(cx - side / 2.0)), int(round(cy - side / 2.0))
    out = bytearray(side * side * 4)
    for y in range(side):
        sy = sy0 + y
        for x in range(side):
            sx = sx0 + x
            o = (y * side + x) * 4
            if 0 <= sx < width and 0 <= sy < len(px) // (width * 4):
                i = (sy * width + sx) * 4
                a = px[i + 3]
                out[o] = px[i] * a // 255
                out[o + 1] = px[i + 1] * a // 255
                out[o + 2] = px[i + 2] * a // 255
                out[o + 3] = a
    return side, out


def downsample(px, side, size):
    """面积加权下采样：side×side 的预乘像素 → size×size 的直通 RGBA。"""
    def spans(count):
        result = []
        for d in range(size):
            lo, hi = d * side / size, (d + 1) * side / size
            items, i = [], int(lo)
            while i < hi:
                items.append((i, min(i + 1, hi) - max(i, lo)))
                i += 1
            result.append(items)
        return result

    cols = spans(size)
    rows = spans(size)
    out = bytearray(size * size * 4)
    for dy in range(size):
        acc_r = [0.0] * size
        acc_g = [0.0] * size
        acc_b = [0.0] * size
        acc_a = [0.0] * size
        for sy, wy in rows[dy]:
            base = sy * side * 4
            for dx in range(size):
                cr = cg = cb = ca = 0.0
                for sx, wx in cols[dx]:
                    i = base + sx * 4
                    cr += px[i] * wx
                    cg += px[i + 1] * wx
                    cb += px[i + 2] * wx
                    ca += px[i + 3] * wx
                acc_r[dx] += cr * wy
                acc_g[dx] += cg * wy
                acc_b[dx] += cb * wy
                acc_a[dx] += ca * wy
        for dx in range(size):
            a = acc_a[dx]
            o = (dy * size + dx) * 4
            if a <= 0.0:
                continue
            out[o] = min(255, round(acc_r[dx] * 255.0 / a))
            out[o + 1] = min(255, round(acc_g[dx] * 255.0 / a))
            out[o + 2] = min(255, round(acc_b[dx] * 255.0 / a))
            out[o + 3] = min(255, round(a))
    return out


def chunk(tag, data):
    body = tag + data
    return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)


def write_png(path, px, size):
    raw = bytearray()
    for y in range(size):
        raw.append(0)
        raw += px[y * size * 4:(y + 1) * size * 4]
    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")
    path.write_bytes(png)
    return len(png)


def main():
    if len(sys.argv) < 2:
        raise SystemExit("用法：python3 scripts/install_icon.py <透明底 PNG> [输出目录]")
    src = Path(sys.argv[1])
    out = Path(sys.argv[2] if len(sys.argv) > 2 else "src-tauri/icons")
    out.mkdir(parents=True, exist_ok=True)

    width, height, bpp, px = read_png(src)
    box = alpha_bounds(px, width, height, bpp)
    side, cropped = crop_square(px, width, bpp, box)
    print("原图 %dx%d，主体 %dx%d，裁出 %dx%d" % (
        width, height, box[2] - box[0], box[3] - box[1], side, side))

    big = downsample(cropped, side, 512)
    for name, data, size in (("icon-512.png", big, 512), ("icon.png", downsample(big, 512, 128), 128)):
        n = write_png(out / name, data, size)
        corner = data[3]
        print("wrote %s (%d bytes)  %dx%d  角上 alpha=%d" % (out / name, n, size, size, corner))


if __name__ == "__main__":
    main()
