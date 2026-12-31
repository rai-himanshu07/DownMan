use crate::settings::state_dir;
use once_cell::sync::OnceCell;
use rand::RngExt;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_BRIDGE_BODY_BYTES: u64 = 1024 * 1024;
const MAX_BRIDGE_WORKERS: usize = 32;
const BRIDGE_PROTOCOL_VERSION: u32 = 4;
const BRIDGE_PAIRING_WINDOW_MS: u64 = 60_000;

static BRIDGE_WORKERS: AtomicUsize = AtomicUsize::new(0);
static LAST_BRIDGE_PING: AtomicU64 = AtomicU64::new(0);
static BRIDGE_PAIRING_UNTIL: AtomicU64 = AtomicU64::new(0);
static BRIDGE_TOKEN: OnceCell<Mutex<String>> = OnceCell::new();
static BRIDGE_LISTENING: AtomicBool = AtomicBool::new(false);
/// Browser that used the current pairing window; empty until one does.
static PAIRED_BROWSER: Mutex<&str> = Mutex::new("");

fn set_paired_browser(name: &'static str) {
    if let Ok(mut paired) = PAIRED_BROWSER.lock() {
        *paired = name;
    }
}

/// A display name for the browser that paired. Informational only: any local
/// client can send these headers.
fn browser_name(origin: &str, user_agent: &str) -> &'static str {
    if origin.starts_with("moz-extension://") || user_agent.contains("Firefox/") {
        "Firefox"
    } else if user_agent.contains("Edg/") {
        "Edge"
    } else if user_agent.contains("OPR/") {
        "Opera"
    } else if origin.starts_with("chrome-extension://") {
        "Chrome or Chromium"
    } else {
        "A browser"
    }
}

fn request_header<'a>(request: &'a tiny_http::Request, name: &'static str) -> &'a str {
    request
        .headers()
        .iter()
        .find(|header| header.field.equiv(name))
        .map(|header| header.value.as_str())
        .unwrap_or("")
}

pub(crate) struct BridgeReply {
    body: String,
    status: u16,
    json_content_type: bool,
}

impl BridgeReply {
    pub(crate) fn json(value: Value) -> Self {
        Self {
            body: value.to_string(),
            status: 200,
            json_content_type: true,
        }
    }

    pub(crate) fn json_text(body: String) -> Self {
        Self {
            body,
            status: 200,
            json_content_type: true,
        }
    }

    pub(crate) fn plain(body: &'static str) -> Self {
        Self {
            body: body.into(),
            status: 200,
            json_content_type: false,
        }
    }

    pub(crate) fn with_status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }
}

type GetHandler = fn(&str) -> Option<BridgeReply>;
type PostHandler = fn(&str, Value) -> BridgeReply;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn bridge_token_file() -> std::path::PathBuf {
    state_dir().join(".downman-bridge-token")
}

fn generate_bridge_token() -> String {
    let mut rng = rand::rng();
    (0..48)
        .map(|_| {
            b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"
                [rng.random_range(0..62)] as char
        })
        .collect()
}

fn write_private_token(path: &std::path::Path, token: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("could not create bridge token folder: {error}"))?;
    }
    let temporary = path.with_extension(format!("token-{}.tmp", std::process::id()));
    let _ = std::fs::remove_file(&temporary);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)
        .map_err(|error| format!("could not create bridge token: {error}"))?;
    file.write_all(token.as_bytes())
        .and_then(|_| file.write_all(b"\n"))
        .and_then(|_| file.sync_all())
        .map_err(|error| format!("could not save bridge token: {error}"))?;
    std::fs::rename(&temporary, path)
        .map_err(|error| format!("could not finalize bridge token: {error}"))
}

pub(crate) fn load_or_create_bridge_token(path: &std::path::Path) -> Result<String, String> {
    if let Ok(token) = std::fs::read_to_string(path) {
        let token = token.trim();
        if token.len() >= 32 && token.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return Ok(token.to_string());
        }
    }
    let token = generate_bridge_token();
    write_private_token(path, &token)?;
    Ok(token)
}

pub(crate) fn initialize_bridge_token() -> Result<(), String> {
    let token = load_or_create_bridge_token(&bridge_token_file())?;
    let cache = BRIDGE_TOKEN.get_or_init(|| Mutex::new(String::new()));
    let mut cached = cache
        .lock()
        .map_err(|_| "bridge token cache is unavailable".to_string())?;
    *cached = token;
    Ok(())
}

fn bridge_token() -> String {
    BRIDGE_TOKEN
        .get_or_init(|| Mutex::new(String::new()))
        .lock()
        .map(|token| token.clone())
        .unwrap_or_default()
}

pub(crate) fn token_matches(candidate: &str, expected: &str) -> bool {
    if candidate.len() != expected.len() {
        return false;
    }
    candidate
        .bytes()
        .zip(expected.bytes())
        .fold(0u8, |difference, (left, right)| difference | (left ^ right))
        == 0
}

pub(crate) fn pairing_is_open(now: u64, until: u64) -> bool {
    until > 0 && now <= until
}

struct BridgeWorkerGuard;

impl Drop for BridgeWorkerGuard {
    fn drop(&mut self) {
        BRIDGE_WORKERS.fetch_sub(1, Ordering::Relaxed);
    }
}

fn read_bridge_body(reader: &mut dyn Read) -> std::io::Result<Option<String>> {
    let mut body = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            return String::from_utf8(body)
                .map(Some)
                .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error));
        }
        if body.len() + read > MAX_BRIDGE_BODY_BYTES as usize {
            return Ok(None);
        }
        body.extend_from_slice(&chunk[..read]);
    }
}

fn bridge_request_token(request: &tiny_http::Request) -> &str {
    request
        .headers()
        .iter()
        .find(|header| header.field.equiv("X-DownMan-Token"))
        .map(|header| header.value.as_str())
        .unwrap_or("")
}

fn bridge_request_authorized(request: &tiny_http::Request) -> bool {
    let expected = bridge_token();
    !expected.is_empty() && token_matches(bridge_request_token(request), &expected)
}

fn known_bridge_post(path: &str) -> bool {
    matches!(
        path,
        "/rules"
            | "/grab"
            | "/formats"
            | "/action"
            | "/add"
            | "/takeover"
            | "/takeover/status"
            | "/takeover/cancel"
            | "/takeover/event"
            | "/launch-args"
    )
}

fn respond_bridge(request: tiny_http::Request, reply: BridgeReply) {
    let cors =
        tiny_http::Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).unwrap();
    let mut response = tiny_http::Response::from_string(reply.body)
        .with_status_code(reply.status)
        .with_header(cors);
    if reply.json_content_type {
        let content_type =
            tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]).unwrap();
        response = response.with_header(content_type);
    }
    let _ = request.respond(response);
}

fn handle_bridge_request(
    mut request: tiny_http::Request,
    get_handler: GetHandler,
    post_handler: PostHandler,
) {
    let from_web = request
        .headers()
        .iter()
        .find(|header| header.field.equiv("Origin"))
        .map(|header| {
            let origin = header.value.as_str().to_lowercase();
            origin.starts_with("http://") || origin.starts_with("https://") || origin == "null"
        })
        .unwrap_or(false);
    if from_web {
        let _ = request.respond(
            tiny_http::Response::from_string("{\"ok\":false,\"error\":\"forbidden\"}")
                .with_status_code(403),
        );
        return;
    }
    let cors =
        tiny_http::Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).unwrap();
    let allowed_headers = tiny_http::Header::from_bytes(
        &b"Access-Control-Allow-Headers"[..],
        &b"Content-Type, X-DownMan-Token"[..],
    )
    .unwrap();
    if request.method() == &tiny_http::Method::Options {
        let _ = request.respond(
            tiny_http::Response::empty(204)
                .with_header(cors)
                .with_header(allowed_headers),
        );
        return;
    }
    let path = request.url().to_string();
    if path == "/pair" && request.method() == &tiny_http::Method::Post {
        let now = now_ms();
        let until = BRIDGE_PAIRING_UNTIL.swap(0, Ordering::AcqRel);
        if !pairing_is_open(now, until) {
            let _ = request.respond(
                tiny_http::Response::from_string(
                    json!({
                        "ok": false,
                        "error": "open pairing from DownMan Settings first",
                        "protocolVersion": BRIDGE_PROTOCOL_VERSION
                    })
                    .to_string(),
                )
                .with_status_code(403)
                .with_header(cors),
            );
            return;
        }
        LAST_BRIDGE_PING.store(now, Ordering::Relaxed);
        set_paired_browser(browser_name(
            request_header(&request, "Origin"),
            request_header(&request, "User-Agent"),
        ));
        let _ = request.respond(
            tiny_http::Response::from_string(
                json!({
                    "ok": true,
                    "token": bridge_token(),
                    "protocolVersion": BRIDGE_PROTOCOL_VERSION
                })
                .to_string(),
            )
            .with_header(cors),
        );
        return;
    }
    if !bridge_request_authorized(&request) {
        let _ = request.respond(
            tiny_http::Response::from_string(
                json!({
                    "ok": false,
                    "error": "browser extension is not paired",
                    "code": "unauthorized",
                    "protocolVersion": BRIDGE_PROTOCOL_VERSION
                })
                .to_string(),
            )
            .with_status_code(401)
            .with_header(cors),
        );
        return;
    }
    LAST_BRIDGE_PING.store(now_ms(), Ordering::Relaxed);
    if request.method() == &tiny_http::Method::Get
        && let Some(reply) = get_handler(&path)
    {
        respond_bridge(request, reply);
        return;
    }
    let known_post = request.method() == &tiny_http::Method::Post && known_bridge_post(&path);
    if !known_post {
        let _ = request.respond(
            tiny_http::Response::from_string("{\"ok\":false,\"error\":\"not found\"}")
                .with_status_code(404)
                .with_header(cors),
        );
        return;
    }
    let body = match read_bridge_body(request.as_reader()) {
        Ok(Some(body)) => body,
        Ok(None) => {
            let _ = request.respond(
                tiny_http::Response::from_string("{\"ok\":false,\"error\":\"request too large\"}")
                    .with_status_code(413)
                    .with_header(cors),
            );
            return;
        }
        Err(_) => {
            let _ = request.respond(
                tiny_http::Response::from_string(
                    "{\"ok\":false,\"error\":\"invalid request body\"}",
                )
                .with_status_code(400)
                .with_header(cors),
            );
            return;
        }
    };
    if body.len() as u64 > MAX_BRIDGE_BODY_BYTES {
        let _ = request.respond(
            tiny_http::Response::from_string("{\"ok\":false,\"error\":\"request too large\"}")
                .with_status_code(413)
                .with_header(cors),
        );
        return;
    }
    let value: Value = serde_json::from_str(&body).unwrap_or(json!({}));
    respond_bridge(request, post_handler(&path, value));
}

pub(crate) fn start_bridge(get_handler: GetHandler, post_handler: PostHandler) {
    std::thread::spawn(move || {
        let server = match tiny_http::Server::http("127.0.0.1:6802") {
            Ok(server) => server,
            Err(error) => {
                eprintln!("DownMan browser bridge: port 6802 is unavailable: {error}");
                return;
            }
        };
        BRIDGE_LISTENING.store(true, Ordering::Release);
        for request in server.incoming_requests() {
            if BRIDGE_WORKERS.fetch_add(1, Ordering::Relaxed) >= MAX_BRIDGE_WORKERS {
                BRIDGE_WORKERS.fetch_sub(1, Ordering::Relaxed);
                let _ = request.respond(
                    tiny_http::Response::from_string("{\"ok\":false,\"error\":\"bridge busy\"}")
                        .with_status_code(503),
                );
                continue;
            }
            std::thread::spawn(move || {
                let _guard = BridgeWorkerGuard;
                handle_bridge_request(request, get_handler, post_handler);
            });
        }
    });
}

#[tauri::command]
pub(crate) fn bridge_info() -> Value {
    let now = now_ms();
    let pairing_until = BRIDGE_PAIRING_UNTIL.load(Ordering::Relaxed);
    json!({
        "port": 6802,
        "url": "http://127.0.0.1:6802",
        "running": BRIDGE_LISTENING.load(Ordering::Acquire),
        "authRequired": true,
        "protocolVersion": BRIDGE_PROTOCOL_VERSION,
        "pairingUntilMs": if pairing_is_open(now, pairing_until) { pairing_until } else { 0 },
        "extensionFolder": "extensions",
        "lastPingMs": LAST_BRIDGE_PING.load(Ordering::Relaxed),
        "pairedBrowser": PAIRED_BROWSER.lock().map(|name| *name).unwrap_or(""),
    })
}

#[tauri::command]
pub(crate) fn bridge_pairing_begin() -> Value {
    let until = now_ms() + BRIDGE_PAIRING_WINDOW_MS;
    set_paired_browser("");
    BRIDGE_PAIRING_UNTIL.store(until, Ordering::Release);
    json!({
        "pairingUntilMs": until,
        "protocolVersion": BRIDGE_PROTOCOL_VERSION
    })
}

#[tauri::command]
pub(crate) fn bridge_pairing_cancel() {
    BRIDGE_PAIRING_UNTIL.store(0, Ordering::Release);
}

#[tauri::command]
pub(crate) fn bridge_token_rotate() -> Result<Value, String> {
    let token = generate_bridge_token();
    write_private_token(&bridge_token_file(), &token)?;
    let mut cached = BRIDGE_TOKEN
        .get_or_init(|| Mutex::new(String::new()))
        .lock()
        .map_err(|_| "bridge token cache is unavailable".to_string())?;
    *cached = token;
    BRIDGE_PAIRING_UNTIL.store(0, Ordering::Release);
    LAST_BRIDGE_PING.store(0, Ordering::Relaxed);
    set_paired_browser("");
    Ok(json!({ "rotated": true }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;

    fn pair_request(origin: &str, user_agent: &str) -> String {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let address = server.server_addr().to_ip().unwrap();
        let mut client = TcpStream::connect(address).unwrap();
        write!(
            client,
            "POST /pair HTTP/1.1\r\nHost: {address}\r\nOrigin: {origin}\r\nUser-Agent: {user_agent}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        handle_bridge_request(
            server.recv().unwrap(),
            |_| None,
            |_, _| BridgeReply::plain(""),
        );
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        response
    }

    #[test]
    fn one_pairing_window_admits_one_browser_and_reports_it() {
        bridge_pairing_begin();
        assert_eq!(bridge_info()["pairedBrowser"], "");

        let rejected = pair_request("https://example.com", "Firefox/140.0");
        assert!(rejected.starts_with("HTTP/1.1 403"), "{rejected}");

        let first = pair_request("moz-extension://abc", "Mozilla/5.0 Firefox/140.0");
        assert!(first.starts_with("HTTP/1.1 200"), "{first}");
        assert_eq!(bridge_info()["pairedBrowser"], "Firefox");
        assert_eq!(bridge_info()["pairingUntilMs"], 0);

        let second = pair_request("chrome-extension://abc", "Mozilla/5.0 Chrome/140.0");
        assert!(second.starts_with("HTTP/1.1 403"), "{second}");
        assert_eq!(bridge_info()["pairedBrowser"], "Firefox");

        bridge_pairing_begin();
        assert_eq!(bridge_info()["pairedBrowser"], "");
        let again = pair_request("chrome-extension://abc", "Mozilla/5.0 Chrome/140.0");
        assert!(again.starts_with("HTTP/1.1 200"), "{again}");
        assert_eq!(bridge_info()["pairedBrowser"], "Chrome or Chromium");
    }
}
