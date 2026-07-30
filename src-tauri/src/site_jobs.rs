use once_cell::sync::OnceCell;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
};

static SITE_JOBS: OnceCell<Mutex<Vec<Value>>> = OnceCell::new();
static SITE_PROCESSES: OnceCell<Mutex<HashMap<String, u32>>> = OnceCell::new();
static SITE_CANCELLED: OnceCell<Mutex<HashSet<String>>> = OnceCell::new();

pub(crate) fn site_jobs() -> &'static Mutex<Vec<Value>> {
    SITE_JOBS.get_or_init(|| Mutex::new(Vec::new()))
}

pub(crate) fn site_processes() -> &'static Mutex<HashMap<String, u32>> {
    SITE_PROCESSES.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn site_cancelled() -> &'static Mutex<HashSet<String>> {
    SITE_CANCELLED.get_or_init(|| Mutex::new(HashSet::new()))
}

pub(crate) fn update_site_job<F: FnOnce(&mut Value)>(id: &str, update: F) {
    if let Ok(mut jobs) = site_jobs().lock()
        && let Some(job) = jobs
            .iter_mut()
            .find(|job| job.get("gid").and_then(Value::as_str) == Some(id))
    {
        update(job);
    }
}
