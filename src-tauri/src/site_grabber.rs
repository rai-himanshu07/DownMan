use crate::settings::state_dir;
use once_cell::sync::OnceCell;
use serde_json::{Value, json};
use std::sync::Mutex;

static GRABBED: OnceCell<Mutex<Value>> = OnceCell::new();
static GRAB_REQUEST: OnceCell<Mutex<Option<String>>> = OnceCell::new();

pub(crate) fn grabbed() -> &'static Mutex<Value> {
    GRABBED.get_or_init(|| Mutex::new(json!({})))
}

fn grabbed_file() -> std::path::PathBuf {
    state_dir().join(".downman-grabbed.json")
}

pub(crate) fn load_grabbed() {
    if let Ok(serialized) = std::fs::read_to_string(grabbed_file())
        && let Ok(value @ Value::Object(_)) = serde_json::from_str::<Value>(&serialized)
        && let Ok(mut current) = grabbed().lock()
    {
        *current = value;
    }
}

fn save_grabbed() {
    if let Ok(current) = grabbed().lock()
        && let Ok(serialized) = serde_json::to_string(&*current)
    {
        let _ = std::fs::write(grabbed_file(), serialized);
    }
}

pub(crate) fn mark_grabbed(url: &str) {
    if let Ok(mut current) = grabbed().lock()
        && let Value::Object(map) = &mut *current
    {
        map.insert(url.to_string(), json!(true));
    }
    save_grabbed();
}

pub(crate) fn grab_request() -> &'static Mutex<Option<String>> {
    GRAB_REQUEST.get_or_init(|| Mutex::new(None))
}

#[tauri::command]
pub(crate) fn clear_grab_request() {
    if let Ok(mut request) = grab_request().lock() {
        *request = None;
    }
}
