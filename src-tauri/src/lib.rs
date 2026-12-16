use std::path::PathBuf;
use std::sync::Mutex;

mod commands;
mod doc;
mod render;

/// 启动时从命令行拿到的文档路径。
pub struct InitialPath(pub Mutex<Option<PathBuf>>);

pub fn run(initial: Option<PathBuf>) {
    tauri::Builder::default()
        .manage(InitialPath(Mutex::new(initial)))
        .invoke_handler(tauri::generate_handler![
            commands::load_markdown,
            commands::print_window,
            commands::initial_path
        ])
        .run(tauri::generate_context!())
        .expect("error while running mojian");
}
