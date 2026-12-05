//! The graphics driver in use, for Settings > System info.
//!
//! At boot /usr/lib/console-os/gpu-setup chooses between the proprietary
//! NVIDIA driver and the open drivers and records the result in
//! /run/console-os/graphics (key=value lines, see that script).
//! console-session passes the GPU the display runs on as WLR_DRM_DEVICES.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

const STATE_FILE: &str = "/run/console-os/graphics";
const DRM_DIR: &str = "/sys/class/drm";

/// The key=value lines of the state file.
fn parse_state(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim().to_string(), value.trim().to_string()))
        .collect()
}

/// One line for the user: which driver runs, and why when it is not the
/// expected one.
pub fn describe(state: Option<&str>) -> String {
    let Some(text) = state else {
        return "Unknown (no driver choice recorded)".to_string();
    };
    let state = parse_state(text);
    let get = |key: &str| state.get(key).map(String::as_str).unwrap_or("");
    let safe = get("requested") == "open";
    let open_nvidia = "Open drivers (nouveau, NVK)";
    match get("driver") {
        "nvidia" => match get("version") {
            "" => "NVIDIA (proprietary)".to_string(),
            version => format!("NVIDIA {version} (proprietary)"),
        },
        "open" if safe => "Open drivers (Mesa), Safe graphics".to_string(),
        "open" => "Open drivers (Mesa)".to_string(),
        "nouveau" => match get("reason") {
            "safe-mode" => format!("{open_nvidia}, Safe graphics"),
            "secure-boot" => format!("{open_nvidia}: NVIDIA driver blocked by Secure Boot"),
            "no-device" => format!("{open_nvidia}: NVIDIA driver could not start the GPU"),
            _ => format!("{open_nvidia}: NVIDIA driver failed to load"),
        },
        "none" => "None: neither the NVIDIA driver nor nouveau loaded".to_string(),
        other => format!("Unknown ({other})"),
    }
}

/// Name of the kernel driver bound to a DRM card, e.g. "amdgpu".
fn card_driver(drm: &Path, card: &str) -> Option<String> {
    let link = fs::read_link(drm.join(card).join("device/driver")).ok()?;
    Some(link.file_name()?.to_string_lossy().into_owned())
}

/// The kernel drivers of all GPUs, e.g. "nvidia, amdgpu", in card order.
pub fn kernel_drivers(drm: &Path) -> String {
    let mut cards: Vec<String> = fs::read_dir(drm)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                // card0, card1, ...; not connectors like card0-DP-1.
                .filter(|name| name.strip_prefix("card").is_some_and(|n| n.parse::<u32>().is_ok()))
                .collect()
        })
        .unwrap_or_default();
    cards.sort_by_key(|name| name[4..].parse::<u32>().unwrap_or(u32::MAX));
    let mut drivers: Vec<String> = Vec::new();
    for card in &cards {
        if let Some(driver) = card_driver(drm, card) {
            if !drivers.contains(&driver) {
                drivers.push(driver);
            }
        }
    }
    if drivers.is_empty() {
        "none".to_string()
    } else {
        drivers.join(", ")
    }
}

/// The GPU the display runs on: WLR_DRM_DEVICES as set by console-session.
pub fn display_gpu(drm: &Path, wlr_drm_devices: Option<&str>) -> String {
    let Some(first) = wlr_drm_devices.and_then(|value| value.split(':').next()).filter(|v| !v.is_empty())
    else {
        return "Chosen by the compositor".to_string();
    };
    let card = first.rsplit('/').next().unwrap_or(first);
    match card_driver(drm, card) {
        Some(driver) => format!("{card} ({driver})"),
        None => card.to_string(),
    }
}

pub struct Graphics {
    pub driver: String,
    pub kernel_drivers: String,
    pub display_gpu: String,
}

pub fn info() -> Graphics {
    let drm = Path::new(DRM_DIR);
    Graphics {
        driver: describe(fs::read_to_string(STATE_FILE).ok().as_deref()),
        kernel_drivers: kernel_drivers(drm),
        display_gpu: display_gpu(drm, std::env::var("WLR_DRM_DEVICES").ok().as_deref()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn state(lines: &str) -> String {
        describe(Some(lines))
    }

    #[test]
    fn describes_each_driver_choice() {
        assert_eq!(
            state("driver=nvidia\nversion=595.112.13\nreason=\nrequested=auto\n"),
            "NVIDIA 595.112.13 (proprietary)"
        );
        assert_eq!(state("driver=open\nreason=no-nvidia-gpu\nrequested=auto\n"), "Open drivers (Mesa)");
        assert_eq!(
            state("driver=open\nreason=no-nvidia-gpu\nrequested=open\n"),
            "Open drivers (Mesa), Safe graphics"
        );
        assert_eq!(
            state("driver=nouveau\nreason=safe-mode\nrequested=open\n"),
            "Open drivers (nouveau, NVK), Safe graphics"
        );
        assert_eq!(
            state("driver=nouveau\nreason=secure-boot\nrequested=auto\nerror=Key was rejected by service\n"),
            "Open drivers (nouveau, NVK): NVIDIA driver blocked by Secure Boot"
        );
        assert_eq!(
            state("driver=nouveau\nreason=load-failed\n"),
            "Open drivers (nouveau, NVK): NVIDIA driver failed to load"
        );
        assert_eq!(
            state("driver=nouveau\nreason=no-device\n"),
            "Open drivers (nouveau, NVK): NVIDIA driver could not start the GPU"
        );
        assert_eq!(state("driver=none\nreason=load-failed\n"), "None: neither the NVIDIA driver nor nouveau loaded");
        assert_eq!(describe(None), "Unknown (no driver choice recorded)");
    }

    fn fake_drm() -> tempdir::Dir {
        let dir = tempdir::Dir::new();
        let drm = dir.path();
        for (card, driver) in [("card1", "nvidia"), ("card0", "amdgpu"), ("card2", "amdgpu")] {
            fs::create_dir_all(drm.join(card).join("device")).unwrap();
            symlink(format!("../../../bus/pci/drivers/{driver}"), drm.join(card).join("device/driver")).unwrap();
        }
        // Connectors and the version file are not cards.
        fs::create_dir_all(drm.join("card1-DP-1")).unwrap();
        fs::write(drm.join("version"), "drm 1.1.0").unwrap();
        dir
    }

    #[test]
    fn lists_kernel_drivers_once_in_card_order() {
        let dir = fake_drm();
        assert_eq!(kernel_drivers(dir.path()), "amdgpu, nvidia");
        assert_eq!(kernel_drivers(&dir.path().join("missing")), "none");
    }

    #[test]
    fn names_the_display_gpu() {
        let dir = fake_drm();
        assert_eq!(display_gpu(dir.path(), Some("/dev/dri/card1")), "card1 (nvidia)");
        assert_eq!(display_gpu(dir.path(), Some("/dev/dri/card9")), "card9");
        assert_eq!(display_gpu(dir.path(), None), "Chosen by the compositor");
        assert_eq!(display_gpu(dir.path(), Some("")), "Chosen by the compositor");
    }

    /// A temporary directory, removed on drop (std only).
    mod tempdir {
        use std::path::{Path, PathBuf};
        use std::sync::atomic::{AtomicUsize, Ordering};

        pub struct Dir(PathBuf);

        impl Dir {
            pub fn new() -> Self {
                static N: AtomicUsize = AtomicUsize::new(0);
                let path = std::env::temp_dir().join(format!(
                    "console-launcher-graphics-{}-{}",
                    std::process::id(),
                    N.fetch_add(1, Ordering::Relaxed)
                ));
                std::fs::create_dir_all(&path).unwrap();
                Dir(path)
            }

            pub fn path(&self) -> &Path {
                &self.0
            }
        }

        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }
}
