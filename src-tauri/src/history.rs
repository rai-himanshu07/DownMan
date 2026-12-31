use crate::{
    download_categories::category_of,
    settings::state_dir,
    task_utils::{is_superseded, task_name, url_of_task},
};
use once_cell::sync::OnceCell;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    io::Write,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

static HISTORY: OnceCell<Mutex<Vec<Value>>> = OnceCell::new();
static LIFETIME_STATS: OnceCell<Mutex<LifetimeStatsState>> = OnceCell::new();
static HISTORY_LIMIT: AtomicUsize = AtomicUsize::new(500);

pub(crate) fn history() -> &'static Mutex<Vec<Value>> {
    HISTORY.get_or_init(|| Mutex::new(Vec::new()))
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct StatBucket {
    pub(crate) count: u64,
    pub(crate) bytes: u64,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct LifetimeStatsState {
    pub(crate) completed_count: u64,
    pub(crate) completed_bytes: u64,
    pub(crate) by_category: HashMap<String, StatBucket>,
    pub(crate) by_day: HashMap<String, StatBucket>,
    pub(crate) seen: HashSet<String>,
}

fn lifetime_stats_state() -> &'static Mutex<LifetimeStatsState> {
    LIFETIME_STATS.get_or_init(|| Mutex::new(LifetimeStatsState::default()))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn lifetime_stats_file() -> std::path::PathBuf {
    state_dir().join(".downman-lifetime-stats.json")
}

fn save_lifetime_stats() {
    std::fs::create_dir_all(state_dir()).ok();
    if let Ok(stats) = lifetime_stats_state().lock()
        && let Ok(serialized) = serde_json::to_string(&*stats)
    {
        let _ = std::fs::write(lifetime_stats_file(), serialized);
    }
}

pub(crate) fn record_lifetime_entry(
    stats: &mut LifetimeStatsState,
    gid: &str,
    bytes: u64,
    category: &str,
    completed_at_ms: u64,
) -> bool {
    if gid.is_empty() || !stats.seen.insert(gid.to_string()) {
        return false;
    }
    stats.completed_count = stats.completed_count.saturating_add(1);
    stats.completed_bytes = stats.completed_bytes.saturating_add(bytes);
    let category_bucket = stats.by_category.entry(category.to_string()).or_default();
    category_bucket.count = category_bucket.count.saturating_add(1);
    category_bucket.bytes = category_bucket.bytes.saturating_add(bytes);
    let day = (completed_at_ms / 86_400_000).to_string();
    let day_bucket = stats.by_day.entry(day).or_default();
    day_bucket.count = day_bucket.count.saturating_add(1);
    day_bucket.bytes = day_bucket.bytes.saturating_add(bytes);
    true
}

fn completion_category(record: &Value) -> String {
    if record.get("dmKind").and_then(Value::as_str) == Some("site") {
        return "Video".to_string();
    }
    if record.get("bittorrent").is_some() {
        return "Torrents".to_string();
    }
    category_of(&task_name(record)).0
}

fn record_lifetime_completion(record: &Value) {
    let gid = record.get("gid").and_then(Value::as_str).unwrap_or("");
    let bytes = record
        .get("totalLength")
        .and_then(Value::as_str)
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    let completed_at = record
        .get("completedAt")
        .and_then(Value::as_u64)
        .unwrap_or_else(now_ms);
    let category = completion_category(record);
    let changed = lifetime_stats_state()
        .lock()
        .map(|mut stats| record_lifetime_entry(&mut stats, gid, bytes, &category, completed_at))
        .unwrap_or(false);
    if changed {
        save_lifetime_stats();
    }
}

pub(crate) fn load_lifetime_stats() {
    if let Ok(serialized) = std::fs::read_to_string(lifetime_stats_file())
        && let Ok(saved) = serde_json::from_str::<LifetimeStatsState>(&serialized)
    {
        if let Ok(mut stats) = lifetime_stats_state().lock() {
            *stats = saved;
        }
        return;
    }
    let existing = history()
        .lock()
        .map(|records| records.clone())
        .unwrap_or_default();
    let mut seeded = LifetimeStatsState::default();
    for record in &existing {
        let gid = record.get("gid").and_then(Value::as_str).unwrap_or("");
        let bytes = record
            .get("totalLength")
            .and_then(Value::as_str)
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);
        let completed_at = record
            .get("completedAt")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let category = completion_category(record);
        record_lifetime_entry(&mut seeded, gid, bytes, &category, completed_at);
    }
    if let Ok(mut stats) = lifetime_stats_state().lock() {
        *stats = seeded;
    }
    save_lifetime_stats();
}

pub(crate) fn lifetime_stats_value(stats: &LifetimeStatsState, now_ms_value: u64) -> Value {
    let current_day = now_ms_value / 86_400_000;
    let first_day = current_day.saturating_sub(6);
    let mut last7 = StatBucket::default();
    for (day, bucket) in &stats.by_day {
        if day
            .parse::<u64>()
            .map(|day| day >= first_day && day <= current_day)
            .unwrap_or(false)
        {
            last7.count = last7.count.saturating_add(bucket.count);
            last7.bytes = last7.bytes.saturating_add(bucket.bytes);
        }
    }
    let mut categories: Vec<Value> = stats
        .by_category
        .iter()
        .map(|(category, bucket)| {
            json!({
                "category": category,
                "count": bucket.count,
                "bytes": bucket.bytes,
            })
        })
        .collect();
    categories.sort_by(|left, right| {
        right
            .get("bytes")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            .cmp(&left.get("bytes").and_then(Value::as_u64).unwrap_or(0))
    });
    json!({
        "completedCount": stats.completed_count,
        "completedBytes": stats.completed_bytes,
        "last7Count": last7.count,
        "last7Bytes": last7.bytes,
        "byCategory": categories,
    })
}

pub(crate) fn collect_completed_gids(records: &[Value], output: &mut HashSet<String>) {
    for record in records {
        if record.get("status").and_then(Value::as_str) == Some("complete")
            && let Some(gid) = record
                .get("gid")
                .and_then(Value::as_str)
                .filter(|gid| !gid.is_empty())
        {
            output.insert(gid.to_string());
        }
    }
}

#[tauri::command]
pub(crate) fn lifetime_stats() -> Value {
    lifetime_stats_state()
        .lock()
        .map(|stats| lifetime_stats_value(&stats, now_ms()))
        .unwrap_or_else(|_| lifetime_stats_value(&LifetimeStatsState::default(), now_ms()))
}

pub(crate) fn reset_lifetime_stats_state(known_completed: HashSet<String>) -> Value {
    if let Ok(mut stats) = lifetime_stats_state().lock() {
        stats.completed_count = 0;
        stats.completed_bytes = 0;
        stats.by_category.clear();
        stats.by_day.clear();
        stats.seen.extend(known_completed);
    }
    save_lifetime_stats();
    lifetime_stats()
}

fn history_file() -> std::path::PathBuf {
    state_dir().join(".downman-history.json")
}

pub(crate) fn save_history() {
    if let Ok(records) = history().lock()
        && let Ok(serialized) = serde_json::to_string(&*records)
        && let Err(error) = write_atomic(&history_file(), serialized.as_bytes())
    {
        eprintln!("DownMan history: {error}");
    }
}

/// Replace `path` in one step, so a crash or full disk cannot leave half a file.
fn write_atomic(path: &std::path::Path, contents: &[u8]) -> std::io::Result<()> {
    let temporary = path.with_extension("json.tmp");
    let written = std::fs::File::create(&temporary)
        .and_then(|mut file| file.write_all(contents).and_then(|()| file.sync_all()))
        .and_then(|()| std::fs::rename(&temporary, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

pub(crate) fn load_history() {
    if let Ok(serialized) = std::fs::read_to_string(history_file())
        && let Ok(Value::Array(mut records)) = serde_json::from_str::<Value>(&serialized)
    {
        let before = records.len();
        records.retain(|task| !is_superseded(task));
        let changed = records.len() != before;
        if let Ok(mut history) = history().lock() {
            *history = records;
        }
        if changed {
            save_history();
        }
    }
}

pub(crate) fn record_history(mut record: Value, added_at: Option<u64>) {
    if record.get("addedAt").and_then(Value::as_u64).unwrap_or(0) == 0
        && let Some(added_at) = added_at.filter(|value| *value > 0)
    {
        record["addedAt"] = json!(added_at);
    }
    record_lifetime_completion(&record);
    if let Ok(mut records) = history().lock() {
        let gid = record
            .get("gid")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if !gid.is_empty()
            && !records
                .iter()
                .any(|existing| existing.get("gid").and_then(Value::as_str) == Some(&gid))
        {
            records.insert(0, record);
            let limit = HISTORY_LIMIT.load(Ordering::Relaxed);
            if limit > 0 && records.len() > limit {
                records.truncate(limit);
            }
        }
    }
    save_history();
}

pub(crate) fn update_history<F: FnOnce(&mut Value)>(gid: &str, update: F) {
    if let Ok(mut records) = history().lock()
        && let Some(record) = records
            .iter_mut()
            .find(|record| record.get("gid").and_then(Value::as_str) == Some(gid))
    {
        update(record);
    }
    save_history();
}

pub(crate) fn remove_from_history(gid: &str) -> Option<String> {
    let mut path = None;
    if let Ok(mut records) = history().lock()
        && let Some(position) = records
            .iter()
            .position(|record| record.get("gid").and_then(Value::as_str) == Some(gid))
    {
        path = records[position]
            .get("files")
            .and_then(|files| files.get(0))
            .and_then(|file| file.get("path"))
            .and_then(Value::as_str)
            .map(String::from);
        records.remove(position);
    }
    save_history();
    path
}

pub(crate) fn take_history_value(gid: &str) -> Option<Value> {
    let mut output = None;
    if let Ok(mut records) = history().lock()
        && let Some(position) = records
            .iter()
            .position(|record| record.get("gid").and_then(Value::as_str) == Some(gid))
    {
        output = Some(records.remove(position));
    }
    save_history();
    output
}

pub(crate) fn history_path(gid: &str) -> Option<String> {
    history().lock().ok().and_then(|records| {
        records
            .iter()
            .find(|record| record.get("gid").and_then(Value::as_str) == Some(gid))
            .and_then(|record| {
                record
                    .get("files")
                    .and_then(|files| files.get(0))
                    .and_then(|file| file.get("path"))
                    .and_then(Value::as_str)
                    .map(String::from)
            })
    })
}

fn history_limit_file() -> std::path::PathBuf {
    state_dir().join(".downman-histlimit")
}

pub(crate) fn load_history_limit() {
    if let Ok(serialized) = std::fs::read_to_string(history_limit_file())
        && let Ok(limit) = serialized.trim().parse::<usize>()
    {
        HISTORY_LIMIT.store(limit, Ordering::Relaxed);
    }
}

#[tauri::command]
pub(crate) fn set_history_limit(limit: usize) -> Result<(), String> {
    HISTORY_LIMIT.store(limit, Ordering::Relaxed);
    let _ = std::fs::write(history_limit_file(), limit.to_string());
    if limit > 0
        && let Ok(mut records) = history().lock()
        && records.len() > limit
    {
        records.truncate(limit);
    }
    save_history();
    Ok(())
}

fn csv_field(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

#[tauri::command]
pub(crate) fn export_history(path: String, format: String) -> Result<(), String> {
    let records = history()
        .lock()
        .map(|records| records.clone())
        .unwrap_or_default();
    let content = if format == "csv" {
        let mut output = String::from("name,status,size_bytes,completed_at_ms,url\n");
        for task in &records {
            let name = task_name(task);
            let status = task.get("status").and_then(Value::as_str).unwrap_or("");
            let size = task
                .get("totalLength")
                .and_then(Value::as_str)
                .unwrap_or("0");
            let completed_at = task
                .get("completedAt")
                .and_then(Value::as_u64)
                .map(|value| value.to_string())
                .unwrap_or_default();
            let url = url_of_task(task);
            output.push_str(&format!(
                "{},{},{},{},{}\n",
                csv_field(&name),
                csv_field(status),
                csv_field(size),
                csv_field(&completed_at),
                csv_field(&url)
            ));
        }
        output
    } else {
        serde_json::to_string_pretty(&Value::Array(records)).map_err(|error| error.to_string())?
    };
    std::fs::write(path, content).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_the_file_and_leaves_no_temporary() {
        let directory = std::env::temp_dir().join(format!("downman-atomic-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let file = directory.join("history.json");
        std::fs::write(&file, "old").unwrap();

        write_atomic(&file, b"new").unwrap();

        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 1);
        assert!(write_atomic(&directory.join("missing/history.json"), b"x").is_err());
        std::fs::remove_dir_all(directory).unwrap();
    }
}
