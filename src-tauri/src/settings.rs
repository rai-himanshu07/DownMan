use once_cell::sync::OnceCell;
use std::{path::PathBuf, sync::Mutex};

static DOWNLOAD_DIR: OnceCell<Mutex<Option<String>>> = OnceCell::new();

fn default_download_dir() -> PathBuf {
    let base = dirs::download_dir().unwrap_or_else(|| dirs::home_dir().unwrap_or_default());
    base.join("DownMan")
}

pub(crate) fn legacy_state_dir() -> PathBuf {
    default_download_dir()
}

/// Stable XDG location for DownMan-owned state. User downloads stay separate.
#[cfg(not(test))]
pub(crate) fn state_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join(".local/share"))
        .join("DownMan")
}

#[cfg(test)]
pub(crate) fn state_dir() -> PathBuf {
    std::env::temp_dir().join(format!("downman-lib-tests-{}", std::process::id()))
}

fn configured_download_dir() -> &'static Mutex<Option<String>> {
    DOWNLOAD_DIR.get_or_init(|| Mutex::new(None))
}

/// Where downloads are saved (user override, else the default).
pub(crate) fn download_dir() -> PathBuf {
    if let Ok(current) = configured_download_dir().lock()
        && let Some(path) = current.as_ref()
        && !path.trim().is_empty()
    {
        return PathBuf::from(path);
    }
    default_download_dir()
}

fn download_dir_file() -> PathBuf {
    state_dir().join(".downman-dir.txt")
}

pub(crate) fn load_download_dir() {
    if let Ok(serialized) = std::fs::read_to_string(download_dir_file()) {
        let path = serialized.trim().to_string();
        if !path.is_empty()
            && let Ok(mut current) = configured_download_dir().lock()
        {
            *current = Some(path);
        }
    }
}

#[tauri::command]
pub(crate) fn set_download_dir(path: String) -> Result<(), String> {
    let path = path.trim().to_string();
    std::fs::create_dir_all(state_dir()).ok();
    if path.is_empty() {
        let _ = std::fs::remove_file(download_dir_file());
        if let Ok(mut current) = configured_download_dir().lock() {
            *current = None;
        }
    } else {
        std::fs::create_dir_all(&path).map_err(|error| error.to_string())?;
        let _ = std::fs::write(download_dir_file(), &path);
        if let Ok(mut current) = configured_download_dir().lock() {
            *current = Some(path);
        }
    }
    Ok(())
}
