use crate::{
    aria2::ARIA2,
    download_categories::category_of,
    download_files::no_organize,
    download_meta::{
        DirectMediaRetryContext, attach_direct_media_retry_context, attach_profile_snapshot,
        dl_meta, mark_download_added,
    },
    download_queues::assign_profile_queue,
    file_naming::{unique_out, unreserve},
    media_policy,
    media_progress::{
        FfmpegProgressRecord, MediaPayloadIssue, YtdlpProgressState, accumulate_ytdlp_progress,
        consume_ffmpeg_progress_line, downloaded_media_payload_issue, progress_number,
        unique_ytdlp_stem,
    },
    media_routing::{
        MediaCandidate, MediaDownloadOptions, decide_media_route, retryable_media_transport_error,
        unwrap_media_url,
    },
    profiles::DownloadProfile,
    routing::{Route, Routing, is_direct_file_url, should_shortcut_site_to_direct, url_is_media},
    scheduler,
    settings::{download_dir, snap_home_env_overrides},
    site_jobs::{site_cancelled, site_jobs, site_processes, update_site_job},
    url_utils::filename_with_ext,
};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::process::CommandExt,
    process::{Child, ChildStderr, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone)]
pub(crate) struct MediaRuntime {
    binary: String,
    augmented_path: String,
    js_runtime: Option<String>,
    organize: bool,
    notify: fn(&str, &str),
    transfer_job_metadata: fn(&str, &str),
}

impl MediaRuntime {
    pub(crate) fn new(
        binary: String,
        augmented_path: String,
        js_runtime: Option<String>,
        organize: bool,
        notify: fn(&str, &str),
        transfer_job_metadata: fn(&str, &str),
    ) -> Self {
        Self {
            binary,
            augmented_path,
            js_runtime,
            organize,
            notify,
            transfer_job_metadata,
        }
    }
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

pub(crate) struct SiteCommandSpec<'a> {
    pub(crate) binary: &'a str,
    pub(crate) augmented_path: &'a str,
    pub(crate) js_runtime: Option<&'a str>,
    pub(crate) url: &'a str,
    pub(crate) out_template: &'a std::path::Path,
    pub(crate) out_name: Option<&'a str>,
    pub(crate) format: &'a str,
    pub(crate) referer: Option<&'a str>,
    pub(crate) cookies_browser: Option<&'a str>,
    pub(crate) subs: bool,
    pub(crate) sponsorblock: bool,
    pub(crate) profile: &'a DownloadProfile,
    pub(crate) network: &'a scheduler::NetworkOverride,
    pub(crate) forced_manifest: Option<MediaPayloadIssue>,
}

pub(crate) fn build_site_download_command(spec: SiteCommandSpec<'_>) -> Command {
    let mut command = Command::new(spec.binary);
    command
        .env("PYTHONUNBUFFERED", "1")
        .env("PATH", spec.augmented_path)
        .envs(snap_home_env_overrides())
        .arg("--newline")
        .arg("--progress")
        .arg("--no-playlist")
        .arg("--no-mtime")
        .arg("-o")
        .arg(spec.out_template)
        .arg("--progress-template")
        .arg("download:DM\u{a7}%(progress.downloaded_bytes)s\u{a7}%(progress.total_bytes)s\u{a7}%(progress.total_bytes_estimate)s\u{a7}%(progress.speed)s\u{a7}%(info.title)s")
        .arg("--no-simulate")
        .arg("--print")
        .arg("before_dl:DMINFO\u{a7}%(duration)s\u{a7}%(filesize)s\u{a7}%(filesize_approx)s\u{a7}%(title)s")
        .arg("--print")
        .arg("after_move:DMFILE\u{a7}%(filepath)s");
    if spec
        .out_name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .is_none()
    {
        command.arg("--restrict-filenames");
    }
    if let Some(runtime) = spec.js_runtime {
        command.arg("--js-runtimes").arg(runtime);
    }
    for argument in media_policy::command_args(
        spec.profile,
        (!spec.format.trim().is_empty()).then_some(spec.format),
        spec.subs,
        spec.sponsorblock,
    ) {
        command.arg(argument);
    }
    let proxy = if spec.network.proxy.is_empty() {
        spec.profile.proxy.as_str()
    } else {
        spec.network.proxy.as_str()
    };
    if !proxy.trim().is_empty() {
        command.arg("--proxy").arg(proxy.trim());
    }
    let user_agent = if spec.network.user_agent.is_empty() {
        spec.profile.user_agent.as_str()
    } else {
        spec.network.user_agent.as_str()
    };
    if !user_agent.trim().is_empty() {
        command.arg("--user-agent").arg(user_agent.trim());
    }
    let headers = if spec.network.headers.is_empty() {
        &spec.profile.headers
    } else {
        &spec.network.headers
    };
    for header in headers {
        command.arg("--add-header").arg(header);
    }
    let speed_limit = if spec.network.max_download_limit.is_empty() {
        spec.profile.max_download_limit.as_str()
    } else {
        spec.network.max_download_limit.as_str()
    };
    if !speed_limit.trim().is_empty() {
        command.arg("--limit-rate").arg(speed_limit.trim());
    }
    let connections = if spec.network.connections > 0 {
        spec.network.connections
    } else {
        spec.profile.connections
    };
    if connections > 0 {
        command
            .arg("--concurrent-fragments")
            .arg(connections.to_string());
    }
    if spec.profile.retries > 0 {
        command
            .arg("--retries")
            .arg(spec.profile.retries.to_string());
    }
    if let Some(input_format) = spec
        .forced_manifest
        .and_then(MediaPayloadIssue::ffmpeg_input_format)
    {
        command
            .arg("--downloader")
            .arg("ffmpeg")
            .arg("--downloader-args")
            .arg(format!("ffmpeg_i:-f {input_format}"))
            .arg("--downloader-args")
            .arg("ffmpeg_o:-progress pipe:2 -nostats");
    }
    if let Some(referer) = spec.referer.filter(|referer| !referer.is_empty()) {
        command.arg("--referer").arg(referer);
    }
    let cookies_browser = if spec.network.cookies_browser.is_empty() {
        spec.cookies_browser
    } else {
        Some(spec.network.cookies_browser.as_str())
    };
    if let Some(browser) =
        cookies_browser.filter(|browser| !browser.is_empty() && *browser != "none")
    {
        command.arg("--cookies-from-browser").arg(browser);
    }
    command.process_group(0);
    command
        .arg("--")
        .arg(spec.url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

pub(crate) type MediaErrorBuffer = Arc<Mutex<Vec<String>>>;

pub(crate) fn spawn_site_stderr_reader(
    stderr: Option<ChildStderr>,
    progress_id: String,
) -> (MediaErrorBuffer, std::thread::JoinHandle<()>) {
    let errors = Arc::new(Mutex::new(Vec::<String>::new()));
    let writer_errors = errors.clone();
    let reader = std::thread::spawn(move || {
        if let Some(stderr) = stderr {
            let mut progress = FfmpegProgressRecord::default();
            let mut previous_size = 0u64;
            let mut previous_sample = Instant::now();
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if let Some(publish) = consume_ffmpeg_progress_line(&mut progress, &line) {
                    if publish {
                        let sampled_at = Instant::now();
                        let sample_seconds =
                            sampled_at.duration_since(previous_sample).as_secs_f64();
                        let bytes_per_second = if sample_seconds > 0.0 {
                            progress
                                .total_size
                                .saturating_sub(previous_size)
                                .checked_div((sample_seconds.max(0.001) * 1000.0) as u64)
                                .unwrap_or(0)
                                .saturating_mul(1000)
                        } else {
                            0
                        };
                        previous_size = progress.total_size;
                        previous_sample = sampled_at;
                        update_site_job(&progress_id, |job| {
                            job["completedLength"] = json!(progress.total_size.to_string());
                            job["downloadSpeed"] = json!(bytes_per_second.to_string());
                            job["dmElapsedSeconds"] =
                                json!(progress.out_time_us as f64 / 1_000_000.0);
                            job["dmProcessingSpeed"] = json!(progress.processing_speed);
                        });
                    }
                    continue;
                }
                if let Ok(mut errors) = writer_errors.lock() {
                    errors.push(line);
                    if errors.len() > 60 {
                        let overflow = errors.len() - 60;
                        errors.drain(0..overflow);
                    }
                }
            }
        }
    });
    (errors, reader)
}

pub(crate) fn consume_site_stdout(
    stdout: Option<ChildStdout>,
    job_id: &str,
    source_url: &str,
) -> Option<(String, MediaPayloadIssue)> {
    let mut invalid_output = None;
    if let Some(stdout) = stdout {
        let mut progress_state = YtdlpProgressState::default();
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(rest) = line.strip_prefix("DMINFO\u{a7}") {
                let fields: Vec<&str> = rest.split('\u{a7}').collect();
                if fields.len() >= 4 {
                    let duration = fields[0].parse::<f64>().unwrap_or(0.0);
                    let exact_size = progress_number(fields[1]);
                    let estimated_size = progress_number(fields[2]);
                    let title = fields[3..].join("\u{a7}");
                    update_site_job(job_id, |job| {
                        if !title.is_empty() && title != "NA" {
                            job["dmTitle"] = json!(title);
                        }
                        if duration > 0.0 {
                            job["dmDurationSeconds"] = json!(duration);
                        }
                        if let Some(size) = exact_size.or(estimated_size) {
                            job["totalLength"] = json!(size.to_string());
                            job["dmTotalEstimated"] =
                                json!(exact_size.is_none() && estimated_size.is_some());
                        }
                    });
                }
                continue;
            }
            if let Some(path) = line.strip_prefix("DMFILE\u{a7}") {
                if let Some(issue) = downloaded_media_payload_issue(std::path::Path::new(path)) {
                    invalid_output = Some((path.to_string(), issue));
                    continue;
                }
                if let Ok(metadata) = std::fs::metadata(path) {
                    let size = metadata.len();
                    let full_path = path.to_string();
                    update_site_job(job_id, |job| {
                        job["totalLength"] = json!(size.to_string());
                        job["completedLength"] = json!(size.to_string());
                        job["dmTotalEstimated"] = json!(false);
                        job["files"] = json!([{
                            "path": full_path,
                            "uris": [{ "uri": source_url }]
                        }]);
                    });
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("DM\u{a7}") {
                let fields: Vec<&str> = rest.split('\u{a7}').collect();
                if fields.len() >= 5 {
                    let downloaded = progress_number(fields[0]).unwrap_or(0);
                    let exact_total = progress_number(fields[1]);
                    let estimated_total = progress_number(fields[2]);
                    let speed = fields[3].parse::<f64>().unwrap_or(0.0) as u64;
                    let title = fields[4..].join("\u{a7}");
                    let progress = accumulate_ytdlp_progress(
                        &mut progress_state,
                        downloaded,
                        exact_total,
                        estimated_total,
                    );
                    update_site_job(job_id, |job| {
                        job["completedLength"] = json!(progress.completed.to_string());
                        if let Some(total) = progress.total {
                            job["totalLength"] = json!(total.to_string());
                            job["dmTotalEstimated"] = json!(progress.total_is_estimate);
                        }
                        job["downloadSpeed"] = json!(speed.to_string());
                        if !title.is_empty() && title != "NA" {
                            job["dmTitle"] = json!(title);
                        }
                    });
                }
                continue;
            }
        }
    }
    invalid_output
}

pub(crate) fn start_direct_media(
    candidate: &MediaCandidate,
    options: &MediaDownloadOptions,
    routing: &Routing,
    organize: bool,
) -> Result<String, String> {
    let filename = options
        .out_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            filename_with_ext(
                &candidate.url,
                routing
                    .ctype
                    .as_deref()
                    .or(candidate.content_type.as_deref()),
            )
        });
    let default_dir = if organize {
        category_of(&filename).1
    } else {
        download_dir()
    };
    let destination_dir = options
        .out_dir
        .as_deref()
        .map(str::trim)
        .filter(|dir| !dir.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| media_policy::output_dir(&options.profile, &default_dir));
    std::fs::create_dir_all(&destination_dir).ok();
    let output_name = unique_out(&destination_dir, &filename);
    let mut aria_options = serde_json::Map::new();
    aria_options.insert("dir".into(), json!(destination_dir.display().to_string()));
    aria_options.insert("out".into(), json!(output_name));
    media_policy::apply_aria2_options(&options.profile, &mut aria_options, &destination_dir);
    if let Some(referer) = options
        .referer
        .as_deref()
        .filter(|referer| !referer.is_empty())
    {
        aria_options.insert("referer".into(), json!(referer));
    }
    if options.paused {
        aria_options.insert("pause".into(), json!("true"));
    }
    let url = candidate.url.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = tauri::async_runtime::block_on(async move {
            let aria = ARIA2.get().ok_or_else(|| "aria2 not started".to_string())?;
            aria.add_uri(vec![url], serde_json::Value::Object(aria_options))
                .await
                .map_err(|error| error.to_string())
        });
        let _ = sender.send(result);
    });
    let gid = receiver
        .recv()
        .unwrap_or_else(|_| Err("aria2 add failed".into()))?;
    mark_download_added(&gid);
    attach_profile_snapshot(&gid, &options.profile);
    attach_direct_media_retry_context(
        &gid,
        DirectMediaRetryContext {
            format: options.format.clone(),
            referer: options.referer.clone(),
            cookies_browser: options.cookies.clone(),
            subs: options.subs,
            sponsorblock: options.sponsorblock,
        },
    );
    assign_profile_queue(&candidate.url, &options.profile);
    if let Ok(mut explicit_destinations) = no_organize().lock() {
        explicit_destinations.insert(gid.clone());
    }
    Ok(gid)
}

pub(crate) fn start_media_candidates(
    candidates: Vec<MediaCandidate>,
    options: MediaDownloadOptions,
    runtime: MediaRuntime,
) -> Result<String, String> {
    let mut errors = Vec::new();
    for (index, candidate) in candidates.iter().enumerate() {
        let routing = decide_media_route(candidate, &options);
        if routing.route == Route::Ytdlp {
            return start_site_download_with_fallbacks(
                candidate.url.clone(),
                options.clone(),
                candidates[index + 1..].to_vec(),
                true,
                false,
                None,
                runtime,
            );
        }
        match start_direct_media(candidate, &options, &routing, runtime.organize) {
            Ok(gid) => return Ok(gid),
            Err(error) => errors.push(error),
        }
    }
    Err(errors
        .pop()
        .unwrap_or_else(|| "no viable media candidate".into()))
}

struct SiteFinalizationContext {
    job_id: String,
    source_url: String,
    format: String,
    referer: Option<String>,
    output_reservation: Option<String>,
    fallback_options: MediaDownloadOptions,
    fallback_candidates: Vec<MediaCandidate>,
    force_ytdlp: bool,
    transport_retry_attempted: bool,
    forced_manifest: Option<MediaPayloadIssue>,
    runtime: MediaRuntime,
}

fn finalize_site_download(
    mut child: Child,
    stdout: Option<ChildStdout>,
    stderr_reader: std::thread::JoinHandle<()>,
    error_buffer: MediaErrorBuffer,
    context: SiteFinalizationContext,
) {
    let SiteFinalizationContext {
        job_id,
        source_url,
        format,
        referer,
        output_reservation,
        fallback_options,
        fallback_candidates,
        force_ytdlp,
        transport_retry_attempted,
        forced_manifest,
        runtime,
    } = context;
    let invalid_output = consume_site_stdout(stdout, &job_id, &source_url);
    let process_success = child.wait().map(|status| status.success()).unwrap_or(false);
    let _ = stderr_reader.join();
    if let Some(path) = output_reservation.as_deref() {
        unreserve(path);
    }
    if let Ok(mut processes) = site_processes().lock() {
        processes.remove(&job_id);
    }
    let cancelled = site_cancelled()
        .lock()
        .map(|mut ids| ids.remove(&job_id))
        .unwrap_or(false);
    if cancelled {
        return;
    }
    let mut error_lines = error_buffer
        .lock()
        .map(|errors| errors.clone())
        .unwrap_or_default();
    if let Some((path, issue)) = invalid_output.as_ref() {
        let _ = std::fs::remove_file(path);
        error_lines.push(format!(
            "ERROR: Downloaded response was an {}, not a media file",
            issue.description()
        ));
    }
    let success = process_success && invalid_output.is_none();
    if !success {
        if forced_manifest.is_none()
            && let Some((_, issue)) = invalid_output.as_ref()
            && issue.ffmpeg_input_format().is_some()
            && let Ok(retry_id) = start_site_download_with_fallbacks(
                source_url.clone(),
                fallback_options.clone(),
                fallback_candidates.clone(),
                true,
                transport_retry_attempted,
                Some(*issue),
                runtime.clone(),
            )
        {
            (runtime.transfer_job_metadata)(&job_id, &retry_id);
            if let Ok(mut jobs) = site_jobs().lock() {
                jobs.retain(|job| job.get("gid").and_then(Value::as_str) != Some(job_id.as_str()));
            }
            return;
        }
        if !transport_retry_attempted
            && error_lines
                .iter()
                .any(|line| retryable_media_transport_error(line))
            && let Ok(retry_id) = start_site_download_with_fallbacks(
                source_url.clone(),
                fallback_options.clone(),
                fallback_candidates.clone(),
                force_ytdlp,
                true,
                forced_manifest,
                runtime.clone(),
            )
        {
            (runtime.transfer_job_metadata)(&job_id, &retry_id);
            if let Ok(mut jobs) = site_jobs().lock() {
                jobs.retain(|job| job.get("gid").and_then(Value::as_str) != Some(job_id.as_str()));
            }
            return;
        }
        let unsupported_url = error_lines
            .iter()
            .rev()
            .find_map(|line| {
                line.split("Unsupported URL:")
                    .nth(1)
                    .map(|value| value.split_whitespace().next().unwrap_or("").to_string())
            })
            .map(|url| unwrap_media_url(&url))
            .filter(|url| url.starts_with("http"));
        let direct_url = unsupported_url.filter(|url| {
            is_direct_file_url(url) || {
                let candidate_url = url.clone();
                let candidate_referer = referer.clone();
                tauri::async_runtime::block_on(async move {
                    url_is_media(&candidate_url, candidate_referer.as_deref()).await
                })
            }
        });
        if let Some(url) = direct_url {
            let candidate = MediaCandidate {
                url,
                kind: "file".into(),
                content_type: None,
            };
            if start_direct_media(
                &candidate,
                &fallback_options,
                &Routing::just(Route::Aria2),
                runtime.organize,
            )
            .is_ok()
            {
                if let Ok(mut jobs) = site_jobs().lock() {
                    jobs.retain(|job| {
                        job.get("gid").and_then(Value::as_str) != Some(job_id.as_str())
                    });
                }
                return;
            }
        }
        if !fallback_candidates.is_empty()
            && start_media_candidates(fallback_candidates, fallback_options, runtime.clone())
                .is_ok()
        {
            if let Ok(mut jobs) = site_jobs().lock() {
                jobs.retain(|job| job.get("gid").and_then(Value::as_str) != Some(job_id.as_str()));
            }
            return;
        }
        let log_path = download_dir().join("downman-ytdlp.log");
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
        {
            let _ = writeln!(file, "\n=== {job_id} | -f {format} | {source_url} ===");
            for line in &error_lines {
                let _ = writeln!(file, "{line}");
            }
        }
    }
    let reason = error_lines
        .iter()
        .rev()
        .find(|line| line.contains("ERROR"))
        .or_else(|| error_lines.last())
        .cloned()
        .unwrap_or_default();
    let mut completed_path = String::new();
    update_site_job(&job_id, |job| {
        job["status"] = json!(if success { "complete" } else { "error" });
        job["downloadSpeed"] = json!("0");
        if success {
            let total = job["totalLength"].clone();
            job["completedLength"] = total;
            completed_path = job["files"][0]["path"].as_str().unwrap_or("").to_string();
        } else if !reason.is_empty() {
            let mut message: String = reason
                .trim()
                .trim_start_matches("ERROR: ")
                .chars()
                .take(200)
                .collect();
            let lowercase = message.to_lowercase();
            if lowercase.starts_with("unsupported url") || lowercase.contains("unsupported url:") {
                // Usually means the page itself has no single playable item (e.g. a feed
                // with several videos) rather than a real extractor/network failure.
                message = "Couldn't find a specific video or audio source on this page — \
                           open the post or player directly (not a feed with several items) \
                           and try again."
                    .to_string();
            } else if lowercase.contains("sign in to confirm")
                || lowercase.contains("not a bot")
                || lowercase.contains(" 403")
                || lowercase.contains("http error 403")
            {
                message.push_str(
                    "  — tip: enable “cookies from browser” in the DownMan extension options.",
                );
            }
            job["errorMessage"] = json!(message);
        }
    });
    if success && !completed_path.is_empty() {
        let name = std::path::Path::new(&completed_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("video")
            .to_string();
        (runtime.notify)(&format!("✓ Downloaded: {name}"), &completed_path);
    }
}

pub(crate) fn start_site_download(
    url: String,
    options: MediaDownloadOptions,
    runtime: MediaRuntime,
) -> Result<String, String> {
    start_site_download_with_fallbacks(url, options, Vec::new(), false, false, None, runtime)
}

pub(crate) fn start_site_download_with_fallbacks(
    url: String,
    mut options: MediaDownloadOptions,
    fallback_candidates: Vec<MediaCandidate>,
    force_ytdlp: bool,
    transport_retry_attempted: bool,
    forced_manifest: Option<MediaPayloadIssue>,
    runtime: MediaRuntime,
) -> Result<String, String> {
    let url = unwrap_media_url(&url);
    options.paused = false;
    let fallback_options = options.clone();
    let MediaDownloadOptions {
        format,
        referer,
        cookies: cookies_browser,
        subs,
        sponsorblock,
        out_dir,
        out_name,
        profile,
        ..
    } = options;
    if should_shortcut_site_to_direct(&url, force_ytdlp) {
        let candidate = MediaCandidate {
            url,
            kind: "file".into(),
            content_type: None,
        };
        let result = start_direct_media(
            &candidate,
            &fallback_options,
            &Routing::just(Route::Aria2),
            runtime.organize,
        );
        if result.is_err() && !fallback_candidates.is_empty() {
            return start_media_candidates(fallback_candidates, fallback_options, runtime);
        }
        return result;
    }
    let output_dir = out_dir
        .as_deref()
        .map(str::trim)
        .filter(|dir| !dir.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| media_policy::output_dir(&profile, &download_dir().join("Video")));
    std::fs::create_dir_all(&output_dir).ok();
    let (out_template, output_reservation) = match out_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        Some(name) => {
            let (stem, reservation) = unique_ytdlp_stem(&output_dir, name);
            (
                output_dir.join(format!("{stem}.%(ext)s")),
                Some(reservation),
            )
        }
        None if !profile.filename_template.trim().is_empty() => {
            let template = profile.filename_template.trim().replace(['/', '\\'], "_");
            let template = if template.contains("%(ext)s") {
                template
            } else {
                format!("{template}.%(ext)s")
            };
            (output_dir.join(template), None)
        }
        None => {
            let nonce = now_ms();
            (
                output_dir.join(format!(
                    "%(title).80s_[%(uploader_id).40s_%(id)s]_[%(resolution)s]_{nonce}.%(ext)s"
                )),
                None,
            )
        }
    };
    let id = format!("site-{}", now_ms());

    mark_download_added(&id);
    attach_profile_snapshot(&id, &profile);
    let job_network = dl_meta()
        .lock()
        .ok()
        .and_then(|metadata| {
            metadata
                .get(&id)
                .map(|entry| entry.network_override.clone())
        })
        .unwrap_or_default();

    site_jobs().lock().unwrap().push(json!({
        "gid": id, "status": "active",
        "addedAt": now_ms() as u64,
        "totalLength": "0", "completedLength": "0", "downloadSpeed": "0",
        "connections": "1", "dir": output_dir.display().to_string(),
        "files": [{ "path": url.clone(), "uris": [{ "uri": url.clone() }] }], "dmKind": "site",
        "dmTitle": out_name.clone().unwrap_or_default(),
        "dmElapsedSeconds": 0.0, "dmDurationSeconds": 0.0, "dmProcessingSpeed": "",
        "dmTotalEstimated": false,
        "dmFormat": format.clone(), "dmReferer": referer.clone(), "dmCookies": cookies_browser.clone(),
        "dmSubs": subs, "dmSponsorblock": sponsorblock,
        "dmOutDir": out_dir.clone(), "dmOutName": out_name.clone(),
        "dmProfileId": profile.id, "dmProfile": profile
    }));
    assign_profile_queue(&url, &profile);

    let fallback_referer = referer.clone();
    let mut command = build_site_download_command(SiteCommandSpec {
        binary: &runtime.binary,
        augmented_path: &runtime.augmented_path,
        js_runtime: runtime.js_runtime.as_deref(),
        url: &url,
        out_template: &out_template,
        out_name: out_name.as_deref(),
        format: &format,
        referer: referer.as_deref(),
        cookies_browser: cookies_browser.as_deref(),
        subs,
        sponsorblock,
        profile: &profile,
        network: &job_network,
        forced_manifest,
    });

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            if let Some(path) = output_reservation.as_deref() {
                unreserve(path);
            }
            if !fallback_candidates.is_empty()
                && let Ok(fallback_id) =
                    start_media_candidates(fallback_candidates, fallback_options, runtime.clone())
            {
                if let Ok(mut jobs) = site_jobs().lock() {
                    jobs.retain(|job| job.get("gid").and_then(Value::as_str) != Some(id.as_str()));
                }
                return Ok(fallback_id);
            }
            update_site_job(&id, |job| {
                job["status"] = json!("error");
                job["errorMessage"] = json!(format!("yt-dlp failed to start: {error}"));
            });
            return Err(format!("yt-dlp: {error}"));
        }
    };
    if let Ok(mut processes) = site_processes().lock() {
        processes.insert(id.clone(), child.id());
    }
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let worker_id = id.clone();
    let worker_url = url.clone();
    let worker_format = format.clone();
    let (error_buffer, stderr_reader) = spawn_site_stderr_reader(stderr, id.clone());
    std::thread::spawn(move || {
        finalize_site_download(
            child,
            stdout,
            stderr_reader,
            error_buffer,
            SiteFinalizationContext {
                job_id: worker_id,
                source_url: worker_url,
                format: worker_format,
                referer: fallback_referer,
                output_reservation,
                fallback_options,
                fallback_candidates,
                force_ytdlp,
                transport_retry_attempted,
                forced_manifest,
                runtime,
            },
        );
    });
    Ok(id)
}
