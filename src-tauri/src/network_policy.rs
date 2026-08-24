use crate::aria2::ARIA2;
use std::{
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

static METERED_PAUSE: AtomicBool = AtomicBool::new(true);
static PAUSED_BY_METER: AtomicBool = AtomicBool::new(false);

#[tauri::command]
pub(crate) fn set_metered_pause(enable: bool) {
    METERED_PAUSE.store(enable, Ordering::Relaxed);
}

pub(crate) fn metered_now() -> Option<bool> {
    // busctl can't complete its D-Bus handshake under strict snap confinement (denied
    // at the socket-bind step even with network-manager-observe connected) — skip the
    // spawn there instead of failing, and spamming the AppArmor log, every 15s.
    if std::env::var_os("SNAP").is_some() {
        return None;
    }
    let output = Command::new("busctl")
        .args([
            "get-property",
            "org.freedesktop.NetworkManager",
            "/org/freedesktop/NetworkManager",
            "org.freedesktop.NetworkManager",
            "Metered",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let output = String::from_utf8_lossy(&output.stdout);
    let value = output.trim().rsplit(' ').next()?.parse::<u32>().ok()?;
    Some(value == 1 || value == 3)
}

pub(crate) fn start_metered_watch(notify: fn(&str, &str)) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(15));
            if !METERED_PAUSE.load(Ordering::Relaxed) {
                if PAUSED_BY_METER.swap(false, Ordering::Relaxed)
                    && let Some(client) = ARIA2.get()
                {
                    let _ = tauri::async_runtime::block_on(client.unpause_all());
                }
                continue;
            }
            let Some(metered) = metered_now() else {
                continue;
            };
            let was_paused = PAUSED_BY_METER.load(Ordering::Relaxed);
            if metered && !was_paused {
                if let Some(client) = ARIA2.get() {
                    let active = tauri::async_runtime::block_on(client.global_stat())
                        .ok()
                        .and_then(|stat| {
                            stat.get("numActive")
                                .and_then(|value| value.as_str())
                                .and_then(|value| value.parse::<u64>().ok())
                        })
                        .unwrap_or(0);
                    if active > 0 {
                        let _ = tauri::async_runtime::block_on(client.pause_all());
                        PAUSED_BY_METER.store(true, Ordering::Relaxed);
                        notify(
                            "⏸ Paused — metered connection",
                            "Downloads resume automatically off the metered network.",
                        );
                    }
                }
            } else if !metered && was_paused {
                if let Some(client) = ARIA2.get() {
                    let _ = tauri::async_runtime::block_on(client.unpause_all());
                }
                PAUSED_BY_METER.store(false, Ordering::Relaxed);
                notify("▶ Resumed", "Connection is no longer metered.");
            }
        }
    });
}
