use crate::{
    download_meta::{dl_meta, save_dl_meta},
    settings::state_dir,
};
use once_cell::sync::OnceCell;
use serde_json::{Value, json};
use std::{collections::HashMap, path::Path, process::Command, sync::Mutex};

static ON_COMPLETE: OnceCell<Mutex<(String, String)>> = OnceCell::new();
static DOWNLOAD_ACTIONS: OnceCell<Mutex<HashMap<String, (String, String)>>> = OnceCell::new();

fn on_complete() -> &'static Mutex<(String, String)> {
    ON_COMPLETE.get_or_init(|| Mutex::new(("none".to_string(), String::new())))
}

fn download_actions() -> &'static Mutex<HashMap<String, (String, String)>> {
    DOWNLOAD_ACTIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn on_complete_file() -> std::path::PathBuf {
    state_dir().join(".downman-oncomplete.json")
}

pub(crate) fn load_on_complete() {
    if let Ok(serialized) = std::fs::read_to_string(on_complete_file())
        && let Ok(value) = serde_json::from_str::<Value>(&serialized)
    {
        let action = value
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or("none")
            .to_string();
        let command = value
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if let Ok(mut current) = on_complete().lock() {
            *current = (action, command);
        }
    }
}

#[tauri::command]
pub(crate) fn set_on_complete(action: String, command: String) -> Result<(), String> {
    if let Ok(mut current) = on_complete().lock() {
        *current = (action.clone(), command.clone());
    }
    let _ = std::fs::write(
        on_complete_file(),
        json!({ "action": action, "command": command }).to_string(),
    );
    Ok(())
}

#[tauri::command]
pub(crate) fn set_download_on_complete(
    gid: String,
    action: String,
    command: String,
) -> Result<(), String> {
    if let Ok(mut actions) = download_actions().lock() {
        if action.is_empty() || action == "default" {
            actions.remove(&gid);
        } else {
            actions.insert(gid.clone(), (action.clone(), command.clone()));
        }
    }
    if let Ok(mut metadata) = dl_meta().lock() {
        let entry = metadata.entry(gid).or_default();
        entry.oncomplete_action = if action == "default" {
            String::new()
        } else {
            action
        };
        entry.oncomplete_cmd = command;
    }
    save_dl_meta();
    Ok(())
}

fn verify_checksum_inner(path: &str, expected: &str) -> Result<bool, String> {
    let expected = expected.trim().to_lowercase();
    let (algorithm, hash) = match expected.split_once('=') {
        Some((algorithm, hash)) => (Some(algorithm.replace('-', "")), hash.trim().to_string()),
        None => (None, expected),
    };
    let tool = match (algorithm.as_deref(), hash.len()) {
        (Some("md5"), _) | (None, 32) => "md5sum",
        (Some("sha1"), _) | (None, 40) => "sha1sum",
        (Some("sha256"), _) | (None, 64) => "sha256sum",
        (Some("sha512"), _) | (None, 128) => "sha512sum",
        _ => {
            return Err(
                "Unrecognized checksum (expect md5/sha1/sha256/sha512, or an algo= prefix)".into(),
            );
        }
    };
    let output = Command::new(tool)
        .arg(path)
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err("Could not read the file to hash it.".into());
    }
    let computed = String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_lowercase();
    Ok(!hash.is_empty() && computed == hash)
}

#[tauri::command]
pub(crate) fn verify_checksum(path: String, expected: String) -> Result<bool, String> {
    verify_checksum_inner(&path, &expected)
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn spawn_reaped(mut command: Command) {
    match command.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(error) => eprintln!("DownMan helper process: {error}"),
    }
}

pub(crate) fn run_on_complete(
    gid: &str,
    path: &str,
    name: &str,
    notify: fn(&str, &str),
    reveal: fn(&str),
    open: fn(&str),
) {
    if path.is_empty() || !Path::new(path).is_absolute() {
        return;
    }
    let expected_checksum = dl_meta().lock().ok().and_then(|metadata| {
        let checksum = metadata.get(gid)?.checksum.clone();
        (!checksum.is_empty()).then_some(checksum)
    });
    if let Some(expected) = expected_checksum {
        let verified = verify_checksum_inner(path, &expected).unwrap_or(false);
        if let Ok(mut metadata) = dl_meta().lock()
            && let Some(entry) = metadata.get_mut(gid)
        {
            entry.verify = if verified { "ok".into() } else { "fail".into() };
        }
        save_dl_meta();
        if verified {
            notify(
                &format!("✓ Checksum verified: {name}"),
                "The file is intact.",
            );
        } else {
            notify(
                &format!("✗ Checksum mismatch: {name}"),
                "The file may be corrupt.",
            );
        }
    }

    let persisted = dl_meta().lock().ok().and_then(|mut metadata| {
        let entry = metadata.get_mut(gid)?;
        if entry.oncomplete_action.is_empty() {
            return None;
        }
        Some((
            std::mem::take(&mut entry.oncomplete_action),
            std::mem::take(&mut entry.oncomplete_cmd),
        ))
    });
    let memory = download_actions()
        .lock()
        .ok()
        .and_then(|mut actions| actions.remove(gid));
    let (action, command) = persisted.or(memory).unwrap_or_else(|| {
        on_complete()
            .lock()
            .map(|current| current.clone())
            .unwrap_or(("none".to_string(), String::new()))
    });
    match action.as_str() {
        "reveal" => reveal(path),
        "open" => open(path),
        "run" => {
            let command = command.trim();
            if command.is_empty() {
                return;
            }
            let expanded = command
                .replace("{path}", &shell_quote(path))
                .replace("{name}", &shell_quote(name));
            let mut command = Command::new("sh");
            command.arg("-c").arg(expanded);
            spawn_reaped(command);
        }
        _ => {}
    }
}
