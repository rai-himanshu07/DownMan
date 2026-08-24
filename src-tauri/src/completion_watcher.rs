use crate::{
    aria2::ARIA2,
    download_files::no_organize,
    download_meta::mark_download_added,
    file_naming::{organize_path, unreserve},
    redownload,
    runtime_monitor::monitor_global_stat,
    site_jobs::site_jobs,
    task_utils::{is_superseded, task_name, url_of_task},
};
use once_cell::sync::OnceCell;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

static SHUTDOWN_WHEN_DONE: AtomicBool = AtomicBool::new(false);
static RETRIES: OnceCell<Mutex<HashMap<String, u32>>> = OnceCell::new();
static TORRENT_METADATA: OnceCell<Mutex<HashMap<String, String>>> = OnceCell::new();

#[derive(Clone, Copy)]
pub(crate) struct WatcherRuntime {
    organize_enabled: fn() -> bool,
    record_history: fn(Value),
    notify: fn(&str, &str),
    postprocess_download: fn(&str, &str, &str),
    retry_media_transport: fn(&str, &Value, &str) -> bool,
    transfer_job_metadata: fn(&str, &str),
    gate_queues: fn(),
    ask_before_torrents: fn() -> bool,
    queue_torrent_for_review: fn(String),
}

impl WatcherRuntime {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        organize_enabled: fn() -> bool,
        record_history: fn(Value),
        notify: fn(&str, &str),
        postprocess_download: fn(&str, &str, &str),
        retry_media_transport: fn(&str, &Value, &str) -> bool,
        transfer_job_metadata: fn(&str, &str),
        gate_queues: fn(),
        ask_before_torrents: fn() -> bool,
        queue_torrent_for_review: fn(String),
    ) -> Self {
        Self {
            organize_enabled,
            record_history,
            notify,
            postprocess_download,
            retry_media_transport,
            transfer_job_metadata,
            gate_queues,
            ask_before_torrents,
            queue_torrent_for_review,
        }
    }
}

fn retries() -> &'static Mutex<HashMap<String, u32>> {
    RETRIES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn torrent_metadata() -> &'static Mutex<HashMap<String, String>> {
    TORRENT_METADATA.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

pub(crate) fn set_shutdown_when_done(enable: bool) {
    SHUTDOWN_WHEN_DONE.store(enable, Ordering::Relaxed);
}

pub(crate) fn retry_snapshot() -> HashMap<String, u32> {
    retries()
        .lock()
        .map(|attempts| attempts.clone())
        .unwrap_or_default()
}

pub(crate) fn clear_retry(url: &str) {
    if let Ok(mut attempts) = retries().lock() {
        attempts.remove(url);
    }
}

pub(crate) fn track_torrent_metadata(gid: String, path: String) {
    if let Ok(mut metadata) = torrent_metadata().lock() {
        metadata.insert(gid, path);
    }
}

pub(crate) fn start_watcher(runtime: WatcherRuntime) {
    std::thread::spawn(move || {
        let mut seen = HashSet::new();
        let mut retried = HashSet::new();
        let mut primed = false;
        let mut had_active = false;
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let mut active_count = 0u64;
            // Set when a download completes in THIS tick, so a download that starts and
            // finishes entirely between two 2s polls (active_count never observed > 0)
            // still triggers shutdown-when-done below, instead of only relying on the
            // had_active transition.
            let mut finished_now = false;

            if let Some(client) = ARIA2.get() {
                if let Some(stat) = monitor_global_stat(client) {
                    let number = |key: &str| {
                        stat.get(key)
                            .and_then(Value::as_str)
                            .and_then(|value| value.parse::<u64>().ok())
                            .unwrap_or(0)
                    };
                    active_count += number("numActive") + number("numWaiting");
                }
                if let Ok(stopped) = tauri::async_runtime::block_on(client.tell_stopped())
                    && let Some(tasks) = stopped.as_array()
                {
                    for task in tasks {
                        if task.get("status").and_then(Value::as_str) != Some("complete") {
                            continue;
                        }
                        let gid = task
                            .get("gid")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        if gid.is_empty() || seen.contains(&gid) {
                            continue;
                        }
                        seen.insert(gid.clone());
                        let name = task_name(task);
                        clear_retry(&url_of_task(task));
                        if is_superseded(task) {
                            // A magnet's metadata download completing spawns the REAL
                            // torrent via followedBy — if "ask before downloading" is
                            // on, pause that new gid right here and queue it for the
                            // user to review (file selection, duplicate check), the
                            // same intent as the HTTP/.torrent-file confirm flow.
                            if (runtime.ask_before_torrents)()
                                && let Some(real_gid) = task
                                    .get("followedBy")
                                    .and_then(Value::as_array)
                                    .and_then(|list| list.first())
                                    .and_then(Value::as_str)
                                    .filter(|gid| !gid.is_empty())
                            {
                                (runtime.queue_torrent_for_review)(real_gid.to_string());
                            }
                            continue;
                        }
                        if let Some((final_path, extension)) = redownload::take_target(&gid) {
                            let temporary_path = task
                                .get("files")
                                .and_then(|files| files.get(0))
                                .and_then(|file| file.get("path"))
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            redownload::finish_redownload(
                                &temporary_path,
                                &final_path,
                                &extension,
                                runtime.notify,
                            );
                            let _ = tauri::async_runtime::block_on(client.remove(&gid));
                            continue;
                        }
                        let mut path = task
                            .get("files")
                            .and_then(|files| files.get(0))
                            .and_then(|file| file.get("path"))
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let is_torrent = task.get("bittorrent").is_some();
                        let skip_organization = no_organize()
                            .lock()
                            .map(|items| items.contains(&gid))
                            .unwrap_or(false);
                        if (runtime.organize_enabled)()
                            && !is_torrent
                            && !skip_organization
                            && !path.is_empty()
                        {
                            path = organize_path(&path);
                        }
                        let mut record = task.clone();
                        record["status"] = json!("complete");
                        record["completedAt"] = json!(now_ms() as u64);
                        if !is_torrent {
                            let uris = task
                                .get("files")
                                .and_then(|files| files.get(0))
                                .and_then(|file| file.get("uris"))
                                .cloned()
                                .unwrap_or(json!([]));
                            let length = task.get("totalLength").cloned().unwrap_or(json!("0"));
                            record["files"] =
                                json!([{ "path": path, "length": length, "uris": uris }]);
                        }
                        (runtime.record_history)(record);
                        unreserve(&path);
                        if let Some(metadata) = torrent_metadata()
                            .lock()
                            .ok()
                            .and_then(|mut metadata| metadata.remove(&gid))
                        {
                            let _ = std::fs::remove_file(metadata);
                        }
                        if primed {
                            (runtime.postprocess_download)(&gid, &path, &name);
                            finished_now = true;
                        }
                    }

                    for task in tasks {
                        if task.get("status").and_then(Value::as_str) != Some("error") {
                            continue;
                        }
                        let gid = task
                            .get("gid")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        if gid.is_empty() || retried.contains(&gid) {
                            continue;
                        }
                        retried.insert(gid.clone());
                        if !primed {
                            continue;
                        }
                        let error_code = task
                            .get("errorCode")
                            .and_then(Value::as_str)
                            .and_then(|value| value.parse::<u32>().ok())
                            .unwrap_or(0);
                        // BitTorrent tasks never carry an http `uris` entry (the check
                        // below excludes them entirely), so a magnet that errors has no
                        // row/button for the user to retry from — it just sits in "error"
                        // status, which reads as "vanished". errorCode=13 specifically
                        // ("file exists, but a control file does not exist") happens when
                        // the destination already holds a complete prior download with no
                        // resumable control file; heal it the same way a manual retry
                        // would: rebuild the magnet (info hash + original trackers, since
                        // hash-only forces DHT-only peer discovery), clear the conflicting
                        // leftover using aria2's own reported file path (not the raw
                        // torrent metadata name, which may not match the sanitized
                        // filesystem name), and re-add.
                        if task.get("bittorrent").is_some() {
                            if error_code == 13
                                && let Some(hash) = task
                                    .get("infoHash")
                                    .and_then(Value::as_str)
                                    .filter(|hash| !hash.is_empty())
                            {
                                let attempt = {
                                    let mut attempts = retries()
                                        .lock()
                                        .unwrap_or_else(|error| error.into_inner());
                                    let attempt =
                                        attempts.entry(format!("bt:{hash}")).or_insert(0);
                                    *attempt += 1;
                                    *attempt
                                };
                                if attempt <= 3 {
                                    let trackers: Vec<String> = task
                                        .get("bittorrent")
                                        .and_then(|bittorrent| bittorrent.get("announceList"))
                                        .and_then(Value::as_array)
                                        .into_iter()
                                        .flatten()
                                        .filter_map(Value::as_array)
                                        .flatten()
                                        .filter_map(Value::as_str)
                                        .map(String::from)
                                        .collect();
                                    let mut magnet = format!("magnet:?xt=urn:btih:{hash}");
                                    for tracker in &trackers {
                                        magnet.push_str("&tr=");
                                        magnet
                                            .push_str(&crate::percent_encode_component(tracker));
                                    }
                                    let dir = task
                                        .get("dir")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_string();
                                    let leftover = task
                                        .get("files")
                                        .and_then(Value::as_array)
                                        .and_then(|files| files.first())
                                        .and_then(|file| file.get("path"))
                                        .and_then(Value::as_str)
                                        .map(std::path::Path::new)
                                        .and_then(|path| path.strip_prefix(&dir).ok())
                                        .and_then(|relative| relative.components().next())
                                        .map(|component| {
                                            std::path::Path::new(&dir).join(component.as_os_str())
                                        });
                                    if let Some(leftover) = leftover {
                                        if leftover.is_dir() {
                                            std::fs::remove_dir_all(&leftover).ok();
                                        } else if leftover.is_file() {
                                            std::fs::remove_file(&leftover).ok();
                                        }
                                    }
                                    let old_gid = gid.clone();
                                    let transfer_job_metadata = runtime.transfer_job_metadata;
                                    std::thread::spawn(move || {
                                        let Some(client) = ARIA2.get() else {
                                            return;
                                        };
                                        let mut options = serde_json::Map::new();
                                        if !dir.is_empty() {
                                            options.insert("dir".into(), json!(dir));
                                        }
                                        options.insert("allow-overwrite".into(), json!("true"));
                                        if let Ok(new_gid) = tauri::async_runtime::block_on(
                                            client.add_uri(vec![magnet], Value::Object(options)),
                                        ) {
                                            mark_download_added(&new_gid);
                                            transfer_job_metadata(&old_gid, &new_gid);
                                            let _ = tauri::async_runtime::block_on(
                                                client.remove(&old_gid),
                                            );
                                        }
                                    });
                                }
                            }
                            continue;
                        }
                        if !matches!(error_code, 1 | 2 | 5 | 6 | 19 | 22 | 23) {
                            continue;
                        }
                        let url = url_of_task(task);
                        if !url.starts_with("http") {
                            continue;
                        }
                        if (runtime.retry_media_transport)(&gid, task, &url) {
                            clear_retry(&url);
                            continue;
                        }
                        let attempt = {
                            let mut attempts =
                                retries().lock().unwrap_or_else(|error| error.into_inner());
                            let attempt = attempts.entry(url.clone()).or_insert(0);
                            *attempt += 1;
                            *attempt
                        };
                        if attempt > 3 {
                            continue;
                        }
                        let directory = task
                            .get("dir")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let output = task
                            .get("files")
                            .and_then(|files| files.get(0))
                            .and_then(|file| file.get("path"))
                            .and_then(Value::as_str)
                            .and_then(|path| {
                                path.strip_prefix(&format!("{directory}/"))
                                    .map(String::from)
                            })
                            .filter(|path| !path.is_empty() && !path.contains('/'));
                        let old_gid = gid.clone();
                        let transfer_job_metadata = runtime.transfer_job_metadata;
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_secs(5u64 << (attempt - 1).min(3)));
                            let Some(client) = ARIA2.get() else {
                                return;
                            };
                            let mut options = serde_json::Map::new();
                            if !directory.is_empty() {
                                options.insert("dir".into(), json!(directory));
                            }
                            if let Some(output) = output {
                                options.insert("out".into(), json!(output));
                            }
                            if let Ok(new_gid) = tauri::async_runtime::block_on(
                                client.add_uri(vec![url], Value::Object(options)),
                            ) {
                                mark_download_added(&new_gid);
                                transfer_job_metadata(&old_gid, &new_gid);
                                let _ = tauri::async_runtime::block_on(client.remove(&old_gid));
                            }
                        });
                    }
                }
            }

            let mut completed_site_jobs = Vec::new();
            if let Ok(jobs) = site_jobs().lock() {
                for job in jobs.iter() {
                    let status = job.get("status").and_then(Value::as_str).unwrap_or("");
                    if status == "active" || status == "paused" {
                        active_count += 1;
                    }
                    if status != "complete" {
                        continue;
                    }
                    let gid = job
                        .get("gid")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if gid.is_empty() || seen.contains(&gid) {
                        continue;
                    }
                    seen.insert(gid);
                    completed_site_jobs.push(job.clone());
                }
            }
            for job in &completed_site_jobs {
                let path = job
                    .get("files")
                    .and_then(|files| files.get(0))
                    .and_then(|file| file.get("path"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let mut record = job.clone();
                record["completedAt"] = json!(now_ms() as u64);
                (runtime.record_history)(record);
                if primed {
                    let name = std::path::Path::new(&path)
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("video")
                        .to_string();
                    (runtime.notify)("✓ Download complete", &name);
                    finished_now = true;
                }
            }
            if !completed_site_jobs.is_empty() {
                let gids: HashSet<String> = completed_site_jobs
                    .iter()
                    .filter_map(|job| job.get("gid").and_then(Value::as_str).map(String::from))
                    .collect();
                if let Ok(mut jobs) = site_jobs().lock() {
                    jobs.retain(|job| {
                        !gids.contains(job.get("gid").and_then(Value::as_str).unwrap_or(""))
                    });
                }
            }
            primed = true;

            (runtime.gate_queues)();

            if SHUTDOWN_WHEN_DONE.load(Ordering::Relaxed) {
                if active_count > 0 {
                    had_active = true;
                } else if had_active || finished_now {
                    (runtime.notify)("Shutting down", "All downloads finished — powering off.");
                    std::thread::sleep(Duration::from_secs(3));
                    crate::power::power_off();
                    had_active = false;
                }
            } else {
                had_active = false;
            }
        }
    });
}
