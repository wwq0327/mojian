#!/usr/bin/env python3
"""把 bazel-bin/src/mojian 打成可分发的发布产物（纯标准库）。

用法：
    python3 scripts/package.py [--version 0.1.0] [--skip-build]

产物（默认输出到 dist/）：
    mojian_<version>_amd64.deb        Debian/Ubuntu 安装包
    mojian-linux-x86_64               单独的发布二进制（GitHub Release 直发）
    SHA256SUMS                        以上文件的校验和

.deb 安装内容：
    /usr/bin/mojian
    /usr/share/applications/mojian.desktop
    /usr/share/icons/hicolor/{128x128,512x512}/apps/mojian.png
    /usr/share/doc/mojian/{copyright,README.md}

依赖的 dpkg-deb 是 Ubuntu 自带工具；脚本只用标准库和系统命令，不需要 root。
"""
from __future__ import annotations

import argparse
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DIST = ROOT / "dist"
PACKAGE = "mojian"
MAINTAINER = "walt <wwq0327@gmail.com>"
HOMEPAGE = "https://github.com/wwq0327/mojian"
# 26.04 起 GTK3 包名带 t64 后缀；旧版本用 libgtk-3-0
DEPENDS = "libgtk-3-0t64 | libgtk-3-0, libwebkit2gtk-4.1-0, libsoup-3.0-0, libjavascriptcoregtk-4.1-0"

DESKTOP_FILE = """[Desktop Entry]
Type=Application
Name=墨见
GenericName=Markdown 预览器
Comment=极简 Markdown 预览与打印
Exec=/usr/bin/mojian %f
Icon=mojian
Terminal=false
Categories=Utility;TextEditor;
MimeType=text/markdown;text/x-markdown;
StartupNotify=true
StartupWMClass=mojian
"""

POSTINST = """#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
"""

POSTRM = """#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
"""


def detect_version(cli_version: str | None) -> str:
    if cli_version:
        return cli_version
    try:
        tag = subprocess.run(
            ["git", "describe", "--tags", "--abbrev=0"],
            cwd=ROOT, capture_output=True, text=True, check=True,
        ).stdout.strip()
        if tag:
            return tag.lstrip("v")
    except Exception:
        pass
    return "0.1.0"


def ensure_binary(skip_build: bool) -> Path:
    binary = ROOT / "bazel-bin" / "src" / "mojian"
    if skip_build and binary.exists():
        return binary
    print("==> bazel build //src:mojian")
    subprocess.run(["bazel", "build", "//src:mojian"], cwd=ROOT, check=True)
    if not binary.exists():
        sys.exit(f"构建完成但找不到产物：{binary}")
    return binary


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def build_deb(binary: Path, version: str) -> Path:
    stage = Path(tempfile.mkdtemp(prefix="mojian-deb-"))
    try:
        root = stage / f"{PACKAGE}_{version}_amd64"
        (root / "DEBIAN").mkdir(parents=True)
        (root / "usr" / "bin").mkdir(parents=True)
        (root / "usr" / "share" / "applications").mkdir(parents=True)
        (root / "usr" / "share" / "icons" / "hicolor" / "128x128" / "apps").mkdir(parents=True)
        (root / "usr" / "share" / "icons" / "hicolor" / "512x512" / "apps").mkdir(parents=True)
        (root / "usr" / "share" / "doc" / "mojian").mkdir(parents=True)

        target = root / "usr" / "bin" / "mojian"
        shutil.copy2(binary, target)
        target.chmod(0o755)

        (root / "usr" / "share" / "applications" / "mojian.desktop").write_text(DESKTOP_FILE, encoding="utf-8")
        shutil.copy2(ROOT / "assets" / "icons" / "icon.png",
                     root / "usr" / "share" / "icons" / "hicolor" / "128x128" / "apps" / "mojian.png")
        shutil.copy2(ROOT / "assets" / "icons" / "icon-512.png",
                     root / "usr" / "share" / "icons" / "hicolor" / "512x512" / "apps" / "mojian.png")

        doc = root / "usr" / "share" / "doc" / "mojian"
        copyright_text = (ROOT / "LICENSE").read_text(encoding="utf-8")
        copyright_text += (
            "\n第三方代码\n"
            "ui/github-markdown.css 来自 github-markdown-css "
            "(https://github.com/sindresorhus/github-markdown-css)，MIT 许可。\n"
        )
        (doc / "copyright").write_text(copyright_text, encoding="utf-8")
        if (ROOT / "README.md").exists():
            shutil.copy2(ROOT / "README.md", doc / "README.md")

        # 统一权限：目录 755、普通文件 644（可执行文件保持 755）
        for p in root.rglob("*"):
            if "DEBIAN" in p.relative_to(root).parts:
                continue
            if p.is_dir():
                p.chmod(0o755)
            elif p != target:
                p.chmod(0o644)

        # md5sums：包内普通文件的校验和（不含 DEBIAN 控制文件）
        entries = []
        for p in sorted(root.rglob("*")):
            if p.is_file() and "DEBIAN" not in p.relative_to(root).parts:
                rel = p.relative_to(root).as_posix()
                entries.append(f"{hashlib.md5(p.read_bytes()).hexdigest()}  {rel}")
        (root / "DEBIAN" / "md5sums").write_text("\n".join(entries) + "\n", encoding="utf-8")

        for name, content in (("postinst", POSTINST), ("postrm", POSTRM)):
            f = root / "DEBIAN" / name
            f.write_text(content, encoding="utf-8")
            f.chmod(0o755)

        installed_kb = sum(
            p.stat().st_size for p in root.rglob("*")
            if p.is_file() and "DEBIAN" not in p.relative_to(root).parts
        ) // 1024 + 1

        control = f"""Package: {PACKAGE}
Version: {version}
Section: editors
Priority: optional
Architecture: amd64
Depends: {DEPENDS}
Installed-Size: {installed_kb}
Maintainer: {MAINTAINER}
Homepage: {HOMEPAGE}
Description: 墨见 —— 极简的 Markdown 预览与打印器
 只做两件事：预览和打印。GitHub 风格渲染，界面上不出现源码。
 单个可执行文件，页面模板与样式内嵌；支持命令行打开 .md、拖拽打开、
 右键或 Ctrl+P 调用系统打印对话框，并记住窗口大小与位置。
"""
        (root / "DEBIAN" / "control").write_text(control, encoding="utf-8")

        out = DIST / f"{PACKAGE}_{version}_amd64.deb"
        subprocess.run(
            ["dpkg-deb", "--root-owner-group", "-Zxz", "-b", str(root), str(out)],
            check=True,
        )
        return out
    finally:
        shutil.rmtree(stage, ignore_errors=True)


def main() -> None:
    ap = argparse.ArgumentParser(description="打包 mojian 发布产物")
    ap.add_argument("--version", help="包版本号（默认取最近的 git tag，否则 0.1.0）")
    ap.add_argument("--skip-build", action="store_true", help="跳过 bazel build，直接用现有产物")
    args = ap.parse_args()

    version = detect_version(args.version)
    binary = ensure_binary(args.skip_build)
    DIST.mkdir(exist_ok=True)

    print(f"==> 版本 {version}")
    deb = build_deb(binary, version)
    print(f"    .deb:    {deb.relative_to(ROOT)}  ({deb.stat().st_size} 字节)")

    raw = DIST / "mojian-linux-x86_64"
    shutil.copy2(binary, raw)
    raw.chmod(0o755)
    print(f"    二进制:  {raw.relative_to(ROOT)}  ({raw.stat().st_size} 字节)")

    sums = DIST / "SHA256SUMS"
    lines = [f"{sha256(p)}  {p.name}" for p in (deb, raw)]
    sums.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"    校验和:  {sums.relative_to(ROOT)}")


if __name__ == "__main__":
    main()