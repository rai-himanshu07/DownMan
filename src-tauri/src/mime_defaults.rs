use crate::settings::real_home_dir;
use std::path::{Path, PathBuf};

/// MIME types/URI schemes DownMan registers a handler for via tauri.conf.json's
/// fileAssociations + deep-link plugin config.
const HANDLED_TYPES: [&str; 3] = [
    "x-scheme-handler/magnet",
    "application/x-bittorrent",
    "application/metalink4+xml",
];

/// snapd's desktop-file export prefixes with the snap instance name; the deb build's
/// raw filename has no prefix.
fn desktop_id() -> &'static str {
    if std::env::var_os("SNAP").is_some() {
        "downman_downman.desktop"
    } else {
        "downman.desktop"
    }
}

fn mimeapps_file() -> Result<PathBuf, String> {
    let config_dir = if std::env::var_os("SNAP").is_some() {
        real_home_dir().map(|home| home.join(".config"))
    } else {
        dirs::config_dir()
    };
    config_dir
        .map(|directory| directory.join("mimeapps.list"))
        .ok_or_else(|| "no config dir".to_string())
}

/// Sets `id` as the default for our handled types under `[Default Applications]`,
/// leaving every other line (other apps' associations) untouched.
fn upsert_default_applications(content: &str, id: &str) -> String {
    let mut lines: Vec<String> = content.lines().map(str::to_string).collect();
    let mut pending: Vec<&str> = HANDLED_TYPES.to_vec();

    let section_start = lines.iter().position(|line| line.trim() == "[Default Applications]");

    if let Some(start) = section_start {
        let section_end = lines
            .iter()
            .enumerate()
            .skip(start + 1)
            .find(|(_, line)| line.trim_start().starts_with('['))
            .map(|(index, _)| index)
            .unwrap_or(lines.len());

        for line in lines.iter_mut().take(section_end).skip(start + 1) {
            if let Some((key, _)) = line.split_once('=') {
                if let Some(position) = pending.iter().position(|type_| *type_ == key.trim()) {
                    *line = format!("{}={id}", key.trim());
                    pending.remove(position);
                }
            }
        }

        for type_ in pending.into_iter().rev() {
            lines.insert(section_end, format!("{type_}={id}"));
        }
    } else {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.push("[Default Applications]".to_string());
        for type_ in pending {
            lines.push(format!("{type_}={id}"));
        }
    }

    let mut result = lines.join("\n");
    result.push('\n');
    result
}

/// Not a temp-file+rename: the "mime-defaults" personal-files plug grants access to
/// the exact mimeapps.list path only, not sibling filenames — a rename target is
/// denied under confinement (`mknod` on `mimeapps.list-<pid>.tmp` => EACCES).
fn write_direct(path: &Path, content: &str) -> Result<(), String> {
    std::fs::write(path, content).map_err(|error| error.to_string())
}

/// Makes DownMan the default handler for magnet/torrent/metalink in the REAL
/// ~/.config/mimeapps.list. Needed because under strict snap confinement the plain
/// "home" plug excludes dotfiles, so $HOME as seen by the app resolves to the
/// isolated ~/snap/downman/<rev> copy that no other app (file manager, browser)
/// ever reads — hence the dedicated "mime-defaults" personal-files plug.
#[tauri::command]
pub(crate) fn set_default_handlers() -> Result<(), String> {
    let file = mimeapps_file()?;
    let current = std::fs::read_to_string(&file).unwrap_or_default();
    let updated = upsert_default_applications(&current, desktop_id());
    write_direct(&file, &updated)
}

#[tauri::command]
pub(crate) fn default_handlers_active() -> bool {
    let Ok(file) = mimeapps_file() else {
        return false;
    };
    let Ok(content) = std::fs::read_to_string(file) else {
        return false;
    };
    let id = desktop_id();
    let mut in_section = false;
    let mut satisfied = 0;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_section = trimmed == "[Default Applications]";
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some((key, value)) = trimmed.split_once('=') {
            if HANDLED_TYPES.contains(&key.trim()) && value.trim() == id {
                satisfied += 1;
            }
        }
    }
    satisfied == HANDLED_TYPES.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_section_in_empty_file() {
        let updated = upsert_default_applications("", "downman.desktop");
        assert_eq!(
            updated,
            "[Default Applications]\nx-scheme-handler/magnet=downman.desktop\napplication/x-bittorrent=downman.desktop\napplication/metalink4+xml=downman.desktop\n"
        );
    }

    #[test]
    fn preserves_unrelated_entries_and_adds_missing_keys() {
        let existing = "[Default Applications]\ntext/html=google-chrome.desktop\nx-scheme-handler/http=google-chrome.desktop\n";
        let updated = upsert_default_applications(existing, "downman.desktop");
        assert!(updated.contains("text/html=google-chrome.desktop"));
        assert!(updated.contains("x-scheme-handler/http=google-chrome.desktop"));
        assert!(updated.contains("x-scheme-handler/magnet=downman.desktop"));
        assert!(updated.contains("application/x-bittorrent=downman.desktop"));
        assert!(updated.contains("application/metalink4+xml=downman.desktop"));
    }

    #[test]
    fn overwrites_existing_competing_default() {
        let existing = "[Default Applications]\nx-scheme-handler/magnet=transmission-gtk.desktop\n";
        let updated = upsert_default_applications(existing, "downman.desktop");
        assert!(updated.contains("x-scheme-handler/magnet=downman.desktop"));
        assert!(!updated.contains("transmission-gtk.desktop"));
    }

    #[test]
    fn is_idempotent() {
        let once = upsert_default_applications("", "downman.desktop");
        let twice = upsert_default_applications(&once, "downman.desktop");
        assert_eq!(once, twice);
    }
}
