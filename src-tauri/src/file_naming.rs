use crate::{download_categories::category_of, url_utils::ext_for_ctype};
use once_cell::sync::OnceCell;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Mutex,
};

/// Full target paths reserved by in-flight downloads.
static RESERVED: OnceCell<Mutex<HashSet<String>>> = OnceCell::new();

pub(crate) const FILESYSTEM_NAME_MAX_BYTES: usize = 255;
pub(crate) const MAX_OUTPUT_FILENAME_BYTES: usize = FILESYSTEM_NAME_MAX_BYTES - 15;

pub(crate) fn reserved() -> &'static Mutex<HashSet<String>> {
    RESERVED.get_or_init(|| Mutex::new(HashSet::new()))
}

fn truncate_utf8_bytes(value: &str, max_bytes: usize) -> &str {
    if value.len() <= max_bytes {
        return value;
    }
    let mut end = max_bytes;
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    &value[..end]
}

pub(crate) fn normalized_output_filename(filename: &str) -> String {
    let component = filename.rsplit(['/', '\\']).next().unwrap_or("").trim();
    let component = component.replace('\0', "_");
    if component.is_empty() || matches!(component.as_str(), "." | "..") {
        "download".into()
    } else {
        component
    }
}

pub(crate) fn bounded_output_filename(filename: &str, duplicate: Option<usize>) -> String {
    let duplicate = duplicate
        .map(|number| format!(" ({number})"))
        .unwrap_or_default();
    let (stem, extension) = match filename.rfind('.') {
        Some(index) if index > 0 => (&filename[..index], &filename[index..]),
        _ => (filename, ""),
    };
    let max_extension = MAX_OUTPUT_FILENAME_BYTES
        .saturating_sub(duplicate.len())
        .saturating_sub(1);
    let extension = truncate_utf8_bytes(extension, max_extension);
    let max_stem = MAX_OUTPUT_FILENAME_BYTES
        .saturating_sub(duplicate.len())
        .saturating_sub(extension.len());
    let stem = truncate_utf8_bytes(stem, max_stem);
    format!("{stem}{duplicate}{extension}")
}

pub(crate) fn output_filename_with_content_type(
    filename: &str,
    content_type: Option<&str>,
) -> String {
    let mut filename = normalized_output_filename(filename);
    if Path::new(&filename).extension().is_none()
        && let Some(extension) = content_type
            .map(str::to_lowercase)
            .as_deref()
            .and_then(ext_for_ctype)
    {
        filename.push('.');
        filename.push_str(extension);
    }
    bounded_output_filename(&filename, None)
}

/// Choose and reserve a name that collides with neither disk nor in-flight work.
pub(crate) fn unique_out(dir: &Path, filename: &str) -> String {
    std::fs::create_dir_all(dir).ok();
    let filename = normalized_output_filename(filename);
    let taken = |name: &str| -> bool {
        let full = dir.join(name).display().to_string();
        Path::new(&full).exists()
            || Path::new(&format!("{full}.dm-auth")).exists()
            || reserved()
                .lock()
                .map(|paths| paths.contains(&full))
                .unwrap_or(false)
    };
    let mut name = bounded_output_filename(&filename, None);
    let mut duplicate = 1;
    while taken(&name) && duplicate < 10000 {
        name = bounded_output_filename(&filename, Some(duplicate));
        duplicate += 1;
    }
    if let Ok(mut paths) = reserved().lock() {
        paths.insert(dir.join(&name).display().to_string());
    }
    name
}

pub(crate) fn unreserve(path: &str) {
    if let Ok(mut paths) = reserved().lock() {
        paths.remove(path);
    }
}

/// Move a finished file into its category subfolder under a unique name.
pub(crate) fn organize_path(path: &str) -> String {
    let source = PathBuf::from(path);
    let name = match source.file_name().and_then(|name| name.to_str()) {
        Some(name) => name.to_string(),
        None => return path.to_string(),
    };
    if !source.exists() {
        return path.to_string();
    }
    let destination_dir = category_of(&name).1;
    if source.parent() == Some(destination_dir.as_path()) {
        return path.to_string();
    }
    let output = unique_out(&destination_dir, &name);
    let destination = destination_dir.join(&output);
    if std::fs::rename(&source, &destination).is_err() {
        if std::fs::copy(&source, &destination).is_ok() {
            std::fs::remove_file(&source).ok();
        } else {
            unreserve(&destination.display().to_string());
            return path.to_string();
        }
    }
    destination.display().to_string()
}
