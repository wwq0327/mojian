#!/usr/bin/env python3
"""检查 tests/fixtures 与 core/src/fixtures 两份金样副本是否逐字节一致。

include_str! 只能读 crate 根（core/）内文件，所以测试用的是 core/src/fixtures；
tests/fixtures 是语义上的金样源。任何一边改动后都应同步另一边，本脚本用于自动校验。
"""
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parent.parent
A = ROOT / "tests" / "fixtures"
B = ROOT / "core" / "src" / "fixtures"


def rel_files(base: Path) -> dict[str, bytes]:
    return {p.relative_to(base).as_posix(): p.read_bytes() for p in sorted(base.rglob("*")) if p.is_file()}


def main() -> int:
    if not A.is_dir() or not B.is_dir():
        print(f"FAIL: 缺少金样目录 {A} 或 {B}")
        return 1
    a, b = rel_files(A), rel_files(B)
    problems = []
    for name in sorted(set(a) - set(b)):
        problems.append(f"仅存在于 tests/fixtures: {name}")
    for name in sorted(set(b) - set(a)):
        problems.append(f"仅存在于 core/src/fixtures: {name}")
    for name in sorted(set(a) & set(b)):
        if a[name] != b[name]:
            problems.append(f"内容不一致: {name}")
    if problems:
        for p in problems:
            print("FAIL:", p)
        return 1
    print(f"OK: {len(a)} 份金样在 tests/fixtures 与 core/src/fixtures 中逐字节一致")
    return 0


if __name__ == "__main__":
    sys.exit(main())
