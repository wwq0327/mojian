#!/usr/bin/env python3
"""生成墨见（mojian）的三款候选图标，只用标准库，不依赖 Pillow。

用法：python3 scripts/make_icon_candidates.py [输出目录]
默认输出 src-tauri/icons/candidates/

三款各打一个角度：
  ink-drop.png   「墨滴成行」——墨见之名：墨落纸上，文字成行（预览）
  markdown.png   「墨底 M↓」——Markdown 身份，一眼认出品类
  paper.png      「出纸成稿」——白纸、排版、出纸口（预览 + 打印）

每款输出 512 与 128 两个尺寸，外加一张浅/深底对比图 compare.png。
另附同名 .svg 源文件（同一套参数），可无损缩放。
"""
import math
import struct
import sys
import zlib
from pathlib import Path

# 颜色取自 GitHub 浅色主题，与界面观感一致
INK = (36, 41, 47)        # #24292f 正文墨色
PAPER = (255, 255, 255)
EDGE = (208, 215, 222)    # #d0d7de 纸边
SLATE = (87, 96, 106)     # #57606a 出纸口
LIGHT_BG = (246, 248, 250)  # #f6f8fa
DARK_BG = (13, 17, 23)    # #0d1117


# ---------- 有向距离场基元（归一化坐标 0..1，y 向下） ----------

def sd_round_rect(x, y, cx, cy, hw, hh, r):
    dx = abs(x - cx) - (hw - r)
    dy = abs(y - cy) - (hh - r)
    return math.hypot(max(dx, 0.0), max(dy, 0.0)) + min(max(dx, dy), 0.0) - r


def sd_circle(x, y, cx, cy, r):
    return math.hypot(x - cx, y - cy) - r


def sd_capsule(x, y, ax, ay, bx, by, r):
    pax, pay = x - ax, y - ay
    bax, bay = bx - ax, by - ay
    h = max(0.0, min(1.0, (pax * bax + pay * bay) / (bax * bax + bay * bay)))
    return math.hypot(pax - bax * h, pay - bay * h) - r


def sd_polygon(x, y, pts):
    d = (x - pts[0][0]) ** 2 + (y - pts[0][1]) ** 2
    s = 1.0
    n = len(pts)
    for i in range(n):
        j = (i - 1) % n
        ex, ey = pts[j][0] - pts[i][0], pts[j][1] - pts[i][1]
        wx, wy = x - pts[i][0], y - pts[i][1]
        t = max(0.0, min(1.0, (wx * ex + wy * ey) / (ex * ex + ey * ey)))
        bx, by = wx - ex * t, wy - ey * t
        d = min(d, bx * bx + by * by)
        c1 = y >= pts[i][1]
        c2 = y < pts[j][1]
        c3 = ex * wy > ey * wx
        if (c1 and c2 and c3) or ((not c1) and (not c2) and (not c3)):
            s = -s
    return s * math.sqrt(d)


def drop_points(cx, cy, r, tip_y):
    """水滴：圆 + 过尖点的两条切线围成的三角形，返回 (尖点, 右切点, 左切点)。"""
    d = cy - tip_y
    sin_a = min(1.0, r / d)
    cos_a = math.sqrt(1.0 - sin_a * sin_a)
    return (cx, tip_y), (cx + r * cos_a, cy - r * sin_a), (cx - r * cos_a, cy - r * sin_a)


def sd_drop(x, y, cx, cy, r, tip_y):
    tip, pr, pl = drop_points(cx, cy, r, tip_y)
    return min(sd_circle(x, y, cx, cy, r), sd_polygon(x, y, [tip, pr, pl]))


# ---------- 图层：SDF + 颜色 + 包围盒 + 等价 SVG ----------

def hexcolor(rgb):
    return "#%02x%02x%02x" % rgb


def rect(cx, cy, hw, hh, r, rgb):
    svg = ('<rect x="%.4f" y="%.4f" width="%.4f" height="%.4f" rx="%.4f" fill="%s"/>'
           % (cx - hw, cy - hh, hw * 2, hh * 2, r, hexcolor(rgb)))
    return (lambda x, y: sd_round_rect(x, y, cx, cy, hw, hh, r), rgb,
            (cx - hw, cy - hh, cx + hw, cy + hh), svg)


def circle(cx, cy, r, rgb):
    svg = '<circle cx="%.4f" cy="%.4f" r="%.4f" fill="%s"/>' % (cx, cy, r, hexcolor(rgb))
    return (lambda x, y: sd_circle(x, y, cx, cy, r), rgb,
            (cx - r, cy - r, cx + r, cy + r), svg)


def capsule(ax, ay, bx, by, r, rgb):
    svg = ('<line x1="%.4f" y1="%.4f" x2="%.4f" y2="%.4f" stroke="%s" '
           'stroke-width="%.4f" stroke-linecap="round"/>'
           % (ax, ay, bx, by, hexcolor(rgb), r * 2))
    return (lambda x, y: sd_capsule(x, y, ax, ay, bx, by, r), rgb,
            (min(ax, bx) - r, min(ay, by) - r, max(ax, bx) + r, max(ay, by) + r), svg)


def drop(cx, cy, r, tip_y, rgb):
    tip, pr, pl = drop_points(cx, cy, r, tip_y)
    svg = ('<path d="M%.4f %.4f L%.4f %.4f A%.4f %.4f 0 1 1 %.4f %.4f Z" fill="%s"/>'
           % (tip[0], tip[1], pr[0], pr[1], r, r, pl[0], pl[1], hexcolor(rgb)))
    return (lambda x, y: sd_drop(x, y, cx, cy, r, tip_y), rgb,
            (cx - r, tip_y, cx + r, cy + r), svg)


# ---------- 三款图标 ----------

def icon_ink_drop():
    """墨滴成行：白纸底，一滴墨，下面三行文字。墨落纸上，文字成行。"""
    line = 0.028
    return [
        rect(0.5, 0.5, 0.5, 0.5, 0.22, EDGE),          # 纸边
        rect(0.5, 0.5, 0.488, 0.488, 0.208, PAPER),     # 纸
        drop(0.5, 0.38, 0.14, 0.14, INK),               # 墨滴
        capsule(0.26, 0.62, 0.74, 0.62, line, INK),     # 第一行
        capsule(0.26, 0.72, 0.74, 0.72, line, INK),     # 第二行
        capsule(0.26, 0.82, 0.54, 0.82, line, INK),     # 第三行（收尾短行）
    ]


def icon_markdown():
    """墨底 M↓：墨色底板上的白色 Markdown 标志，一眼认出品类。"""
    w = 0.036
    return [
        rect(0.5, 0.5, 0.5, 0.5, 0.22, INK),
        capsule(0.20, 0.32, 0.20, 0.68, w, PAPER),      # M 左竖
        capsule(0.48, 0.32, 0.48, 0.68, w, PAPER),      # M 右竖
        capsule(0.20, 0.32, 0.34, 0.68, w, PAPER),      # M 左斜
        capsule(0.48, 0.32, 0.34, 0.68, w, PAPER),      # M 右斜
        capsule(0.70, 0.42, 0.70, 0.68, w, PAPER),      # 箭头竖
        capsule(0.60, 0.56, 0.70, 0.68, w, PAPER),      # 箭头左翼
        capsule(0.80, 0.56, 0.70, 0.68, w, PAPER),      # 箭头右翼
    ]


def icon_paper():
    """出纸成稿：墨底上一张白纸，标题加正文，底部出纸口正在吐纸。"""
    return [
        rect(0.5, 0.5, 0.5, 0.5, 0.22, INK),
        rect(0.5, 0.44, 0.27, 0.30, 0.035, PAPER),      # 纸
        rect(0.5, 0.80, 0.22, 0.05, 0.02, PAPER),       # 吐出的纸尾
        capsule(0.34, 0.27, 0.60, 0.27, 0.032, INK),    # 标题
        capsule(0.34, 0.41, 0.66, 0.41, 0.022, INK),    # 正文一
        capsule(0.34, 0.51, 0.66, 0.51, 0.022, INK),    # 正文二
        capsule(0.34, 0.61, 0.52, 0.61, 0.022, INK),    # 正文三（短）
        rect(0.5, 0.745, 0.34, 0.035, 0.035, SLATE),    # 出纸口
    ]


ICONS = [
    ("ink-drop", "墨滴成行", icon_ink_drop),
    ("markdown", "墨底 M↓", icon_markdown),
    ("paper", "出纸成稿", icon_paper),
]


# ---------- 光栅化（解析覆盖率抗锯齿）与 PNG 输出 ----------

def render(layers, width, height=None):
    height = height or width
    rows = bytearray()
    for py in range(height):
        y = (py + 0.5) / height
        rows.append(0)  # 每行的过滤器类型：None
        for px in range(width):
            x = (px + 0.5) / width
            pr = pg = pb = pa = 0.0
            for sdf, rgb, bbox, _svg in layers:
                m = 2.0 / width
                if (x < bbox[0] - m or x > bbox[2] + m
                        or y < bbox[1] - m or y > bbox[3] + m):
                    continue
                cov = 0.5 - sdf(x, y) * width
                if cov <= 0.0:
                    continue
                if cov > 1.0:
                    cov = 1.0
                pr = pr * (1.0 - cov) + rgb[0] * cov
                pg = pg * (1.0 - cov) + rgb[1] * cov
                pb = pb * (1.0 - cov) + rgb[2] * cov
                pa = pa * (1.0 - cov) + cov
            if pa <= 0.0:
                rows += b"\x00\x00\x00\x00"
            else:
                rows += bytes((round(pr / pa), round(pg / pa), round(pb / pa), round(pa * 255)))
    return bytes(rows)


def chunk(tag, data):
    body = tag + data
    return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)


def write_png(path, raw, width, height):
    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(raw, 9))
    png += chunk(b"IEND", b"")
    path.write_bytes(png)
    return len(png)


def write_svg(path, layers):
    body = "\n  ".join(svg for _sdf, _rgb, _bbox, svg in layers)
    path.write_text(
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1" width="512" height="512">\n'
        "  %s\n</svg>\n" % body, encoding="utf-8")


def placed(layers, ox, oy, scale):
    """把一组图层平移缩放后放到更大的画布上（对比图用）。"""
    out = []
    for sdf, rgb, bbox, svg in layers:
        def shifted(x, y, sdf=sdf, ox=ox, oy=oy, scale=scale):
            return sdf((x - ox) / scale, (y - oy) / scale) * scale
        nb = (ox + bbox[0] * scale, oy + bbox[1] * scale,
              ox + bbox[2] * scale, oy + bbox[3] * scale)
        out.append((shifted, rgb, nb, svg))
    return out


def comparison():
    """三款并排，上行浅底、下行深底，检查图标在两种桌面背景上的表现。"""
    cell, gap = 256, 56
    width = 3 * cell + 4 * gap
    height = 2 * cell + 3 * gap
    layers = [rect(0.5, 0.5, 0.5, 0.5, 0.0, LIGHT_BG)]
    dark = rect(0.5, 0.5, 0.5, 0.5, 0.0, DARK_BG)
    layers.append((dark[0], dark[1], (0.0, 0.5, 1.0, 1.0), dark[3]))
    for row in range(2):
        for col, (_slug, _name, build) in enumerate(ICONS):
            ox = (gap + col * (cell + gap)) / width
            oy = (gap + row * (cell + gap)) / height
            layers += placed(build(), ox, oy, cell / width)
    return layers, width, height


def main():
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "src-tauri/icons/candidates")
    out.mkdir(parents=True, exist_ok=True)
    for slug, name, build in ICONS:
        layers = build()
        write_svg(out / (slug + ".svg"), layers)
        for size in (512, 128):
            n = write_png(out / ("%s-%d.png" % (slug, size)), render(layers, size), size, size)
            print("wrote %s-%d.png (%d bytes)  %s" % (slug, size, n, name))
    layers, w, h = comparison()
    n = write_png(out / "compare.png", render(layers, w, h), w, h)
    print("wrote compare.png (%d bytes)  %dx%d" % (n, w, h))


if __name__ == "__main__":
    main()
