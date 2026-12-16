use std::path::PathBuf;

mod render;

pub fn run(_initial: Option<PathBuf>) {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running mojian");
}
