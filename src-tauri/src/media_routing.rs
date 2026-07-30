use crate::{
    profiles::DownloadProfile,
    routing::{Route, Routing, decide_route},
    url_utils::percent_decode,
};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MediaCandidate {
    pub(crate) url: String,
    pub(crate) kind: String,
    pub(crate) content_type: Option<String>,
}

#[derive(Clone)]
pub(crate) struct MediaDownloadOptions {
    pub(crate) format: String,
    pub(crate) referer: Option<String>,
    pub(crate) cookies: Option<String>,
    pub(crate) subs: bool,
    pub(crate) sponsorblock: bool,
    pub(crate) out_dir: Option<String>,
    pub(crate) out_name: Option<String>,
    pub(crate) elem: Option<String>,
    pub(crate) paused: bool,
    pub(crate) profile: DownloadProfile,
}

fn media_candidate(value: &Value) -> Option<MediaCandidate> {
    if value
        .get("partial")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return None;
    }
    let url = value.get("url").and_then(Value::as_str)?.trim();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return None;
    }
    let kind = match value.get("kind").and_then(Value::as_str).unwrap_or("file") {
        "manifest" | "stream" => "manifest",
        "page" | "site" => "page",
        _ => "file",
    };
    Some(MediaCandidate {
        url: url.to_string(),
        kind: kind.to_string(),
        content_type: value
            .get("contentType")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|content_type| !content_type.is_empty())
            .map(str::to_lowercase),
    })
}

pub(crate) fn media_candidates(value: &Value) -> Result<Vec<MediaCandidate>, String> {
    if value.get("schemaVersion").and_then(Value::as_u64) != Some(2) {
        return Err("unsupported media resolver schema".into());
    }
    let raw = value
        .get("candidates")
        .and_then(Value::as_array)
        .ok_or_else(|| "media resolver sent no candidates".to_string())?;
    let selected = value
        .get("selectedIndex")
        .and_then(Value::as_u64)
        .map(|index| index as usize);
    if let Some(index) = selected {
        let candidate = raw
            .get(index)
            .and_then(media_candidate)
            .ok_or_else(|| "selected media source is unavailable".to_string())?;
        return Ok(vec![candidate]);
    }
    let mut seen = HashSet::new();
    let candidates: Vec<MediaCandidate> = raw
        .iter()
        .filter_map(media_candidate)
        .filter(|candidate| seen.insert(candidate.url.clone()))
        .take(8)
        .collect();
    if candidates.is_empty() {
        Err("media resolver found no usable source".into())
    } else {
        Ok(candidates)
    }
}

pub(crate) fn unwrap_media_url(url: &str) -> String {
    if let Some(position) = url.find("/media?url=") {
        let encoded = url[position + "/media?url=".len()..]
            .split('&')
            .next()
            .unwrap_or("");
        let decoded = percent_decode(encoded);
        if decoded.starts_with("http") {
            return decoded;
        }
    }
    url.to_string()
}

pub(crate) fn retryable_media_transport_error(message: &str) -> bool {
    let message = message.to_lowercase();
    message.contains("curl: (35)")
        || message.contains("ssl/tls handshake failure")
        || message.contains("error in the pull function")
        || message.contains("connection reset by peer")
}

pub(crate) fn decide_media_route(
    candidate: &MediaCandidate,
    options: &MediaDownloadOptions,
) -> Routing {
    let candidate = candidate.clone();
    let fallback_route = if candidate.kind == "page" || candidate.kind == "manifest" {
        Route::Ytdlp
    } else {
        Route::Aria2
    };
    let element = options.elem.clone();
    let referer = options.referer.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let routing = tauri::async_runtime::block_on(decide_route(
            &candidate.url,
            &candidate.kind,
            element.as_deref(),
            false,
            candidate.content_type.as_deref(),
            referer.as_deref(),
        ));
        let _ = sender.send(routing);
    });
    receiver
        .recv()
        .unwrap_or_else(|_| Routing::just(fallback_route))
}
