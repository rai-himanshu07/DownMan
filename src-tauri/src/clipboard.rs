use crate::{
    media_routing::unwrap_media_url,
    routing::{is_direct_file_url, is_torrent_like},
};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

static ENABLED: AtomicBool = AtomicBool::new(false);

#[tauri::command]
pub(crate) fn set_clipboard_watch(enable: bool) {
    ENABLED.store(enable, Ordering::Relaxed);
}

pub(crate) fn start_clipboard_watch(offer_download: fn(String)) {
    std::thread::spawn(move || {
        let mut clipboard: Option<arboard::Clipboard> = None;
        let mut last = String::new();
        loop {
            std::thread::sleep(Duration::from_millis(1500));
            if !ENABLED.load(Ordering::Relaxed) {
                continue;
            }
            if clipboard.is_none() {
                clipboard = arboard::Clipboard::new().ok();
            }
            let Some(clipboard) = clipboard.as_mut() else {
                continue;
            };
            let text = match clipboard.get_text() {
                Ok(text) => text.trim().to_string(),
                Err(_) => continue,
            };
            if text.is_empty() || text == last {
                continue;
            }
            last.clone_from(&text);
            if text.len() > 2000 {
                continue;
            }
            let first = text.split_whitespace().next().unwrap_or("");
            if !(first.starts_with("http://")
                || first.starts_with("https://")
                || first.starts_with("magnet:?"))
            {
                continue;
            }
            let url = unwrap_media_url(first);
            if url.starts_with("magnet:") || is_torrent_like(&url) || is_direct_file_url(&url) {
                offer_download(url);
            }
        }
    });
}
