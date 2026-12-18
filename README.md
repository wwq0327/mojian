# 墨见（mojian）

Ubuntu 上的便携极简 Markdown 预览器。只做两件事：**预览**和**打印**。GitHub 风格，界面上不出现源码。

- 单个可执行文件，前端资源内嵌，拷到 `~/.local/bin` 就能用
- 命令行打开：`mojian 文件.md`；也可以把 `.md` 拖进窗口
- 打印：工具栏按钮或 `Ctrl+P`，走系统打印对话框

## 依赖

只在 Ubuntu 26.04（GNOME / Wayland）上验证过，不做跨平台适配。

```bash
sudo apt install -y libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev \
  libjavascriptcoregtk-4.1-dev build-essential pkg-config libssl-dev
```

Rust 1.90 及以上（Tauri 2.12 起的最低要求），以及 Tauri CLI：

```bash
cargo install tauri-cli --version "^2"
```

## 构建

```bash
cd src-tauri
cargo tauri build --no-bundle
```

产物是 `src-tauri/target/release/mojian`，单个文件。装到用户目录：

```bash
cp src-tauri/target/release/mojian ~/.local/bin/
```

不生成 deb / AppImage / 桌面图标，卸载就是删掉这个文件。

## 用法

```bash
mojian 文档.md          # 打开并预览
mojian                  # 空窗口，把 .md 拖进来
```

打印：在窗口里**右键**，菜单里选"打印"；`Ctrl+P` 也一样。打印输出会隐藏提示条、背景纯白、表格与代码块不跨页断开。

窗口大小和位置会自动记住：关闭时写进 `~/.config/mojian/window.json`，下次启动按上次的样子还原。位置这一项在 X11 会话下有效，Wayland 下由合成器决定位置，应用设了也不生效——所以 Wayland 上实际只会恢复大小。删掉这个文件就回到默认的 1000×800。

## 设为 .md 的默认打开程序

```bash
./scripts/set-default.sh
```

脚本只写用户目录（不需要 root），做三件事：装图标、写 `~/.local/share/applications/mojian.desktop`、把 `text/markdown` 和 `text/x-markdown` 的默认程序设成墨见。重复执行安全。

撤销默认（换回别的程序）：

```bash
xdg-mime default md.obsidian.Obsidian.desktop text/markdown
```

## 渲染口径

- GFM 扩展：表格、删除线、任务列表、自动链接、脚注
- 不生成标题锚点
- **原始 HTML 整段丢弃**（comrak 默认行为）。`<script>`、`<iframe>` 不会执行；`<br>`、内联 `<img>` 这类写法也不会显示，需要改用 Markdown 语法
- 危险链接（`javascript:` 等）被过滤
- **本地图片可显示**：相对路径和根路径会按 Markdown 文件所在目录改写成 `file://` 绝对地址，路径里的空格和中文会做百分号编码
- 链接可以显示但不可点击（点击不会把窗口导航走）
- 单个文件上限 16 MiB，超限给页面内提示

## 已知限制

- 不做编辑、不显示源码、不做目录树、不做主题切换（固定 GitHub 浅色）
- 文件改动后不会自动刷新，需要重新打开
- 不打包字体，中文回落系统字体（Noto Sans CJK），观感与 GitHub 网页略有差异
- 窗口里点链接没反应
- Wayland 下窗口位置恢复不了（见"用法"）

## 开发

```bash
cd src-tauri
cargo test                      # 16 项单元测试
cargo tauri dev                 # 开发模式
python3 scripts/install_icon.py src-tauri/icons/candidates/seedream-markdown-cut.png   # 换图标（裁切缩放透明底原图）
```

## 目录

```
mojian/
├── docs/开发方案.md            # 开发方案与实施记录
├── examples/demo.md            # 渲染效果示例
├── scripts/
│   ├── set-default.sh          # 注册桌面应用、装图标、设为 .md 默认程序
│   ├── install_icon.py         # 把透明底原图裁切缩放成 icon.png / icon-512.png
│   ├── make_icon_candidates.py # 图标设计稿（纯标准库渲染，含 .svg）
│   └── make_icon.py            # 早期几何图标脚本，已不用于正式图标
├── ui/                         # 前端，纯静态，无构建步骤
│   ├── index.html
│   ├── app.js
│   └── github-markdown.css     # vendored，MIT
└── src-tauri/
    ├── tauri.conf.json
    ├── capabilities/default.json
    └── src/
        ├── main.rs             # 解析命令行参数
        ├── lib.rs              # Tauri 启动、窗口创建与状态、菜单
        ├── render.rs           # markdown → HTML
        ├── doc.rs              # 读文件、组装文档
        ├── state.rs            # 窗口大小与位置的持久化
        └── commands.rs         # 前端可调用的命令
```

## 第三方代码

`ui/github-markdown.css` 来自 [github-markdown-css](https://github.com/sindresorhus/github-markdown-css)，MIT 许可，许可文本见 `ui/LICENSE-github-markdown-css`。
