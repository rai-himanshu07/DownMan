use crate::url_utils::host_of;
use std::time::Duration;

#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) enum Route {
    Aria2,
    Ytdlp,
}

/// A routing decision plus any content type learned while probing.
pub(crate) struct Routing {
    pub(crate) route: Route,
    pub(crate) ctype: Option<String>,
}

impl Routing {
    pub(crate) fn just(route: Route) -> Self {
        Self { route, ctype: None }
    }
}

pub(crate) fn route_from_media_evidence(kind: &str, content_type: Option<&str>) -> Option<Route> {
    let content_type = content_type.unwrap_or("").to_lowercase();
    if kind == "manifest"
        || kind == "stream"
        || content_type.contains("mpegurl")
        || content_type.contains("dash+xml")
    {
        return Some(Route::Ytdlp);
    }
    if content_type.starts_with("video/") || content_type.starts_with("audio/") {
        return Some(Route::Aria2);
    }
    None
}

pub(crate) fn is_torrent_like(url: &str) -> bool {
    url.starts_with("magnet:")
        || url
            .split(['?', '#'])
            .next()
            .unwrap_or("")
            .to_lowercase()
            .ends_with(".torrent")
}

pub(crate) fn is_stream_manifest(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_lowercase();
    path.ends_with(".m3u8")
        || path.ends_with(".mpd")
        || path.ends_with(".f4m")
        || path.ends_with(".ism")
}

/// Hosts that provide a soft yt-dlp fallback hint after stronger evidence and probing.
pub(crate) fn is_known_ytdlp_host(url: &str) -> bool {
    let host = host_of(url).to_lowercase();
    const SITES: &[&str] = &[
        "youtube.com",
        "youtube-nocookie.com",
        "youtu.be",
        "vimeo.com",
        "dailymotion.com",
        "tiktok.com",
        "instagram.com",
        "twitter.com",
        "x.com",
        "facebook.com",
        "fb.watch",
        "twitch.tv",
        "soundcloud.com",
        "bandcamp.com",
        "reddit.com",
        "streamable.com",
        "bilibili.com",
        "nicovideo.jp",
        "ok.ru",
        "rutube.ru",
        "vk.com",
        "odysee.com",
    ];
    SITES
        .iter()
        .any(|site| host == *site || host.ends_with(&format!(".{site}")))
}

pub(crate) fn is_direct_file_url(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_lowercase();
    [
        ".mp4", ".m4v", ".webm", ".mkv", ".mov", ".m4a", ".mp3", ".aac", ".flac", ".ogg", ".wav",
        ".opus", ".ts", ".gif", ".jpg", ".jpeg", ".png", ".webp", ".avif", ".bmp", ".svg",
    ]
    .iter()
    .any(|extension| path.ends_with(extension))
}

pub(crate) fn should_shortcut_site_to_direct(url: &str, force_ytdlp: bool) -> bool {
    !force_ytdlp && is_direct_file_url(url)
}

pub(crate) async fn url_is_media(url: &str, referer: Option<&str>) -> bool {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .build()
    {
        Ok(client) => client,
        Err(_) => return false,
    };
    let mut request = client.head(url);
    if let Some(referer) = referer.filter(|referer| !referer.is_empty()) {
        request = request.header(reqwest::header::REFERER, referer);
    }
    if let Ok(response) = request.send().await {
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_lowercase();
        return content_type.starts_with("image/")
            || content_type.starts_with("video/")
            || content_type.starts_with("audio/")
            || content_type.starts_with("application/octet-stream");
    }
    false
}

async fn head_classify(url: &str, referer: Option<&str>) -> Option<(Route, String)> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .ok()?;
    let mut request = client.head(url);
    if let Some(referer) = referer.filter(|referer| !referer.is_empty()) {
        request = request.header(reqwest::header::REFERER, referer);
    }
    let mut response = request.send().await.ok()?;
    if matches!(response.status().as_u16(), 403 | 405 | 501) {
        let mut ranged = client.get(url).header(reqwest::header::RANGE, "bytes=0-0");
        if let Some(referer) = referer.filter(|referer| !referer.is_empty()) {
            ranged = ranged.header(reqwest::header::REFERER, referer);
        }
        if let Ok(ranged_response) = ranged.send().await {
            response = ranged_response;
        }
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    let attachment = response
        .headers()
        .get(reqwest::header::CONTENT_DISPOSITION)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.to_lowercase().contains("attachment"))
        .unwrap_or(false);
    if attachment {
        return Some((Route::Aria2, content_type));
    }
    if content_type.contains("mpegurl") || content_type.contains("dash+xml") {
        return Some((Route::Ytdlp, content_type));
    }
    if content_type.starts_with("image/")
        || content_type.starts_with("video/")
        || content_type.starts_with("audio/")
        || content_type.starts_with("application/octet-stream")
    {
        return Some((Route::Aria2, content_type));
    }
    if content_type.starts_with("text/html") || content_type.contains("xhtml") {
        return Some((Route::Ytdlp, content_type));
    }
    None
}

/// Pick an engine by cheap evidence first, then probe ambiguous HTTP URLs.
pub(crate) async fn decide_route(
    url: &str,
    kind: &str,
    element: Option<&str>,
    has_stream: bool,
    content_type: Option<&str>,
    referer: Option<&str>,
) -> Routing {
    if is_torrent_like(url) {
        return Routing::just(Route::Aria2);
    }
    if is_stream_manifest(url) {
        return Routing::just(Route::Ytdlp);
    }
    if let Some(route) = route_from_media_evidence(kind, content_type) {
        return Routing {
            route,
            ctype: content_type.map(str::to_string),
        };
    }
    if is_direct_file_url(url) {
        return Routing::just(Route::Aria2);
    }
    match element {
        Some("img") | Some("image") => return Routing::just(Route::Aria2),
        Some("video-mse") | Some("audio-mse") => return Routing::just(Route::Ytdlp),
        _ => {}
    }
    if has_stream || kind == "stream" {
        return Routing::just(Route::Ytdlp);
    }
    let site_hint = is_known_ytdlp_host(url);
    let default = if kind == "page" || kind == "site" || (kind.is_empty() && site_hint) {
        Route::Ytdlp
    } else {
        Route::Aria2
    };
    if !url.starts_with("http") {
        return Routing::just(default);
    }
    match head_classify(url, referer).await {
        Some((route, content_type)) => Routing {
            route,
            ctype: Some(content_type),
        },
        None => Routing::just(default),
    }
}
