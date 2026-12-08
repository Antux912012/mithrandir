use std::path::Path;
use serde::{Deserialize, Serialize};
use crate::backend::host_bridge::HostBridge;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubvolumeTarget {
    Root,
    Home,
}

impl SubvolumeTarget {
    pub fn mount_point(self) -> &'static str {
        match self {
            SubvolumeTarget::Root => "/",
            SubvolumeTarget::Home => "/home",
        }
    }

    pub fn snapshot_dir(self) -> &'static str {
        match self {
            SubvolumeTarget::Root => "/.snapshots",
            SubvolumeTarget::Home => "/home/.snapshots",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BtrfsSnapshot {
    pub id: String,
    pub path: String,
    pub timestamp: String,
    pub read_only: bool,
    pub uuid: Option<String>,
    pub target: Option<SubvolumeTarget>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetentionPolicy {
    pub keep_last: usize,
    pub prefix: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BtrfsHealth {
    pub df_summary: String,
    pub scrub_status: String,
}

pub struct BtrfsManager;

impl BtrfsManager {
    pub fn is_btrfs_available() -> bool {
        Self::is_btrfs_path("/")
    }

    pub fn is_btrfs_path(path: &str) -> bool {
        if let Ok((0, stdout, _)) = HostBridge::run_command("findmnt", &["-T", path, "-n", "-o", "FSTYPE"]) {
            return stdout.trim().eq_ignore_ascii_case("btrfs");
        }
        false
    }

    pub fn list_snapshots() -> Vec<BtrfsSnapshot> {
        let mut list = Vec::new();
        let output = HostBridge::run_command("btrfs", &["subvolume", "list", "-u", "/"])
            .ok()
            .filter(|(c, out, _)| *c == 0 && !out.trim().is_empty())
            .or_else(|| {
                HostBridge::run_command("btrfs", &["subvolume", "list", "/"])
                    .ok()
                    .filter(|(c, _, _)| *c == 0)
            });

        if let Some((_, stdout, _)) = output {
            for line in stdout.lines() {
                if !line.contains("path ") {
                    continue;
                }
                let parts: Vec<&str> = line.split_whitespace().collect();
                let id = parts.get(1).unwrap_or(&"?").to_string();
                let uuid = parts
                    .windows(2)
                    .find(|w| w[0] == "uuid")
                    .map(|w| w[1].to_string());
                let path = parts
                    .split(|&p| p == "path")
                    .nth(1)
                    .map(|rest| rest.join(" "))
                    .unwrap_or_default();
                if path.is_empty() {
                    continue;
                }
                let target = if path.contains("home") {
                    Some(SubvolumeTarget::Home)
                } else {
                    Some(SubvolumeTarget::Root)
                };
                let full_path = Self::resolve_snapshot_fs_path(&path);
                let read_only = Self::is_subvolume_readonly(&full_path);

                list.push(BtrfsSnapshot {
                    id,
                    path,
                    timestamp: if read_only {
                        "Read-Only Snapshot".to_string()
                    } else {
                        "Read-Write Subvolume".to_string()
                    },
                    read_only,
                    uuid,
                    target,
                });
            }
        }
        list.sort_by(|a, b| b.path.cmp(&a.path));
        list
    }

    pub fn resolve_snapshot_fs_path(subvol_path: &str) -> String {
        if subvol_path.starts_with('/') {
            return subvol_path.to_string();
        }
        let stripped = subvol_path
            .strip_prefix("@/")
            .or_else(|| subvol_path.strip_prefix("@home/"))
            .unwrap_or(subvol_path);
        if subvol_path.starts_with("@home/") {
            format!("/home/{}", stripped)
        } else {
            format!("/{}", stripped)
        }
    }

    fn is_subvolume_readonly(fs_path: &str) -> bool {
        if let Ok((0, stdout, _)) = HostBridge::run_command("btrfs", &["property", "get", "-ts", fs_path, "ro"]) {
            return stdout.contains("ro=true");
        }
        false
    }

    pub fn is_valid_snapshot_name(name: &str) -> bool {
        !name.is_empty()
            && name.len() <= 128
            && !name.starts_with('-')
            && !name.contains("..")
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    }

    pub fn create_snapshot(name: &str) -> Result<(), String> {
        Self::create_snapshot_with_opts(SubvolumeTarget::Root, name, true)
    }

    pub fn create_snapshot_with_opts(
        target: SubvolumeTarget,
        name: &str,
        read_only: bool,
    ) -> Result<(), String> {
        let trimmed = name.trim();
        if !Self::is_valid_snapshot_name(trimmed) {
            return Err("Invalid snapshot name: use only letters, digits, '.', '-', or '_'".to_string());
        }
        let snap_dir = target.snapshot_dir();
        if !Path::new(snap_dir).exists() {
            let (code, _, stderr) = HostBridge::run_privileged(&["mkdir", "-p", snap_dir])?;
            if code != 0 {
                return Err(format!("Failed to create {}: {}", snap_dir, stderr.trim()));
            }
        }
        let snap_path = format!("{}/{}", snap_dir, trimmed);
        let src = target.mount_point();
        let (code, _, stderr) = if read_only {
            HostBridge::run_privileged(&["btrfs", "subvolume", "snapshot", "-r", src, &snap_path])?
        } else {
            HostBridge::run_privileged(&["btrfs", "subvolume", "snapshot", src, &snap_path])?
        };
        if code == 0 {
            Ok(())
        } else {
            Err(format!(
                "Snapshot creation failed with exit code {}: {}",
                code,
                stderr.trim()
            ))
        }
    }

    pub fn delete_snapshot(subvol_path: &str) -> Result<(), String> {
        let fs_path = Self::resolve_snapshot_fs_path(subvol_path);
        let protected = ["/", "/@", "/@home", "/home", "/.snapshots", "/home/.snapshots"];
        if protected.contains(&fs_path.as_str()) || !fs_path.contains(".snapshots/") {
            return Err(format!("Refusing to delete non-snapshot subvolume: {}", fs_path));
        }
        if let Ok((0, out, _)) = HostBridge::run_command("findmnt", &["-n", "-o", "TARGET", &fs_path]) {
            if !out.trim().is_empty() {
                return Err(format!("Refusing to delete mounted subvolume: {}", fs_path));
            }
        }
        let (code, _, stderr) = HostBridge::run_privileged(&["btrfs", "subvolume", "delete", &fs_path])?;
        if code == 0 {
            Ok(())
        } else {
            Err(format!("Failed to delete snapshot {}: {}", fs_path, stderr.trim()))
        }
    }

    pub fn prune_snapshots(policy: &RetentionPolicy) -> Result<usize, String> {
        if policy.prefix.is_empty() {
            return Err("Retention prefix must not be empty".to_string());
        }
        let mut matching: Vec<BtrfsSnapshot> = Self::list_snapshots()
            .into_iter()
            .filter(|s| {
                Path::new(&s.path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(&policy.prefix))
            })
            .collect();
        matching.sort_by(|a, b| b.path.cmp(&a.path));
        let mut deleted = 0usize;
        for snap in matching.into_iter().skip(policy.keep_last) {
            Self::delete_snapshot(&snap.path)?;
            deleted += 1;
        }
        Ok(deleted)
    }

    pub fn send_snapshot(
        snap_fs_path: &str,
        dest_dir: &str,
        parent_snap_fs_path: Option<&str>,
    ) -> Result<(), String> {
        let dest = dest_dir.trim();
        if dest.is_empty() || dest.starts_with('-') || !Path::new(dest).is_dir() {
            return Err("Invalid Btrfs backup destination directory".to_string());
        }
        if !Self::is_btrfs_path(dest) {
            return Err(format!("Destination '{}' is not a Btrfs filesystem", dest));
        }
        let resolved = Self::resolve_snapshot_fs_path(snap_fs_path);
        if !Self::is_subvolume_readonly(&resolved) {
            return Err("btrfs send requires a Read-Only snapshot".to_string());
        }

        if let Some(parent) = parent_snap_fs_path {
            let parent_res = Self::resolve_snapshot_fs_path(parent);
            HostBridge::run_privileged_pipeline(
                &["btrfs", "send", "-p", &parent_res, &resolved],
                &["btrfs", "receive", dest],
            )
        } else {
            HostBridge::run_privileged_pipeline(
                &["btrfs", "send", &resolved],
                &["btrfs", "receive", dest],
            )
        }
    }

    pub fn health_status() -> BtrfsHealth {
        let df_summary = HostBridge::run_command("btrfs", &["filesystem", "df", "/"])
            .ok()
            .filter(|(c, _, _)| *c == 0)
            .map(|(_, out, _)| out.trim().to_string())
            .unwrap_or_else(|| "Btrfs df unavailable".to_string());

        let scrub_status = HostBridge::run_command("btrfs", &["scrub", "status", "/"])
            .ok()
            .filter(|(c, _, _)| *c == 0)
            .map(|(_, out, _)| out.trim().to_string())
            .unwrap_or_else(|| "Scrub status unavailable (may require privileges)".to_string());

        BtrfsHealth {
            df_summary,
            scrub_status,
        }
    }

    pub fn run_scrub() -> Result<String, String> {
        let (code, stdout, stderr) = HostBridge::run_privileged(&["btrfs", "scrub", "start", "-B", "/"])?;
        if code == 0 {
            Ok(stdout.trim().to_string())
        } else {
            Err(format!("Btrfs scrub failed ({}): {}", code, stderr.trim()))
        }
    }
}
