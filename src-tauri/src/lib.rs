mod archive;
mod aria2;
mod autostart;
mod browser_bridge;
mod browser_import;
mod browser_rules;
mod browser_takeover;
mod clipboard;
mod collections;
mod completion_actions;
mod completion_watcher;
mod download_categories;
mod download_files;
mod download_meta;
mod download_queues;
mod file_naming;
mod history;
mod job_policy;
mod media_jobs;
mod media_policy;
mod media_progress;
mod media_routing;
mod mime_defaults;
mod network_policy;
mod pending;
mod power;
mod preflight;
mod profiles;
mod queue_runtime;
mod redownload;
mod remote;
mod routing;
mod runtime_monitor;
mod scheduler;
mod search;
mod settings;
mod site_grabber;
mod site_jobs;
mod snapshot;
mod source_edit;
mod state_db;
mod subscriptions;
mod system;
mod task_utils;
mod torrent_meta;
mod trackers;
mod updater;
mod url_utils;

use aria2::{ARIA2, Aria2, Snapshot};
use autostart::{autostart_enabled, autostart_file, repair_autostart_entry, set_autostart};
use mime_defaults::{default_handlers_active, set_default_handlers};
#[cfg(test)]
use autostart::{autostart_entry, desktop_exec_arg, repair_autostart_entry_at};
use browser_bridge::{
    BridgeReply, bridge_info, bridge_pairing_begin, bridge_pairing_cancel, bridge_token_rotate,
    initialize_bridge_token,
};
#[cfg(test)]
use browser_bridge::{load_or_create_bridge_token, pairing_is_open, token_matches};
#[cfg(test)]
use browser_import::browser_import_path_allowed;
use browser_import::{
    browser_import_source, import_browser_file as move_browser_file, validate_browser_file_content,
};
#[cfg(test)]
use browser_rules::default_rules;
use browser_rules::{get_rules, load_rules, rules, save_rules, set_rules};
#[cfg(test)]
use browser_takeover::{
    AuthTransferControl, BrowserReplayRequest, BrowserRequestHeader, BrowserResponseEvidence,
    validate_takeover_prefix, validate_takeover_request,
};
use browser_takeover::{
    BrowserTakeoverRequest, TakeoverClaimState, auth_transfers, cancel_takeover_claim,
    pending_auth_transfers, prepare_authenticated_takeover, queue_authenticated_confirmation,
    record_takeover_diagnostic, start_prepared_authenticated_transfer, takeover_claim_json,
    takeover_claim_status, takeover_claims, takeover_diagnostics,
};
use clipboard::{set_clipboard_watch, start_clipboard_watch};
use completion_actions::{
    load_on_complete, set_download_on_complete, set_on_complete, verify_checksum,
};
use completion_watcher::WatcherRuntime;
#[cfg(test)]
use download_categories::{category_auto_capture_additions, default_categories};
use download_categories::{category_of, get_categories, load_categories, set_categories};
use download_files::{
    clear_download_cache, delete_task_files, is_gone, move_file, no_organize, organize_file,
    rename_file, retry_filename,
};
#[cfg(test)]
use download_meta::DlMeta;
use download_meta::{
    attach_profile_snapshot, dl_meta, get_dl_meta, load_dl_meta, mark_download_added, save_dl_meta,
    set_dl_meta,
};
#[cfg(test)]
use download_queues::normalize_queue_memberships;
use download_queues::{
    assign_profile_queue, assign_queue, default_queues, get_queues, load_qmember, load_queues,
    qmember, queue_ids, queues, set_queue_running, set_queues,
};
#[cfg(test)]
use file_naming::{
    FILESYSTEM_NAME_MAX_BYTES, MAX_OUTPUT_FILENAME_BYTES, bounded_output_filename,
    normalized_output_filename, reserved,
};
use file_naming::{output_filename_with_content_type, unique_out, unreserve};
#[cfg(test)]
use history::{LifetimeStatsState, lifetime_stats_value, record_lifetime_entry};
use history::{
    collect_completed_gids, export_history, history, history_path, lifetime_stats, load_history,
    load_history_limit, load_lifetime_stats, record_history as persist_history_record,
    remove_from_history, reset_lifetime_stats_state, save_history, set_history_limit,
    take_history_value,
};
use job_policy::{
    direct_media_retry_options, job_policy_clear, job_policy_get, job_policy_set,
    profile_from_value, resolve_download_profile, transfer_job_metadata,
};
use media_jobs::{
    MediaRuntime, start_media_candidates as start_media_candidate_jobs,
    start_site_download as start_site_download_job,
    start_site_download_with_fallbacks as start_site_download_with_fallbacks_job,
};
use media_progress::MediaPayloadIssue;
#[cfg(test)]
use media_progress::{
    FfmpegProgressRecord, YtdlpProgressState, accumulate_ytdlp_progress,
    consume_ffmpeg_progress_line, downloaded_media_payload_issue, media_payload_issue_from_prefix,
    unique_ytdlp_stem, ytdlp_out_stem,
};
use media_routing::{
    MediaCandidate, MediaDownloadOptions, decide_media_route, media_candidates,
    retryable_media_transport_error, unwrap_media_url,
};
use network_policy::{metered_now, set_metered_pause, start_metered_watch};
use once_cell::sync::OnceCell;
use pending::{pending, remove_pending, take_pending, update_pending};
use profiles::DownloadProfile;
use queue_runtime::{
    QueueRuntime, initialize_global_schedule, scheduler_get, scheduler_paused, scheduler_set,
    set_scheduler_pause_owner,
};
use rand::RngExt;
use remote::{RemoteActions, remote_list_json as remote_list_json_service};
use routing::{Route, Routing, decide_route};
#[cfg(test)]
use routing::{
    is_direct_file_url, is_known_ytdlp_host, is_stream_manifest, is_torrent_like,
    route_from_media_evidence, should_shortcut_site_to_direct,
};
use runtime_monitor::{release_inhibitor, restore_paused, start_telemetry};
use serde::Deserialize;
use serde_json::{Value, json};
use settings::{
    acquire_single_instance_lock, download_dir, legacy_state_dir, load_download_dir,
    set_download_dir, snap_home_env_overrides, state_dir,
};
use site_grabber::{
    adopt_page_files, clear_grab_request, forget_grab_session, grab_request, grab_sessions_value,
    grabbed, grabber_cancel, grabber_download, grabber_get, grabber_start, load_grab_sessions,
    load_grabbed, session_targets,
};
use site_jobs::{site_cancelled, site_jobs, site_processes, update_site_job};
use snapshot::{SnapshotInputs, build_snapshot, collapse_retry_predecessors};
#[cfg(test)]
use source_edit::{ResourceIdentity, identities_allow_resume, normalized_edit_url};
use source_edit::{SourceEditRuntime, source_edit_apply, source_edit_preview};
use std::collections::{HashMap, HashSet};
#[cfg(test)]
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use system::{set_auto_extract, set_av_scan};
#[cfg(test)]
use task_utils::task_name;
use task_utils::url_of_task;
use tauri::Manager;
use trackers::{
    add_trackers, fetch_and_apply_trackers, get_trackers, load_trackers, set_trackers,
    update_trackers,
};
use updater::{
    app_update_check, js_runtime_status, load_app_update_state,
    load_ytdlp_config as load_ytdlp_cfg, set_ytdlp_auto_update,
    start_app_update_check as start_app_update_check_worker, update_ytdlp, ytdlp_auto_update,
};
#[cfg(test)]
use updater::{version_is_newer, version_triplet};
use url_utils::{cd_filename, ext_for_ctype, filename_with_ext, url_filename};

/// Process groups for legacy ffmpeg HLS downloads, so Quit cannot orphan them.
static AUX_PROCESSES: OnceCell<Mutex<HashSet<u32>>> = OnceCell::new();
static APP: OnceCell<tauri::AppHandle> = OnceCell::new();
/// Show the confirmation dialog for browser downloads (default on).
static ASK_BEFORE: AtomicBool = AtomicBool::new(true);
/// Info-hash-keyed (selected files, paused) choices already made for a torrent being
/// re-added under a new folder (see `rebuild_torrent_with_new_dir`) — consumed once
/// by `queue_new_torrent_for_review` when metadata resolves again, so the user isn't
/// asked to confirm the same torrent a second time.
static PRECONFIRMED_TORRENTS: OnceCell<Mutex<HashMap<String, (String, bool)>>> = OnceCell::new();
/// Auto-sort finished files into category subfolders (synced from the UI).
static ORGANIZE: AtomicBool = AtomicBool::new(true);
/// Tray "Speed limit" toggle state + the limit it applies.
static LIMIT_ON: AtomicBool = AtomicBool::new(false);
static LIMIT_VAL: OnceCell<Mutex<String>> = OnceCell::new();
static TRAY_LIMIT: OnceCell<tauri::menu::CheckMenuItem<tauri::Wry>> = OnceCell::new();
/// Collection inspector session -> currently running media job (one at a time).
static COLLECTION_ACTIVE_JOBS: OnceCell<Mutex<HashMap<String, String>>> = OnceCell::new();

fn limit_val() -> &'static Mutex<String> {
    LIMIT_VAL.get_or_init(|| Mutex::new("1M".into()))
}

fn aux_processes() -> &'static Mutex<HashSet<u32>> {
    AUX_PROCESSES.get_or_init(|| Mutex::new(HashSet::new()))
}

fn collection_active_jobs() -> &'static Mutex<HashMap<String, String>> {
    COLLECTION_ACTIVE_JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[tauri::command]
async fn reset_lifetime_stats() -> Value {
    let mut known_completed: HashSet<String> = HashSet::new();
    if let Ok(records) = history().lock() {
        collect_completed_gids(&records, &mut known_completed);
    }
    if let Some(c) = ARIA2.get()
        && let Ok(stopped) = c.tell_stopped().await
        && let Some(records) = stopped.as_array()
    {
        collect_completed_gids(records, &mut known_completed);
    }
    if let Ok(jobs) = site_jobs().lock() {
        collect_completed_gids(&jobs, &mut known_completed);
    }
    reset_lifetime_stats_state(known_completed)
}

/// Apply each queue's rules: pause a stopped queue's members, cap concurrency and
/// speed for a running one, and fire the on-complete action when it drains.
async fn gate_queues() {
    queue_runtime::gate_queues(QueueRuntime::new(signal_site_process, run_on_done)).await;
}

fn gate_queues_blocking() {
    tauri::async_runtime::block_on(gate_queues());
}

fn run_on_done(action: &str) {
    match action {
        "shutdown" => {
            notify("Queue finished", "All downloads done — powering off.");
            std::thread::sleep(Duration::from_secs(3));
            power::power_off();
        }
        "sleep" => {
            notify("Queue finished", "All downloads done — suspending.");
            power::suspend();
        }
        "quit" => {
            notify("Queue finished", "All downloads done — closing DownMan.");
            if let Some(app) = APP.get() {
                app.exit(0);
            }
        }
        _ => {}
    }
}

fn record_history(rec: Value) {
    let added_at = if rec.get("addedAt").and_then(Value::as_u64).unwrap_or(0) == 0 {
        rec.get("gid").and_then(Value::as_str).and_then(|gid| {
            dl_meta()
                .lock()
                .ok()
                .and_then(|metadata| metadata.get(gid).map(|entry| entry.added_at))
        })
    } else {
        None
    };
    persist_history_record(rec, added_at);
}

/// Import a list of URLs, adding each as a new download. Returns counts.
#[tauri::command]
async fn import_urls(urls: Vec<String>, options: Value) -> Result<Value, String> {
    let mut added = 0u32;
    let mut skipped = 0u32;
    let mut failed = 0u32;
    let mut base_options = options.as_object().cloned().unwrap_or_default();
    let profile_id = base_options
        .remove("dmProfileId")
        .and_then(|value| value.as_str().map(String::from));
    let profile = resolve_download_profile(profile_id.as_deref())?;
    let user_checksum = base_options
        .remove("dmChecksum")
        .and_then(|value| value.as_str().map(String::from))
        .unwrap_or_default();
    media_policy::apply_aria2_options(&profile, &mut base_options, &download_dir());
    // Check against current download URLs to skip obvious duplicates.
    let existing: std::collections::HashSet<String> = {
        let c = client()?;
        let active = c.tell_active().await.unwrap_or(json!([]));
        let waiting = c.tell_waiting().await.unwrap_or(json!([]));
        let hist = history()
            .lock()
            .map(|h| Value::Array(h.clone()))
            .unwrap_or(json!([]));
        [active, waiting, hist]
            .iter()
            .flat_map(|arr| {
                arr.as_array()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|t| {
                        t.get("files")?
                            .get(0)?
                            .get("uris")?
                            .get(0)?
                            .get("uri")?
                            .as_str()
                            .map(|s| s.to_string())
                    })
            })
            .collect()
    };
    for url in urls {
        let url = url.trim().to_string();
        if url.is_empty() || (!url.starts_with("http") && !url.starts_with("magnet:")) {
            skipped += 1;
            continue;
        }
        if existing.contains(&url) {
            skipped += 1;
            continue;
        }
        if url.starts_with("magnet:")
            && let Some(hash) = torrent_meta::magnet_info_hash(&url)
            && find_torrent_duplicate(&hash, None).await.is_some()
        {
            skipped += 1;
            continue;
        }
        match client()?
            .add_uri(vec![url.clone()], Value::Object(base_options.clone()))
            .await
        {
            Ok(gid) => {
                mark_download_added(&gid);
                attach_profile_snapshot(&gid, &profile);
                assign_profile_queue(&url, &profile);
                if !user_checksum.is_empty() {
                    if let Ok(mut m) = dl_meta().lock() {
                        let e = m.entry(gid).or_default();
                        e.checksum = user_checksum.clone();
                        e.verify = "pending".into();
                    }
                    save_dl_meta();
                }
                added += 1;
            }
            Err(_) => {
                failed += 1;
            }
        }
    }
    Ok(json!({ "added": added, "skipped": skipped, "failed": failed }))
}

// ---- Per-download persistent metadata (checksum + on-complete) ----
// Stored in .downman-dlmeta.json as { gid: { "checksum": "sha256=...",
// "verify": "ok"|"fail"|"pending"|"", "oncomplete_action": "...", "oncomplete_cmd": "..." } }

fn run_on_complete(gid: &str, path: &str, name: &str) {
    completion_actions::run_on_complete(gid, path, name, notify, reveal_completed, open_completed);
}

fn reveal_completed(path: &str) {
    if let Some(app) = APP.get() {
        use tauri_plugin_opener::OpenerExt;
        let _ = app.opener().reveal_item_in_dir(path);
    }
}

fn open_completed(path: &str) {
    if let Some(app) = APP.get() {
        use tauri_plugin_opener::OpenerExt;
        let _ = app.opener().open_path(path.to_string(), None::<&str>);
    }
}

fn focus_main() {
    if let Some(app) = APP.get()
        && let Some(w) = app.get_webview_window("main")
    {
        let was_hidden = !w.is_visible().unwrap_or(true);
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        // GNOME/Wayland blocks programmatic focus-stealing, so also flag the
        // taskbar entry to demand attention when the window can't be raised.
        let _ = w.request_user_attention(Some(tauri::UserAttentionType::Critical));
        // Showing a previously-hidden window leaves its title-bar buttons inert
        // on GNOME/Wayland until the surface is reconfigured — re-arm them.
        if was_hidden {
            rearm_window_controls();
        }
    }
}

/// Work around a GNOME/Wayland client-side-decoration quirk: a window that was
/// hidden and re-shown won't receive min/max/close button clicks until its surface
/// is reconfigured. Nudge the size by a couple pixels (once the show has been
/// realized) to re-register the decoration input regions.
fn rearm_window_controls() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(80));
        let Some(app) = APP.get() else { return };
        let Some(w) = app.get_webview_window("main") else {
            return;
        };
        if !w.is_visible().unwrap_or(false) || w.is_maximized().unwrap_or(false) {
            return;
        }
        if let Ok(sz) = w.inner_size() {
            let nudged = tauri::PhysicalSize::new(sz.width.saturating_sub(2).max(1), sz.height);
            let _ = w.set_size(nudged);
            std::thread::sleep(Duration::from_millis(40));
            let _ = w.set_size(sz);
        }
    });
}

/// A magnet: URI, http(s) URL, or local .torrent/.metalink/.meta4 file path — what the OS
/// hands DownMan via argv when invoked as a URI-scheme/file-type handler ("Open with
/// DownMan" or clicking a magnet link). Anything else (flags, the exe's own path) is
/// silently ignored. Returns whether the arg was recognized.
fn handle_launch_arg(arg: &str) -> bool {
    let lower = arg.to_ascii_lowercase();
    if arg.starts_with("magnet:") || arg.starts_with("http://") || arg.starts_with("https://") {
        let uri = arg.to_string();
        tauri::async_runtime::spawn(async move {
            if let Err(error) = add_download(vec![uri], json!({})).await {
                report_launch_add_error(&error);
            }
        });
        return true;
    }
    if lower.ends_with(".torrent") || lower.ends_with(".metalink") || lower.ends_with(".meta4") {
        let Ok(bytes) = std::fs::read(arg) else {
            return false;
        };
        use base64::Engine;
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        let is_torrent = lower.ends_with(".torrent");
        tauri::async_runtime::spawn(async move {
            let result = if is_torrent {
                add_torrent(data, json!({})).await.map(|_| ())
            } else {
                add_metalink(data, json!({})).await.map(|_| ())
            };
            if let Err(error) = result {
                report_launch_add_error(&error);
            }
        });
        return true;
    }
    false
}

/// Surface an add_download/add_torrent/add_metalink failure to the user. Callers
/// reached from OS launch args (magnet-scheme clicks, file-association opens,
/// single-instance hand-off) have no frontend promise to reject — without this,
/// e.g. re-adding an already-downloaded torrent failed completely silently. The OS
/// notification alone is easy to miss (transient, subject to the desktop's own
/// notification settings), so this also queues an in-app toast the UI already
/// polls for, which is what actually persists long enough to be noticed.
fn report_launch_add_error(error: &str) {
    let message = if let Some(json) = error.strip_prefix("torrent-duplicate:") {
        let duplicate: Value = serde_json::from_str(json).unwrap_or_default();
        let name = duplicate
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .unwrap_or("this torrent");
        if duplicate.get("kind").and_then(Value::as_str) == Some("active") {
            format!("You're already downloading {name}.")
        } else {
            format!("You already downloaded {name} before.")
        }
    } else if let Some(rest) = error.strip_prefix("conflict:") {
        let path = rest.rsplit_once(':').map_or(rest, |(path, _)| path);
        format!("A file already exists at {path}.")
    } else {
        error.to_string()
    };
    notify("DownMan — couldn't add download", &message);
    focus_main();
    if let Ok(mut queue) = pending().lock() {
        queue.push(json!({
            "id": format!("pend-notice-{}", now_ms()),
            "kind": "notice", "url": "", "filename": message,
            "size": "0", "category": "", "status": "ready",
        }));
    }
}


/// Scan launch args for the first recognized one(s) and hand each to
/// `handle_launch_arg`, focusing the main window if anything was found — so "Open with
/// DownMan" always brings the app forward, not just adds the download silently.
fn handle_launch_args<I, S>(args: I)
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut handled = false;
    for arg in args {
        if handle_launch_arg(arg.as_ref()) {
            handled = true;
        }
    }
    if handled {
        focus_main();
    }
}

static BG_NOTIFIED: AtomicBool = AtomicBool::new(false);
/// Tell the user (once per run) that closing the window keeps DownMan running.
fn notify_background_once() {
    if !BG_NOTIFIED.swap(true, Ordering::Relaxed) {
        notify(
            "DownMan is still running",
            "Downloads continue in the background. Reopen from the tray or by launching DownMan again; quit from the tray or Settings.",
        );
    }
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

/// HEAD the URL to learn the real filename and size for the confirmation dialog.
async fn probe_url(url: String, referer: Option<String>) -> (Option<String>, u64) {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
    {
        Ok(c) => c,
        Err(_) => return (None, 0),
    };
    let mut req = client.head(&url);
    if let Some(r) = referer.filter(|r| !r.is_empty()) {
        req = req.header(reqwest::header::REFERER, r);
    }
    let mut filename = None;
    let mut size = 0u64;
    if let Ok(resp) = req.send().await {
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(String::from);
        if let Some(cl) = resp.headers().get(reqwest::header::CONTENT_LENGTH) {
            size = cl.to_str().ok().and_then(|s| s.parse().ok()).unwrap_or(0);
        }
        if let Some(cd) = resp.headers().get(reqwest::header::CONTENT_DISPOSITION)
            && let Ok(s) = cd.to_str()
        {
            filename = cd_filename(s);
        }
        if filename.is_none() && content_type.as_deref().and_then(ext_for_ctype).is_some() {
            filename = Some(output_filename_with_content_type(
                &url_filename(&url),
                content_type.as_deref(),
            ));
        }
    }
    (
        filename.map(|name| output_filename_with_content_type(&name, None)),
        size,
    )
}

fn queue_browser_file(path: &str, source_url: &str) -> Result<String, String> {
    let source = browser_import_source(path)?;
    let name = source
        .file_name()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "browser file has no usable name".to_string())?
        .to_string();
    validate_browser_file_content(&source, &name)?;
    let source_path = source.display().to_string();
    if let Ok(items) = pending().lock()
        && let Some(existing) = items.iter().find(|item| {
            item.get("kind").and_then(|value| value.as_str()) == Some("browser-local")
                && item.get("localPath").and_then(|value| value.as_str())
                    == Some(source_path.as_str())
        })
        && let Some(id) = existing.get("id").and_then(|value| value.as_str())
    {
        return Ok(id.to_string());
    }
    let size = std::fs::metadata(&source)
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    let category = category_of(&name).0;
    let id = format!("pend-{}", now_ms());
    pending().lock().map_err(|_| "lock")?.push(json!({
        "id": id,
        "url": source_url,
        "kind": "browser-local",
        "localPath": source_path,
        "filename": name,
        "size": size.to_string(),
        "category": category,
        "status": "ready"
    }));
    notify("DownMan — confirm browser download", &name);
    focus_main();
    Ok(id)
}

fn import_browser_file(
    path: &str,
    source_url: &str,
    requested_dir: Option<&str>,
    requested_name: Option<&str>,
) -> Result<String, String> {
    let use_organization = requested_dir
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .is_none()
        && ORGANIZE.load(Ordering::Relaxed);
    let imported = move_browser_file(
        path,
        source_url,
        requested_dir,
        requested_name,
        use_organization,
    )?;
    record_history(imported.history_record);
    unreserve(&imported.destination.display().to_string());
    notify("✓ Imported browser download", &imported.output_name);
    Ok(imported.gid)
}

fn signal_site_process(id: &str, signal: &str) -> Result<(), String> {
    if let Some(control) = auth_transfers()
        .lock()
        .ok()
        .and_then(|transfers| transfers.get(id).cloned())
    {
        match signal {
            "STOP" => control.paused.store(true, Ordering::Relaxed),
            "CONT" => control.paused.store(false, Ordering::Relaxed),
            "KILL" | "TERM" => control.cancelled.store(true, Ordering::Relaxed),
            _ => return Err("unsupported authenticated transfer signal".into()),
        }
        return Ok(());
    }
    let pid = site_processes()
        .lock()
        .ok()
        .and_then(|p| p.get(id).copied())
        .ok_or_else(|| "media process is no longer running".to_string())?;
    let status = Command::new("kill")
        .arg(format!("-{signal}"))
        .arg("--")
        .arg(format!("-{pid}"))
        .status()
        .map_err(|e| format!("could not signal media process: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("could not {signal} media process"))
    }
}

fn signal_all_site_processes(
    signal: &str,
    status_from: &str,
    status_to: &str,
) -> Result<(), String> {
    let ids: Vec<String> = site_jobs()
        .lock()
        .map(|jobs| {
            jobs.iter()
                .filter(|job| job.get("status").and_then(|s| s.as_str()) == Some(status_from))
                .filter_map(|job| job.get("gid").and_then(|g| g.as_str()).map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let mut last_error = None;
    for id in ids {
        match signal_site_process(&id, signal) {
            Ok(()) => update_site_job(&id, |job| job["status"] = json!(status_to)),
            Err(error) => last_error = Some(error),
        }
    }
    last_error.map_or(Ok(()), Err)
}

fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Resolve the yt-dlp binary: env override → user-updated copy → bundled sidecar
/// (installed as `downman-ytdlp` next to the app binary) → resource dir → dev tree → PATH.
fn ytdlp_bin() -> String {
    let resource_dir = APP.get().and_then(|app| app.path().resource_dir().ok());
    updater::resolve_ytdlp(resource_dir.as_deref())
}

/// PATH augmented with common user binary locations. GUI apps often launch with a
/// minimal PATH that omits ~/.local/bin, ~/.deno/bin, /usr/local/bin, etc.; passing
/// this to yt-dlp lets it find a user-installed node/deno JS runtime.
fn augmented_path() -> String {
    updater::augmented_path()
}

/// A JavaScript runtime yt-dlp can use to solve player signature (nsig)
/// challenges on some sites. Without one, yt-dlp falls back to limited player
/// clients and many videos fail or only offer 360p.
fn js_runtime() -> Option<&'static str> {
    updater::js_runtime()
}

/// Version string of the yt-dlp the app currently resolves ("not found" if none).
#[tauri::command]
fn ytdlp_version() -> String {
    let v = updater::installed_ytdlp_version(&ytdlp_bin());
    if v.is_empty() { "not found".into() } else { v }
}

/// Keep yt-dlp fresh on our own schedule, independent of the distro package:
/// a cheap tag check throttled to once a day that only downloads when a newer
/// release exists. On first run with nothing usable, fetches one immediately.
async fn ytdlp_autoupdate_tick() {
    updater::ytdlp_autoupdate_tick(&ytdlp_bin()).await;
}

fn start_app_update_check() {
    start_app_update_check_worker(notify);
}

#[cfg(test)]
fn ytdlp_format(q: &str) -> Vec<String> {
    media_policy::legacy_format_args(q)
}

fn human_size(b: u64) -> String {
    if b == 0 {
        return String::new();
    }
    let u = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < u.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else {
        format!("{v:.1} {}", u[i])
    }
}

#[derive(Clone, serde::Serialize)]
struct Fmt {
    selector: String,
    label: String,
    kind: String, // "av" | "video" | "audio"
    height: u64,
    ext: String,
    size: u64,
}

/// Query yt-dlp for the real, per-video list of available qualities.
fn fetch_formats(
    url: String,
    referer: Option<String>,
    cookies: Option<String>,
) -> Result<Value, String> {
    if url.is_empty() {
        return Err("no url".into());
    }
    let mut cmd = Command::new(ytdlp_bin());
    cmd.env("PATH", augmented_path());
    cmd.envs(snap_home_env_overrides());
    cmd.arg("-J").arg("--no-playlist").arg("--no-warnings");
    if let Some(rt) = js_runtime() {
        cmd.arg("--js-runtimes").arg(rt);
    }
    if let Some(r) = referer.filter(|r| !r.is_empty()) {
        cmd.arg("--referer").arg(r);
    }
    if let Some(c) = cookies.filter(|c| !c.is_empty() && c != "none") {
        cmd.arg("--cookies-from-browser").arg(c);
    }
    cmd.arg(&url);
    let out = cmd.output().map_err(|e| format!("yt-dlp: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(err.lines().last().unwrap_or("yt-dlp failed").to_string());
    }
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|e| format!("parse: {e}"))?;
    let title = v
        .get("title")
        .and_then(|t| t.as_str())
        .unwrap_or("video")
        .to_string();

    use std::collections::BTreeMap;
    let mut by_height: BTreeMap<u64, (f64, Fmt)> = BTreeMap::new();
    let mut best_audio: Option<(f64, Fmt)> = None;

    if let Some(formats) = v.get("formats").and_then(|f| f.as_array()) {
        for f in formats {
            let ext = f.get("ext").and_then(|x| x.as_str()).unwrap_or("");
            if ext.is_empty() || ext == "mhtml" {
                continue;
            }
            let id = match f.get("format_id").and_then(|x| x.as_str()) {
                Some(i) => i.to_string(),
                None => continue,
            };
            let vcodec = f.get("vcodec").and_then(|x| x.as_str()).unwrap_or("none");
            let acodec = f.get("acodec").and_then(|x| x.as_str()).unwrap_or("none");
            let has_v = vcodec != "none" && !vcodec.is_empty();
            let has_a = acodec != "none" && !acodec.is_empty();
            let height = f.get("height").and_then(|x| x.as_u64()).unwrap_or(0);
            let fps = f.get("fps").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let tbr = f.get("tbr").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let abr = f.get("abr").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let size = f
                .get("filesize")
                .and_then(|x| x.as_u64())
                .or_else(|| f.get("filesize_approx").and_then(|x| x.as_u64()))
                .unwrap_or(0);

            if has_v && height > 0 {
                let kind = if has_a { "av" } else { "video" };
                // A raw YouTube format_id is tied to one extractor response/client
                // session and can disappear by the time the user clicks Download.
                // Re-resolve by height at download time, with lower-quality fallback.
                let selector = format!("quality:{height}");
                let fpss = if fps >= 50.0 {
                    format!("{}", fps.round() as u64)
                } else {
                    String::new()
                };
                let sz = human_size(size);
                let label = format!(
                    "{height}p{fpss} · {ext}{}",
                    if sz.is_empty() {
                        String::new()
                    } else {
                        format!(" · {sz}")
                    }
                );
                let fmt = Fmt {
                    selector,
                    label,
                    kind: kind.into(),
                    height,
                    ext: ext.into(),
                    size,
                };
                let better = match by_height.get(&height) {
                    Some((t, existing)) => tbr > *t || (existing.ext != "mp4" && ext == "mp4"),
                    None => true,
                };
                if better {
                    by_height.insert(height, (tbr, fmt));
                }
            } else if has_a {
                let sz = human_size(size);
                let label = format!(
                    "Audio · {ext}{}",
                    if sz.is_empty() {
                        String::new()
                    } else {
                        format!(" · {sz}")
                    }
                );
                let fmt = Fmt {
                    selector: id.clone(),
                    label,
                    kind: "audio".into(),
                    height: 0,
                    ext: ext.into(),
                    size,
                };
                let better = match &best_audio {
                    Some((a, _)) => abr > *a,
                    None => true,
                };
                if better {
                    best_audio = Some((abr, fmt));
                }
            }
        }
    }

    let mut list: Vec<Fmt> = Vec::new();
    list.push(Fmt {
        selector: "bv*+ba/b".into(),
        label: "Best available".into(),
        kind: "av".into(),
        height: 99999,
        ext: "mp4".into(),
        size: 0,
    });
    for (_h, (_t, fmt)) in by_height.iter().rev() {
        list.push(fmt.clone());
    }
    if let Some((_a, fmt)) = best_audio {
        list.push(fmt);
    }

    Ok(json!({ "title": title, "formats": list }))
}

fn media_runtime() -> MediaRuntime {
    MediaRuntime::new(
        ytdlp_bin(),
        augmented_path(),
        js_runtime().map(String::from),
        ORGANIZE.load(Ordering::Relaxed),
        notify,
        transfer_job_metadata,
    )
}

fn start_media_candidates(
    candidates: Vec<MediaCandidate>,
    options: MediaDownloadOptions,
) -> Result<String, String> {
    start_media_candidate_jobs(candidates, options, media_runtime())
}

fn start_site_download(url: String, options: MediaDownloadOptions) -> Result<String, String> {
    start_site_download_job(url, options, media_runtime())
}

fn start_site_download_with_fallbacks(
    url: String,
    options: MediaDownloadOptions,
    fallback_candidates: Vec<MediaCandidate>,
    force_ytdlp: bool,
    transport_retry_attempted: bool,
    forced_manifest: Option<MediaPayloadIssue>,
) -> Result<String, String> {
    start_site_download_with_fallbacks_job(
        url,
        options,
        fallback_candidates,
        force_ytdlp,
        transport_retry_attempted,
        forced_manifest,
        media_runtime(),
    )
}

fn handle_media_bridge(value: &Value) -> Result<String, String> {
    let candidates = media_candidates(value)?;
    let opts = value.get("options").cloned().unwrap_or_else(|| json!({}));
    let profile = resolve_download_profile(opts.get("profileId").and_then(|v| v.as_str()))?;
    let options = MediaDownloadOptions {
        format: opts
            .get("format")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        referer: opts
            .get("referer")
            .and_then(|v| v.as_str())
            .map(String::from),
        cookies: opts
            .get("cookies")
            .and_then(|v| v.as_str())
            .map(String::from),
        subs: opts.get("subs").and_then(|v| v.as_bool()).unwrap_or(false),
        sponsorblock: opts
            .get("sponsorblock")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        out_dir: None,
        out_name: None,
        elem: opts.get("elem").and_then(|v| v.as_str()).map(String::from),
        paused: false,
        profile,
    };
    let prompt = value
        .get("prompt")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    if prompt && ASK_BEFORE.load(Ordering::Relaxed) {
        let first = candidates
            .first()
            .ok_or_else(|| "media resolver found no usable source".to_string())?;
        let routing = decide_media_route(first, &options);
        let id = format!("pend-{}", now_ms());
        let name = opts
            .get("title")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(String::from)
            .unwrap_or_else(|| {
                filename_with_ext(
                    &first.url,
                    routing.ctype.as_deref().or(first.content_type.as_deref()),
                )
            });
        let category = if routing.route == Route::Ytdlp {
            "Video".to_string()
        } else {
            category_of(&name).0
        };
        let quality = opts
            .get("quality")
            .and_then(|v| v.as_str())
            .unwrap_or("Best available")
            .to_string();
        notify("DownMan — confirm media", &name);
        if let Ok(mut pending_items) = pending().lock() {
            pending_items.push(json!({
                "id": id,
                "url": first.url,
                "kind": "media",
                "mediaCandidates": candidates,
                "mediaElem": options.elem,
                "filename": name,
                "size": "0",
                "category": category,
                "quality": quality,
                "format": options.format,
                "referer": options.referer,
                "cookies": options.cookies,
                "subs": options.subs,
                "sponsorblock": options.sponsorblock,
                "profileId": options.profile.id,
                "profile": options.profile,
                "status": "ready"
            }));
        }
        focus_main();
        return Ok(id);
    }
    start_media_candidates(candidates, options)
}

struct EngineProc(#[allow(dead_code)] Mutex<Option<Child>>);

fn terminate_owned_process_groups() {
    if let Ok(transfers) = auth_transfers().lock() {
        for control in transfers.values() {
            control.cancelled.store(true, Ordering::Relaxed);
        }
    }
    let mut pids: HashSet<u32> = site_processes()
        .lock()
        .map(|processes| processes.values().copied().collect())
        .unwrap_or_default();
    if let Ok(aux) = aux_processes().lock() {
        pids.extend(aux.iter().copied());
    }
    pids.extend(collections::process_ids());
    for pid in &pids {
        let _ = Command::new("kill")
            .args(["-TERM", "--", &format!("-{pid}")])
            .status();
    }
    if !pids.is_empty() {
        std::thread::sleep(Duration::from_millis(100));
        for pid in pids {
            let _ = Command::new("kill")
                .args(["-KILL", "--", &format!("-{pid}")])
                .status();
        }
    }
    release_inhibitor();
}

fn stop_engine(app: &tauri::AppHandle) {
    terminate_owned_process_groups();
    if let Some(client) = ARIA2.get() {
        let _ = tauri::async_runtime::block_on(client.save_session());
        let _ = tauri::async_runtime::block_on(client.shutdown());
    }
    if let Some(engine) = app.try_state::<EngineProc>()
        && let Ok(mut guard) = engine.0.lock()
        && let Some(mut child) = guard.take()
    {
        for _ in 0..20 {
            if child.try_wait().ok().flatten().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn client() -> Result<&'static Aria2, String> {
    ARIA2.get().ok_or_else(|| "aria2 not started".into())
}

fn random_secret() -> String {
    let mut rng = rand::rng();
    (0..32)
        .map(|_| char::from(rng.random_range(b'a'..=b'z')))
        .collect()
}

#[tauri::command]
fn list_download_profiles() -> Result<Vec<DownloadProfile>, String> {
    profiles::list(&state_dir())
}

#[tauri::command]
fn active_download_profile() -> Result<DownloadProfile, String> {
    profiles::active(&state_dir())
}

#[tauri::command]
fn save_download_profile(profile: DownloadProfile) -> Result<DownloadProfile, String> {
    media_policy::ensure_valid(&profile)?;
    profiles::upsert(&state_dir(), profile)
}

#[tauri::command]
fn media_policy_validate(profile: DownloadProfile) -> media_policy::PolicyValidation {
    media_policy::validate(&profile)
}

#[tauri::command]
fn extractor_archive_status() -> Result<archive::ArchiveStatus, String> {
    archive::status(&state_dir())
}

#[tauri::command]
fn extractor_archive_export(path: String) -> Result<u64, String> {
    if path.trim().is_empty() {
        return Err("choose an archive export path".into());
    }
    archive::export_ytdlp(&state_dir(), std::path::Path::new(path.trim()))
}

#[tauri::command]
fn archive_export_m3u(path: String) -> Result<u64, String> {
    if path.trim().is_empty() {
        return Err("choose an M3U export path".into());
    }
    archive::export_m3u(&state_dir(), std::path::Path::new(path.trim()))
}

async fn preflight_context(
    profile: &DownloadProfile,
    input_urls: &[String],
    estimate_sizes: bool,
) -> preflight::PreflightContext {
    let mut existing_urls = HashSet::new();
    if let Some(client) = ARIA2.get() {
        for tasks in [
            client.tell_active().await,
            client.tell_waiting().await,
            client.tell_stopped().await,
        ]
        .into_iter()
        .flatten()
        {
            existing_urls.extend(
                tasks
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(url_of_task)
                    .filter(|url| !url.is_empty()),
            );
        }
    }
    if let Ok(items) = history().lock() {
        existing_urls.extend(items.iter().map(url_of_task).filter(|url| !url.is_empty()));
    }
    if let Ok(items) = site_jobs().lock() {
        existing_urls.extend(items.iter().map(url_of_task).filter(|url| !url.is_empty()));
    }
    let archived_urls = archive::canonical_urls(&state_dir()).unwrap_or_default();
    let mut conflict_paths = HashMap::new();
    for raw_url in input_urls {
        let Ok(url) = preflight::normalize_url(raw_url) else {
            continue;
        };
        if preflight::classify(&url) != "direct" {
            continue;
        }
        let filename = url_filename(&url);
        let default = if ORGANIZE.load(Ordering::Relaxed) {
            category_of(&filename).1
        } else {
            download_dir()
        };
        let path = media_policy::output_dir(profile, &default).join(&filename);
        if path.exists() {
            conflict_paths.insert(url, path.display().to_string());
        }
    }
    let speed_bytes_per_second = profile
        .max_download_limit
        .trim()
        .strip_suffix(['K', 'k'])
        .and_then(|value| value.parse::<f64>().ok())
        .map(|value| (value * 1024.0) as u64)
        .or_else(|| {
            profile
                .max_download_limit
                .trim()
                .strip_suffix(['M', 'm'])
                .and_then(|value| value.parse::<f64>().ok())
                .map(|value| (value * 1024.0 * 1024.0) as u64)
        })
        .unwrap_or(0);
    preflight::PreflightContext {
        profile_id: profile.id.clone(),
        existing_urls,
        archived_urls,
        conflict_paths,
        estimate_sizes,
        speed_bytes_per_second,
    }
}

#[tauri::command]
async fn preflight_batch(
    urls: Vec<String>,
    profile_id: Option<String>,
    estimate_sizes: Option<bool>,
) -> Result<preflight::PreflightPage, String> {
    let profile = resolve_download_profile(profile_id.as_deref())?;
    let context = preflight_context(&profile, &urls, estimate_sizes.unwrap_or(false)).await;
    preflight::create(&state_dir(), urls, context).await
}

#[tauri::command]
fn preflight_get(
    id: String,
    offset: u32,
    limit: u32,
    filter: Option<String>,
) -> Result<preflight::PreflightPage, String> {
    preflight::page(&state_dir(), &id, offset, limit, filter.as_deref())
}

#[tauri::command]
fn preflight_select(id: String, indices: Vec<u32>, selected: bool) -> Result<u32, String> {
    preflight::set_selected(&state_dir(), &id, &indices, selected)
}

async fn commit_preflight_item(
    item: &preflight::PreflightItem,
    profile: &DownloadProfile,
) -> Result<(), String> {
    if item.kind == "media" {
        start_site_download(
            item.url.clone(),
            MediaDownloadOptions {
                format: String::new(),
                referer: None,
                cookies: None,
                subs: false,
                sponsorblock: false,
                out_dir: None,
                out_name: None,
                elem: None,
                paused: false,
                profile: profile.clone(),
            },
        )?;
        return Ok(());
    }
    add_download(vec![item.url.clone()], json!({ "dmProfileId": profile.id }))
        .await
        .map(|_| ())
}

#[tauri::command]
async fn preflight_commit(id: String) -> Result<Value, String> {
    let profile_id = preflight::profile_id(&state_dir(), &id)?;
    let profile = resolve_download_profile(Some(&profile_id))?;
    let items = preflight::selected_items(&state_dir(), &id)?;
    if items.is_empty() {
        return Err("select at least one accepted URL".into());
    }
    let mut added = 0u32;
    let mut failed = 0u32;
    for item in items {
        match commit_preflight_item(&item, &profile).await {
            Ok(()) => {
                added += 1;
                preflight::mark_commit(&state_dir(), &id, item.index, "complete", "")?;
            }
            Err(error) => {
                failed += 1;
                preflight::mark_commit(&state_dir(), &id, item.index, "error", &error)?;
            }
        }
    }
    Ok(json!({ "added": added, "failed": failed }))
}

#[tauri::command]
fn set_active_download_profile(id: String) -> Result<DownloadProfile, String> {
    profiles::set_active(&state_dir(), &id)
}

#[tauri::command]
fn delete_download_profile(id: String) -> Result<(), String> {
    profiles::delete(&state_dir(), &id)
}

fn collection_extractor(cookies_browser: Option<String>) -> collections::ExtractorConfig {
    collections::ExtractorConfig {
        binary: ytdlp_bin(),
        path: augmented_path(),
        js_runtime: js_runtime().map(String::from),
        cookies_browser,
    }
}

#[tauri::command]
fn collection_inspect_start(
    source_url: String,
    profile_id: Option<String>,
    page_size: Option<u32>,
    cookies_browser: Option<String>,
) -> Result<collections::CollectionSession, String> {
    let profile = resolve_download_profile(profile_id.as_deref())?;
    collections::start(
        state_dir(),
        source_url,
        profile.id,
        page_size,
        collection_extractor(cookies_browser),
    )
}

#[tauri::command]
fn collection_inspect_page(
    id: String,
    offset: u32,
    limit: u32,
    query: Option<String>,
    filter: Option<String>,
) -> Result<collections::CollectionPage, String> {
    collections::page(
        &state_dir(),
        &id,
        offset,
        limit,
        query.as_deref(),
        filter.as_deref(),
    )
}

#[tauri::command]
fn collection_select_items(id: String, indices: Vec<u32>, selected: bool) -> Result<u32, String> {
    collections::select(&state_dir(), &id, &indices, selected)
}

enum CollectionMediaOutcome {
    Complete(String),
    Error,
    Cancelled,
}

fn job_output_path(job: &Value) -> String {
    job.get("files")
        .and_then(|files| files.get(0))
        .and_then(|file| file.get("path"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn collection_media_outcome(collection_id: &str, gid: &str) -> CollectionMediaOutcome {
    loop {
        if collections::cancelled(&state_dir(), collection_id).unwrap_or(true) {
            if let Ok(mut cancelled) = site_cancelled().lock() {
                cancelled.insert(gid.to_string());
            }
            let _ = signal_site_process(gid, "KILL");
            return CollectionMediaOutcome::Cancelled;
        }
        let job = site_jobs().lock().ok().and_then(|jobs| {
            jobs.iter()
                .find(|job| job.get("gid").and_then(Value::as_str) == Some(gid))
                .cloned()
        });
        match job
            .as_ref()
            .and_then(|job| job.get("status"))
            .and_then(Value::as_str)
        {
            Some("complete") => {
                return CollectionMediaOutcome::Complete(
                    job.as_ref().map(job_output_path).unwrap_or_default(),
                );
            }
            Some("error") => return CollectionMediaOutcome::Error,
            Some(_) => {}
            None => {
                let completed = history().lock().ok().and_then(|items| {
                    items
                        .iter()
                        .find(|item| item.get("gid").and_then(Value::as_str) == Some(gid))
                        .cloned()
                });
                if let Some(completed) = completed {
                    return CollectionMediaOutcome::Complete(job_output_path(&completed));
                }
                let running = site_processes()
                    .lock()
                    .map(|processes| processes.contains_key(gid))
                    .unwrap_or(false);
                if !running {
                    return CollectionMediaOutcome::Error;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn standalone_media_outcome(gid: &str) -> CollectionMediaOutcome {
    loop {
        let job = site_jobs().lock().ok().and_then(|jobs| {
            jobs.iter()
                .find(|job| job.get("gid").and_then(Value::as_str) == Some(gid))
                .cloned()
        });
        match job
            .as_ref()
            .and_then(|job| job.get("status"))
            .and_then(Value::as_str)
        {
            Some("complete") => {
                return CollectionMediaOutcome::Complete(
                    job.as_ref().map(job_output_path).unwrap_or_default(),
                );
            }
            Some("error") => return CollectionMediaOutcome::Error,
            Some(_) => {}
            None => {
                if let Some(completed) = history().lock().ok().and_then(|items| {
                    items
                        .iter()
                        .find(|item| item.get("gid").and_then(Value::as_str) == Some(gid))
                        .cloned()
                }) {
                    return CollectionMediaOutcome::Complete(job_output_path(&completed));
                }
                let running = site_processes()
                    .lock()
                    .map(|processes| processes.contains_key(gid))
                    .unwrap_or(false);
                if !running {
                    return CollectionMediaOutcome::Error;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn download_media_identity(
    extractor: String,
    media_id: String,
    url: String,
    title: String,
    profile: DownloadProfile,
    cookies_browser: Option<String>,
) -> bool {
    let state = state_dir();
    if archive::contains(&state, &extractor, &media_id, &url).unwrap_or(false) {
        return true;
    }
    let Ok(gid) = start_site_download(
        url.clone(),
        MediaDownloadOptions {
            format: String::new(),
            referer: None,
            cookies: cookies_browser,
            subs: false,
            sponsorblock: false,
            out_dir: None,
            out_name: None,
            elem: None,
            paused: false,
            profile,
        },
    ) else {
        return false;
    };
    let CollectionMediaOutcome::Complete(file_path) = standalone_media_outcome(&gid) else {
        return false;
    };
    archive::record(
        &state,
        &archive::ArchiveRecord {
            extractor,
            media_id,
            canonical_url: url.clone(),
            title,
            source_url: url,
            file_path,
        },
    )
    .is_ok()
}

fn run_collection_enqueue(
    id: String,
    items: Vec<collections::CollectionItem>,
    profile: DownloadProfile,
) {
    let state = state_dir();
    let mut cancelled = false;
    for item in items {
        if collections::cancelled(&state, &id).unwrap_or(true) {
            cancelled = true;
            break;
        }
        if archive::contains(&state, &item.extractor, &item.media_id, &item.url).unwrap_or(false) {
            let _ = collections::mark_archived(&state, &id, item.index);
            continue;
        }
        let _ = collections::mark_enqueue_item(&state, &id, item.index, "active");
        let result = start_site_download(
            item.url.clone(),
            MediaDownloadOptions {
                format: String::new(),
                referer: None,
                cookies: None,
                subs: false,
                sponsorblock: false,
                out_dir: None,
                out_name: None,
                elem: None,
                paused: false,
                profile: profile.clone(),
            },
        );
        let outcome = match result {
            Ok(gid) => {
                if let Ok(mut jobs) = collection_active_jobs().lock() {
                    jobs.insert(id.clone(), gid.clone());
                }
                let outcome = collection_media_outcome(&id, &gid);
                if let Ok(mut jobs) = collection_active_jobs().lock() {
                    jobs.remove(&id);
                }
                outcome
            }
            Err(_) => CollectionMediaOutcome::Error,
        };
        match outcome {
            CollectionMediaOutcome::Complete(file_path) => {
                let archived = archive::record(
                    &state,
                    &archive::ArchiveRecord {
                        extractor: item.extractor,
                        media_id: item.media_id,
                        canonical_url: item.url.clone(),
                        title: item.title,
                        source_url: item.url,
                        file_path,
                    },
                );
                let _ = collections::mark_enqueue_item(
                    &state,
                    &id,
                    item.index,
                    if archived.is_ok() {
                        "complete"
                    } else {
                        "error"
                    },
                );
            }
            CollectionMediaOutcome::Error => {
                let _ = collections::mark_enqueue_item(&state, &id, item.index, "error");
            }
            CollectionMediaOutcome::Cancelled => {
                let _ = collections::mark_enqueue_item(&state, &id, item.index, "cancelled");
                cancelled = true;
                break;
            }
        }
    }
    let _ = collections::finish_enqueue(&state, &id, cancelled);
}

#[tauri::command]
fn collection_enqueue_selected(
    id: String,
    profile_id: Option<String>,
    queue_id: Option<String>,
) -> Result<Value, String> {
    let mut profile = resolve_download_profile(profile_id.as_deref())?;
    if let Some(queue_id) = queue_id
        .as_deref()
        .map(str::trim)
        .filter(|queue_id| !queue_id.is_empty())
    {
        let known = queues()
            .lock()
            .map(|data| queue_ids(&data))
            .map_err(|_| "queue settings unavailable")?;
        if !known.contains(queue_id) {
            return Err("queue does not exist".into());
        }
        profile.queue_id = queue_id.to_string();
    }
    let items = collections::selected_items(&state_dir(), &id)?;
    collections::begin_enqueue(&state_dir(), &id, &profile.id)?;
    let count = items.len();
    let worker_id = id.clone();
    std::thread::spawn(move || run_collection_enqueue(worker_id, items, profile));
    Ok(json!({ "id": id, "queued": count }))
}

#[tauri::command]
fn collection_cancel(id: String) -> Result<(), String> {
    collections::cancel(&state_dir(), &id)?;
    let gid = collection_active_jobs()
        .lock()
        .ok()
        .and_then(|mut jobs| jobs.remove(&id));
    if let Some(gid) = gid {
        if let Ok(mut cancelled) = site_cancelled().lock() {
            cancelled.insert(gid.clone());
        }
        let _ = signal_site_process(&gid, "KILL");
        if let Ok(mut jobs) = site_jobs().lock() {
            jobs.retain(|job| job.get("gid").and_then(Value::as_str) != Some(&gid));
        }
    }
    Ok(())
}

fn poll_subscription(id: String, force: bool) -> Result<Value, String> {
    let Some(subscription) = subscriptions::claim(&state_dir(), &id, force)? else {
        return Err("subscription is already running or disabled".into());
    };
    let extractor = collection_extractor(
        (!subscription.cookies_browser.is_empty()).then(|| subscription.cookies_browser.clone()),
    );
    let process_id = format!("subscription-{}", subscription.id);
    let end = subscription.max_items_per_poll.clamp(1, 25);
    let result =
        collections::extract_flat_page(&subscription.source_url, 1, end, &process_id, &extractor);
    let outcome = match result {
        Ok(page) => subscriptions::ingest(&state_dir(), &subscription, &page.items),
        Err(error) => {
            subscriptions::finish(&state_dir(), &subscription, Some(&error))?;
            return Err(error);
        }
    };
    let ingest = match outcome {
        Ok(ingest) => ingest,
        Err(error) => {
            subscriptions::finish(&state_dir(), &subscription, Some(&error))?;
            return Err(error);
        }
    };
    subscriptions::finish(&state_dir(), &subscription, None)?;
    if ingest.review_count > 0 && subscription.notify {
        notify(
            "New followed media",
            &format!(
                "{} new item{} from {}",
                ingest.review_count,
                if ingest.review_count == 1 { "" } else { "s" },
                subscription.name
            ),
        );
    }
    let auto_queued = ingest.new_items.len();
    if auto_queued > 0 {
        let mut profile = resolve_download_profile(Some(&subscription.profile_id))?;
        if !subscription.live_policy_override.is_empty() {
            profile.live_policy = subscription.live_policy_override.clone();
        }
        let items = ingest.new_items;
        let cookies_browser = (!subscription.cookies_browser.is_empty())
            .then(|| subscription.cookies_browser.clone());
        std::thread::spawn(move || {
            for item in items {
                let _ = download_media_identity(
                    item.extractor,
                    item.media_id,
                    item.url,
                    item.title,
                    profile.clone(),
                    cookies_browser.clone(),
                );
            }
        });
    }
    if !subscription.m3u_target.trim().is_empty() {
        let _ = subscriptions::export_m3u(
            &state_dir(),
            &subscription.id,
            std::path::Path::new(subscription.m3u_target.trim()),
        );
    }
    Ok(json!({
        "reviewed": ingest.review_count,
        "autoQueued": auto_queued,
        "archived": ingest.skipped_archived
    }))
}

fn start_subscription_poller() {
    let _ = subscriptions::reset_running(&state_dir());
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(Duration::from_secs(30));
            if metered_now() == Some(true) {
                continue;
            }
            let due = subscriptions::due_ids(&state_dir(), now_ms() as u64).unwrap_or_default();
            for id in due {
                std::thread::spawn(move || {
                    if let Err(error) = poll_subscription(id, false) {
                        eprintln!("DownMan subscription poll: {error}");
                    }
                });
            }
        }
    });
}

#[tauri::command]
fn subscription_list() -> Result<Vec<subscriptions::Subscription>, String> {
    subscriptions::list(&state_dir())
}

#[tauri::command]
fn subscription_upsert(
    subscription: subscriptions::Subscription,
) -> Result<subscriptions::Subscription, String> {
    resolve_download_profile(Some(&subscription.profile_id))?;
    subscriptions::upsert(&state_dir(), subscription)
}

#[tauri::command]
fn subscription_delete(id: String) -> Result<(), String> {
    subscriptions::delete(&state_dir(), &id)
}

#[tauri::command]
async fn subscription_run_now(id: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || poll_subscription(id, true))
        .await
        .map_err(|error| format!("subscription poll worker failed: {error}"))?
}

#[tauri::command]
fn subscription_export_m3u(id: String, path: String) -> Result<u64, String> {
    if path.trim().is_empty() {
        return Err("choose an M3U export path".into());
    }
    subscriptions::export_m3u(&state_dir(), &id, std::path::Path::new(path.trim()))
}

#[tauri::command]
fn review_inbox_page(
    offset: u32,
    limit: u32,
    status: Option<String>,
) -> Result<subscriptions::ReviewPage, String> {
    subscriptions::review_page(&state_dir(), offset, limit, status.as_deref())
}

#[tauri::command]
fn review_inbox_select(ids: Vec<String>, selected: bool) -> Result<u32, String> {
    subscriptions::review_select(&state_dir(), &ids, selected)
}

#[tauri::command]
fn review_inbox_dismiss(ids: Vec<String>) -> Result<u32, String> {
    let mut changed = 0;
    for id in ids {
        subscriptions::mark_review(&state_dir(), &id, "dismissed")?;
        changed += 1;
    }
    Ok(changed)
}

#[tauri::command]
fn review_inbox_download(ids: Vec<String>) -> Result<Value, String> {
    let items = if ids.is_empty() {
        subscriptions::selected_review(&state_dir())?
    } else {
        subscriptions::review_items(&state_dir(), &ids)?
    };
    if items.is_empty() {
        return Err("select at least one review item".into());
    }
    let count = items.len();
    std::thread::spawn(move || {
        for item in items {
            let result = resolve_download_profile(Some(&item.profile_id)).map(|mut profile| {
                let subscription = subscriptions::get(&state_dir(), &item.subscription_id)
                    .ok()
                    .flatten();
                if let Some(source) = &subscription
                    && !source.live_policy_override.is_empty()
                {
                    profile.live_policy = source.live_policy_override.clone();
                }
                download_media_identity(
                    item.extractor,
                    item.media_id,
                    item.url,
                    item.title,
                    profile,
                    subscription.and_then(|source| {
                        (!source.cookies_browser.is_empty()).then_some(source.cookies_browser)
                    }),
                )
            });
            let status = if result == Ok(true) {
                "downloaded"
            } else {
                "error"
            };
            let _ = subscriptions::mark_review(&state_dir(), &item.id, status);
        }
    });
    Ok(json!({ "queued": count }))
}

#[tauri::command]
fn yt_search_start(
    query: String,
    page_size: Option<u32>,
    total_limit: Option<u32>,
    cookies_browser: Option<String>,
) -> Result<search::SearchSession, String> {
    search::start(
        state_dir(),
        query,
        page_size,
        total_limit,
        collection_extractor(cookies_browser),
    )
}

#[tauri::command]
fn yt_search_page(id: String, offset: u32, limit: u32) -> Result<search::SearchPage, String> {
    search::page(&state_dir(), &id, offset, limit)
}

#[tauri::command]
fn yt_search_select(id: String, indices: Vec<u32>, selected: bool) -> Result<u32, String> {
    search::select(&state_dir(), &id, &indices, selected)
}

#[tauri::command]
fn yt_search_cancel(id: String) -> Result<(), String> {
    search::cancel(&state_dir(), &id)
}

#[tauri::command]
fn yt_search_download(id: String, profile_id: Option<String>) -> Result<Value, String> {
    let profile = resolve_download_profile(profile_id.as_deref())?;
    let items = search::selected(&state_dir(), &id)?;
    if items.is_empty() {
        return Err("select at least one search result".into());
    }
    let count = items.len();
    std::thread::spawn(move || {
        for item in items {
            let _ = download_media_identity(
                item.extractor,
                item.media_id,
                item.url,
                item.title,
                profile.clone(),
                None,
            );
        }
    });
    Ok(json!({ "queued": count }))
}

fn start_engine() -> Result<Child, String> {
    let secret = random_secret();
    let port: u16 = 6810;
    let dir = download_dir();
    std::fs::create_dir_all(&dir).ok();

    // Never kill an arbitrary process that happens to use our port. Single-instance
    // startup prevents two normal DownMan engines; a genuine conflict is reported.
    let listener = std::net::TcpListener::bind(("127.0.0.1", port))
        .map_err(|_| format!("aria2 RPC port {port} is already in use"))?;
    drop(listener);

    // aria2c comes from the system `aria2` package (a declared dependency); we do NOT
    // bundle it, because that would collide with /usr/bin/aria2c owned by that package.
    let aria_bin = std::env::var("DOWNMAN_ARIA2").unwrap_or_else(|_| "aria2c".into());
    std::fs::create_dir_all(state_dir()).ok();
    let session = state_dir().join(".downman-session");
    let mut cmd = Command::new(aria_bin);
    cmd.arg("--enable-rpc")
        .arg("--rpc-listen-all=false")
        .arg(format!("--rpc-listen-port={port}"))
        .arg(format!("--rpc-secret={secret}"))
        .arg(format!("--stop-with-process={}", std::process::id()))
        .arg(format!("--dir={}", dir.display()))
        .arg("--continue=true")
        // Global, not per-download: a magnet's internally spawned real-torrent gid (via
        // --follow-torrent) doesn't reliably inherit a per-download allow-overwrite RPC
        // option, so a destination that already has a complete file but no .aria2 control
        // file (e.g. re-downloading something you already have) hard-cancels with
        // errorCode=13 instead of just restarting — and since aria2 discards that gid
        // instead of recording it as a normal error result, nothing can watch/heal it
        // after the fact. Setting this at startup covers every download uniformly.
        .arg("--allow-overwrite=true")
        .arg("--max-concurrent-downloads=5")
        .arg("--max-connection-per-server=16")
        .arg("--split=16")
        .arg("--min-split-size=1M")
        .arg("--seed-time=0")
        .arg("--bt-enable-lpd=true")
        .arg("--follow-torrent=true")
        .arg("--rpc-save-upload-metadata=true")
        .arg("--disable-ipv6=false")
        // Persist the task list so downloads survive an app restart.
        .arg(format!("--save-session={}", session.display()))
        .arg("--save-session-interval=15")
        .arg("--auto-save-interval=10");
    // Reload the previous session if one exists.
    if session.exists() {
        cmd.arg(format!("--input-file={}", session.display()));
    }
    let child = cmd
        .spawn()
        .map_err(|e| format!("failed to start aria2c: {e}"))?;

    ARIA2.set(Aria2::new(port, secret)).ok();
    Ok(child)
}

async fn start_authenticated_takeover(
    request: BrowserTakeoverRequest,
    negotiation_cancelled: Arc<AtomicBool>,
) -> Result<String, String> {
    let prepared = prepare_authenticated_takeover(request, negotiation_cancelled).await?;
    if ASK_BEFORE.load(Ordering::Relaxed) {
        let (id, filename) = queue_authenticated_confirmation(prepared)?;
        notify("DownMan — confirm authenticated download", &filename);
        focus_main();
        Ok(id)
    } else {
        start_prepared_authenticated_transfer(
            prepared,
            None,
            None,
            false,
            ORGANIZE.load(Ordering::Relaxed),
        )
        .await
    }
}

async fn handle_takeover_claim(value: Value) -> Value {
    let request: BrowserTakeoverRequest = match serde_json::from_value(value) {
        Ok(request) => request,
        Err(_) => {
            return json!({
                "ok": true,
                "outcome": "fallback",
                "reason": "browser takeover request was invalid"
            });
        }
    };
    if let Some(existing) = takeover_claims()
        .lock()
        .ok()
        .and_then(|claims| claims.get(&request.claim_id).cloned())
    {
        return takeover_claim_json(&existing);
    }
    let pending = TakeoverClaimState {
        outcome: "pending".into(),
        gid: String::new(),
        reason: String::new(),
        updated_at: Instant::now(),
        cancelled: Arc::new(AtomicBool::new(false)),
    };
    if let Ok(mut claims) = takeover_claims().lock() {
        claims.insert(request.claim_id.clone(), pending.clone());
    }
    let enabled = rules()
        .lock()
        .ok()
        .and_then(|rules| rules.get("authenticatedTakeover").and_then(Value::as_bool))
        .unwrap_or(false);
    let claim_id = request.claim_id.clone();
    let state = if !enabled {
        TakeoverClaimState {
            outcome: "fallback".into(),
            gid: String::new(),
            reason: "authenticated takeover is disabled".into(),
            updated_at: Instant::now(),
            cancelled: pending.cancelled.clone(),
        }
    } else {
        match start_authenticated_takeover(request, pending.cancelled.clone()).await {
            Ok(gid) if pending.cancelled.load(Ordering::Relaxed) => {
                cancel_pending(gid).await;
                TakeoverClaimState {
                    outcome: "cancelled".into(),
                    gid: String::new(),
                    reason: "browser resumed the original download".into(),
                    updated_at: Instant::now(),
                    cancelled: pending.cancelled.clone(),
                }
            }
            Ok(gid) => TakeoverClaimState {
                outcome: "accepted".into(),
                gid,
                reason: String::new(),
                updated_at: Instant::now(),
                cancelled: pending.cancelled.clone(),
            },
            Err(reason) => TakeoverClaimState {
                outcome: if pending.cancelled.load(Ordering::Relaxed) {
                    "cancelled".into()
                } else {
                    "fallback".into()
                },
                gid: String::new(),
                reason,
                updated_at: Instant::now(),
                cancelled: pending.cancelled.clone(),
            },
        }
    };
    if let Ok(mut claims) = takeover_claims().lock() {
        claims.insert(claim_id, state.clone());
    }
    takeover_claim_json(&state)
}

async fn bridge_task_path(gid: &str) -> Result<String, String> {
    if let Some(path) = history_path(gid) {
        return Ok(path);
    }
    if let Ok(jobs) = site_jobs().lock()
        && let Some(path) = jobs
            .iter()
            .find(|job| job.get("gid").and_then(Value::as_str) == Some(gid))
            .and_then(|job| job.get("files"))
            .and_then(|files| files.get(0))
            .and_then(|file| file.get("path"))
            .and_then(Value::as_str)
            .filter(|path| !path.is_empty())
    {
        return Ok(path.to_string());
    }
    client()?
        .tell_status(gid)
        .await
        .map_err(|error| error.to_string())?
        .get("files")
        .and_then(|files| files.get(0))
        .and_then(|file| file.get("path"))
        .and_then(Value::as_str)
        .filter(|path| !path.is_empty())
        .map(String::from)
        .ok_or_else(|| "download path is unavailable".to_string())
}

async fn run_bridge_action(action: &str, gid: String) -> Result<(), String> {
    if gid.trim().is_empty() {
        return Err("download id is required".into());
    }
    match action {
        "pause" => pause(gid).await,
        "resume" => resume(gid).await,
        "retry" => retry_download(gid, None).await.map(|_| ()),
        "open" => open_path(bridge_task_path(&gid).await?),
        "reveal" => reveal_path(bridge_task_path(&gid).await?),
        _ => Err("unsupported bridge action".into()),
    }
}

fn handle_bridge_add(value: &Value) -> bool {
    let mut ok = false;
    let kind = value.get("kind").and_then(Value::as_str).unwrap_or("");
    let uris: Vec<String> = value
        .get("uris")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(|value| value.as_str().map(unwrap_media_url))
                .collect()
        })
        .unwrap_or_default();
    let options = value.get("options").cloned().unwrap_or(json!({}));
    let profile = resolve_download_profile(options.get("profileId").and_then(Value::as_str))
        .unwrap_or_default();
    let url = uris.first().cloned().unwrap_or_default();
    let format = options
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or("best")
        .to_string();
    let referer = options
        .get("referer")
        .and_then(Value::as_str)
        .map(String::from);
    let cookies = options
        .get("cookies")
        .and_then(Value::as_str)
        .map(String::from);
    let element = options.get("elem").and_then(Value::as_str);
    let has_stream = options
        .get("hasStream")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let browser_filename = options
        .get("filename")
        .and_then(Value::as_str)
        .and_then(|name| name.rsplit(['/', '\\']).next())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| {
            output_filename_with_content_type(
                name,
                options.get("contentType").and_then(Value::as_str),
            )
        });
    let routing = if kind == "browser" {
        Routing::just(Route::Aria2)
    } else {
        tauri::async_runtime::block_on(decide_route(
            &url,
            kind,
            element,
            has_stream,
            None,
            referer.as_deref(),
        ))
    };

    if routing.route == Route::Ytdlp && !url.is_empty() {
        let subtitles = options
            .get("subs")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let sponsorblock = options
            .get("sponsorblock")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let prompt = value.get("prompt").and_then(Value::as_bool).unwrap_or(true);
        if prompt && ASK_BEFORE.load(Ordering::Relaxed) {
            let id = format!("pend-{}", now_ms());
            let title = options
                .get("title")
                .and_then(Value::as_str)
                .filter(|title| !title.is_empty())
                .map(String::from);
            let quality = options
                .get("quality")
                .and_then(Value::as_str)
                .unwrap_or(format.as_str())
                .to_string();
            let name = title.unwrap_or_else(|| url_filename(&url));
            notify("DownMan — confirm video", &name);
            if let Ok(mut pending) = pending().lock() {
                pending.push(json!({
                    "id": id, "url": url, "kind": "site",
                    "filename": name, "size": "0", "category": "Video",
                    "quality": quality, "format": format,
                    "referer": referer, "cookies": cookies,
                    "subs": subtitles, "sponsorblock": sponsorblock,
                    "profileId": profile.id, "profile": profile,
                    "status": "ready"
                }));
            }
            focus_main();
        } else {
            let _ = start_site_download(
                url,
                MediaDownloadOptions {
                    format,
                    referer,
                    cookies,
                    subs: subtitles,
                    sponsorblock,
                    out_dir: None,
                    out_name: None,
                    elem: None,
                    paused: false,
                    profile,
                },
            );
        }
        ok = true;
    } else {
        let prompt = value.get("prompt").and_then(Value::as_bool).unwrap_or(true);
        let is_magnet = url.starts_with("magnet:");
        let is_torrent_url = url
            .split(['?', '#'])
            .next()
            .unwrap_or("")
            .ends_with(".torrent");
        let promptable = prompt
            && ASK_BEFORE.load(Ordering::Relaxed)
            && uris.len() == 1
            && url.starts_with("http")
            && !is_magnet
            && !is_torrent_url;
        if promptable {
            let id = format!("pend-{}", now_ms());
            let filename = browser_filename
                .clone()
                .unwrap_or_else(|| filename_with_ext(&url, routing.ctype.as_deref()));
            let category = category_of(&filename).0;
            notify("DownMan — confirm download", &filename);
            if let Ok(mut pending) = pending().lock() {
                pending.push(json!({
                    "id": id, "url": url, "filename": filename,
                    "size": "0", "category": category,
                    "referer": referer, "status": "probing"
                }));
            }
            focus_main();
            let pending_id = id.clone();
            let probe_url_value = url.clone();
            let probe_referer = referer.clone();
            tauri::async_runtime::spawn(async move {
                let (filename, size) = probe_url(probe_url_value, probe_referer).await;
                update_pending(&pending_id, |pending| {
                    pending["size"] = json!(size.to_string());
                    if let Some(filename) = filename
                        && !filename.trim().is_empty()
                    {
                        pending["category"] = json!(category_of(&filename).0);
                        pending["filename"] = json!(filename);
                    }
                    pending["status"] = json!("ready");
                });
            });
            ok = true;
        } else if is_torrent_url && !url.is_empty() {
            // The browser observed its own native download of this .torrent file and
            // handed off the source URL (not the bytes) via its takeover mechanism.
            // Fetch it ourselves so it gets the same local preview/duplicate-check/
            // confirm treatment as a dropped or launched .torrent file, instead of
            // blindly asking aria2 to add the bare URL (which skipped both).
            ok = fetch_and_add_torrent_url(&url, referer.clone());
        } else if is_magnet && !url.is_empty() {
            // Not currently reachable from the extension (it never intercepts magnet:
            // links), but kept consistent with every other magnet entry point rather
            // than silently bypassing the duplicate check if that ever changes.
            let magnet_url = url.clone();
            ok = tauri::async_runtime::block_on(add_download(vec![magnet_url], json!({}))).is_ok();
        } else if let Some(client) = ARIA2.get() {
            let mut aria_options = serde_json::Map::new();
            if let Some(referer) = options.get("referer") {
                aria_options.insert("referer".into(), referer.clone());
            }
            let direct_file = url.starts_with("http") && !is_magnet;
            if direct_file {
                let filename = browser_filename
                    .clone()
                    .unwrap_or_else(|| filename_with_ext(&url, routing.ctype.as_deref()));
                let destination_dir = if ORGANIZE.load(Ordering::Relaxed) {
                    category_of(&filename).1
                } else {
                    download_dir()
                };
                let output_name = unique_out(&destination_dir, &filename);
                aria_options.insert("dir".into(), json!(destination_dir.display().to_string()));
                aria_options.insert("out".into(), json!(output_name));
            }
            let result =
                tauri::async_runtime::block_on(client.add_uri(uris, Value::Object(aria_options)));
            if let Ok(gid) = &result {
                mark_download_added(gid);
                if direct_file && let Ok(mut explicit_destinations) = no_organize().lock() {
                    explicit_destinations.insert(gid.clone());
                }
            }
            ok = result.is_ok();
        }
    }
    ok
}

/// Fetch a `.torrent` URL ourselves (rather than handing the bare URL to aria2) so a
/// browser-observed torrent download gets the same local preview/duplicate-check/
/// confirm treatment as a dropped or launched `.torrent` file.
fn fetch_and_add_torrent_url(url: &str, referer: Option<String>) -> bool {
    let Ok(http) = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
    else {
        return false;
    };
    let mut request = http.get(url);
    if let Some(referer) = referer.filter(|value| !value.is_empty()) {
        request = request.header(reqwest::header::REFERER, referer);
    }
    let Ok(bytes) = request.send().and_then(|response| response.bytes()) else {
        report_launch_add_error("Could not download the .torrent file.");
        return false;
    };
    use base64::Engine as _;
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    match tauri::async_runtime::block_on(add_torrent(data, json!({}))) {
        Ok(_) => true,
        Err(error) => {
            report_launch_add_error(&error);
            false
        }
    }
}

fn handle_bridge_get(path: &str) -> Option<BridgeReply> {
    match path {
        "/rules" => Some(BridgeReply::json_text(
            rules()
                .lock()
                .map(|rules| rules.to_string())
                .unwrap_or_else(|_| "{}".into()),
        )),
        "/list" => Some(BridgeReply::json(remote_list_json())),
        "/takeover/diagnostics" => {
            let events = takeover_diagnostics()
                .lock()
                .map(|events| events.iter().cloned().collect::<Vec<_>>())
                .unwrap_or_default();
            Some(BridgeReply::json(json!({ "events": events })))
        }
        _ => None,
    }
}

fn bridge_request_url(value: &Value) -> String {
    value
        .get("url")
        .and_then(Value::as_str)
        .or_else(|| {
            value
                .get("uris")
                .and_then(Value::as_array)
                .and_then(|uris| uris.first())
                .and_then(Value::as_str)
        })
        .unwrap_or("")
        .to_string()
}

fn handle_bridge_rules(value: &Value) -> BridgeReply {
    if let Some(enabled) = value.get("enabled").and_then(Value::as_bool)
        && let Ok(mut current) = rules().lock()
    {
        current["enabled"] = json!(enabled);
    }
    if let Some(enabled) = value.get("authenticatedTakeover").and_then(Value::as_bool)
        && let Ok(mut current) = rules().lock()
    {
        current["authenticatedTakeover"] = json!(enabled);
    }
    save_rules();
    BridgeReply::json_text(
        rules()
            .lock()
            .map(|rules| rules.to_string())
            .unwrap_or_else(|_| "{}".into()),
    )
}

fn handle_bridge_grab(value: &Value) -> BridgeReply {
    let url = bridge_request_url(value);
    if !url.is_empty() {
        let reported: Vec<String> = value
            .get("urls")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_default();
        let grab_id = adopt_page_files(&url, reported);
        if let Ok(mut request) = grab_request().lock() {
            *request = Some(json!({ "url": url, "grabId": grab_id }));
        }
        focus_main();
    }
    BridgeReply::plain("{\"ok\":true}")
}

fn handle_bridge_formats(value: &Value) -> BridgeReply {
    let url = bridge_request_url(value);
    let options = value.get("options").cloned().unwrap_or(json!({}));
    let referer = options
        .get("referer")
        .and_then(Value::as_str)
        .map(String::from)
        .or_else(|| {
            value
                .get("referer")
                .and_then(Value::as_str)
                .map(String::from)
        });
    let cookies = options
        .get("cookies")
        .and_then(Value::as_str)
        .map(String::from)
        .or_else(|| {
            value
                .get("cookies")
                .and_then(Value::as_str)
                .map(String::from)
        });
    let output = match fetch_formats(url, referer, cookies) {
        Ok(formats) => formats.to_string(),
        Err(error) => json!({ "error": error }).to_string(),
    };
    BridgeReply::json_text(output)
}

fn handle_bridge_local(value: &Value) -> BridgeReply {
    let path = value
        .get("paths")
        .and_then(Value::as_array)
        .and_then(|paths| paths.first())
        .and_then(Value::as_str)
        .unwrap_or("");
    let source_url = value.get("sourceUrl").and_then(Value::as_str).unwrap_or("");
    let result = if ASK_BEFORE.load(Ordering::Relaxed) {
        queue_browser_file(path, source_url)
    } else {
        import_browser_file(path, source_url, None, None)
    };
    BridgeReply::json(match result {
        Ok(gid) => json!({ "ok": true, "gid": gid }),
        Err(error) => json!({ "ok": false, "error": error }),
    })
}

fn handle_bridge_media(value: &Value) -> BridgeReply {
    BridgeReply::json(match handle_media_bridge(value) {
        Ok(_) => json!({ "ok": true }),
        Err(error) => json!({ "ok": false, "error": error }),
    })
}

fn handle_bridge_post(path: &str, value: Value) -> BridgeReply {
    match path {
        "/takeover/event" => {
            record_takeover_diagnostic(&value);
            BridgeReply::json(json!({ "ok": true }))
        }
        "/takeover/status" => {
            let claim_id = value.get("claimId").and_then(Value::as_str).unwrap_or("");
            BridgeReply::json(takeover_claim_status(claim_id))
        }
        "/takeover/cancel" => {
            let claim_id = value.get("claimId").and_then(Value::as_str).unwrap_or("");
            BridgeReply::json(tauri::async_runtime::block_on(cancel_takeover_claim(
                claim_id,
            )))
        }
        "/takeover" => {
            BridgeReply::json(tauri::async_runtime::block_on(handle_takeover_claim(value)))
        }
        "/action" => {
            let action = value.get("action").and_then(Value::as_str).unwrap_or("");
            let gid = value
                .get("gid")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            match tauri::async_runtime::block_on(run_bridge_action(action, gid)) {
                Ok(()) => BridgeReply::json(json!({ "ok": true })),
                Err(error) => {
                    BridgeReply::json(json!({ "ok": false, "error": error })).with_status(400)
                }
            }
        }
        "/rules" => handle_bridge_rules(&value),
        "/grab" => handle_bridge_grab(&value),
        "/formats" => handle_bridge_formats(&value),
        // A second launch (magnet link clicked, .torrent/.metalink opened) found this
        // instance already running and forwarded its args here instead of starting a
        // competing process — see acquire_single_instance_lock's caller in run().
        "/launch-args" => {
            let args: Vec<String> = value
                .get("args")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default();
            handle_launch_args(args);
            BridgeReply::json(json!({ "ok": true }))
        }
        "/add" if value.get("kind").and_then(Value::as_str) == Some("local") => {
            handle_bridge_local(&value)
        }
        "/add" if value.get("kind").and_then(Value::as_str) == Some("media") => {
            handle_bridge_media(&value)
        }
        "/add" => {
            if handle_bridge_add(&value) {
                BridgeReply::plain("{\"ok\":true}")
            } else {
                BridgeReply::plain("{\"ok\":false}")
            }
        }
        _ => BridgeReply::plain("{\"ok\":false,\"error\":\"not found\"}").with_status(404),
    }
}

/// Local HTTP bridge so browser extensions can POST downloads to DownMan.
fn start_bridge() {
    browser_bridge::start_bridge(handle_bridge_get, handle_bridge_post);
}

#[tauri::command]
async fn add_download(uris: Vec<String>, options: Value) -> Result<String, String> {
    let mut opts = options.as_object().cloned().unwrap_or_default();
    let profile_id = opts
        .remove("dmProfileId")
        .and_then(|value| value.as_str().map(String::from));
    let profile = resolve_download_profile(profile_id.as_deref())?;
    media_policy::apply_aria2_options(&profile, &mut opts, &download_dir());
    let url0 = uris.first().cloned().unwrap_or_default();
    // Magnets / .torrent links land in a dedicated Torrents folder.
    let is_torrent = url0.starts_with("magnet:")
        || url0
            .split(['?', '#'])
            .next()
            .unwrap_or("")
            .ends_with(".torrent");
    // Same "have I already got this?" check add_torrent does for .torrent files —
    // magnets carry their infohash right in the URI, no parsing needed. Peek at
    // dmForce here (don't remove yet — the direct_file conflict check below also
    // reads it; it's stripped once, near the bottom, after both checks ran).
    let dm_force = opts.contains_key("dmForce");
    if url0.starts_with("magnet:")
        && !dm_force
        && let Some(hash) = torrent_meta::magnet_info_hash(&url0)
        && let Some(duplicate) = find_torrent_duplicate(&hash, None).await
    {
        return Err(format!(
            "torrent-duplicate:{}",
            serde_json::to_string(&duplicate).unwrap_or_default()
        ));
    }
    if is_torrent && !opts.contains_key("dir") {
        let tdir = download_dir().join("Torrents");
        std::fs::create_dir_all(&tdir).ok();
        opts.insert("dir".into(), json!(tdir.display().to_string()));
    }
    // Single ordinary http file: assign a unique name in its final folder.
    let direct_file = uris.len() == 1 && url0.starts_with("http") && !opts.contains_key("out");
    if direct_file {
        let fname = url_filename(&url0);
        let tdir = opts
            .get("dir")
            .and_then(|value| value.as_str())
            .filter(|value| !value.trim().is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                if ORGANIZE.load(Ordering::Relaxed) {
                    category_of(&fname).1
                } else {
                    download_dir()
                }
            });
        let existing = tdir.join(&fname);
        // File-exists conflict — return a typed error so the frontend can prompt.
        if existing.exists() && !opts.contains_key("dmForce") {
            let size = std::fs::metadata(&existing).map(|m| m.len()).unwrap_or(0);
            return Err(format!("conflict:{}:{}", existing.display(), size));
        }
        let out = unique_out(&tdir, &fname);
        opts.insert("dir".into(), json!(tdir.display().to_string()));
        opts.insert("out".into(), json!(out));
    }
    // Extract caller-supplied expected checksum (not sent to aria2 directly here;
    // we store it in DL_META and aria2 uses its own --checksum flag format).
    let user_checksum = opts
        .remove("dmChecksum")
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .unwrap_or_default();
    let _force_flag = opts.remove("dmForce"); // already consumed above in the conflict check
    let gid = client()?
        .add_uri(uris, Value::Object(opts))
        .await
        .map_err(|e| e.to_string())?;
    mark_download_added(&gid);
    attach_profile_snapshot(&gid, &profile);
    assign_profile_queue(&url0, &profile);
    if direct_file && let Ok(mut s) = no_organize().lock() {
        s.insert(gid.clone());
    }
    // Persist metadata for this download.
    if !user_checksum.is_empty() {
        if let Ok(mut m) = dl_meta().lock() {
            let e = m.entry(gid.clone()).or_default();
            e.checksum = user_checksum;
            e.verify = "pending".into();
        }
        save_dl_meta();
    }
    Ok(gid)
}

#[tauri::command]
async fn pause(gid: String) -> Result<(), String> {
    set_scheduler_pause_owner(&gid, false);
    if gid.starts_with("site-") {
        signal_site_process(&gid, "STOP")?;
        update_site_job(&gid, |job| job["status"] = json!("paused"));
        return Ok(());
    }
    client()?.pause(&gid).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn resume(gid: String) -> Result<(), String> {
    set_scheduler_pause_owner(&gid, false);
    if gid.starts_with("site-") {
        signal_site_process(&gid, "CONT")?;
        update_site_job(&gid, |job| job["status"] = json!("active"));
        return Ok(());
    }
    client()?.unpause(&gid).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn pause_all() -> Result<(), String> {
    let owned = scheduler_paused()
        .lock()
        .map(|paused| paused.iter().cloned().collect::<Vec<_>>())
        .unwrap_or_default();
    for gid in owned {
        set_scheduler_pause_owner(&gid, false);
    }
    let aria_result = client()?.pause_all().await.map_err(|e| e.to_string());
    let site_result = signal_all_site_processes("STOP", "active", "paused");
    aria_result.and(site_result)
}

#[tauri::command]
async fn resume_all() -> Result<(), String> {
    let owned = scheduler_paused()
        .lock()
        .map(|paused| paused.iter().cloned().collect::<Vec<_>>())
        .unwrap_or_default();
    for gid in owned {
        set_scheduler_pause_owner(&gid, false);
    }
    let aria_result = client()?.unpause_all().await.map_err(|e| e.to_string());
    let site_result = signal_all_site_processes("CONT", "paused", "active");
    aria_result.and(site_result)
}

#[tauri::command]
async fn organize(gid: String) -> Result<String, String> {
    let st = client()?
        .tell_status(&gid)
        .await
        .map_err(|e| e.to_string())?;
    let path = st
        .get("files")
        .and_then(|f| f.get(0))
        .and_then(|f| f.get("path"))
        .and_then(|p| p.as_str())
        .unwrap_or("")
        .to_string();
    if path.is_empty() {
        return Err("no path".into());
    }
    organize_file(&path)
}

#[tauri::command]
fn grab_hls(url: String, name: String) -> Result<(), String> {
    let out = download_dir().join("Video");
    std::fs::create_dir_all(&out).ok();
    let safe = if name.ends_with(".mp4") {
        name
    } else {
        format!("{name}.mp4")
    };
    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-y")
        .arg("-i")
        .arg(&url)
        .arg("-c")
        .arg("copy")
        .arg(out.join(safe));
    cmd.process_group(0);
    let mut child = cmd.spawn().map_err(|e| format!("ffmpeg: {e}"))?;
    let pid = child.id();
    if let Ok(mut processes) = aux_processes().lock() {
        processes.insert(pid);
    }
    std::thread::spawn(move || {
        let _ = child.wait();
        if let Ok(mut processes) = aux_processes().lock() {
            processes.remove(&pid);
        }
    });
    Ok(())
}

#[tauri::command]
async fn remove(gid: String) -> Result<(), String> {
    remove_from_history(&gid);
    release_explicit_destination(&gid);
    if gid.starts_with("site-") {
        if site_processes()
            .lock()
            .map(|p| p.contains_key(&gid))
            .unwrap_or(false)
            || auth_transfers()
                .lock()
                .map(|transfers| transfers.contains_key(&gid))
                .unwrap_or(false)
        {
            if let Ok(mut cancelled) = site_cancelled().lock() {
                cancelled.insert(gid.clone());
            }
            let _ = signal_site_process(&gid, "KILL");
            if let Ok(mut processes) = site_processes().lock() {
                processes.remove(&gid);
            }
            if let Ok(mut transfers) = auth_transfers().lock() {
                transfers.remove(&gid);
            }
        }
        if let Ok(mut jobs) = site_jobs().lock() {
            jobs.retain(|j| j.get("gid").and_then(|g| g.as_str()) != Some(gid.as_str()));
        }
        return Ok(());
    }
    if gid.starts_with("pend-") {
        return Ok(());
    }
    let engine = client()?;
    engine.remove(&gid).await.map_err(|e| e.to_string())?;
    // Flush immediately: without this, a kill within the 15s --save-session-interval
    // window (e.g. `snap remove`, a crash) reloads the stale on-disk copy that still
    // has this gid, and the just-removed entry reappears on next launch.
    let _ = engine.save_session().await;
    Ok(())
}

/// Percent-encode a tracker URL for embedding as a magnet `tr=` query value (RFC 3986
/// unreserved characters pass through; everything else, incl. `:`/`/`, is escaped so it
/// can't be mistaken for the magnet URI's own `&`/`=` separators).
pub(crate) fn percent_encode_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[tauri::command]
async fn retry_download(gid: String, cookies: Option<String>) -> Result<String, String> {
    if gid.starts_with("site-") {
        let job = site_jobs()
            .lock()
            .ok()
            .and_then(|jobs| {
                jobs.iter()
                    .find(|job| {
                        job.get("gid").and_then(|value| value.as_str()) == Some(gid.as_str())
                    })
                    .cloned()
            })
            .ok_or_else(|| "media job not found".to_string())?;
        if job.get("dmKind").and_then(Value::as_str) == Some("browser-auth") {
            return Err(
                "Browser authentication is no longer available; start a fresh browser download."
                    .into(),
            );
        }
        let url = url_of_task(&job);
        if url.is_empty() {
            return Err("no source url".into());
        }
        let new_gid = start_site_download(
            url,
            MediaDownloadOptions {
                format: job
                    .get("dmFormat")
                    .and_then(|value| value.as_str())
                    .unwrap_or("best")
                    .to_string(),
                referer: job
                    .get("dmReferer")
                    .and_then(|value| value.as_str())
                    .map(String::from),
                cookies: cookies.or_else(|| {
                    job.get("dmCookies")
                        .and_then(|value| value.as_str())
                        .map(String::from)
                }),
                subs: job
                    .get("dmSubs")
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false),
                sponsorblock: job
                    .get("dmSponsorblock")
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false),
                out_dir: job
                    .get("dmOutDir")
                    .and_then(|value| value.as_str())
                    .map(String::from),
                out_name: job
                    .get("dmOutName")
                    .and_then(|value| value.as_str())
                    .map(String::from),
                elem: None,
                paused: false,
                profile: profile_from_value(job.get("dmProfile"))?,
            },
        )?;
        transfer_job_metadata(&gid, &new_gid);
        remove(gid).await?;
        return Ok(new_gid);
    }

    let c = client()?;
    let task = c.tell_status(&gid).await.map_err(|e| e.to_string())?;
    if task.get("status").and_then(|value| value.as_str()) != Some("error") {
        return Err("only failed downloads can be retried".into());
    }
    // BitTorrent tasks rarely carry an http `uris` entry (files come from peers, not a
    // URL), so url_of_task is usually empty here — retrying used to always fail with
    // "no retryable source url" for magnets. The info hash survives even after a failed
    // download, so rebuild a magnet from it instead — including the original trackers,
    // since a hash-only magnet forces pure-DHT peer discovery, which is often enough to
    // exchange metadata (needs only a couple of peers) but not enough to sustain the
    // actual download, causing it to die and vanish from the list shortly after.
    if task.get("bittorrent").is_some() {
        let hash = task
            .get("infoHash")
            .and_then(Value::as_str)
            .filter(|hash| !hash.is_empty())
            .ok_or("no retryable source url")?;
        let trackers: Vec<&str> = task
            .get("bittorrent")
            .and_then(|bittorrent| bittorrent.get("announceList"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_array)
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let mut magnet = format!("magnet:?xt=urn:btih:{hash}");
        for tracker in trackers {
            magnet.push_str("&tr=");
            magnet.push_str(&percent_encode_component(tracker));
        }
        let dir = task
            .get("dir")
            .and_then(|value| value.as_str())
            .filter(|value| !value.is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(download_dir);
        // `allow-overwrite` alone did NOT stop aria2 canceling with errorCode=13 ("file
        // exists but a control file does not exist") — the option apparently doesn't
        // survive the metadata-gid-to-real-gid handoff aria2 does internally for magnets.
        // Remove the conflict directly instead: the old gid's control file is gone (we
        // remove it below), so its leftover data can never be resumed anyway.
        // bittorrent.info.name (the raw torrent metadata name) may not exactly match the
        // filesystem-sanitized name aria2 actually wrote to disk — that mismatch is why
        // this cleanup silently found nothing to delete last time (confirmed live: the
        // folder was untouched, still there with its original timestamps). Derive the
        // leftover path from aria2's own reported file path instead, which reflects
        // exactly what's really on disk, no naming assumptions.
        let leftover = task
            .get("files")
            .and_then(Value::as_array)
            .and_then(|files| files.first())
            .and_then(|file| file.get("path"))
            .and_then(Value::as_str)
            .map(std::path::Path::new)
            .and_then(|path| path.strip_prefix(&dir).ok())
            .and_then(|relative| relative.components().next())
            .map(|component| dir.join(component.as_os_str()));
        if let Some(leftover) = leftover {
            if leftover.is_dir() {
                std::fs::remove_dir_all(&leftover).ok();
            } else if leftover.is_file() {
                std::fs::remove_file(&leftover).ok();
            }
        }
        let mut options = serde_json::Map::new();
        options.insert("dir".into(), json!(dir.display().to_string()));
        options.insert("allow-overwrite".into(), json!("true"));
        let new_gid = c
            .add_uri(vec![magnet], Value::Object(options))
            .await
            .map_err(|e| e.to_string())?;
        mark_download_added(&new_gid);
        transfer_job_metadata(&gid, &new_gid);
        c.remove(&gid).await.map_err(|e| e.to_string())?;
        return Ok(new_gid);
    }
    let url = url_of_task(&task);
    if !url.starts_with("http") {
        return Err("no retryable source url".into());
    }
    let error_message = task
        .get("errorMessage")
        .and_then(Value::as_str)
        .unwrap_or("");
    if retryable_media_transport_error(error_message)
        && let Some(options) = direct_media_retry_options(&gid, &task)
    {
        let new_gid = start_site_download_with_fallbacks(
            url.clone(),
            options,
            Vec::new(),
            true,
            false,
            None,
        )?;
        transfer_job_metadata(&gid, &new_gid);
        c.remove(&gid).await.map_err(|error| error.to_string())?;
        return Ok(new_gid);
    }
    for group in [c.tell_active().await, c.tell_waiting().await] {
        if let Ok(tasks) = group
            && let Some(existing_gid) = tasks
                .as_array()
                .into_iter()
                .flatten()
                .find(|candidate| url_of_task(candidate) == url)
                .and_then(|candidate| candidate.get("gid"))
                .and_then(|value| value.as_str())
        {
            transfer_job_metadata(&gid, existing_gid);
            c.remove(&gid).await.map_err(|e| e.to_string())?;
            return Ok(existing_gid.to_string());
        }
    }
    let dir = task
        .get("dir")
        .and_then(|value| value.as_str())
        .filter(|value| !value.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(download_dir);
    let referer = task
        .get("options")
        .and_then(|value| value.get("referer"))
        .and_then(Value::as_str)
        .map(String::from);
    let preferred_name = probe_url(url.clone(), referer.clone())
        .await
        .0
        .unwrap_or_else(|| retry_filename(&task, &url));
    let out = unique_out(&dir, &preferred_name);
    let mut options = serde_json::Map::new();
    options.insert("dir".into(), json!(dir.display().to_string()));
    options.insert("out".into(), json!(out));
    if let Some(referer) = referer {
        options.insert("referer".into(), json!(referer));
    }
    let new_gid = c
        .add_uri(vec![url.clone()], Value::Object(options))
        .await
        .map_err(|e| e.to_string())?;
    mark_download_added(&new_gid);
    transfer_job_metadata(&gid, &new_gid);
    completion_watcher::clear_retry(&url);
    c.remove(&gid).await.map_err(|e| e.to_string())?;
    Ok(new_gid)
}

/// Re-download a completed/failed item's source to a temp sibling, validate it,
/// then replace the original only on success (so a dead/expired link never wipes
/// the existing file). `path` is the original file's full path.
#[tauri::command]
async fn redownload(url: String, path: String) -> Result<String, String> {
    redownload::start_redownload(url, path).await
}

/// Remove list entries whose file is gone (deleted/moved) or that failed, from
/// both aria2's result list and our history. Returns how many were cleared.
#[tauri::command]
async fn clear_gone() -> Result<u64, String> {
    let c = client()?;
    let mut cleared: HashSet<String> = HashSet::new();
    if let Ok(stopped) = c.tell_stopped().await
        && let Some(arr) = stopped.as_array()
    {
        for t in arr {
            if is_gone(t)
                && let Some(gid) = t.get("gid").and_then(|g| g.as_str())
            {
                let _ = c.remove(gid).await;
                cleared.insert(gid.to_string());
            }
        }
    }
    if !cleared.is_empty() {
        // Same reasoning as the single-gid `remove`/`delete_file` commands: flush now
        // so these removals survive an abrupt kill instead of the periodic autosave.
        let _ = c.save_session().await;
    }
    if let Ok(mut h) = history().lock() {
        h.retain(|t| {
            if is_gone(t) {
                if let Some(gid) = t.get("gid").and_then(|g| g.as_str()) {
                    cleared.insert(gid.to_string());
                }
                false
            } else {
                true
            }
        });
    }
    save_history();
    Ok(cleared.len() as u64)
}

/// Delete leftover partial-download artifacts (aria2 control files + their stalled
/// partials, and re-download temps) that aren't part of any in-progress download.
/// Returns { bytes, files } reclaimed.
#[tauri::command]
async fn clear_cache() -> Result<Value, String> {
    let c = client()?;
    // Paths of downloads still in progress (active/waiting/paused) — never touch these.
    let mut keep: HashSet<String> = HashSet::new();
    for res in [c.tell_active().await, c.tell_waiting().await] {
        if let Ok(v) = res
            && let Some(arr) = v.as_array()
        {
            for t in arr {
                if let Some(files) = t.get("files").and_then(|f| f.as_array()) {
                    for f in files {
                        if let Some(p) = f.get("path").and_then(|p| p.as_str())
                            && !p.is_empty()
                        {
                            keep.insert(p.to_string());
                        }
                    }
                }
            }
        }
    }
    let base = download_dir();
    Ok(clear_download_cache(&keep, &base))
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct GrabSitePolicy {
    profile_id: Option<String>,
    clip_start: Option<String>,
    clip_end: Option<String>,
    live_policy: Option<String>,
}

#[tauri::command]
fn grab_site(
    url: String,
    format: Option<String>,
    referer: Option<String>,
    cookies: Option<String>,
    subs: Option<bool>,
    sponsorblock: Option<bool>,
    policy: Option<GrabSitePolicy>,
) -> Result<String, String> {
    let policy = policy.unwrap_or_default();
    let mut profile = resolve_download_profile(policy.profile_id.as_deref())?;
    if let Some(value) = policy
        .clip_start
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        profile.clip_start = value.into();
    }
    if let Some(value) = policy
        .clip_end
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        profile.clip_end = value.into();
    }
    if let Some(value) = policy
        .live_policy
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        profile.live_policy = value.into();
    }
    media_policy::ensure_valid(&profile)?;
    start_site_download(
        url,
        MediaDownloadOptions {
            format: format.unwrap_or_default(),
            referer,
            cookies,
            subs: subs.unwrap_or(false),
            sponsorblock: sponsorblock.unwrap_or(false),
            out_dir: None,
            out_name: None,
            elem: None,
            paused: false,
            profile,
        },
    )
}

#[tauri::command]
fn list_formats(
    url: String,
    referer: Option<String>,
    cookies: Option<String>,
) -> Result<Value, String> {
    fetch_formats(url, referer, cookies)
}

#[tauri::command]
async fn snapshot() -> Result<Snapshot, String> {
    let c = client()?;
    let active = c.tell_active().await.map_err(|e| e.to_string())?;
    let waiting = c.tell_waiting().await.map_err(|e| e.to_string())?;
    let mut stopped = c.tell_stopped().await.map_err(|e| e.to_string())?;
    let stat = c.global_stat().await.map_err(|e| e.to_string())?;
    let site = Value::Array(site_jobs().lock().map(|j| j.clone()).unwrap_or_default());
    let pending = Value::Array(pending().lock().map(|j| j.clone()).unwrap_or_default());
    let history = history().lock().map(|j| j.clone()).unwrap_or_default();
    let retry_predecessors = collapse_retry_predecessors(&mut stopped, &[&active, &waiting, &site]);
    let mut removed_metadata = false;
    for gid in retry_predecessors {
        let _ = c.remove(&gid).await;
        if dl_meta()
            .lock()
            .ok()
            .and_then(|mut metadata| metadata.remove(&gid))
            .is_some()
        {
            removed_metadata = true;
        }
    }
    if removed_metadata {
        save_dl_meta();
    }
    for group in [&active, &waiting] {
        if let Some(tasks) = group.as_array() {
            for task in tasks {
                if let Some(gid) = task.get("gid").and_then(|value| value.as_str()) {
                    mark_download_added(gid);
                }
            }
        }
    }
    let metadata = dl_meta()
        .lock()
        .ok()
        .map(|map| map.clone())
        .unwrap_or_default();
    let redownload_targets = redownload::targets_snapshot();
    let retry_map = completion_watcher::retry_snapshot();
    let queues = queues()
        .lock()
        .map(|q| q.clone())
        .unwrap_or_else(|_| default_queues());
    let queue_map = qmember().lock().map(|m| m.clone()).unwrap_or(json!({}));
    let grabbed = grabbed().lock().map(|g| g.clone()).unwrap_or(json!({}));
    let grab_request = grab_request()
        .lock()
        .map(|g| g.clone().unwrap_or(Value::Null))
        .unwrap_or(Value::Null);
    Ok(build_snapshot(SnapshotInputs {
        active,
        waiting,
        stopped,
        stat,
        site,
        pending,
        history: Value::Array(history),
        queues,
        queue_map,
        grabbed,
        grab_request,
        metadata,
        redownload_targets,
        retries: retry_map,
    }))
}

/// Site Grabs is the only view that groups by crawl session, so it reads on its
/// own cadence instead of riding the one-second snapshot.
#[tauri::command]
async fn grab_sessions() -> Result<Value, String> {
    let c = client()?;
    let mut tasks = Vec::new();
    for group in [
        c.tell_active().await,
        c.tell_waiting().await,
        c.tell_stopped().await,
    ] {
        if let Ok(Value::Array(items)) = group {
            tasks.extend(items);
        }
    }
    if let Ok(records) = history().lock() {
        tasks.extend(records.iter().cloned());
    }
    Ok(grab_sessions_value(&tasks))
}

#[tauri::command]
async fn set_global_option(options: Value) -> Result<(), String> {
    client()?
        .change_global_option(options)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn engine_info() -> Value {
    json!({
        "dir": download_dir().display().to_string(),
        "isSnap": std::env::var_os("SNAP").is_some(),
    })
}

// ---- Per-download control (P3) ----

#[tauri::command]
async fn set_download_limit(gid: String, limit: String) -> Result<(), String> {
    client()?
        .change_option(&gid, json!({ "max-download-limit": limit }))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn reorder(gid: String, how: String) -> Result<(), String> {
    let (pos, h) = match how.as_str() {
        "top" => (0, "POS_SET"),
        "bottom" => (1 << 30, "POS_SET"),
        "up" => (-1, "POS_CUR"),
        _ => (1, "POS_CUR"),
    };
    client()?
        .change_position(&gid, pos, h)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn set_selected_files(gid: String, indices: String) -> Result<(), String> {
    // `indices` is a 1-based aria2 list, e.g. "1,3,5"; empty means all.
    let sel = if indices.trim().is_empty() {
        "1-1024".to_string()
    } else {
        indices
    };
    client()?
        .change_option(&gid, json!({ "select-file": sel }))
        .await
        .map_err(|e| e.to_string())
}

/// Full paths of every `*.torrent` file aria2 may have saved in our dirs.
fn scan_torrent_files() -> HashSet<String> {
    let mut out = HashSet::new();
    for d in [download_dir(), download_dir().join("Torrents")] {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()) == Some("torrent") {
                    out.insert(p.display().to_string());
                }
            }
        }
    }
    out
}

/// Checks whether a torrent with this infohash is already active/queued/completed, so
/// re-adding the same torrent doesn't silently start downloading everything from
/// scratch again — HTTP downloads already had an equivalent "file already exists"
/// check (see the `direct_file` conflict check in `add_download`); torrents never did.
async fn find_torrent_duplicate(info_hash: &str, exclude_gid: Option<&str>) -> Option<Value> {
    let hash = info_hash.to_ascii_lowercase();
    let matches = |task: &Value| {
        task.get("infoHash")
            .and_then(Value::as_str)
            .is_some_and(|candidate| candidate.eq_ignore_ascii_case(&hash))
    };
    if let Some(aria2) = ARIA2.get() {
        let lists = [
            aria2.tell_active().await.ok(),
            aria2.tell_waiting().await.ok(),
            aria2.tell_stopped().await.ok(),
        ];
        for tasks in lists.into_iter().flatten() {
            if let Some(list) = tasks.as_array() {
                for task in list {
                    let gid = task.get("gid").and_then(Value::as_str).unwrap_or_default();
                    if Some(gid) == exclude_gid || !matches(task) {
                        continue;
                    }
                    return Some(json!({
                        "kind": "active",
                        "gid": gid,
                        "name": task_utils::task_name(task),
                        "status": task.get("status").cloned().unwrap_or(json!("")),
                    }));
                }
            }
        }
    }
    if let Ok(entries) = history::history().lock() {
        for task in entries.iter() {
            if matches(task) {
                return Some(json!({
                    "kind": "history",
                    "name": task_utils::task_name(task),
                    "completedAt": task.get("completedAt").cloned().unwrap_or(json!(0)),
                }));
            }
        }
    }
    None
}

#[tauri::command]
async fn add_torrent(data: String, options: Value) -> Result<Value, String> {
    let mut opts = options.as_object().cloned().unwrap_or_default();
    if !opts.contains_key("dir") {
        let tdir = download_dir().join("Torrents");
        std::fs::create_dir_all(&tdir).ok();
        opts.insert("dir".into(), json!(tdir.display().to_string()));
    }
    let force = opts.remove("dmForce").is_some();
    use base64::Engine as _;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(&data)
        .map_err(|error| format!("Could not decode the .torrent data: {error}"))?;
    let info = torrent_meta::parse_torrent_file(&raw).ok();
    if let Some(info) = &info
        && !force
        && let Some(duplicate) = find_torrent_duplicate(&info.info_hash, None).await
    {
        return Err(format!(
            "torrent-duplicate:{}",
            serde_json::to_string(&duplicate).unwrap_or_default()
        ));
    }
    if let Some(info) = info
        && ASK_BEFORE.load(Ordering::Relaxed)
        && !force
    {
        let id = format!("pend-torrent-{}", now_ms());
        if let Ok(mut queue) = pending().lock() {
            queue.push(json!({
                "id": id, "kind": "torrent-file", "url": "",
                "filename": info.name, "category": "Torrents", "status": "ready",
                "infoHash": info.info_hash, "totalSize": info.total_size,
                "files": info.files, "data": data, "opts": Value::Object(opts),
            }));
        }
        focus_main();
        notify("DownMan — confirm torrent", &info.name);
        return Ok(json!({ "pendingId": id }));
    }
    // Snapshot existing .torrent files so we can find — and auto-delete on
    // completion — the copy aria2 saves for this upload.
    let before = scan_torrent_files();
    let gid = client()?
        .add_torrent(data, Value::Object(opts))
        .await
        .map_err(|e| e.to_string())?;
    mark_download_added(&gid);
    if let Some(path) = scan_torrent_files().difference(&before).next().cloned() {
        completion_watcher::track_torrent_metadata(gid.clone(), path);
    }
    Ok(json!({ "gid": gid }))
}

#[tauri::command]
async fn add_metalink(data: String, options: Value) -> Result<Value, String> {
    let mut opts = options.as_object().cloned().unwrap_or_default();
    if !opts.contains_key("dir") {
        opts.insert("dir".into(), json!(download_dir().display().to_string()));
    }
    let gids = client()?
        .add_metalink(data, Value::Object(opts))
        .await
        .map_err(|e| e.to_string())?;
    if let Some(items) = gids.as_array() {
        for gid in items.iter().filter_map(|value| value.as_str()) {
            mark_download_added(gid);
        }
    }
    Ok(gids)
}

// ---- Scheduler / power / antivirus (P3, P6) ----

#[tauri::command]
fn set_shutdown_when_done(enable: bool) {
    completion_watcher::set_shutdown_when_done(enable);
}

// ---- Download confirmation (P1 polish) ----

#[tauri::command]
fn set_confirm_downloads(enable: bool) {
    ASK_BEFORE.store(enable, Ordering::Relaxed);
}

#[tauri::command]
fn set_power_block(enable: bool) {
    runtime_monitor::set_power_block(enable);
}

/// Sync the tray "Speed limit" toggle with the limit configured in Settings.
#[tauri::command]
fn set_speed_limit_state(on: bool, value: String) {
    LIMIT_ON.store(on, Ordering::Relaxed);
    if !value.trim().is_empty()
        && let Ok(mut v) = limit_val().lock()
    {
        *v = value.trim().to_string();
    }
    if let Some(item) = TRAY_LIMIT.get() {
        let _ = item.set_checked(on);
    }
}

fn confirm_pending_browser_local(
    item: &Value,
    url: &str,
    filename: String,
    dir: String,
) -> Result<String, String> {
    let path = item.get("localPath").and_then(Value::as_str).unwrap_or("");
    import_browser_file(
        path,
        url,
        if dir.trim().is_empty() {
            None
        } else {
            Some(dir.as_str())
        },
        if filename.trim().is_empty() {
            None
        } else {
            Some(filename.as_str())
        },
    )
}

async fn confirm_pending_authenticated(
    id: &str,
    filename: String,
    dir: String,
    paused: bool,
) -> Result<String, String> {
    let prepared = pending_auth_transfers()
        .lock()
        .map_err(|_| "authenticated confirmation registry is unavailable".to_string())?
        .remove(id)
        .ok_or_else(|| "authenticated download confirmation expired".to_string())?;
    start_prepared_authenticated_transfer(
        prepared,
        if dir.trim().is_empty() {
            None
        } else {
            Some(dir.as_str())
        },
        if filename.trim().is_empty() {
            None
        } else {
            Some(filename.as_str())
        },
        paused,
        ORGANIZE.load(Ordering::Relaxed),
    )
    .await
}

fn confirm_pending_media(
    item: &Value,
    filename: String,
    dir: String,
    paused: bool,
    referer: Option<String>,
) -> Result<String, String> {
    let request = json!({
        "schemaVersion": 2,
        "candidates": item.get("mediaCandidates").cloned().unwrap_or_else(|| json!([])),
    });
    let candidates = media_candidates(&request)?;
    start_media_candidates(
        candidates,
        MediaDownloadOptions {
            format: item
                .get("format")
                .and_then(Value::as_str)
                .unwrap_or("best")
                .to_string(),
            referer,
            cookies: item
                .get("cookies")
                .and_then(Value::as_str)
                .map(String::from),
            subs: item.get("subs").and_then(Value::as_bool).unwrap_or(false),
            sponsorblock: item
                .get("sponsorblock")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            out_dir: if dir.trim().is_empty() {
                None
            } else {
                Some(dir)
            },
            out_name: if filename.trim().is_empty() {
                None
            } else {
                Some(filename)
            },
            elem: item
                .get("mediaElem")
                .and_then(Value::as_str)
                .map(String::from),
            paused,
            profile: profile_from_value(item.get("profile"))?,
        },
    )
}

fn confirm_pending_site(
    item: &Value,
    url: String,
    filename: String,
    dir: String,
    referer: Option<String>,
) -> Result<String, String> {
    start_site_download(
        url,
        MediaDownloadOptions {
            format: item
                .get("format")
                .and_then(Value::as_str)
                .unwrap_or("best")
                .to_string(),
            referer,
            cookies: item
                .get("cookies")
                .and_then(Value::as_str)
                .map(String::from),
            subs: item.get("subs").and_then(Value::as_bool).unwrap_or(false),
            sponsorblock: item
                .get("sponsorblock")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            out_dir: if dir.trim().is_empty() {
                None
            } else {
                Some(dir)
            },
            out_name: if filename.trim().is_empty() {
                None
            } else {
                Some(filename)
            },
            elem: None,
            paused: false,
            profile: profile_from_value(item.get("profile"))?,
        },
    )
}

async fn confirm_pending_direct(
    url: String,
    filename: String,
    dir: String,
    paused: bool,
    referer: Option<String>,
) -> Result<String, String> {
    let mut options = serde_json::Map::new();
    let destination_dir = if dir.trim().is_empty() {
        download_dir()
    } else {
        std::path::PathBuf::from(dir.trim())
    };
    let base_name = if filename.trim().is_empty() {
        url_filename(&url)
    } else {
        filename.trim().to_string()
    };
    let output_name = unique_out(&destination_dir, &base_name);
    options.insert("dir".into(), json!(destination_dir.display().to_string()));
    options.insert("out".into(), json!(output_name));
    if let Some(referer) = referer.filter(|referer| !referer.is_empty()) {
        options.insert("referer".into(), json!(referer));
    }
    if paused {
        options.insert("pause".into(), json!("true"));
    }
    let gid = client()?
        .add_uri(vec![url], Value::Object(options))
        .await
        .map_err(|error| error.to_string())?;
    mark_download_added(&gid);
    if let Ok(mut explicit_destinations) = no_organize().lock() {
        explicit_destinations.insert(gid.clone());
    }
    Ok(gid)
}

/// Approve a queued download with the user's chosen name, folder, and timing.
#[tauri::command]
async fn confirm_pending(
    id: String,
    filename: String,
    dir: String,
    paused: bool,
) -> Result<String, String> {
    let item = take_pending(&id)?;
    let kind = item.get("kind").and_then(Value::as_str).unwrap_or("");
    let url = item
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if kind == "browser-local" {
        return confirm_pending_browser_local(&item, &url, filename, dir);
    }
    if kind == "browser-auth" {
        return confirm_pending_authenticated(&id, filename, dir, paused).await;
    }
    if url.is_empty() {
        return Err("no url".into());
    }
    let referer = item
        .get("referer")
        .and_then(Value::as_str)
        .map(String::from);
    if kind == "media" {
        return confirm_pending_media(&item, filename, dir, paused, referer);
    }
    if kind == "site" || kind == "stream" {
        return confirm_pending_site(&item, url, filename, dir, referer);
    }
    confirm_pending_direct(url, filename, dir, paused, referer).await
}

async fn confirm_pending_torrent_file(
    item: &Value,
    selected_files: String,
    dir: String,
    paused: bool,
) -> Result<String, String> {
    let data = item
        .get("data")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut opts = item
        .get("opts")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if !selected_files.trim().is_empty() {
        opts.insert("select-file".into(), json!(selected_files));
    }
    if !dir.trim().is_empty() {
        opts.insert("dir".into(), json!(dir.trim()));
    }
    if paused {
        opts.insert("pause".into(), json!("true"));
    }
    let before = scan_torrent_files();
    let gid = client()?
        .add_torrent(data, Value::Object(opts))
        .await
        .map_err(|e| e.to_string())?;
    mark_download_added(&gid);
    if let Some(path) = scan_torrent_files().difference(&before).next().cloned() {
        completion_watcher::track_torrent_metadata(gid.clone(), path);
    }
    Ok(gid)
}

async fn confirm_pending_torrent_magnet(
    item: &Value,
    selected_files: String,
    dir: String,
    paused: bool,
) -> Result<String, String> {
    let gid = item
        .get("gid")
        .and_then(Value::as_str)
        .filter(|gid| !gid.is_empty())
        .ok_or("no gid")?
        .to_string();
    if !dir.trim().is_empty() {
        // aria2 already preallocated this download's files in its original folder
        // by the time metadata arrived and we paused it for review — changeOption's
        // `dir` only updates bookkeeping, it doesn't relocate anything on disk.
        return rebuild_torrent_with_new_dir(&gid, dir.trim(), selected_files, paused).await;
    }
    if !selected_files.trim().is_empty() {
        client()?
            .change_option(&gid, json!({ "select-file": selected_files }))
            .await
            .map_err(|e| e.to_string())?;
    }
    if !paused {
        client()?.unpause(&gid).await.map_err(|e| e.to_string())?;
    }
    Ok(gid)
}

/// Remove `old_gid` and re-add its torrent, rebuilt as a magnet URI from its info
/// hash + trackers, with `dir` baked in before aria2 ever touches disk. The file
/// selection/paused choice is stashed (keyed by info hash) and auto-applied once
/// metadata resolves again — see `queue_new_torrent_for_review` — instead of
/// re-prompting the user for a decision they already made.
async fn rebuild_torrent_with_new_dir(
    old_gid: &str,
    dir: &str,
    selected_files: String,
    paused: bool,
) -> Result<String, String> {
    let status = client()?
        .tell_status(old_gid)
        .await
        .map_err(|e| e.to_string())?;
    let hash = status
        .get("infoHash")
        .and_then(Value::as_str)
        .filter(|hash| !hash.is_empty())
        .ok_or("no info hash")?
        .to_string();
    let trackers: Vec<String> = status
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
        magnet.push_str(&percent_encode_component(tracker));
    }
    let old_dir = status
        .get("dir")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let leftover = status
        .get("files")
        .and_then(Value::as_array)
        .and_then(|files| files.first())
        .and_then(|file| file.get("path"))
        .and_then(Value::as_str)
        .map(std::path::Path::new)
        .and_then(|path| path.strip_prefix(&old_dir).ok())
        .and_then(|relative| relative.components().next())
        .map(|component| std::path::Path::new(&old_dir).join(component.as_os_str()));
    client()?.remove(old_gid).await.map_err(|e| e.to_string())?;
    if let Some(leftover) = leftover {
        if leftover.is_dir() {
            std::fs::remove_dir_all(&leftover).ok();
        } else if leftover.is_file() {
            std::fs::remove_file(&leftover).ok();
        }
    }
    if let Ok(mut map) = preconfirmed_torrents().lock() {
        map.insert(hash.to_ascii_lowercase(), (selected_files, paused));
    }
    let mut options = serde_json::Map::new();
    options.insert("dir".into(), json!(dir));
    let new_gid = client()?
        .add_uri(vec![magnet], Value::Object(options))
        .await
        .map_err(|e| e.to_string())?;
    mark_download_added(&new_gid);
    Ok(new_gid)
}

/// Approve a pending torrent (from a locally previewed `.torrent` file, or a magnet
/// whose metadata just arrived) with the user's chosen file selection and folder.
#[tauri::command]
async fn confirm_pending_torrent(
    id: String,
    selected_files: String,
    dir: String,
    paused: bool,
) -> Result<String, String> {
    let item = take_pending(&id)?;
    match item.get("kind").and_then(Value::as_str) {
        Some("torrent-file") => {
            confirm_pending_torrent_file(&item, selected_files, dir, paused).await
        }
        Some("torrent-magnet") => {
            confirm_pending_torrent_magnet(&item, selected_files, dir, paused).await
        }
        _ => Err("not a pending torrent".into()),
    }
}

#[tauri::command]
async fn cancel_pending(id: String) {
    // A magnet-kind pending item already has a real (paused) gid in aria2 — a plain
    // .torrent-file-kind one doesn't exist there yet, nothing to remove for it.
    let magnet_gid = pending()
        .lock()
        .ok()
        .and_then(|jobs| {
            jobs.iter()
                .find(|job| job.get("id").and_then(Value::as_str) == Some(id.as_str()))
                .cloned()
        })
        .filter(|item| item.get("kind").and_then(Value::as_str) == Some("torrent-magnet"))
        .and_then(|item| item.get("gid").and_then(Value::as_str).map(String::from));
    if let Some(gid) = magnet_gid
        && let Ok(aria2) = client()
    {
        let _ = aria2.remove(&gid).await;
    }
    remove_pending(&id);
    if let Ok(mut transfers) = pending_auth_transfers().lock() {
        transfers.remove(&id);
    }
}

/// Native folder picker for choosing a custom save location.
#[tauri::command]
async fn pick_folder() -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let app = APP.get()?;
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog().file().pick_folder(move |p| {
        let _ = tx.send(p);
    });
    rx.recv()
        .ok()
        .flatten()
        .and_then(|fp| fp.into_path().ok())
        .map(|pb| pb.display().to_string())
}

// ---- Completed-download actions (open / reveal / delete) ----

#[tauri::command]
fn open_path(path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    APP.get()
        .ok_or("no app")?
        .opener()
        .open_path(path, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    APP.get()
        .ok_or("no app")?
        .opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn reveal_path(path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let opener = APP.get().ok_or("no app")?.opener();
    // Strict snap confinement denies the FileManager1/portal D-Bus calls
    // reveal_item_in_dir uses outright (no snapd interface grants them), so trying it
    // first only guarantees a logged denial every time. Skip straight to the fallback
    // there; keep trying it first everywhere else, where it normally succeeds.
    if std::env::var_os("SNAP").is_none() && opener.reveal_item_in_dir(&path).is_ok() {
        return Ok(());
    }
    // Open the containing folder instead (same non-D-Bus mechanism as open_path) —
    // loses the "select this exact file" nicety but actually works.
    let target = std::path::Path::new(&path);
    let folder = if target.is_dir() {
        path.clone()
    } else {
        target
            .parent()
            .map(|parent| parent.display().to_string())
            .unwrap_or_else(|| path.clone())
    };
    opener
        .open_path(folder, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn grab_session_pause(id: String) -> Result<(), String> {
    let mut last_error = None;
    for gid in session_targets(&id).gids {
        if let Err(error) = pause(gid).await {
            last_error = Some(error);
        }
    }
    last_error.map_or(Ok(()), Err)
}

#[tauri::command]
async fn grab_session_resume(id: String) -> Result<(), String> {
    let mut last_error = None;
    for gid in session_targets(&id).gids {
        if let Err(error) = resume(gid).await {
            last_error = Some(error);
        }
    }
    last_error.map_or(Ok(()), Err)
}

#[tauri::command]
async fn grab_session_remove(id: String) -> Result<(), String> {
    let mut last_error = None;
    for gid in session_targets(&id).gids {
        if let Err(error) = remove(gid).await {
            last_error = Some(error);
        }
    }
    forget_grab_session(&id);
    last_error.map_or(Ok(()), Err)
}

#[tauri::command]
async fn grab_session_delete(id: String) -> Result<(), String> {
    let mut last_error = None;
    let targets = session_targets(&id);
    for gid in targets.gids {
        if let Err(error) = delete_file(gid).await {
            last_error = Some(error);
        }
    }
    for path in targets.paths {
        let file = std::path::Path::new(&path);
        if file.is_file() {
            let _ = std::fs::remove_file(file);
            let _ = std::fs::remove_file(format!("{path}.aria2"));
        }
    }
    if let Some(folder) = targets.folder {
        let folder = std::path::PathBuf::from(folder);
        if folder.is_dir() {
            let _ = std::fs::remove_dir_all(&folder);
        }
    }
    forget_grab_session(&id);
    last_error.map_or(Ok(()), Err)
}

#[tauri::command]
async fn grab_session_retry(id: String, cookies: Option<String>) -> Result<u64, String> {
    let targets = session_targets(&id);
    if targets.gids.is_empty() {
        return Err("no files to retry".into());
    }
    let stopped = client()?.tell_stopped().await.map_err(|e| e.to_string())?;
    let failed: HashSet<String> = stopped
        .as_array()
        .into_iter()
        .flatten()
        .filter(|task| task.get("status").and_then(Value::as_str) == Some("error"))
        .filter_map(|task| {
            task.get("gid")
                .and_then(Value::as_str)
                .map(|gid| gid.to_string())
        })
        .collect();
    let mut retried = 0u64;
    let mut last_error = None;
    for gid in targets.gids.into_iter().filter(|gid| failed.contains(gid)) {
        match retry_download(gid, cookies.clone()).await {
            Ok(_) => retried += 1,
            Err(error) => last_error = Some(error),
        }
    }
    if retried == 0 {
        return Err(last_error.unwrap_or_else(|| "no failed files to retry".into()));
    }
    Ok(retried)
}

/// Remove a download from the list AND delete its file(s) from disk.
#[tauri::command]
async fn delete_file(gid: String) -> Result<(), String> {
    // Capture the full record (all files + torrent info) before removing it.
    let mut rec = take_history_value(&gid);
    release_explicit_destination(&gid);
    if gid.starts_with("site-") {
        let _ = signal_site_process(&gid, "KILL");
        if let Ok(mut transfers) = auth_transfers().lock() {
            transfers.remove(&gid);
        }
        if let Ok(mut jobs) = site_jobs().lock() {
            if rec.is_none() {
                rec = jobs
                    .iter()
                    .find(|j| j.get("gid").and_then(|g| g.as_str()) == Some(gid.as_str()))
                    .cloned();
            }
            jobs.retain(|j| j.get("gid").and_then(|g| g.as_str()) != Some(gid.as_str()));
        }
    } else if !gid.starts_with("pend-") {
        if rec.is_none()
            && let Ok(st) = client()?.tell_status(&gid).await
        {
            rec = Some(st);
        }
        if let Ok(engine) = client() {
            let _ = engine.remove(&gid).await;
            // Same reasoning as the plain `remove` command: flush now so the deletion
            // survives an abrupt kill instead of waiting for the periodic autosave.
            let _ = engine.save_session().await;
        }
    }
    if let Some(v) = rec {
        delete_task_files(&v);
    }
    Ok(())
}

#[tauri::command]
fn set_organize(enable: bool) {
    ORGANIZE.store(enable, Ordering::Relaxed);
}

fn organize_enabled() -> bool {
    ORGANIZE.load(Ordering::Relaxed)
}

fn release_explicit_destination(gid: &str) {
    if let Ok(mut explicit_destinations) = no_organize().lock() {
        explicit_destinations.remove(gid);
    }
}

fn notify(title: &str, body: &str) {
    if let Some(app) = APP.get() {
        use tauri_plugin_notification::NotificationExt;
        let _ = app.notification().builder().title(title).body(body).show();
    }
}

fn update_tray_tooltip(tooltip: &str) {
    if let Some(app) = APP.get()
        && let Some(tray) = app.tray_by_id("downman-tray")
    {
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

/// Best-effort virus scan of a finished file via clamscan.
fn av_scan_path(path: &str) {
    system::av_scan_path(path, notify);
}

fn postprocess_download(gid: &str, path: &str, name: &str) {
    notify("✓ Download complete", name);
    av_scan_path(path);
    maybe_extract(path);
    run_on_complete(gid, path, name);
}

/// Offer a copied link as a pending download (confirm sheet + probe). Magnets and
/// `.torrent` URLs are routed through the same duplicate-check/preview treatment
/// every other torrent entry point gets, instead of a bare, unchecked add_uri.
fn offer_clipboard_download(url: String) {
    if let Ok(p) = pending().lock()
        && p.iter()
            .any(|x| x.get("url").and_then(|u| u.as_str()) == Some(url.as_str()))
    {
        return;
    }
    let is_magnet = url.starts_with("magnet:");
    let is_torrent_url = url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .ends_with(".torrent");
    if is_magnet {
        notify("DownMan — copied magnet link", "Adding to your torrents…");
        focus_main();
        tauri::async_runtime::spawn(async move {
            if let Err(error) = add_download(vec![url], json!({})).await {
                report_launch_add_error(&error);
            }
        });
        return;
    }
    if is_torrent_url {
        notify("DownMan — copied torrent link", "Fetching torrent details…");
        focus_main();
        let _ = fetch_and_add_torrent_url(&url, None);
        return;
    }
    let id = format!("pend-{}", now_ms());
    let fname = url_filename(&url);
    let cat = category_of(&fname).0;
    notify("DownMan — copied link", &fname);
    if let Ok(mut p) = pending().lock() {
        p.push(json!({
            "id": id, "url": url, "filename": fname, "size": "0", "category": cat,
            "status": "probing"
        }));
    }
    focus_main();
    let id2 = id.clone();
    tauri::async_runtime::spawn(async move {
        let (fname_opt, size) = probe_url(url, None).await;
        update_pending(&id2, |p| {
            p["size"] = json!(size.to_string());
            if let Some(f) = fname_opt
                && !f.trim().is_empty()
            {
                p["category"] = json!(category_of(&f).0);
                p["filename"] = json!(f);
            }
            p["status"] = json!("ready");
        });
    });
}

fn retry_media_transport(gid: &str, task: &Value, url: &str) -> bool {
    let error_message = task
        .get("errorMessage")
        .and_then(Value::as_str)
        .unwrap_or("");
    if !retryable_media_transport_error(error_message) {
        return false;
    }
    let Some(options) = direct_media_retry_options(gid, task) else {
        return false;
    };
    let Ok(new_gid) =
        start_site_download_with_fallbacks(url.to_string(), options, Vec::new(), true, false, None)
    else {
        return false;
    };
    transfer_job_metadata(gid, &new_gid);
    if let Some(client) = ARIA2.get() {
        let _ = tauri::async_runtime::block_on(client.remove(gid));
    }
    true
}

/// Background watcher: fires completion notifications, runs AV scans, and
/// powers off the machine when "shutdown when done" is armed.
fn ask_before_torrents() -> bool {
    ASK_BEFORE.load(Ordering::Relaxed)
}

fn preconfirmed_torrents() -> &'static Mutex<HashMap<String, (String, bool)>> {
    PRECONFIRMED_TORRENTS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Consumes a stashed (selected files, paused) choice for `info_hash`, if any.
fn take_preconfirmed_torrent(info_hash: &str) -> Option<(String, bool)> {
    if info_hash.is_empty() {
        return None;
    }
    preconfirmed_torrents()
        .lock()
        .ok()?
        .remove(&info_hash.to_ascii_lowercase())
}

/// Called once a magnet's metadata fetch completes and hands off to the real torrent
/// gid — pauses it immediately and stages a "torrent-magnet" pending item (file list,
/// size, duplicate check) so the user reviews it the same way a `.torrent` file would
/// have been reviewed, instead of it silently starting to download in the background.
fn queue_new_torrent_for_review(real_gid: String) {
    tauri::async_runtime::block_on(async move {
        let Ok(aria2) = client() else { return };
        let _ = aria2.pause(&real_gid).await;
        let Ok(status) = aria2.tell_status(&real_gid).await else {
            return;
        };
        let info_hash = status
            .get("infoHash")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        // This gid is the result of our own remove+rebuild for a folder change
        // (rebuild_torrent_with_new_dir) — apply the choice the user already made
        // instead of asking them to confirm the same torrent a second time.
        if let Some((selected_files, paused)) = take_preconfirmed_torrent(&info_hash) {
            if !selected_files.trim().is_empty() {
                let _ = aria2
                    .change_option(&real_gid, json!({ "select-file": selected_files }))
                    .await;
            }
            if !paused {
                let _ = aria2.unpause(&real_gid).await;
            }
            mark_download_added(&real_gid);
            return;
        }
        let name = task_utils::task_name(&status);
        let files: Vec<Value> = status
            .get("files")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|file| {
                json!({
                    "path": file.get("path").and_then(Value::as_str).unwrap_or(""),
                    "size": file
                        .get("length")
                        .and_then(Value::as_str)
                        .and_then(|value| value.parse::<u64>().ok())
                        .unwrap_or(0),
                })
            })
            .collect();
        let total_size = status
            .get("totalLength")
            .and_then(Value::as_str)
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);
        let duplicate = if info_hash.is_empty() {
            None
        } else {
            find_torrent_duplicate(&info_hash, Some(&real_gid)).await
        };
        let id = format!("pend-torrent-{}", now_ms());
        if let Ok(mut queue) = pending().lock() {
            queue.push(json!({
                "id": id, "kind": "torrent-magnet", "url": "", "gid": real_gid,
                "filename": name, "category": "Torrents", "status": "ready",
                "infoHash": info_hash, "totalSize": total_size, "files": files,
                "duplicate": duplicate,
            }));
        }
        focus_main();
        notify("DownMan — confirm torrent", &name);
    });
}

fn start_watcher() {
    completion_watcher::start_watcher(WatcherRuntime::new(
        organize_enabled,
        record_history,
        notify,
        postprocess_download,
        retry_media_transport,
        transfer_job_metadata,
        gate_queues_blocking,
        ask_before_torrents,
        queue_new_torrent_for_review,
    ));
}

// ===================== Site Grabber (web crawler) =====================

// ===================== Phase 7: archive extract + remote web UI =====================

fn maybe_extract(path: &str) {
    system::maybe_extract(path, notify);
}

#[tauri::command]
fn remote_info() -> Value {
    remote::remote_info()
}

/// Resolve the bundled extension folder path and the pre-built .zip/.xpi archives.
/// In dev mode falls back to the workspace `extensions/` folder.
#[tauri::command]
fn extension_paths() -> Value {
    let app = match APP.get() {
        Some(a) => a,
        None => return json!({}),
    };
    // In a dev (debug) build, always use the live source `extensions/` folder (from
    // the compile-time source tree) so edits are reflected without re-bundling — the
    // copy Tauri stages under target/ during a build goes stale between rebuilds. In
    // release, use the bundled resource copy, falling back to the dev tree.
    let bundled = app
        .path()
        .resource_dir()
        .unwrap_or_default()
        .join("extensions");
    let ext_dir = if cfg!(debug_assertions) {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../extensions")
            .canonicalize()
            .unwrap_or_else(|_| bundled.clone())
    } else if bundled.exists() {
        bundled
    } else {
        std::env::current_dir()
            .unwrap_or_default()
            .join("extensions")
    };
    let crx = ext_dir.join("DownMan.zip");
    // Prefer the AMO-signed xpi (installs permanently); fall back to the unsigned build.
    let signed = ext_dir.join("DownMan-signed.xpi");
    let xpi_signed = signed.exists();
    let xpi = if xpi_signed {
        signed
    } else {
        ext_dir.join("DownMan.xpi")
    };
    json!({
        "dir": ext_dir.display().to_string(),
        "dirExists": ext_dir.exists(),
        "crx": crx.display().to_string(),
        "crxExists": crx.exists(),
        "xpi": xpi.display().to_string(),
        "xpiExists": xpi.exists(),
        "xpiSigned": xpi_signed,
    })
}

fn remote_pause(gid: String) {
    let _ = tauri::async_runtime::block_on(pause(gid));
}

fn remote_resume(gid: String) {
    let _ = tauri::async_runtime::block_on(resume(gid));
}

fn remote_pause_all() {
    let _ = tauri::async_runtime::block_on(pause_all());
}

fn remote_resume_all() {
    let _ = tauri::async_runtime::block_on(resume_all());
}

fn remote_organize_enabled() -> bool {
    ORGANIZE.load(Ordering::Relaxed)
}

#[tauri::command]
fn set_remote(enable: bool) -> Value {
    remote::set_remote(
        enable,
        REMOTE_HTML,
        RemoteActions::new(
            remote_pause,
            remote_resume,
            remote_pause_all,
            remote_resume_all,
            remote_organize_enabled,
        ),
    )
}

fn remote_list_json() -> Value {
    remote_list_json_service()
}

const REMOTE_HTML: &str = r##"<!doctype html><html><head><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1"><title>DownMan Remote</title><style>body{font-family:system-ui,sans-serif;background:#0b0d17;color:#e2e8f0;margin:0;padding:12px}h1{font-size:18px;margin:0 0 12px}.row{background:#161a2b;border:1px solid #ffffff14;border-radius:10px;padding:10px;margin-bottom:8px}.bar{height:6px;background:#2a3050;border-radius:99px;overflow:hidden;margin-top:6px}.fill{height:100%;background:linear-gradient(90deg,#0a74f0,#cf2ea0)}.n{font-size:13px;word-break:break-all}.m{font-size:11px;color:#94a3b8;display:flex;justify-content:space-between;margin-top:4px}button{background:#0a74f0;color:#fff;border:0;border-radius:8px;padding:6px 10px;font-size:12px;margin-right:6px}input{background:#0b0d17;border:1px solid #ffffff22;color:#e2e8f0;border-radius:8px;padding:8px;width:100%;box-sizing:border-box;margin-bottom:8px}.top{display:flex;gap:6px;margin-bottom:10px}</style></head><body><h1>DownMan Remote</h1><input id=u placeholder="Paste a link to add…"><div class=top><button onclick=add()>Add</button><button onclick="api('/pauseall')">Pause all</button><button onclick="api('/resumeall')">Resume all</button></div><div id=list></div><script>var T=new URLSearchParams(location.search).get('t');function q(p){return p+(p.indexOf('?')<0?'?':'&')+'t='+encodeURIComponent(T)}function api(p){return fetch(q(p)).then(function(r){return r.json()}).catch(function(){})}function add(){var u=document.getElementById('u').value.trim();if(u){api('/add?uri='+encodeURIComponent(u));document.getElementById('u').value=''}}function esc(s){return (s||'').replace(/[&<>]/g,function(c){return{'&':'&amp;','<':'&lt;','>':'&gt;'}[c]})}function hs(b){b=+b||0;if(!b)return'';var u=['B','KB','MB','GB','TB'],i=0;while(b>=1024&&i<4){b/=1024;i++}return b.toFixed(1)+u[i]}function load(){fetch(q('/list')).then(function(r){return r.json()}).then(function(d){var h='';(d.downloads||[]).forEach(function(t){var pct=+t.total>0?Math.min(100,100*t.done/t.total):0;var act=t.status=='active';h+='<div class=row><div class=n>'+esc(t.name)+'</div><div class=bar><div class=fill style="width:'+pct+'%"></div></div><div class=m><span>'+hs(t.done)+' / '+hs(t.total)+' · '+pct.toFixed(0)+'%</span><span>'+(act?hs(t.speed)+'/s':t.status)+'</span></div><div style=margin-top:6px>'+(act?'<button onclick="api(\'/pause?gid='+t.gid+'\').then(load)">Pause</button>':'<button onclick="api(\'/resume?gid='+t.gid+'\').then(load)">Resume</button>')+'</div></div>'});document.getElementById('list').innerHTML=h||'<p style=color:#94a3b8>No downloads.</p>'}).catch(function(){})}load();setInterval(load,1500);</script></body></html>"##;

fn launch_requests_hidden<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter().any(|arg| arg.as_ref() == "--hidden")
}

fn initial_launch_requests_hidden<I, S>(
    args: I,
    desktop_autostart_id: Option<&std::ffi::OsStr>,
    launched_desktop_file: Option<&std::ffi::OsStr>,
    configured_autostart_file: Option<&std::path::Path>,
) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    launch_requests_hidden(args)
        || desktop_autostart_id.is_some()
        || matches!(
            (launched_desktop_file, configured_autostart_file),
            (Some(launched), Some(configured)) if std::path::Path::new(launched) == configured
        )
}

/// Forward this process's own launch args to the already-running instance's bridge,
/// instead of losing them: tauri-plugin-single-instance's own D-Bus hand-off (which would
/// normally do this) is denied under strict snap confinement, and acquire_single_instance_lock
/// exits before that plugin ever gets a chance to run anyway. Best-effort — if the running
/// instance can't be reached (bridge not up yet, token unreadable), the args are just lost,
/// same as they'd be with no deep-link support at all.
fn forward_launch_args_to_running_instance(args: Vec<String>) {
    if args.is_empty() {
        return;
    }
    let Ok(token) =
        browser_bridge::load_or_create_bridge_token(&browser_bridge::bridge_token_file())
    else {
        return;
    };
    let Ok(client) = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
    else {
        return;
    };
    let _ = client
        .post("http://127.0.0.1:6802/launch-args")
        .header("X-DownMan-Token", token)
        .json(&json!({ "args": args }))
        .send();
}

/// GNOME's own idea of "primary display" (`~/.config/monitors.xml`, written by mutter
/// whenever display settings change). Returns the primary logicalmonitor's (x, y, scale).
/// Needed because GDK's Wayland backend has no way to report this itself — Wayland's
/// core protocol has no "primary output" concept at all, so `gdk_display_get_primary_
/// monitor()` (what tao's `primary_monitor()` calls) silently returns None there.
/// Disabled under Snap, where the compositor owns placement instead.
fn gnome_primary_monitor_logical() -> Option<(f64, f64, f64)> {
    if std::env::var_os("SNAP").is_some() {
        return None;
    }
    let home = settings::real_home_dir()?;
    let xml = std::fs::read_to_string(home.join(".config/monitors.xml")).ok()?;
    let block = xml
        .split("<logicalmonitor>")
        .find(|block| block.contains("<primary>yes</primary>"))?;
    let field = |tag: &str| -> Option<f64> {
        let open = format!("<{tag}>");
        let start = block.find(&open)? + open.len();
        let end = block[start..].find("<")? + start;
        block[start..end].trim().parse().ok()
    };
    Some((field("x")?, field("y")?, field("scale")?))
}

/// Computes and applies the centered position on GNOME's real primary monitor. Called
/// both before the window is shown and again shortly after (some Wayland/GNOME setups
/// re-place a window themselves the moment it transitions from hidden to mapped,
/// overriding whatever position was set while it was still hidden).
fn place_window_on_primary(win: &tauri::WebviewWindow) {
    let target = gnome_primary_monitor_logical()
        .and_then(|(x, y, scale)| {
            let target_physical = (x * scale, y * scale);
            win.available_monitors().ok()?.into_iter().min_by(|a, b| {
                let dist = |m: &tauri::window::Monitor| {
                    let p = *m.position();
                    let dx = p.x as f64 - target_physical.0;
                    let dy = p.y as f64 - target_physical.1;
                    dx * dx + dy * dy
                };
                dist(a).total_cmp(&dist(b))
            })
        })
        .or_else(|| win.primary_monitor().ok().flatten());
    if let Some(monitor) = target {
        let monitor_pos = *monitor.position();
        let monitor_size = *monitor.size();
        // Not win.outer_size(): while hidden/unrealized the window reports a bogus
        // placeholder size (observed: 52x46) instead of its real dimensions. Use
        // tauri.conf.json's own logical size (must match `windows[0].width/height`)
        // converted with the TARGET monitor's scale factor instead.
        let win_width = (1180.0 * monitor.scale_factor()).round() as i32;
        let win_height = (760.0 * monitor.scale_factor()).round() as i32;
        let x = monitor_pos.x + ((monitor_size.width as i32 - win_width) / 2).max(0);
        let y = monitor_pos.y + ((monitor_size.height as i32 - win_height) / 2).max(0);
        let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Backstop for tauri-plugin-single-instance below, whose D-Bus name-claim check is
    // silently denied under strict snap confinement (see acquire_single_instance_lock doc).
    if !acquire_single_instance_lock() {
        forward_launch_args_to_running_instance(std::env::args().skip(1).collect());
        eprintln!("DownMan is already running.");
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|_app, argv, _cwd| {
            // Second launch: reveal the already-running (possibly hidden) window
            // instead of starting a second copy. This is the reliable way back in
            // when the tray isn't visible (GNOME without an indicator extension).
            // Only reached when the D-Bus hand-off itself works (unconfined builds);
            // under strict snap confinement acquire_single_instance_lock's flock check
            // above already exited before this plugin's own detection ever fires.
            handle_launch_args(argv.iter().skip(1).cloned());
            if !launch_requests_hidden(&argv) {
                focus_main();
            }
        }))
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_deep_link::init())
        .manage(SourceEditRuntime::new(transfer_job_metadata))
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // Keep DownMan running in the background; only an explicit Quit
                // (tray or Settings) actually exits.
                api.prevent_close();
                let _ = window.hide();
                notify_background_once();
            } else if let tauri::WindowEvent::Focused(true) = event {
                // GNOME/Wayland often can't actually raise the window (see focus_main),
                // so the Critical attention request meant as a one-shot fallback never
                // gets auto-cleared by the compositor — the taskbar entry keeps
                // demanding attention indefinitely. Clear it once the user does focus.
                let _ = window.request_user_attention(None);
            }
        })
        .setup(|app| {
            APP.set(app.handle().clone()).ok();
            #[cfg(target_os = "linux")]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                // Needed for AppImages specifically (no fixed install path to bake a static
                // .desktop MimeType into ahead of time); harmless no-op for the deb/snap,
                // whose bundled .desktop file already declares the scheme statically.
                let _ = app.deep_link().register_all();
            }
            // This process's own launch args (e.g. invoked directly with a magnet: URI or
            // a .torrent/.metalink file, not via a second-instance hand-off) are processed
            // further down, once the aria2 engine is actually up.
            if let Err(error) = repair_autostart_entry() {
                eprintln!("DownMan autostart repair: {error}");
            }
            state_db::migrate_state_root(&legacy_state_dir(), &state_dir())
                .map_err(|error| format!("DownMan state migration: {error}"))?;
            profiles::initialize(&state_dir())
                .map_err(|error| format!("DownMan profile database: {error}"))?;
            initialize_global_schedule()
                .map_err(|error| format!("DownMan scheduler database: {error}"))?;
            initialize_bridge_token()
                .map_err(|error| format!("DownMan browser bridge: {error}"))?;
            load_download_dir();
            load_history();
            load_rules();
            load_categories();
            load_lifetime_stats();
            load_app_update_state();
            load_queues();
            load_qmember();
            load_grabbed();
            load_grab_sessions();
            load_trackers();
            load_history_limit();
            load_on_complete();
            load_dl_meta(scheduler_paused());
            load_ytdlp_cfg();
            match start_engine() {
                Ok(child) => {
                    app.manage(EngineProc(Mutex::new(Some(child))));
                }
                Err(e) => eprintln!("DownMan engine: {e}"),
            }
            start_bridge();
            start_watcher();
            restore_paused();
            // Now that the aria2 engine is up, handle this process's own launch args (e.g.
            // invoked directly with a magnet: URI or a .torrent/.metalink file, rather than
            // via a second-instance hand-off through /launch-args).
            handle_launch_args(std::env::args().skip(1));

            // Refresh BitTorrent trackers on launch and once a day after.
            std::thread::spawn(|| {
                loop {
                    std::thread::sleep(Duration::from_secs(5));
                    let _ = tauri::async_runtime::block_on(fetch_and_apply_trackers());
                    std::thread::sleep(Duration::from_secs(24 * 3600));
                }
            });

            // Keep yt-dlp current on our own schedule (independent of the distro
            // package): check on launch and once a day; only downloads when a newer
            // release exists. First run with nothing usable fetches one immediately.
            std::thread::spawn(|| {
                loop {
                    std::thread::sleep(Duration::from_secs(5));
                    tauri::async_runtime::block_on(ytdlp_autoupdate_tick());
                    std::thread::sleep(Duration::from_secs(24 * 3600));
                }
            });

            // Explicitly set the live window icon. On Linux the bundle/config icon is
            // only applied to the installed .desktop entry, not the running window, so
            // the titlebar/taskbar would otherwise show a generic icon in dev.
            if let Some(win) = app.get_webview_window("main")
                && let Ok(img) =
                    tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png"))
            {
                let _ = win.set_icon(img);
            }

            // Remembering size/position across launches turned out to actively hurt on
            // multi-monitor setups: a physical-pixel position/size captured on one
            // screen doesn't translate correctly to a different-scale-factor screen,
            // and can get "stuck" pinning the window to whichever monitor happens to
            // sit at logical (0,0) — not necessarily the primary one. So: no persisted
            // window state at all. Instead, explicitly center on the PRIMARY monitor
            // every launch, using the tested logical size from tauri.conf.json.
            if let Some(win) = app.get_webview_window("main") {
                place_window_on_primary(&win);
            }

            // The window is created hidden (`visible: false` in tauri.conf.json) so the
            // autostart entry — which launches us with `--hidden` — never flashes the UI
            // at login: hiding an already-visible window during setup is unreliable on
            // GNOME/Wayland and would let it appear briefly first. A manual launch shows
            // the window here; showing it also re-arms the title-bar min/max/close
            // buttons, which stay inert on GNOME/Wayland until the surface is reconfigured.
            let desktop_autostart_id = std::env::var_os("DESKTOP_AUTOSTART_ID");
            let launched_desktop_file = std::env::var_os("GIO_LAUNCHED_DESKTOP_FILE");
            let configured_autostart_file = autostart_file().ok();
            let start_hidden = initial_launch_requests_hidden(
                std::env::args(),
                desktop_autostart_id.as_deref(),
                launched_desktop_file.as_deref(),
                configured_autostart_file.as_deref(),
            );
            if !start_hidden && let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
                rearm_window_controls();
                // GNOME sometimes re-places a window itself right as it's mapped,
                // which can undo the pre-show positioning above — reassert it shortly
                // after show() too.
                let w2 = w.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(150));
                    place_window_on_primary(&w2);
                });
            }

            // System tray — best-effort (some Linux desktops need an indicator extension).
            // Tray gives quick Show/Pause/Resume/Quit while running. We deliberately do NOT
            // hide-on-close, because a tray icon can be invisible on GNOME without an
            // extension, which would strand the window with no way to restore it.
            //
            // Build the tray AFTER the GTK main loop has started: creating it during setup
            // (before the loop runs) can leave the menu-item labels blank on the very first
            // launch until the app is restarted. A short deferral lets GTK finish
            // initialising so the labels ("Quit DownMan", …) render the first time too.
            {
                let tray_handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(500));
                    let build_handle = tray_handle.clone();
                    let _ = tray_handle.run_on_main_thread(move || {
                        if let Err(e) = build_tray(&build_handle) {
                            eprintln!("DownMan tray: {e}");
                        }
                    });
                });
            }
            start_clipboard_watch(offer_clipboard_download);
            start_metered_watch(notify);
            start_telemetry(update_tray_tooltip);
            start_subscription_poller();
            start_app_update_check();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            add_download,
            pause,
            resume,
            source_edit_preview,
            source_edit_apply,
            pause_all,
            resume_all,
            remove,
            snapshot,
            organize,
            grab_hls,
            grab_site,
            redownload,
            retry_download,
            clear_gone,
            clear_cache,
            list_formats,
            set_global_option,
            engine_info,
            set_download_limit,
            reorder,
            set_selected_files,
            add_torrent,
            add_metalink,
            set_shutdown_when_done,
            set_av_scan,
            set_auto_extract,
            set_remote,
            remote_info,
            set_autostart,
            autostart_enabled,
            set_default_handlers,
            default_handlers_active,
            update_trackers,
            set_download_dir,
            get_trackers,
            set_trackers,
            add_trackers,
            clear_grab_request,
            get_rules,
            set_rules,
            get_categories,
            set_categories,
            get_queues,
            set_queues,
            set_queue_running,
            assign_queue,
            grabber_start,
            grabber_get,
            grabber_cancel,
            grab_session_pause,
            grab_session_resume,
            grab_session_remove,
            grab_session_delete,
            grab_session_retry,
            grabber_download,
            grab_sessions,
            set_confirm_downloads,
            confirm_pending,
            confirm_pending_torrent,
            cancel_pending,
            pick_folder,
            open_path,
            reveal_path,
            delete_file,
            rename_file,
            move_file,
            set_organize,
            quit_app,
            set_history_limit,
            export_history,
            lifetime_stats,
            reset_lifetime_stats,
            set_on_complete,
            set_download_on_complete,
            verify_checksum,
            set_dl_meta,
            get_dl_meta,
            bridge_info,
            bridge_pairing_begin,
            bridge_pairing_cancel,
            bridge_token_rotate,
            import_urls,
            extension_paths,
            update_ytdlp,
            ytdlp_version,
            js_runtime_status,
            ytdlp_auto_update,
            set_ytdlp_auto_update,
            app_update_check,
            set_clipboard_watch,
            set_metered_pause,
            set_power_block,
            set_speed_limit_state,
            open_url,
            list_download_profiles,
            active_download_profile,
            save_download_profile,
            set_active_download_profile,
            delete_download_profile,
            media_policy_validate,
            extractor_archive_status,
            extractor_archive_export,
            archive_export_m3u,
            preflight_batch,
            preflight_get,
            preflight_select,
            preflight_commit,
            scheduler_get,
            scheduler_set,
            job_policy_get,
            job_policy_set,
            job_policy_clear,
            subscription_list,
            subscription_upsert,
            subscription_delete,
            subscription_run_now,
            subscription_export_m3u,
            review_inbox_page,
            review_inbox_select,
            review_inbox_dismiss,
            review_inbox_download,
            yt_search_start,
            yt_search_page,
            yt_search_select,
            yt_search_cancel,
            yt_search_download,
            collection_inspect_start,
            collection_inspect_page,
            collection_select_items,
            collection_enqueue_selected,
            collection_cancel,
        ])
        .build(tauri::generate_context!())
        .expect("error while building DownMan")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                stop_engine(app);
            }
        });
}

fn build_tray(app: &tauri::AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    use tauri::menu::{CheckMenuItem, Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let show = MenuItem::with_id(app, "show", "Show DownMan", true, None::<&str>)?;
    let pa = MenuItem::with_id(app, "pauseall", "Pause all", true, None::<&str>)?;
    let ra = MenuItem::with_id(app, "resumeall", "Resume all", true, None::<&str>)?;
    let limit = CheckMenuItem::with_id(
        app,
        "limit",
        "Speed limit",
        true,
        LIMIT_ON.load(Ordering::Relaxed),
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", "Quit DownMan", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &pa, &ra, &limit, &quit])?;
    TRAY_LIMIT.set(limit).ok();

    let reveal = |_app: &tauri::AppHandle| {
        focus_main();
    };

    // Dedicated bright tray emblem (the chest "D + down arrow"). The full app icon is a
    // dark tile that's invisible on dark system trays, so we embed a high-contrast mark.
    const TRAY_RGBA: &[u8] = include_bytes!("../icons/tray_rgba.bin");
    let icon = tauri::image::Image::new(TRAY_RGBA, 64, 64);
    TrayIconBuilder::with_id("downman-tray")
        .icon(icon)
        .tooltip("DownMan")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, e| match e.id.as_ref() {
            "show" => {
                focus_main();
            }
            "pauseall" => {
                tauri::async_runtime::spawn(async {
                    let _ = pause_all().await;
                });
            }
            "resumeall" => {
                tauri::async_runtime::spawn(async {
                    let _ = resume_all().await;
                });
            }
            "limit" => {
                // Toggle the global download cap between the configured limit and off.
                let on = !LIMIT_ON.load(Ordering::Relaxed);
                LIMIT_ON.store(on, Ordering::Relaxed);
                if let Some(item) = TRAY_LIMIT.get() {
                    let _ = item.set_checked(on);
                }
                let val = if on {
                    limit_val()
                        .lock()
                        .map(|v| v.clone())
                        .unwrap_or_else(|_| "1M".into())
                } else {
                    "0".into()
                };
                if let Some(c) = ARIA2.get() {
                    let c = c.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = c
                            .change_global_option(json!({ "max-overall-download-limit": val }))
                            .await;
                    });
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(move |tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                reveal(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_auto_capture_tracks_additions_without_enabling_all_defaults() {
        assert_eq!(default_rules()["authenticatedTakeover"], false);
        let previous = json!([
            {"name":"Images","exts":["png"],"folder":"Images"},
            {"name":"Other","exts":["json"],"folder":"Other"}
        ]);
        let current = json!([
            {"name":"Images","exts":["png", "jpg"],"folder":"Images"},
            {"name":"Other","exts":["json", ".wasm"],"folder":"Other"}
        ]);
        let added =
            category_auto_capture_additions(&previous, &current, &["ZIP".into(), "WASM".into()]);
        assert_eq!(added, vec!["JPG", "JSON"]);

        let unchanged_defaults =
            category_auto_capture_additions(&default_categories(), &default_categories(), &[]);
        assert!(unchanged_defaults.is_empty());
    }

    #[test]
    fn hidden_launch_detection_is_shared_by_initial_and_duplicate_launches() {
        assert!(launch_requests_hidden(["/usr/bin/downman", "--hidden"]));
        assert!(!launch_requests_hidden(["/usr/bin/downman"]));
        assert!(initial_launch_requests_hidden(
            ["/usr/bin/downman"],
            Some(std::ffi::OsStr::new("gnome-session-id")),
            None,
            None
        ));
        let autostart = std::path::Path::new("/home/user/.config/autostart/downman.desktop");
        assert!(initial_launch_requests_hidden(
            ["/usr/bin/downman"],
            None,
            Some(autostart.as_os_str()),
            Some(autostart)
        ));
        assert!(!initial_launch_requests_hidden(
            ["/usr/bin/downman"],
            None,
            Some(std::ffi::OsStr::new(
                "/usr/share/applications/downman.desktop"
            )),
            Some(autostart)
        ));
        assert!(!initial_launch_requests_hidden(
            ["/usr/bin/downman"],
            None,
            None,
            Some(autostart)
        ));
    }

    #[test]
    fn autostart_entry_always_requests_a_hidden_launch() {
        let entry = autostart_entry(std::path::Path::new("/opt/Down Man/downman"));
        assert!(entry.contains("Exec=\"/opt/Down Man/downman\" --hidden\n"));
        assert!(entry.contains("X-GNOME-Autostart-enabled=true\n"));
    }

    #[test]
    fn stale_enabled_autostart_entry_is_repaired_without_reenabling_disabled_entries() {
        let root = std::env::temp_dir().join(format!(
            "downman-autostart-repair-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let file = root.join("autostart/downman.desktop");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            &file,
            "[Desktop Entry]\nExec=/usr/bin/downman\nX-GNOME-Autostart-enabled=true\n",
        )
        .unwrap();

        assert!(
            repair_autostart_entry_at(&file, std::path::Path::new("/usr/bin/downman")).unwrap()
        );
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            autostart_entry(std::path::Path::new("/usr/bin/downman"))
        );
        assert!(
            !repair_autostart_entry_at(&file, std::path::Path::new("/usr/bin/downman")).unwrap()
        );

        let disabled = "[Desktop Entry]\nExec=/usr/bin/downman\nHidden=true\n";
        std::fs::write(&file, disabled).unwrap();
        assert!(
            !repair_autostart_entry_at(&file, std::path::Path::new("/usr/bin/downman")).unwrap()
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), disabled);

        let disabled = "[Desktop Entry]\nExec=/usr/bin/downman\nX-GNOME-Autostart-enabled=false\n";
        std::fs::write(&file, disabled).unwrap();
        assert!(
            !repair_autostart_entry_at(&file, std::path::Path::new("/usr/bin/downman")).unwrap()
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), disabled);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn bridge_tokens_persist_privately_and_compare_without_shortcuts() {
        use std::os::unix::fs::PermissionsExt;

        let root = std::env::temp_dir().join(format!(
            "downman-bridge-token-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let path = root.join("token");
        let first = load_or_create_bridge_token(&path).unwrap();
        let second = load_or_create_bridge_token(&path).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.len(), 48);
        assert!(token_matches(&first, &second));
        assert!(!token_matches(&first, &format!("{}x", &second[..47])));
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(pairing_is_open(100, 101));
        assert!(!pairing_is_open(102, 101));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn source_resume_requires_matching_strong_etag_and_size() {
        let original = ResourceIdentity {
            size: Some(1024),
            strong_etag: Some("\"same\"".into()),
        };
        assert!(identities_allow_resume(&original, &original));
        assert!(!identities_allow_resume(
            &original,
            &ResourceIdentity {
                size: Some(2048),
                strong_etag: Some("\"same\"".into()),
            }
        ));
        assert!(!identities_allow_resume(
            &original,
            &ResourceIdentity {
                size: Some(1024),
                strong_etag: Some("\"different\"".into()),
            }
        ));
        assert!(!identities_allow_resume(
            &original,
            &ResourceIdentity {
                size: Some(1024),
                strong_etag: None,
            }
        ));
    }

    #[test]
    fn authenticated_takeover_accepts_only_bounded_get_credentials() {
        let request = BrowserTakeoverRequest {
            claim_id: "browser-17-request-4".into(),
            url: "https://files.test/export".into(),
            request: BrowserReplayRequest {
                method: "GET".into(),
                url: "https://files.test/export".into(),
                headers: vec![
                    BrowserRequestHeader {
                        name: "cookie".into(),
                        value: "session=secret".into(),
                    },
                    BrowserRequestHeader {
                        name: "referer".into(),
                        value: "https://app.test/".into(),
                    },
                ],
            },
            response: BrowserResponseEvidence {
                status_code: 200,
                ..Default::default()
            },
            ..Default::default()
        };
        let headers = validate_takeover_request(&request).unwrap();
        assert_eq!(
            headers.get(reqwest::header::COOKIE).unwrap(),
            "session=secret"
        );

        let mut post = request.clone();
        post.request.method = "POST".into();
        assert!(validate_takeover_request(&post).is_err());

        let mut mismatched = request.clone();
        mismatched.request.url = "https://other.test/export".into();
        assert!(validate_takeover_request(&mismatched).is_err());

        let mut forbidden = request;
        forbidden.request.headers.push(BrowserRequestHeader {
            name: "Range".into(),
            value: "bytes=0-".into(),
        });
        assert!(validate_takeover_request(&forbidden).is_err());
    }

    #[test]
    fn authenticated_takeover_rejects_login_pages_and_signature_mismatches() {
        assert!(
            validate_takeover_prefix(b"PK\x03\x04payload", "export.zip", "application/zip").is_ok()
        );
        assert!(
            validate_takeover_prefix(
                b"<!doctype html><title>Sign in</title>",
                "export.zip",
                "text/html"
            )
            .is_err()
        );
        assert!(validate_takeover_prefix(b"not a zip", "export.zip", "application/zip").is_err());
        assert!(validate_takeover_prefix(b"%PDF-1.7", "report.pdf", "application/pdf").is_ok());
    }

    #[test]
    fn takeover_diagnostics_discard_unrecognized_secret_fields() {
        takeover_diagnostics().lock().unwrap().clear();
        record_takeover_diagnostic(&json!({
            "downloadId": 42,
            "stage": "context",
            "method": "GET",
            "hasContext": true,
            "hasCredentials": true,
            "hasResponse": false,
            "url": "https://files.test/export?token=secret-value",
            "headers": [{ "name": "Cookie", "value": "session=secret-value" }]
        }));
        let event = takeover_diagnostics()
            .lock()
            .unwrap()
            .back()
            .cloned()
            .unwrap();
        assert_eq!(event["downloadId"], 42);
        assert_eq!(event["stage"], "context");
        assert_eq!(event["hasCredentials"], true);
        assert!(!event.to_string().contains("secret-value"));
        takeover_diagnostics().lock().unwrap().clear();
    }

    #[tokio::test]
    async fn authenticated_takeover_requires_confirmation_and_honors_download_later() {
        let body = b"PK\x03\x04authenticated archive payload".to_vec();
        let spawn_fixture = |claim_id: &str| {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let expected_body = body.clone();
            let server = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                let mut chunk = [0u8; 1024];
                loop {
                    let read = stream.read(&mut chunk).unwrap();
                    request.extend_from_slice(&chunk[..read]);
                    if read == 0 || request.windows(4).any(|window| window == b"\r\n\r\n") {
                        break;
                    }
                }
                let request = String::from_utf8_lossy(&request).to_ascii_lowercase();
                assert!(request.contains("cookie: session=fixture-secret"));
                assert!(request.contains("accept-encoding: identity"));
                let headers = "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Disposition: attachment; filename=account.zip\r\nETag: \"fixture\"\r\nConnection: close\r\n\r\n";
                stream.write_all(headers.as_bytes()).unwrap();
                stream.write_all(&expected_body).unwrap();
            });
            let url = format!("http://{address}/account/export");
            let request = BrowserTakeoverRequest {
                claim_id: claim_id.to_string(),
                url: url.clone(),
                filename: "opaque".into(),
                content_type: "application/zip".into(),
                request: BrowserReplayRequest {
                    method: "GET".into(),
                    url,
                    headers: vec![BrowserRequestHeader {
                        name: "Cookie".into(),
                        value: "session=fixture-secret".into(),
                    }],
                },
                response: BrowserResponseEvidence {
                    status_code: 200,
                    content_type: "application/zip".into(),
                    content_disposition: "attachment; filename=account.zip".into(),
                    etag: "\"fixture\"".into(),
                    ..Default::default()
                },
            };
            (request, server)
        };
        set_confirm_downloads(true);

        let (cancel_request, cancel_server) = spawn_fixture("browser-confirm-cancel");
        let cancel_id =
            start_authenticated_takeover(cancel_request, Arc::new(AtomicBool::new(false)))
                .await
                .unwrap();
        assert!(cancel_id.starts_with("pend-auth-"));
        let cancel_item = pending()
            .lock()
            .unwrap()
            .iter()
            .find(|item| item.get("id").and_then(Value::as_str) == Some(&cancel_id))
            .cloned()
            .unwrap();
        assert_eq!(cancel_item["kind"], "browser-auth");
        assert_eq!(cancel_item["forcePrompt"], true);
        assert!(!cancel_item.to_string().contains("fixture-secret"));
        assert!(
            pending_auth_transfers()
                .lock()
                .unwrap()
                .contains_key(&cancel_id)
        );
        cancel_pending(cancel_id.clone()).await;
        assert!(
            !pending_auth_transfers()
                .lock()
                .unwrap()
                .contains_key(&cancel_id)
        );
        assert!(
            !pending()
                .lock()
                .unwrap()
                .iter()
                .any(|item| item.get("id").and_then(Value::as_str) == Some(&cancel_id))
        );
        cancel_server.join().unwrap();

        let (confirm_request, confirm_server) = spawn_fixture("browser-confirm-start");
        let pending_id =
            start_authenticated_takeover(confirm_request, Arc::new(AtomicBool::new(false)))
                .await
                .unwrap();
        let root = std::env::temp_dir().join(format!("downman-auth-stream-{}", now_ms()));
        std::fs::create_dir_all(&root).unwrap();
        let final_path = root.join("chosen-name.zip");
        let gid = confirm_pending(
            pending_id.clone(),
            "chosen-name.zip".into(),
            root.display().to_string(),
            true,
        )
        .await;
        let gid = gid.unwrap();
        assert!(
            !pending_auth_transfers()
                .lock()
                .unwrap()
                .contains_key(&pending_id)
        );
        assert_eq!(
            site_jobs()
                .lock()
                .unwrap()
                .iter()
                .find(|job| job.get("gid").and_then(Value::as_str) == Some(&gid))
                .and_then(|job| job.get("status"))
                .and_then(Value::as_str),
            Some("paused")
        );
        assert!(!final_path.exists());
        resume(gid.clone()).await.unwrap();
        for _ in 0..100 {
            let complete = site_jobs()
                .lock()
                .unwrap()
                .iter()
                .find(|job| job.get("gid").and_then(Value::as_str) == Some(&gid))
                .and_then(|job| job.get("status"))
                .and_then(Value::as_str)
                == Some("complete");
            if complete {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        assert_eq!(std::fs::read(&final_path).unwrap(), body);
        let recorded_job = site_jobs()
            .lock()
            .unwrap()
            .iter()
            .find(|job| job.get("gid").and_then(Value::as_str) == Some(&gid))
            .cloned()
            .unwrap();
        assert_eq!(
            recorded_job.get("status").and_then(Value::as_str),
            Some("complete")
        );
        assert!(!recorded_job.to_string().contains("fixture-secret"));
        remove(gid).await.unwrap();
        std::fs::remove_dir_all(root).unwrap();
        confirm_server.join().unwrap();
    }

    #[tokio::test]
    async fn authenticated_job_pause_resume_and_remove_use_memory_control() {
        let gid = format!("site-auth-control-{}", now_ms());
        let control = AuthTransferControl {
            cancelled: Arc::new(AtomicBool::new(false)),
            paused: Arc::new(AtomicBool::new(false)),
        };
        auth_transfers()
            .lock()
            .unwrap()
            .insert(gid.clone(), control.clone());
        site_jobs().lock().unwrap().push(json!({
            "gid": gid,
            "status": "active",
            "files": [{ "path": "/tmp/auth-control", "uris": [] }],
            "dmKind": "browser-auth"
        }));

        pause(gid.clone()).await.unwrap();
        assert!(control.paused.load(Ordering::Relaxed));
        resume(gid.clone()).await.unwrap();
        assert!(!control.paused.load(Ordering::Relaxed));
        remove(gid.clone()).await.unwrap();
        assert!(control.cancelled.load(Ordering::Relaxed));
        assert!(
            !site_jobs()
                .lock()
                .unwrap()
                .iter()
                .any(|job| job.get("gid").and_then(Value::as_str) == Some(&gid))
        );
    }

    #[test]
    fn source_edit_accepts_only_http_urls_and_removes_fragments() {
        assert_eq!(
            normalized_edit_url(" https://example.test/file.zip#fragment ").unwrap(),
            "https://example.test/file.zip"
        );
        assert!(normalized_edit_url("file:///tmp/file.zip").is_err());
        assert!(normalized_edit_url("magnet:?xt=urn:btih:abc").is_err());
    }

    #[test]
    fn app_versions_compare_numeric_release_triplets() {
        assert!(version_is_newer("v1.2.0", "1.1.9"));
        assert!(version_is_newer("2.0", "1.99.99"));
        assert!(!version_is_newer("1.2.0", "1.2.0"));
        assert!(!version_is_newer("1.1.9", "1.2.0"));
        assert_eq!(version_triplet("v1.2.3-beta.1"), Some([1, 2, 3]));
    }

    #[test]
    fn removed_queue_assignments_fall_back_to_main() {
        let queues = json!([
            {"id":"main","name":"Main"},
            {"id":"video","name":"Video"}
        ]);
        let mut memberships = json!({
            "https://one.test": "deleted",
            "https://two.test": "video",
            "https://three.test": null
        });
        assert!(normalize_queue_memberships(&queues, &mut memberships));
        assert_eq!(memberships["https://one.test"], "main");
        assert_eq!(memberships["https://two.test"], "video");
        assert_eq!(memberships["https://three.test"], "main");
    }

    #[test]
    fn desktop_exec_argument_is_quoted_and_escaped() {
        let path = std::path::Path::new(r#"/tmp/Down Man/100%/$build\"`/downman"#);
        assert_eq!(
            desktop_exec_arg(path),
            r#""/tmp/Down Man/100%%/\$build\\\"\`/downman""#
        );
    }

    #[test]
    fn unwrap_media() {
        assert_eq!(
            unwrap_media_url("https://www.reddit.com/media?url=https%3A%2F%2Fi.redd.it%2Fabc.gif"),
            "https://i.redd.it/abc.gif"
        );
        assert_eq!(
            unwrap_media_url("https://example.com/page"),
            "https://example.com/page"
        );
        // Extra query params after the wrapped URL are dropped with the &-split.
        assert_eq!(
            unwrap_media_url(
                "https://www.reddit.com/media?url=https%3A%2F%2Fi.redd.it%2Fx.png&foo=1"
            ),
            "https://i.redd.it/x.png"
        );
    }

    #[test]
    fn direct_file_detection() {
        assert!(is_direct_file_url("https://cdn.example.com/v.mp4"));
        assert!(is_direct_file_url("https://i.redd.it/a.gif?w=1"));
        assert!(is_direct_file_url("https://x.com/p.PNG"));
        assert!(!is_direct_file_url("https://youtube.com/watch?v=xyz"));
        assert!(!is_direct_file_url("https://cdn.example.com/master.m3u8"));
        assert!(!is_direct_file_url("https://example.com/file"));
    }

    #[test]
    fn manifest_evidence_overrides_a_misleading_mp4_extension() {
        let candidate = MediaCandidate {
            url: "https://cdn.example.com/vid.mp4".into(),
            kind: "manifest".into(),
            content_type: Some("application/vnd.apple.mpegurl".into()),
        };
        assert_eq!(
            route_from_media_evidence(&candidate.kind, candidate.content_type.as_deref()),
            Some(Route::Ytdlp)
        );
        assert!(is_direct_file_url(&candidate.url));
        assert!(!should_shortcut_site_to_direct(&candidate.url, true));
        assert!(should_shortcut_site_to_direct(&candidate.url, false));
    }

    #[test]
    fn media_transport_retry_is_limited_to_tls_and_connection_resets() {
        assert!(retryable_media_transport_error(
            "curl: (35) Recv failure: Connection reset by peer"
        ));
        assert!(retryable_media_transport_error(
            "SSL/TLS handshake failure: Error in the pull function"
        ));
        assert!(!retryable_media_transport_error(
            "HTTP Error 404: Not Found"
        ));
        assert!(!retryable_media_transport_error(
            "Requested format is not available"
        ));
    }

    #[test]
    fn ffmpeg_progress_records_publish_bytes_elapsed_time_and_processing_speed() {
        let mut record = FfmpegProgressRecord::default();
        assert_eq!(
            consume_ffmpeg_progress_line(&mut record, "total_size=262192"),
            Some(false)
        );
        assert_eq!(
            consume_ffmpeg_progress_line(&mut record, "out_time_us=3669333"),
            Some(false)
        );
        assert_eq!(
            consume_ffmpeg_progress_line(&mut record, "speed=3.67x"),
            Some(false)
        );
        assert_eq!(
            consume_ffmpeg_progress_line(&mut record, "progress=continue"),
            Some(true)
        );
        assert_eq!(record.total_size, 262_192);
        assert_eq!(record.out_time_us, 3_669_333);
        assert_eq!(record.processing_speed, "3.67x");
        assert_eq!(
            consume_ffmpeg_progress_line(&mut record, "not_progress=ignored"),
            None
        );
    }

    #[test]
    fn ytdlp_estimates_can_shrink_without_being_max_clamped() {
        let mut state = YtdlpProgressState::default();
        let first =
            accumulate_ytdlp_progress(&mut state, 40 * 1024 * 1024, None, Some(1100 * 1024 * 1024));
        let revised =
            accumulate_ytdlp_progress(&mut state, 50 * 1024 * 1024, None, Some(650 * 1024 * 1024));
        assert_eq!(first.total, Some(1100 * 1024 * 1024));
        assert_eq!(revised.total, Some(650 * 1024 * 1024));
        assert_eq!(revised.completed, 50 * 1024 * 1024);
        assert!(revised.total_is_estimate);
    }

    #[test]
    fn ytdlp_phase_reset_accumulates_actual_bytes_not_the_previous_estimate() {
        let mut state = YtdlpProgressState::default();
        let video = accumulate_ytdlp_progress(&mut state, 100, None, Some(1000));
        let audio = accumulate_ytdlp_progress(&mut state, 10, None, Some(100));
        assert_eq!(video.completed, 100);
        assert_eq!(video.total, Some(1000));
        assert_eq!(audio.completed, 110);
        assert_eq!(audio.total, Some(200));
        assert!(audio.total_is_estimate);

        let exact = accumulate_ytdlp_progress(&mut state, 20, Some(120), Some(500));
        assert_eq!(exact.total, Some(220));
        assert!(!exact.total_is_estimate);
    }

    #[test]
    fn media_title_precedes_the_temporary_source_url() {
        let task = json!({
            "dmTitle": "Resolved title",
            "files": [{ "path": "https://example.test/watch/opaque" }]
        });
        assert_eq!(task_name(&task), "Resolved title");
    }

    #[test]
    fn downloaded_media_rejects_stream_metadata_masquerading_as_video() {
        assert_eq!(
            media_payload_issue_from_prefix(b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\n"),
            Some(MediaPayloadIssue::HlsManifest)
        );
        assert_eq!(
            media_payload_issue_from_prefix(b"<?xml version=\"1.0\"?><MPD></MPD>"),
            Some(MediaPayloadIssue::DashManifest)
        );
        assert_eq!(
            media_payload_issue_from_prefix(b"<!doctype html><html></html>"),
            Some(MediaPayloadIssue::Html)
        );
        assert_eq!(
            media_payload_issue_from_prefix(br#"{"stream":"master"}"#),
            Some(MediaPayloadIssue::Json)
        );
        assert_eq!(
            media_payload_issue_from_prefix(b"\0\0\0\x18ftypisom\0\0\0\0isom"),
            None
        );

        let path = std::env::temp_dir().join(format!(
            "downman-manifest-output-{}-{}.mp4",
            std::process::id(),
            now_ms()
        ));
        std::fs::write(&path, b"#EXTM3U\n#EXT-X-VERSION:3\n").unwrap();
        assert_eq!(
            downloaded_media_payload_issue(&path),
            Some(MediaPayloadIssue::HlsManifest)
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn old_download_metadata_deserializes_without_direct_media_retry_context() {
        let metadata: DlMeta =
            serde_json::from_str(r#"{"profile_id":"best","source_edits":[]}"#).unwrap();
        assert_eq!(metadata.profile_id, "best");
        assert!(metadata.direct_media_retry.is_none());
    }

    #[test]
    fn markdown_and_debian_packages_have_expected_defaults() {
        let rules = default_rules();
        let extensions: HashSet<&str> = rules["autoExts"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|value| value.as_str())
            .collect();
        assert!(extensions.contains("MD"));
        assert!(extensions.contains("DEB"));

        let categories = default_categories();
        let owner = |extension: &str| {
            categories.as_array().unwrap().iter().find_map(|category| {
                category["exts"]
                    .as_array()
                    .filter(|items| items.iter().any(|item| item.as_str() == Some(extension)))
                    .and_then(|_| category["name"].as_str())
            })
        };
        assert_eq!(owner("md"), Some("Documents"));
        assert_eq!(owner("deb"), Some("Programs"));
        let deb_owners = categories
            .as_array()
            .unwrap()
            .iter()
            .filter(|category| {
                category["exts"]
                    .as_array()
                    .map(|items| items.iter().any(|item| item.as_str() == Some("deb")))
                    .unwrap_or(false)
            })
            .count();
        assert_eq!(deb_owners, 1);
    }

    #[test]
    fn browser_import_is_restricted_to_downloads_descendants() {
        let downloads = std::path::Path::new("/home/user/Downloads");
        assert!(browser_import_path_allowed(
            std::path::Path::new("/home/user/Downloads/CHANGELOG.md"),
            downloads
        ));
        assert!(browser_import_path_allowed(
            std::path::Path::new("/home/user/Downloads/sub/file.md"),
            downloads
        ));
        assert!(!browser_import_path_allowed(downloads, downloads));
        assert!(!browser_import_path_allowed(
            std::path::Path::new("/home/user/Downloads-evil/file.md"),
            downloads
        ));
        assert!(!browser_import_path_allowed(
            std::path::Path::new("/etc/passwd"),
            downloads
        ));
    }

    #[test]
    fn browser_import_rejects_html_masquerading_as_an_archive() {
        let path = std::env::temp_dir().join(format!(
            "downman-browser-login-{}-{}.zip",
            std::process::id(),
            now_ms()
        ));
        std::fs::write(&path, b"<!doctype html><html><title>Sign in</title></html>").unwrap();
        let error = validate_browser_file_content(&path, "drive-download.zip").unwrap_err();
        assert!(error.contains("sign-in web page"));
        assert!(validate_browser_file_content(&path, "saved.html").is_ok());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn stream_and_torrent_detection() {
        assert!(is_stream_manifest("https://x.com/live/master.m3u8?tok=1"));
        assert!(is_stream_manifest("https://x.com/vod.mpd"));
        assert!(!is_stream_manifest("https://x.com/v.mp4"));
        assert!(is_torrent_like("magnet:?xt=urn:btih:abc"));
        assert!(is_torrent_like("https://x.com/file.torrent?dl=1"));
        assert!(!is_torrent_like("https://x.com/file.zip"));
    }

    #[test]
    fn ctype_to_ext() {
        assert_eq!(ext_for_ctype("image/png"), Some("png"));
        assert_eq!(ext_for_ctype("image/png; charset=binary"), Some("png"));
        assert_eq!(ext_for_ctype("video/mp4"), Some("mp4"));
        assert_eq!(ext_for_ctype("audio/mpeg"), Some("mp3"));
        assert_eq!(ext_for_ctype("text/html"), None);
    }

    #[test]
    fn filename_ext_completion() {
        assert_eq!(
            filename_with_ext("https://dummyimage.com/200", Some("image/png")),
            "200.png"
        );
        assert_eq!(
            filename_with_ext("https://x.com/photo.jpg", Some("image/png")),
            "photo.jpg"
        );
        assert_eq!(filename_with_ext("https://x.com/file", None), "file");
        assert_eq!(
            filename_with_ext("https://x.com/file", Some("text/html")),
            "file"
        );
    }

    #[test]
    fn content_disposition_names() {
        assert_eq!(
            cd_filename("attachment; filename=\"a.zip\""),
            Some("a.zip".into())
        );
        assert_eq!(
            cd_filename("attachment; filename*=UTF-8''x%20y.pdf"),
            Some("x y.pdf".into())
        );
        // RFC 5987 name wins over the plain one.
        assert_eq!(
            cd_filename("attachment; filename=\"plain.bin\"; filename*=UTF-8''real.iso"),
            Some("real.iso".into())
        );
        assert_eq!(cd_filename("inline"), None);
    }

    #[test]
    fn url_filenames() {
        assert_eq!(
            url_filename("https://x.com/a/b/video.mp4?dl=1"),
            "video.mp4"
        );
        assert_eq!(url_filename("https://x.com/a%20b.zip"), "a b.zip");
        assert_eq!(url_filename("https://x.com/"), "x.com");
    }

    #[test]
    fn ytdlp_hosts() {
        assert!(is_known_ytdlp_host("https://www.youtube.com/watch?v=1"));
        assert!(is_known_ytdlp_host(
            "https://www.youtube-nocookie.com/embed/1"
        ));
        assert!(is_known_ytdlp_host("https://youtu.be/1"));
        assert!(is_known_ytdlp_host("https://old.reddit.com/r/videos/1"));
        assert!(!is_known_ytdlp_host("https://example.com/watch"));
        assert!(!is_known_ytdlp_host("https://notyoutube.dev/"));
    }

    #[test]
    fn media_bundle_preserves_rank_and_signed_urls() {
        let value = json!({
            "schemaVersion": 2,
            "candidates": [
                { "url": "https://cdn.test/video?token=raw-a", "kind": "file", "contentType": "video/mp4" },
                { "url": "https://cdn.test/master?sig=raw-b", "kind": "manifest", "contentType": "application/vnd.apple.mpegurl" },
                { "url": "https://cdn.test/video?token=raw-a", "kind": "file" }
            ]
        });
        let candidates = media_candidates(&value).unwrap();
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0].url, "https://cdn.test/video?token=raw-a");
        assert_eq!(candidates[1].kind, "manifest");
    }

    #[test]
    fn explicit_media_choice_selects_only_that_candidate() {
        let value = json!({
            "schemaVersion": 2,
            "selectedIndex": 1,
            "candidates": [
                { "url": "https://one.test/video", "kind": "file" },
                { "url": "https://two.test/master", "kind": "manifest" }
            ]
        });
        let candidates = media_candidates(&value).unwrap();
        assert_eq!(
            candidates,
            vec![MediaCandidate {
                url: "https://two.test/master".into(),
                kind: "manifest".into(),
                content_type: None,
            }]
        );
    }

    #[test]
    fn media_bundle_rejects_unknown_schema_and_non_http_sources() {
        assert!(media_candidates(&json!({ "schemaVersion": 1, "candidates": [] })).is_err());
        assert!(
            media_candidates(&json!({
                "schemaVersion": 2,
                "candidates": [{ "url": "blob:https://example.test/id", "kind": "file" }]
            }))
            .is_err()
        );
    }

    #[test]
    fn ytdlp_output_stem_avoids_existing_quality_downloads() {
        let dir = std::env::temp_dir().join(format!("downman-ytdlp-name-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Same title.mp4"), b"old").unwrap();
        let (stem, reservation) = unique_ytdlp_stem(&dir, "Same title.mp4");
        assert_eq!(stem, "Same title (1)");
        assert!(reserved().lock().unwrap().contains(&reservation));
        unreserve(&reservation);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ytdlp_quality_token_uses_height_fallback_instead_of_raw_format_id() {
        assert_eq!(
            ytdlp_format("quality:480"),
            vec![
                "-f",
                "bv*[height<=480]+ba/b[height<=480]/b",
                "--merge-output-format",
                "mp4"
            ]
        );
        // Existing raw selectors remain supported for persisted/advanced jobs.
        assert_eq!(ytdlp_format("135+bestaudio/135")[1], "135+bestaudio/135");
        // Malformed internal tokens cannot become an unbounded height expression.
        assert_eq!(ytdlp_format("quality:99999")[1], "quality:99999");
    }

    #[test]
    fn site_job_pause_resume_and_remove_controls_process_group() {
        let id = format!("site-test-{}", now_ms());
        let mut child = Command::new("sleep")
            .arg("30")
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = child.id();
        site_processes().lock().unwrap().insert(id.clone(), pid);
        site_jobs()
            .lock()
            .unwrap()
            .push(json!({ "gid": id, "status": "active" }));

        tauri::async_runtime::block_on(pause(id.clone())).unwrap();
        assert_eq!(
            site_jobs()
                .lock()
                .unwrap()
                .iter()
                .find(|job| job["gid"] == id)
                .unwrap()["status"],
            json!("paused")
        );
        let stopped = Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&stopped.stdout).contains('T'));

        tauri::async_runtime::block_on(resume(id.clone())).unwrap();
        assert_eq!(
            site_jobs()
                .lock()
                .unwrap()
                .iter()
                .find(|job| job["gid"] == id)
                .unwrap()["status"],
            json!("active")
        );

        tauri::async_runtime::block_on(remove(id.clone())).unwrap();
        let _ = child.wait();
        assert!(
            !site_jobs()
                .lock()
                .unwrap()
                .iter()
                .any(|job| job["gid"] == id)
        );
        assert!(!site_processes().lock().unwrap().contains_key(&id));
    }

    fn retry_task(gid: &str, status: &str, url: &str) -> Value {
        json!({
            "gid": gid,
            "status": status,
            "files": [{ "path": format!("/tmp/{gid}"), "uris": [{ "uri": url }] }]
        })
    }

    #[test]
    fn retry_chain_hides_failed_predecessors_when_successor_is_live() {
        let url = "https://files.test/app.exe?token=same";
        let active = json!([retry_task("new", "paused", url)]);
        let waiting = json!([]);
        let mut stopped = json!([
            retry_task("old-2", "error", url),
            retry_task("old-1", "error", url),
            retry_task("completed", "complete", url)
        ]);
        let removed = collapse_retry_predecessors(&mut stopped, &[&active, &waiting]);
        assert_eq!(stopped.as_array().unwrap().len(), 1);
        assert_eq!(stopped[0]["gid"], json!("completed"));
        assert_eq!(removed, vec!["old-2", "old-1"]);
    }

    #[test]
    fn retry_chain_keeps_failed_predecessors_hidden_after_successor_completes() {
        let url = "https://files.test/app.exe?token=same";
        let mut stopped = json!([
            retry_task("completed", "complete", url),
            retry_task("failed", "error", url)
        ]);
        let removed = collapse_retry_predecessors(&mut stopped, &[]);
        assert_eq!(stopped.as_array().unwrap().len(), 1);
        assert_eq!(stopped[0]["gid"], json!("completed"));
        assert_eq!(removed, vec!["failed"]);
    }

    #[test]
    fn retry_chain_keeps_only_newest_failure_without_live_successor() {
        let url = "https://files.test/app.exe?token=same";
        let mut stopped = json!([
            retry_task("newest", "error", url),
            retry_task("older", "error", url),
            retry_task("other", "error", "https://files.test/other.exe")
        ]);
        let removed = collapse_retry_predecessors(&mut stopped, &[]);
        assert_eq!(stopped.as_array().unwrap().len(), 2);
        assert_eq!(stopped[0]["gid"], json!("newest"));
        assert_eq!(stopped[1]["gid"], json!("other"));
        assert_eq!(removed, vec!["older"]);
    }

    #[test]
    fn retry_filename_repairs_query_fragment_output_names() {
        let url =
            "https://cdn.test/files/vlc-3.0.12-win64.exe?token=x&Filename=vlc-3.0.12-win64.exe";
        let malformed = json!({ "files": [{ "path": "/tmp/&Filename=vlc-3.0.12-win64.exe" }] });
        let normal = json!({ "files": [{ "path": "/tmp/custom-vlc.exe" }] });
        assert_eq!(retry_filename(&malformed, url), "vlc-3.0.12-win64.exe");
        assert_eq!(retry_filename(&normal, url), "custom-vlc.exe");
    }

    #[test]
    fn output_filenames_fit_name_max_with_utf8_extensions_and_duplicate_suffixes() {
        let opaque = format!("{} (1) (1)", "A".repeat(312));
        let first = bounded_output_filename(&normalized_output_filename(&opaque), None);
        assert_eq!(first.len(), MAX_OUTPUT_FILENAME_BYTES);
        assert!(first.is_char_boundary(first.len()));

        let unicode = format!("{}.jpeg", "写真".repeat(100));
        let duplicate = bounded_output_filename(&normalized_output_filename(&unicode), Some(42));
        assert!(duplicate.len() <= MAX_OUTPUT_FILENAME_BYTES);
        assert!(duplicate.ends_with(" (42).jpeg"));
        assert!(duplicate.is_char_boundary(duplicate.len()));

        assert_eq!(normalized_output_filename("../../"), "download");
        assert_eq!(normalized_output_filename("folder\\photo.jpg"), "photo.jpg");

        let google_token = "A".repeat(312);
        let archive = output_filename_with_content_type(&google_token, Some("application/zip"));
        assert!(archive.len() <= MAX_OUTPUT_FILENAME_BYTES);
        assert!(archive.ends_with(".zip"));
        assert!(format!("{archive}-Frag9999.part").len() <= FILESYSTEM_NAME_MAX_BYTES);

        let root = std::env::temp_dir().join(format!(
            "downman-long-output-{}-{}",
            std::process::id(),
            now_ms()
        ));
        let allocated = unique_out(&root, &format!("{}.jpeg", "B".repeat(400)));
        let path = root.join(&allocated);
        std::fs::write(&path, b"ok").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"ok");
        unreserve(&path.display().to_string());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn candidate_content_type_controls_route_without_host_rules() {
        assert_eq!(
            route_from_media_evidence("file", Some("video/mp4")),
            Some(Route::Aria2)
        );
        assert_eq!(
            route_from_media_evidence("manifest", None),
            Some(Route::Ytdlp)
        );
        assert_eq!(
            route_from_media_evidence("file", Some("application/vnd.apple.mpegurl")),
            Some(Route::Ytdlp)
        );
        assert_eq!(route_from_media_evidence("page", Some("text/html")), None);
    }

    #[test]
    fn out_stem() {
        assert_eq!(ytdlp_out_stem("My Video.mp4"), "My Video");
        assert_eq!(ytdlp_out_stem("a/b%c.webm"), "abc");
        assert_eq!(ytdlp_out_stem(""), "video");
    }

    #[test]
    fn lifetime_stats_count_each_gid_once() {
        let mut stats = LifetimeStatsState::default();
        assert!(record_lifetime_entry(
            &mut stats, "gid-1", 512, "Archives", 86_400_000
        ));
        assert!(!record_lifetime_entry(
            &mut stats, "gid-1", 512, "Archives", 86_400_000
        ));
        assert_eq!(stats.completed_count, 1);
        assert_eq!(stats.completed_bytes, 512);
        assert_eq!(stats.by_category.get("Archives").map(|b| b.count), Some(1));
    }

    #[test]
    fn lifetime_reset_keeps_dedupe_markers() {
        let mut stats = LifetimeStatsState::default();
        record_lifetime_entry(&mut stats, "old-gid", 1024, "Video", 86_400_000);
        stats.completed_count = 0;
        stats.completed_bytes = 0;
        stats.by_category.clear();
        stats.by_day.clear();
        assert!(!record_lifetime_entry(
            &mut stats, "old-gid", 1024, "Video", 86_400_000
        ));
        assert!(record_lifetime_entry(
            &mut stats,
            "new-gid",
            2048,
            "Video",
            172_800_000
        ));
        assert_eq!(stats.completed_count, 1);
        assert_eq!(stats.completed_bytes, 2048);
    }

    #[test]
    fn reset_collects_completed_gids_outside_history() {
        let records = vec![
            json!({ "gid": "done", "status": "complete" }),
            json!({ "gid": "failed", "status": "error" }),
            json!({ "gid": "", "status": "complete" }),
        ];
        let mut gids = HashSet::new();
        collect_completed_gids(&records, &mut gids);
        assert_eq!(gids, HashSet::from(["done".to_string()]));
    }

    #[test]
    fn site_grabber_rejects_invalid_page_urls() {
        assert!(grabber_start(json!({ "url": "not a url" })).is_err());
        assert!(grabber_start(json!({ "url": "file:///tmp/page.html" })).is_err());
    }

    #[test]
    fn lifetime_value_reports_last_seven_days_and_categories() {
        let mut stats = LifetimeStatsState::default();
        let now = 10 * 86_400_000;
        record_lifetime_entry(&mut stats, "old", 100, "Documents", 2 * 86_400_000);
        record_lifetime_entry(&mut stats, "recent", 400, "Video", 9 * 86_400_000);
        let value = lifetime_stats_value(&stats, now);
        assert_eq!(value["completedCount"], json!(2));
        assert_eq!(value["completedBytes"], json!(500));
        assert_eq!(value["last7Count"], json!(1));
        assert_eq!(value["last7Bytes"], json!(400));
        assert_eq!(value["byCategory"][0]["category"], json!("Video"));
    }
}
