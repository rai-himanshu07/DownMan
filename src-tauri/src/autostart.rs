use std::path::{Path, PathBuf};

pub(crate) fn desktop_exec_arg(path: &Path) -> String {
    let escaped = path
        .display()
        .to_string()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$")
        .replace('%', "%%");
    format!("\"{escaped}\"")
}

pub(crate) fn autostart_file() -> Result<PathBuf, String> {
    let config_dir = if std::env::var_os("SNAP").is_some() {
        std::env::var_os("SNAP_USER_DATA")
            .map(PathBuf::from)
            .map(|directory| directory.join(".config"))
    } else {
        dirs::config_dir()
    };
    config_dir
        .map(|directory| directory.join("autostart").join("downman.desktop"))
        .ok_or_else(|| "no config dir".to_string())
}

fn autostart_executable() -> Result<PathBuf, String> {
    // Snap revisions come and go (auto-update); current_exe() would resolve to a
    // revision-specific path that goes stale, so use snapd's stable wrapper instead.
    if std::env::var_os("SNAP").is_some() {
        let snap_name = std::env::var("SNAP_INSTANCE_NAME")
            .or_else(|_| std::env::var("SNAP_NAME"))
            .unwrap_or_else(|_| "downman".into());
        return Ok(PathBuf::from(format!("/snap/bin/{snap_name}")));
    }
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .map(Ok)
        .unwrap_or_else(|| std::env::current_exe().map_err(|error| error.to_string()))
}

pub(crate) fn autostart_entry(executable: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=DownMan\nComment=Download manager\nExec={} --hidden\nIcon=downman\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        desktop_exec_arg(executable)
    )
}

fn autostart_entry_is_enabled(content: &str) -> bool {
    !content.lines().any(|line| {
        let Some((key, value)) = line.split_once('=') else {
            return false;
        };
        let key = key.trim();
        let value = value.trim();
        (key.eq_ignore_ascii_case("Hidden") && value.eq_ignore_ascii_case("true"))
            || (key.eq_ignore_ascii_case("X-GNOME-Autostart-enabled")
                && value.eq_ignore_ascii_case("false"))
    })
}

fn write_autostart_entry(file: &Path, content: &str) -> Result<(), String> {
    let directory = file.parent().ok_or("invalid autostart path")?;
    std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let temporary = file.with_extension(format!("desktop-{}.tmp", std::process::id()));
    std::fs::write(&temporary, content).map_err(|error| error.to_string())?;
    std::fs::rename(&temporary, file).map_err(|error| error.to_string())
}

pub(crate) fn repair_autostart_entry_at(file: &Path, executable: &Path) -> Result<bool, String> {
    let current = std::fs::read_to_string(file).map_err(|error| error.to_string())?;
    if !autostart_entry_is_enabled(&current) {
        return Ok(false);
    }
    let desired = autostart_entry(executable);
    if current == desired {
        return Ok(false);
    }
    write_autostart_entry(file, &desired)?;
    Ok(true)
}

pub(crate) fn repair_autostart_entry() -> Result<bool, String> {
    if cfg!(debug_assertions) {
        return Ok(false);
    }
    let file = autostart_file()?;
    if !file.exists() {
        return Ok(false);
    }
    repair_autostart_entry_at(&file, &autostart_executable()?)
}

#[tauri::command]
pub(crate) fn set_autostart(enable: bool) -> Result<(), String> {
    let file = autostart_file()?;
    if enable {
        write_autostart_entry(&file, &autostart_entry(&autostart_executable()?))?;
    } else {
        let _ = std::fs::remove_file(&file);
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn autostart_enabled() -> bool {
    autostart_file()
        .ok()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .is_some_and(|content| autostart_entry_is_enabled(&content))
}
