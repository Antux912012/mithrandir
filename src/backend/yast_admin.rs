use std::collections::HashSet;
use std::path::Path;
use serde::{Deserialize, Serialize};
use crate::backend::host_bridge::HostBridge;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FirewallBackend {
    Firewalld,
    Ufw,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirewallStatus {
    pub backend: FirewallBackend,
    pub active: bool,
    pub default_zone_or_policy: String,
    pub available_zones: Vec<String>,
    pub active_services: Vec<String>,
    pub raw_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostIdentityInfo {
    pub hostname: String,
    pub timezone: String,
    pub ntp_enabled: bool,
    pub locale: String,
    pub keymap: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserAuditEntry {
    pub username: String,
    pub uid: u32,
    pub shell: String,
    pub admin_groups: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootAuditInfo {
    pub cmdline: String,
    pub grub_timeout: Option<String>,
    pub grub_default: Option<String>,
    pub grub_cmdline: Option<String>,
    pub systemd_boot_summary: Option<String>,
    pub notable_flags: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootProfileInfo {
    pub time_summary: String,
    pub slowest_units: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FstabFinding {
    pub mount_point: String,
    pub severity: String,
    pub message: String,
}

pub struct YastAdminManager;

impl YastAdminManager {
    pub fn is_valid_hostname(name: &str) -> bool {
        let h = name.trim();
        if h.is_empty() || h.len() > 253 {
            return false;
        }
        h.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    }

    pub fn is_valid_zone_or_svc(tok: &str) -> bool {
        let t = tok.trim();
        !t.is_empty()
            && t.len() <= 32
            && !t.starts_with('-')
            && t.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    }

    pub fn detect_firewall() -> FirewallStatus {
        let fw_active = HostBridge::run_command("systemctl", &["is-active", "--quiet", "firewalld"])
            .ok()
            .is_some_and(|(c, _, _)| c == 0);
        if fw_active || HostBridge::which("firewall-cmd").is_some() {
            let zone = HostBridge::run_command("firewall-cmd", &["--get-default-zone"])
                .ok()
                .filter(|(c, _, _)| *c == 0)
                .map(|(_, o, _)| o.trim().to_string())
                .unwrap_or_else(|| "public".to_string());
            let zones = HostBridge::run_command("firewall-cmd", &["--get-zones"])
                .ok()
                .filter(|(c, _, _)| *c == 0)
                .map(|(_, o, _)| o.split_whitespace().map(str::to_string).collect())
                .unwrap_or_else(|| vec![zone.clone()]);
            let list_all = HostBridge::run_command("firewall-cmd", &["--zone", &zone, "--list-all"])
                .ok()
                .filter(|(c, _, _)| *c == 0)
                .map(|(_, o, _)| o)
                .unwrap_or_default();
            let active_services = list_all
                .lines()
                .find(|l| l.trim_start().starts_with("services:"))
                .map(|l| {
                    l.trim_start()
                        .trim_start_matches("services:")
                        .split_whitespace()
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            return FirewallStatus {
                backend: FirewallBackend::Firewalld,
                active: fw_active,
                default_zone_or_policy: zone,
                available_zones: zones,
                active_services,
                raw_summary: list_all.trim().to_string(),
            };
        }

        if HostBridge::which("ufw").is_some() {
            let (c, out, _) = HostBridge::run_command("ufw", &["status", "verbose"])
                .unwrap_or((-1, String::new(), String::new()));
            let active = c == 0 && out.to_lowercase().contains("status: active");
            return FirewallStatus {
                backend: FirewallBackend::Ufw,
                active,
                default_zone_or_policy: if active { "active" } else { "inactive" }.to_string(),
                available_zones: Vec::new(),
                active_services: Vec::new(),
                raw_summary: out.trim().to_string(),
            };
        }

        FirewallStatus {
            backend: FirewallBackend::None,
            active: false,
            default_zone_or_policy: "No firewalld/ufw detected".to_string(),
            available_zones: Vec::new(),
            active_services: Vec::new(),
            raw_summary: String::new(),
        }
    }

    pub fn set_firewalld_zone(zone: &str) -> Result<(), String> {
        let z = zone.trim();
        if !Self::is_valid_zone_or_svc(z) {
            return Err("Invalid firewalld zone name".to_string());
        }
        let arg = format!("--set-default-zone={}", z);
        let (code, _, err) = HostBridge::run_privileged(&["firewall-cmd", &arg])?;
        if code == 0 {
            Ok(())
        } else {
            Err(format!("firewall-cmd failed: {}", err.trim()))
        }
    }

    pub fn toggle_firewalld_service(zone: &str, service: &str, enable: bool) -> Result<(), String> {
        let z = zone.trim();
        let s = service.trim();
        if !Self::is_valid_zone_or_svc(z) || !Self::is_valid_zone_or_svc(s) {
            return Err("Invalid zone or service token".to_string());
        }
        let z_arg = format!("--zone={}", z);
        let s_arg = if enable {
            format!("--add-service={}", s)
        } else {
            format!("--remove-service={}", s)
        };
        let (code, _, err) =
            HostBridge::run_privileged(&["firewall-cmd", &z_arg, &s_arg, "--permanent"])?;
        if code != 0 {
            return Err(format!("firewall-cmd failed: {}", err.trim()));
        }
        let _ = HostBridge::run_privileged(&["firewall-cmd", "--reload"]);
        Ok(())
    }

    pub fn set_ufw_enabled(enable: bool) -> Result<(), String> {
        let args: &[&str] = if enable {
            &["ufw", "--force", "enable"]
        } else {
            &["ufw", "disable"]
        };
        let (code, _, err) = HostBridge::run_privileged(args)?;
        if code == 0 {
            Ok(())
        } else {
            Err(format!("ufw failed: {}", err.trim()))
        }
    }

    pub fn ufw_allow_port(port: u16, proto: &str) -> Result<(), String> {
        if port == 0 {
            return Err("Port must be between 1 and 65535".to_string());
        }
        if proto != "tcp" && proto != "udp" {
            return Err("Protocol must be 'tcp' or 'udp'".to_string());
        }
        let spec = format!("{}/{}", port, proto);
        let (code, _, err) = HostBridge::run_privileged(&["ufw", "allow", &spec])?;
        if code == 0 {
            Ok(())
        } else {
            Err(format!("ufw allow failed: {}", err.trim()))
        }
    }

    pub fn get_identity_info() -> HostIdentityInfo {
        let hostname = std::fs::read_to_string("/etc/hostname")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "localhost".to_string());

        let mut timezone = "UTC".to_string();
        let mut ntp_enabled = false;
        if let Ok((0, out, _)) = HostBridge::run_command("timedatectl", &["show"]) {
            for line in out.lines() {
                if let Some(tz) = line.strip_prefix("Timezone=") {
                    timezone = tz.trim().to_string();
                } else if let Some(ntp) = line.strip_prefix("NTP=") {
                    ntp_enabled = ntp.trim() == "yes";
                }
            }
        }

        let mut locale = "C.UTF-8".to_string();
        let mut keymap = "us".to_string();
        if let Ok((0, out, _)) = HostBridge::run_command("localectl", &["status"]) {
            for line in out.lines() {
                let t = line.trim();
                if let Some(rest) = t.strip_prefix("System Locale:") {
                    locale = rest.trim().trim_start_matches("LANG=").to_string();
                } else if let Some(rest) = t.strip_prefix("VC Keymap:") {
                    keymap = rest.trim().to_string();
                }
            }
        }

        HostIdentityInfo {
            hostname,
            timezone,
            ntp_enabled,
            locale,
            keymap,
        }
    }

    pub fn list_timezones() -> Vec<String> {
        HostBridge::run_command("timedatectl", &["list-timezones"])
            .ok()
            .filter(|(c, _, _)| *c == 0)
            .map(|(_, o, _)| o.lines().map(|l| l.trim().to_string()).filter(|s| !s.is_empty()).collect())
            .unwrap_or_default()
    }

    pub fn list_locales() -> Vec<String> {
        HostBridge::run_command("localectl", &["list-locales"])
            .ok()
            .filter(|(c, _, _)| *c == 0)
            .map(|(_, o, _)| o.lines().map(|l| l.trim().to_string()).filter(|s| !s.is_empty()).collect())
            .unwrap_or_default()
    }

    pub fn set_hostname(hostname: &str) -> Result<(), String> {
        let h = hostname.trim();
        if !Self::is_valid_hostname(h) {
            return Err("Invalid RFC-1123 hostname".to_string());
        }
        let (code, _, err) = HostBridge::run_privileged(&["hostnamectl", "set-hostname", h])?;
        if code == 0 {
            Ok(())
        } else {
            Err(format!("hostnamectl failed: {}", err.trim()))
        }
    }

    pub fn set_timezone(tz: &str) -> Result<(), String> {
        let t = tz.trim();
        if t.is_empty() || t.contains("..") || !Self::list_timezones().iter().any(|x| x == t) {
            return Err(format!("Unknown or invalid timezone: {}", t));
        }
        let (code, _, err) = HostBridge::run_privileged(&["timedatectl", "set-timezone", t])?;
        if code == 0 {
            Ok(())
        } else {
            Err(format!("timedatectl failed: {}", err.trim()))
        }
    }

    pub fn set_ntp(enable: bool) -> Result<(), String> {
        let val = if enable { "true" } else { "false" };
        let (code, _, err) = HostBridge::run_privileged(&["timedatectl", "set-ntp", val])?;
        if code == 0 {
            Ok(())
        } else {
            Err(format!("timedatectl set-ntp failed: {}", err.trim()))
        }
    }

    pub fn set_locale(locale: &str) -> Result<(), String> {
        let l = locale.trim();
        if l.is_empty() || !Self::list_locales().iter().any(|x| x == l) {
            return Err(format!("Unknown locale: {}", l));
        }
        let arg = format!("LANG={}", l);
        let (code, _, err) = HostBridge::run_privileged(&["localectl", "set-locale", &arg])?;
        if code == 0 {
            Ok(())
        } else {
            Err(format!("localectl failed: {}", err.trim()))
        }
    }

    pub fn audit_users() -> Vec<UserAuditEntry> {
        let mut group_members: Vec<(String, HashSet<String>)> = Vec::new();
        if let Ok((0, gout, _)) =
            HostBridge::run_command("getent", &["group", "sudo", "wheel", "adm", "docker", "libvirt"])
        {
            for line in gout.lines() {
                let parts: Vec<&str> = line.split(':').collect();
                if parts.len() >= 4 {
                    let gname = parts[0].to_string();
                    let members: HashSet<String> = parts[3]
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect();
                    group_members.push((gname, members));
                }
            }
        }

        let mut users = Vec::new();
        if let Ok((0, pout, _)) = HostBridge::run_command("getent", &["passwd"]) {
            for line in pout.lines() {
                let parts: Vec<&str> = line.split(':').collect();
                if parts.len() < 7 {
                    continue;
                }
                let Ok(uid) = parts[2].parse::<u32>() else {
                    continue;
                };
                if uid != 0 && !(1000..=65534).contains(&uid) {
                    continue;
                }
                let uname = parts[0].to_string();
                let shell = parts[6].to_string();
                let admin_groups = group_members
                    .iter()
                    .filter(|(_, m)| m.contains(&uname))
                    .map(|(g, _)| g.clone())
                    .collect();
                users.push(UserAuditEntry {
                    username: uname,
                    uid,
                    shell,
                    admin_groups,
                });
            }
        }
        users
    }

    pub fn audit_boot() -> BootAuditInfo {
        let cmdline = std::fs::read_to_string("/proc/cmdline")
            .map(|s| s.trim().to_string())
            .unwrap_or_default();

        let mut grub_timeout = None;
        let mut grub_default = None;
        let mut grub_cmdline = None;
        if let Ok(grub) = std::fs::read_to_string("/etc/default/grub") {
            for line in grub.lines() {
                let t = line.trim();
                if t.starts_with('#') {
                    continue;
                }
                if let Some(v) = t.strip_prefix("GRUB_TIMEOUT=") {
                    grub_timeout = Some(v.trim_matches('"').to_string());
                } else if let Some(v) = t.strip_prefix("GRUB_DEFAULT=") {
                    grub_default = Some(v.trim_matches('"').to_string());
                } else if let Some(v) = t.strip_prefix("GRUB_CMDLINE_LINUX_DEFAULT=") {
                    grub_cmdline = Some(v.trim_matches('"').to_string());
                }
            }
        }

        let systemd_boot_summary = HostBridge::run_command("bootctl", &["status", "--no-pager"])
            .ok()
            .filter(|(c, _, _)| *c == 0)
            .map(|(_, o, _)| o.lines().take(8).collect::<Vec<_>>().join("\n"));

        let mut notable_flags = Vec::new();
        for (flag, desc) in [
            ("mitigations=off", "CPU speculative execution mitigations disabled"),
            ("iommu=pt", "IOMMU passthrough enabled"),
            ("nvidia-drm.modeset=1", "NVIDIA DRM KMS modesetting enabled"),
            ("rd.driver.blacklist=nouveau", "Nouveau driver blacklisted in initrd"),
            ("zswap.enabled=1", "Zswap compressed RAM cache enabled"),
        ] {
            if cmdline.contains(flag) {
                notable_flags.push((flag.to_string(), desc.to_string()));
            }
        }

        BootAuditInfo {
            cmdline,
            grub_timeout,
            grub_default,
            grub_cmdline,
            systemd_boot_summary,
            notable_flags,
        }
    }

    pub fn profile_boot() -> BootProfileInfo {
        let time_summary = HostBridge::run_command("systemd-analyze", &["time"])
            .ok()
            .filter(|(c, _, _)| *c == 0)
            .map(|(_, o, _)| o.trim().to_string())
            .unwrap_or_else(|| "systemd-analyze time unavailable".to_string());

        let slowest_units = HostBridge::run_command("systemd-analyze", &["blame", "--no-pager"])
            .ok()
            .filter(|(c, _, _)| *c == 0)
            .map(|(_, o, _)| {
                o.lines()
                    .take(20)
                    .filter_map(|line| {
                        let mut it = line.trim().splitn(2, char::is_whitespace);
                        let dur = it.next()?.trim().to_string();
                        let unit = it.next()?.trim().to_string();
                        if dur.is_empty() || unit.is_empty() {
                            None
                        } else {
                            Some((unit, dur))
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();

        BootProfileInfo {
            time_summary,
            slowest_units,
        }
    }

    pub fn audit_fstab() -> Vec<FstabFinding> {
        let Ok(content) = std::fs::read_to_string("/etc/fstab") else {
            return Vec::new();
        };
        Self::parse_fstab_warnings(&content, true)
    }

    pub fn parse_fstab_warnings(content: &str, check_uuid_disk: bool) -> Vec<FstabFinding> {
        let mut findings = Vec::new();
        for line in content.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            let cols: Vec<&str> = t.split_whitespace().collect();
            if cols.len() < 4 {
                continue;
            }
            let spec = cols[0];
            let mount_point = cols[1];
            let fstype = cols[2];
            let opts = cols[3];

            if check_uuid_disk {
                if let Some(uuid) = spec.strip_prefix("UUID=") {
                    if !Path::new(&format!("/dev/disk/by-uuid/{}", uuid)).exists() {
                        findings.push(FstabFinding {
                            mount_point: mount_point.to_string(),
                            severity: "Warning".to_string(),
                            message: format!("UUID={} not currently present in /dev/disk/by-uuid", uuid),
                        });
                    }
                }
            }

            let is_net_or_ext = matches!(fstype, "nfs" | "nfs4" | "cifs" | "sshfs")
                || mount_point.starts_with("/mnt/")
                || mount_point.starts_with("/media/");
            if is_net_or_ext && !opts.split(',').any(|o| o == "nofail") {
                findings.push(FstabFinding {
                    mount_point: mount_point.to_string(),
                    severity: "Tip".to_string(),
                    message: "External/network mount lacks `nofail` (missing drive may delay boot)".to_string(),
                });
            }
        }
        findings
    }
}

#[cfg(test)]
mod tests {
    use super::YastAdminManager;

    #[test]
    fn validates_rfc1123_hostnames_and_zones() {
        assert!(YastAdminManager::is_valid_hostname("thinkpad-arch"));
        assert!(YastAdminManager::is_valid_hostname("host1.local"));
        assert!(!YastAdminManager::is_valid_hostname("-badhost"));
        assert!(!YastAdminManager::is_valid_hostname("bad;rm"));
        assert!(YastAdminManager::is_valid_zone_or_svc("FedoraWorkstation"));
        assert!(!YastAdminManager::is_valid_zone_or_svc("public;id"));
    }

    #[test]
    fn audits_fstab_nofail_recommendations() {
        let sample = "UUID=abc-123 /mnt/usb ext4 defaults 0 2\nUUID=def-456 / btrfs subvol=@ 0 0\n";
        let res = YastAdminManager::parse_fstab_warnings(sample, false);
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].mount_point, "/mnt/usb");
    }
}
