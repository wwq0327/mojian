//! 前端可调用的命令。

use std::path::PathBuf;

use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::{AppHandle, State, WebviewWindow};

use crate::doc::{self, Doc};
use crate::InitialPath;

/// 读取并渲染一个 Markdown 文件。
#[tauri::command]
pub fn load_markdown(path: String) -> Result<Doc, String> {
    doc::load(&PathBuf::from(path)).map_err(|e| e.to_string())
}

/// 打开系统打印对话框（Ctrl+P 走这里）。
#[tauri::command]
pub fn print_window(window: WebviewWindow) -> Result<(), String> {
    window.print().map_err(|e| e.to_string())
}

/// 在鼠标位置弹出右键菜单，目前只有"打印"。
#[tauri::command]
pub fn show_context_menu(window: WebviewWindow, app: AppHandle) -> Result<(), String> {
    let print = MenuItemBuilder::with_id("print", "打印")
        .build(&app)
        .map_err(|e| e.to_string())?;
    let menu = MenuBuilder::new(&app)
        .item(&print)
        .build()
        .map_err(|e| e.to_string())?;
    window.popup_menu(&menu).map_err(|e| e.to_string())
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
