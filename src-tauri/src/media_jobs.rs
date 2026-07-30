use crate::{
    aria2::ARIA2,
    download_categories::category_of,
    download_files::no_organize,
    download_meta::{
        DirectMediaRetryContext, attach_direct_media_retry_context, attach_profile_snapshot,
        mark_download_added,
    },
    download_queues::assign_profile_queue,
    file_naming::unique_out,
    media_policy,
    media_progress::{
        FfmpegProgressRecord, MediaPayloadIssue, YtdlpProgressState, accumulate_ytdlp_progress,
        consume_ffmpeg_progress_line, downloaded_media_payload_issue, progress_number,
    },
    media_routing::{MediaCandidate, MediaDownloadOptions, decide_media_route},
    profiles::DownloadProfile,
    routing::{Route, Routing},
    scheduler,
    settings::download_dir,
    site_jobs::update_site_job,
    url_utils::filename_with_ext,
};
use serde_json::json;
use std::{
    io::{BufRead, BufReader},
    os::unix::process::CommandExt,
    process::{ChildStderr, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex},
    time::Instant,
};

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

pub(crate) type SiteStarter = fn(
    String,
    MediaDownloadOptions,
    Vec<MediaCandidate>,
    bool,
    bool,
    Option<MediaPayloadIssue>,
) -> Result<String, String>;

pub(crate) fn start_media_candidates(
    candidates: Vec<MediaCandidate>,
    options: MediaDownloadOptions,
    organize: bool,
    site_starter: SiteStarter,
) -> Result<String, String> {
    let mut errors = Vec::new();
    for (index, candidate) in candidates.iter().enumerate() {
        let routing = decide_media_route(candidate, &options);
        if routing.route == Route::Ytdlp {
            return site_starter(
                candidate.url.clone(),
                options.clone(),
                candidates[index + 1..].to_vec(),
                true,
                false,
                None,
            );
        }
        match start_direct_media(candidate, &options, &routing, organize) {
            Ok(gid) => return Ok(gid),
            Err(error) => errors.push(error),
        }
    }
    Err(errors
        .pop()
        .unwrap_or_else(|| "no viable media candidate".into()))
}
