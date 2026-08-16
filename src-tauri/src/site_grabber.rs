use crate::{
    aria2::ARIA2,
    download_categories::category_of,
    download_files::no_organize,
    download_meta::mark_download_added,
    file_naming::unique_out,
    settings::{download_dir, state_dir},
    task_utils::{task_name, url_of_task},
    url_utils::{host_of, percent_decode, url_filename},
};
use once_cell::sync::{Lazy, OnceCell};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

static GRABBED: OnceCell<Mutex<Value>> = OnceCell::new();
static GRAB_REQUEST: OnceCell<Mutex<Option<Value>>> = OnceCell::new();
static GRABS: OnceCell<Mutex<HashMap<String, GrabState>>> = OnceCell::new();
static GRAB_SESSIONS: OnceCell<Mutex<Vec<GrabSession>>> = OnceCell::new();
static DISMISSED_RECOVERED: OnceCell<Mutex<HashSet<String>>> = OnceCell::new();
static DISK_SCAN: OnceCell<Mutex<Option<DiskScanCache>>> = OnceCell::new();
const DISK_SCAN_TTL_MS: u128 = 15_000;
const DEFAULT_GRAB_USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) DownMan-SiteGrabber";

struct GrabState {
    status: String,
    error: String,
    failed_pages: u64,
    pages: u64,
    files: Vec<Value>,
    seen: HashSet<String>,
    cancel: Arc<AtomicBool>,
    project: Value,
}

static ANCHOR_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?is)<a\b[^>]*?href\s*=\s*["']([^"']+)["'][^>]*?>(.*?)</a>"#).unwrap()
});
static HREF_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?i)href\s*=\s*["']([^"']+)["']"#).unwrap());
static SRC_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?i)(?:src|data-src|data-original|poster)\s*=\s*["']([^"']+)["']"#).unwrap()
});
static SRCSET_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?i)srcset\s*=\s*["']([^"']+)["']"#).unwrap());
static JSURL_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?i)["'](https?://[^"'\s]+\.[a-z0-9]{2,6}(?:\?[^"'\s]*)?)["']"#).unwrap()
});

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

fn grabs() -> &'static Mutex<HashMap<String, GrabState>> {
    GRABS.get_or_init(|| Mutex::new(HashMap::new()))
}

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

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GrabChild {
    #[serde(default)]
    gid: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    rel_path: String,
    #[serde(default)]
    name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GrabSession {
    id: String,
    #[serde(default)]
    start_url: String,
    #[serde(default)]
    host: String,
    #[serde(default)]
    layout: String,
    #[serde(default)]
    folder: String,
    #[serde(default)]
    created_at: u64,
    #[serde(default)]
    recovered: bool,
    #[serde(default)]
    children: Vec<GrabChild>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GrabSessionStore {
    #[serde(default)]
    sessions: Vec<GrabSession>,
    #[serde(default)]
    dismissed_recovered: Vec<String>,
}

fn grab_sessions() -> &'static Mutex<Vec<GrabSession>> {
    GRAB_SESSIONS.get_or_init(|| Mutex::new(Vec::new()))
}

fn dismissed_recovered() -> &'static Mutex<HashSet<String>> {
    DISMISSED_RECOVERED.get_or_init(|| Mutex::new(HashSet::new()))
}

fn grab_sessions_file() -> PathBuf {
    state_dir().join(".downman-grab-sessions.json")
}

fn sitegrab_root() -> PathBuf {
    download_dir().join("SiteGrab")
}

fn relative_under_root(root: &Path, path: &Path) -> Option<(String, String)> {
    let relative = path.strip_prefix(root).ok()?;
    let mut components = relative.components();
    let host = components.next()?.as_os_str().to_str()?.to_string();
    if host.is_empty() {
        return None;
    }
    let rest = components
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .filter(|component| !component.is_empty())
        .collect::<Vec<_>>()
        .join("/");
    Some((host, rest))
}

fn task_path(task: &Value) -> String {
    task.get("files")
        .and_then(Value::as_array)
        .and_then(|files| files.first())
        .and_then(|file| file.get("path"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn save_grab_sessions() {
    let sessions = grab_sessions()
        .lock()
        .map(|sessions| sessions.clone())
        .unwrap_or_default();
    let dismissed = dismissed_recovered()
        .lock()
        .map(|hosts| {
            let mut values: Vec<String> = hosts.iter().cloned().collect();
            values.sort();
            values
        })
        .unwrap_or_default();
    if let Ok(serialized) = serde_json::to_string(&GrabSessionStore {
        sessions,
        dismissed_recovered: dismissed,
    }) {
        let _ = std::fs::write(grab_sessions_file(), serialized);
    }
}

pub(crate) fn load_grab_sessions() {
    let Ok(serialized) = std::fs::read_to_string(grab_sessions_file()) else {
        return;
    };
    let Ok(store) = serde_json::from_str::<GrabSessionStore>(&serialized) else {
        return;
    };
    if let Ok(mut sessions) = grab_sessions().lock() {
        *sessions = store
            .sessions
            .into_iter()
            .filter(|session| !session.recovered && !session.id.is_empty())
            .collect();
    }
    if let Ok(mut dismissed) = dismissed_recovered().lock() {
        *dismissed = store.dismissed_recovered.into_iter().collect();
    }
}

fn record_grab_session(session: GrabSession) {
    if session.id.is_empty() || session.children.is_empty() {
        return;
    }
    if let Ok(mut sessions) = grab_sessions().lock() {
        if let Some(existing) = sessions
            .iter_mut()
            .find(|existing| existing.id == session.id)
        {
            for child in session.children {
                if let Some(current) = existing.children.iter_mut().find(|current| {
                    (!child.url.is_empty() && current.url == child.url)
                        || (!child.path.is_empty() && current.path == child.path)
                }) {
                    if !child.gid.is_empty() {
                        current.gid = child.gid;
                    }
                    if !child.path.is_empty() {
                        current.path = child.path;
                    }
                    if !child.rel_path.is_empty() {
                        current.rel_path = child.rel_path;
                    }
                    if !child.name.is_empty() {
                        current.name = child.name;
                    }
                } else {
                    existing.children.push(child);
                }
            }
            if existing.start_url.is_empty() {
                existing.start_url = session.start_url;
            }
            if existing.host.is_empty() {
                existing.host = session.host;
            }
            if existing.folder.is_empty() {
                existing.folder = session.folder;
            }
            if !session.layout.is_empty() {
                existing.layout = session.layout;
            }
        } else {
            sessions.insert(0, session);
        }
    }
    save_grab_sessions();
    invalidate_disk_scan();
}

pub(crate) fn rebind_grab_child(old_gid: &str, new_gid: &str) {
    if old_gid.is_empty() || new_gid.is_empty() || old_gid == new_gid {
        return;
    }
    let mut changed = false;
    if let Ok(mut sessions) = grab_sessions().lock() {
        for session in sessions.iter_mut() {
            for child in session.children.iter_mut() {
                if child.gid == old_gid {
                    child.gid = new_gid.to_string();
                    changed = true;
                }
            }
        }
    }
    if changed {
        save_grab_sessions();
    }
}

pub(crate) fn forget_grab_session(id: &str) {
    let mut recovered_host = None;
    if let Some(host) = id.strip_prefix("gback-") {
        recovered_host = Some(host.to_string());
    }
    if let Ok(mut sessions) = grab_sessions().lock() {
        if let Some(session) = sessions.iter().find(|session| session.id == id)
            && session.recovered
            && !session.host.is_empty()
        {
            recovered_host = Some(session.host.clone());
        }
        sessions.retain(|session| session.id != id);
    }
    if let Some(host) = recovered_host
        && let Ok(mut dismissed) = dismissed_recovered().lock()
    {
        dismissed.insert(host);
    }
    save_grab_sessions();
    invalidate_disk_scan();
}

fn recovered_lookup() -> Vec<GrabSession> {
    let scan = cached_disk_scan();
    recovered_sessions_from(
        &sitegrab_root(),
        &scan.files,
        &grabbed_urls(),
        &[],
        &current_dismissed(),
        &HashSet::new(),
    )
}

fn recovered_session(id: &str) -> Option<GrabSession> {
    recovered_lookup()
        .into_iter()
        .find(|session| session.id == id)
}

pub(crate) struct SessionTargets {
    pub(crate) gids: Vec<String>,
    pub(crate) paths: Vec<String>,
    pub(crate) folder: Option<String>,
}

pub(crate) fn session_targets(id: &str) -> SessionTargets {
    let session = grab_sessions()
        .lock()
        .ok()
        .and_then(|sessions| sessions.iter().find(|session| session.id == id).cloned())
        .or_else(|| recovered_session(id));
    let Some(session) = session else {
        return SessionTargets {
            gids: Vec::new(),
            paths: Vec::new(),
            folder: None,
        };
    };
    SessionTargets {
        gids: session
            .children
            .iter()
            .map(|child| child.gid.clone())
            .filter(|gid| !gid.is_empty() && !gid.starts_with("gfile-"))
            .collect(),
        paths: session
            .children
            .iter()
            .map(|child| child.path.clone())
            .filter(|path| !path.is_empty())
            .collect(),
        folder: Some(session.folder).filter(|folder| !folder.is_empty()),
    }
}

fn current_dismissed() -> HashSet<String> {
    dismissed_recovered()
        .lock()
        .map(|hosts| hosts.clone())
        .unwrap_or_default()
}

fn grabbed_urls() -> HashSet<String> {
    grabbed()
        .lock()
        .ok()
        .and_then(|value| {
            value.as_object().map(|map| {
                map.iter()
                    .filter(|(_, kept)| *kept == &json!(true))
                    .map(|(url, _)| url.clone())
                    .collect()
            })
        })
        .unwrap_or_default()
}

struct DiskScan {
    files: Vec<PathBuf>,
    sizes: HashMap<String, u64>,
}

type DiskScanCache = (u128, Arc<DiskScan>);

fn scan_sitegrab_disk() -> DiskScan {
    let mut files = Vec::new();
    let mut sizes = HashMap::new();
    let mut stack = vec![sitegrab_root()];
    while let Some(directory) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if file_type.is_dir() {
                stack.push(path);
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if name.ends_with(".aria2") || name.ends_with(".dm-new") || name.ends_with(".dm-auth") {
                continue;
            }
            sizes.insert(
                path.display().to_string(),
                entry.metadata().map(|metadata| metadata.len()).unwrap_or(0),
            );
            files.push(path);
        }
    }
    DiskScan { files, sizes }
}

fn disk_scan_cache() -> &'static Mutex<Option<DiskScanCache>> {
    DISK_SCAN.get_or_init(|| Mutex::new(None))
}

pub(crate) fn invalidate_disk_scan() {
    if let Ok(mut cache) = disk_scan_cache().lock() {
        *cache = None;
    }
}

/// Recovery reads the tree at most once per TTL; live child progress still
/// comes from the task list on every call.
fn cached_disk_scan() -> Arc<DiskScan> {
    let now = now_ms();
    if let Ok(cache) = disk_scan_cache().lock()
        && let Some((scanned_at, scan)) = cache.as_ref()
        && now.saturating_sub(*scanned_at) < DISK_SCAN_TTL_MS
    {
        return Arc::clone(scan);
    }
    let scan = Arc::new(scan_sitegrab_disk());
    if let Ok(mut cache) = disk_scan_cache().lock() {
        *cache = Some((now, Arc::clone(&scan)));
    }
    scan
}

fn local_file_id(path: &str) -> String {
    let digest = format!("{:x}", path_fingerprint(path.as_bytes()));
    format!("gfile-{}", &digest[..16.min(digest.len())])
}

fn path_fingerprint(bytes: &[u8]) -> u128 {
    // Stable synthetic id for a local file with no task; not a cryptographic hash.
    let mut hash = 0x811c9dc5u128;
    for byte in bytes {
        hash ^= u128::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

fn recovered_sessions_from(
    root: &Path,
    files: &[PathBuf],
    grabbed_urls: &HashSet<String>,
    tasks: &[Value],
    dismissed: &HashSet<String>,
    covered: &HashSet<String>,
) -> Vec<GrabSession> {
    let mut by_host: HashMap<String, GrabSession> = HashMap::new();
    let mut seen_paths = HashSet::new();
    let mut tasks_by_path = HashMap::new();
    let mut tasks_by_url = HashMap::new();
    for task in tasks {
        let path = task_path(task);
        if !path.is_empty() {
            tasks_by_path.insert(path, task);
        }
        let url = url_of_task(task);
        if !url.is_empty() {
            tasks_by_url.insert(url, task);
        }
    }

    for path in files {
        let Some((host, rel_path)) = relative_under_root(root, path) else {
            continue;
        };
        if dismissed.contains(&host) {
            continue;
        }
        let full_path = path.display().to_string();
        if covered.contains(&full_path) || !seen_paths.insert(full_path.clone()) {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("file")
            .to_string();
        let task = tasks_by_path.get(&full_path).copied();
        let url = task
            .map(url_of_task)
            .filter(|url| !url.is_empty())
            .unwrap_or_default();
        if !url.is_empty() && covered.contains(&url) {
            continue;
        }
        let gid = task
            .and_then(|task| task.get("gid").and_then(Value::as_str))
            .filter(|gid| !gid.is_empty())
            .map(String::from)
            .unwrap_or_else(|| local_file_id(&full_path));
        let session = by_host.entry(host.clone()).or_insert_with(|| GrabSession {
            id: format!("gback-{host}"),
            start_url: format!("https://{host}/"),
            host: host.clone(),
            layout: "site".into(),
            folder: root.join(&host).display().to_string(),
            created_at: 0,
            recovered: true,
            children: Vec::new(),
        });
        session.children.push(GrabChild {
            gid,
            url,
            path: full_path,
            rel_path,
            name,
        });
    }

    for url in grabbed_urls {
        if covered.contains(url) {
            continue;
        }
        let host = sanitize_segment(&host_of(url));
        if host.is_empty() || dismissed.contains(&host) {
            continue;
        }
        let task = tasks_by_url.get(url).copied();
        let path = task.map(task_path).unwrap_or_default();
        if !path.is_empty() && covered.contains(&path) {
            continue;
        }
        if by_host
            .get(&host)
            .map(|session| session.children.iter().any(|child| child.url == *url))
            .unwrap_or(false)
        {
            continue;
        }
        let name = if path.is_empty() {
            grab_file_name(url)
        } else {
            Path::new(&path)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("file")
                .to_string()
        };
        let rel_path = if path.is_empty() {
            let dir = url_path_dir(url);
            if dir.is_empty() {
                name.clone()
            } else {
                format!("{dir}/{name}")
            }
        } else {
            relative_under_root(root, Path::new(&path))
                .map(|(_, rel)| rel)
                .filter(|rel| !rel.is_empty())
                .unwrap_or_else(|| name.clone())
        };
        let gid = task
            .and_then(|task| task.get("gid").and_then(Value::as_str))
            .filter(|gid| !gid.is_empty())
            .map(String::from)
            .unwrap_or_else(|| {
                if path.is_empty() {
                    String::new()
                } else {
                    local_file_id(&path)
                }
            });
        if gid.is_empty() && path.is_empty() {
            continue;
        }
        let session = by_host.entry(host.clone()).or_insert_with(|| GrabSession {
            id: format!("gback-{host}"),
            start_url: format!("https://{host}/"),
            host: host.clone(),
            layout: "site".into(),
            folder: root.join(&host).display().to_string(),
            created_at: 0,
            recovered: true,
            children: Vec::new(),
        });
        session.children.push(GrabChild {
            gid,
            url: url.clone(),
            path,
            rel_path,
            name,
        });
    }

    let mut sessions: Vec<GrabSession> = by_host.into_values().collect();
    sessions.sort_by(|left, right| left.host.cmp(&right.host));
    for session in &mut sessions {
        session.children.sort_by(|left, right| {
            left.rel_path
                .cmp(&right.rel_path)
                .then_with(|| left.name.cmp(&right.name))
        });
    }
    sessions
}

fn covered_keys(sessions: &[GrabSession]) -> HashSet<String> {
    let mut covered = HashSet::new();
    for session in sessions {
        for child in &session.children {
            if !child.url.is_empty() {
                covered.insert(child.url.clone());
            }
            if !child.path.is_empty() {
                covered.insert(child.path.clone());
            }
            if !child.gid.is_empty() {
                covered.insert(child.gid.clone());
            }
        }
    }
    covered
}

fn enrich_child(
    child: &GrabChild,
    tasks: &HashMap<String, &Value>,
    sizes: &HashMap<String, u64>,
) -> Value {
    let task = if !child.gid.is_empty() {
        tasks.get(&child.gid).copied()
    } else {
        None
    }
    .or_else(|| {
        if child.url.is_empty() {
            None
        } else {
            tasks
                .values()
                .copied()
                .find(|task| url_of_task(task) == child.url)
        }
    });
    let path = task
        .map(task_path)
        .filter(|path| !path.is_empty())
        .unwrap_or_else(|| child.path.clone());
    let cached_len = sizes.get(&path).copied();
    let exists = !path.is_empty() && (cached_len.is_some() || Path::new(&path).is_file());
    let file_len = match cached_len {
        Some(len) => len,
        None if exists => std::fs::metadata(&path)
            .map(|metadata| metadata.len())
            .unwrap_or(0),
        None => 0,
    };
    let status = task
        .and_then(|task| task.get("status").and_then(Value::as_str))
        .map(String::from)
        .unwrap_or_else(|| {
            if exists {
                "complete".into()
            } else if path.is_empty() {
                "waiting".into()
            } else {
                "error".into()
            }
        });
    let total = task
        .and_then(|task| task.get("totalLength").and_then(Value::as_str))
        .map(String::from)
        .unwrap_or_else(|| file_len.to_string());
    let done = task
        .and_then(|task| task.get("completedLength").and_then(Value::as_str))
        .map(String::from)
        .unwrap_or_else(|| {
            if status == "complete" {
                file_len.to_string()
            } else {
                "0".into()
            }
        });
    let speed = task
        .and_then(|task| task.get("downloadSpeed").and_then(Value::as_str))
        .unwrap_or("0");
    json!({
        "gid": task.and_then(|task| task.get("gid").and_then(Value::as_str)).unwrap_or(&child.gid),
        "url": if child.url.is_empty() { task.map(url_of_task).unwrap_or_default() } else { child.url.clone() },
        "path": path,
        "relPath": child.rel_path,
        "name": if child.name.is_empty() { task.map(task_name).unwrap_or_else(|| "file".into()) } else { child.name.clone() },
        "status": status,
        "totalLength": total,
        "completedLength": done,
        "downloadSpeed": speed,
        "errorMessage": task.and_then(|task| task.get("errorMessage").cloned()).unwrap_or(Value::Null),
        "missing": status == "complete" && !path.is_empty() && !exists,
    })
}

fn session_value(
    session: &GrabSession,
    tasks: &HashMap<String, &Value>,
    sizes: &HashMap<String, u64>,
) -> Value {
    let children: Vec<Value> = session
        .children
        .iter()
        .map(|child| enrich_child(child, tasks, sizes))
        .collect();
    let mut total = 0u64;
    let mut done = 0u64;
    let mut speed = 0u64;
    let mut failed = 0u64;
    let mut missing = 0u64;
    let mut active = 0u64;
    let mut paused = 0u64;
    let mut waiting = 0u64;
    for child in &children {
        total += child
            .get("totalLength")
            .and_then(Value::as_str)
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);
        done += child
            .get("completedLength")
            .and_then(Value::as_str)
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);
        speed += child
            .get("downloadSpeed")
            .and_then(Value::as_str)
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);
        match child.get("status").and_then(Value::as_str).unwrap_or("") {
            "active" => active += 1,
            "paused" => paused += 1,
            "waiting" => waiting += 1,
            "error" => failed += 1,
            _ => {}
        }
        if child
            .get("missing")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            missing += 1;
        }
    }
    let status = if active > 0 {
        "active"
    } else if waiting > 0 {
        "waiting"
    } else if paused > 0 {
        "paused"
    } else if failed > 0 {
        "error"
    } else {
        "complete"
    };
    json!({
        "id": session.id,
        "startUrl": session.start_url,
        "host": session.host,
        "layout": session.layout,
        "folder": session.folder,
        "createdAt": session.created_at,
        "recovered": session.recovered,
        "status": status,
        "totalLength": total.to_string(),
        "completedLength": done.to_string(),
        "downloadSpeed": speed.to_string(),
        "fileCount": children.len() as u64,
        "failedCount": failed,
        "missingCount": missing,
        "children": children,
    })
}

pub(crate) fn grab_sessions_value(tasks: &[Value]) -> Value {
    let persisted = grab_sessions()
        .lock()
        .map(|sessions| sessions.clone())
        .unwrap_or_default();
    let covered = covered_keys(&persisted);
    let scan = cached_disk_scan();
    let recovered = recovered_sessions_from(
        &sitegrab_root(),
        &scan.files,
        &grabbed_urls(),
        tasks,
        &current_dismissed(),
        &covered,
    );
    let mut by_gid = HashMap::new();
    for task in tasks {
        if let Some(gid) = task.get("gid").and_then(Value::as_str) {
            by_gid.insert(gid.to_string(), task);
        }
    }
    let mut values: Vec<Value> = persisted
        .iter()
        .map(|session| session_value(session, &by_gid, &scan.sizes))
        .collect();
    values.extend(
        recovered
            .iter()
            .map(|session| session_value(session, &by_gid, &scan.sizes)),
    );
    Value::Array(values)
}

pub(crate) fn grab_request() -> &'static Mutex<Option<Value>> {
    GRAB_REQUEST.get_or_init(|| Mutex::new(None))
}

#[tauri::command]
pub(crate) fn clear_grab_request() {
    if let Ok(mut request) = grab_request().lock() {
        *request = None;
    }
}

fn strip_tags(value: &str) -> String {
    let mut output = String::new();
    let mut in_tag = false;
    for character in value.chars() {
        match character {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => output.push(character),
            _ => {}
        }
    }
    output
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect()
}

fn registrable(host: &str) -> String {
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() >= 2 {
        parts[parts.len() - 2..].join(".")
    } else {
        host.to_string()
    }
}

fn extension_of(url: &str) -> String {
    let path = reqwest::Url::parse(url)
        .ok()
        .map(|url| url.path().to_string())
        .unwrap_or_default();
    let segment = path.rsplit('/').next().unwrap_or("");
    if let Some(dot) = segment.rfind('.') {
        let extension = &segment[dot + 1..];
        if !extension.is_empty()
            && extension.len() <= 6
            && extension
                .chars()
                .all(|character| character.is_ascii_alphanumeric())
        {
            return extension.to_lowercase();
        }
    }
    String::new()
}

fn grab_file_name(url: &str) -> String {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|url| {
            url.path_segments()
                .and_then(|mut segments| segments.next_back().map(String::from))
        })
        .filter(|name| !name.is_empty())
        .map(|name| percent_decode(&name))
        .unwrap_or_else(|| url.to_string())
}

fn sanitize_segment(value: &str) -> String {
    let value: String = value
        .chars()
        .map(|character| {
            if character == '/'
                || character == '\\'
                || character == ':'
                || character == '*'
                || character == '?'
                || character == '"'
                || character == '<'
                || character == '>'
                || character == '|'
                || character.is_control()
            {
                '_'
            } else {
                character
            }
        })
        .collect();
    let value = value.trim().trim_matches('.').to_string();
    if value == "." || value == ".." {
        String::new()
    } else {
        value
    }
}

fn url_path_dir(url: &str) -> String {
    if let Ok(url) = reqwest::Url::parse(url)
        && let Some(segments) = url.path_segments()
    {
        let parts: Vec<String> = segments.map(percent_decode).collect();
        if parts.len() > 1 {
            return parts[..parts.len() - 1]
                .iter()
                .map(|part| sanitize_segment(part))
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join("/");
        }
    }
    String::new()
}

fn grab_filters(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(|value| {
                    value
                        .trim()
                        .trim_start_matches("*.")
                        .trim_start_matches('.')
                        .to_lowercase()
                })
                .filter(|value| !value.is_empty() && value != "*")
                .collect()
        })
        .unwrap_or_default()
}

fn grab_filter_match(extension: &str, include: &[String], exclude: &[String]) -> bool {
    if extension.is_empty() || exclude.iter().any(|excluded| excluded == extension) {
        return false;
    }
    include.is_empty() || include.iter().any(|included| included == extension)
}

fn is_page_extension(extension: &str) -> bool {
    extension.is_empty()
        || matches!(
            extension,
            "html" | "htm" | "php" | "asp" | "aspx" | "jsp" | "cgi" | "xhtml" | "shtml"
        )
}

fn push_link(
    base: &reqwest::Url,
    raw: &str,
    text: String,
    output: &mut Vec<(String, String)>,
    seen: &mut HashSet<String>,
) {
    let raw = raw.trim();
    if raw.is_empty()
        || raw.starts_with('#')
        || raw.starts_with("mailto:")
        || raw.starts_with("javascript:")
        || raw.starts_with("data:")
        || raw.starts_with("tel:")
    {
        return;
    }
    if let Ok(mut absolute) = base.join(raw) {
        if absolute.scheme() != "http" && absolute.scheme() != "https" {
            return;
        }
        absolute.set_fragment(None);
        let url = absolute.to_string();
        if seen.insert(url.clone()) {
            output.push((url, text));
        }
    }
}

fn extract_links(html: &str, base_url: &str, process_js: bool) -> Vec<(String, String)> {
    let base = match reqwest::Url::parse(base_url) {
        Ok(base) => base,
        Err(_) => return Vec::new(),
    };
    let mut output = Vec::new();
    let mut seen = HashSet::new();
    for capture in ANCHOR_RE.captures_iter(html) {
        let href = capture.get(1).map(|value| value.as_str()).unwrap_or("");
        let text = strip_tags(capture.get(2).map(|value| value.as_str()).unwrap_or(""));
        push_link(&base, href, text, &mut output, &mut seen);
    }
    for capture in HREF_RE.captures_iter(html) {
        push_link(
            &base,
            capture.get(1).map(|value| value.as_str()).unwrap_or(""),
            String::new(),
            &mut output,
            &mut seen,
        );
    }
    for capture in SRC_RE.captures_iter(html) {
        push_link(
            &base,
            capture.get(1).map(|value| value.as_str()).unwrap_or(""),
            String::new(),
            &mut output,
            &mut seen,
        );
    }
    for capture in SRCSET_RE.captures_iter(html) {
        for part in capture
            .get(1)
            .map(|value| value.as_str())
            .unwrap_or("")
            .split(',')
        {
            if let Some(url) = part.split_whitespace().next() {
                push_link(&base, url, String::new(), &mut output, &mut seen);
            }
        }
    }
    if process_js {
        for capture in JSURL_RE.captures_iter(html) {
            push_link(
                &base,
                capture.get(1).map(|value| value.as_str()).unwrap_or(""),
                String::new(),
                &mut output,
                &mut seen,
            );
        }
    }
    output
}

/// Seconds from a `Retry-After` header, clamped so a hostile value cannot stall a crawl.
fn retry_after_seconds(header: Option<&str>) -> u64 {
    header
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(2)
        .clamp(1, 10)
}

async fn send_page_request(
    client: &reqwest::Client,
    url: &str,
    referer: &Option<String>,
    cookies: &Option<String>,
) -> Result<reqwest::Response, String> {
    let mut request = client.get(url);
    if let Some(referer) = referer
        && !referer.is_empty()
    {
        request = request.header(reqwest::header::REFERER, referer.clone());
    }
    if let Some(cookies) = cookies
        && !cookies.is_empty()
    {
        request = request.header(reqwest::header::COOKIE, cookies.clone());
    }
    request
        .send()
        .await
        .map_err(|error| format!("Could not fetch page: {error}"))
}

async fn fetch_text(
    client: &reqwest::Client,
    url: &str,
    referer: &Option<String>,
    cookies: &Option<String>,
    throttle: &AtomicU64,
) -> Result<String, String> {
    let mut response = send_page_request(client, url, referer, cookies).await?;
    let status = response.status().as_u16();
    if status == 429 || status == 503 {
        let wait = retry_after_seconds(
            response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok()),
        );
        // One site-directed pause, then slow every later page on this crawl.
        throttle.store(wait.saturating_mul(1000).min(5_000), Ordering::Relaxed);
        tokio::time::sleep(Duration::from_secs(wait)).await;
        response = send_page_request(client, url, referer, cookies).await?;
    }
    if !response.status().is_success() {
        let status = response.status().as_u16();
        if status == 429 || status == 503 {
            return Err(format!(
                "The site is refusing rapid requests (HTTP {status}). Wait a few minutes, then try again with fewer link levels."
            ));
        }
        if status == 401 || status == 403 {
            return Err(format!(
                "The site refused this request (HTTP {status}). Open the page in your browser and use \"Grab files from this page\", or add cookies under Advanced."
            ));
        }
        return Err(format!("The site returned HTTP {status}."));
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    if !content_type.is_empty()
        && !content_type.contains("html")
        && !content_type.contains("xml")
        && !content_type.contains("text")
    {
        return Err(format!("The URL returned {content_type}, not a web page."));
    }
    let body = response
        .text()
        .await
        .map_err(|error| format!("Could not read page: {error}"))?;
    if body.len() > 4_000_000 {
        let mut boundary = 4_000_000;
        while boundary > 0 && !body.is_char_boundary(boundary) {
            boundary -= 1;
        }
        return Ok(body[..boundary].to_string());
    }
    Ok(body)
}

/// Take file URLs the extension read from a rendered page, so no crawl is needed.
pub(crate) fn adopt_page_files(page_url: &str, urls: Vec<String>) -> Option<String> {
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for url in urls {
        if !url.starts_with("http") || !seen.insert(url.clone()) {
            continue;
        }
        let extension = extension_of(&url);
        files.push(json!({
            "url": url.clone(),
            "name": grab_file_name(&url),
            "type": extension.to_uppercase(),
            "size": -1,
            "linkText": "",
            "source": page_url,
            "host": host_of(&url)
        }));
        if files.len() >= 3000 {
            break;
        }
    }
    if files.is_empty() {
        return None;
    }
    let id = format!("grab-{}", now_ms());
    if let Ok(mut grabs) = grabs().lock() {
        grabs.insert(
            id.clone(),
            GrabState {
                status: "done".into(),
                error: String::new(),
                failed_pages: 0,
                pages: 0,
                seen,
                files,
                cancel: Arc::new(AtomicBool::new(false)),
                project: json!({ "url": page_url, "layout": "site" }),
            },
        );
    }
    Some(id)
}

async fn run_crawl(id: String, project: Value, cancel: Arc<AtomicBool>) {
    let start = project
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if start.is_empty() {
        if let Ok(mut grabs) = grabs().lock()
            && let Some(state) = grabs.get_mut(&id)
        {
            state.status = "error".into();
        }
        return;
    }
    let levels = project.get("levels").and_then(Value::as_i64).unwrap_or(1) as i32;
    let other_levels = project
        .get("otherLevels")
        .and_then(Value::as_i64)
        .unwrap_or(0) as i32;
    let same_site_only = project
        .get("sameSiteOnly")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let whole_domain = project
        .get("wholeDomain")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let process_js = project
        .get("processJs")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let include = grab_filters(project.get("include"));
    let exclude = grab_filters(project.get("exclude"));
    let referer = project
        .get("referer")
        .and_then(Value::as_str)
        .map(String::from);
    let cookies = project
        .get("cookies")
        .and_then(Value::as_str)
        .map(String::from);
    let base_host = host_of(&start);
    let registrable_domain = registrable(&base_host);
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        reqwest::header::ACCEPT,
        reqwest::header::HeaderValue::from_static(
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        ),
    );
    headers.insert(
        reqwest::header::ACCEPT_LANGUAGE,
        reqwest::header::HeaderValue::from_static("en-US,en;q=0.9"),
    );
    let user_agent = project
        .get("userAgent")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEFAULT_GRAB_USER_AGENT)
        .to_string();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .default_headers(headers)
        .user_agent(user_agent)
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());
    let mut frontier = VecDeque::new();
    frontier.push_back((start.clone(), 0));
    let mut visited = HashSet::new();
    // Raised only if the site answers 429/503, so well-behaved hosts stay fast.
    let throttle = AtomicU64::new(0);

    while let Some((url, depth)) = frontier.pop_front() {
        if cancel.load(Ordering::Relaxed) || visited.len() >= 400 {
            break;
        }
        if visited.contains(&url) {
            continue;
        }
        visited.insert(url.clone());
        let pause = throttle.load(Ordering::Relaxed);
        if pause > 0 {
            tokio::time::sleep(Duration::from_millis(pause)).await;
        }
        let html = fetch_text(&client, &url, &referer, &cookies, &throttle).await;
        if let Ok(mut grabs) = grabs().lock()
            && let Some(state) = grabs.get_mut(&id)
        {
            state.pages += 1;
        }
        let html = match html {
            Ok(html) => html,
            Err(error) if depth == 0 => {
                if let Ok(mut grabs) = grabs().lock()
                    && let Some(state) = grabs.get_mut(&id)
                {
                    state.status = "error".into();
                    state.error = error;
                }
                return;
            }
            Err(_) => {
                if let Ok(mut grabs) = grabs().lock()
                    && let Some(state) = grabs.get_mut(&id)
                {
                    state.failed_pages += 1;
                }
                continue;
            }
        };
        for (link, text) in extract_links(&html, &url, process_js) {
            let link_host = host_of(&link);
            let same_domain = if whole_domain {
                link_host == base_host
                    || link_host == registrable_domain
                    || link_host.ends_with(&format!(".{registrable_domain}"))
            } else {
                link_host == base_host
            };
            let extension = extension_of(&link);
            if grab_filter_match(&extension, &include, &exclude)
                && let Ok(mut grabs) = grabs().lock()
                && let Some(state) = grabs.get_mut(&id)
                && state.files.len() < 3000
                && state.seen.insert(link.clone())
            {
                state.files.push(json!({
                    "url": link.clone(),
                    "name": grab_file_name(&link),
                    "type": extension.to_uppercase(),
                    "size": -1,
                    "linkText": text,
                    "source": url.clone(),
                    "host": link_host.clone()
                }));
            }
            if is_page_extension(&extension) {
                let allowed = if same_domain {
                    depth < levels
                } else {
                    !same_site_only && depth < other_levels
                };
                if allowed && !visited.contains(&link) && frontier.len() < 8000 {
                    frontier.push_back((link, depth + 1));
                }
            }
        }
    }
    if let Ok(mut grabs) = grabs().lock()
        && let Some(state) = grabs.get_mut(&id)
        && state.status == "exploring"
    {
        state.status = if cancel.load(Ordering::Relaxed) {
            "cancelled".into()
        } else {
            "done".into()
        };
    }
}

#[tauri::command]
pub(crate) fn grabber_start(project: Value) -> Result<String, String> {
    let start = project
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let parsed =
        reqwest::Url::parse(start).map_err(|_| "Enter a valid http(s) page URL.".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Enter a valid http(s) page URL.".into());
    }
    let id = format!("grab-{}", now_ms());
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut grabs) = grabs().lock() {
        if grabs.len() > 8 {
            let completed: Vec<String> = grabs
                .iter()
                .filter(|(_, state)| state.status != "exploring")
                .map(|(id, _)| id.clone())
                .collect();
            for completed_id in completed {
                grabs.remove(&completed_id);
            }
        }
        grabs.insert(
            id.clone(),
            GrabState {
                status: "exploring".into(),
                error: String::new(),
                failed_pages: 0,
                pages: 0,
                files: Vec::new(),
                seen: HashSet::new(),
                cancel: cancel.clone(),
                project: project.clone(),
            },
        );
    }
    let worker_id = id.clone();
    tauri::async_runtime::spawn(async move {
        run_crawl(worker_id, project, cancel).await;
    });
    Ok(id)
}

#[tauri::command]
pub(crate) fn grabber_get(id: String) -> Value {
    if let Ok(grabs) = grabs().lock()
        && let Some(state) = grabs.get(&id)
    {
        return json!({
            "status": state.status,
            "error": state.error,
            "failedPages": state.failed_pages,
            "pages": state.pages,
            "total": state.files.len(),
            "files": state.files
        });
    }
    json!({ "status": "unknown", "pages": 0, "total": 0, "files": [] })
}

#[tauri::command]
pub(crate) fn grabber_cancel(id: String) {
    if let Ok(mut grabs) = grabs().lock()
        && let Some(state) = grabs.get_mut(&id)
    {
        state.cancel.store(true, Ordering::Relaxed);
        if state.status == "exploring" {
            state.status = "cancelled".into();
        }
    }
}

#[tauri::command]
pub(crate) async fn grabber_download(id: String, urls: Vec<String>) -> Result<Value, String> {
    let (referer, cookies, layout, start_url) = {
        let grabs = grabs().lock().map_err(|_| "lock")?;
        let state = grabs.get(&id).ok_or("not found")?;
        (
            state
                .project
                .get("referer")
                .and_then(Value::as_str)
                .map(String::from),
            state
                .project
                .get("cookies")
                .and_then(Value::as_str)
                .map(String::from),
            state
                .project
                .get("layout")
                .and_then(Value::as_str)
                .unwrap_or("site")
                .to_string(),
            state
                .project
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        )
    };
    let client = ARIA2.get().ok_or_else(|| "aria2 not started".to_string())?;
    let mut added = 0u64;
    let mut failed_urls = Vec::new();
    let mut children = Vec::new();
    let mut session_host = sanitize_segment(&host_of(&start_url));
    for url in urls {
        let mut options = serde_json::Map::new();
        if let Some(referer) = &referer
            && !referer.is_empty()
        {
            options.insert("referer".into(), json!(referer));
        }
        if let Some(cookies) = &cookies
            && !cookies.is_empty()
        {
            options.insert("header".into(), json!([format!("Cookie: {cookies}")]));
        }
        let filename = url_filename(&url);
        let host = sanitize_segment(&host_of(&url));
        if session_host.is_empty() {
            session_host = host.clone();
        }
        let base = download_dir().join("SiteGrab").join(if host.is_empty() {
            "site".to_string()
        } else {
            host.clone()
        });
        let destination_dir = match layout.as_str() {
            "type" => base.join(category_of(&filename).0),
            "flat" => base,
            _ => {
                let path = url_path_dir(&url);
                if path.is_empty() {
                    base
                } else {
                    base.join(path)
                }
            }
        };
        let output_name = unique_out(&destination_dir, &filename);
        let output_path = destination_dir.join(&output_name);
        let rel_path = relative_under_root(&sitegrab_root(), &output_path)
            .map(|(_, rel)| rel)
            .filter(|rel| !rel.is_empty())
            .unwrap_or_else(|| output_name.clone());
        options.insert("dir".into(), json!(destination_dir.display().to_string()));
        options.insert("out".into(), json!(output_name.clone()));
        match client
            .add_uri(vec![url.clone()], Value::Object(options))
            .await
        {
            Ok(gid) => {
                mark_download_added(&gid);
                added += 1;
                mark_grabbed(&url);
                if let Ok(mut explicit_destinations) = no_organize().lock() {
                    explicit_destinations.insert(gid.clone());
                }
                children.push(GrabChild {
                    gid,
                    url,
                    path: output_path.display().to_string(),
                    rel_path,
                    name: output_name,
                });
            }
            Err(_) => failed_urls.push(url),
        }
    }
    if added == 0 && !failed_urls.is_empty() {
        return Err(format!(
            "None of the {} selected files could be added.",
            failed_urls.len()
        ));
    }
    if !children.is_empty() {
        let host = if session_host.is_empty() {
            "site".to_string()
        } else {
            session_host
        };
        record_grab_session(GrabSession {
            id,
            start_url,
            host: host.clone(),
            layout,
            folder: sitegrab_root().join(&host).display().to_string(),
            created_at: now_ms() as u64,
            recovered: false,
            children,
        });
    }
    Ok(json!({
        "added": added,
        "failed": failed_urls.len(),
        "failedUrls": failed_urls
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(gid: &str, url: &str, path: &str, status: &str, total: &str, done: &str) -> Value {
        json!({
            "gid": gid,
            "status": status,
            "totalLength": total,
            "completedLength": done,
            "downloadSpeed": "0",
            "files": [{ "path": path, "uris": [{ "uri": url }] }]
        })
    }

    #[test]
    fn recovered_sessions_group_disk_files_by_host() {
        let root = PathBuf::from("/tmp/DownMan/SiteGrab");
        let files = vec![
            root.join("shreebhimashankar.com/wp-content/uploads/2024/04/a.webp"),
            root.join("shreebhimashankar.com/wp-content/uploads/2024/03/b.webp"),
        ];
        let grabbed = HashSet::from([
            "https://shreebhimashankar.com/wp-content/uploads/2024/04/a.webp".into(),
        ]);
        let tasks = vec![task(
            "gid-a",
            "https://shreebhimashankar.com/wp-content/uploads/2024/04/a.webp",
            files[0].to_str().unwrap(),
            "complete",
            "10",
            "10",
        )];
        let sessions = recovered_sessions_from(
            &root,
            &files,
            &grabbed,
            &tasks,
            &HashSet::new(),
            &HashSet::new(),
        );
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].id, "gback-shreebhimashankar.com");
        assert!(sessions[0].recovered);
        assert_eq!(sessions[0].children.len(), 2);
        assert!(
            sessions[0]
                .children
                .iter()
                .any(|child| child.gid == "gid-a")
        );
        assert!(
            sessions[0]
                .children
                .iter()
                .any(|child| child.rel_path.contains("2024/03"))
        );
    }

    #[test]
    fn recovered_sessions_skip_hosts_already_covered_or_dismissed() {
        let root = PathBuf::from("/tmp/DownMan/SiteGrab");
        let path = root.join("example.com/img/a.png");
        let files = vec![path.clone()];
        let sessions = recovered_sessions_from(
            &root,
            &files,
            &HashSet::new(),
            &[],
            &HashSet::from(["example.com".into()]),
            &HashSet::new(),
        );
        assert!(sessions.is_empty());

        let covered = HashSet::from([path.display().to_string()]);
        let sessions = recovered_sessions_from(
            &root,
            &files,
            &HashSet::new(),
            &[],
            &HashSet::new(),
            &covered,
        );
        assert!(sessions.is_empty());
    }

    #[test]
    fn session_value_rolls_child_status_up() {
        let session = GrabSession {
            id: "grab-1".into(),
            start_url: "https://example.com/gallery".into(),
            host: "example.com".into(),
            layout: "site".into(),
            folder: "/tmp/SiteGrab/example.com".into(),
            created_at: 1,
            recovered: false,
            children: vec![
                GrabChild {
                    gid: "a".into(),
                    url: "https://example.com/a.png".into(),
                    path: "/tmp/a.png".into(),
                    rel_path: "a.png".into(),
                    name: "a.png".into(),
                },
                GrabChild {
                    gid: "b".into(),
                    url: "https://example.com/b.png".into(),
                    path: "/tmp/b.png".into(),
                    rel_path: "img/b.png".into(),
                    name: "b.png".into(),
                },
            ],
        };
        let live = [
            task(
                "a",
                "https://example.com/a.png",
                "/tmp/a.png",
                "active",
                "100",
                "40",
            ),
            task(
                "b",
                "https://example.com/b.png",
                "/tmp/b.png",
                "complete",
                "20",
                "20",
            ),
        ];
        let mut by_gid = HashMap::new();
        by_gid.insert("a".into(), &live[0]);
        by_gid.insert("b".into(), &live[1]);
        let value = session_value(&session, &by_gid, &HashMap::new());
        assert_eq!(value["status"], json!("active"));
        assert_eq!(value["fileCount"], json!(2));
        assert_eq!(value["totalLength"], json!("120"));
        assert_eq!(value["completedLength"], json!("60"));
        assert_eq!(value["children"][1]["relPath"], json!("img/b.png"));
    }

    #[test]
    fn cached_sizes_stand_in_for_completed_children_without_tasks() {
        let child = GrabChild {
            gid: "gfile-1".into(),
            url: String::new(),
            path: "/tmp/DownMan/SiteGrab/example.com/a.png".into(),
            rel_path: "a.png".into(),
            name: "a.png".into(),
        };
        let sizes = HashMap::from([(child.path.clone(), 2048u64)]);
        let value = enrich_child(&child, &HashMap::new(), &sizes);
        assert_eq!(value["status"], json!("complete"));
        assert_eq!(value["totalLength"], json!("2048"));
        assert_eq!(value["completedLength"], json!("2048"));
        assert_eq!(value["missing"], json!(false));
    }

    #[test]
    fn adopted_page_files_become_a_ready_grab() {
        let id = adopt_page_files(
            "https://example.com/gallery",
            vec![
                "https://images.example.com/a.jpg".into(),
                "https://images.example.com/a.jpg".into(),
                "data:image/png;base64,AAAA".into(),
                "https://files.example.com/notes.pdf".into(),
            ],
        )
        .expect("a grab id");
        let state = grabber_get(id);
        assert_eq!(state["status"], json!("done"));
        assert_eq!(state["pages"], json!(0));
        assert_eq!(state["total"], json!(2));
        assert_eq!(state["files"][0]["type"], json!("JPG"));
        assert_eq!(
            state["files"][0]["source"],
            json!("https://example.com/gallery")
        );
        assert_eq!(state["files"][1]["name"], json!("notes.pdf"));
        assert!(adopt_page_files("https://example.com/gallery", Vec::new()).is_none());
    }

    #[test]
    fn retry_after_is_clamped_to_a_bounded_pause() {
        assert_eq!(retry_after_seconds(Some("5")), 5);
        assert_eq!(retry_after_seconds(Some(" 3 ")), 3);
        assert_eq!(retry_after_seconds(Some("0")), 1);
        assert_eq!(retry_after_seconds(Some("86400")), 10);
        assert_eq!(
            retry_after_seconds(Some("Wed, 21 Oct 2026 07:28:00 GMT")),
            2
        );
        assert_eq!(retry_after_seconds(None), 2);
    }
}
