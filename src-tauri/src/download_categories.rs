use crate::{
    browser_rules::{rules, save_rules},
    settings::{download_dir, state_dir},
};
use once_cell::sync::OnceCell;
use serde_json::{Value, json};
use std::{collections::HashSet, path::Path, sync::Mutex};

static CATEGORIES: OnceCell<Mutex<Value>> = OnceCell::new();

fn categories() -> &'static Mutex<Value> {
    CATEGORIES.get_or_init(|| Mutex::new(default_categories()))
}

/// Default categories. The first whose extension list matches wins.
pub(crate) fn default_categories() -> Value {
    json!([
        {"name":"Video","exts":["mp4","mkv","webm","avi","mov","ts","m4v","flv","wmv","mpg","mpeg","ogv","3gp"],"folder":"Video"},
        {"name":"Audio","exts":["mp3","flac","wav","aac","ogg","m4a","opus","wma"],"folder":"Audio"},
        {"name":"Images","exts":["jpg","jpeg","png","gif","webp","svg","bmp","tiff","ico","heic"],"folder":"Images"},
        {"name":"Documents","exts":["pdf","doc","docx","txt","epub","xls","xlsx","ppt","pptx","odt","rtf","csv","md"],"folder":"Documents"},
        {"name":"Programs","exts":["exe","msi","appimage","rpm","apk","dmg","pkg","deb"],"folder":"Programs"},
        {"name":"Archives","exts":["zip","rar","7z","tar","gz","xz","bz2","iso","img"],"folder":"Archives"},
        {"name":"Other","exts":[],"folder":"Other"}
    ])
}

fn categories_file() -> std::path::PathBuf {
    state_dir().join(".downman-categories.json")
}

pub(crate) fn load_categories() {
    if let Ok(serialized) = std::fs::read_to_string(categories_file())
        && let Ok(value @ Value::Array(_)) = serde_json::from_str::<Value>(&serialized)
        && let Ok(mut current) = categories().lock()
    {
        *current = value;
    }
}

fn save_categories() {
    if let Ok(current) = categories().lock()
        && let Ok(serialized) = serde_json::to_string_pretty(&*current)
    {
        let _ = std::fs::write(categories_file(), serialized);
    }
}

fn resolve_folder(folder: &str) -> std::path::PathBuf {
    let path = Path::new(folder);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        download_dir().join(folder)
    }
}

pub(crate) fn category_of(name: &str) -> (String, std::path::PathBuf) {
    let extension = name.rsplit('.').next().unwrap_or("").to_lowercase();
    if let Ok(current) = categories().lock()
        && let Value::Array(list) = &*current
    {
        if !extension.is_empty() {
            for category in list {
                if let Some(extensions) = category.get("exts").and_then(Value::as_array)
                    && extensions.iter().any(|candidate| {
                        candidate
                            .as_str()
                            .map(|candidate| candidate.eq_ignore_ascii_case(&extension))
                            .unwrap_or(false)
                    })
                {
                    let folder = category
                        .get("folder")
                        .and_then(Value::as_str)
                        .unwrap_or("Other");
                    let name = category
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("Other");
                    return (name.to_string(), resolve_folder(folder));
                }
            }
        }
        for category in list {
            let empty = category
                .get("exts")
                .and_then(Value::as_array)
                .map(Vec::is_empty)
                .unwrap_or(true);
            if empty {
                let folder = category
                    .get("folder")
                    .and_then(Value::as_str)
                    .unwrap_or("Other");
                let name = category
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Other");
                return (name.to_string(), resolve_folder(folder));
            }
        }
    }
    ("Other".to_string(), download_dir().join("Other"))
}

#[tauri::command]
pub(crate) fn get_categories() -> Value {
    let current = categories()
        .lock()
        .map(|current| current.clone())
        .unwrap_or_else(|_| default_categories());
    if let Value::Array(categories) = current {
        return Value::Array(
            categories
                .into_iter()
                .map(|mut category| {
                    let folder = category
                        .get("folder")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if let Value::Object(values) = &mut category {
                        values.insert(
                            "folderAbs".into(),
                            json!(resolve_folder(&folder).display().to_string()),
                        );
                    }
                    category
                })
                .collect(),
        );
    }
    default_categories()
}

fn category_exts(data: &Value) -> HashSet<String> {
    let mut extensions = HashSet::new();
    if let Value::Array(categories) = data {
        for category in categories {
            if let Some(values) = category.get("exts").and_then(Value::as_array) {
                for value in values {
                    if let Some(extension) = value.as_str() {
                        let extension = extension.trim().trim_start_matches('.').to_uppercase();
                        if !extension.is_empty() {
                            extensions.insert(extension);
                        }
                    }
                }
            }
        }
    }
    extensions
}

pub(crate) fn category_auto_capture_additions(
    previous: &Value,
    current: &Value,
    auto_extensions: &[String],
) -> Vec<String> {
    let previous = category_exts(previous);
    let current = category_exts(current);
    let defaults = category_exts(&default_categories());
    let existing: HashSet<String> = auto_extensions
        .iter()
        .map(|extension| extension.trim().trim_start_matches('.').to_uppercase())
        .collect();
    let mut added: Vec<String> = current
        .into_iter()
        .filter(|extension| {
            !existing.contains(extension)
                && (!previous.contains(extension) || !defaults.contains(extension))
        })
        .collect();
    added.sort();
    added
}

#[tauri::command]
pub(crate) fn set_categories(data: Value) -> Result<Value, String> {
    let Value::Array(input_categories) = &data else {
        return Err("categories must be a list".into());
    };
    let cleaned: Vec<Value> = input_categories
        .iter()
        .map(|category| {
            json!({
                "name": category.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                "exts": category.get("exts").cloned().unwrap_or(json!([])),
                "folder": category.get("folder").and_then(Value::as_str).unwrap_or("").to_string(),
            })
        })
        .collect();
    let current = Value::Array(cleaned);
    let mut category_guard = categories()
        .lock()
        .map_err(|_| "category settings unavailable")?;
    let mut rule_guard = rules()
        .lock()
        .map_err(|_| "browser interception settings unavailable")?;
    let mut auto_extensions: Vec<String> = rule_guard
        .get("autoExts")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(|value| {
                    value
                        .as_str()
                        .map(|extension| extension.trim().trim_start_matches('.').to_uppercase())
                })
                .collect()
        })
        .unwrap_or_default();
    let added = category_auto_capture_additions(&category_guard, &current, &auto_extensions);
    if !added.is_empty() {
        auto_extensions.extend(added.iter().cloned());
        auto_extensions.sort();
        auto_extensions.dedup();
        rule_guard["autoExts"] = json!(auto_extensions);
    }
    *category_guard = current;
    drop(category_guard);
    drop(rule_guard);
    save_categories();
    if !added.is_empty() {
        save_rules();
    }
    Ok(json!({ "added": added }))
}
