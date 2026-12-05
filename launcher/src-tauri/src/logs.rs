//! Settings > Logs: copy logs for bug reports onto a USB drive. The work is
//! done by /usr/lib/console-os/export-logs as root (USB drives are mounted
//! read-only, and only that script switches one to read-write, briefly).

use std::process::Command;

const HELPER: &str = "/usr/lib/console-os/export-logs";

/// A drive name as used under /media/usb (the kernel name, e.g. sdb1).
fn valid_drive(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A drive asks for logs after every game run with this file in its top folder.
const TRIGGER: &str = "console-os-collect-logs";
const USB_ROOT: &str = "/media/usb";

/// After a game run: copy the logs to every USB drive with the trigger file,
/// so that they survive the next power-off (the live system keeps them in
/// RAM). Quick mode: without NVIDIA's slow report. Blocks; run it on its own
/// thread.
pub fn copy_to_trigger_drives() {
    let Ok(entries) = std::fs::read_dir(USB_ROOT) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !valid_drive(&name) || !entry.path().join(TRIGGER).is_file() {
            continue;
        }
        match Command::new("sudo").args(["--non-interactive", HELPER, "--quick", &name]).output() {
            Ok(output) if output.status.success() => eprintln!(
                "logs: copied to {name}: {}",
                String::from_utf8_lossy(&output.stdout).trim()
            ),
            Ok(output) => eprintln!(
                "logs: copying to {name} failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
            Err(error) => eprintln!("logs: cannot run {HELPER}: {error}"),
        }
    }
}

/// Returns the name of the folder written to the drive.
#[tauri::command]
pub async fn export_logs(drive: String) -> Result<String, String> {
    if !valid_drive(&drive) {
        return Err(format!("invalid drive name: {drive}"));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let output = Command::new("sudo")
            .args(["--non-interactive", HELPER, &drive])
            .output()
            .map_err(|e| format!("cannot run {HELPER}: {e}"))?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
        } else {
            let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
            Err(if message.is_empty() {
                format!("{HELPER} failed ({})", output.status)
            } else {
                message
            })
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_drive_names_pass() {
        assert!(valid_drive("sdb1"));
        assert!(valid_drive("nvme0n1p2"));
        for bad in ["", "../sdb1", "sdb1/..", "a b", "-o", &"x".repeat(65)] {
            assert!(!valid_drive(bad), "{bad}");
        }
    }
}
