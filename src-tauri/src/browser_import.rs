use crate::{
    download_categories::category_of,
    file_naming::unique_out,
    settings::{download_dir, user_downloads_dir},
};
use serde_json::{Value, json};
use std::{
    io::Read,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub(crate) struct ImportedBrowserFile {
    pub(crate) gid: String,
    pub(crate) destination: PathBuf,
    pub(crate) output_name: String,
    pub(crate) history_record: Value,
}

pub(crate) fn file_looks_html(path: &str) -> bool {
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(_) => return false,
    };
    let mut buffer = [0u8; 512];
    let length = file.read(&mut buffer).unwrap_or(0);
    let head = String::from_utf8_lossy(&buffer[..length])
        .trim_start()
        .to_lowercase();
    head.starts_with("<!doctype html") || head.starts_with("<html") || head.starts_with("<head")
}

pub(crate) fn browser_import_path_allowed(source: &Path, downloads: &Path) -> bool {
    source != downloads && source.starts_with(downloads)
}

pub(crate) fn browser_import_source(path: &str) -> Result<PathBuf, String> {
    let source = std::fs::canonicalize(path)
        .map_err(|_| "browser file is no longer available".to_string())?;
    let downloads =
        user_downloads_dir().ok_or_else(|| "Downloads folder is unavailable".to_string())?;
    let downloads = std::fs::canonicalize(downloads)
        .map_err(|_| "Downloads folder is unavailable".to_string())?;
    if !browser_import_path_allowed(&source, &downloads) || !source.is_file() {
        return Err("browser file must be a regular file inside Downloads".into());
    }
    Ok(source)
}

pub(crate) fn validate_browser_file_content(source: &Path, name: &str) -> Result<(), String> {
    let extension = Path::new(name)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !matches!(extension.as_str(), "html" | "htm")
        && file_looks_html(&source.display().to_string())
    {
        return Err(
            "The browser received a sign-in web page instead of the requested file. Sign in again and start a fresh download."
                .into(),
        );
    }
    Ok(())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn import_browser_file(
    path: &str,
    source_url: &str,
    requested_dir: Option<&str>,
    requested_name: Option<&str>,
    organize: bool,
) -> Result<ImportedBrowserFile, String> {
    let source = browser_import_source(path)?;
    let original_name = source
        .file_name()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "browser file has no usable name".to_string())?
        .to_string();
    validate_browser_file_content(&source, &original_name)?;
    let name = match requested_name
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(value) => Path::new(value)
            .file_name()
            .and_then(|part| part.to_str())
            .filter(|part| !part.is_empty())
            .ok_or_else(|| "browser file has no usable name".to_string())?
            .to_string(),
        None => original_name,
    };
    let destination_dir = requested_dir
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if organize {
                category_of(&name).1
            } else {
                download_dir()
            }
        });
    std::fs::create_dir_all(&destination_dir)
        .map_err(|error| format!("could not create destination folder: {error}"))?;
    let output_name = unique_out(&destination_dir, &name);
    let destination = destination_dir.join(&output_name);
    if source != destination && std::fs::rename(&source, &destination).is_err() {
        std::fs::copy(&source, &destination)
            .map_err(|error| format!("could not import browser file: {error}"))?;
        std::fs::remove_file(&source)
            .map_err(|error| format!("could not remove browser copy: {error}"))?;
    }
    let size = std::fs::metadata(&destination)
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    let now = now_ms();
    let gid = format!("local-{now}");
    let source_uri = if source_url.starts_with("http://") || source_url.starts_with("https://") {
        source_url.to_string()
    } else {
        String::new()
    };
    let history_record = json!({
        "gid": gid,
        "status": "complete",
        "addedAt": now,
        "completedAt": now,
        "totalLength": size.to_string(),
        "completedLength": size.to_string(),
        "downloadSpeed": "0",
        "uploadSpeed": "0",
        "connections": "0",
        "dir": destination_dir.display().to_string(),
        "files": [{
            "path": destination.display().to_string(),
            "length": size.to_string(),
            "uris": if source_uri.is_empty() { json!([]) } else { json!([{ "uri": source_uri }]) }
        }],
        "dmKind": "browser-local"
    });
    Ok(ImportedBrowserFile {
        gid,
        destination,
        output_name,
        history_record,
    })
}
