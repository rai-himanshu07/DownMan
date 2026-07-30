use crate::file_naming::{bounded_output_filename, reserved};
use std::io::Read;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MediaPayloadIssue {
    HlsManifest,
    DashManifest,
    Html,
    Json,
}

impl MediaPayloadIssue {
    pub(crate) fn description(self) -> &'static str {
        match self {
            Self::HlsManifest => "HLS playlist",
            Self::DashManifest => "DASH manifest",
            Self::Html => "HTML page",
            Self::Json => "JSON metadata",
        }
    }

    pub(crate) fn ffmpeg_input_format(self) -> Option<&'static str> {
        match self {
            Self::HlsManifest => Some("hls"),
            Self::DashManifest => Some("dash"),
            Self::Html | Self::Json => None,
        }
    }
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct FfmpegProgressRecord {
    pub(crate) total_size: u64,
    pub(crate) out_time_us: u64,
    pub(crate) processing_speed: String,
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct YtdlpProgressState {
    phase_base: u64,
    last_downloaded: u64,
}

#[derive(Debug, PartialEq)]
pub(crate) struct YtdlpProgressUpdate {
    pub(crate) completed: u64,
    pub(crate) total: Option<u64>,
    pub(crate) total_is_estimate: bool,
}

pub(crate) fn progress_number(value: &str) -> Option<u64> {
    value
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite() && *number > 0.0)
        .map(|number| number as u64)
}

pub(crate) fn accumulate_ytdlp_progress(
    state: &mut YtdlpProgressState,
    downloaded: u64,
    exact_total: Option<u64>,
    estimated_total: Option<u64>,
) -> YtdlpProgressUpdate {
    if downloaded + 1 < state.last_downloaded {
        state.phase_base = state.phase_base.saturating_add(state.last_downloaded);
    }
    state.last_downloaded = downloaded;
    let completed = state.phase_base.saturating_add(downloaded);
    let total = exact_total
        .or(estimated_total)
        .map(|value| state.phase_base.saturating_add(value).max(completed));
    YtdlpProgressUpdate {
        completed,
        total,
        total_is_estimate: exact_total.is_none() && estimated_total.is_some(),
    }
}

/// Consume one `ffmpeg -progress` key/value line. `Some(true)` marks the end of
/// a sample and tells the caller to publish the accumulated values to the UI.
pub(crate) fn consume_ffmpeg_progress_line(
    record: &mut FfmpegProgressRecord,
    line: &str,
) -> Option<bool> {
    let (key, value) = line.trim().split_once('=')?;
    match key {
        "total_size" => record.total_size = value.parse().unwrap_or(record.total_size),
        "out_time_us" => record.out_time_us = value.parse().unwrap_or(record.out_time_us),
        "speed" => {
            record.processing_speed = match value.trim() {
                "" | "N/A" => String::new(),
                speed => speed.to_string(),
            }
        }
        "progress" => return Some(true),
        "frame" | "fps" | "stream_0_0_q" | "bitrate" | "out_time_ms" | "out_time"
        | "dup_frames" | "drop_frames" => {}
        _ => return None,
    }
    Some(false)
}

pub(crate) fn media_payload_issue_from_prefix(prefix: &[u8]) -> Option<MediaPayloadIssue> {
    let text = String::from_utf8_lossy(prefix);
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    let lowercase = trimmed.to_lowercase();
    if trimmed.starts_with("#EXTM3U") {
        Some(MediaPayloadIssue::HlsManifest)
    } else if lowercase.starts_with("<mpd")
        || (lowercase.starts_with("<?xml") && lowercase.contains("<mpd"))
    {
        Some(MediaPayloadIssue::DashManifest)
    } else if lowercase.starts_with("<!doctype html") || lowercase.starts_with("<html") {
        Some(MediaPayloadIssue::Html)
    } else if trimmed.starts_with('{') || trimmed.starts_with('[') {
        Some(MediaPayloadIssue::Json)
    } else {
        None
    }
}

pub(crate) fn downloaded_media_payload_issue(path: &std::path::Path) -> Option<MediaPayloadIssue> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !matches!(
        extension.as_str(),
        "mp4"
            | "m4v"
            | "webm"
            | "mkv"
            | "mov"
            | "avi"
            | "flv"
            | "3gp"
            | "mpeg"
            | "mpg"
            | "ts"
            | "m4a"
            | "mp3"
            | "aac"
            | "flac"
            | "ogg"
            | "opus"
            | "wav"
    ) {
        return None;
    }
    let mut prefix = Vec::with_capacity(8192);
    std::fs::File::open(path)
        .ok()?
        .take(8192)
        .read_to_end(&mut prefix)
        .ok()?;
    media_payload_issue_from_prefix(&prefix)
}

pub(crate) fn ytdlp_out_stem(name: &str) -> String {
    let mut stem: String = name
        .chars()
        .filter(|character| *character != '/' && *character != '%')
        .collect();
    stem = stem.trim().to_string();
    if let Some(dot) = stem.rfind('.') {
        let extension = &stem[dot + 1..];
        if !extension.is_empty()
            && extension.len() <= 5
            && extension
                .chars()
                .all(|character| character.is_ascii_alphanumeric())
        {
            stem.truncate(dot);
        }
    }
    if stem.is_empty() {
        "video".into()
    } else {
        stem
    }
}

pub(crate) fn unique_ytdlp_stem(dir: &std::path::Path, name: &str) -> (String, String) {
    std::fs::create_dir_all(dir).ok();
    let base = ytdlp_out_stem(name);
    let mut index = 0;
    loop {
        let stem = bounded_output_filename(&base, (index > 0).then_some(index));
        let prefix = format!("{stem}.");
        let exists = std::fs::read_dir(dir)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .any(|filename| filename.starts_with(&prefix));
        let reservation = dir
            .join(format!("{stem}.__dm_ytdlp__"))
            .display()
            .to_string();
        let reserved_now = reserved()
            .lock()
            .map(|paths| paths.contains(&reservation))
            .unwrap_or(false);
        if !exists && !reserved_now {
            if let Ok(mut paths) = reserved().lock() {
                paths.insert(reservation.clone());
            }
            return (stem, reservation);
        }
        index += 1;
    }
}
