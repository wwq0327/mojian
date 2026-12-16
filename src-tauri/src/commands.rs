//! 前端可调用的命令。

use std::path::PathBuf;

use tauri::{State, WebviewWindow};

use crate::doc::{self, Doc};
use crate::InitialPath;

/// 读取并渲染一个 Markdown 文件。
#[tauri::command]
pub fn load_markdown(path: String) -> Result<Doc, String> {
    doc::load(&PathBuf::from(path)).map_err(|e| e.to_string())
}

/// 打开系统打印对话框。
#[tauri::command]
pub fn print_window(window: WebviewWindow) -> Result<(), String> {
    window.print().map_err(|e| e.to_string())
}

/// 启动时从命令行拿到的文档路径；没有则返回 null。
#[tauri::command]
pub fn initial_path(state: State<'_, InitialPath>) -> Option<String> {
    state
        .0
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|p| p.display().to_string()))
}
