# Rattle 迁移实施记录（M0–M4）

## M0：工具链与 GTK/WebKit 薄壳

- Bazel 9.3.1 + 本机 Rattle（`/home/walt/Projects/rattle/rattle`，`local_path_override`）。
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
