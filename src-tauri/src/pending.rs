use once_cell::sync::OnceCell;
use serde_json::Value;
use std::sync::Mutex;

static PENDING: OnceCell<Mutex<Vec<Value>>> = OnceCell::new();

pub(crate) fn pending() -> &'static Mutex<Vec<Value>> {
    PENDING.get_or_init(|| Mutex::new(Vec::new()))
}

pub(crate) fn update_pending<F: FnOnce(&mut Value)>(id: &str, update: F) {
    if let Ok(mut jobs) = pending().lock()
        && let Some(job) = jobs
            .iter_mut()
            .find(|job| job.get("id").and_then(Value::as_str) == Some(id))
    {
        update(job);
    }
}

pub(crate) fn take_pending(id: &str) -> Result<Value, String> {
    let mut jobs = pending().lock().map_err(|_| "lock")?;
    let position = jobs
        .iter()
        .position(|job| job.get("id").and_then(Value::as_str) == Some(id))
        .ok_or("not found")?;
    Ok(jobs.remove(position))
}

pub(crate) fn remove_pending(id: &str) {
    if let Ok(mut jobs) = pending().lock() {
        jobs.retain(|job| job.get("id").and_then(Value::as_str) != Some(id));
    }
}
