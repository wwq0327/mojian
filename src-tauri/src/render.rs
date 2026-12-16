//! markdown → HTML 渲染。
//!
//! 口径贴近 GitHub：GFM 扩展开启；原始 HTML 不放行（不执行、不注入）。

use comrak::{markdown_to_html, Options};

/// 把 Markdown 渲染成 HTML。
///
/// 开启 GFM 的表格、删除线、任务列表、自动链接、脚注；不生成标题锚点。
/// `render.r#unsafe` 保持默认的 false：原始 HTML 整段丢弃，危险链接（`javascript:` 等）被过滤。
pub fn to_html(markdown: &str) -> String {
    let mut options = Options::default();
    options.extension.table = true;
    options.extension.strikethrough = true;
    options.extension.tasklist = true;
    options.extension.autolink = true;
    options.extension.footnotes = true;
    markdown_to_html(markdown, &options)
}

#[cfg(test)]
mod tests {
    use super::to_html;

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
}
