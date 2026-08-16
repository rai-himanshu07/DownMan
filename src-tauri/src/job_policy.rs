use crate::{
    aria2::ARIA2,
    download_files::no_organize,
    download_meta::{DlMeta, dl_meta, get_dl_meta, save_dl_meta},
    media_policy,
    media_routing::MediaDownloadOptions,
    profiles::{self, DownloadProfile},
    queue_runtime::scheduler_paused,
    scheduler,
    settings::{download_dir, state_dir},
    site_grabber::rebind_grab_child,
};
use once_cell::sync::OnceCell;
use serde_json::{Value, json};
use std::{collections::HashMap, path::Path, sync::Mutex};

static PASSWORDS: OnceCell<Mutex<HashMap<String, String>>> = OnceCell::new();

fn passwords() -> &'static Mutex<HashMap<String, String>> {
    PASSWORDS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn transfer_job_metadata(old_gid: &str, new_gid: &str) {
    let mut changed = false;
    if let Ok(mut metadata) = dl_meta().lock()
        && let Some(existing) = metadata.remove(old_gid)
    {
        metadata.insert(new_gid.to_string(), existing);
        changed = true;
    }
    if let Ok(mut passwords) = passwords().lock()
        && let Some(password) = passwords.remove(old_gid)
    {
        passwords.insert(new_gid.to_string(), password);
    }
    let scheduler_owned = scheduler_paused()
        .lock()
        .map(|mut paused| {
            let owned = paused.remove(old_gid);
            if owned {
                paused.insert(new_gid.to_string());
            }
            owned
        })
        .unwrap_or(false);
    if scheduler_owned && let Ok(mut metadata) = dl_meta().lock() {
        metadata
            .entry(new_gid.to_string())
            .or_default()
            .scheduler_paused = true;
        changed = true;
    }
    if changed {
        save_dl_meta();
    }
    // The replacement keeps the original destination, so it must not be auto-sorted either.
    if let Ok(mut explicit_destinations) = no_organize().lock()
        && explicit_destinations.remove(old_gid)
    {
        explicit_destinations.insert(new_gid.to_string());
    }
    rebind_grab_child(old_gid, new_gid);
}

pub(crate) fn direct_media_retry_options(gid: &str, task: &Value) -> Option<MediaDownloadOptions> {
    let (context, profile) = dl_meta().lock().ok().and_then(|metadata| {
        let entry = metadata.get(gid)?;
        Some((
            entry.direct_media_retry.clone()?,
            entry.profile_snapshot.clone()?,
        ))
    })?;
    let out_dir = task
        .get("dir")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(String::from);
    let out_name = task
        .get("files")
        .and_then(|files| files.get(0))
        .and_then(|file| file.get("path"))
        .and_then(Value::as_str)
        .and_then(|path| Path::new(path).file_name())
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .map(String::from);
    Some(MediaDownloadOptions {
        format: context.format,
        referer: context.referer,
        cookies: context.cookies_browser,
        subs: context.subs,
        sponsorblock: context.sponsorblock,
        out_dir,
        out_name,
        elem: None,
        paused: false,
        profile,
    })
}

pub(crate) fn resolve_download_profile(id: Option<&str>) -> Result<DownloadProfile, String> {
    let profile = if let Some(id) = id.map(str::trim).filter(|id| !id.is_empty()) {
        profiles::get(&state_dir(), id)?
            .ok_or_else(|| "download profile does not exist".to_string())?
    } else {
        profiles::active(&state_dir())?
    };
    media_policy::ensure_valid(&profile)?;
    Ok(profile)
}

pub(crate) fn profile_from_value(value: Option<&Value>) -> Result<DownloadProfile, String> {
    match value {
        Some(value) if !value.is_null() => serde_json::from_value(value.clone())
            .map_err(|error| format!("invalid download profile snapshot: {error}")),
        _ => resolve_download_profile(None),
    }
}

#[tauri::command]
pub(crate) fn job_policy_get(gid: String) -> DlMeta {
    get_dl_meta(gid)
}

#[tauri::command]
pub(crate) async fn job_policy_set(
    gid: String,
    mut schedule: scheduler::JobSchedule,
    mut network_override: scheduler::NetworkOverride,
    password: Option<String>,
) -> Result<DlMeta, String> {
    if gid.trim().is_empty() {
        return Err("download id is required".into());
    }
    scheduler::normalize_job(&mut schedule)?;
    scheduler::normalize_network(&mut network_override)?;
    if let Some(password) = password.as_deref().filter(|value| !value.is_empty())
        && let Ok(mut passwords) = passwords().lock()
    {
        passwords.insert(gid.clone(), password.to_string());
    }
    network_override.has_password = passwords()
        .lock()
        .map(|passwords| passwords.contains_key(&gid))
        .unwrap_or(false);
    {
        let mut metadata = dl_meta().lock().map_err(|_| "job metadata unavailable")?;
        let entry = metadata.entry(gid.clone()).or_default();
        entry.schedule = schedule;
        entry.network_override = network_override.clone();
    }
    save_dl_meta();
    if !gid.starts_with("site-") {
        let mut options = serde_json::Map::new();
        let active_password = passwords()
            .lock()
            .ok()
            .and_then(|passwords| passwords.get(&gid).cloned());
        scheduler::apply_aria2_options(&network_override, active_password.as_deref(), &mut options);
        if !options.is_empty() {
            ARIA2
                .get()
                .ok_or_else(|| "aria2 not started".to_string())?
                .change_option(&gid, Value::Object(options))
                .await
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(get_dl_meta(gid))
}

#[tauri::command]
pub(crate) async fn job_policy_clear(gid: String) -> Result<DlMeta, String> {
    let profile = dl_meta().lock().ok().and_then(|metadata| {
        metadata
            .get(&gid)
            .and_then(|entry| entry.profile_snapshot.clone())
    });
    {
        let mut metadata = dl_meta().lock().map_err(|_| "job metadata unavailable")?;
        let entry = metadata.entry(gid.clone()).or_default();
        entry.schedule = scheduler::JobSchedule::default();
        entry.network_override = scheduler::NetworkOverride::default();
    }
    if let Ok(mut passwords) = passwords().lock() {
        passwords.remove(&gid);
    }
    save_dl_meta();
    if !gid.starts_with("site-") {
        let mut options = serde_json::Map::new();
        if let Some(profile) = profile {
            media_policy::apply_aria2_options(&profile, &mut options, &download_dir());
        }
        options.insert(
            "max-download-limit".into(),
            json!(
                options
                    .get("max-download-limit")
                    .and_then(Value::as_str)
                    .unwrap_or("0")
            ),
        );
        options.insert(
            "all-proxy".into(),
            json!(
                options
                    .get("all-proxy")
                    .and_then(Value::as_str)
                    .unwrap_or("")
            ),
        );
        options.insert(
            "user-agent".into(),
            json!(
                options
                    .get("user-agent")
                    .and_then(Value::as_str)
                    .unwrap_or("")
            ),
        );
        options.insert(
            "header".into(),
            options.get("header").cloned().unwrap_or_else(|| json!([])),
        );
        options.insert("http-user".into(), json!(""));
        options.insert("http-passwd".into(), json!(""));
        ARIA2
            .get()
            .ok_or_else(|| "aria2 not started".to_string())?
            .change_option(&gid, Value::Object(options))
            .await
            .map_err(|error| error.to_string())?;
    }
    Ok(get_dl_meta(gid))
}
