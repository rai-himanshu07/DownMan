use serde_json::Value;
use std::path::Path;

pub(crate) fn url_of_task(task: &Value) -> String {
    task.get("files")
        .and_then(|files| files.get(0))
        .and_then(|file| file.get("uris"))
        .and_then(|uris| uris.get(0))
        .and_then(|uri| uri.get("uri"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// Resolve a human-friendly file name from an aria2 task value.
pub(crate) fn task_name(task: &Value) -> String {
    if let Some(title) = task
        .get("dmTitle")
        .and_then(Value::as_str)
        .filter(|title| !title.is_empty())
    {
        return title.to_string();
    }
    if let Some(name) = task
        .get("bittorrent")
        .and_then(|bittorrent| bittorrent.get("info"))
        .and_then(|info| info.get("name"))
        .and_then(Value::as_str)
    {
        return name.to_string();
    }
    let path = task
        .get("files")
        .and_then(|files| files.get(0))
        .and_then(|file| file.get("path"))
        .and_then(Value::as_str)
        .unwrap_or("download");
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
        .to_string()
}

/// True for a download that has been replaced by another and must never be
/// shown or recorded: a magnet's metadata fetch (which spawns the real torrent,
/// exposed via `followedBy`) or any `[METADATA]...` placeholder.
pub(crate) fn is_superseded(task: &Value) -> bool {
    if task
        .get("followedBy")
        .and_then(Value::as_array)
        .map(|followed_by| !followed_by.is_empty())
        .unwrap_or(false)
    {
        return true;
    }
    if task_name(task).starts_with("[METADATA]") {
        return true;
    }
    task.get("files")
        .and_then(|files| files.get(0))
        .and_then(|file| file.get("path"))
        .and_then(Value::as_str)
        .and_then(|path| Path::new(path).file_name().and_then(|name| name.to_str()))
        .map(|basename| basename.starts_with("[METADATA]"))
        .unwrap_or(false)
}
