use crate::settings::state_dir;
use once_cell::sync::OnceCell;
use serde_json::{Value, json};
use std::sync::Mutex;

static RULES: OnceCell<Mutex<Value>> = OnceCell::new();

pub(crate) fn rules() -> &'static Mutex<Value> {
    RULES.get_or_init(|| Mutex::new(default_rules()))
}

/// Capture defaults: which file types to auto-grab, and which sites to ignore.
pub(crate) fn default_rules() -> Value {
    json!({
        "enabled": true,
        "authenticatedTakeover": false,
        "autoExts": ["3GP","7Z","AAC","ACE","AIF","APK","ARJ","ASF","AVI","BIN","BZ2","DEB","EXE","GZ","GZIP","IMG","ISO","LZH","M4A","M4V","MD","MKV","MOV","MP3","MP4","MPA","MPE","MPEG","MPG","MSI","MSU","OGG","OGV","PDF","PLJ","PPS","PPT","QT","RA","RAR","RM","RMVB","SEA","SIT","SITX","TAR","TIF","TIFF","WAV","WMA","WMV","Z","ZIP"],
        "blockSites": ["*.update.microsoft.com","download.windowsupdate.com","*.download.windowsupdate.com","siteseal.thawte.com","ecom.cimetz.com","*.voice2page.com"],
        "blockAddresses": []
    })
}

fn rules_file() -> std::path::PathBuf {
    state_dir().join(".downman-rules.json")
}

pub(crate) fn load_rules() {
    if let Ok(serialized) = std::fs::read_to_string(rules_file())
        && let Ok(value) = serde_json::from_str::<Value>(&serialized)
        && let Ok(mut current) = rules().lock()
    {
        *current = value;
    }
}

pub(crate) fn save_rules() {
    if let Ok(current) = rules().lock()
        && let Ok(serialized) = serde_json::to_string_pretty(&*current)
    {
        let _ = std::fs::write(rules_file(), serialized);
    }
}

#[tauri::command]
pub(crate) fn get_rules() -> Value {
    rules()
        .lock()
        .map(|current| current.clone())
        .unwrap_or_else(|_| default_rules())
}

#[tauri::command]
pub(crate) fn set_rules(data: Value) -> Result<(), String> {
    if let Ok(mut current) = rules().lock() {
        *current = data;
    }
    save_rules();
    Ok(())
}
