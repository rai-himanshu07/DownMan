use crate::{gate_queues, profiles::DownloadProfile, settings::state_dir};
use once_cell::sync::OnceCell;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
};

static QUEUES: OnceCell<Mutex<Value>> = OnceCell::new();
static QMEMBER: OnceCell<Mutex<Value>> = OnceCell::new();
static QHADACTIVE: OnceCell<Mutex<HashMap<String, bool>>> = OnceCell::new();

pub(crate) fn queues() -> &'static Mutex<Value> {
    QUEUES.get_or_init(|| Mutex::new(default_queues()))
}

pub(crate) fn default_queues() -> Value {
    json!([{ "id": "main", "name": "Main", "maxActive": 0, "speed": 0, "running": true, "schedule": null }])
}

fn queues_file() -> std::path::PathBuf {
    state_dir().join(".downman-queues.json")
}

pub(crate) fn load_queues() {
    if let Ok(serialized) = std::fs::read_to_string(queues_file())
        && let Ok(value @ Value::Array(_)) = serde_json::from_str::<Value>(&serialized)
        && let Ok(mut current) = queues().lock()
    {
        *current = value;
    }
}

pub(crate) fn save_queues() {
    if let Ok(current) = queues().lock()
        && let Ok(serialized) = serde_json::to_string_pretty(&*current)
    {
        let _ = std::fs::write(queues_file(), serialized);
    }
}

pub(crate) fn qmember() -> &'static Mutex<Value> {
    QMEMBER.get_or_init(|| Mutex::new(json!({})))
}

fn qmember_file() -> std::path::PathBuf {
    state_dir().join(".downman-queue-map.json")
}

pub(crate) fn load_qmember() {
    if let Ok(serialized) = std::fs::read_to_string(qmember_file())
        && let Ok(value @ Value::Object(_)) = serde_json::from_str::<Value>(&serialized)
        && let Ok(mut current) = qmember().lock()
    {
        *current = value;
    }
}

pub(crate) fn save_qmember() {
    if let Ok(current) = qmember().lock()
        && let Ok(serialized) = serde_json::to_string_pretty(&*current)
    {
        let _ = std::fs::write(qmember_file(), serialized);
    }
}

pub(crate) fn qhadactive() -> &'static Mutex<HashMap<String, bool>> {
    QHADACTIVE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn assign_profile_queue(url: &str, profile: &DownloadProfile) {
    if url.is_empty() {
        return;
    }
    let queue = queues()
        .lock()
        .ok()
        .map(|data| queue_ids(&data))
        .filter(|ids| ids.contains(&profile.queue_id))
        .map(|_| profile.queue_id.as_str())
        .unwrap_or("main");
    if let Ok(mut memberships) = qmember().lock()
        && let Value::Object(map) = &mut *memberships
    {
        map.insert(url.to_string(), json!(queue));
        drop(memberships);
        save_qmember();
    }
}

pub(crate) fn transfer_queue_url(old_url: &str, new_url: &str) {
    if old_url == new_url || old_url.is_empty() || new_url.is_empty() {
        return;
    }
    let mut changed = false;
    if let Ok(mut memberships) = qmember().lock()
        && let Value::Object(map) = &mut *memberships
        && let Some(queue) = map.remove(old_url)
    {
        map.insert(new_url.to_string(), queue);
        changed = true;
    }
    if changed {
        save_qmember();
    }
}

#[tauri::command]
pub(crate) fn get_queues() -> Value {
    queues()
        .lock()
        .map(|current| current.clone())
        .unwrap_or_else(|_| default_queues())
}

pub(crate) fn queue_ids(data: &Value) -> HashSet<String> {
    data.as_array()
        .into_iter()
        .flatten()
        .filter_map(|queue| queue.get("id").and_then(Value::as_str))
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(String::from)
        .collect()
}

pub(crate) fn normalize_queue_memberships(queue_data: &Value, memberships: &mut Value) -> bool {
    let known = queue_ids(queue_data);
    let Some(map) = memberships.as_object_mut() else {
        return false;
    };
    let mut changed = false;
    for queue in map.values_mut() {
        let valid = queue.as_str().map(|id| known.contains(id)).unwrap_or(false);
        if !valid {
            *queue = json!("main");
            changed = true;
        }
    }
    changed
}

#[tauri::command]
pub(crate) fn set_queues(data: Value) -> Result<(), String> {
    let Value::Array(_) = &data else {
        return Err("expected array".into());
    };
    let ids = queue_ids(&data);
    if !ids.contains("main") {
        return Err("the Main queue cannot be removed".into());
    }
    {
        let mut current = queues().lock().map_err(|_| "queue settings unavailable")?;
        *current = data.clone();
    }
    save_queues();
    let normalized = {
        let mut memberships = qmember()
            .lock()
            .map_err(|_| "queue assignments unavailable")?;
        normalize_queue_memberships(&data, &mut memberships)
    };
    if normalized {
        save_qmember();
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn assign_queue(url: String, queue: String) -> Result<(), String> {
    if url.is_empty() {
        return Err("no url".into());
    }
    let known = queues()
        .lock()
        .map(|data| queue_ids(&data))
        .map_err(|_| "queue settings unavailable")?;
    if !known.contains(&queue) {
        return Err("queue does not exist".into());
    }
    let mut memberships = qmember()
        .lock()
        .map_err(|_| "queue assignments unavailable")?;
    if let Value::Object(map) = &mut *memberships {
        map.insert(url, json!(queue));
    }
    drop(memberships);
    save_qmember();
    Ok(())
}

#[tauri::command]
pub(crate) async fn set_queue_running(id: String, running: bool) -> Result<(), String> {
    if let Ok(mut current) = queues().lock()
        && let Value::Array(items) = &mut *current
    {
        for item in items.iter_mut() {
            if item.get("id").and_then(Value::as_str) == Some(id.as_str()) {
                item["running"] = json!(running);
            }
        }
    }
    save_queues();
    gate_queues().await;
    Ok(())
}
