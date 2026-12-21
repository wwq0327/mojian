# Rattle 迁移实施记录（M0–M6）

## M0：工具链与 GTK/WebKit 薄壳

- Bazel 9.3.1 + 本地 Rattle 检出（`local_path_override`，本机可用 `user.bazelrc` 的 `--override_module` 覆盖路径）。
- GTK3/WebKitGTK 头文件用 `genrule` 调 `gcc $(pkg-config --cflags)` 编译成 `libgtk_shim.a`，再由 `cc_import` + `cc_library` 链接。
- Wayland（`WAYLAND_DISPLAY=wayland-0 GDK_BACKEND=wayland`）下验证：
  - 窗口 `1000×800` 读回一致，`gtk_window_resize(900,700)` 读回 `900×700`，**不需要** Tauri 时代的装饰差值补偿（`delta_*` 字段仍保留兼容旧配置，实测为 0）。
  - `has_position=0`（Wayland 不能由应用定位窗口；X11 才为 1）。
  - `webkit_web_view_load_html` 的首次导航需放行，之后导航一律忽略。
- 原 `spike/` 临时程序已删除；M0 产物已并入正式 C 壳与主程序。

## M1/M2：纯逻辑核心 `mojian_core`

- 模块：`html` / `url` / `inline` / `render` / `doc` / `state`（Rattle Rust 方言）。
- 渲染口径以 comrak 1.4.0 金样为准：15 份语料在 `tests/fixtures/`，测试从 `core/src/fixtures/` 内嵌比对，**15/15 PASS**。
- 移植原 24 项测试（render 11、doc 5、state 8）+ 1 项金样循环比对：`bazel test //core:mojian_core_test` → **25 passed, 0 failed**。
- 踩坑：`std::fs::current_dir` 不存在，应为 `std::env::current_dir`；路径用 `std::path::{absolute, Path, PathBuf}` 与 `to_string_lossy` 转 `String`。
- `include_str!` 只读 crate 根目录（`core/`）内文件，金样复制到 `core/src/fixtures/` 供测试内嵌；`tests/fixtures/` 保留为语义上的金样源。

## M3/M4：Rattle 外壳与页面

- 文件：`src/{main,app,cli,page,platform,ui_assets}.rt`；`ui/shell.html` 无脚本模板，CSP `default-src 'none'; img-src file: data: https:; style-src 'unsafe-inline'`，样式由 `scripts/embed_ui.py` 内嵌进 `src/ui_assets.rt`。
- C 壳：事件队列改为内联 4096 字节路径缓冲（无需释放）；新增最近非最大化几何跟踪，供最大化状态下关闭时保存；WebKit 放行 `file://` 本地图片访问。
- 主循环：`shim_wait_event` 轮询事件（OPEN_PATH/PRINT/CLOSE/TICK），几何对齐用 60ms 一次性 tick 状态机，不再另开线程。
- 旧 `src-tauri/`、`ui/app.js`、`ui/index.html` 已删除；图标迁到 `assets/icons/`，脚本路径同步更新。
- 产物：`bazel-bin/src/mojian`（约 4.5 MB），`bazel build //src:mojian` 通过；Wayland 下冒烟验证：打开 `examples/demo.md`、空参数提示页、不存在文件错误页均完成页面加载（load 事件 0/2/3）。


## M5：契约与 AnTT 证明

### 结构收敛

- `core/src/lib.rt` 切回无 dialect 标记的纯 Rattle 根（`#![targets("x86_64-linux")]`），`html.rt`、`url.rt` 为纯 Rattle；`inline.rt`、`render.rt`、`doc.rt`、`state.rt`、`tests.rt`、`fixture_data.rt` 仍标 `#![dialect(Rust)]`。
- `core/BUILD.bazel` 的 `mojian_core` 收敛为 `unproved = ["doc", "state"]`（测试目标名字以 `tests-` 开头，不能放进 `unproved`，否则报 `error: no function's name starts with tests-`）。
- Rust 方言模块中的 IO 入口加 `#[unconfined]`：`doc::load`，`state::{config_path, home_default_config, env_nonempty, load, save, load_from, save_to}`，以及 `tests.rt` 的临时路径辅助函数与每个 `#[test]` 函数（`#![unconfined]` 非法，报 `this attribute can't go here`）。

### 规约（`core/specs/Lib.antt`）

- 既有 `NoRaw`；新增 `HexByte`、`PathByte`、`PctForm`（按 0/1/2/3+ 字节结构递归，`%` 后必须紧跟两个十六进制字节）、`HasPrefix`、`HasInfix`（带 UTF-8 边界与 `specs.pattern.StartsWith` 的存在性）、`IsPassthrough`（空串、`#`、`data:`、`mailto:`、含 `://`）、`FileTail`（`file://` 前缀 + `PctForm` 尾部）、`TrimsAscii`、`IsSpaceByte`、`NoEdgeWhitespace`。
- 证明辅助 `core/proofs/Lemmas.antt`：`path_lt`、`hex_lt`、`pct_triple`、`pct_add_safe`、`pct_append`、`pct_append_byte`、`append3_encode`、`pct_append_triple`、`hex_not_raw`、`no_raw_append`。
- `core/proofs/Lib.antt` 的 `default_tactic` 注册以上引理；`core/proofs/Invariants.antt` 为 `html-escape_text`、`html-escape_href`、`url-encode_path` 给出循环不变量（`NoRaw` / `PctForm`）。

### 已验证契约（`bazel build //core:mojian_core` 通过）

- `html::escape_text` / `escape_attr` / `escape_href` / `bytes_to_string`：`ensures { specs.NoRaw result }`。`escape_href` 改用 `hex_digit` 算术生成 `%XX`，删掉十六进制常量表。
- `url::encode_path`：`ensures { specs.PctForm result }`；不再是手工边界切片与查表。
- `url::hex_digit`（`n < 16`）、`is_hex`、`is_safe`、`starts_with_str`（双向 `HasPrefix`）、`contains_str`（双向 `HasInfix`）、`is_ascii_ws_byte`、`has_edge_space`。
- `url::rewrite_image_url_trimmed`：精确契约——`IsPassthrough` 成立则原样返回 `original`，否则输出 `FileTail`，且始终满足 `result ≡ original ⊎ FileTail result`。
- `url::rewrite_image_url`：在 `NoEdgeWhitespace` 前提下证明“原样返回 / 写 `file://`”两条分类契约；对所有输入证明 `result ≡ url ⊎ FileTail result`；带首尾空白的输入保持先 trim 再判断的行为，由 `rewrite_image_url_trimmed` 契约覆盖，但不提升到无前提的分类契约（列为未决细化目标）。

### 变异验证（证明失败反证）

均先备份改动文件，再改坏 → `bazel build //core:mojian_core` 失败 → 恢复 → 重新通过：

1. `escape_text` 把 `b == b'<'` 改为 `b == b'('` → exit 1，`error: 'html-escape_text' has goals that its tactic doesn't prove`。
2. `encode_path` 把 `if is_safe(byte)` 改为 `if byte == 60 || is_safe(byte)` → exit 1，`error: 'url-encode_path' has goals that its tactic doesn't prove`。
3. `rewrite_image_url_trimmed` 的透传分支 `return original.to_string();` 改为 `return String::from("about:blank");` → exit 1，`error: 'url-rewrite_image_url_trimmed' has goals that its tactic doesn't prove`。

恢复后：`bazel build //core:mojian_core` 通过；`bazel test //core:mojian_core_test --nocache_test_results --test_output=summary` → **25 passed, 0 failed**。

### 未决目标（如实列出）

1. `doc::load`：尚未证明“超过 16 MiB 上限在读取前返回 `TooLarge`”与“非 UTF-8 返回 `NotUtf8`”的 IO 契约；模块整体仍在 `unproved = ["doc", "state"]` 名单。
2. `state::load_from`：尚未证明“只有 `is_sane` 通过才返回 `Some`”；`state` 模块仍在 `unproved` 名单。
3. `inline`、`render`、`doc`、`state`：仍是 `#![dialect(Rust)]`（做类型与安全边界检查），没有 AnTT 契约，尚未迁成纯 Rattle。
4. `url::rewrite_image_url` 对带首尾 ASCII 空白输入的完整分类契约尚未写成无前提形式（当前只证 helper 精确契约 + 无条件 `shape` 分支）。
5. C 壳 `platform/gtk_shim.c` 与依赖 FFI 的外壳 `//src:mojian` 不在 AnTT 证明范围内，`src/BUILD.bazel` 标 `proved = False`；未使用自定义 axioms。

## M6：文档、打包与收尾记录

- **README 重写**：依赖、Bazel/Rattle 构建与运行、测试/开发 CLI、图标与样式生成、验证边界（已证/未证/降级方言/信任边界/人工验收盲区）、体积与启动观测、目录结构、第三方许可。
- **旧文档标注**：`docs/开发方案.md` 顶部加历史文档说明，指向 `docs/rattle-重构方案.md`。
- **路径与残留检查**：`scripts/set-default.sh` 已用 `assets/icons/`，无 `src-tauri`/cargo/tauri 构建引用；测试语料 `tests/fixtures/corpus/` 与金样中仍保留字符串 `../src-tauri/icons/icon.png` 作为渲染输入数据（非构建配置，不改金样）；`MODULE.bazel` 的 `cargo-nightly` 是 Rattle/Bazel 的 Rust 工具链下载项，不是旧 Tauri 构建链。
- **实测指标（2026-12-21）**：
  - `bazel build //src:mojian` 通过，产物 `bazel-bin/src/mojian` 为 4,545,552 字节（约 4.34 MiB / 4.5 MB），ELF 64-bit PIE x86-64，含 debug_info、未 strip。
  - `readelf -d bazel-bin/src/mojian` 直接 NEEDED 均为系统库：`libgcc_s.so.1`、`libc.so.6`、`ld-linux-x86-64.so.2`、`libwebkit2gtk-4.1.so.0`、`libsoup-3.0.so.0`、`libjavascriptcoregtk-4.1.so.0`、`libgtk-3.so.0`、`libgdk-3.so.0`、`libpangocairo-1.0.so.0`、`libcairo-gobject.so.2`、`libgdk_pixbuf-2.0.so.0`、`libatk-1.0.so.0`、`libpango-1.0.so.0`、`libcairo.so.2`、`libharfbuzz.so.0`、`libgio-2.0.so.0`、`libgobject-2.0.so.0`、`libgmodule-2.0.so.0`、`libglib-2.0.so.0`、`libz.so.1` 等系统库及其传递依赖；无捆绑 Rust/Tauri 运行时库。
  - 冷启动到首批页面 `load event`：Wayland、`MOJIAN_DEBUG=1`、临时 `XDG_CONFIG_HOME` 下实测 696.8–725.3 ms（3 次，约 0.70–0.73 s，仅作量级参考）。
  - 体积预算：沿用旧版 ≤10 MB 目标，新版实测 4.5 MB，仍满足；Rattle 要求不 strip 链接，未破坏链接。
- **复现命令**：
  ```bash
  bazel build //core:mojian_core
  bazel test //core:mojian_core_test --nocache_test_results --test_output=summary
  bazel build //src:mojian
  bazel build //...
  WAYLAND_DISPLAY=wayland-0 GDK_BACKEND=wayland MOJIAN_DEBUG=1 timeout 5 ./bazel-bin/src/mojian examples/demo.md
  ```
- **验收边界备注**：打印对话框、右键菜单、`Ctrl+P`、拖拽打开、真实点击关闭保存窗口状态仍需人工验收；Wayland 下自动冒烟仅验证页面加载事件。M5/M6 文件改动与 M5 证明文件统一提交。
