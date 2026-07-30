use crate::{
    aria2::{ARIA2, Aria2},
    site_jobs::site_jobs,
    system::find_binary,
};
use once_cell::sync::OnceCell;
use serde_json::Value;
use std::{
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

static POWER_BLOCK: AtomicBool = AtomicBool::new(true);
static INHIBITOR: OnceCell<Mutex<Option<Child>>> = OnceCell::new();
static GLOBAL_STAT: OnceCell<Mutex<Option<(Instant, Value)>>> = OnceCell::new();

fn inhibitor() -> &'static Mutex<Option<Child>> {
    INHIBITOR.get_or_init(|| Mutex::new(None))
}

pub(crate) fn set_power_block(enable: bool) {
    POWER_BLOCK.store(enable, Ordering::Relaxed);
}

pub(crate) fn monitor_global_stat(client: &Aria2) -> Option<Value> {
    let cache = GLOBAL_STAT.get_or_init(|| Mutex::new(None));
    let mut cached = cache.lock().ok()?;
    if let Some((sampled_at, value)) = cached.as_ref()
        && sampled_at.elapsed() < Duration::from_millis(1500)
    {
        return Some(value.clone());
    }
    let value = tauri::async_runtime::block_on(client.global_stat()).ok()?;
    *cached = Some((Instant::now(), value.clone()));
    Some(value)
}

#[cfg(not(target_os = "linux"))]
fn fmt_speed(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub(crate) fn start_telemetry(_set_tooltip: fn(&str)) {
    std::thread::spawn(move || {
        #[cfg(not(target_os = "linux"))]
        let mut last_tip = String::new();
        let mut last_dock = (false, -1i64);
        let has_gdbus = find_binary("gdbus").is_some();
        let has_inhibit = find_binary("systemd-inhibit").is_some();
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let Some(client) = ARIA2.get() else {
                continue;
            };
            let Some(stat) = monitor_global_stat(client) else {
                continue;
            };
            let number = |key: &str| {
                stat.get(key)
                    .and_then(Value::as_str)
                    .and_then(|value| value.parse::<u64>().ok())
                    .unwrap_or(0)
            };
            #[cfg(not(target_os = "linux"))]
            let speed = number("downloadSpeed");
            let site_active = site_jobs()
                .lock()
                .map(|jobs| {
                    jobs.iter()
                        .filter(|job| job.get("status").and_then(Value::as_str) == Some("active"))
                        .count() as u64
                })
                .unwrap_or(0);
            let busy = number("numActive") + site_active;

            #[cfg(not(target_os = "linux"))]
            {
                let tooltip = if busy > 0 {
                    format!("DownMan — ↓ {}/s · {} active", fmt_speed(speed), busy)
                } else {
                    "DownMan — idle".to_string()
                };
                if tooltip != last_tip {
                    _set_tooltip(&tooltip);
                    last_tip = tooltip;
                }
            }

            if has_gdbus {
                let mut done = 0u64;
                let mut total = 0u64;
                if let Ok(active) = tauri::async_runtime::block_on(client.tell_active())
                    && let Some(tasks) = active.as_array()
                {
                    for task in tasks {
                        let task_number = |key: &str| {
                            task.get(key)
                                .and_then(Value::as_str)
                                .and_then(|value| value.parse::<u64>().ok())
                                .unwrap_or(0)
                        };
                        let task_total = task_number("totalLength");
                        if task_total > 0 {
                            total += task_total;
                            done += task_number("completedLength");
                        }
                    }
                }
                let visible = busy > 0 && total > 0;
                let percent = if total > 0 {
                    ((done as f64 / total as f64) * 100.0) as i64
                } else {
                    -1
                };
                if (visible, percent) != last_dock {
                    last_dock = (visible, percent);
                    let fraction = (percent.max(0) as f64) / 100.0;
                    let properties = format!(
                        "{{'progress': <{fraction:.4}>, 'progress-visible': <{visible}>, 'count': <int64 {busy}>, 'count-visible': <{}>}}",
                        busy > 0
                    );
                    let _ = Command::new("gdbus")
                        .args([
                            "emit",
                            "--session",
                            "--object-path",
                            "/app/downman/LauncherEntry",
                            "--signal",
                            "com.canonical.Unity.LauncherEntry.Update",
                            "application://downman.desktop",
                            &properties,
                        ])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
            }

            let mut guard = inhibitor()
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if has_inhibit && POWER_BLOCK.load(Ordering::Relaxed) && busy > 0 {
                if guard.is_none() {
                    let mut command = Command::new("systemd-inhibit");
                    command
                        .args([
                            "--what=sleep:idle",
                            "--who=DownMan",
                            "--why=Downloads in progress",
                            "--mode=block",
                            "sleep",
                            "infinity",
                        ])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null());
                    command.process_group(0);
                    *guard = command.spawn().ok();
                }
            } else if let Some(child) = guard.take() {
                stop_process_group(child);
            }
        }
    });
}

pub(crate) fn restore_paused() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(3));
        let client = match ARIA2.get() {
            Some(client) => client,
            None => return,
        };
        let waiting = match tauri::async_runtime::block_on(client.tell_waiting()) {
            Ok(waiting) => waiting,
            Err(_) => return,
        };
        let paused: Vec<String> = waiting
            .as_array()
            .map(|tasks| {
                tasks
                    .iter()
                    .filter(|task| task.get("status").and_then(Value::as_str) == Some("paused"))
                    .filter_map(|task| task.get("gid").and_then(Value::as_str).map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        if paused.is_empty() {
            return;
        }
        for gid in &paused {
            let _ = tauri::async_runtime::block_on(client.unpause(gid));
        }
        std::thread::sleep(Duration::from_millis(900));
        for gid in &paused {
            let _ = tauri::async_runtime::block_on(client.pause(gid));
        }
    });
}

pub(crate) fn release_inhibitor() {
    if let Ok(mut guard) = inhibitor().lock()
        && let Some(child) = guard.take()
    {
        stop_process_group(child);
    }
}

fn stop_process_group(mut child: Child) {
    let pid = child.id();
    let _ = Command::new("kill")
        .args(["-TERM", "--", &format!("-{pid}")])
        .status();
    for _ in 0..20 {
        if child.try_wait().ok().flatten().is_some() {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .status();
    let _ = child.wait();
}
