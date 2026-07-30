use crate::{
    aria2::ARIA2,
    download_files::no_organize,
    download_meta::{mark_download_added, record_source_edit},
    download_queues::transfer_queue_url,
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{path::Path, time::Duration};

#[derive(Clone, Copy)]
pub(crate) struct SourceEditRuntime {
    transfer_job_metadata: fn(&str, &str),
}

impl SourceEditRuntime {
    pub(crate) fn new(transfer_job_metadata: fn(&str, &str)) -> Self {
        Self {
            transfer_job_metadata,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ResourceIdentity {
    pub(crate) size: Option<u64>,
    pub(crate) strong_etag: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SourceEditPreview {
    old_url: String,
    new_url: String,
    completed_bytes: u64,
    can_reuse: bool,
    requires_restart: bool,
    reason: String,
}

fn client() -> Result<&'static crate::aria2::Aria2, String> {
    ARIA2.get().ok_or_else(|| "aria2 not started".into())
}

fn strong_etag(value: Option<&reqwest::header::HeaderValue>) -> Option<String> {
    let value = value?.to_str().ok()?.trim();
    (!value.is_empty() && !value.starts_with("W/")).then(|| value.to_string())
}

fn content_range_total(value: Option<&reqwest::header::HeaderValue>) -> Option<u64> {
    value?
        .to_str()
        .ok()?
        .rsplit_once('/')?
        .1
        .parse::<u64>()
        .ok()
}

fn resource_identity(response: &reqwest::Response) -> ResourceIdentity {
    let headers = response.headers();
    ResourceIdentity {
        size: content_range_total(headers.get(reqwest::header::CONTENT_RANGE)).or_else(|| {
            headers
                .get(reqwest::header::CONTENT_LENGTH)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok())
        }),
        strong_etag: strong_etag(headers.get(reqwest::header::ETAG)),
    }
}

pub(crate) fn identities_allow_resume(old: &ResourceIdentity, new: &ResourceIdentity) -> bool {
    matches!(
        (&old.strong_etag, old.size, &new.strong_etag, new.size),
        (Some(old_etag), Some(old_size), Some(new_etag), Some(new_size))
            if old_etag == new_etag && old_size == new_size && old_size > 0
    )
}

async fn probe_resource_identity(url: &str) -> Result<ResourceIdentity, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|error| format!("could not create source probe: {error}"))?;
    if let Ok(response) = client
        .head(url)
        .header(reqwest::header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        && response.status().is_success()
    {
        let identity = resource_identity(&response);
        if identity.size.is_some() && identity.strong_etag.is_some() {
            return Ok(identity);
        }
    }
    let response = client
        .get(url)
        .header(reqwest::header::RANGE, "bytes=0-0")
        .header(reqwest::header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(|error| format!("could not probe source: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("source returned HTTP {}", response.status()));
    }
    Ok(resource_identity(&response))
}

pub(crate) fn normalized_edit_url(value: &str) -> Result<String, String> {
    let mut url = reqwest::Url::parse(value.trim()).map_err(|_| "enter a valid HTTP URL")?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("source editing supports HTTP and HTTPS URLs only".into());
    }
    url.set_fragment(None);
    Ok(url.to_string())
}

fn source_edit_fields(task: &Value) -> Result<(String, u32, String, String, u64), String> {
    let status = task.get("status").and_then(Value::as_str).unwrap_or("");
    if !matches!(status, "paused" | "waiting") {
        return Err("pause the download before editing its source".into());
    }
    if task.get("bittorrent").is_some() || task.get("infoHash").is_some() {
        return Err("torrent sources cannot be edited".into());
    }
    let file = task
        .get("files")
        .and_then(Value::as_array)
        .and_then(|files| (files.len() == 1).then(|| &files[0]))
        .ok_or_else(|| "source editing supports one-file downloads only".to_string())?;
    let file_index = file
        .get("index")
        .and_then(Value::as_str)
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(1);
    let old_url = file
        .get("uris")
        .and_then(Value::as_array)
        .and_then(|uris| uris.first())
        .and_then(|uri| uri.get("uri"))
        .and_then(Value::as_str)
        .filter(|url| url.starts_with("http://") || url.starts_with("https://"))
        .map(String::from)
        .ok_or_else(|| "download does not have an editable HTTP source".to_string())?;
    let path = file
        .get("path")
        .and_then(Value::as_str)
        .filter(|path| Path::new(path).is_absolute())
        .map(String::from)
        .ok_or_else(|| "download output path is unavailable".to_string())?;
    let completed = task
        .get("completedLength")
        .and_then(Value::as_str)
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);
    Ok((status.to_string(), file_index, old_url, path, completed))
}

async fn source_edit_preview_inner(gid: &str, new_url: &str) -> Result<SourceEditPreview, String> {
    if gid.starts_with("site-") {
        return Err("site-media sources cannot be edited".into());
    }
    let new_url = normalized_edit_url(new_url)?;
    let task = client()?
        .tell_status(gid)
        .await
        .map_err(|error| error.to_string())?;
    let (_, _, old_url, _, completed_bytes) = source_edit_fields(&task)?;
    if old_url == new_url {
        return Ok(SourceEditPreview {
            old_url,
            new_url,
            completed_bytes,
            can_reuse: true,
            requires_restart: false,
            reason: "Source is unchanged.".into(),
        });
    }
    if completed_bytes == 0 {
        return Ok(SourceEditPreview {
            old_url,
            new_url,
            completed_bytes,
            can_reuse: true,
            requires_restart: false,
            reason: "No downloaded bytes need to be reused.".into(),
        });
    }
    let (old_identity, new_identity) = tokio::join!(
        probe_resource_identity(&old_url),
        probe_resource_identity(&new_url)
    );
    let can_reuse = matches!(
        (&old_identity, &new_identity),
        (Ok(old), Ok(new)) if identities_allow_resume(old, new)
    );
    let reason = if can_reuse {
        "Both sources report the same strong ETag and size; partial bytes can be kept.".to_string()
    } else {
        match (old_identity, new_identity) {
            (Err(error), _) => format!("The current source could not prove identity ({error})."),
            (_, Err(error)) => {
                format!("The replacement source could not prove identity ({error}).")
            }
            _ => "Strong ETag and size do not match; continuing could corrupt the file.".into(),
        }
    };
    Ok(SourceEditPreview {
        old_url,
        new_url,
        completed_bytes,
        can_reuse,
        requires_restart: !can_reuse,
        reason,
    })
}

#[tauri::command]
pub(crate) async fn source_edit_preview(
    gid: String,
    new_url: String,
) -> Result<SourceEditPreview, String> {
    source_edit_preview_inner(&gid, &new_url).await
}

#[tauri::command]
pub(crate) async fn source_edit_apply(
    gid: String,
    new_url: String,
    restart_from_zero: bool,
    runtime: tauri::State<'_, SourceEditRuntime>,
) -> Result<Value, String> {
    let preview = source_edit_preview_inner(&gid, &new_url).await?;
    if preview.old_url == preview.new_url {
        return Ok(json!({ "gid": gid, "reused": true, "changed": false }));
    }
    if preview.requires_restart && !restart_from_zero {
        return Err("source identity differs; confirm restart from zero".into());
    }

    let client = client()?;
    let mut task = client
        .tell_status(&gid)
        .await
        .map_err(|error| error.to_string())?;
    let (status, file_index, old_url, path, _) = source_edit_fields(&task)?;
    if old_url != preview.old_url {
        return Err("download source changed while the edit was open".into());
    }
    if status == "waiting" {
        client
            .pause(&gid)
            .await
            .map_err(|error| error.to_string())?;
        task = client
            .tell_status(&gid)
            .await
            .map_err(|error| error.to_string())?;
        source_edit_fields(&task)?;
    }

    if preview.can_reuse {
        client
            .change_uri(
                &gid,
                file_index,
                vec![preview.old_url.clone()],
                vec![preview.new_url.clone()],
            )
            .await
            .map_err(|error| error.to_string())?;
        transfer_queue_url(&preview.old_url, &preview.new_url);
        record_source_edit(&gid, &preview.old_url, &preview.new_url, true);
        return Ok(json!({ "gid": gid, "reused": true, "changed": true }));
    }

    let mut options = client
        .get_option(&gid)
        .await
        .map_err(|error| error.to_string())?
        .as_object()
        .cloned()
        .unwrap_or_default();
    let output = Path::new(&path);
    let directory = output
        .parent()
        .ok_or("download output folder is unavailable")?;
    let name = output
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or("download output name is unavailable")?;
    options.insert("dir".into(), json!(directory.display().to_string()));
    options.insert("out".into(), json!(name));
    options.insert("pause".into(), json!("true"));
    options.insert("allow-overwrite".into(), json!("true"));
    options.insert("auto-file-renaming".into(), json!("false"));
    let preserve_no_organize = no_organize()
        .lock()
        .map(|items| items.contains(&gid))
        .unwrap_or(false);

    client
        .remove(&gid)
        .await
        .map_err(|error| error.to_string())?;
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(format!("{path}.aria2"));
    let new_gid = match client
        .add_uri(
            vec![preview.new_url.clone()],
            Value::Object(options.clone()),
        )
        .await
    {
        Ok(new_gid) => new_gid,
        Err(error) => {
            let rollback = client
                .add_uri(vec![preview.old_url.clone()], Value::Object(options))
                .await;
            if let Ok(rollback_gid) = rollback {
                mark_download_added(&rollback_gid);
                (runtime.transfer_job_metadata)(&gid, &rollback_gid);
                if preserve_no_organize && let Ok(mut items) = no_organize().lock() {
                    items.remove(&gid);
                    items.insert(rollback_gid);
                }
                return Err(format!(
                    "replacement failed; original source was requeued from zero: {error}"
                ));
            }
            return Err(format!(
                "replacement and original-source recovery failed: {error}"
            ));
        }
    };
    mark_download_added(&new_gid);
    (runtime.transfer_job_metadata)(&gid, &new_gid);
    transfer_queue_url(&preview.old_url, &preview.new_url);
    record_source_edit(&new_gid, &preview.old_url, &preview.new_url, false);
    if preserve_no_organize && let Ok(mut items) = no_organize().lock() {
        items.remove(&gid);
        items.insert(new_gid.clone());
    }
    Ok(json!({ "gid": new_gid, "reused": false, "changed": true }))
}
