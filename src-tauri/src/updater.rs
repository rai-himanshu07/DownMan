use crate::settings::{real_home_dir, state_dir};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

static YTDLP_AUTO: AtomicBool = AtomicBool::new(true);
static YTDLP_LAST_CHECK: AtomicU64 = AtomicU64::new(0);
static APP_LAST_CHECK: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AppUpdateStatus {
    pub(crate) current: String,
    pub(crate) latest: String,
    pub(crate) available: bool,
    pub(crate) url: String,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

pub(crate) fn ytdlp_user_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join(".local/share"))
        .join("DownMan")
        .join("bin")
        .join("yt-dlp")
}

pub(crate) fn resolve_ytdlp(resource_dir: Option<&Path>) -> String {
    if let Ok(path) = std::env::var("DOWNMAN_YTDLP") {
        return path;
    }
    let user_copy = ytdlp_user_path();
    if user_copy.exists() {
        return user_copy.display().to_string();
    }
    if let Ok(executable) = std::env::current_exe()
        && let Some(directory) = executable.parent()
    {
        for relative in ["downman-ytdlp", "yt-dlp"] {
            let path = directory.join(relative);
            if path.exists() {
                return path.display().to_string();
            }
        }
    }
    if let Some(resource_dir) = resource_dir {
        for name in ["downman-ytdlp", "yt-dlp"] {
            let path = resource_dir.join(name);
            if path.exists() {
                return path.display().to_string();
            }
        }
    }
    // Development tree only: in a release build a relative path would run whatever
    // sits in the directory DownMan happened to be started from.
    #[cfg(debug_assertions)]
    for candidate in ["src-tauri/binaries/yt-dlp", "binaries/yt-dlp"] {
        if Path::new(candidate).exists() {
            return candidate.to_string();
        }
    }
    "yt-dlp".into()
}

pub(crate) fn augmented_path() -> String {
    let mut parts = Vec::new();
    if let Ok(path) = std::env::var("PATH") {
        parts.push(path);
    }
    let home = if std::env::var_os("SNAP").is_some() {
        real_home_dir().unwrap_or_default()
    } else {
        dirs::home_dir().unwrap_or_default()
    };
    for extra in [
        home.join(".local/bin"),
        home.join(".deno/bin"),
        home.join("bin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/snap/bin"),
    ] {
        let extra = extra.display().to_string();
        if !parts
            .iter()
            .any(|path| path.split(':').any(|segment| segment == extra))
        {
            parts.push(extra);
        }
    }
    parts.join(":")
}

fn binary_in_path(name: &str) -> bool {
    augmented_path()
        .split(':')
        .any(|directory| !directory.is_empty() && Path::new(directory).join(name).exists())
}

pub(crate) fn js_runtime() -> Option<&'static str> {
    ["deno", "node", "bun"]
        .into_iter()
        .find(|runtime| binary_in_path(runtime))
}

#[tauri::command]
pub(crate) fn js_runtime_status() -> String {
    js_runtime()
        .map(String::from)
        .unwrap_or_else(|| "none".into())
}

pub(crate) fn installed_ytdlp_version(binary: &str) -> String {
    Command::new(binary)
        .arg("--version")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .unwrap_or_default()
}

#[tauri::command]
pub(crate) async fn update_ytdlp() -> Result<String, String> {
    const BIN_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux";
    const SUM_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS";
    let bytes = reqwest::get(BIN_URL)
        .await
        .map_err(|error| format!("download failed: {error}"))?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .bytes()
        .await
        .map_err(|error| error.to_string())?;
    if bytes.len() < 1_000_000 {
        return Err("Download looked too small — aborted.".into());
    }
    let sums = reqwest::get(SUM_URL)
        .await
        .map_err(|error| error.to_string())?
        .text()
        .await
        .map_err(|error| error.to_string())?;
    let expected = sums
        .lines()
        .find(|line| line.split_whitespace().nth(1) == Some("yt-dlp_linux"))
        .and_then(|line| line.split_whitespace().next())
        .map(str::to_lowercase)
        .ok_or("Could not find yt-dlp_linux in the published checksums.")?;
    let destination = ytdlp_user_path();
    std::fs::create_dir_all(destination.parent().ok_or("bad path")?)
        .map_err(|error| error.to_string())?;
    let temporary = destination.with_extension("download");
    std::fs::write(&temporary, &bytes).map_err(|error| error.to_string())?;
    let checksum_output = Command::new("sha256sum")
        .arg(&temporary)
        .output()
        .map_err(|error| error.to_string())?;
    let actual = String::from_utf8_lossy(&checksum_output.stdout)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_lowercase();
    if actual != expected {
        let _ = std::fs::remove_file(&temporary);
        return Err("Checksum mismatch — download discarded for safety.".into());
    }
    std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o755))
        .map_err(|error| error.to_string())?;
    let version_output = Command::new(&temporary)
        .arg("--version")
        .output()
        .map_err(|error| error.to_string())?;
    if !version_output.status.success() {
        let _ = std::fs::remove_file(&temporary);
        return Err("The downloaded yt-dlp did not run.".into());
    }
    let version = String::from_utf8_lossy(&version_output.stdout)
        .trim()
        .to_string();
    std::fs::rename(&temporary, &destination).map_err(|error| error.to_string())?;
    Ok(version)
}

fn ytdlp_config_file() -> PathBuf {
    state_dir().join(".downman-ytdlp.json")
}

pub(crate) fn load_ytdlp_config() {
    if let Ok(serialized) = std::fs::read_to_string(ytdlp_config_file())
        && let Ok(value) = serde_json::from_str::<Value>(&serialized)
    {
        if let Some(enabled) = value.get("auto").and_then(Value::as_bool) {
            YTDLP_AUTO.store(enabled, Ordering::Relaxed);
        }
        if let Some(last_check) = value.get("last_check").and_then(Value::as_u64) {
            YTDLP_LAST_CHECK.store(last_check, Ordering::Relaxed);
        }
    }
}

fn save_ytdlp_config() {
    let value = json!({
        "auto": YTDLP_AUTO.load(Ordering::Relaxed),
        "last_check": YTDLP_LAST_CHECK.load(Ordering::Relaxed),
    });
    let _ = std::fs::write(ytdlp_config_file(), value.to_string());
}

async fn latest_ytdlp_tag() -> Result<String, String> {
    let client = reqwest::Client::builder()
        .user_agent("DownMan")
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .head("https://github.com/yt-dlp/yt-dlp/releases/latest")
        .send()
        .await
        .map_err(|error| error.to_string())?;
    response
        .url()
        .path()
        .rsplit('/')
        .next()
        .filter(|tag| !tag.is_empty() && *tag != "latest")
        .map(String::from)
        .ok_or_else(|| "could not resolve latest yt-dlp tag".into())
}

pub(crate) async fn ytdlp_autoupdate_tick(binary: &str) {
    if !YTDLP_AUTO.load(Ordering::Relaxed) {
        return;
    }
    let installed = installed_ytdlp_version(binary);
    let first_time = installed.is_empty() && !ytdlp_user_path().exists();
    let now = now_secs();
    let due = now.saturating_sub(YTDLP_LAST_CHECK.load(Ordering::Relaxed)) >= 24 * 3600;
    if !first_time && !due {
        return;
    }
    if first_time {
        if let Ok(version) = update_ytdlp().await {
            eprintln!("DownMan: installed yt-dlp {version}");
            YTDLP_LAST_CHECK.store(now, Ordering::Relaxed);
            save_ytdlp_config();
        }
        return;
    }
    match latest_ytdlp_tag().await {
        Ok(tag) => {
            if !installed.is_empty() && installed != tag {
                match update_ytdlp().await {
                    Ok(version) => eprintln!("DownMan: updated yt-dlp {installed} -> {version}"),
                    Err(error) => eprintln!("DownMan: yt-dlp update failed ({error})"),
                }
            }
            YTDLP_LAST_CHECK.store(now, Ordering::Relaxed);
            save_ytdlp_config();
        }
        Err(error) => eprintln!("DownMan: yt-dlp version check skipped ({error})"),
    }
}

#[tauri::command]
pub(crate) fn ytdlp_auto_update() -> bool {
    YTDLP_AUTO.load(Ordering::Relaxed)
}

#[tauri::command]
pub(crate) fn set_ytdlp_auto_update(enable: bool) {
    YTDLP_AUTO.store(enable, Ordering::Relaxed);
    save_ytdlp_config();
}

fn app_update_file() -> PathBuf {
    state_dir().join(".downman-app-update.json")
}

pub(crate) fn load_app_update_state() {
    if let Ok(serialized) = std::fs::read_to_string(app_update_file())
        && let Ok(value) = serde_json::from_str::<Value>(&serialized)
        && let Some(last_check) = value.get("last_check").and_then(Value::as_u64)
    {
        APP_LAST_CHECK.store(last_check, Ordering::Relaxed);
    }
}

fn save_app_update_state(latest: &str) {
    let value = json!({
        "last_check": APP_LAST_CHECK.load(Ordering::Relaxed),
        "latest": latest,
    });
    let _ = std::fs::write(app_update_file(), value.to_string());
}

pub(crate) fn version_triplet(value: &str) -> Option<[u64; 3]> {
    let core = value.trim().trim_start_matches('v').split('-').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some([major, minor, patch])
}

pub(crate) fn version_is_newer(candidate: &str, current: &str) -> bool {
    matches!(
        (version_triplet(candidate), version_triplet(current)),
        (Some(candidate), Some(current)) if candidate > current
    )
}

async fn fetch_app_update() -> Result<AppUpdateStatus, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let client = reqwest::Client::builder()
        .user_agent(format!("DownMan/{current}"))
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .head("https://github.com/rai-himanshu07/DownMan/releases/latest")
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let url = response.url().to_string();
    let latest = response
        .url()
        .path()
        .rsplit('/')
        .next()
        .filter(|tag| version_triplet(tag).is_some())
        .ok_or_else(|| "could not resolve the latest DownMan release".to_string())?
        .trim_start_matches('v')
        .to_string();
    Ok(AppUpdateStatus {
        available: version_is_newer(&latest, &current),
        current,
        latest,
        url,
    })
}

#[tauri::command]
pub(crate) async fn app_update_check() -> Result<AppUpdateStatus, String> {
    let status = fetch_app_update().await?;
    APP_LAST_CHECK.store(now_secs(), Ordering::Relaxed);
    save_app_update_state(&status.latest);
    Ok(status)
}

pub(crate) fn start_app_update_check(notify: fn(&str, &str)) {
    // The Snap Store updates snap installs; a GitHub release is no use to them.
    if std::env::var_os("SNAP").is_some() {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(10));
        let now = now_secs();
        if now.saturating_sub(APP_LAST_CHECK.load(Ordering::Relaxed)) < 24 * 3600 {
            return;
        }
        if let Ok(status) = tauri::async_runtime::block_on(app_update_check())
            && status.available
        {
            notify(
                "DownMan update available",
                &format!("Version {} is ready on GitHub Releases.", status.latest),
            );
        }
    });
}
