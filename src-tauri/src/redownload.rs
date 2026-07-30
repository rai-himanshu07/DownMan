use crate::{
    aria2::ARIA2, browser_import::file_looks_html, download_files::no_organize,
    settings::download_dir, url_utils::url_filename,
};
use once_cell::sync::OnceCell;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
};

static TARGETS: OnceCell<Mutex<HashMap<String, (String, String)>>> = OnceCell::new();

fn targets() -> &'static Mutex<HashMap<String, (String, String)>> {
    TARGETS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn targets_snapshot() -> HashMap<String, (String, String)> {
    targets()
        .lock()
        .map(|targets| targets.clone())
        .unwrap_or_default()
}

pub(crate) fn take_target(gid: &str) -> Option<(String, String)> {
    targets().lock().ok()?.remove(gid)
}

pub(crate) async fn start_redownload(url: String, path: String) -> Result<String, String> {
    if url.trim().is_empty() {
        return Err("no source url".into());
    }
    let (directory, filename) = if !path.trim().is_empty() {
        let path = PathBuf::from(&path);
        let directory = path
            .parent()
            .map(Path::to_path_buf)
            .filter(|directory| !directory.as_os_str().is_empty())
            .unwrap_or_else(download_dir);
        let filename = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("download")
            .to_string();
        (directory, filename)
    } else {
        (download_dir(), url_filename(&url))
    };
    let filename = if filename.trim().is_empty() {
        "download".to_string()
    } else {
        filename
    };
    let extension = Path::new(&filename)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("")
        .to_lowercase();
    std::fs::create_dir_all(&directory).ok();
    let temporary_name = format!("{filename}.dm-new");
    let _ = std::fs::remove_file(directory.join(&temporary_name));
    let _ = std::fs::remove_file(directory.join(format!("{temporary_name}.aria2")));
    let mut options = serde_json::Map::new();
    options.insert("dir".into(), json!(directory.display().to_string()));
    options.insert("out".into(), json!(temporary_name));
    options.insert("allow-overwrite".into(), json!("true"));
    let gid = ARIA2
        .get()
        .ok_or_else(|| "aria2 not started".to_string())?
        .add_uri(vec![url], Value::Object(options))
        .await
        .map_err(|error| error.to_string())?;
    if let Ok(mut explicit_destinations) = no_organize().lock() {
        explicit_destinations.insert(gid.clone());
    }
    if let Ok(mut targets) = targets().lock() {
        targets.insert(
            gid.clone(),
            (directory.join(&filename).display().to_string(), extension),
        );
    }
    Ok(gid)
}

pub(crate) fn finish_redownload(
    temporary_path: &str,
    final_path: &str,
    expected_extension: &str,
    notify: fn(&str, &str),
) {
    let name = Path::new(final_path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file")
        .to_string();
    let returned_html = file_looks_html(temporary_path)
        && !expected_extension.is_empty()
        && expected_extension != "html"
        && expected_extension != "htm";
    if returned_html {
        let _ = std::fs::remove_file(temporary_path);
        let _ = std::fs::remove_file(format!("{temporary_path}.aria2"));
        notify(
            &format!("✗ Re-download failed: {name}"),
            "The link returned a web page, not the file — it may have expired or need sign-in.",
        );
        return;
    }
    let moved = std::fs::rename(temporary_path, final_path).is_ok()
        || (std::fs::copy(temporary_path, final_path).is_ok() && {
            let _ = std::fs::remove_file(temporary_path);
            true
        });
    if moved {
        notify(&format!("✓ Re-downloaded: {name}"), final_path);
    } else {
        notify(
            &format!("✗ Re-download failed: {name}"),
            "Could not replace the original file.",
        );
    }
}
