use crate::{
    aria2::ARIA2,
    download_meta::{DlMeta, dl_meta, save_dl_meta},
    download_queues::{default_queues, qhadactive, qmember, queue_ids, queues},
    scheduler,
    settings::state_dir,
    site_jobs::{site_jobs, update_site_job},
    task_utils::url_of_task,
};
use once_cell::sync::OnceCell;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
};

static SCHEDULER_PAUSED: OnceCell<Mutex<HashSet<String>>> = OnceCell::new();
static GLOBAL_SCHEDULE_CACHE: OnceCell<Mutex<scheduler::GlobalSchedule>> = OnceCell::new();

#[derive(Clone, Copy)]
pub(crate) struct QueueRuntime {
    signal_site_process: fn(&str, &str) -> Result<(), String>,
    run_on_done: fn(&str),
}

impl QueueRuntime {
    pub(crate) fn new(
        signal_site_process: fn(&str, &str) -> Result<(), String>,
        run_on_done: fn(&str),
    ) -> Self {
        Self {
            signal_site_process,
            run_on_done,
        }
    }
}

pub(crate) fn scheduler_paused() -> &'static Mutex<HashSet<String>> {
    SCHEDULER_PAUSED.get_or_init(|| Mutex::new(HashSet::new()))
}

fn global_schedule_cache() -> &'static Mutex<scheduler::GlobalSchedule> {
    GLOBAL_SCHEDULE_CACHE.get_or_init(|| Mutex::new(scheduler::GlobalSchedule::default()))
}

pub(crate) fn initialize_global_schedule() -> Result<(), String> {
    let schedule = scheduler::load_global(&state_dir())?;
    let mut cached = global_schedule_cache()
        .lock()
        .map_err(|_| "global schedule cache is unavailable".to_string())?;
    *cached = schedule;
    Ok(())
}

pub(crate) fn set_scheduler_pause_owner(gid: &str, owned: bool) {
    let changed = scheduler_paused()
        .lock()
        .map(|mut paused| {
            if owned {
                paused.insert(gid.to_string())
            } else {
                paused.remove(gid)
            }
        })
        .unwrap_or(false);
    if let Ok(mut metadata) = dl_meta().lock() {
        let entry = metadata.entry(gid.to_string()).or_default();
        if entry.scheduler_paused != owned {
            entry.scheduler_paused = owned;
            drop(metadata);
            save_dl_meta();
            return;
        }
    }
    if changed {
        save_dl_meta();
    }
}

#[tauri::command]
pub(crate) fn scheduler_get() -> Result<scheduler::GlobalSchedule, String> {
    global_schedule_cache()
        .lock()
        .map(|schedule| schedule.clone())
        .map_err(|_| "global schedule cache is unavailable".to_string())
}

#[tauri::command]
pub(crate) fn scheduler_set(
    schedule: scheduler::GlobalSchedule,
) -> Result<scheduler::GlobalSchedule, String> {
    let saved = scheduler::save_global(&state_dir(), schedule)?;
    let mut cached = global_schedule_cache()
        .lock()
        .map_err(|_| "global schedule cache is unavailable".to_string())?;
    *cached = saved.clone();
    Ok(saved)
}

pub(crate) async fn gate_queues(runtime: QueueRuntime) {
    let client = match ARIA2.get() {
        Some(client) => client,
        None => return,
    };
    let queue_value = queues()
        .lock()
        .map(|queues| queues.clone())
        .unwrap_or_else(|_| default_queues());
    let queue_items = match queue_value.as_array() {
        Some(items) if !items.is_empty() => items.clone(),
        _ => return,
    };
    let memberships = qmember()
        .lock()
        .map(|memberships| memberships.clone())
        .unwrap_or(json!({}));
    let known = queue_ids(&queue_value);
    let queue_of = |url: &str| -> String {
        memberships
            .get(url)
            .and_then(Value::as_str)
            .filter(|id| known.contains(*id))
            .unwrap_or("main")
            .to_string()
    };
    let active = client.tell_active().await.unwrap_or(json!([]));
    let waiting = client.tell_waiting().await.unwrap_or(json!([]));
    let global_schedule = global_schedule_cache()
        .lock()
        .map(|schedule| schedule.clone())
        .unwrap_or_default();
    let moment = scheduler::current_moment();
    let metadata = dl_meta()
        .lock()
        .map(|metadata| metadata.clone())
        .unwrap_or_default();
    let queue_windows: HashMap<String, scheduler::TimeWindow> = queue_items
        .iter()
        .filter_map(|queue| {
            let id = queue.get("id").and_then(Value::as_str)?;
            scheduler::queue_window(queue.get("schedule")).map(|window| (id.to_string(), window))
        })
        .collect();
    let mut tasks = Vec::new();
    for group in [&active, &waiting] {
        if let Some(items) = group.as_array() {
            for task in items {
                let gid = task
                    .get("gid")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if gid.is_empty() {
                    continue;
                }
                let status = task
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let queue_id = queue_of(&url_of_task(task));
                let decision = scheduler::effective_decision(
                    moment,
                    metadata.get(&gid).map(|entry| &entry.schedule),
                    queue_windows.get(&queue_id),
                    &global_schedule,
                );
                let mut allowed = decision.allowed;
                if !allowed {
                    if (status == "active" || status == "waiting")
                        && client.pause(&gid).await.is_ok()
                    {
                        set_scheduler_pause_owner(&gid, true);
                    }
                } else {
                    let scheduler_owned = scheduler_paused()
                        .lock()
                        .map(|mut paused| paused.remove(&gid))
                        .unwrap_or(false);
                    if scheduler_owned && status == "paused" {
                        allowed = client.unpause(&gid).await.is_ok();
                        if allowed {
                            set_scheduler_pause_owner(&gid, false);
                        }
                    }
                }
                tasks.push((gid, queue_id, status, allowed));
            }
        }
    }
    for queue in &queue_items {
        let queue_id = match queue.get("id").and_then(Value::as_str) {
            Some(id) if !id.is_empty() => id,
            _ => continue,
        };
        let running = queue
            .get("running")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let max_active = queue.get("maxActive").and_then(Value::as_i64).unwrap_or(0);
        let speed = queue.get("speed").and_then(Value::as_i64).unwrap_or(0);
        let on_done = queue
            .get("schedule")
            .and_then(|schedule| schedule.get("onDone"))
            .and_then(Value::as_str)
            .unwrap_or("none")
            .to_string();
        let members: Vec<(String, String)> = tasks
            .iter()
            .filter(|(_, task_queue, _, allowed)| task_queue == queue_id && *allowed)
            .map(|(gid, _, status, _)| (gid.clone(), status.clone()))
            .collect();
        if running && on_done != "none" {
            let live = members
                .iter()
                .filter(|(_, status)| status == "active" || status == "waiting")
                .count();
            let mut fire = false;
            if let Ok(mut had_active) = qhadactive().lock() {
                let previous = *had_active.get(queue_id).unwrap_or(&false);
                if live > 0 {
                    had_active.insert(queue_id.to_string(), true);
                } else if previous {
                    had_active.insert(queue_id.to_string(), false);
                    fire = true;
                }
            }
            if fire {
                (runtime.run_on_done)(&on_done);
                continue;
            }
        }
        if running && max_active == 0 {
            if speed > 0 {
                for (gid, status) in &members {
                    if status == "active" {
                        let _ = client
                            .change_option(
                                gid,
                                json!({ "max-download-limit": format!("{}K", speed) }),
                            )
                            .await;
                    }
                }
            }
            continue;
        }
        if !running {
            for (gid, status) in &members {
                if status == "active" || status == "waiting" {
                    let _ = client.pause(gid).await;
                }
            }
            continue;
        }
        let active_count = members
            .iter()
            .filter(|(_, status)| status == "active")
            .count() as i64;
        if active_count > max_active {
            for (gid, _) in members
                .iter()
                .filter(|(_, status)| status == "active")
                .skip(max_active as usize)
            {
                let _ = client.pause(gid).await;
            }
        } else if active_count < max_active {
            let needed = (max_active - active_count) as usize;
            for (gid, _) in members
                .iter()
                .filter(|(_, status)| status == "paused")
                .take(needed)
            {
                let _ = client.unpause(gid).await;
            }
        }
        if speed > 0 {
            for (gid, status) in &members {
                if status == "active" {
                    let _ = client
                        .change_option(gid, json!({ "max-download-limit": format!("{}K", speed) }))
                        .await;
                }
            }
        }
    }
    gate_site_schedules(
        &queue_value,
        &memberships,
        &global_schedule,
        moment,
        &metadata,
        runtime,
    );
}

fn gate_site_schedules(
    queue_value: &Value,
    memberships: &Value,
    global: &scheduler::GlobalSchedule,
    moment: scheduler::Moment,
    metadata: &HashMap<String, DlMeta>,
    runtime: QueueRuntime,
) {
    let queue_windows: HashMap<String, scheduler::TimeWindow> = queue_value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|queue| {
            let id = queue.get("id").and_then(Value::as_str)?;
            scheduler::queue_window(queue.get("schedule")).map(|window| (id.to_string(), window))
        })
        .collect();
    let jobs = site_jobs()
        .lock()
        .map(|jobs| jobs.clone())
        .unwrap_or_default();
    for job in jobs {
        let Some(gid) = job.get("gid").and_then(Value::as_str) else {
            continue;
        };
        let status = job.get("status").and_then(Value::as_str).unwrap_or("");
        if !matches!(status, "active" | "paused") {
            continue;
        }
        let url = url_of_task(&job);
        let queue_id = memberships
            .get(&url)
            .and_then(Value::as_str)
            .unwrap_or("main");
        let decision = scheduler::effective_decision(
            moment,
            metadata.get(gid).map(|entry| &entry.schedule),
            queue_windows.get(queue_id),
            global,
        );
        if !decision.allowed
            && status == "active"
            && (runtime.signal_site_process)(gid, "STOP").is_ok()
        {
            update_site_job(gid, |job| job["status"] = json!("paused"));
            set_scheduler_pause_owner(gid, true);
        } else if decision.allowed && status == "paused" {
            let scheduler_owned = scheduler_paused()
                .lock()
                .map(|mut paused| paused.remove(gid))
                .unwrap_or(false);
            if scheduler_owned && (runtime.signal_site_process)(gid, "CONT").is_ok() {
                update_site_job(gid, |job| job["status"] = json!("active"));
                set_scheduler_pause_owner(gid, false);
            }
        }
    }
}
