//! Facts about the machine for the status bar and the System info page.

use std::fs;
use std::sync::atomic::Ordering;

use serde::Serialize;

use crate::input::Controllers;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    version: &'static str,
    os: String,
    kernel: String,
    hostname: String,
    cpu: String,
    memory: String,
    gpu_rendering: bool,
    /// Kernel driver choice for NVIDIA GPUs (see graphics.rs).
    graphics_driver: String,
    kernel_gpu_drivers: String,
    display_gpu: String,
}

#[derive(Serialize)]
pub struct Status {
    network: bool,
    controllers: usize,
}

fn read(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// Value of the first `key<separator>value` line, without quotes.
fn field(text: &str, key: &str, separator: char) -> Option<String> {
    text.lines().find_map(|line| {
        let (name, value) = line.split_once(separator)?;
        (name.trim() == key).then(|| value.trim().trim_matches('"').to_string())
    })
}

fn memory(meminfo: &str) -> Option<String> {
    let value = field(meminfo, "MemTotal", ':')?;
    let kib: f64 = value.split_whitespace().next()?.parse().ok()?;
    Some(format!("{:.1} GiB", kib / (1024.0 * 1024.0)))
}

fn has_render_node() -> bool {
    fs::read_dir("/dev/dri").is_ok_and(|entries| {
        entries
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().starts_with("renderD"))
    })
}

/// console-session falls back to CPU rendering when the GPU path fails.
fn software_fallback() -> bool {
    std::env::var("CONSOLE_RENDERING").is_ok_and(|mode| mode == "software")
}

/// True when any interface other than loopback has a link.
fn network_up() -> bool {
    fs::read_dir("/sys/class/net").is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            entry.file_name() != "lo"
                && fs::read_to_string(entry.path().join("operstate"))
                    .is_ok_and(|state| state.trim() == "up")
        })
    })
}

#[tauri::command]
pub fn system_info() -> SystemInfo {
    let unknown = || "unknown".to_string();
    let graphics = crate::graphics::info();
    SystemInfo {
        version: env!("CARGO_PKG_VERSION"),
        os: field(&read("/etc/os-release"), "PRETTY_NAME", '=').unwrap_or_else(unknown),
        kernel: read("/proc/sys/kernel/osrelease").trim().to_string(),
        hostname: read("/proc/sys/kernel/hostname").trim().to_string(),
        cpu: field(&read("/proc/cpuinfo"), "model name", ':').unwrap_or_else(unknown),
        memory: memory(&read("/proc/meminfo")).unwrap_or_else(unknown),
        gpu_rendering: has_render_node() && !software_fallback(),
        graphics_driver: graphics.driver,
        kernel_gpu_drivers: graphics.kernel_drivers,
        display_gpu: graphics.display_gpu,
    }
}

#[tauri::command]
pub fn status(controllers: tauri::State<'_, Controllers>) -> Status {
    Status {
        network: network_up(),
        controllers: controllers.0.load(Ordering::Relaxed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_and_os_release_lines() {
        let release = "NAME=Debian\nPRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\n";
        assert_eq!(
            field(release, "PRETTY_NAME", '=').as_deref(),
            Some("Debian GNU/Linux 13 (trixie)")
        );
        let cpu = "processor\t: 0\nmodel name\t: Some CPU @ 3GHz\n";
        assert_eq!(
            field(cpu, "model name", ':').as_deref(),
            Some("Some CPU @ 3GHz")
        );
        assert_eq!(
            memory("MemTotal:       16384000 kB\n").as_deref(),
            Some("15.6 GiB")
        );
        assert_eq!(memory(""), None);
    }
}
