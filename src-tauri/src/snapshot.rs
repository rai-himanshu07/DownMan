use crate::{aria2::Snapshot, download_meta::DlMeta, task_utils::url_of_task};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub(crate) struct SnapshotInputs {
    pub(crate) active: Value,
    pub(crate) waiting: Value,
    pub(crate) stopped: Value,
    pub(crate) stat: Value,
    pub(crate) site: Value,
    pub(crate) pending: Value,
    pub(crate) history: Value,
    pub(crate) queues: Value,
    pub(crate) queue_map: Value,
    pub(crate) grabbed: Value,
    pub(crate) grab_request: Value,
    pub(crate) metadata: HashMap<String, DlMeta>,
    pub(crate) redownload_targets: HashMap<String, (String, String)>,
    pub(crate) retries: HashMap<String, u32>,
}

fn enrich_torrent_history(history: &mut Value, live: &[&Value]) {
    let mut by_hash = HashMap::new();
    for group in live {
        if let Some(tasks) = group.as_array() {
            for task in tasks {
                if task.get("bittorrent").is_none() {
                    continue;
                }
                let file_count = task
                    .get("files")
                    .and_then(Value::as_array)
                    .map(Vec::len)
                    .unwrap_or(0);
                if file_count <= 1 {
                    continue;
                }
                if let Some(hash) = task.get("infoHash").and_then(Value::as_str)
                    && let Some(files) = task.get("files").cloned()
                {
                    by_hash.entry(hash.to_string()).or_insert(files);
                }
            }
        }
    }
    if let Some(records) = history.as_array_mut() {
        for record in records {
            if record.get("bittorrent").is_none() {
                continue;
            }
            let current_count = record
                .get("files")
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0);
            if current_count > 1 {
                continue;
            }
            if let Some(hash) = record
                .get("infoHash")
                .and_then(Value::as_str)
                .map(String::from)
                && let Some(files) = by_hash.get(&hash)
            {
                record["files"] = files.clone();
            }
        }
    }
}

fn mark_missing(tasks: &mut Value) {
    if let Some(tasks) = tasks.as_array_mut() {
        for task in tasks {
            if task.get("status").and_then(Value::as_str) != Some("complete") {
                continue;
            }
            let path = task
                .get("files")
                .and_then(Value::as_array)
                .and_then(|files| files.first())
                .and_then(|file| file.get("path"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if path.len() > 1
                && std::path::Path::new(path).is_absolute()
                && !std::path::Path::new(path).exists()
            {
                task["dmMissing"] = json!(true);
            }
        }
    }
}

fn overlay_redownloads(tasks: &mut Value, targets: &HashMap<String, (String, String)>) {
    if let Some(tasks) = tasks.as_array_mut() {
        for task in tasks {
            let Some(gid) = task.get("gid").and_then(Value::as_str).map(String::from) else {
                continue;
            };
            if let Some((final_path, _)) = targets.get(&gid)
                && let Some(file) = task
                    .get_mut("files")
                    .and_then(Value::as_array_mut)
                    .and_then(|files| files.get_mut(0))
            {
                file["path"] = json!(final_path);
            }
        }
    }
}

pub(crate) fn collapse_retry_predecessors(stopped: &mut Value, live: &[&Value]) -> Vec<String> {
    let mut successor_urls: HashSet<String> = live
        .iter()
        .filter_map(|group| group.as_array())
        .flatten()
        .map(url_of_task)
        .filter(|url| !url.is_empty())
        .collect();
    let Some(tasks) = stopped.as_array_mut() else {
        return Vec::new();
    };
    successor_urls.extend(
        tasks
            .iter()
            .filter(|task| task.get("status").and_then(Value::as_str) != Some("error"))
            .map(url_of_task)
            .filter(|url| !url.is_empty()),
    );
    let mut seen_failed_urls = HashSet::new();
    let mut removed = Vec::new();
    tasks.retain(|task| {
        if task.get("status").and_then(Value::as_str) != Some("error") {
            return true;
        }
        let url = url_of_task(task);
        let keep =
            !url.is_empty() && !successor_urls.contains(&url) && seen_failed_urls.insert(url);
        if !keep && let Some(gid) = task.get("gid").and_then(Value::as_str) {
            removed.push(gid.to_string());
        }
        keep
    });
    removed
}

fn inject_metadata(tasks: &mut Value, metadata: &HashMap<String, DlMeta>) {
    if let Some(tasks) = tasks.as_array_mut() {
        for task in tasks {
            if let Some(gid) = task.get("gid").and_then(Value::as_str).map(String::from)
                && let Some(entry) = metadata.get(&gid)
            {
                task["dmChecksum"] = json!(entry.checksum);
                task["dmVerify"] = json!(entry.verify);
                task["dmOnComplete"] = json!(entry.oncomplete_action);
                task["dmProfileId"] = json!(entry.profile_id);
                if let Some(profile) = &entry.profile_snapshot {
                    task["dmProfile"] = json!(profile);
                }
                task["dmSchedule"] = json!(entry.schedule);
                task["dmNetworkOverride"] = json!(entry.network_override);
                if entry.added_at > 0 {
                    task["addedAt"] = json!(entry.added_at);
                }
            }
        }
    }
}

fn inject_retries(tasks: &mut Value, retries: &HashMap<String, u32>) {
    if let Some(tasks) = tasks.as_array_mut() {
        for task in tasks {
            let url = url_of_task(task);
            if let Some(attempts) = retries.get(&url).filter(|attempts| **attempts <= 3) {
                task["dmRetry"] = json!(attempts);
            }
        }
    }
}

pub(crate) fn build_snapshot(inputs: SnapshotInputs) -> Snapshot {
    let SnapshotInputs {
        mut active,
        mut waiting,
        mut stopped,
        stat,
        mut site,
        pending,
        mut history,
        queues,
        queue_map,
        grabbed,
        grab_request,
        metadata,
        redownload_targets,
        retries,
    } = inputs;
    enrich_torrent_history(&mut history, &[&active, &waiting, &stopped]);
    inject_metadata(&mut active, &metadata);
    inject_metadata(&mut waiting, &metadata);
    inject_metadata(&mut stopped, &metadata);
    inject_metadata(&mut history, &metadata);
    overlay_redownloads(&mut active, &redownload_targets);
    overlay_redownloads(&mut waiting, &redownload_targets);
    if !retries.is_empty() {
        inject_retries(&mut active, &retries);
        inject_retries(&mut waiting, &retries);
        inject_retries(&mut stopped, &retries);
    }
    mark_missing(&mut stopped);
    mark_missing(&mut site);
    mark_missing(&mut history);
    Snapshot {
        active,
        waiting,
        stopped,
        stat,
        site,
        pending,
        history,
        queues,
        queue_map,
        grabbed,
        grab_request,
    }
}
