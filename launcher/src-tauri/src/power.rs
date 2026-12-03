//! Shut down and restart. logind and polkit allow this for the user of the
//! active local session, so no sudo is involved.

use std::process::Command;

fn systemctl_verb(action: &str) -> Option<&'static str> {
    match action {
        "shutdown" => Some("poweroff"),
        "restart" => Some("reboot"),
        _ => None,
    }
}

#[tauri::command]
pub async fn power(action: String) -> Result<(), String> {
    let verb = systemctl_verb(&action).ok_or_else(|| format!("unknown power action: {action}"))?;
    let output = Command::new("systemctl")
        .args(["--no-ask-password", verb])
        .output()
        .map_err(|error| format!("cannot run systemctl: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_actions_reach_systemctl() {
        assert_eq!(systemctl_verb("shutdown"), Some("poweroff"));
        assert_eq!(systemctl_verb("restart"), Some("reboot"));
        assert_eq!(systemctl_verb("rescue"), None);
    }
}
