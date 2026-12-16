//! 读 Markdown 文件，组装成前端需要的文档结构。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::render;

/// 单个文档的大小上限，超限直接拒绝，避免一次性渲染卡死窗口。
pub const MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Serialize)]
pub struct Doc {
    pub path: PathBuf,
    pub title: String,
    pub html: String,
}

#[derive(Debug)]
pub enum DocError {
    Io(io::Error),
    NotUtf8,
    TooLarge(u64),
}

impl std::fmt::Display for DocError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DocError::Io(e) => write!(f, "读取失败：{e}"),
            DocError::NotUtf8 => write!(f, "文件不是 UTF-8 编码，无法预览"),
            DocError::TooLarge(n) => write!(f, "文件过大：{n} 字节，上限 {MAX_BYTES} 字节"),
        }
    }
}

impl std::error::Error for DocError {}

pub fn load(path: &Path) -> Result<Doc, DocError> {
    let meta = fs::metadata(path).map_err(DocError::Io)?;
    if meta.len() > MAX_BYTES {
        return Err(DocError::TooLarge(meta.len()));
    }
    let bytes = fs::read(path).map_err(DocError::Io)?;
    let markdown = String::from_utf8(bytes).map_err(|_| DocError::NotUtf8)?;
    let title = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let base = absolute.parent().map(Path::to_path_buf).unwrap_or_default();
    Ok(Doc {
        path: path.to_path_buf(),
        title,
        html: render::to_html_with_base(&markdown, &base),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(tag: &str, name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mojian-test-{tag}"));
        fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn load_reads_utf8_file_and_sets_title() {
        let path = temp_file("utf8", "测试文档.md");
        fs::write(&path, "# 标题\n\n正文\n").unwrap();

        let doc = load(&path).unwrap();

        assert_eq!(doc.title, "测试文档.md");
        assert_eq!(doc.path, path);
        assert!(doc.html.contains("<h1>标题</h1>"), "{}", doc.html);
        assert!(doc.html.contains("正文"), "{}", doc.html);
    }

    #[test]
    fn load_rejects_non_utf8() {
        let path = temp_file("nonutf8", "bad.md");
        fs::write(&path, [0xff, 0xfe, 0x00, 0x41]).unwrap();

        assert!(matches!(load(&path), Err(DocError::NotUtf8)));
    }

    #[test]
    fn load_rejects_oversize() {
        let path = temp_file("oversize", "big.md");
        // 稀疏文件：只改长度不写数据，省时间
        fs::File::create(&path)
            .unwrap()
            .set_len(MAX_BYTES + 1)
            .unwrap();

        assert!(matches!(load(&path), Err(DocError::TooLarge(n)) if n == MAX_BYTES + 1));
    }

    #[test]
    fn load_reports_missing_file() {
        let path = temp_file("missing", "不存在.md");
        let _ = fs::remove_file(&path);

        assert!(matches!(load(&path), Err(DocError::Io(_))));
    }

    #[test]
    fn error_messages_are_readable() {
        assert!(DocError::NotUtf8.to_string().contains("UTF-8"));
        assert!(DocError::TooLarge(42).to_string().contains("42"));

        let missing = temp_file("msg", "不存在.md");
        let _ = fs::remove_file(&missing);
        let err = load(&missing).unwrap_err();
        assert!(err.to_string().contains("读取失败"), "{err}");
    }
}
