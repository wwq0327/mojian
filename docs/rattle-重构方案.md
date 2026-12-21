# 墨见（mojian）Rattle 重构方案

> 用 Rattle 语言重写墨见：保留"只做预览和打印的极简 Markdown 预览器"全部用户可见行为，去掉 Rust + Tauri 2，改为 **Rattle 核心 + C 平台薄壳（GTK3 / WebKitGTK）+ AnTT 证明**。

状态：方案稿，尚未动手改代码。实施时每个里程碑一次 git 提交，方案随实施记录更新（同 `docs/开发方案.md` 的 §10 做法）。

## 1. 结论

- **推荐路线**：整个应用由 Rattle 重写；窗口、WebView、打印对话框、右键菜单、拖拽这些系统能力由一层很薄的 C 代码（GTK3 + WebKitGTK）提供，以 Rattle 的 `extern "C"` FFI（`cc_deps` image 方式）接入。前端不再有 JS，只剩一份 HTML 模板和内嵌的 `github-markdown.css`。
- **纯逻辑全部归 Rattle**：命令行参数、读文件与错误文案、Markdown → HTML 渲染、本地图片地址改写、窗口状态 JSON 读写，全部是 Rattle 代码，不依赖 Tauri、comrak、serde。
- **证明分两层**：`mojian_core`（渲染、文档、状态，纯函数、无 FFI）做成可验证的 `rattle_library`，关键函数写 `requires/ensures` 和 AnTT 证明；外壳（事件循环、平台接线）先用 Rattle 的 `#![dialect(Rust)]` 拿到内存安全，不纳入端到端 verdict，并如实写明验证边界。
- **行为基线以现有 24 项测试 + `examples/demo.md` 的 comrak 1.4.0 输出金样为准**：先抓金样，再删旧实现。

## 2. 现状盘点与必须保住的行为

### 2.1 现有代码 → 新归属

| 现文件 | 行数 | 职责 | 重构后 |
|---|---:|---|---|
| `src-tauri/src/main.rs` | 8 | 取首个非 `-` 参数 | `src/cli.rt` |
| `src-tauri/src/lib.rs` | 235 | 窗口创建、尺寸对齐、关闭保存、菜单、事件 | `src/app.rt` + `src/main.rt`（事件循环）+ `platform/gtk_shim.c`（窗口与信号） |
| `src-tauri/src/render.rs` | 187 | comrak → HTML，URL 改写、百分号编码 | `src/core/render/*.rt`（纯 Rattle 重写） |
| `src-tauri/src/doc.rs` | 121 | 读文件、16 MiB 上限、UTF-8 校验、标题 | `src/core/doc.rt` |
| `src-tauri/src/state.rs` | 210 | `window.json` 读写、合理性校验 | `src/core/state/*.rt`（自带小 JSON 编解码） |
| `src-tauri/src/commands.rs` | 44 | Tauri 命令 | 消失（逻辑并入 `app.rt`，平台调用走 `platform.rt`） |
| `ui/app.js` | 80 | invoke、拖拽事件、Ctrl+P、拦截链接、右键 | 删除，等价能力由 C 壳信号 + Rattle 事件循环实现 |
| `ui/index.html` | 110 | 页面骨架、提示/错误条、打印 CSS | `ui/shell.html`（模板，由 Rattle 填内容） |
| `ui/github-markdown.css` | 1124 | vendored 样式 | 原样保留，`include_str!` 编译期内嵌 |
| `scripts/*` | 573 | 默认程序注册、图标生成 | 保留，改图标路径与构建说明 |
| `src-tauri/`（Cargo、tauri.conf、capabilities、build.rs） | — | Rust/Tauri 构建 | 删除（git 历史可回退） |

### 2.2 行为基线（验收逐条对照）

1. `mojian 文件.md` 打开即预览；无参数显示空状态提示；拖 `.md` 进窗口可打开。
2. 界面只有正文，无源码区、无工具栏；窗口标题先是"墨见"，打开后为文件名。
3. 渲染口径：GFM 表格、删除线、任务列表、自动链接、脚注；不生成标题锚点；原始 HTML 整段丢弃（`<!-- raw HTML omitted -->`）；危险链接被过滤；代码块保留 `language-xxx` 类名；中文标点与加粗组合按 comrak 输出。
4. 本地图片：相对路径、根路径改写成 `file://` 绝对地址；空格与中文百分号编码；已有 `%XX` 不重复编码；带 scheme 地址（`https://`、`data:`、`mailto:`、`#`）原样保留。
5. 打印：窗口内右键弹原生菜单"打印"；`Ctrl+P` 同样触发；走系统打印对话框；`@media print` 隐藏提示/错误条、白底、表格代码块不跨页断。
6. 错误处理：不存在、非 UTF-8、超 16 MiB 在页面内显示可读中文错误条，不弹窗、不崩溃。
7. 窗口状态：`~/.config/mojian/window.json`（尊重 `XDG_CONFIG_HOME`）字段与语义保持兼容（`width/height/x/y/maximized/delta_width/delta_height`）；缺失 `delta_*` 的旧文件可读；损坏或数值离谱则忽略；Wayland 下位置不生效这一已知限制不变。
8. 产物：单个可执行文件，拷到 `~/.local/bin/mojian` 即用；`scripts/set-default.sh` 仍能把 .md 默认程序设为墨见。
9. 链接不可点击（点击不导航走窗口）。

## 3. 环境与可行性核查（本机实测）

| 项 | 事实 |
|---|---|
| 平台 | Ubuntu 26.04.1，GNOME / Wayland（与项目原目标一致） |
| Rattle 编译器 | 本地 Rattle 检出中 `build/rattle` 已构建；`rattle --help` 可用；Bazel 9.3.1，缓存约 9.4 GB |
| Rattle 语言能力 | 类 Rust 语法；`#![dialect(Rust)]` 免契约方言，也可与纯 Rattle 模块混用；`std` 有 `fs`、`env::args`、`thread`、`path`、`ffi`、`f64` 解析/格式化、`include_str!` |
| FFI | `extern "C"` 支持数字、指针、`#[repr(C)]` 结构体、`&str -> String`、导出 `extern "C" fn`；C 通过 `cc_deps` 编进 image，再由 Rattle 链接成单文件；调用方需给 `axioms` 或 `proved = False` |
| 证明体系 | 纯 Rattle：`requires/ensures` + `specs/` + `proofs/`（AnTT），`#[test]` 随构建验证；`#[total]` 证不 panic 且终止 |
| 系统库 | `pkg-config webkit2gtk-4.1` = 2.52.6、`gtk+-3.0` = 3.24.52，头文件齐全；`WebKitPrintOperation.h` 中 `webkit_print_operation_new` / `webkit_print_operation_run_dialog` 存在；gcc、rustc/cargo 在 PATH |
| 已知限制（官方文档） | Research preview，不维护、未做安全审计；无包管理器/过程宏/build script，不能把 Tauri 的 crate 生态搬进来；只支持 x86-64 Linux；有 `cc_deps/rust_deps` 时由 libc 启动进程、image 会带 Rust 的 std，体积会增加数 MB；`html` 里多个模块不适合单文件过大（约千行拆 crate） |

结论：GUI 只能走系统库。直接用 Rattle 调 GTK3/WebKitGTK 的 C API 可行，但让 Rattle 直接面对 `GtkWidget*`、GObject 信号、GLib 可变参类型系统很笨重；**用一层 C 薄壳把 GTK 封成简单函数 + 事件队列**是成本最低、也最容易保持行为一致的做法。

## 4. 方案选型

| 方案 | 做法 | 结论 |
|---|---|---|
| **A. Rattle 全量重写 + C 薄壳（推荐）** | 逻辑全在 Rattle；C 壳只做窗口/WebView/打印/菜单/拖拽/几何查询；Bazel + `rattle_binary` 出单文件 | 彻底去掉 Rust/Tauri/comrak；可证明边界清晰；渲染器要自己重写（主要工作量） |
| B. Tauri 壳保留，核心换成 Rattle | 把 `render/doc/state` 编成 Rattle 共享库，由 Tauri 进程 dlopen/子进程调用 | 否决：Tauri 依赖树无法用 Rattle 编译；Rattle 库要求 `-z nodelete`、独立堆、构造函数顺序，混跑两套运行时非常脆弱；只算局部替换，不是重构 |
| C. Rattle 外壳 + FFI 调 comrak | 渲染仍由 Rust 的 comrak 完成，经 `rust_deps` 接入 | 备选/降级：保真度最高，但仍拖 Rust 工具链与 comrak，FFI 契约只能当公理，Rattle 侧可验证的东西变少；**只作为渲染金样的 oracle 和万不得已的退路** |

方案 A 下渲染器用纯 Rattle 重写是风险最高、也最能体现 Rattle 价值的一块；M1 先用"金样对照 + 测试"锁定口径，再在 M5 上契约和证明。

## 5. 目标架构

```
┌──────────────────────────── 单文件可执行 mojian ────────────────────────────┐
│  Rattle 侧（逻辑全部在这里）                                                │
│  src/main.rt ── 事件循环：shim_wait_event → 分发 → 调 app                   │
│  src/app.rt  ── 打开文档/错误页/提示页/页面组装/关闭前保存窗口状态          │
│  src/cli.rt  ── argv 解析                                                   │
│  src/platform.rt ── extern "C" 声明与薄封装（唯一接触 FFI 的 Rattle 文件）  │
│  mojian_core（纯 Rattle，无 FFI，M5 起带契约与证明）                        │
│    core/render：html 转义、url 改写与百分号编码、块解析、行内解析、脚注     │
│    core/doc：读文件、16 MiB 上限、UTF-8 校验、标题与所在目录               │
│    core/state：窗口状态 JSON 解析/格式化、is_sane、配置路径                │
├──────────────────────────── C 薄壳（platform/） ────────────────────────────┤
│  gtk_shim.c：GtkApplicationWindow + WebKitWebView；GtkMenu(打印)；         │
│  Ctrl+P；drag-data-received；decide-policy 拦导航；webkit_print_operation； │
│  窗口尺寸/位置/最大化查询与设置、显示器范围；所有信号只往 C 事件队列里塞   │
│  事件，不回调 Rattle                                                        │
└──────────── 动态链接系统库：webkit2gtk-4.1 / gtk-3 / glib / libc ──────────┘
```

### 5.1 为什么让 C 只"排队"，不直接回调 Rattle

Rattle FFI 文档明确：**外部代码调用 Rattle 导出的程序不能有 verdict（要 `proved = False`）**；而 C → Rattle 单向调用不存在这个问题。所以 GTK 信号处理函数里只做一件事：把事件（拖入的路径、打印请求、关闭请求、对齐定时器滴答）推进 C 侧的固定容量队列。Rattle 主循环反过来调用：

```rattle
loop {
    let ev = platform::wait_event();       // 内部 gtk_main_iteration() 阻塞取事件
    match ev {
        Event::OpenPath(path) => app::open(&path),
        Event::Print => platform::print_dialog(),
        Event::Close => { app::save_window_state(); platform::quit(); break; }
        Event::Tick => app::align_size_tick(),
        Event::None => {}
    }
}
```

这样 Rattle 只调 C（单向 import），M5 想在顶层开 verdict 时可以用 `axioms` 声明 C 壳公理，而不是被 "foreign calls Rattle" 一票否决。

### 5.2 C 薄壳接口（`platform/gtk_shim.h`，Rattle 侧 `platform.rt` 一一对应）

```c
int  shim_init(void);
void shim_show_window(double w, double h, int has_pos, double x, double y, int maximized);
int  shim_wait_event(MojEvent *out);        /* 1=拿到事件，0=退出；路径由 shim_event_free 释放 */
void shim_event_free(MojEvent *ev);
void shim_set_title(const char *title_utf8);
void shim_load_html(const char *html, const char *base_uri);
void shim_print_dialog(void);
int  shim_get_window_state(MojWindowState *out); /* 逻辑尺寸/位置/是否最大化，含装饰口径 */
void shim_set_window_size(double w, double h);
void shim_screen_bounds(MojScreenBounds *out);   /* 可用区域与 MARGIN/FLOOR 判断所需数据 */
void shim_quit(void);
```

- 事件枚举：`NONE / OPEN_PATH / PRINT / CLOSE / TICK`。
- `shim_load_html` 走 `webkit_web_view_load_html(webview, html, base_uri)`，`base_uri` 用文档所在目录的 `file://` 地址或 `about:blank`。
- 打印：`webkit_print_operation_new(webview)` + `webkit_print_operation_run_dialog(op, NULL)`；`@media print` 由 WebKit 打印媒体直接生效。
- 右键菜单：接 WebKitWebView `context-menu` 信号，自建 GtkMenu 只放"打印"，activate 时入队 `PRINT`。
- `Ctrl+P`：窗口 `key-press-event` 里判断 Ctrl+P 入队 `PRINT`（返回 TRUE 吃掉按键）。
- 拖拽：在 WebView 上 `gtk_drag_dest_set(..., text/uri-list ...)`，`drag-data-received` 里用 `gtk_selection_data_get_uris` + `g_filename_from_uri` 取首个路径入队 `OPEN_PATH`（M0 spike 先验证 WebKit 自身拖拽是否会抢事件）。
- 导航拦截：`decide-policy` 一律 `webkit_policy_decision_ignore`（替代原 `app.js` 的链接 `preventDefault`）。
- 尺寸口径：GTK 的 `gtk_window_get_size` 与 `gtk_window_resize` 同源，理论上不再需要 Tauri 时代的 52×89 装饰差值补偿。M0 实测"设置 → 读回"是否闭合；若仍有偏差，保留 `delta_width/delta_height` 的实测-反推逻辑，用 GLib 定时器（`g_timeout_add` → 入队 `TICK`）替代原来的线程 sleep 轮询。
- `window.json` 的 `delta_*` 字段继续原样读写，旧配置兼容。

### 5.3 页面与 CSP（无 JS）

- `ui/shell.html` 只保留 `<head>`（meta charset、CSP、`<style>` 占位）与 `<main>` 骨架；`ui/github-markdown.css` 原样内嵌。Rattle 的 `page.rt` 负责拼三种页面：预览页（含渲染后的 `<article class="markdown-body">`）、空状态提示页、错误条页。错误条/提示条样式从原 `index.html` 原样搬入。
- 没有 `app.js`：标题由 `shim_set_title` 设置；滚动到顶由 `shim_load_html` 重新加载天然满足。
- CSP 收紧为 `default-src 'none'; img-src file: data: https:; style-src 'unsafe-inline'`（不再需要 `script-src`、`'self'`）。
- 拖拽高亮（原 `body.dragging` 虚线框）无 JS 不便切换，一期先省略，M4 视需要再加（可选：C 壳用 `webkit_web_view_run_javascript` 切 class，属于可接受的小妥协）。

### 5.4 核心库接口（`mojian_core`）

```rattle
// core/render
pub fn to_html(markdown: &str) -> String;
pub fn to_html_with_base(markdown: &str, base: &str) -> String;
pub fn rewrite_image_url(url: &str, base: &str) -> String;
pub fn encode_path(path: &str) -> String;

// core/doc
pub const MAX_BYTES: u64 = 16 * 1024 * 1024;
pub struct Doc { pub path: String, pub title: String, pub html: String }
pub enum DocError { Io(String), NotUtf8, TooLarge(u64) }
impl DocError { pub fn message(&self) -> String; }
pub fn load(path: &str) -> Result<Doc, DocError>;

// core/state
pub struct WindowState { width: f64, height: f64, x: f64, y: f64, maximized: bool, delta_width: f64, delta_height: f64 }
impl WindowState { pub fn default() -> WindowState; pub fn is_sane(&self) -> bool; }
pub fn config_path() -> Option<String>;
pub fn load_from(path: &str) -> Option<WindowState>;
pub fn save_to(path: &str, state: &WindowState) -> Result<(), String>;
```

渲染器内部拆分（便于小函数证明）：`html.rt`（文本/属性转义）、`url.rt`（改写 + 编码）、`blocks.rt`（块级 AST：标题、围栏/缩进代码、引用、列表、表格、脚注定义、段落、原始 HTML 丢弃）、`inlines.rt`（行内：转义、代码 span、强调/删除线定界符算法、链接与图片、自动链接、硬换行、实体、任务列表复选框）、`footnotes.rt`（收集与文末输出）。

`core/state/json.rt` 写一个只覆盖本文件形态（扁平对象、6 个已知键、数字/布尔）的小解析器与 pretty 输出器，数值格式与 serde 输出一致（整数显示为 `1000.0`，小数保留最短往返），解析失败/多余字段/缺失 `delta_*` 的行为与原 `serde` 路径一致（缺失 `delta_*` 默认 0，其余必填，未知字段容忍）。

## 6. 证明与测试策略

| 层级 | 内容 | 时机 |
|---|---|---|
| L1 单元测试 | 原 24 项测试逐条移植为 Rattle `#[test]`（render 11、doc 5、state 8），断言文字与用例不变；新增页面拼装、CSP、事件分发、C 壳参数字符串等测试 | M1–M4 |
| L2 金样对照 | 删旧代码**之前**，用现版 comrak 1.4.0 为 `examples/demo.md` + 边界语料（嵌套/松散列表、中文标点加粗、表格对齐、脚注引用、原始 HTML 块与行内、危险链接、空格/中文/`./`/根路径/%XX/远程图片、语言标记围栏、缩进代码、硬换行、转义字符）生成 HTML 快照进 `tests/fixtures/`；Rattle 渲染器逐字节比对，差异必须显式记录并接受 | M0 抓快照，M1 对齐 |
| L3 契约与证明 | `mojian_core` 从 Rust 方言转成纯 Rattle：`html::escape_*`（输出字母表不含裸 `<` `>`）、`encode_path`（输出只含安全字符集、已有 `%XX` 保留）、`rewrite_image_url`（带 scheme 原样返回；相对/根路径产出 `file://` 前缀）、`doc::load`（超限必在读取前返回 `TooLarge`；非 UTF-8 返回 `NotUtf8`）、`state::load_from`（只有 `is_sane` 才返回 `Some`）；循环写不变量与 measure。每个关键契约做一次"故意改坏 → 证明失败"的反证。验证边界（C 壳、GTK/WebKit、glibc、Rattle 前端、AnTT 检查器）写进 README | M5 |
| L4 手工验收 | 真实 GNOME/Wayland 会话下：启动、拖拽、右键打印、Ctrl+P、打印预览分页、窗口还原、错误文件；沿用原方案的已知盲区，不假装已自动验证 | M0、M4、M6 |

证明目标里不承诺的部分：`render` 的"输出一定是安全 HTML"作为 AnTT 定理需要给渲染器写结构规约，M5 先做 L3 的函数级契约与不变量；把"输出不含 `<script`"留作测试/fuzz 性质与延伸目标，不弱化、不虚报。

## 7. 目录结构（重构完成后）

```
mojian/
├── MODULE.bazel / BUILD.bazel / .bazelrc   # Bazel 模块；local_path_override 指向本机 Rattle
├── LICENSE
├── src/                                    # Rattle 代码
│   ├── main.rt / app.rt / cli.rt / platform.rt / page.rt
│   └── core/{lib.rt, render/, doc.rt, state/}
├── specs/  proofs/  lemmas/                # AnTT（mojian_core 的规约与证明）
├── platform/{BUILD.bazel, gtk_shim.c, gtk_shim.h}
├── ui/{shell.html, github-markdown.css, LICENSE-github-markdown-css}
├── assets/icons/{icon.png, icon-512.png}
├── examples/demo.md
├── scripts/{set-default.sh, install_icon.py, make_icon.py, make_icon_candidates.py}
├── tests/fixtures/
└── docs/{rattle-重构方案.md, 开发方案.md, 实施记录.md}
```

构建：`bazel build //:mojian`（产物 `bazel-bin/mojian`，单文件）；快速迭代 `bazel run //:mojian.dev` 或 `rattle build --unproved --incremental`；测试 `bazel test //tests/...`。`MODULE.bazel` 用 `local_path_override(module_name = "rattle", path = "/home/walt/Projects/rattle/rattle")`（路径写死并在 README 注明换成自己的 Rattle 仓库位置）。

## 8. 里程碑与任务拆解

### M0 工具链与 GUI 可行性 spike（先过闸门，再写业务代码）

**Files**：`MODULE.bazel`、`BUILD.bazel`、`platform/gtk_shim.{c,h}`（最小版）、`src/main.rt`（最小版）、`docs/spike记录.md`；同时先抓 comrak 金样到 `tests/fixtures/`。

- [ ] 建 Bazel 模块，`bazel build //:mojian_spike` 跑通 Rattle → `cc_deps` → image 链接，记录首次/增量耗时与二进制体积
- [ ] C 壳开窗 + WebKit 加载一段写死 HTML；验证中文显示、`@media print` 分页样式可用
- [ ] spike 四项：右键 `context-menu` 替换为"打印"、`Ctrl+P`、`drag-data-received` 拿 `.md` 路径、`webkit_print_operation_run_dialog` 能弹系统打印对话框（人工确认）
- [ ] spike 窗口几何：GTK 设置尺寸 → 读回是否一致（决定是否保留 delta 逻辑）；X11 下位置可用、Wayland 下行为符合预期
- [ ] 用 `cargo test`（旧代码仍在）导出 `to_html` / `to_html_with_base` 金样（demo.md + 边界语料）
- [ ] 提交

**验收（Go/No-Go）**：可执行文件能出窗、加载 HTML、四类交互信号都能入队；若拖拽或打印在 WebKitGTK 2.52 上不成立，先停下来给出替代（如窗口级 drag dest / 页面内 `window.print()`）再继续。

### M1 渲染核心 + 文档读取（纯 Rattle，带测试）

**Files**：`src/core/render/*.rt`、`src/core/doc.rt`、`src/core/lib.rt`、`tests/fixtures/`、`tests/core_tests.rt`（或各文件 `#[cfg(test)]` 模块）。

- [ ] 先写移植的 render 11 项测试（函数名保持 `table_and_strikethrough_render`、`task_list_renders_checkbox`、`fenced_code_keeps_language_class`、`raw_html_is_dropped`、`heading_has_no_id_anchor`、`local_images_become_file_urls`、`existing_escapes_are_not_double_encoded`、`spaces_in_angle_bracket_paths_are_encoded`、`non_ascii_paths_are_percent_encoded`、`remote_images_are_untouched`、`root_paths_are_absolute`）
- [ ] 实现 `html`/`url`/`blocks`/`inlines`/`footnotes`，跑通金样对照
- [ ] 移植 doc 5 项测试并实现 `MAX_BYTES`、UTF-8 校验、标题、`absolute` + 父目录；错误文案逐字一致
- [ ] 提交

**验收**：L1 16 项 + L2 金样全部通过；渲染器在 `#![dialect(Rust)]` 下构建通过。

### M2 窗口状态（纯 Rattle）

**Files**：`src/core/state/{mod.rt, json.rt}` 及测试。

- [ ] 移植 state 8 项测试（`roundtrip_through_json`、`old_config_without_delta_still_loads`、`insane_delta_is_rejected`、`insane_values_are_rejected`、`save_then_load_from_file`、`missing_file_returns_none`、`garbage_file_returns_none`、`insane_file_is_ignored`）
- [ ] 小 JSON 解析/输出器；确认与现有 `~/.config/mojian/window.json` 双向兼容
- [ ] 提交

**验收**：L1 累计 24 项全过；旧配置文件原样可读、新写文件旧版也能读。

### M3 平台壳完整实现

**Files**：`platform/gtk_shim.{c,h}`、`src/platform.rt`、`src/page.rt`、`ui/shell.html`。

- [ ] 事件队列、五类事件、`shim_load_html` 带 base URI、CSP meta
- [ ] 页面三种形态（预览 / 提示 / 错误条），CSS 内嵌；无 JS
- [ ] 显示器范围、`clamp_to_screen`/`position_is_on_screen` 所需的 C 查询接口
- [ ] 提交

**验收**：可用 Rattle 测试桩驱动导出事件；C 壳单独能完成开窗、加载、打印、菜单、拖拽。

### M4 应用接线（可交互可用）

**Files**：`src/main.rt`、`src/app.rt`、`src/cli.rt`；更新 `scripts/set-default.sh`（图标路径）与 `.gitignore`；**删除** `src-tauri/`、`ui/app.js`、`ui/index.html`（由 `ui/shell.html` 取代）、旧 `Cargo.*`。

- [ ] argv 首个非 `-` 参数 → 启动加载；无参数提示页；拖拽打开；错误页文案
- [ ] 标题栏：初始"墨见"，打开后文件名
- [ ] 右键打印 / Ctrl+P → 系统打印对话框；打印样式验证
- [ ] 关闭前查询窗口状态 → `is_sane` → 保存；启动恢复尺寸/位置/最大化；实测不再"越开越大"
- [ ] 默认程序脚本改指新图标位置并实测 `gio open` 能拉起
- [ ] 提交

**验收**：2.2 节 1–9 条逐条人工对照通过（L4）；L1 24 项仍全绿。

### M5 契约与证明

**Files**：`src/core/**` 从方言转纯 Rattle；`specs/`、`proofs/`、`lemmas/`；`BUILD.bazel` 中 `mojian_core` 为 `rattle_library`、顶层按需设 `axioms`。

- [ ] `html`、`url`、`doc`、`state` 先加固契约（§6 L3 列表），循环补不变量与 measure
- [ ] `render` 块/行内解析按函数补边界契约（不 panic、进度的界、输出长度界）
- [ ] `bazel build //:mojian` 走通带 `axioms` 的 verdict；列出 `.axioms` 清单进 README（验证边界）
- [ ] 关键契约做"改坏即失败"反证
- [ ] 提交

**验收**：`bazel build //...` 0 退出；若有模块无法完成证明，如实列出未决 goal 与原因，不用 `proved = False` 蒙混 `mojian_core`。

### M6 打包、文档与验收

**Files**：`README.md`、`docs/开发方案.md`（或新增 `docs/实施记录.md`）、`BUILD.bazel` release 设置。

- [ ] 记录二进制体积、`ldd` 依赖、冷启动时间，与原版对比；更新体积指标（见风险 R7）
- [ ] README 重写：依赖（Rattle 仓库、Bazel、GTK/WebKit 开发包）、构建、用法、渲染口径、已知限制、验证边界
- [ ] 按验收清单逐条过，演示文档在真机打印一次
- [ ] 提交

**验收**：DoD 全过；方案/实施记录与实际一致。

## 9. 风险与对策

| 编号 | 风险 | 影响 | 对策 |
|---|---|---|---|
| R1 | CommonMark/GFM 边角太多，纯 Rattle 渲染器难以逐字节追平 comrak | 预览观感回退 | 接受的口径由金样语料显式定义；列表/强调等算法按规范实现并用规范示例测；若某类边角反复卡住，再与你确认是否对渲染器单独降级到方案 C |
| R2 | Rattle 是 research preview，未审计、不维护，存在已知漏洞与证明生成器缺陷 | 工具链不可靠 | 钉死本机这一份 checkout 与 commit；核心逻辑保持纯函数、可单测；不把它用在不可信输入之外的生产场景，README 如实声明 |
| R3 | FFI 与 verdict 的冲突 | 顶层无法无条件 proved | C 壳只入队不回调 Rattle；核心库单独验证；顶层用 `axioms` 列出 C 壳公理并公开清单 |
| R4 | Bazel 首次构建慢、依赖本地 Rattle 检出与 9.4G 缓存 | 环境迁移即卡住 | M0 先量耗时；README 写清 Rattle 仓库路径与 override 写法；保留构建脚本与产物副本 |
| R5 | 无截图/桌面自动化，打印对话框、分页、Wayland 行为只能人工看 | 盲区 | 沿用原方案做法：spike 先行，人工验收清单化，不声称自动验证 |
| R6 | GTK 尺寸口径仍有偏差或 Wayland 位置限制 | 窗口还原回归 | M0 实测；必要时保留 delta 实测逻辑；Wayland 限制照旧写进 README |
| R7 | 二进制体积超过原 ≤10 MB 目标（image 会带 Rust std；动态链接 WebKit/GTK 不变） | DoD 指标落空 | M0 实测后给出新预算（预计 10–20 MB 量级），与原版对比记录；不靠 strip 破坏链接（Rattle 要求 strip image） |
| R8 | WebKit 拖拽/右键信号被内部处理抢走 | 拖拽或菜单失效 | M0 逐项 spike；备选：窗口级 drag dest、`button-press-event` 手动弹菜单 |
| R9 | 手写 JSON 与 serde 行为细节有出入（浮点文本、未知字段、转义） | 旧配置读不了或写坏 | 金样测试覆盖：旧格式、缺 delta、垃圾文本、离谱值、负坐标、小数；浮点用 `f64` Display/FromStr 并测最短往返 |
| R10 | 核心模块转纯 Rattle 后证明量超预期（每个运算/下标都是 goal） | M5 拖期 | 先用方言保安全把 M1–M4 跑通；M5 按模块、按函数逐个转，先低层后高层；写小函数、标循环、准备 lemma；未完成项如实列出 |
| R11 | 危险链接过滤、原始 HTML 丢弃等安全口径重写时走样 | 本地 md 注入/跳转 | 作为金样与安全用例重点；规则写成纯函数并加反例测试 |

## 10. 验收清单（DoD）

- [ ] `mojian 文件.md` 打开即预览，GitHub 风格，界面无源码区、无工具栏；拖 `.md` 入窗可打开
- [ ] 渲染口径与 comrak 金样一致（含原始 HTML 丢弃、危险链接过滤、本地图片 `file://` 改写与编码、无标题锚点）
- [ ] 右键菜单"打印"与 `Ctrl+P` 弹出系统打印对话框；打印预览无提示条、白底、分页不断表格/代码块
- [ ] `~/.config/mojian/window.json` 兼容既有文件；尺寸/最大化可还原，不再越开越大；位置在 X11 生效、Wayland 限制如实说明
- [ ] 错误输入（不存在 / 非 UTF-8 / 超 16 MiB）显示页面内可读提示，不崩溃
- [ ] `bazel build //...` 通过（含 `mojian_core` 的证明）；L1 24 项 + L2 金样全绿
- [ ] 产物为单个可执行文件，`scripts/set-default.sh` 可注册并设为 .md 默认程序
- [ ] README 写清依赖/构建/用法/已知限制/验证边界

## 11. 需要你拍板的四件事（未回复前按推荐项执行）

1. **渲染器路线**：推荐纯 Rattle 重写 + comrak 金样对照（方案 A）；若你更看重零风险保真，可只把渲染器改为 FFI 调 comrak（方案 C）。
2. **证明深度**：推荐分阶段——M1–M4 用 Rust 方言保安全并跑通功能，M5 再把 `mojian_core` 转纯 Rattle 写契约与证明。
3. **体积指标**：原 ≤10 MB 可能保不住（Rattle image 自带 Rust std），接受 M0 实测后重定预算吗？
4. **旧代码清理时机**：推荐 M4 功能验收通过后再删 `src-tauri/` 与 `ui/app.js`（git 历史随时可回退），不在 M0 就删。
## 12. 实施进展与未决项（截至 2026-12-21）

### 已完成并提交（commit `b569d11`）

- **M0–M4**：Bazel + 本机 Rattle；GTK3/WebKitGTK C 薄壳；`mojian_core` 六模块与 15 份 comrak 金样、25 项测试；Rattle 外壳（`src/{main,app,cli,page,platform,ui_assets}.rt`）、无 JS 的 `ui/shell.html`、图标迁到 `assets/icons/`、旧 `src-tauri/` 与 `ui/app.js`/`ui/index.html` 删除。

### M5 当前状态（已实现部分 + 未决目标）

**已完成（`bazel build //core:mojian_core` 通过）**：

- `core/BUILD.bazel` 收敛为 `unproved = ["doc", "state"]`；根 `core/src/lib.rt` 切为纯 Rattle；`html.rt`、`url.rt` 为纯 Rattle；Rust 方言的 IO/测试入口加 `#[unconfined]`。
- 新增 `core/specs/Lib.antt`、`core/proofs/{Lib,Invariants,Lemmas}.antt`。
- 已证明：`html::{escape_text, escape_attr, escape_href, bytes_to_string}` 的 `NoRaw`；`url::encode_path` 的 `PctForm`；`url::{hex_digit, is_hex, is_safe, starts_with_str, contains_str, is_ascii_ws_byte, has_edge_space}` 的契约；`url::rewrite_image_url_trimmed` 的精确 passthrough/`FileTail`/`shape` 契约；`url::rewrite_image_url` 在 `NoEdgeWhitespace` 前提下的原样返回/`file://` 分类契约及无条件 `shape` 契约。
- 变异反证三项（`escape_text`、`encode_path`、`rewrite_image_url_trimmed`）均“改坏 → 证明失败 → 恢复通过”；`bazel test //core:mojian_core_test --nocache_test_results --test_output=summary` 25 passed, 0 failed。

**未决目标（如实保留，未用 `proved = False` 蒙混 `mojian_core`）**：

1. `doc::load`：尚未证明“超 16 MiB 在读取前返回 `TooLarge`”与“非 UTF-8 返回 `NotUtf8`”的 IO 契约；`doc` 仍在 `unproved` 名单。
2. `state::load_from`：尚未证明“只有 `is_sane` 通过才返回 `Some`”；`state` 仍在 `unproved` 名单。
3. `inline`、`render`、`doc`、`state` 仍标 `#![dialect(Rust)]`，没有 AnTT 契约，尚未迁成纯 Rattle；计划中的 `render` 边界契约（不 panic、进度界、长度界）未落地。
4. `url::rewrite_image_url` 对带首尾 ASCII 空白输入的完整分类契约尚未写成无前提形式（目前只证 helper 精确契约 + 无条件 `shape` 分支）。
5. 顶层 `//src:mojian` 依赖 C 薄壳 FFI，采用 `proved = False` 而非 `axioms` 清单；未声明自定义 axioms。

### M6 当前状态

- README 已按 Rattle/Bazel 现状重写；`docs/开发方案.md` 顶部标注历史文档；`docs/spike记录.md` 已补 M5/M6 记录。
- 实测：`bazel-bin/src/mojian` 4,545,552 字节（约 4.5 MB，未 strip，含 debug_info），沿用 ≤10 MB 预算仍满足；`readelf -d` 直接 NEEDED 均为系统库（WebKitGTK/GTK3/soup/JavaScriptCoreGTK 等及其传递依赖），无捆绑 Rust/Tauri 运行时；Wayland 下调试运行冷启动到首次 `load event` 约 0.70–0.73 s（含调试日志，量级参考）。
- 路径清理：`scripts/set-default.sh` 已指向 `assets/icons/`；无 `src-tauri`/cargo/tauri 构建残留（测试语料与金样中的 `../src-tauri/icons/icon.png` 为渲染输入字符串，保留不改；`MODULE.bazel` 的 `cargo-nightly` 属 Rattle/Bazel 的 Rust 工具链下载项）。
- 未完成的人工验收：真实打印对话框与打印样式、右键菜单、`Ctrl+P`、拖拽打开、点击关闭保存窗口状态、`scripts/set-default.sh` 实测 `gio open` 等仍需人工逐项过（自动冒烟只验证页面加载事件）。

### 后续更新（2026-12-21 审计与优化）

- 审计发现并修复 8 项问题（Issue #1–#8）：危险自动链接过滤、嵌套深度上限（24 层）、非普通文件读取、NUL 截断、事件缓冲 NUL 结尾、拖拽纯文本判定、`set-default.sh` 转义与容错、嵌套链接。
- 优化项（Issue #9–#14）：当前文件变更自动刷新（监听父目录 + 80ms 去抖，支持原子替换/删除/重建）；与 comrak 1.4.0 的 62 组差分测试（修复 `~~~`、非法数值实体、裸邮箱自动链接、重复脚注引用、多段脚注 5 类差异，记录见 `docs/comrak差异清单.md`）；确定性模糊测试；金样副本同步校验脚本；测试数增至 37 项；桌面交互验收记录见 `docs/验收清单.md`。
