use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};

static AV_SCAN: AtomicBool = AtomicBool::new(false);
static AUTO_EXTRACT: AtomicBool = AtomicBool::new(false);

pub(crate) fn find_binary(binary: &str) -> Option<String> {
    let path = std::env::var_os("PATH")?;
    for directory in std::env::split_paths(&path) {
        let candidate = directory.join(binary);
        if candidate.is_file() {
            return Some(candidate.display().to_string());
        }
    }
    None
}

pub(crate) fn av_scan_path(path: &str, notify: fn(&str, &str)) {
    if !AV_SCAN.load(Ordering::Relaxed) || path.is_empty() {
        return;
    }
    if find_binary("clamscan").is_none() {
        return;
    }
    let path = path.to_string();
    std::thread::spawn(move || {
        if let Ok(output) = Command::new("clamscan")
            .arg("--no-summary")
            .arg("-i")
            .arg(&path)
            .output()
            && output.status.code() == Some(1)
        {
            let name = Path::new(&path)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(&path);
            notify(
                "⚠ Threat detected",
                &format!("{name} was flagged by ClamAV"),
            );
        }
    });
}

#[tauri::command]
pub(crate) fn set_av_scan(enable: bool) {
    AV_SCAN.store(enable, Ordering::Relaxed);
}

fn unique_dir(parent: &Path, stem: &str) -> PathBuf {
    let mut destination = parent.join(stem);
    let mut index = 1;
    while destination.exists() {
        destination = parent.join(format!("{stem} ({index})"));
        index += 1;
    }
    destination
}

fn extract_archive(path: &str, lower_name: &str, destination: &Path) -> bool {
    std::fs::create_dir_all(destination).ok();
    let destination = destination.display().to_string();
    let run = |binary: &str, arguments: &[&str]| {
        Command::new(binary)
            .args(arguments)
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    };
    if lower_name.ends_with(".zip") {
        if find_binary("unzip").is_some() {
            return run("unzip", &["-o", path, "-d", &destination]);
        }
        if find_binary("7z").is_some() {
            return run("7z", &["x", "-y", &format!("-o{destination}"), path]);
        }
    } else if lower_name.ends_with(".rar") {
        if find_binary("unrar").is_some() {
            return run("unrar", &["x", "-o+", path, &format!("{destination}/")]);
        }
        if find_binary("7z").is_some() {
            return run("7z", &["x", "-y", &format!("-o{destination}"), path]);
        }
    } else if lower_name.ends_with(".7z") {
        if find_binary("7z").is_some() {
            return run("7z", &["x", "-y", &format!("-o{destination}"), path]);
        }
    } else if (lower_name.ends_with(".tar.gz")
        || lower_name.ends_with(".tgz")
        || lower_name.ends_with(".tar.xz")
        || lower_name.ends_with(".tar.bz2")
        || lower_name.ends_with(".tar"))
        && find_binary("tar").is_some()
    {
        return run("tar", &["xf", path, "-C", &destination]);
    }
    false
}

pub(crate) fn maybe_extract(path: &str, notify: fn(&str, &str)) {
    if !AUTO_EXTRACT.load(Ordering::Relaxed) {
        return;
    }
    let source = PathBuf::from(path);
    let lower_name = source
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_lowercase();
    let is_archive = [
        ".zip", ".rar", ".7z", ".tar.gz", ".tgz", ".tar.xz", ".tar.bz2", ".tar",
    ]
    .iter()
    .any(|extension| lower_name.ends_with(extension));
    if !is_archive {
        return;
    }
    let parent = match source.parent() {
        Some(directory) => directory.to_path_buf(),
        None => return,
    };
    let mut stem = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("archive")
        .to_string();
    if let Some(stripped) = stem.strip_suffix(".tar") {
        stem = stripped.to_string();
    }
    let destination = unique_dir(&parent, &stem);
    let path = path.to_string();
    std::thread::spawn(move || {
        if extract_archive(&path, &lower_name, &destination) {
            let label = destination
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("archive")
                .to_string();
            notify("✓ Extracted", &label);
        }
    });
}

#[tauri::command]
pub(crate) fn set_auto_extract(enable: bool) {
    AUTO_EXTRACT.store(enable, Ordering::Relaxed);
}
