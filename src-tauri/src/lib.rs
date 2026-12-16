use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

mod commands;
mod doc;
mod render;
mod state;

/// 启动时从命令行拿到的文档路径。
pub struct InitialPath(pub Mutex<Option<PathBuf>>);

/// 运行期间累积的窗口状态，关闭时落盘。
#[derive(Default)]
struct LiveWindowState(Mutex<state::WindowState>);

pub fn run(initial: Option<PathBuf>) {
    tauri::Builder::default()
        .manage(InitialPath(Mutex::new(initial)))
        .manage(LiveWindowState::default())
        .setup(|app| {
            let handle = app.handle().clone();
            let mut builder =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .title("墨见")
                    .min_inner_size(480.0, 320.0);

            match state::load() {
                Some(saved) => {
                    // 尺寸与位置都必须和保存时用同一种口径：
                    // 内容区尺寸配 inner_size，窗口外框位置配 position。
                    let (width, height) = clamp_to_screen(&handle, saved.width, saved.height);
                    builder = builder.inner_size(width, height);
                    if saved.maximized {
                        builder = builder.maximized(true);
                    } else if position_is_on_screen(&handle, saved.x, saved.y) {
                        builder = builder.position(saved.x, saved.y);
                    }
                    if let Ok(mut live) = app.state::<LiveWindowState>().0.lock() {
                        *live = saved;
                    }
                }
                None => {
                    builder = builder.inner_size(1000.0, 800.0);
                }
            }

            builder.build()?;
            Ok(())
        })
        .on_window_event(|window, event| {
            let live = window.state::<LiveWindowState>();
            let maximized = window.is_maximized().unwrap_or(false);
            match event {
                // 最大化时的尺寸不记，恢复窗口时才知道该用哪个大小
                WindowEvent::Resized(_) if !maximized => {
                    if let (Ok(scale), Ok(inner), Ok(mut guard)) =
                        (window.scale_factor(), window.inner_size(), live.0.lock())
                    {
                        let size = inner.to_logical::<f64>(scale);
                        guard.width = size.width;
                        guard.height = size.height;
                    }
                }
                WindowEvent::Moved(_) if !maximized => {
                    if let (Ok(scale), Ok(position), Ok(mut guard)) =
                        (window.scale_factor(), window.outer_position(), live.0.lock())
                    {
                        let position = position.to_logical::<f64>(scale);
                        guard.x = position.x;
                        guard.y = position.y;
                    }
                }
                WindowEvent::CloseRequested { .. } => {
                    let snapshot = live.0.lock().ok().map(|mut guard| {
                        guard.maximized = maximized;
                        if !maximized {
                            // 关闭前再查一次接口，拿到最终尺寸，不依赖事件里的口径
                            if let (Ok(scale), Ok(inner), Ok(position)) = (
                                window.scale_factor(),
                                window.inner_size(),
                                window.outer_position(),
                            ) {
                                let size = inner.to_logical::<f64>(scale);
                                let position = position.to_logical::<f64>(scale);
                                guard.width = size.width;
                                guard.height = size.height;
                                guard.x = position.x;
                                guard.y = position.y;
                            }
                        }
                        *guard
                    });
                    if let Some(snapshot) = snapshot.filter(|s| s.is_sane()) {
                        let _ = state::save(&snapshot);
                    }
                }
                _ => {}
            }
        })
        .on_menu_event(|app, event| {
            if event.id().as_ref() == "print" {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.print();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::load_markdown,
            commands::print_window,
            commands::show_context_menu,
            commands::initial_path
        ])
        .run(tauri::generate_context!())
        .expect("error while running mojian");
}

/// 上次的位置是否还落在某块屏幕上；不在就放弃恢复位置，免得窗口开到看不见的地方。
fn position_is_on_screen(app: &AppHandle, x: f64, y: f64) -> bool {
    const SLACK: f64 = 64.0;
    let Ok(monitors) = app.available_monitors() else {
        return false;
    };
    monitors.iter().any(|monitor| {
        let scale = monitor.scale_factor();
        let origin = monitor.position();
        let size = monitor.size();
        let left = origin.x as f64 / scale - SLACK;
        let top = origin.y as f64 / scale - SLACK;
        let right = (origin.x + size.width as i32) as f64 / scale + SLACK;
        let bottom = (origin.y + size.height as i32) as f64 / scale + SLACK;
        (left..=right).contains(&x) && (top..=bottom).contains(&y)
    })
}

/// 恢复的尺寸不允许超过屏幕：配置被写坏或换过显示器时，窗口不该比屏幕还大。
fn clamp_to_screen(app: &AppHandle, width: f64, height: f64) -> (f64, f64) {
    const MARGIN: f64 = 80.0;
    const FLOOR: f64 = 200.0;
    let Ok(monitors) = app.available_monitors() else {
        return (width, height);
    };
    let screen_width = monitors
        .iter()
        .map(|m| m.size().width as f64 / m.scale_factor())
        .fold(0.0, f64::max);
    let screen_height = monitors
        .iter()
        .map(|m| m.size().height as f64 / m.scale_factor())
        .fold(0.0, f64::max);
    if screen_width <= MARGIN || screen_height <= MARGIN {
        return (width, height);
    }
    (
        width.min(screen_width - MARGIN).max(FLOOR),
        height.min(screen_height - MARGIN).max(FLOOR),
    )
}
