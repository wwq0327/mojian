# comrak 1.4.0 差分测试记录

> 目的：用 comrak 1.4.0（仅库、`default-features = false`）作为参照实现，检查 `mojian_core::render`
> 在 15 份金样之外的行为差异，并沉淀可复现在线检查。

## 参照程序

`/tmp` 下临时编译一个最小 oracle（不入库，仅用于对照）：

```toml
# Cargo.toml
[dependencies]
comrak = { version = "=1.4.0", default-features = false }
```

```rust
let mut options = comrak::Options::default();
options.extension.table = true;
options.extension.strikethrough = true;
options.extension.tasklist = true;
options.extension.autolink = true;
options.extension.footnotes = true;
comrak::markdown_to_html(&input, &options)
```

本仓库侧对照命令：

```bash
bazel build //tools/render_cli:render_cli
bazel-bin/tools/render_cli/render_cli 语料.md    # 内部带 base "/base"
```

## 语料（62 组）

覆盖：强调/嵌套强调、单双三波浪线、Setext/ATX 标题、紧/松列表与嵌套列表、任务列表、表格对齐/转义/缺列/行内、
引用嵌套与懒惰引用、围栏/缩进/行内代码、链接标题/括号/引用式/空链接/嵌套链接、尖括号与裸 URL/邮箱自动链接、
原始 HTML 块与行内（含 `<script>`）、HTML 实体（命名/十进制/十六进制/非法码点）、反斜杠转义、硬换行、分隔线、
脚注（普通/重复引用/缺失/多段续行）、图片（远程/本地/带空格）、中文标点、CRLF、NUL/控制字符、空输入等。

## 本轮发现并修复的差异（均已补回归测试）

| 案例 | 差异 | 处理 |
|---|---|---|
| `~~~c~~~` | 本实现曾拆成嵌套 `<del><del>c</del></del>`；comrak 按普通文字 | 3 个及以上 `~` 不再视为删除线定界符 |
| `&#0;` / `&#x110000;` 等非法数值实体 | comrak 输出 U+FFFD；本实现曾原样输出 `&amp;#0;` | 非法码点统一替换为 U+FFFD |
| 裸邮箱 `test@example.com` | comrak 自动链接为 `mailto:`；本实现未识别 | 增加 GFM 裸邮箱自动链接（无点域名不链接、尾部句点排除） |
| 重复引用同一脚注 `a[^x] b[^x]` | comrak 第二个引用 id 为 `fnref-x-2` 并生成多条回链；本实现 id 重复 | 增加引用计数与多条 backref |
| 脚注多段续行（空行 + 缩进 4 格） | comrak 渲染为 `<li>` 内多个 `<p>`；本实现曾把续行当缩进代码块 | 脚注解析支持空行分段，脚注渲染按段输出 |

## 修复后仍保留的 4 处差异（均为预期/已知）

1. **危险 scheme 的尖括号自动链接**（安全取舍）  
   `<javascript:alert(1)>`：comrak 输出 `<a href="">javascript:alert(1)</a>`；本实现按普通文本转义为 `&lt;javascript:alert(1)&gt;`。
   这是 #1 修复后的有意行为（README 渲染口径“危险链接被过滤”）。
2. **本地图片路径改写**（设计行为）  
   本实现 `to_html_with_base` 会把相对/根路径图片改写为 `file://`（百分号编码）；oracle 不带 base，故字面不同。
   涉及 `![x](./a.png)`、`![y](/b.png)`、`![alt](<a b.png>)`、表格内 `![i](p)` 等；金样 `09_images.md` 已按带 base 口径固定。

## 已知未覆盖/低优先差异

- C1 控制字符（`&#128;`–`&#159;`）未按 HTML5 的 Windows-1252 映射处理（本项目排版场景极少见）。
- 裸 `mailto:a@b.co` 会被识别为 `mailto:` + 链接文本，而非 comrak 那样把 `mailto:` 一并包进链接。
- 嵌套上限 24 层之外的深层引用/列表按普通段落降级（安全取舍，见 #2）。

## 复跑方法

临时 oracle 放在 `/tmp/comrak-oracle/target/release/comrak-oracle`（读 stdin、写 stdout），
拿任意语料逐个与 `bazel-bin/tools/render_cli/render_cli 文件.md` 的输出做 `diff` 即可。
本轮 62 组结果：修复前 9 处不一致（其中 3 处为图片 base 差异、1 处为危险链接有意差异），
修复后剩 4 处，即上节列出的预期差异。