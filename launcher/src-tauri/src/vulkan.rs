//! Vulkan devices, read from `vulkaninfo --summary` (Debian package
//! vulkan-tools). shadPS4 needs a GPU with Vulkan 1.3; Mesa's CPU driver
//! (llvmpipe) reports 1.3 too, but is far too slow for games.

use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::settings;

/// A broken driver can hang while probing; the UI must not wait forever.
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
const REQUIRED: (u32, u32) = (1, 3);

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    /// `vendor:device` PCI IDs in hex, e.g. `10de:2c05`: the form
    /// MESA_VK_DEVICE_SELECT takes.
    pub id: String,
    pub name: String,
    /// "discrete", "integrated", "virtual", "cpu" or "other".
    pub kind: String,
    pub driver: String,
    pub driver_info: String,
    pub api_version: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VulkanInfo {
    /// Every Vulkan device, in vulkaninfo's order.
    pub devices: Vec<Device>,
    /// The device chosen for games in Settings, if any (and present).
    pub selected: Option<String>,
    /// The device games will run on: the chosen one, else the most capable.
    pub device: Option<Device>,
    /// True when `device` is a GPU with at least Vulkan 1.3.
    pub ready: bool,
    /// Why games cannot run, for the warning on the home screen.
    pub problem: Option<String>,
}

fn kind(device_type: &str) -> &'static str {
    match device_type.trim() {
        t if t.ends_with("DISCRETE_GPU") => "discrete",
        t if t.ends_with("INTEGRATED_GPU") => "integrated",
        t if t.ends_with("VIRTUAL_GPU") => "virtual",
        t if t.ends_with("_CPU") => "cpu",
        _ => "other",
    }
}

/// `1.3.296`, or `4206847 (1.3.255)` in older vulkaninfo versions.
fn version_text(value: &str) -> String {
    let value = value.trim();
    match (value.find('('), value.find(')')) {
        (Some(open), Some(close)) if open < close => value[open + 1..close].to_string(),
        _ => value.to_string(),
    }
}

fn major_minor(version: &str) -> Option<(u32, u32)> {
    let mut parts = version.split('.');
    let major = parts.next()?.trim().parse().ok()?;
    let minor = parts.next()?.trim().parse().ok()?;
    Some((major, minor))
}

/// The devices of the "Devices:" section, in the order vulkaninfo lists them.
fn parse_hex(value: &str) -> Option<u32> {
    u32::from_str_radix(value.trim().trim_start_matches("0x"), 16).ok()
}

pub fn parse_summary(text: &str) -> Vec<Device> {
    let mut devices = Vec::new();
    let mut current: Option<Device> = None;
    let (mut vendor, mut device_id): (Option<u32>, Option<u32>) = (None, None);
    let finish = |device: Option<Device>, vendor: Option<u32>, device_id: Option<u32>| {
        device.map(|mut device| {
            device.id = format!("{:04x}:{:04x}", vendor.unwrap_or(0), device_id.unwrap_or(0));
            device
        })
    };
    for line in text.lines() {
        let trimmed = line.trim();
        // "GPU0:", "GPU1:" start a device.
        if trimmed.starts_with("GPU")
            && trimmed.ends_with(':')
            && trimmed[3..trimmed.len() - 1]
                .chars()
                .all(|c| c.is_ascii_digit())
        {
            devices.extend(finish(current.take(), vendor, device_id));
            current = Some(Device::default());
            (vendor, device_id) = (None, None);
            continue;
        }
        let Some(device) = current.as_mut() else {
            continue;
        };
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        let value = value.trim().to_string();
        match key.trim() {
            "deviceName" => device.name = value,
            "deviceType" => device.kind = kind(&value).to_string(),
            "driverName" => device.driver = value,
            "driverInfo" => device.driver_info = value,
            "apiVersion" => device.api_version = version_text(&value),
            "vendorID" => vendor = parse_hex(&value),
            "deviceID" => device_id = parse_hex(&value),
            _ => {}
        }
    }
    devices.extend(finish(current, vendor, device_id));
    devices
}

fn rank(device: &Device) -> u8 {
    match device.kind.as_str() {
        "discrete" => 0,
        "integrated" => 1,
        "virtual" => 2,
        "other" => 3,
        _ => 4,
    }
}

/// `selected`: the game GPU chosen in Settings; ignored if not present.
pub fn assess(devices: Vec<Device>, selected: Option<&str>) -> VulkanInfo {
    let chosen = selected
        .and_then(|id| devices.iter().find(|d| d.id == id))
        .cloned();
    let selected = chosen.as_ref().map(|d| d.id.clone());
    let device = chosen.or_else(|| devices.iter().min_by_key(|d| rank(d)).cloned());
    let problem = match &device {
        None => Some("No Vulkan graphics driver found. Games cannot start.".to_string()),
        Some(d) if d.kind == "cpu" => Some(
            "No Vulkan graphics driver for this GPU, only software rendering. Games will not run."
                .to_string(),
        ),
        Some(d) if major_minor(&d.api_version).is_none_or(|v| v < REQUIRED) => Some(format!(
            "{} supports Vulkan {}, games need Vulkan 1.3 or newer.",
            d.name, d.api_version
        )),
        Some(_) => None,
    };
    VulkanInfo {
        ready: problem.is_none(),
        devices,
        selected,
        device,
        problem,
    }
}

fn run_vulkaninfo() -> Result<String, String> {
    let mut child = Command::new("vulkaninfo")
        .arg("--summary")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot run vulkaninfo: {e}"))?;
    let stdout = child.stdout.take().expect("stdout is piped");
    let reader = thread::spawn(move || std::io::read_to_string(stdout).unwrap_or_default());
    let started = Instant::now();
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            break;
        }
        if started.elapsed() > PROBE_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err("vulkaninfo did not finish".to_string());
        }
        thread::sleep(Duration::from_millis(50));
    }
    // vulkaninfo exits non-zero when it finds no device; the output decides.
    reader
        .join()
        .map_err(|_| "vulkaninfo output unreadable".to_string())
}

static DEVICES: OnceLock<Vec<Device>> = OnceLock::new();

/// Probed once per launcher start: GPUs do not come and go.
fn devices() -> &'static [Device] {
    DEVICES.get_or_init(|| match run_vulkaninfo() {
        Ok(text) => parse_summary(&text),
        Err(error) => {
            eprintln!("vulkan: {error}");
            Vec::new()
        }
    })
}

/// Devices if they were probed already; never waits for vulkaninfo.
pub fn probed_devices() -> Option<&'static [Device]> {
    DEVICES.get().map(Vec::as_slice)
}

pub fn info() -> VulkanInfo {
    assess(devices().to_vec(), settings::load().game_gpu.as_deref())
}

#[tauri::command]
pub async fn vulkan_info() -> VulkanInfo {
    tauri::async_runtime::spawn_blocking(info)
        .await
        .unwrap_or_else(|_| assess(Vec::new(), None))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUMMARY: &str = "\
==========
VULKANINFO
==========

Vulkan Instance Version: 1.4.309

Devices:
========
GPU0:
\tapiVersion         = 1.4.305
\tdriverVersion      = 25.0.7
\tvendorID           = 0x1002
\tdeviceID           = 0x164e
\tdeviceType         = PHYSICAL_DEVICE_TYPE_INTEGRATED_GPU
\tdeviceName         = AMD Radeon Graphics (RADV RENOIR)
\tdriverID           = DRIVER_ID_MESA_RADV
\tdriverName         = radv
\tdriverInfo         = Mesa 25.0.7
GPU1:
\tapiVersion         = 4206847 (1.3.255)
\tvendorID           = 0x10005
\tdeviceID           = 0x0000
\tdeviceType         = PHYSICAL_DEVICE_TYPE_CPU
\tdeviceName         = llvmpipe (LLVM 19.1.7, 256 bits)
\tdriverName         = llvmpipe
\tdriverInfo         = Mesa 25.0.7 (LLVM 19.1.7)
";

    #[test]
    fn parses_devices() {
        let devices = parse_summary(SUMMARY);
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].name, "AMD Radeon Graphics (RADV RENOIR)");
        assert_eq!(devices[0].kind, "integrated");
        assert_eq!(devices[0].driver, "radv");
        assert_eq!(devices[0].api_version, "1.4.305");
        assert_eq!(devices[1].kind, "cpu");
        assert_eq!(devices[1].api_version, "1.3.255");
        assert_eq!(devices[0].id, "1002:164e");
        assert_eq!(devices[1].id, "10005:0000");
    }

    #[test]
    fn a_chosen_device_wins_when_present() {
        let info = assess(parse_summary(SUMMARY), Some("10005:0000"));
        assert_eq!(info.selected.as_deref(), Some("10005:0000"));
        assert_eq!(info.device.unwrap().kind, "cpu");
        assert!(!info.ready);
        let info = assess(parse_summary(SUMMARY), Some("10de:2c05"));
        assert_eq!(info.selected, None);
        assert_eq!(info.device.unwrap().driver, "radv");
        assert_eq!(info.devices.len(), 2);
    }

    #[test]
    fn prefers_a_gpu_over_the_cpu_driver() {
        let info = assess(parse_summary(SUMMARY), None);
        assert!(info.ready);
        assert_eq!(info.device.unwrap().driver, "radv");
    }

    #[test]
    fn warns_without_a_usable_gpu() {
        let cpu_only = SUMMARY.split("GPU1:").nth(1).unwrap();
        let info = assess(parse_summary(&format!("GPU0:{cpu_only}")), None);
        assert!(!info.ready);
        assert!(info.problem.unwrap().contains("software rendering"));

        assert!(assess(Vec::new(), None).problem.is_some());
        assert!(assess(parse_summary(""), None).device.is_none());

        let old = SUMMARY.replace("1.4.305", "1.2.199");
        let info = assess(parse_summary(&old), None);
        assert!(info.problem.unwrap().contains("Vulkan 1.2.199"));
    }
}
