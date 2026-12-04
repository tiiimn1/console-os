//! Launcher settings, saved as JSON in `$XDG_CONFIG_HOME/console-os/`
//! (`~/.config/console-os/settings.json`). On the live ISO they last until
//! the next reboot.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// The GPU games run on, as `vendor:device` in hex (see vulkan.rs);
    /// `None` lets shadPS4 choose (it prefers a dedicated GPU).
    #[serde(default)]
    pub game_gpu: Option<String>,
}

fn path() -> PathBuf {
    let config = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/home/player".into()))
            .join(".config"),
    };
    config.join("console-os/settings.json")
}

/// Missing or unreadable settings are the defaults.
pub fn load() -> Settings {
    fs::read_to_string(path())
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save(settings: &Settings) -> Result<(), String> {
    let path = path();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    // Write and rename, so a crash never leaves half a file.
    let partial = path.with_extension("json.partial");
    fs::write(&partial, text).map_err(|e| e.to_string())?;
    fs::rename(&partial, &path).map_err(|e| e.to_string())
}

/// `vendor:device`, both 1 to 8 hex digits.
pub fn valid_gpu_id(id: &str) -> bool {
    let hex =
        |part: &str| (1..=8).contains(&part.len()) && part.chars().all(|c| c.is_ascii_hexdigit());
    matches!(id.split_once(':'), Some((vendor, device)) if hex(vendor) && hex(device))
}

#[tauri::command]
pub fn set_game_gpu(id: Option<String>) -> Result<(), String> {
    if let Some(id) = &id {
        if !valid_gpu_id(id) {
            return Err(format!("invalid GPU id: {id}"));
        }
    }
    let mut settings = load();
    settings.game_gpu = id;
    save(&settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_ids_are_vendor_and_device_in_hex() {
        assert!(valid_gpu_id("10de:2c05"));
        assert!(valid_gpu_id("10005:0000"));
        for bad in [
            "",
            "10de",
            "10de:",
            ":2c05",
            "10de:2c05!",
            "10de:2c05:1",
            "xyz:1",
            "123456789:1",
        ] {
            assert!(!valid_gpu_id(bad), "{bad}");
        }
    }

    #[test]
    fn unknown_fields_and_old_files_still_load() {
        let settings: Settings = serde_json::from_str(r#"{"somethingElse": 1}"#).unwrap();
        assert_eq!(settings, Settings::default());
        let settings: Settings = serde_json::from_str(r#"{"gameGpu": "1002:164e"}"#).unwrap();
        assert_eq!(settings.game_gpu.as_deref(), Some("1002:164e"));
    }
}
