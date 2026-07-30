use crate::{
    download_categories::category_of,
    download_files::no_organize,
    download_meta::mark_download_added,
    file_naming::{output_filename_with_content_type, unique_out, unreserve},
    pending::pending,
    settings::download_dir,
    site_jobs::{site_jobs, update_site_job},
    url_utils::{cd_filename, url_filename},
};
use once_cell::sync::OnceCell;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::io::AsyncWriteExt;

const MAX_TAKEOVER_HEADERS: usize = 64;
const MAX_TAKEOVER_HEADER_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct BrowserRequestHeader {
    pub(crate) name: String,
    pub(crate) value: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct BrowserReplayRequest {
    pub(crate) method: String,
    pub(crate) url: String,
    pub(crate) headers: Vec<BrowserRequestHeader>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct BrowserResponseEvidence {
    pub(crate) status_code: u16,
    pub(crate) content_type: String,
    pub(crate) content_length: u64,
    pub(crate) content_disposition: String,
    pub(crate) content_encoding: String,
    pub(crate) accept_ranges: String,
    pub(crate) etag: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct BrowserTakeoverRequest {
    pub(crate) claim_id: String,
    pub(crate) url: String,
    pub(crate) filename: String,
    pub(crate) content_type: String,
    pub(crate) request: BrowserReplayRequest,
    pub(crate) response: BrowserResponseEvidence,
}

#[derive(Clone)]
pub(crate) struct TakeoverClaimState {
    pub(crate) outcome: String,
    pub(crate) gid: String,
    pub(crate) reason: String,
    pub(crate) updated_at: Instant,
    pub(crate) cancelled: Arc<AtomicBool>,
}

pub(crate) struct TakeoverResponseMeta {
    pub(crate) total: u64,
    pub(crate) filename: String,
    pub(crate) content_type: String,
    pub(crate) etag: String,
    pub(crate) resumable: bool,
}

static TAKEOVER_CLAIMS: OnceCell<Mutex<HashMap<String, TakeoverClaimState>>> = OnceCell::new();
static TAKEOVER_DIAGNOSTICS: OnceCell<Mutex<VecDeque<Value>>> = OnceCell::new();
static AUTH_TRANSFERS: OnceCell<Mutex<HashMap<String, AuthTransferControl>>> = OnceCell::new();
static PENDING_AUTH_TRANSFERS: OnceCell<Mutex<HashMap<String, PreparedAuthenticatedTransfer>>> =
    OnceCell::new();

#[derive(Clone)]
pub(crate) struct AuthTransferControl {
    pub(crate) cancelled: Arc<AtomicBool>,
    pub(crate) paused: Arc<AtomicBool>,
}

struct AuthenticatedTransfer {
    gid: String,
    client: reqwest::Client,
    url: String,
    headers: reqwest::header::HeaderMap,
    meta: TakeoverResponseMeta,
    completed: u64,
    response: reqwest::Response,
    file: tokio::fs::File,
    temp_path: std::path::PathBuf,
    final_path: std::path::PathBuf,
    control: AuthTransferControl,
}

pub(crate) struct PreparedAuthenticatedTransfer {
    client: reqwest::Client,
    url: String,
    headers: reqwest::header::HeaderMap,
    meta: TakeoverResponseMeta,
    initial_bytes: Vec<u8>,
    response: reqwest::Response,
}

pub(crate) fn auth_transfers() -> &'static Mutex<HashMap<String, AuthTransferControl>> {
    AUTH_TRANSFERS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn pending_auth_transfers()
-> &'static Mutex<HashMap<String, PreparedAuthenticatedTransfer>> {
    PENDING_AUTH_TRANSFERS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn takeover_claims() -> &'static Mutex<HashMap<String, TakeoverClaimState>> {
    TAKEOVER_CLAIMS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn takeover_diagnostics() -> &'static Mutex<VecDeque<Value>> {
    TAKEOVER_DIAGNOSTICS.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn replay_header_allowed(name: &str) -> bool {
    !matches!(
        name,
        "accept-encoding"
            | "connection"
            | "content-length"
            | "host"
            | "proxy-authorization"
            | "proxy-connection"
            | "range"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
    ) && !name.starts_with("proxy-")
}

fn takeover_headers(
    headers: &[BrowserRequestHeader],
) -> Result<reqwest::header::HeaderMap, String> {
    if headers.len() > MAX_TAKEOVER_HEADERS {
        return Err("browser supplied too many request headers".into());
    }
    let mut total_bytes = 0usize;
    let mut output = reqwest::header::HeaderMap::new();
    for header in headers {
        let name = header.name.trim().to_ascii_lowercase();
        total_bytes = total_bytes
            .saturating_add(name.len())
            .saturating_add(header.value.len());
        if total_bytes > MAX_TAKEOVER_HEADER_BYTES {
            return Err("browser request headers are too large".into());
        }
        if !replay_header_allowed(&name) {
            return Err("browser request contains a non-replayable header".into());
        }
        let name = reqwest::header::HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| "browser request contains an invalid header name".to_string())?;
        let value = reqwest::header::HeaderValue::from_str(&header.value)
            .map_err(|_| "browser request contains an invalid header value".to_string())?;
        output.append(name, value);
    }
    Ok(output)
}

pub(crate) fn validate_takeover_request(
    request: &BrowserTakeoverRequest,
) -> Result<reqwest::header::HeaderMap, String> {
    if request.claim_id.is_empty()
        || request.claim_id.len() > 128
        || !request
            .claim_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        return Err("browser takeover claim is invalid".into());
    }
    if request.request.method != "GET" {
        return Err("browser request method cannot be replayed".into());
    }
    if request.url != request.request.url {
        return Err("browser request URL does not match its response".into());
    }
    let parsed = reqwest::Url::parse(&request.url)
        .map_err(|_| "browser request URL is invalid".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("browser request URL is not HTTP".into());
    }
    if !(200..300).contains(&request.response.status_code) {
        return Err("browser response was not downloadable".into());
    }
    let headers = takeover_headers(&request.request.headers)?;
    if !headers.contains_key(reqwest::header::COOKIE)
        && !headers.contains_key(reqwest::header::AUTHORIZATION)
    {
        return Err("browser request has no transferable authentication".into());
    }
    Ok(headers)
}

fn signature_kind(filename: &str, content_type: &str) -> Option<&'static str> {
    let extension = std::path::Path::new(filename)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let content_type = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match (extension.as_str(), content_type.as_str()) {
        ("zip", _) | (_, "application/zip" | "application/x-zip-compressed") => Some("zip"),
        ("pdf", _) | (_, "application/pdf") => Some("pdf"),
        ("jpg" | "jpeg", _) | (_, "image/jpeg") => Some("jpeg"),
        ("png", _) | (_, "image/png") => Some("png"),
        ("gif", _) | (_, "image/gif") => Some("gif"),
        ("7z", _) | (_, "application/x-7z-compressed") => Some("7z"),
        ("rar", _) | (_, "application/vnd.rar" | "application/x-rar-compressed") => Some("rar"),
        ("gz" | "gzip", _) | (_, "application/gzip" | "application/x-gzip") => Some("gzip"),
        _ => None,
    }
}

fn prefix_is_html(prefix: &[u8]) -> bool {
    let text = String::from_utf8_lossy(prefix);
    let lowercase = text
        .trim_start_matches('\u{feff}')
        .trim_start()
        .to_lowercase();
    lowercase.starts_with("<!doctype html") || lowercase.starts_with("<html")
}

pub(crate) fn validate_takeover_prefix(
    prefix: &[u8],
    filename: &str,
    content_type: &str,
) -> Result<(), String> {
    if prefix.is_empty() {
        return Err("authenticated response had an empty body".into());
    }
    let extension = std::path::Path::new(filename)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(extension.as_str(), "html" | "htm") && prefix_is_html(prefix) {
        return Err("authenticated response was a web page, not the requested file".into());
    }
    let matches = match signature_kind(filename, content_type) {
        Some("zip") => {
            prefix.starts_with(b"PK\x03\x04")
                || prefix.starts_with(b"PK\x05\x06")
                || prefix.starts_with(b"PK\x07\x08")
        }
        Some("pdf") => prefix.starts_with(b"%PDF-"),
        Some("jpeg") => prefix.starts_with(&[0xff, 0xd8, 0xff]),
        Some("png") => prefix.starts_with(b"\x89PNG\r\n\x1a\n"),
        Some("gif") => prefix.starts_with(b"GIF87a") || prefix.starts_with(b"GIF89a"),
        Some("7z") => prefix.starts_with(b"7z\xbc\xaf\x27\x1c"),
        Some("rar") => prefix.starts_with(b"Rar!\x1a\x07"),
        Some("gzip") => prefix.starts_with(&[0x1f, 0x8b]),
        Some(_) | None => true,
    };
    matches
        .then_some(())
        .ok_or_else(|| "authenticated response signature did not match the requested file".into())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn diagnostic_text(value: Option<&Value>, max_chars: usize) -> String {
    value
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(max_chars)
        .collect()
}

pub(crate) fn record_takeover_diagnostic(value: &Value) {
    let event = json!({
        "at": now_ms(),
        "downloadId": value.get("downloadId").and_then(Value::as_i64).unwrap_or(-1),
        "stage": diagnostic_text(value.get("stage"), 48),
        "method": diagnostic_text(value.get("method"), 12),
        "hasContext": value.get("hasContext").and_then(Value::as_bool).unwrap_or(false),
        "hasCredentials": value.get("hasCredentials").and_then(Value::as_bool).unwrap_or(false),
        "hasResponse": value.get("hasResponse").and_then(Value::as_bool).unwrap_or(false),
        "outcome": diagnostic_text(value.get("outcome"), 24),
        "reason": diagnostic_text(value.get("reason"), 240),
    });
    if let Ok(mut events) = takeover_diagnostics().lock() {
        events.push_back(event.clone());
        while events.len() > 64 {
            events.pop_front();
        }
    }
    eprintln!(
        "DownMan takeover: id={} stage={} outcome={} reason={}",
        event["downloadId"], event["stage"], event["outcome"], event["reason"]
    );
}

pub(crate) fn takeover_claim_json(state: &TakeoverClaimState) -> Value {
    json!({
        "ok": true,
        "outcome": state.outcome,
        "gid": state.gid,
        "reason": state.reason
    })
}

pub(crate) fn takeover_claim_status(claim_id: &str) -> Value {
    let Ok(mut claims) = takeover_claims().lock() else {
        return json!({ "ok": true, "outcome": "missing" });
    };
    claims.retain(|_, state| state.updated_at.elapsed() < Duration::from_secs(10 * 60));
    claims
        .get(claim_id)
        .map(takeover_claim_json)
        .unwrap_or_else(|| json!({ "ok": true, "outcome": "missing" }))
}

pub(crate) async fn cancel_takeover_claim(claim_id: &str) -> Value {
    let state = takeover_claims().lock().ok().and_then(|mut claims| {
        let state = claims.get_mut(claim_id)?;
        if state.outcome == "pending" {
            state.cancelled.store(true, Ordering::Relaxed);
            state.outcome = "cancelled".into();
            state.reason = "browser resumed the original download".into();
            state.updated_at = Instant::now();
        }
        Some(state.clone())
    });
    let Some(state) = state else {
        return json!({ "ok": true, "outcome": "missing" });
    };
    takeover_claim_json(&state)
}

pub(crate) async fn wait_for_takeover_cancellation(cancelled: &AtomicBool) {
    while !cancelled.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn content_type_base(value: &str) -> &str {
    value.split(';').next().unwrap_or("").trim()
}

fn content_types_compatible(expected: &str, actual: &str) -> bool {
    let expected = content_type_base(expected);
    let actual = content_type_base(actual);
    expected.is_empty()
        || actual.is_empty()
        || expected.eq_ignore_ascii_case(actual)
        || expected.eq_ignore_ascii_case("application/octet-stream")
        || actual.eq_ignore_ascii_case("application/octet-stream")
}

fn response_header(response: &reqwest::Response, name: reqwest::header::HeaderName) -> String {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string()
}

pub(crate) fn validate_takeover_response(
    response: &reqwest::Response,
    request: &BrowserTakeoverRequest,
) -> Result<TakeoverResponseMeta, String> {
    if response.status() != reqwest::StatusCode::OK {
        return Err("authenticated source did not return a complete file".into());
    }
    let actual_type = response_header(response, reqwest::header::CONTENT_TYPE);
    let expected_type = if request.response.content_type.trim().is_empty() {
        request.content_type.as_str()
    } else {
        request.response.content_type.as_str()
    };
    if !content_types_compatible(expected_type, &actual_type) {
        return Err("authenticated response type did not match the browser response".into());
    }
    if content_type_base(&actual_type).eq_ignore_ascii_case("text/html")
        && !content_type_base(expected_type).eq_ignore_ascii_case("text/html")
    {
        return Err("authenticated response was a web page, not the requested file".into());
    }
    let content_encoding = response_header(response, reqwest::header::CONTENT_ENCODING);
    if !content_encoding.is_empty() && !content_encoding.eq_ignore_ascii_case("identity") {
        return Err("authenticated response used an unsupported content encoding".into());
    }
    let accept_ranges = response_header(response, reqwest::header::ACCEPT_RANGES);
    let resumable = accept_ranges
        .split(',')
        .any(|value| value.trim().eq_ignore_ascii_case("bytes"));
    let actual_length = response.content_length().unwrap_or(0);
    let comparable_browser_length = request.response.content_encoding.trim().is_empty()
        || request
            .response
            .content_encoding
            .eq_ignore_ascii_case("identity");
    if comparable_browser_length
        && request.response.content_length > 0
        && actual_length > 0
        && request.response.content_length != actual_length
    {
        return Err("authenticated response size did not match the browser response".into());
    }
    let total = actual_length.max(request.response.content_length);
    let etag = response_header(response, reqwest::header::ETAG);
    if !request.response.etag.is_empty() && !etag.is_empty() && request.response.etag != etag {
        return Err("authenticated response identity did not match the browser response".into());
    }
    let content_disposition = response_header(response, reqwest::header::CONTENT_DISPOSITION);
    let filename = cd_filename(&content_disposition)
        .or_else(|| cd_filename(&request.response.content_disposition))
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| request.filename.clone());
    let filename = if filename.trim().is_empty() {
        url_filename(&request.url)
    } else {
        filename
    };
    Ok(TakeoverResponseMeta {
        total,
        filename: output_filename_with_content_type(&filename, Some(&actual_type)),
        content_type: actual_type,
        etag,
        resumable,
    })
}

fn parse_content_range(value: &str) -> Option<(u64, u64)> {
    let value = value.trim().strip_prefix("bytes ")?;
    let (range, total) = value.split_once('/')?;
    let (start, _) = range.split_once('-')?;
    Some((start.parse().ok()?, total.parse().ok()?))
}

pub(crate) async fn send_takeover_request(
    client: &reqwest::Client,
    url: &str,
    headers: &reqwest::header::HeaderMap,
    resume_at: Option<u64>,
    etag: &str,
) -> Result<reqwest::Response, String> {
    let mut request = client
        .get(url)
        .headers(headers.clone())
        .header(reqwest::header::ACCEPT_ENCODING, "identity");
    if let Some(offset) = resume_at {
        request = request.header(reqwest::header::RANGE, format!("bytes={offset}-"));
        if !etag.is_empty() && !etag.starts_with("W/") {
            request = request.header(reqwest::header::IF_RANGE, etag);
        }
    }
    request
        .send()
        .await
        .map_err(|_| "native authenticated connection failed".to_string())
}

pub(crate) fn validate_resume_response(
    response: &reqwest::Response,
    completed: u64,
    total: u64,
    etag: &str,
) -> Result<(), String> {
    if response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        return Err("authenticated source refused a safe resume".into());
    }
    let content_range = response_header(response, reqwest::header::CONTENT_RANGE);
    if parse_content_range(&content_range) != Some((completed, total)) {
        return Err("authenticated source returned a mismatched byte range".into());
    }
    let resumed_etag = response_header(response, reqwest::header::ETAG);
    if !etag.is_empty() && !resumed_etag.is_empty() && etag != resumed_etag {
        return Err("authenticated source changed during resume".into());
    }
    let encoding = response_header(response, reqwest::header::CONTENT_ENCODING);
    if !encoding.is_empty() && !encoding.eq_ignore_ascii_case("identity") {
        return Err("authenticated resume used an unsupported content encoding".into());
    }
    Ok(())
}

impl AuthenticatedTransfer {
    async fn stream_body(&mut self) -> Result<u64, String> {
        let mut retry_count = 0u32;
        let mut sample_at = Instant::now();
        let mut sample_bytes = self.completed;
        loop {
            while self.control.paused.load(Ordering::Relaxed) {
                if self.control.cancelled.load(Ordering::Relaxed) {
                    return Err("cancelled".into());
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            if self.control.cancelled.load(Ordering::Relaxed) {
                return Err("cancelled".into());
            }
            match self.response.chunk().await {
                Ok(Some(chunk)) => {
                    if self.meta.total > 0
                        && self.completed.saturating_add(chunk.len() as u64) > self.meta.total
                    {
                        return Err("authenticated response exceeded its declared size".into());
                    }
                    self.file
                        .write_all(&chunk)
                        .await
                        .map_err(|_| "could not write authenticated download".to_string())?;
                    self.completed = self.completed.saturating_add(chunk.len() as u64);
                    let elapsed = sample_at.elapsed();
                    if elapsed >= Duration::from_millis(400)
                        || (self.meta.total > 0 && self.completed == self.meta.total)
                    {
                        let speed = ((self.completed.saturating_sub(sample_bytes)) as f64
                            / elapsed.as_secs_f64().max(0.001))
                            as u64;
                        update_site_job(&self.gid, |job| {
                            job["completedLength"] = json!(self.completed.to_string());
                            job["downloadSpeed"] = json!(speed.to_string());
                        });
                        sample_at = Instant::now();
                        sample_bytes = self.completed;
                    }
                }
                Ok(None) if self.meta.total == 0 || self.completed == self.meta.total => {
                    return Ok(self.completed);
                }
                Ok(None) | Err(_) => {
                    if !self.meta.resumable
                        || self.meta.total == 0
                        || self.completed == 0
                        || self.completed >= self.meta.total
                        || retry_count >= 3
                    {
                        return Err("native authenticated transfer was interrupted".into());
                    }
                    retry_count += 1;
                    tokio::time::sleep(Duration::from_millis(250 * (1 << (retry_count - 1)))).await;
                    let resumed = send_takeover_request(
                        &self.client,
                        &self.url,
                        &self.headers,
                        Some(self.completed),
                        &self.meta.etag,
                    )
                    .await?;
                    validate_resume_response(
                        &resumed,
                        self.completed,
                        self.meta.total,
                        &self.meta.etag,
                    )?;
                    self.response = resumed;
                }
            }
        }
    }

    async fn run(mut self) {
        let result = self.stream_body().await;
        let flush_result = self.file.flush().await;
        let Self {
            gid,
            meta,
            file,
            temp_path,
            final_path,
            ..
        } = self;
        drop(file);
        if let Ok(mut transfers) = auth_transfers().lock() {
            transfers.remove(&gid);
        }
        match result {
            Ok(completed)
                if flush_result.is_ok() && (meta.total == 0 || completed == meta.total) =>
            {
                if std::fs::hard_link(&temp_path, &final_path).is_ok() {
                    let _ = std::fs::remove_file(&temp_path);
                    update_site_job(&gid, |job| {
                        job["status"] = json!("complete");
                        job["totalLength"] = json!(completed.to_string());
                        job["completedLength"] = json!(completed.to_string());
                        job["downloadSpeed"] = json!("0");
                        job["files"][0]["path"] = json!(final_path.display().to_string());
                        job["files"][0]["length"] = json!(completed.to_string());
                    });
                } else {
                    let _ = std::fs::remove_file(&temp_path);
                    update_site_job(&gid, |job| {
                        job["status"] = json!("error");
                        job["downloadSpeed"] = json!("0");
                        job["errorMessage"] = json!("could not finalize authenticated download");
                    });
                }
            }
            Err(error) if error == "cancelled" => {
                let _ = std::fs::remove_file(&temp_path);
            }
            Err(error) => {
                let _ = std::fs::remove_file(&temp_path);
                update_site_job(&gid, |job| {
                    job["status"] = json!("error");
                    job["downloadSpeed"] = json!("0");
                    job["errorMessage"] = json!(error);
                });
            }
            Ok(_) => {
                let _ = std::fs::remove_file(&temp_path);
                update_site_job(&gid, |job| {
                    job["status"] = json!("error");
                    job["downloadSpeed"] = json!("0");
                    job["errorMessage"] = json!("authenticated download was incomplete");
                });
            }
        }
        unreserve(&final_path.display().to_string());
    }
}

pub(crate) async fn start_prepared_authenticated_transfer(
    prepared: PreparedAuthenticatedTransfer,
    requested_dir: Option<&str>,
    requested_name: Option<&str>,
    paused: bool,
    organize: bool,
) -> Result<String, String> {
    let PreparedAuthenticatedTransfer {
        client,
        url,
        headers,
        meta,
        initial_bytes,
        response,
    } = prepared;
    let output_name = requested_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| output_filename_with_content_type(name, Some(&meta.content_type)))
        .unwrap_or_else(|| meta.filename.clone());
    let destination_dir = requested_dir
        .map(str::trim)
        .filter(|dir| !dir.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            if organize {
                category_of(&output_name).1
            } else {
                download_dir()
            }
        });
    std::fs::create_dir_all(&destination_dir)
        .map_err(|_| "could not create authenticated download folder".to_string())?;
    let output_name = unique_out(&destination_dir, &output_name);
    let final_path = destination_dir.join(&output_name);
    let temp_path = std::path::PathBuf::from(format!("{}.dm-auth", final_path.display()));
    let mut file = match tokio::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp_path)
        .await
    {
        Ok(file) => file,
        Err(_) => {
            unreserve(&final_path.display().to_string());
            return Err("could not allocate authenticated download output".into());
        }
    };
    if file.write_all(&initial_bytes).await.is_err() || file.flush().await.is_err() {
        drop(file);
        let _ = std::fs::remove_file(&temp_path);
        unreserve(&final_path.display().to_string());
        return Err("could not write authenticated download".into());
    }
    let gid = format!("site-auth-{}", now_ms());
    let control = AuthTransferControl {
        cancelled: Arc::new(AtomicBool::new(false)),
        paused: Arc::new(AtomicBool::new(paused)),
    };
    let job = json!({
        "gid": gid,
        "status": if paused { "paused" } else { "active" },
        "addedAt": now_ms(),
        "totalLength": meta.total.to_string(),
        "completedLength": initial_bytes.len().to_string(),
        "downloadSpeed": "0",
        "uploadSpeed": "0",
        "connections": "1",
        "dir": destination_dir.display().to_string(),
        "files": [{
            "path": final_path.display().to_string(),
            "length": meta.total.to_string(),
            "uris": [{ "uri": url }]
        }],
        "dmKind": "browser-auth",
        "dmTitle": output_name,
        "dmTotalEstimated": false
    });
    let registered = auth_transfers()
        .lock()
        .map_err(|_| "authenticated transfer registry is unavailable".to_string())
        .and_then(|mut transfers| {
            let mut jobs = site_jobs()
                .lock()
                .map_err(|_| "download list is unavailable".to_string())?;
            transfers.insert(gid.clone(), control.clone());
            jobs.push(job);
            Ok(())
        });
    if let Err(error) = registered {
        drop(file);
        let _ = std::fs::remove_file(&temp_path);
        unreserve(&final_path.display().to_string());
        return Err(error);
    }
    mark_download_added(&gid);
    if requested_dir.is_some()
        && let Ok(mut no_move) = no_organize().lock()
    {
        no_move.insert(gid.clone());
    }
    let worker_gid = gid.clone();
    tauri::async_runtime::spawn(
        AuthenticatedTransfer {
            gid: worker_gid,
            client,
            url,
            headers,
            meta,
            completed: initial_bytes.len() as u64,
            response,
            file,
            temp_path,
            final_path,
            control,
        }
        .run(),
    );
    Ok(gid)
}

pub(crate) fn queue_authenticated_confirmation(
    prepared: PreparedAuthenticatedTransfer,
) -> Result<(String, String), String> {
    let id = format!("pend-auth-{}", now_ms());
    let filename = prepared.meta.filename.clone();
    let size = prepared.meta.total;
    let category = category_of(&filename).0;
    let source_url = prepared.url.clone();
    pending_auth_transfers()
        .lock()
        .map_err(|_| "authenticated confirmation registry is unavailable".to_string())?
        .insert(id.clone(), prepared);
    let pending_item = json!({
        "id": id,
        "url": source_url,
        "kind": "browser-auth",
        "filename": filename,
        "size": size.to_string(),
        "category": category,
        "status": "ready",
        "forcePrompt": true
    });
    if let Err(error) = pending()
        .lock()
        .map_err(|_| "download confirmation list is unavailable".to_string())
        .map(|mut items| items.push(pending_item))
    {
        if let Ok(mut transfers) = pending_auth_transfers().lock() {
            transfers.remove(&id);
        }
        return Err(error);
    }
    Ok((id, filename))
}

pub(crate) async fn prepare_authenticated_takeover(
    request: BrowserTakeoverRequest,
    negotiation_cancelled: Arc<AtomicBool>,
) -> Result<PreparedAuthenticatedTransfer, String> {
    let headers = validate_takeover_request(&request)?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(12))
        .read_timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| "native authenticated client is unavailable".to_string())?;
    let mut response = tokio::select! {
        result = send_takeover_request(&client, &request.url, &headers, None, "") => result?,
        _ = wait_for_takeover_cancellation(&negotiation_cancelled) => {
            return Err("browser takeover was cancelled".into());
        }
    };
    let meta = validate_takeover_response(&response, &request)?;
    let mut initial_bytes = Vec::new();
    while initial_bytes.len() < 8192
        && (meta.total == 0 || (initial_bytes.len() as u64) < meta.total)
    {
        let chunk = tokio::select! {
            result = response.chunk() => result
                .map_err(|_| "native authenticated response could not be read".to_string())?,
            _ = wait_for_takeover_cancellation(&negotiation_cancelled) => {
                return Err("browser takeover was cancelled".into());
            }
        };
        let Some(chunk) = chunk else {
            if meta.total == 0 && !initial_bytes.is_empty() {
                break;
            }
            return Err("authenticated response ended before its declared size".into());
        };
        initial_bytes.extend_from_slice(&chunk);
    }
    validate_takeover_prefix(&initial_bytes, &meta.filename, &meta.content_type)?;
    if meta.total > 0 && initial_bytes.len() as u64 > meta.total {
        return Err("authenticated response exceeded its declared size".into());
    }
    if negotiation_cancelled.load(Ordering::Relaxed) {
        return Err("browser takeover was cancelled".into());
    }
    Ok(PreparedAuthenticatedTransfer {
        client,
        url: request.url,
        headers,
        meta,
        initial_bytes,
        response,
    })
}
