use crate::{aria2::ARIA2, settings::state_dir};
use once_cell::sync::OnceCell;
use serde_json::json;
use std::sync::Mutex;

static CUSTOM_TRACKERS: OnceCell<Mutex<Vec<String>>> = OnceCell::new();
static AUTO_TRACKERS: OnceCell<Mutex<Vec<String>>> = OnceCell::new();

fn custom_trackers() -> &'static Mutex<Vec<String>> {
    CUSTOM_TRACKERS.get_or_init(|| Mutex::new(Vec::new()))
}

fn auto_trackers() -> &'static Mutex<Vec<String>> {
    AUTO_TRACKERS.get_or_init(|| Mutex::new(Vec::new()))
}

fn trackers_file() -> std::path::PathBuf {
    state_dir().join(".downman-trackers.txt")
}

pub(crate) fn load_trackers() {
    if let Ok(serialized) = std::fs::read_to_string(trackers_file()) {
        let list: Vec<String> = serialized
            .lines()
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty())
            .collect();
        if let Ok(mut current) = custom_trackers().lock() {
            *current = list;
        }
    }
}

async fn apply_trackers() {
    let mut all: Vec<String> = Vec::new();
    if let Ok(automatic) = auto_trackers().lock() {
        all.extend(automatic.iter().cloned());
    }
    if let Ok(custom) = custom_trackers().lock() {
        all.extend(custom.iter().cloned());
    }
    all.sort();
    all.dedup();
    if let Some(client) = ARIA2.get() {
        let _ = client
            .change_global_option(json!({ "bt-tracker": all.join(",") }))
            .await;
    }
}

#[tauri::command]
pub(crate) fn get_trackers() -> String {
    custom_trackers()
        .lock()
        .map(|current| current.join("\n"))
        .unwrap_or_default()
}

#[tauri::command]
pub(crate) async fn set_trackers(text: String) -> Result<(), String> {
    let list: Vec<String> = text
        .split(['\n', ','])
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    if let Ok(mut current) = custom_trackers().lock() {
        *current = list.clone();
    }
    let _ = std::fs::write(trackers_file(), list.join("\n"));
    apply_trackers().await;
    Ok(())
}

#[tauri::command]
pub(crate) async fn add_trackers(gid: String, text: String) -> Result<(), String> {
    let list: Vec<String> = text
        .split(['\n', ',', ' '])
        .map(|tracker| tracker.trim().to_string())
        .filter(|tracker| !tracker.is_empty())
        .collect();
    if list.is_empty() {
        return Ok(());
    }
    if let Ok(mut current) = custom_trackers().lock() {
        for tracker in &list {
            if !current.contains(tracker) {
                current.push(tracker.clone());
            }
        }
        let _ = std::fs::write(trackers_file(), current.join("\n"));
    }
    apply_trackers().await;
    if let Some(client) = ARIA2.get() {
        let _ = client
            .change_option(&gid, json!({ "bt-tracker": list.join(",") }))
            .await;
    }
    Ok(())
}

pub(crate) async fn fetch_and_apply_trackers() -> Result<usize, String> {
    let url = "https://raw.githubusercontent.com/ngosang/trackerslist/master/trackers_best.txt";
    let text = reqwest::get(url)
        .await
        .map_err(|error| error.to_string())?
        .text()
        .await
        .map_err(|error| error.to_string())?;
    let list: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let count = list.len();
    if count == 0 {
        return Err("empty tracker list".into());
    }
    if let Ok(mut automatic) = auto_trackers().lock() {
        *automatic = list.iter().map(|tracker| tracker.to_string()).collect();
    }
    apply_trackers().await;
    Ok(count)
}

#[tauri::command]
pub(crate) async fn update_trackers() -> Result<usize, String> {
    fetch_and_apply_trackers().await
}
