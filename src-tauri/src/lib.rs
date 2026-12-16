use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

mod commands;
mod doc;
mod render;
mod state;

/// 启动时从命令行拿到的文档路径。
pub struct InitialPath(pub Mutex<Option<PathBuf>>);

/// 窗口内容区的最小尺寸，与创建窗口时的 min_inner_size 保持一致。
const MIN_CONTENT: (f64, f64) = (480.0, 320.0);

/// 运行期间累积的窗口状态，关闭时落盘。
#[derive(Default)]
struct LiveWindowState(Mutex<Live>);

#[derive(Default)]
struct Live {
    state: state::WindowState,
    /// 装饰差值：读回来的窗口尺寸比请求值大多少（标题栏与阴影）。
    delta: (f64, f64),
}

pub fn run(initial: Option<PathBuf>) {
    tauri::Builder::default()
        .manage(InitialPath(Mutex::new(initial)))
        .manage(LiveWindowState::default())
        .setup(|app| {
            let handle = app.handle().clone();
            let saved = state::load();

            // 关键：设置尺寸用的是内容区口径，读回来的尺寸含标题栏与阴影，两者差一圈。
            // 所以请求值要先减掉上次量到的差值，否则窗口每开一次就大一圈。
            let (requested, target, position, maximized) = match saved {
                Some(saved) => {
                    let target = clamp_to_screen(&handle, saved.width, saved.height);
                    let requested = (
                        (target.0 - saved.delta_width).max(MIN_CONTENT.0),
                        (target.1 - saved.delta_height).max(MIN_CONTENT.1),
                    );
                    let position = (!saved.maximized
                        && position_is_on_screen(&handle, saved.x, saved.y))
                    .then_some((saved.x, saved.y));
                    (requested, Some(target), position, saved.maximized)
                }
                None => ((1000.0, 800.0), Some((1000.0, 800.0)), None, false),
            };

            let mut builder =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .title("墨见")
                    .min_inner_size(MIN_CONTENT.0, MIN_CONTENT.1)
                    .inner_size(requested.0, requested.1);
            if maximized {
                builder = builder.maximized(true);
            } else if let Some((x, y)) = position {
                builder = builder.position(x, y);
            }
            builder.build()?;

            if let Some(saved) = saved {
                if let Ok(mut live) = app.state::<LiveWindowState>().0.lock() {
                    *live = Live {
                        state: saved,
                        delta: (saved.delta_width, saved.delta_height),
                    };
                }
            }
            align_size(&handle, requested, target);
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
                        guard.state.width = size.width;
                        guard.state.height = size.height;
                    }
                }
                WindowEvent::Moved(_) if !maximized => {
                    if let (Ok(scale), Ok(position), Ok(mut guard)) =
                        (window.scale_factor(), window.outer_position(), live.0.lock())
                    {
                        let position = position.to_logical::<f64>(scale);
                        guard.state.x = position.x;
                        guard.state.y = position.y;
                    }
                }
                WindowEvent::CloseRequested { .. } => {
                    let snapshot = live.0.lock().ok().map(|mut guard| {
                        guard.state.maximized = maximized;
                        if !maximized {
                            // 关闭前再查一次，拿到最终尺寸，不依赖事件里携带的值
                            if let (Ok(scale), Ok(inner), Ok(position)) = (
                                window.scale_factor(),
                                window.inner_size(),
                                window.outer_position(),
                            ) {
                                let size = inner.to_logical::<f64>(scale);
                                let position = position.to_logical::<f64>(scale);
                                guard.state.width = size.width;
                                guard.state.height = size.height;
                                guard.state.x = position.x;
                                guard.state.y = position.y;
                            }
                        }
                        let mut snapshot = guard.state;
                        snapshot.delta_width = guard.delta.0;
                        snapshot.delta_height = guard.delta.1;
                        snapshot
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

/// 窗口映射后量一次装饰差值，并把实际尺寸对齐到目标（读回来的口径）。
///
/// 设置接口按内容区算、读回来含装饰，两者差值随标题栏和主题变化，不能写死，
/// 所以每次启动都实测；量到的差值会随窗口状态一起保存，下次启动直接算准。
fn align_size(app: &AppHandle, requested: (f64, f64), target: Option<(f64, f64)>) {
    let app = app.clone();
    std::thread::spawn(move || {
        let Some(window) = app.get_webview_window("main") else {
            return;
        };
        let live = app.state::<LiveWindowState>();
        let mut requested = requested;
        // 没有目标时只量差值，量三次等装饰尺寸稳定下来
        let rounds = if target.is_some() { 12 } else { 3 };
        for _ in 0..rounds {
            std::thread::sleep(Duration::from_millis(60));
            if window.is_maximized().unwrap_or(false) {
                break;
            }
            let (Ok(scale), Ok(size)) = (window.scale_factor(), window.inner_size()) else {
                break;
            };
            let actual = size.to_logical::<f64>(scale);
            let delta = (actual.width - requested.0, actual.height - requested.1);
            if let Ok(mut guard) = live.0.lock() {
                guard.delta = delta;
            }
            let Some(target) = target else {
                continue;
            };
            if (actual.width - target.0).abs() <= 1.0 && (actual.height - target.1).abs() <= 1.0 {
                break;
            }
            let next = (
                (target.0 - delta.0).max(MIN_CONTENT.0),
                (target.1 - delta.1).max(MIN_CONTENT.1),
            );
            if (next.0 - requested.0).abs() < 0.5 && (next.1 - requested.1).abs() < 0.5 {
                break;
            }
            if window.set_size(LogicalSize::new(next.0, next.1)).is_err() {
                break;
            }
            requested = next;
        }
    });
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
