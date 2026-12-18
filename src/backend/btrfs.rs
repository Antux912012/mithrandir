use serde::{Deserialize, Serialize};
use crate::backend::host_bridge::HostBridge;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BtrfsSnapshot {
    pub id: String,
    pub path: String,
    pub timestamp: String,
}

pub struct BtrfsManager;

impl BtrfsManager {
    pub fn is_btrfs_available() -> bool {
        if let Ok((code, stdout, _)) = HostBridge::run_command("findmnt", &["-n", "-o", "FSTYPE", "/"]) {
            if code == 0 {
                return stdout.trim().to_lowercase() == "btrfs";
            }
        }
        false
    }

    pub fn parse_subvolume_list(stdout: &str) -> Vec<BtrfsSnapshot> {
        let mut list = Vec::new();
        for line in stdout.lines() {
            // e.g. ID 256 gen 1234 top level 5 path @snapshots/2026-10-13
            if line.contains("path") {
                let parts: Vec<&str> = line.split_whitespace().collect();
                let id = parts.get(1).unwrap_or(&"?").to_string();
                let path = parts.last().unwrap_or(&"").to_string();
                list.push(BtrfsSnapshot {
                    id,
                    path,
                    timestamp: "Local Subvolume".to_string(),
                });
            }
        }
        list
    }

    pub fn list_snapshots() -> Vec<BtrfsSnapshot> {
        if let Ok((code, stdout, _)) = HostBridge::run_command("btrfs", &["subvolume", "list", "/"]) {
            if code == 0 {
                return Self::parse_subvolume_list(&stdout);
            }
        }
        let mut fallback = Vec::new();
        if let Ok(entries) = std::fs::read_dir("/.snapshots") {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.starts_with('.') {
                    fallback.push(BtrfsSnapshot {
                        id: "-".to_string(),
                        path: format!(".snapshots/{}", name),
                        timestamp: "Local Snapshot".to_string(),
                    });
                }
            }
        }
        fallback
    }

    pub fn list_snapshots_privileged() -> Result<Vec<BtrfsSnapshot>, String> {
        let (code, stdout, stderr) = HostBridge::run_privileged(&["btrfs", "subvolume", "list", "/"])?;
        if code == 0 {
            Ok(Self::parse_subvolume_list(&stdout))
        } else {
            Err(format!("Failed to list snapshots (exit {}): {}", code, stderr.trim()))
        }
    }

    pub fn is_valid_snapshot_name(name: &str) -> bool {
        !name.is_empty()
            && name != "."
            && !name.starts_with('.')
            && !name.starts_with('-')
            && !name.contains("..")
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    }

    pub fn create_snapshot(name: &str) -> Result<(), String> {
        let trimmed = name.trim();
        if !Self::is_valid_snapshot_name(trimmed) {
            return Err("Invalid snapshot name: use only letters, digits, '.', '-', or '_' (cannot start with '.' or '-')".to_string());
        }
        let (mk_code, _, mk_err) = HostBridge::run_privileged(&["mkdir", "-p", "/.snapshots"])?;
        if mk_code != 0 {
            return Err(format!("Failed to ensure /.snapshots directory (exit {}): {}", mk_code, mk_err.trim()));
        }
        let snap_path = format!("/.snapshots/{}", trimmed);
        let (code, _, stderr) = HostBridge::run_privileged(&["btrfs", "subvolume", "snapshot", "-r", "/", &snap_path])?;
        if code == 0 {
            Ok(())
        } else {
            Err(format!("Snapshot creation failed with exit code {}: {}", code, stderr.trim()))
        }
    }
}
