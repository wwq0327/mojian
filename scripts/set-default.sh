#!/usr/bin/env bash
# 把墨见注册成桌面应用，并设为 .md 文件的默认打开程序。
# 只写用户目录，不需要 root；重复执行安全。
#
# 用法：scripts/set-default.sh [可执行文件路径]
# 默认用 ~/.local/bin/mojian
set -euo pipefail

BIN="${1:-$HOME/.local/bin/mojian}"
if [ ! -x "$BIN" ]; then
  echo "找不到可执行文件：$BIN（先构建并安装）" >&2
  exit 1
fi

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APPS_DIR="$HOME/.local/share/applications"

# .desktop 的 Exec 字段需要转义：反斜杠、双引号、$、`，以及字段码引导符 %
EXEC_ESC="$BIN"
EXEC_ESC="${EXEC_ESC//\\/\\\\}"
EXEC_ESC="${EXEC_ESC//\"/\\\"}"
EXEC_ESC="${EXEC_ESC//\$/\\\$}"
EXEC_ESC="${EXEC_ESC//\`/\\\`}"
EXEC_ESC="${EXEC_ESC//%/%%}"
ICON_ROOT="$HOME/.local/share/icons/hicolor"

mkdir -p "$APPS_DIR" "$ICON_ROOT/128x128/apps" "$ICON_ROOT/512x512/apps"
cp "$ROOT/assets/icons/icon.png" "$ICON_ROOT/128x128/apps/mojian.png"
# 512 尺寸给高分屏用；没有这个文件就只装 128
if [ -f "$ROOT/assets/icons/icon-512.png" ]; then
  cp "$ROOT/assets/icons/icon-512.png" "$ICON_ROOT/512x512/apps/mojian.png"
fi

cat > "$APPS_DIR/mojian.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=墨见
GenericName=Markdown 预览器
Comment=极简 Markdown 预览与打印
Exec="$EXEC_ESC" %f
Icon=mojian
Terminal=false
Categories=Utility;TextEditor;
MimeType=text/markdown;text/x-markdown;
StartupNotify=true
StartupWMClass=mojian
EOF

if command -v desktop-file-validate >/dev/null 2>&1; then
  desktop-file-validate "$APPS_DIR/mojian.desktop"
fi
update-desktop-database "$APPS_DIR" >/dev/null 2>&1 || true
gtk-update-icon-cache "$ICON_ROOT" >/dev/null 2>&1 || true

# 参数顺序：xdg-mime default <desktop 文件 id> <mimetype>...
xdg-mime default mojian.desktop text/markdown text/x-markdown

echo "已注册：$APPS_DIR/mojian.desktop"
echo "text/markdown 默认打开程序：$(xdg-mime query default text/markdown)"
echo "撤销：xdg-mime default md.obsidian.Obsidian.desktop text/markdown"
