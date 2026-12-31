use once_cell::sync::OnceCell;
use std::{path::PathBuf, process::Command, sync::Mutex};

static DOWNLOAD_DIR: OnceCell<Mutex<Option<String>>> = OnceCell::new();
static REAL_HOME: OnceCell<Option<PathBuf>> = OnceCell::new();

/// snapd rewrites $HOME to the snap's own per-revision data dir, which would otherwise
/// silently move downloads under ~/snap/downman/<rev>/Downloads instead of ~/Downloads.
/// Cached: the real UID/home can't change within a process's lifetime.
pub(crate) fn real_home_dir() -> Option<PathBuf> {
    REAL_HOME
        .get_or_init(|| {
            let uid = Command::new("id").arg("-u").output().ok()?;
            let uid = String::from_utf8_lossy(&uid.stdout).trim().to_string();
            let passwd = Command::new("getent")
                .args(["passwd", &uid])
                .output()
                .ok()?;
            String::from_utf8_lossy(&passwd.stdout)
                .trim()
                .split(':')
                .nth(5)
                .filter(|home| !home.is_empty())
                .map(PathBuf::from)
        })
        .clone()
}

/// Real HOME/XDG dirs for spawned children — yt-dlp's browser-cookie lookup needs
/// them, not the snap-remapped ones. Empty (no-op) outside a snap.
pub(crate) fn snap_home_env_overrides() -> Vec<(&'static str, String)> {
    if std::env::var_os("SNAP").is_none() {
        return Vec::new();
    }
    let Some(home) = real_home_dir() else {
        return Vec::new();
    };
    vec![
        ("HOME", home.display().to_string()),
        (
            "XDG_CONFIG_HOME",
            home.join(".config").display().to_string(),
        ),
        (
            "XDG_DATA_HOME",
            home.join(".local/share").display().to_string(),
        ),
        ("XDG_CACHE_HOME", home.join(".cache").display().to_string()),
    ]
}

fn default_download_dir() -> PathBuf {
    let base = if std::env::var_os("SNAP").is_some() {
        real_home_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_default()
            .join("Downloads")
    } else {
        dirs::download_dir().unwrap_or_else(|| dirs::home_dir().unwrap_or_default())
    };
    base.join("DownMan")
}

fn downloads_root(
    confined: bool,
    real_home: Option<PathBuf>,
    xdg_downloads: Option<PathBuf>,
) -> Option<PathBuf> {
    if confined {
        real_home.map(|home| home.join("Downloads"))
    } else {
        xdg_downloads
    }
}

/// The folder browsers save into, which is not DownMan's own save folder. Under snap
/// confinement dirs::download_dir() resolves inside the remapped $HOME, so the real
/// home is used instead.
pub(crate) fn user_downloads_dir() -> Option<PathBuf> {
    downloads_root(
        std::env::var_os("SNAP").is_some(),
        real_home_dir(),
        dirs::download_dir(),
    )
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

// Kept open (never closed) for the process lifetime — that's what holds the flock.
static INSTANCE_LOCK: OnceCell<std::fs::File> = OnceCell::new();

/// tauri-plugin-single-instance claims a D-Bus name to detect a second launch, which is
/// silently denied under strict snap confinement (no error, no fallback — the "second
/// instance" check just never fires, so two independent processes run and both start
/// processing the same job queue/state DB). This is a D-Bus-free backstop: an advisory
/// flock on a file under our own state dir, unaffected by confinement. Returns false if
/// another instance already holds it (caller should exit immediately without starting
/// anything else). Fails open (returns true) if the lock file itself can't be opened —
/// availability matters more than this guard in that unlikely case.
#[cfg(unix)]
pub(crate) fn acquire_single_instance_lock() -> bool {
    use std::os::unix::io::AsRawFd;
    std::fs::create_dir_all(state_dir()).ok();
    let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(state_dir().join(".downman.lock"))
    else {
        return true;
    };
    let locked = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
    if locked {
        INSTANCE_LOCK.set(file).ok();
    }
    locked
}

#[cfg(not(unix))]
pub(crate) fn acquire_single_instance_lock() -> bool {
    true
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

#[cfg(test)]
mod tests {
    use super::downloads_root;
    use std::path::PathBuf;

    #[test]
    fn confined_builds_use_the_real_home_not_the_remapped_one() {
        let real = Some(PathBuf::from("/home/user"));
        let remapped = Some(PathBuf::from("/home/user/snap/downman/1/Downloads"));
        assert_eq!(
            downloads_root(true, real.clone(), remapped.clone()),
            Some(PathBuf::from("/home/user/Downloads"))
        );
        assert_eq!(downloads_root(true, None, remapped), None);
        assert_eq!(
            downloads_root(false, real, Some(PathBuf::from("/data/Downloads"))),
            Some(PathBuf::from("/data/Downloads"))
        );
    }
}
