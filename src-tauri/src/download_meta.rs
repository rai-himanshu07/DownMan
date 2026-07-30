use crate::{profiles::DownloadProfile, scheduler, settings::state_dir};
use once_cell::sync::OnceCell;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SourceEditRecord {
    pub(crate) old_url: String,
    pub(crate) new_url: String,
    pub(crate) edited_at: u64,
    pub(crate) reused_partial: bool,
}

#[derive(Clone, Default, Deserialize, Serialize)]
pub(crate) struct DirectMediaRetryContext {
    #[serde(default)]
    pub(crate) format: String,
    #[serde(default)]
    pub(crate) referer: Option<String>,
    #[serde(default)]
    pub(crate) cookies_browser: Option<String>,
    #[serde(default)]
    pub(crate) subs: bool,
    #[serde(default)]
    pub(crate) sponsorblock: bool,
}

#[derive(Clone, Default, Deserialize, Serialize)]
pub(crate) struct DlMeta {
    #[serde(default)]
    pub(crate) checksum: String,
    #[serde(default)]
    pub(crate) verify: String,
    #[serde(default)]
    pub(crate) oncomplete_action: String,
    #[serde(default)]
    pub(crate) oncomplete_cmd: String,
    #[serde(default)]
    pub(crate) added_at: u64,
    #[serde(default)]
    pub(crate) profile_id: String,
    #[serde(default)]
    pub(crate) profile_snapshot: Option<DownloadProfile>,
    #[serde(default)]
    pub(crate) schedule: scheduler::JobSchedule,
    #[serde(default)]
    pub(crate) network_override: scheduler::NetworkOverride,
    #[serde(default)]
    pub(crate) scheduler_paused: bool,
    #[serde(default)]
    pub(crate) source_edits: Vec<SourceEditRecord>,
    #[serde(default)]
    pub(crate) direct_media_retry: Option<DirectMediaRetryContext>,
}

static DL_META: OnceCell<Mutex<HashMap<String, DlMeta>>> = OnceCell::new();

pub(crate) fn dl_meta() -> &'static Mutex<HashMap<String, DlMeta>> {
    DL_META.get_or_init(|| Mutex::new(HashMap::new()))
}

fn dl_meta_file() -> std::path::PathBuf {
    state_dir().join(".downman-dlmeta.json")
}

pub(crate) fn save_dl_meta() {
    if let Ok(metadata) = dl_meta().lock()
        && let Ok(serialized) = serde_json::to_string(&*metadata)
    {
        let _ = std::fs::write(dl_meta_file(), serialized);
    }
}

pub(crate) fn load_dl_meta(scheduler_paused: &Mutex<HashSet<String>>) {
    if let Ok(serialized) = std::fs::read_to_string(dl_meta_file())
        && let Ok(value) = serde_json::from_str::<HashMap<String, DlMeta>>(&serialized)
        && let Ok(mut metadata) = dl_meta().lock()
    {
        *metadata = value;
        let scheduler_owned: Vec<String> = metadata
            .iter()
            .filter(|(_, entry)| entry.scheduler_paused)
            .map(|(gid, _)| gid.clone())
            .collect();
        for entry in metadata.values_mut() {
            entry.network_override.has_password = false;
        }
        if let Ok(mut paused) = scheduler_paused.lock() {
            paused.extend(scheduler_owned);
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn record_source_edit(gid: &str, old_url: &str, new_url: &str, reused_partial: bool) {
    if let Ok(mut metadata) = dl_meta().lock() {
        let edits = &mut metadata.entry(gid.to_string()).or_default().source_edits;
        edits.push(SourceEditRecord {
            old_url: old_url.to_string(),
            new_url: new_url.to_string(),
            edited_at: now_ms(),
            reused_partial,
        });
        if edits.len() > 20 {
            edits.drain(..edits.len() - 20);
        }
    }
    save_dl_meta();
}

pub(crate) fn mark_download_added(gid: &str) {
    if gid.is_empty() {
        return;
    }
    let mut changed = false;
    if let Ok(mut metadata) = dl_meta().lock() {
        let entry = metadata.entry(gid.to_string()).or_default();
        if entry.added_at == 0 {
            entry.added_at = now_ms();
            changed = true;
        }
    }
    if changed {
        save_dl_meta();
    }
}

pub(crate) fn attach_profile_snapshot(gid: &str, profile: &DownloadProfile) {
    if gid.is_empty() {
        return;
    }
    if let Ok(mut metadata) = dl_meta().lock() {
        let entry = metadata.entry(gid.to_string()).or_default();
        entry.profile_id = profile.id.clone();
        entry.profile_snapshot = Some(profile.clone());
    }
    save_dl_meta();
}

pub(crate) fn attach_direct_media_retry_context(gid: &str, context: DirectMediaRetryContext) {
    if gid.is_empty() {
        return;
    }
    if let Ok(mut metadata) = dl_meta().lock() {
        metadata
            .entry(gid.to_string())
            .or_default()
            .direct_media_retry = Some(context);
    }
    save_dl_meta();
}

#[tauri::command]
pub(crate) fn set_dl_meta(
    gid: String,
    checksum: Option<String>,
    oncomplete_action: Option<String>,
    oncomplete_cmd: Option<String>,
) -> Result<(), String> {
    if let Ok(mut metadata) = dl_meta().lock() {
        let entry = metadata.entry(gid).or_default();
        if let Some(checksum) = checksum {
            entry.checksum = checksum;
            if !entry.checksum.is_empty() && entry.verify == "ok" {
                entry.verify = "pending".into();
            }
        }
        if let Some(action) = oncomplete_action {
            entry.oncomplete_action = action;
        }
        if let Some(command) = oncomplete_cmd {
            entry.oncomplete_cmd = command;
        }
    }
    save_dl_meta();
    Ok(())
}

#[tauri::command]
pub(crate) fn get_dl_meta(gid: String) -> DlMeta {
    dl_meta()
        .lock()
        .ok()
        .and_then(|metadata| metadata.get(&gid).cloned())
        .unwrap_or_default()
}
