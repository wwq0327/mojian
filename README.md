# 墨见（mojian）

<img src="assets/icons/icon.png" width="96" alt="墨见图标" align="right">

Ubuntu 上的便携极简 Markdown 预览器。只做两件事：**预览**和**打印**。GitHub 风格渲染，界面上不出现源码。

- 单个可执行文件（约 4.5 MB），页面模板与样式内嵌，拷到 `~/.local/bin` 就能用
- 命令行打开：`mojian 文件.md`；也可以把 `.md` 拖进窗口
- 打印：窗口里**右键**选“打印”，或按 `Ctrl+P`，走系统打印对话框
- 窗口大小（X11 下还有位置）会自动记住
- 打开的文件保存后自动刷新（含编辑器临时文件+原子替换的保存方式），无需重新打开
- 当前实现用 **Rattle**（research preview 工具链）重写：C 薄壳只负责 GTK3 / WebKitGTK 窗口与系统对话框，渲染核心为纯 Rattle 并带 AnTT 形式化契约；不再使用 Rust、Tauri 2、comrak、serde 或前端 JavaScript

> 只在 Ubuntu 26.04（GNOME / Wayland）上验证过，只支持 x86-64 Linux，不做跨平台适配。

## 环境要求

```bash
sudo apt install -y libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev \
  libjavascriptcoregtk-4.1-dev build-essential pkg-config
```

- **Bazel 9.3.1**
- **Rattle 本地检出**：Rattle 是 research preview 工具链，本仓库不包含它，需要自行准备一份源码检出（其中含 `@rattle//bazel:rules.bzl`）。Rattle 编译器由 Bazel 从该仓库构建。

### 配置 Rattle 路径

`MODULE.bazel` 里用 `local_path_override` 指定 Rattle 检出位置，默认是与本仓库同级的 `../rattle/rattle`（即两个目录并排放）。放在别处时，不要改 `MODULE.bazel`，在本机新建一个**不入库**的 `user.bazelrc` 覆盖即可：

```bash
cp user.bazelrc.example user.bazelrc
# 按实际路径编辑 user.bazelrc 中的 --override_module=rattle=...
```

需要代理或本地缓存时，也可以把 `--downloader_config`、`--repository_cache`、`--distdir` 等写进 `user.bazelrc`，示例见 `user.bazelrc.example`。

## 下载安装

发布产物见 [GitHub Releases](https://github.com/wwq0327/mojian/releases)（仅 x86-64 / amd64，Ubuntu 26.04 验证）：

| 文件 | 用法 |
|---|---|
| `mojian_<版本>_amd64.deb` | `sudo apt install ./mojian_0.1.1_amd64.deb`，安装后应用菜单里出现“墨见”；卸载：`sudo apt remove mojian` |
| `mojian-linux-x86_64` | 单独的二进制：`chmod +x mojian-linux-x86_64 && cp mojian-linux-x86_64 ~/.local/bin/mojian` |
| `SHA256SUMS` | 校验下载：`sha256sum -c SHA256SUMS` |

用 deb 安装后，设为 `.md` 默认程序：

```bash
xdg-mime default mojian.desktop text/markdown text/x-markdown
```

从源码构建见下一节。

## 构建

```bash
bazel build //src:mojian
```

产物是 `bazel-bin/src/mojian`（约 4.5 MB），单个文件。装到用户目录：

```bash
cp bazel-bin/src/mojian ~/.local/bin/
```

不生成 deb / AppImage / 桌面图标，卸载就是删掉这个文件。

## 用法

```bash
mojian 文档.md          # 打开并预览
mojian                  # 空窗口，把 .md 拖进来
```

打印：在窗口里**右键**，菜单里选“打印”；`Ctrl+P` 也一样。打印输出会隐藏提示条、背景纯白、表格与代码块不跨页断开。

自动刷新：当前打开的文件被保存（包括先写临时文件再原子替换、保存删除后重建）后，预览会重新渲染。

窗口大小和位置会自动记住：关闭时写进 `~/.config/mojian/window.json`，下次启动按上次的样子还原。位置这一项在 X11 会话下有效，Wayland 下由合成器决定位置，应用设了也不生效——所以 Wayland 上实际只会恢复大小。删掉这个文件就回到默认的 1000×800。

### 设为 .md 的默认打开程序

```bash
./scripts/set-default.sh
```

脚本只写用户目录（不需要 root），做三件事：装图标、写 `~/.local/share/applications/mojian.desktop`、把 `text/markdown` 和 `text/x-markdown` 的默认程序设成墨见。重复执行安全。

撤销默认（换回别的程序，示例为 Obsidian）：

```bash
xdg-mime default md.obsidian.Obsidian.desktop text/markdown
```

## 渲染口径

- GFM 扩展：表格、删除线、任务列表、自动链接、脚注
- 不生成标题锚点
- **原始 HTML 整段丢弃**（沿用 comrak 默认行为）。`<script>`、`<iframe>` 不会执行；`<br>`、内联 `<img>` 这类写法也不会显示，需要改用 Markdown 语法
- 危险链接（`javascript:`、`vbscript:`、`file:`、`data:` 等，含普通链接、图片与尖括号自动链接）被过滤
- 远程图片仅允许 `https:`（页面 CSP 为 `img-src file: data: https:`），`http:` 远程图片不会加载
- **本地图片可显示**：相对路径和根路径会按 Markdown 文件所在目录改写成 `file://` 绝对地址，路径里的空格和中文会做百分号编码
- 链接可以显示但不可点击（点击不会把窗口导航走）
- 单个文件上限 16 MiB，超限给页面内提示
- 渲染口径由 `tests/fixtures/` 的 15 份 comrak 1.4.0 金样逐字节约束

## 开发

```bash
bazel test //core:mojian_core_test --nocache_test_results --test_output=summary   # 37 项测试
python3 scripts/check_fixtures.py     # 校验两份金样副本逐字节一致
bazel build //core:mojian_core        # 核心库 + AnTT 证明检查
bazel build //src:mojian              # 主程序（含 C 薄壳）
bazel build //...                     # 全部目标
bazel run //tools/render_cli -- 文件.md   # 开发用：把渲染 HTML 打到标准输出
```

换图标（裁切缩放透明底原图）、改了 `ui/shell.html` 后重新内嵌资源：

```bash
python3 scripts/install_icon.py 原图.png
python3 scripts/embed_ui.py         # 生成 src/ui_assets.rt
```

调试运行：

```bash
WAYLAND_DISPLAY=wayland-0 GDK_BACKEND=wayland MOJIAN_DEBUG=1 ./bazel-bin/src/mojian examples/demo.md
```

### 打包发布产物

```bash
python3 scripts/package.py --version 0.1.1        # 产物在 dist/
```

脚本会调用 `bazel build //src:mojian`，然后在 `dist/` 生成：

- `mojian_<版本>_amd64.deb`：含 `/usr/bin/mojian`、桌面文件与 128/512 图标，声明 GTK3 / WebKitGTK 依赖
- `mojian-linux-x86_64`：单独的发布二进制
- `SHA256SUMS`：上面两个文件的 SHA-256 校验和

追加 `--skip-build` 可复用已有 `bazel-bin/src/mojian`；版本号默认取最近的 git tag。

### 验证边界与已知证明缺口（如实声明）

Rattle 是 research preview 工具链，未做安全审计；本项目把签名/验证边界写清楚，不假装全部已证明：

- `//core:mojian_core`：根为纯 Rattle（`#![targets("x86_64-linux")]`）。**已证明**：
  - `html::escape_text`、`escape_attr`、`escape_href`、`bytes_to_string`：输出字节不含裸 `<` `>` `"`（`specs.NoRaw`）。
  - `url::encode_path`：输出满足 `specs.PctForm`（安全字母表 `A-Za-z0-9/-._~`，每个 `%` 后紧跟两个十六进制数字，已有 `%XX` 合法形态保持良构）。
  - `url::rewrite_image_url_trimmed`：输入已去除首尾 ASCII 空白时，`IsPassthrough` 成立则原样返回 `original`，不成立则输出以 `file://` 开头并接 `PctForm` 尾部（`specs.FileTail`）。
  - `url::rewrite_image_url`：对首尾无 ASCII 空白的输入（`specs.NoEdgeWhitespace`）直接给出“带 scheme/`data:`/`mailto:`/`#`/空串原样返回”和“其余产出 `file://` 前缀”两条契约；所有输入还满足 `result ≡ url ⊎ FileTail result`。带首尾空白的输入保持原行为（先 trim 再判断），但完整分类契约尚未提升到无前提形式，列为未决细化目标。
  - 辅助函数 `is_hex`、`is_safe`、`hex_digit`、`starts_with_str`、`contains_str` 的契约均已证明。
  - 关键契约做过“故意改坏 → 证明失败”反证（`escape_text` 漏转义 `<`、`encode_path` 放行裸 `<`、`rewrite_image_url_trimmed` 透传分支返回错值，三者均导致构建失败）；已还原。
- **未证明/降级声明**：
  - `doc`、`state` 模块暂列在 `core/BUILD.bazel` 的 `unproved = ["doc", "state"]`（IO 错误路径与完整 `doc::load`/`state::load_from` 契约仍未在 AnTT 中完成，见 `docs/rattle-重构方案.md` 的未决清单）；未用 `proved = False` 蒙混 `mojian_core`。
  - `inline`、`render`、`tests`、`fixture_data` 及 `doc`/`state` 仍标注 `#![dialect(Rust)]`（做类型/安全边界检查，但未转成可证纯 Rattle）；`doc::load` 等 IO 函数标 `#[unconfined]`。
  - C 薄壳（`platform/gtk_shim.c`）与 FFI 外壳 `//src:mojian` 使用 `proved = False`，不在证明范围内；未声明任何自定义 `axioms`。
  - Rattle 编译器、AnTT 检查器、标准库契约、GTK/WebKitGTK、glibc 与系统打印对话框属于信任边界。
- **测试覆盖**：37 项测试 = 15 份 comrak 1.4.0 金样逐字节对照 + 30 项单元/审计回归/comrak 差分/确定性模糊测试（120 篇伪随机畸形 Markdown 的不变量检查）；金样副本一致性由 `scripts/check_fixtures.py` 校验。差分测试记录见 `docs/comrak差异清单.md`。
- **人工/自动验收边界**：Wayland 下自动冒烟验证了打开 `examples/demo.md`、空参数提示页、不存在文件错误页的页面加载，以及文件保存后的自动刷新日志；打印对话框、右键菜单、`Ctrl+P`、拖拽打开、真实点击关闭后的状态保存见 `docs/验收清单.md`。

## 性能与依赖观测（M6 实测）

- 二进制：`bazel-bin/src/mojian`，4,545,552 字节（约 4.34 MiB / 4.5 MB）；ELF 64-bit PIE，含 debug_info、未 strip（Rattle image 要求不 strip 链接）。旧版文档指标 ≤10 MB，新版仍满足并以此为新预算。
- 动态依赖：`readelf -d` 直接 NEEDED 仅有系统库（`libgcc_s.so.1`、`libc.so.6`、`ld-linux-x86-64.so.2`、`libwebkit2gtk-4.1.so.0`、`libsoup-3.0.so.0`、`libjavascriptcoregtk-4.1.so.0`、`libgtk-3.so.0`、`libgdk-3.so.0`、`libpangocairo-1.0.so.0`、`libcairo-gobject.so.2`、`libgdk_pixbuf-2.0.so.0`、`libatk-1.0.so.0`、`libpango-1.0.so.0`、`libcairo.so.2`、`libharfbuzz.so.0`、`libgio-2.0.so.0`、`libgobject-2.0.so.0`、`libgmodule-2.0.so.0`、`libglib-2.0.so.0`、`libz.so.1` 等及其传递依赖）；没有捆绑 Rust/Tauri 运行时库。
- 冷启动：Wayland 下从进程启动到首批页面 `load event` 约 0.70–0.73 s（`MOJIAN_DEBUG=1`，首次实测 696.8–725.3 ms；含调试日志开销，仅作量级参考）。

## 已知限制

- 不做编辑、不显示源码、不做目录树、不做主题切换（固定 GitHub 浅色）
- 不打包字体，中文回落系统字体（Noto Sans CJK），观感与 GitHub 网页略有差异
- 窗口里点链接没反应
- Wayland 下窗口位置恢复不了（见“用法”）
- 打印对话框、右键菜单、拖拽打开等交互目前依赖人工验收（见“验证边界”）

## 文档

- [`docs/rattle-重构方案.md`](docs/rattle-重构方案.md)：从 Rust + Tauri 迁移到 Rattle 的架构方案、里程碑与未决项
- [`docs/spike记录.md`](docs/spike记录.md)：M0–M6 实施与实测记录
- [`docs/comrak差异清单.md`](docs/comrak差异清单.md)：与 comrak 1.4.0 的 62 组差分测试记录、已修差异与保留差异
- [`docs/开发方案.md`](docs/开发方案.md)：最初 Rust + Tauri 版本的开发方案（历史存档，已被重构方案取代）

## 目录

```
mojian/
├── MODULE.bazel / .bazelrc              # Bazel 模块与 Rattle 本地 override
├── user.bazelrc.example                 # 本机配置样例（复制为 user.bazelrc，不入库）
├── core/                                # mojian_core：纯逻辑核心
│   ├── src/{lib,html,url,inline,render,doc,state,tests,fixture_data}.rt
│   ├── specs/Lib.antt                   # AnTT 规约
│   ├── proofs/{Lib,Invariants,Lemmas}.antt   # AnTT 证明辅助
│   ├── BUILD.bazel                      # rattle_library + rattle_test
│   └── src/fixtures/                    # 测试内嵌金样副本
├── src/                                 # 主程序外壳（Rattle）
│   ├── main.rt / app.rt / cli.rt / page.rt / platform.rt / ui_assets.rt
│   └── BUILD.bazel                      # rattle_binary //src:mojian
├── platform/                            # C 薄壳：gtk_shim.c/.h + BUILD.bazel
├── ui/shell.html, github-markdown.css   # 无 JS 模板与样式（github-markdown-css，MIT）
├── assets/icons/{icon.png,icon-512.png} # 桌面图标
├── scripts/                             # embed_ui.py、package.py、check_fixtures.py、set-default.sh、图标脚本
├── tools/render_cli/                    # 开发用渲染 CLI
├── tests/fixtures/{corpus,golden}/      # comrak 1.4.0 金样
├── examples/demo.md
└── docs/{rattle-重构方案.md,spike记录.md,comrak差异清单.md,开发方案.md}
```

## 参与与反馈

欢迎提 Issue 反馈问题或提 Pull Request 改进。提交前建议先跑一遍 `bazel test //core:mojian_core_test` 与 `bazel build //...`，并保持渲染口径与金样一致。

## 许可

本项目以 [MIT 许可证](LICENSE) 发布。

第三方代码：`ui/github-markdown.css` 来自 [github-markdown-css](https://github.com/sindresorhus/github-markdown-css)，MIT 许可，许可文本见 `ui/LICENSE-github-markdown-css`。