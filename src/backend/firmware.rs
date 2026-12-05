use serde::{Deserialize, Serialize};
use crate::backend::host_bridge::HostBridge;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirmwareDevice {
    pub name: String,
    pub vendor: String,
    pub version: String,
    pub updatable: bool,
    pub needs_reboot: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirmwareUpdate {
    pub device_name: String,
    pub current_version: String,
    pub new_version: String,
    pub summary: String,
}

pub struct FirmwareManager;

impl FirmwareManager {
    pub fn is_fwupd_available() -> bool {
        HostBridge::run_command("which", &["fwupdmgr"])
            .ok()
            .is_some_and(|(c, out, _)| c == 0 && !out.trim().is_empty())
    }

    pub fn parse_devices_json(json_str: &str) -> Vec<FirmwareDevice> {
        let mut out = Vec::new();
        let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) else {
            return out;
        };
        let Some(devices) = val.get("Devices").and_then(|d| d.as_array()) else {
            return out;
        };
        for dev in devices {
            let name = dev["Name"].as_str().unwrap_or("Unknown Device").to_string();
            let vendor = dev["Vendor"].as_str().unwrap_or("-").to_string();
            let version = dev["Version"].as_str().unwrap_or("-").to_string();
            let flags = dev["Flags"].as_array();
            let has_flag = |flag: &str| {
                flags.is_some_and(|arr| arr.iter().any(|f| f.as_str() == Some(flag)))
            };
            out.push(FirmwareDevice {
                name,
                vendor,
                version,
                updatable: has_flag("updatable") || has_flag("updatable-hidden"),
                needs_reboot: has_flag("needs-reboot"),
            });
        }
        out
    }

    pub fn parse_updates_json(json_str: &str) -> Vec<FirmwareUpdate> {
        let mut out = Vec::new();
        let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) else {
            return out;
        };
        let Some(devices) = val.get("Devices").and_then(|d| d.as_array()) else {
            return out;
        };
        for dev in devices {
            let device_name = dev["Name"].as_str().unwrap_or("Unknown Device").to_string();
            let current_version = dev["Version"].as_str().unwrap_or("-").to_string();
            if let Some(releases) = dev["Releases"].as_array() {
                if let Some(latest) = releases.first() {
                    let new_version = latest["Version"].as_str().unwrap_or("-").to_string();
                    let summary = latest["Summary"]
                        .as_str()
                        .unwrap_or("Firmware update available")
                        .to_string();
                    out.push(FirmwareUpdate {
                        device_name,
                        current_version,
                        new_version,
                        summary,
                    });
                }
            }
        }
        out
    }

    pub fn list_devices() -> Vec<FirmwareDevice> {
        if let Ok((0, stdout, _)) = HostBridge::run_command("fwupdmgr", &["get-devices", "--json"]) {
            Self::parse_devices_json(&stdout)
        } else {
            Vec::new()
        }
    }

    pub fn list_updates() -> Vec<FirmwareUpdate> {
        if let Ok((code, stdout, _)) = HostBridge::run_command("fwupdmgr", &["get-updates", "--json"]) {
            if code == 0 || code == 2 {
                return Self::parse_updates_json(&stdout);
            }
        }
        Vec::new()
    }

    pub fn refresh_metadata() -> Result<String, String> {
        let (code, _, err) = HostBridge::run_privileged(&["fwupdmgr", "refresh", "--force"])?;
        if code == 0 || code == 2 {
            Ok("Firmware metadata refreshed (LVFS)".to_string())
        } else {
            Err(format!("fwupdmgr refresh failed ({}): {}", code, err.trim()))
        }
    }

    pub fn install_updates() -> Result<String, String> {
        let (code, _, err) = HostBridge::run_privileged(&["fwupdmgr", "update", "-y"])?;
        if code == 0 || code == 2 {
            Ok("Firmware updates applied. Reboot if prompted.".to_string())
        } else {
            Err(format!("fwupdmgr update failed ({}): {}", code, err.trim()))
        }
    }

    pub fn reboot_to_uefi() -> Result<String, String> {
        let (code, _, err) =
            HostBridge::run_privileged(&["systemctl", "reboot", "--firmware-setup"])?;
        if code == 0 {
            Ok("Rebooting into BIOS / UEFI Firmware Setup...".to_string())
        } else {
            Err(format!(
                "Failed to reboot into UEFI setup ({}): {}",
                code,
                err.trim()
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::FirmwareManager;

    #[test]
    fn parses_fwupd_devices_and_updates() {
        let dev_json = r#"{"Devices":[{"Name":"System Firmware","Vendor":"LENOVO","Version":"1.24","Flags":["updatable","needs-reboot"]}]}"#;
        let devs = FirmwareManager::parse_devices_json(dev_json);
        assert_eq!(devs.len(), 1);
        assert!(devs[0].updatable);
        assert!(devs[0].needs_reboot);

        let upd_json = r#"{"Devices":[{"Name":"System Firmware","Version":"1.24","Releases":[{"Version":"1.25","Summary":"Security fixes"}]}]}"#;
        let upds = FirmwareManager::parse_updates_json(upd_json);
        assert_eq!(upds.len(), 1);
        assert_eq!(upds[0].new_version, "1.25");
    }
}
