use serde::{Deserialize, Serialize};
use std::path::Path;
use crate::backend::host_bridge::{HostBridge, TempSecretFile};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackupEngine {
    RsyncLinkDest,
    Restic,
    Borg,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LvmVolumeInfo {
    pub vg_name: String,
    pub lv_name: String,
    pub dev_path: String,
    pub vg_free_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupCapabilities {
    pub has_rsync: bool,
    pub has_restic: bool,
    pub has_borg: bool,
    pub has_rclone: bool,
    pub has_lvcreate: bool,
    pub root_fstype: String,
    pub home_fstype: String,
    pub root_lvm: Option<LvmVolumeInfo>,
    pub home_lvm: Option<LvmVolumeInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalBackupJob {
    pub source_path: String,
    pub dest_dir: String,
    pub engine: BackupEngine,
    pub use_lvm_snapshot: bool,
    pub excludes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CloudProvider {
    AwsS3,
    CloudflareR2,
    Minio,
    BackblazeB2,
    RcloneRemote,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudTargetConfig {
    pub provider: CloudProvider,
    pub endpoint: Option<String>,
    pub region: Option<String>,
    pub bucket_or_remote: String,
    pub prefix: String,
    pub allow_insecure_http: bool,
}

/// Ephemeral secrets held only in memory (intentionally no Serialize or Debug).
pub struct CloudSecrets {
    pub access_key: String,
    pub secret_key: String,
    pub repo_password: String,
}

struct LvmSnapshotGuard {
    snap_dev: String,
    mount_dir: String,
}

impl Drop for LvmSnapshotGuard {
    fn drop(&mut self) {
        let _ = HostBridge::run_privileged(&["umount", &self.mount_dir]);
        let _ = HostBridge::run_privileged(&["lvremove", "-f", &self.snap_dev]);
        let _ = std::fs::remove_dir(&self.mount_dir);
    }
}

pub struct BackupManager;

impl BackupManager {
    pub fn is_safe_path_arg(p: &str) -> bool {
        let t = p.trim();
        !t.is_empty()
            && !t.starts_with('-')
            && !t.chars().any(|c| c.is_control())
    }

    pub fn is_safe_token(s: &str) -> bool {
        let t = s.trim();
        !t.is_empty()
            && !t.starts_with('-')
            && !t.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '?' | '#'))
    }

    pub fn detect_fstype(path: &str) -> String {
        HostBridge::run_command("findmnt", &["-T", path, "-n", "-o", "FSTYPE"])
            .ok()
            .filter(|(c, _, _)| *c == 0)
            .map(|(_, out, _)| out.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "unknown".to_string())
    }

    pub fn detect_lvm_volume(mount_point: &str) -> Option<LvmVolumeInfo> {
        let (0, src_out, _) =
            HostBridge::run_command("findmnt", &["-n", "-o", "SOURCE", mount_point]).ok()?
        else {
            return None;
        };
        let dev = src_out.trim().to_string();
        if dev.is_empty() || (!dev.starts_with("/dev/mapper/") && !dev.starts_with("/dev/")) {
            return None;
        }
        let (0, lvs_out, _) = HostBridge::run_command(
            "lvs",
            &[
                "--noheadings",
                "--units",
                "b",
                "--nosuffix",
                "-o",
                "vg_name,lv_name,vg_free",
                &dev,
            ],
        )
        .ok()?
        else {
            return None;
        };
        let parts: Vec<&str> = lvs_out.split_whitespace().collect();
        if parts.len() >= 3 {
            let vg_name = parts[0].to_string();
            let lv_name = parts[1].to_string();
            let vg_free_bytes = parts[2].parse::<u64>().unwrap_or(0);
            return Some(LvmVolumeInfo {
                vg_name,
                lv_name,
                dev_path: dev,
                vg_free_bytes,
            });
        }
        None
    }

    pub fn detect_capabilities() -> BackupCapabilities {
        BackupCapabilities {
            has_rsync: HostBridge::which("rsync").is_some(),
            has_restic: HostBridge::which("restic").is_some(),
            has_borg: HostBridge::which("borg").is_some(),
            has_rclone: HostBridge::which("rclone").is_some(),
            has_lvcreate: HostBridge::which("lvcreate").is_some(),
            root_fstype: Self::detect_fstype("/"),
            home_fstype: Self::detect_fstype("/home"),
            root_lvm: Self::detect_lvm_volume("/"),
            home_lvm: Self::detect_lvm_volume("/home"),
        }
    }

    fn default_system_excludes() -> Vec<&'static str> {
        vec![
            "/dev/*",
            "/proc/*",
            "/sys/*",
            "/tmp/*",
            "/run/*",
            "/mnt/*",
            "/media/*",
            "/lost+found",
        ]
    }

    fn create_lvm_ro_snapshot(source_path: &str) -> Result<LvmSnapshotGuard, String> {
        let lvm = Self::detect_lvm_volume(source_path)
            .ok_or_else(|| format!("{} is not backed by an LVM2 logical volume", source_path))?;
        if lvm.vg_free_bytes < 1_073_741_824 {
            return Err("Insufficient free space in LVM volume group (< 1 GiB) for snapshot".to_string());
        }
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let snap_name = format!("mithrandir_snap_{}", ts);
        let lv_target = format!("{}/{}", lvm.vg_name, lvm.lv_name);
        let (code, _, err) =
            HostBridge::run_privileged(&["lvcreate", "-s", "-n", &snap_name, "-L", "2G", &lv_target])?;
        if code != 0 {
            return Err(format!("lvcreate snapshot failed: {}", err.trim()));
        }

        let snap_dev = format!("/dev/{}/{}", lvm.vg_name, snap_name);
        let mount_dir = format!("/tmp/mithrandir_lvm_mnt_{}", ts);
        std::fs::create_dir_all(&mount_dir).map_err(|e| e.to_string())?;

        let fstype = Self::detect_fstype(source_path);
        let mount_opts = if fstype.eq_ignore_ascii_case("xfs") {
            "ro,nouuid"
        } else {
            "ro"
        };
        let (mcode, _, merr) =
            HostBridge::run_privileged(&["mount", "-o", mount_opts, &snap_dev, &mount_dir])?;
        if mcode != 0 {
            let _ = HostBridge::run_privileged(&["lvremove", "-f", &snap_dev]);
            let _ = std::fs::remove_dir(&mount_dir);
            return Err(format!("Failed to mount LVM snapshot: {}", merr.trim()));
        }

        Ok(LvmSnapshotGuard { snap_dev, mount_dir })
    }

    pub fn run_local_backup(job: &LocalBackupJob, password: Option<&str>) -> Result<String, String> {
        if !Self::is_safe_path_arg(&job.source_path) || !Self::is_safe_path_arg(&job.dest_dir) {
            return Err("Invalid source or destination path".to_string());
        }
        let src_p = Path::new(job.source_path.trim());
        let dst_p = Path::new(job.dest_dir.trim());
        if !src_p.exists() {
            return Err(format!("Source path does not exist: {}", job.source_path));
        }
        if let (Ok(sc), Ok(dc)) = (src_p.canonicalize(), dst_p.canonicalize()) {
            if dc == sc || (dc.starts_with(&sc) && sc != Path::new("/")) {
                return Err("Destination cannot be inside source directory".to_string());
            }
        }
        std::fs::create_dir_all(dst_p).map_err(|e| format!("Failed to create destination: {}", e))?;

        let _lvm_guard = if job.use_lvm_snapshot {
            Some(Self::create_lvm_ro_snapshot(job.source_path.trim())?)
        } else {
            None
        };
        let effective_src = _lvm_guard
            .as_ref()
            .map(|g| g.mount_dir.as_str())
            .unwrap_or(job.source_path.trim());

        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        match job.engine {
            BackupEngine::RsyncLinkDest => {
                let dest_fs = Self::detect_fstype(job.dest_dir.trim());
                if matches!(dest_fs.to_lowercase().as_str(), "vfat" | "exfat" | "ntfs" | "fuseblk") {
                    return Err(format!(
                        "Incremental rsync --link-dest requires a POSIX filesystem (ext4/btrfs/xfs), found '{}'",
                        dest_fs
                    ));
                }
                let src_slash = format!("{}/", effective_src.trim_end_matches('/'));
                let incomplete = dst_p.join(format!("{}.incomplete", ts));
                let final_dir = dst_p.join(format!("{}", ts));
                let latest_link = dst_p.join("latest");

                let mut args: Vec<String> = vec![
                    "-aHAX".to_string(),
                    "--numeric-ids".to_string(),
                    "--one-file-system".to_string(),
                    "--delete".to_string(),
                ];
                if latest_link.exists() {
                    if let Ok(prev_target) = std::fs::canonicalize(&latest_link) {
                        args.push(format!("--link-dest={}", prev_target.to_string_lossy()));
                    }
                }
                for ex in Self::default_system_excludes() {
                    args.push(format!("--exclude={}", ex));
                }
                for ex in &job.excludes {
                    if !ex.trim().is_empty() && !ex.starts_with('-') {
                        args.push(format!("--exclude={}", ex.trim()));
                    }
                }
                args.push(src_slash);
                args.push(incomplete.to_string_lossy().to_string());

                let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
                let (code, _, stderr) = if job.source_path.trim() == "/" {
                    let mut full = vec!["rsync"];
                    full.extend_from_slice(&arg_refs);
                    HostBridge::run_privileged(&full)?
                } else {
                    HostBridge::run_command("rsync", &arg_refs)?
                };
                if code != 0 && code != 24 {
                    return Err(format!("rsync backup failed ({}): {}", code, stderr.trim()));
                }
                std::fs::rename(&incomplete, &final_dir)
                    .map_err(|e| format!("Failed to finalize backup directory: {}", e))?;
                #[cfg(unix)]
                {
                    let _ = std::fs::remove_file(&latest_link);
                    let _ = std::os::unix::fs::symlink(&final_dir, &latest_link);
                }
                Ok(format!("Incremental EXT4/POSIX backup saved to {}", final_dir.display()))
            }
            BackupEngine::Restic => {
                let pw = password.unwrap_or("").trim();
                if pw.is_empty() {
                    return Err("Restic repository password is required".to_string());
                }
                let pw_file = TempSecretFile::create("mithrandir-restic", pw)?;
                let pw_path = pw_file.path().to_string_lossy().to_string();
                let repo = dst_p.to_string_lossy().to_string();

                let (cat_code, _, _) = HostBridge::run_command(
                    "restic",
                    &["-r", &repo, "--password-file", &pw_path, "cat", "config"],
                )?;
                if cat_code != 0 {
                    let (ic, _, ierr) = HostBridge::run_command(
                        "restic",
                        &["-r", &repo, "--password-file", &pw_path, "init"],
                    )?;
                    if ic != 0 {
                        return Err(format!("restic init failed: {}", ierr.trim()));
                    }
                }

                let mut args = vec![
                    "-r".to_string(),
                    repo,
                    "--password-file".to_string(),
                    pw_path,
                    "backup".to_string(),
                    effective_src.to_string(),
                    "--one-file-system".to_string(),
                ];
                for ex in Self::default_system_excludes() {
                    args.push(format!("--exclude={}", ex));
                }
                let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
                let (code, _, stderr) = HostBridge::run_command("restic", &refs)?;
                if code != 0 {
                    return Err(format!("restic backup failed ({}): {}", code, stderr.trim()));
                }
                Ok(format!("Restic encrypted snapshot created in {}", dst_p.display()))
            }
            BackupEngine::Borg => {
                let pw = password.unwrap_or("").trim();
                if pw.is_empty() {
                    return Err("Borg passphrase is required".to_string());
                }
                let repo = dst_p.to_string_lossy().to_string();
                let envs = [("BORG_PASSPHRASE", pw)];
                let (ic, _, _) = HostBridge::run_command_with_env("borg", &["info", &repo], &envs)?;
                if ic != 0 {
                    let (init_c, _, init_err) = HostBridge::run_command_with_env(
                        "borg",
                        &["init", "--encryption=repokey-blake2", &repo],
                        &envs,
                    )?;
                    if init_c != 0 {
                        return Err(format!("borg init failed: {}", init_err.trim()));
                    }
                }
                let archive = format!("{}::mithrandir-{}", repo, ts);
                let (bc, _, berr) = HostBridge::run_command_with_env(
                    "borg",
                    &["create", "--one-file-system", &archive, effective_src],
                    &envs,
                )?;
                if bc != 0 {
                    return Err(format!("borg create failed ({}): {}", bc, berr.trim()));
                }
                Ok(format!("Borg archive {} created", archive))
            }
        }
    }

    pub fn validate_cloud_config(cfg: &CloudTargetConfig) -> Result<(), String> {
        if !Self::is_safe_token(&cfg.bucket_or_remote) {
            return Err("Invalid bucket or rclone remote name".to_string());
        }
        if !cfg.prefix.trim().is_empty() && !Self::is_safe_token(&cfg.prefix) {
            return Err("Invalid prefix path".to_string());
        }
        if let Some(ref ep) = cfg.endpoint {
            let t = ep.trim();
            if !t.is_empty() {
                if !Self::is_safe_token(t) {
                    return Err("Invalid endpoint URL".to_string());
                }
                let is_https = t.starts_with("https://");
                let is_http_minio = cfg.provider == CloudProvider::Minio
                    && cfg.allow_insecure_http
                    && t.starts_with("http://");
                if !is_https && !is_http_minio {
                    return Err("Cloud endpoint must use https:// (http:// is only allowed for local MinIO)".to_string());
                }
            }
        } else if matches!(cfg.provider, CloudProvider::CloudflareR2 | CloudProvider::Minio) {
            return Err("Endpoint URL is required for Cloudflare R2 and MinIO".to_string());
        }
        Ok(())
    }

    pub fn build_restic_repo_uri(cfg: &CloudTargetConfig) -> Result<String, String> {
        Self::validate_cloud_config(cfg)?;
        let bucket = cfg.bucket_or_remote.trim().trim_matches('/');
        let prefix = cfg.prefix.trim().trim_matches('/');
        let path_part = if prefix.is_empty() {
            bucket.to_string()
        } else {
            format!("{}/{}", bucket, prefix)
        };

        match cfg.provider {
            CloudProvider::AwsS3 => {
                let ep = cfg
                    .endpoint
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("https://s3.amazonaws.com");
                Ok(format!("s3:{}/{}", ep.trim_end_matches('/'), path_part))
            }
            CloudProvider::CloudflareR2 | CloudProvider::Minio => {
                let ep = cfg
                    .endpoint
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "Endpoint URL is required".to_string())?;
                Ok(format!("s3:{}/{}", ep.trim_end_matches('/'), path_part))
            }
            CloudProvider::BackblazeB2 => {
                if prefix.is_empty() {
                    Ok(format!("b2:{}", bucket))
                } else {
                    Ok(format!("b2:{}:{}", bucket, prefix))
                }
            }
            CloudProvider::RcloneRemote => {
                let remote = bucket.trim_end_matches(':');
                Ok(format!("rclone:{}:{}", remote, prefix))
            }
        }
    }

    pub fn list_rclone_remotes() -> Vec<String> {
        HostBridge::run_command("rclone", &["listremotes"])
            .ok()
            .filter(|(c, _, _)| *c == 0)
            .map(|(_, out, _)| {
                out.lines()
                    .map(|l| l.trim().trim_end_matches(':').to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn build_cloud_env<'a>(cfg: &'a CloudTargetConfig, secrets: &'a CloudSecrets) -> Vec<(&'static str, &'a str)> {
        let mut envs: Vec<(&'static str, &'a str)> = Vec::new();
        match cfg.provider {
            CloudProvider::AwsS3 | CloudProvider::CloudflareR2 | CloudProvider::Minio => {
                if !secrets.access_key.trim().is_empty() {
                    envs.push(("AWS_ACCESS_KEY_ID", secrets.access_key.trim()));
                }
                if !secrets.secret_key.trim().is_empty() {
                    envs.push(("AWS_SECRET_ACCESS_KEY", secrets.secret_key.trim()));
                }
                if let Some(ref reg) = cfg.region {
                    if !reg.trim().is_empty() {
                        envs.push(("AWS_DEFAULT_REGION", reg.trim()));
                    }
                }
            }
            CloudProvider::BackblazeB2 => {
                if !secrets.access_key.trim().is_empty() {
                    envs.push(("B2_ACCOUNT_ID", secrets.access_key.trim()));
                }
                if !secrets.secret_key.trim().is_empty() {
                    envs.push(("B2_ACCOUNT_KEY", secrets.secret_key.trim()));
                }
            }
            CloudProvider::RcloneRemote => {}
        }
        envs
    }

    pub fn run_cloud_backup(
        cfg: &CloudTargetConfig,
        secrets: &CloudSecrets,
        source_path: &str,
    ) -> Result<String, String> {
        if !Self::is_safe_path_arg(source_path) || !Path::new(source_path.trim()).exists() {
            return Err("Invalid or missing backup source path".to_string());
        }
        if secrets.repo_password.trim().is_empty() {
            return Err("Repository encryption password is required".to_string());
        }
        let repo = Self::build_restic_repo_uri(cfg)?;
        let pw_file = TempSecretFile::create("mithrandir-cloud-pw", secrets.repo_password.trim())?;
        let pw_path = pw_file.path().to_string_lossy().to_string();
        let envs = Self::build_cloud_env(cfg, secrets);

        let (cat_c, _, _) = HostBridge::run_command_with_env(
            "restic",
            &["-r", &repo, "--password-file", &pw_path, "cat", "config"],
            &envs,
        )?;
        if cat_c != 0 {
            let (ic, _, ierr) = HostBridge::run_command_with_env(
                "restic",
                &["-r", &repo, "--password-file", &pw_path, "init"],
                &envs,
            )?;
            if ic != 0 {
                return Err(format!("Cloud repo init failed: {}", ierr.trim()));
            }
        }

        let (bc, out, berr) = HostBridge::run_command_with_env(
            "restic",
            &[
                "-r",
                &repo,
                "--password-file",
                &pw_path,
                "backup",
                source_path.trim(),
                "--one-file-system",
            ],
            &envs,
        )?;
        if bc != 0 {
            return Err(format!("Cloud backup failed ({}): {}", bc, berr.trim()));
        }
        Ok(format!(
            "Cloud backup completed to {} ({})",
            repo,
            out.lines().last().unwrap_or("ok").trim()
        ))
    }

    pub fn list_cloud_snapshots(
        cfg: &CloudTargetConfig,
        secrets: &CloudSecrets,
    ) -> Result<String, String> {
        if secrets.repo_password.trim().is_empty() {
            return Err("Repository encryption password is required".to_string());
        }
        let repo = Self::build_restic_repo_uri(cfg)?;
        let pw_file = TempSecretFile::create("mithrandir-cloud-ls", secrets.repo_password.trim())?;
        let pw_path = pw_file.path().to_string_lossy().to_string();
        let envs = Self::build_cloud_env(cfg, secrets);

        let (code, stdout, stderr) = HostBridge::run_command_with_env(
            "restic",
            &["-r", &repo, "--password-file", &pw_path, "snapshots", "--compact"],
            &envs,
        )?;
        if code == 0 {
            Ok(stdout.trim().to_string())
        } else {
            Err(format!("Failed to list cloud snapshots ({}): {}", code, stderr.trim()))
        }
    }

    pub fn unlock_cloud_repo(
        cfg: &CloudTargetConfig,
        secrets: &CloudSecrets,
    ) -> Result<String, String> {
        if secrets.repo_password.trim().is_empty() {
            return Err("Repository encryption password is required".to_string());
        }
        let repo = Self::build_restic_repo_uri(cfg)?;
        let pw_file = TempSecretFile::create("mithrandir-cloud-ul", secrets.repo_password.trim())?;
        let pw_path = pw_file.path().to_string_lossy().to_string();
        let envs = Self::build_cloud_env(cfg, secrets);

        let (code, _, stderr) = HostBridge::run_command_with_env(
            "restic",
            &["-r", &repo, "--password-file", &pw_path, "unlock"],
            &envs,
        )?;
        if code == 0 {
            Ok("Cloud repository lock cleared".to_string())
        } else {
            Err(format!("Unlock failed ({}): {}", code, stderr.trim()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BackupManager, CloudProvider, CloudTargetConfig};

    #[test]
    fn builds_s3_and_cloud_repo_uris_safely() {
        let s3 = CloudTargetConfig {
            provider: CloudProvider::AwsS3,
            endpoint: None,
            region: Some("eu-central-1".to_string()),
            bucket_or_remote: "my-backup-bucket".to_string(),
            prefix: "mithrandir/laptop".to_string(),
            allow_insecure_http: false,
        };
        assert_eq!(
            BackupManager::build_restic_repo_uri(&s3).unwrap(),
            "s3:https://s3.amazonaws.com/my-backup-bucket/mithrandir/laptop"
        );

        let r2 = CloudTargetConfig {
            provider: CloudProvider::CloudflareR2,
            endpoint: Some("https://acct123.r2.cloudflarestorage.com".to_string()),
            region: Some("auto".to_string()),
            bucket_or_remote: "backups".to_string(),
            prefix: "".to_string(),
            allow_insecure_http: false,
        };
        assert_eq!(
            BackupManager::build_restic_repo_uri(&r2).unwrap(),
            "s3:https://acct123.r2.cloudflarestorage.com/backups"
        );

        let bad_http = CloudTargetConfig {
            provider: CloudProvider::AwsS3,
            endpoint: Some("http://insecure.example.com".to_string()),
            region: None,
            bucket_or_remote: "b".to_string(),
            prefix: "".to_string(),
            allow_insecure_http: true,
        };
        assert!(BackupManager::build_restic_repo_uri(&bad_http).is_err());

        let minio_http = CloudTargetConfig {
            provider: CloudProvider::Minio,
            endpoint: Some("http://192.168.1.50:9000".to_string()),
            region: None,
            bucket_or_remote: "homelab".to_string(),
            prefix: "linux".to_string(),
            allow_insecure_http: true,
        };
        assert_eq!(
            BackupManager::build_restic_repo_uri(&minio_http).unwrap(),
            "s3:http://192.168.1.50:9000/homelab/linux"
        );
    }
}
