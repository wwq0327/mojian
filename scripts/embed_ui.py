#!/usr/bin/env python3
"""把 ui/shell.html 与 ui/github-markdown.css 内嵌成 src/ui_assets.rt。

Rattle 的 include_str! 只读 crate 根目录（src/）下的文件，所以由本脚本在改动
ui/ 后重新生成一次：python3 scripts/embed_ui.py
"""
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def as_rust_str(text: str) -> str:
    out = []
    for ch in text:
        if ch == "\\":
            out.append("\\\\")
        elif ch == '"':
            out.append('\\"')
        elif ch == "\n":
            out.append("\\n")
        elif ch == "\r":
            out.append("\\r")
        elif ch == "\t":
            out.append("\\t")
        else:
            out.append(ch)
    return '"' + "".join(out) + '"'


def main() -> None:
    css = (ROOT / "ui" / "github-markdown.css").read_text(encoding="utf-8")
    shell = (ROOT / "ui" / "shell.html").read_text(encoding="utf-8")
    target = ROOT / "src" / "ui_assets.rt"
    lines = [
        "// 由 scripts/embed_ui.py 从 ui/shell.html 与 ui/github-markdown.css 生成，勿手改。",
        "",
        "pub const GITHUB_CSS: &str = " + as_rust_str(css) + ";",
        "",
        "pub const SHELL_HTML: &str = " + as_rust_str(shell) + ";",
        "",
    ]
    target.write_text("\n".join(lines), encoding="utf-8")
    print(f"wrote {target} ({target.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
