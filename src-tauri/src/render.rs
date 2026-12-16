//! markdown → HTML 渲染。
//!
//! 口径贴近 GitHub：GFM 扩展开启；原始 HTML 不放行（不执行、不注入）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use comrak::{markdown_to_html, Options};

/// 把 Markdown 渲染成 HTML，不处理本地图片。
#[allow(dead_code)] // 简单入口，目前只有测试在用；正式路径走 to_html_with_base
pub fn to_html(markdown: &str) -> String {
    render(markdown, None)
}

/// 把 Markdown 渲染成 HTML，并把本地图片地址改写成 `file://` 绝对地址。
/// `base` 是 Markdown 文件所在目录。
pub fn to_html_with_base(markdown: &str, base: &Path) -> String {
    render(markdown, Some(base.to_path_buf()))
}

fn render(markdown: &str, base: Option<PathBuf>) -> String {
    let mut options = Options::default();
    options.extension.table = true;
    options.extension.strikethrough = true;
    options.extension.tasklist = true;
    options.extension.autolink = true;
    options.extension.footnotes = true;
    if let Some(base) = base {
        options.extension.image_url_rewriter =
            Some(Arc::new(move |url: &str| rewrite_image_url(url, &base)));
    }
    markdown_to_html(markdown, &options)
}

/// 相对路径、根路径的图片改写成 `file://` 地址；带 scheme 的地址原样返回。
fn rewrite_image_url(url: &str, base: &Path) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('#')
        || trimmed.starts_with("data:")
        || trimmed.starts_with("mailto:")
        || trimmed.contains("://")
    {
        return url.to_string();
    }
    let joined = if trimmed.starts_with('/') {
        PathBuf::from(trimmed)
    } else {
        base.join(trimmed)
    };
    // 去掉 "./" 这类当前目录段，输出干净的绝对路径
    let cleaned: PathBuf = joined
        .components()
        .filter(|c| !matches!(c, std::path::Component::CurDir))
        .collect();
    format!("file://{}", encode_path(&cleaned.to_string_lossy()))
}

/// 只保留 URL 里安全的字符，其余字节按百分号编码；
/// 已经写好的 `%XX` 转义原样保留，不重复编码。
fn encode_path(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = String::with_capacity(path.len());
    let mut i = 0;
    while i < bytes.len() {
        let byte = bytes[i];
        if byte == b'%' && i + 2 < bytes.len() && is_hex(bytes[i + 1]) && is_hex(bytes[i + 2]) {
            out.push('%');
            out.push(bytes[i + 1] as char);
            out.push(bytes[i + 2] as char);
            i += 3;
            continue;
        }
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
        i += 1;
    }
    out
}

fn is_hex(byte: u8) -> bool {
    byte.is_ascii_hexdigit()
}

#[cfg(test)]
mod tests {
    use super::to_html;
    use super::to_html_with_base;
    use std::path::Path;

    #[test]
    fn table_and_strikethrough_render() {
        let html = to_html("| a | b |\n|---|---|\n| 1 | 2 |\n\n~~gone~~\n");
        assert!(html.contains("<table>"), "表格未渲染：{html}");
        assert!(html.contains("<th>a</th>"), "表头缺失：{html}");
        assert!(html.contains("<del>gone</del>"), "删除线未渲染：{html}");
    }

    #[test]
    fn task_list_renders_checkbox() {
        let html = to_html("- [x] 做完了\n- [ ] 没做\n");
        assert!(html.contains("type=\"checkbox\""), "任务列表未渲染：{html}");
        assert!(html.contains("checked"), "已完成项缺少 checked：{html}");
    }

    #[test]
    fn fenced_code_keeps_language_class() {
        let html = to_html("```rust\nfn main() {}\n```\n");
        assert!(
            html.contains("<code class=\"language-rust\">"),
            "代码块语言标记丢失：{html}"
        );
    }

    #[test]
    fn raw_html_is_dropped() {
        // comrak 默认行为：unsafe 关闭时原始 HTML 整段丢弃（换成注释），不是转义成文本。
        let html = to_html("<script>alert(1)</script>\n\n正常文字\n");
        assert!(!html.contains("<script"), "原始 HTML 被放行：{html}");
        assert!(html.contains("正常文字"), "正文丢失：{html}");
    }

    #[test]
    fn heading_has_no_id_anchor() {
        let html = to_html("# 标题\n");
        assert!(html.contains("<h1>标题</h1>"), "标题未渲染或带了 id：{html}");
    }

    #[test]
    fn local_images_become_file_urls() {
        let html = to_html_with_base("![图](./a.png)\n", Path::new("/home/walt/docs"));
        assert!(
            html.contains("src=\"file:///home/walt/docs/a.png\""),
            "本地图片地址未改写：{html}"
        );
    }

    #[test]
    fn existing_escapes_are_not_double_encoded() {
        let html = to_html_with_base("![图](./a%20b.png)\n", Path::new("/home/walt/docs"));
        assert!(
            html.contains("src=\"file:///home/walt/docs/a%20b.png\""),
            "已有转义被重复编码：{html}"
        );
    }

    #[test]
    fn spaces_in_angle_bracket_paths_are_encoded() {
        let html = to_html_with_base("![图](<./a b.png>)\n", Path::new("/home/walt/docs"));
        assert!(
            html.contains("src=\"file:///home/walt/docs/a%20b.png\""),
            "空格未编码：{html}"
        );
    }

    #[test]
    fn non_ascii_paths_are_percent_encoded() {
        let html = to_html_with_base("![图](./图片.png)\n", Path::new("/tmp"));
        assert!(
            html.contains("src=\"file:///tmp/%E5%9B%BE%E7%89%87.png\""),
            "非 ASCII 路径未编码：{html}"
        );
    }

    #[test]
    fn remote_images_are_untouched() {
        let html = to_html_with_base("![图](https://example.com/a.png)\n", Path::new("/tmp"));
        assert!(
            html.contains("src=\"https://example.com/a.png\""),
            "远程图片地址被改写：{html}"
        );
    }

    #[test]
    fn root_paths_are_absolute() {
        let html = to_html_with_base("![图](/srv/a.png)\n", Path::new("/tmp"));
        assert!(
            html.contains("src=\"file:///srv/a.png\""),
            "根路径未按绝对路径处理：{html}"
        );
    }
}
