use crate::{
    aria2::ARIA2,
    download_categories::category_of,
    download_files::no_organize,
    download_meta::mark_download_added,
    file_naming::unique_out,
    settings::{download_dir, state_dir},
    url_utils::{host_of, percent_decode, url_filename},
};
use once_cell::sync::{Lazy, OnceCell};
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

static GRABBED: OnceCell<Mutex<Value>> = OnceCell::new();
static GRAB_REQUEST: OnceCell<Mutex<Option<String>>> = OnceCell::new();
static GRABS: OnceCell<Mutex<HashMap<String, GrabState>>> = OnceCell::new();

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

pub(crate) fn grab_request() -> &'static Mutex<Option<String>> {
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

async fn fetch_text(
    client: &reqwest::Client,
    url: &str,
    referer: &Option<String>,
    cookies: &Option<String>,
) -> Result<String, String> {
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
    let response = request
        .send()
        .await
        .map_err(|error| format!("Could not fetch page: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "The site returned HTTP {}.",
            response.status().as_u16()
        ));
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
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent("Mozilla/5.0 (X11; Linux x86_64) DownMan-SiteGrabber")
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());
    let mut frontier = VecDeque::new();
    frontier.push_back((start.clone(), 0));
    let mut visited = HashSet::new();

    while let Some((url, depth)) = frontier.pop_front() {
        if cancel.load(Ordering::Relaxed) || visited.len() >= 400 {
            break;
        }
        if visited.contains(&url) {
            continue;
        }
        visited.insert(url.clone());
        let html = fetch_text(&client, &url, &referer, &cookies).await;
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
    let (referer, cookies, layout) = {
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
        )
    };
    let client = ARIA2.get().ok_or_else(|| "aria2 not started".to_string())?;
    let mut added = 0u64;
    let mut failed_urls = Vec::new();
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
        let base = download_dir().join("SiteGrab").join(if host.is_empty() {
            "site".to_string()
        } else {
            host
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
        options.insert("dir".into(), json!(destination_dir.display().to_string()));
        options.insert("out".into(), json!(output_name));
        match client
            .add_uri(vec![url.clone()], Value::Object(options))
            .await
        {
            Ok(gid) => {
                mark_download_added(&gid);
                added += 1;
                mark_grabbed(&url);
                if let Ok(mut explicit_destinations) = no_organize().lock() {
                    explicit_destinations.insert(gid);
                }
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
    Ok(json!({
        "added": added,
        "failed": failed_urls.len(),
        "failedUrls": failed_urls
    }))
}
