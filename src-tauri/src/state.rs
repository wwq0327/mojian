//! 窗口状态（大小、位置、是否最大化）的本地持久化。
//!
//! 存在 `$XDG_CONFIG_HOME/mojian/window.json`，默认即 `~/.config/mojian/window.json`。
//! 尺寸与位置都按逻辑像素保存，与屏幕缩放无关。
//! 位置能否还原取决于会话类型：X11 下有效，Wayland 下由合成器决定，应用设了也不生效。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// 尺寸与坐标的合理范围，超出视为无效，避免恢复出看不见的窗口。
const MIN_SIZE: f64 = 200.0;
const MAX_SIZE: f64 = 20_000.0;
const MAX_COORD: f64 = 100_000.0;
/// 装饰差值（标题栏与阴影）的合理范围。
const MAX_DELTA: f64 = 500.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    /// 逻辑宽度（读回来的窗口尺寸，含标题栏与阴影）
    pub width: f64,
    /// 逻辑高度（同上）
    pub height: f64,
    /// 窗口左上角的逻辑坐标
    pub x: f64,
    pub y: f64,
    pub maximized: bool,
    /// 装饰差值：设置尺寸时会被自动加上的标题栏与阴影。
    /// 实测得到，下次启动据此直接算准，否则窗口每开一次就大一圈。
    #[serde(default)]
    pub delta_width: f64,
    #[serde(default)]
    pub delta_height: f64,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: 1000.0,
            height: 800.0,
            x: 0.0,
            y: 0.0,
            maximized: false,
            delta_width: 0.0,
            delta_height: 0.0,
        }
    }
}

impl WindowState {
    /// 尺寸或坐标离谱时判为无效。
    pub fn is_sane(&self) -> bool {
        (MIN_SIZE..=MAX_SIZE).contains(&self.width)
            && (MIN_SIZE..=MAX_SIZE).contains(&self.height)
            && self.x.abs() <= MAX_COORD
            && self.y.abs() <= MAX_COORD
            && self.delta_width.abs() <= MAX_DELTA
            && self.delta_height.abs() <= MAX_DELTA
    }
}

/// 配置文件路径；拿不到家目录时返回 None。
pub fn config_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("mojian").join("window.json"))
}

/// 读取上次保存的状态；文件不存在、损坏或数值离谱都返回 None。
pub fn load() -> Option<WindowState> {
    config_path().and_then(|path| load_from(&path))
}

/// 把状态写入默认配置文件。
pub fn save(state: &WindowState) -> io::Result<()> {
    let path =
        config_path().ok_or_else(|| io::Error::other("拿不到配置目录，无法保存窗口状态"))?;
    save_to(&path, state)
}

pub fn load_from(path: &Path) -> Option<WindowState> {
    let text = fs::read_to_string(path).ok()?;
    let state: WindowState = serde_json::from_str(&text).ok()?;
    state.is_sane().then_some(state)
}

pub fn save_to(path: &Path, state: &WindowState) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(state).map_err(io::Error::other)?;
    fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mojian-state-{tag}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("window.json")
    }

    #[test]
    fn roundtrip_through_json() {
        let state = WindowState {
            width: 1280.0,
            height: 720.0,
            x: 120.0,
            y: 80.0,
            maximized: false,
            delta_width: 52.0,
            delta_height: 89.0,
        };
        let text = serde_json::to_string(&state).unwrap();
        let back: WindowState = serde_json::from_str(&text).unwrap();
        assert_eq!(state, back);
    }

    #[test]
    fn old_config_without_delta_still_loads() {
        let path = temp_path("legacy");
        fs::write(
            &path,
            r#"{"width":1000.0,"height":800.0,"x":0.0,"y":0.0,"maximized":false}"#,
        )
        .unwrap();

        let state = load_from(&path).expect("旧配置应当能读");
        assert_eq!((state.delta_width, state.delta_height), (0.0, 0.0));
        assert_eq!(state.width, 1000.0);
    }

    #[test]
    fn insane_delta_is_rejected() {
        assert!(!WindowState {
            delta_height: 1.0e6,
            ..Default::default()
        }
        .is_sane());
    }

    #[test]
    fn insane_values_are_rejected() {
        assert!(WindowState::default().is_sane());
        assert!(!WindowState {
            width: 0.0,
            ..Default::default()
        }
        .is_sane());
        assert!(!WindowState {
            height: 10.0,
            ..Default::default()
        }
        .is_sane());
        assert!(!WindowState {
            x: 1.0e9,
            ..Default::default()
        }
        .is_sane());
    }

    #[test]
    fn save_then_load_from_file() {
        let path = temp_path("roundtrip");
        let state = WindowState {
            width: 900.0,
            height: 640.0,
            x: -40.0,
            y: 24.0,
            maximized: true,
            delta_width: 0.0,
            delta_height: 89.0,
        };

        save_to(&path, &state).unwrap();

        assert_eq!(load_from(&path), Some(state));
    }

    #[test]
    fn missing_file_returns_none() {
        let path = temp_path("missing").join("nope.json");
        assert_eq!(load_from(&path), None);
    }

    #[test]
    fn garbage_file_returns_none() {
        let path = temp_path("garbage");
        fs::write(&path, "{ 不是 JSON").unwrap();
        assert_eq!(load_from(&path), None);
    }

    #[test]
    fn insane_file_is_ignored() {
        let path = temp_path("insane");
        fs::write(
            &path,
            r#"{"width":1.0,"height":1.0,"x":0.0,"y":0.0,"maximized":false}"#,
        )
        .unwrap();
        assert_eq!(load_from(&path), None);
    }
}
