use crate::{
    aria2::ARIA2,
    download_categories::category_of,
    download_files::no_organize,
    download_meta::mark_download_added,
    file_naming::unique_out,
    settings::download_dir,
    site_jobs::site_jobs,
    task_utils::task_name,
    url_utils::{percent_decode, url_filename},
};
use once_cell::sync::OnceCell;
use rand::RngExt;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};

static REMOTE_ENABLED: AtomicBool = AtomicBool::new(false);
static REMOTE_STARTED: AtomicBool = AtomicBool::new(false);
static REMOTE_TOKEN: OnceCell<String> = OnceCell::new();

#[derive(Clone, Copy)]
pub(crate) struct RemoteActions {
    pause: fn(String),
    resume: fn(String),
    pause_all: fn(),
    resume_all: fn(),
    organize_enabled: fn() -> bool,
}

impl RemoteActions {
    pub(crate) fn new(
        pause: fn(String),
        resume: fn(String),
        pause_all: fn(),
        resume_all: fn(),
        organize_enabled: fn() -> bool,
    ) -> Self {
        Self {
            pause,
            resume,
            pause_all,
            resume_all,
            organize_enabled,
        }
    }
}

fn remote_token() -> &'static str {
    REMOTE_TOKEN.get_or_init(|| {
        let mut rng = rand::rng();
        (0..32)
            .map(|_| {
                b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"
                    [rng.random_range(0..62)] as char
            })
            .collect()
    })
}

fn local_ip() -> String {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .ok()
        .and_then(|socket| {
            socket.connect("8.8.8.8:80").ok()?;
            socket.local_addr().ok()
        })
        .map(|address| address.ip().to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

pub(crate) fn remote_info() -> Value {
    json!({
        "enabled": REMOTE_ENABLED.load(Ordering::Relaxed),
        "token": remote_token(),
        "url": format!("http://{}:6803/?t={}", local_ip(), remote_token())
    })
}

pub(crate) fn remote_list_json() -> Value {
    let client = match ARIA2.get() {
        Some(client) => client,
        None => return json!({ "downloads": [] }),
    };
    let mut items = Vec::new();
    let fetches = [
        tauri::async_runtime::block_on(client.tell_active()),
        tauri::async_runtime::block_on(client.tell_waiting()),
        tauri::async_runtime::block_on(client.tell_stopped()),
    ];
    for fetch in fetches {
        if let Ok(tasks) = fetch
            && let Some(tasks) = tasks.as_array()
        {
            for task in tasks {
                items.push(json!({
                    "gid": task.get("gid").and_then(Value::as_str).unwrap_or(""),
                    "name": task_name(task),
                    "status": task.get("status").and_then(Value::as_str).unwrap_or(""),
                    "total": task.get("totalLength").and_then(Value::as_str).unwrap_or("0"),
                    "done": task.get("completedLength").and_then(Value::as_str).unwrap_or("0"),
                    "speed": task.get("downloadSpeed").and_then(Value::as_str).unwrap_or("0")
                }));
            }
        }
    }
    if let Ok(jobs) = site_jobs().lock() {
        for task in jobs.iter() {
            items.push(json!({
                "gid": task.get("gid").and_then(Value::as_str).unwrap_or(""),
                "name": task_name(task),
                "status": task.get("status").and_then(Value::as_str).unwrap_or(""),
                "total": task.get("totalLength").and_then(Value::as_str).unwrap_or("0"),
                "done": task.get("completedLength").and_then(Value::as_str).unwrap_or("0"),
                "speed": task.get("downloadSpeed").and_then(Value::as_str).unwrap_or("0")
            }));
        }
    }
    json!({ "downloads": items })
}

fn request_parameter(url: &str, key: &str) -> Option<String> {
    let query = url.split('?').nth(1)?;
    for pair in query.split('&') {
        let mut parts = pair.splitn(2, '=');
        if parts.next() == Some(key) {
            return Some(percent_decode(parts.next().unwrap_or("")));
        }
    }
    None
}

fn start_remote_server(html: &'static str, actions: RemoteActions) {
    std::thread::spawn(move || {
        let server = match tiny_http::Server::http("0.0.0.0:6803") {
            Ok(server) => server,
            Err(_) => return,
        };
        for request in server.incoming_requests() {
            let url = request.url().to_string();
            let path = url.split('?').next().unwrap_or("/").to_string();
            let authenticated = REMOTE_ENABLED.load(Ordering::Relaxed)
                && request_parameter(&url, "t").as_deref() == Some(remote_token());
            if !authenticated {
                let _ = request
                    .respond(tiny_http::Response::from_string("Forbidden").with_status_code(403));
                continue;
            }
            let html_content_type = tiny_http::Header::from_bytes(
                &b"Content-Type"[..],
                &b"text/html; charset=utf-8"[..],
            )
            .unwrap();
            let json_content_type =
                tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..])
                    .unwrap();
            match path.as_str() {
                "/" => {
                    let _ = request.respond(
                        tiny_http::Response::from_string(html).with_header(html_content_type),
                    );
                }
                "/list" => {
                    let _ = request.respond(
                        tiny_http::Response::from_string(remote_list_json().to_string())
                            .with_header(json_content_type),
                    );
                }
                "/pause" => {
                    if let Some(gid) = request_parameter(&url, "gid") {
                        (actions.pause)(gid);
                    }
                    let _ = request.respond(
                        tiny_http::Response::from_string("{}").with_header(json_content_type),
                    );
                }
                "/resume" => {
                    if let Some(gid) = request_parameter(&url, "gid") {
                        (actions.resume)(gid);
                    }
                    let _ = request.respond(
                        tiny_http::Response::from_string("{}").with_header(json_content_type),
                    );
                }
                "/pauseall" => {
                    (actions.pause_all)();
                    let _ = request.respond(
                        tiny_http::Response::from_string("{}").with_header(json_content_type),
                    );
                }
                "/resumeall" => {
                    (actions.resume_all)();
                    let _ = request.respond(
                        tiny_http::Response::from_string("{}").with_header(json_content_type),
                    );
                }
                "/add" => {
                    if let (Some(client), Some(uri)) = (ARIA2.get(), request_parameter(&url, "uri"))
                        && (uri.starts_with("http") || uri.starts_with("magnet:"))
                    {
                        let filename = url_filename(&uri);
                        let destination_dir = if (actions.organize_enabled)() {
                            category_of(&filename).1
                        } else {
                            download_dir()
                        };
                        let output_name = unique_out(&destination_dir, &filename);
                        let options = json!({
                            "dir": destination_dir.display().to_string(),
                            "out": output_name
                        });
                        if let Ok(gid) =
                            tauri::async_runtime::block_on(client.add_uri(vec![uri], options))
                        {
                            mark_download_added(&gid);
                            if let Ok(mut explicit_destinations) = no_organize().lock() {
                                explicit_destinations.insert(gid);
                            }
                        }
                    }
                    let _ = request.respond(
                        tiny_http::Response::from_string("{}").with_header(json_content_type),
                    );
                }
                _ => {
                    let _ = request.respond(
                        tiny_http::Response::from_string("Not found").with_status_code(404),
                    );
                }
            }
        }
    });
}

pub(crate) fn set_remote(enable: bool, html: &'static str, actions: RemoteActions) -> Value {
    REMOTE_ENABLED.store(enable, Ordering::Relaxed);
    if enable && !REMOTE_STARTED.swap(true, Ordering::Relaxed) {
        start_remote_server(html, actions);
    }
    remote_info()
}
