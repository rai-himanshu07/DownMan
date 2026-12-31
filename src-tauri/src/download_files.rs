use crate::{
    file_naming::{unique_out, unreserve},
    history::{history_path, update_history},
    url_utils::url_filename,
};
use once_cell::sync::OnceCell;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Mutex,
};

static NO_ORGANIZE: OnceCell<Mutex<HashSet<String>>> = OnceCell::new();

pub(crate) fn no_organize() -> &'static Mutex<HashSet<String>> {
    NO_ORGANIZE.get_or_init(|| Mutex::new(HashSet::new()))
}

pub(crate) fn retry_filename(task: &Value, url: &str) -> String {
    let failed_path = task
        .get("files")
        .and_then(|files| files.get(0))
        .and_then(|file| file.get("path"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let failed_name = Path::new(failed_path)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    if failed_name.is_empty() || failed_name.starts_with('&') || failed_name.starts_with('?') {
        url_filename(url)
    } else {
        failed_name.to_string()
    }
}

pub(crate) fn is_gone(task: &Value) -> bool {
    let status = task.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "error" || status == "removed" {
        return true;
    }
    let path = task
        .get("files")
        .and_then(|files| files.get(0))
        .and_then(|file| file.get("path"))
        .and_then(Value::as_str)
        .unwrap_or("");
    status == "complete"
        && !path.is_empty()
        && Path::new(path).is_absolute()
        && !Path::new(path).exists()
}

pub(crate) fn clear_download_cache(keep: &HashSet<String>, base: &Path) -> Value {
    let mut freed = 0u64;
    let mut removed = 0u64;
    let mut directories = vec![base.to_path_buf()];
    if let Ok(entries) = std::fs::read_dir(base) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                directories.push(entry.path());
            }
        }
    }
    for directory in directories {
        let entries = match std::fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                continue;
            }
            let full_path = path.display().to_string();
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            let is_temporary = name.ends_with(".dm-new")
                || name.ends_with(".dm-new.aria2")
                || name.ends_with(".dm-auth");
            let is_control = name.ends_with(".aria2");
            if !is_temporary && !is_control {
                continue;
            }
            let controlled = full_path
                .strip_suffix(".aria2")
                .unwrap_or(&full_path)
                .to_string();
            if keep.contains(&full_path) || keep.contains(&controlled) {
                continue;
            }
            let size = entry.metadata().map(|metadata| metadata.len()).unwrap_or(0);
            if std::fs::remove_file(&path).is_ok() {
                freed += size;
                removed += 1;
            }
            if is_control {
                let partial = PathBuf::from(&controlled);
                if partial.exists() && !keep.contains(&controlled) {
                    let partial_size = std::fs::metadata(&partial)
                        .map(|metadata| metadata.len())
                        .unwrap_or(0);
                    if std::fs::remove_file(&partial).is_ok() {
                        freed += partial_size;
                        removed += 1;
                    }
                }
            }
        }
    }
    json!({ "bytes": freed, "files": removed })
}

/// Top-level on-disk path holding a torrent's data: the torrent folder for
/// multi-file torrents, or the single file otherwise.
fn torrent_root_path(task: &Value) -> Option<String> {
    let info_name = task
        .get("bittorrent")
        .and_then(|bittorrent| bittorrent.get("info"))
        .and_then(|info| info.get("name"))
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty() && !name.starts_with("[METADATA]"))?;
    let files = task.get("files").and_then(Value::as_array)?;
    for file in files {
        if let Some(path) = file.get("path").and_then(Value::as_str) {
            for ancestor in Path::new(path).ancestors() {
                if ancestor.is_absolute()
                    && ancestor.file_name().and_then(|name| name.to_str()) == Some(info_name)
                {
                    return Some(ancestor.display().to_string());
                }
            }
        }
    }
    None
}

pub(crate) fn delete_task_files(task: &Value) {
    if task.get("bittorrent").is_some()
        && let Some(root) = torrent_root_path(task)
    {
        let path = PathBuf::from(&root);
        if path.is_dir() {
            let _ = std::fs::remove_dir_all(&path);
        } else {
            let _ = std::fs::remove_file(&path);
        }
        let _ = std::fs::remove_file(format!("{root}.aria2"));
        return;
    }
    if let Some(files) = task.get("files").and_then(Value::as_array) {
        for file in files {
            if let Some(path) = file.get("path").and_then(Value::as_str)
                && !path.is_empty()
                && Path::new(path).is_absolute()
            {
                let _ = std::fs::remove_file(path);
                let _ = std::fs::remove_file(format!("{path}.aria2"));
            }
        }
    }
}

/// Rename within the same folder. Never replaces something already there.
fn rename_path(source: &Path, new_name: &str) -> Result<PathBuf, String> {
    let new_name = new_name.trim();
    if new_name.is_empty() || new_name == "." || new_name == ".." || new_name.contains('/') {
        return Err("invalid name".into());
    }
    let destination = source.parent().ok_or("no parent")?.join(new_name);
    if destination == source {
        return Ok(destination);
    }
    if destination.symlink_metadata().is_ok() {
        return Err(format!("\"{new_name}\" already exists in that folder"));
    }
    std::fs::rename(source, &destination).map_err(|error| error.to_string())?;
    Ok(destination)
}

/// Move into another folder, adding " (1)" and so on rather than replacing a file.
fn move_path(source: &Path, new_dir: &Path) -> Result<PathBuf, String> {
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("no name")?;
    if !source.exists() {
        return Err("the file is no longer there".into());
    }
    std::fs::create_dir_all(new_dir)
        .map_err(|error| format!("could not create the folder: {error}"))?;
    let already_there = source
        .parent()
        .and_then(|parent| parent.canonicalize().ok())
        == new_dir.canonicalize().ok();
    if already_there {
        return Ok(source.to_path_buf());
    }
    let destination = new_dir.join(unique_out(new_dir, name));
    let moved = transfer_file(source, &destination);
    unreserve(&destination.display().to_string());
    moved.map(|()| destination)
}

/// `destination` must not exist. A failed cross-disk move leaves only the original.
fn transfer_file(source: &Path, destination: &Path) -> Result<(), String> {
    if std::fs::rename(source, destination).is_ok() {
        return Ok(());
    }
    if let Err(error) = std::fs::copy(source, destination) {
        let _ = std::fs::remove_file(destination);
        return Err(error.to_string());
    }
    if let Err(error) = std::fs::remove_file(source) {
        let _ = std::fs::remove_file(destination);
        return Err(format!("could not remove the original: {error}"));
    }
    Ok(())
}

fn record_new_path(gid: &str, new_path: String) {
    update_history(gid, move |record| {
        let length = record
            .get("files")
            .and_then(|files| files.get(0))
            .and_then(|file| file.get("length"))
            .cloned()
            .unwrap_or(json!("0"));
        let uris = record
            .get("files")
            .and_then(|files| files.get(0))
            .and_then(|file| file.get("uris"))
            .cloned()
            .unwrap_or(json!([]));
        record["files"] = json!([{ "path": new_path, "length": length, "uris": uris }]);
    });
}

#[tauri::command]
pub(crate) fn rename_file(gid: String, new_name: String) -> Result<String, String> {
    let old = history_path(&gid).ok_or("not found")?;
    let new_path = rename_path(Path::new(&old), &new_name)?
        .display()
        .to_string();
    record_new_path(&gid, new_path.clone());
    Ok(new_path)
}

#[tauri::command]
pub(crate) fn move_file(gid: String, new_dir: String) -> Result<String, String> {
    let new_dir = new_dir.trim();
    if new_dir.is_empty() {
        return Err("no folder".into());
    }
    let old = history_path(&gid).ok_or("not found")?;
    let new_path = move_path(Path::new(&old), Path::new(new_dir))?
        .display()
        .to_string();
    record_new_path(&gid, new_path.clone());
    Ok(new_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("downman-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(directory.join("other")).unwrap();
        directory
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn rename_refuses_to_replace_an_existing_file() {
        let directory = scratch("rename");
        let source = directory.join("a.txt");
        std::fs::write(&source, "a").unwrap();
        std::fs::write(directory.join("b.txt"), "b").unwrap();

        assert!(rename_path(&source, "b.txt").is_err());
        assert!(rename_path(&source, "..").is_err());
        assert_eq!(read(&source), "a");
        assert_eq!(read(&directory.join("b.txt")), "b");

        assert_eq!(rename_path(&source, "a.txt").unwrap(), source);
        let renamed = rename_path(&source, "c.txt").unwrap();
        assert_eq!(read(&renamed), "a");
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn move_keeps_both_files_when_the_name_is_taken() {
        let directory = scratch("move");
        let source = directory.join("a.txt");
        std::fs::write(&source, "new").unwrap();
        std::fs::write(directory.join("other/a.txt"), "old").unwrap();

        assert_eq!(move_path(&source, &directory).unwrap(), source);

        let moved = move_path(&source, &directory.join("other")).unwrap();
        assert_ne!(moved, directory.join("other/a.txt"));
        assert_eq!(read(&moved), "new");
        assert_eq!(read(&directory.join("other/a.txt")), "old");
        assert!(!source.exists());
        assert!(move_path(&source, &directory).is_err());
        std::fs::remove_dir_all(directory).unwrap();
    }
}
