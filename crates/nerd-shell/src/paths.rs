//! Where the game keeps its data: the stable port, saves and webview storage.

use std::path::{Path, PathBuf};

/// `<base>/the-nerd-game`, where `<base>` follows the platform convention.
pub fn data_dir() -> Result<PathBuf, String> {
    let base =
        platform_base_dir().ok_or("cannot find a data directory: set XDG_DATA_HOME or HOME")?;
    Ok(base.join("the-nerd-game"))
}

/// Cookies, localStorage and caches of the system webview.
pub fn webview_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("webview")
}

/// JSON save slots written by the shell's save endpoints.
pub fn saves_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("saves")
}

/// File holding the chosen loopback port, so the page origin stays stable.
pub fn port_file(data_dir: &Path) -> PathBuf {
    data_dir.join("port")
}

#[cfg(target_os = "linux")]
fn platform_base_dir() -> Option<PathBuf> {
    let xdg = env_non_empty("XDG_DATA_HOME");
    let home = env_non_empty("HOME");
    linux_base_dir(xdg.as_deref(), home.as_deref())
}

#[cfg(target_os = "windows")]
fn platform_base_dir() -> Option<PathBuf> {
    env_non_empty("APPDATA").map(PathBuf::from)
}

#[cfg(target_os = "macos")]
fn platform_base_dir() -> Option<PathBuf> {
    env_non_empty("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn platform_base_dir() -> Option<PathBuf> {
    env_non_empty("HOME").map(|home| PathBuf::from(home).join(".local/share"))
}

fn env_non_empty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

#[cfg(target_os = "linux")]
fn linux_base_dir(xdg_data_home: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
    match (xdg_data_home, home) {
        (Some(xdg), _) => Some(PathBuf::from(xdg)),
        (None, Some(home)) => Some(PathBuf::from(home).join(".local/share")),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{port_file, saves_dir, webview_dir};
    use std::path::Path;

    #[test]
    fn data_subdirectories_live_under_the_data_dir() {
        let data = Path::new("/data/the-nerd-game");
        assert_eq!(webview_dir(data), data.join("webview"));
        assert_eq!(saves_dir(data), data.join("saves"));
        assert_eq!(port_file(data), data.join("port"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_prefers_xdg_data_home_then_home() {
        use super::linux_base_dir;
        use std::path::PathBuf;

        assert_eq!(
            linux_base_dir(Some("/xdg"), Some("/home/player")),
            Some(PathBuf::from("/xdg"))
        );
        assert_eq!(
            linux_base_dir(None, Some("/home/player")),
            Some(PathBuf::from("/home/player/.local/share"))
        );
        assert_eq!(linux_base_dir(None, None), None);
    }
}
