use std::fs;
use std::path::Path;
use serde::{Deserialize, Serialize};
use crate::backend::host_bridge::HostBridge;
use crate::os_info::{detect_os, LinuxDistro};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DesktopEnv {
    Gnome,
    Kde,
    Other,
}

impl DesktopEnv {
    pub fn detect() -> Self {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP")
            .or_else(|_| std::env::var("XDG_SESSION_DESKTOP"))
            .unwrap_or_default()
            .to_lowercase();
        Self::from_desktop_name(&desktop)
    }

    pub fn from_desktop_name(val: &str) -> Self {
        let lower = val.to_lowercase();
        if lower.contains("gnome") || lower.contains("ubuntu") || lower.contains("unity") {
            Self::Gnome
        } else if lower.contains("kde") || lower.contains("plasma") {
            Self::Kde
        } else {
            Self::Other
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Gnome => "GNOME",
            Self::Kde => "KDE Plasma",
            Self::Other => "Other / Generic",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizationItem {
    pub id: String,
    pub category: String,
    pub title: String,
    pub subtitle: String,
    pub is_applied: bool,
    pub applicable: bool,
}

pub struct DesktopOptimizer;

impl DesktopOptimizer {
    pub fn is_ubuntu_like() -> bool {
        let os = detect_os();
        if os.distro == LinuxDistro::Ubuntu {
            return true;
        }
        if let Ok(content) = fs::read_to_string("/etc/os-release") {
            for line in content.lines() {
                if let Some(rest) = line.strip_prefix("ID_LIKE=") {
                    if rest.to_lowercase().contains("ubuntu") {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn gsettings_get(schema: &str, key: &str) -> Option<String> {
        HostBridge::run_command("gsettings", &["get", schema, key])
            .ok()
            .filter(|(code, _, _)| *code == 0)
            .map(|(_, out, _)| out.trim().to_string())
    }

    fn gsettings_set(schema: &str, key: &str, val: &str) -> Result<(), String> {
        let (code, _, err) = HostBridge::run_command("gsettings", &["set", schema, key, val])?;
        if code == 0 {
            Ok(())
        } else {
            Err(format!("gsettings failed ({}): {}", code, err.trim()))
        }
    }

    fn find_kwriteconfig() -> Option<&'static str> {
        ["kwriteconfig6", "kwriteconfig5"]
            .into_iter()
            .find(|cmd| HostBridge::which(cmd).is_some())
    }

    fn find_kreadconfig() -> Option<&'static str> {
        ["kreadconfig6", "kreadconfig5"]
            .into_iter()
            .find(|cmd| HostBridge::which(cmd).is_some())
    }

    fn find_balooctl() -> Option<&'static str> {
        for cmd in ["balooctl6", "balooctl"] {
            if let Ok((0, _, _)) = HostBridge::run_command("which", &[cmd]) {
                return Some(cmd);
            }
        }
        None
    }

    fn kread(file: &str, group: &str, key: &str) -> Option<String> {
        let bin = Self::find_kreadconfig()?;
        HostBridge::run_command(bin, &["--file", file, "--group", group, "--key", key])
            .ok()
            .filter(|(c, _, _)| *c == 0)
            .map(|(_, out, _)| out.trim().to_string())
    }

    fn kwrite(file: &str, group: &str, key: &str, val: &str) -> Result<(), String> {
        let bin = Self::find_kwriteconfig()
            .ok_or_else(|| "kwriteconfig6/kwriteconfig5 not found".to_string())?;
        let (code, _, err) =
            HostBridge::run_command(bin, &["--file", file, "--group", group, "--key", key, val])?;
        if code == 0 {
            Ok(())
        } else {
            Err(format!("{} failed ({}): {}", bin, code, err.trim()))
        }
    }

    pub fn list_optimizations() -> Vec<OptimizationItem> {
        let de = DesktopEnv::detect();
        let is_gnome = de == DesktopEnv::Gnome;
        let is_kde = de == DesktopEnv::Kde;
        let is_ubuntu = Self::is_ubuntu_like();

        let gnome_anim_off = Self::gsettings_get("org.gnome.desktop.interface", "enable-animations")
            .is_some_and(|v| v == "false");
        let gnome_tracker_off =
            Self::gsettings_get("org.freedesktop.Tracker3.Miner.Files", "crawling-interval")
                .is_some_and(|v| v == "-2");
        let gnome_frac = Self::gsettings_get("org.gnome.mutter", "experimental-features")
            .is_some_and(|v| v.contains("scale-monitor-framebuffer"));
        let gnome_sw_off = Self::gsettings_get("org.gnome.software", "download-updates")
            .is_some_and(|v| v == "false");

        let kde_baloo_off = Self::find_balooctl()
            .and_then(|bin| HostBridge::run_command(bin, &["status"]).ok())
            .is_some_and(|(_, out, _)| out.to_lowercase().contains("disabled"));
        let kde_snappy = Self::kread("kdeglobals", "KDE", "AnimationDurationFactor")
            .is_some_and(|v| v == "0.25");
        let kde_low_lat = Self::kread("kwinrc", "Compositing", "LatencyPolicy")
            .is_some_and(|v| v.eq_ignore_ascii_case("Low"));
        let kde_discover_off = Self::kread("plasma-discoverrc", "Software", "UseOfflineUpdates")
            .is_some_and(|v| v == "false");

        let ubuntu_apt = Path::new("/etc/apt/apt.conf.d/99mithrandir-tuning").is_file();
        let ubuntu_apport_off = HostBridge::run_command("systemctl", &["is-enabled", "apport.service"])
            .ok()
            .is_some_and(|(code, out, _)| code != 0 || out.trim() == "disabled" || out.trim() == "masked");
        let ubuntu_snap_ret = HostBridge::run_command("snap", &["get", "system", "refresh.retain"])
            .ok()
            .is_some_and(|(c, out, _)| c == 0 && out.trim() == "2");
        let ubuntu_sysctl = Path::new("/etc/sysctl.d/99-mithrandir-ubuntu.conf").is_file();

        let distro = crate::backend::distro::DistroDetector::detect();
        let is_fedora = distro.family == crate::backend::distro::DistroFamily::Fedora;
        let is_arch = distro.family == crate::backend::distro::DistroFamily::Arch;
        let fstrim_on = HostBridge::run_command("systemctl", &["is-enabled", "fstrim.timer"])
            .ok()
            .is_some_and(|(c, out, _)| c == 0 && out.trim() == "enabled");
        let journal_cap_on = Path::new("/etc/systemd/journald.conf.d/99-mithrandir.conf").is_file();
        let inotify_on = Path::new("/etc/sysctl.d/99-mithrandir-inotify.conf").is_file();
        let bbr_on = Path::new("/etc/sysctl.d/99-mithrandir-bbr.conf").is_file();
        let dnf_parallel_on = is_fedora
            && std::fs::read_to_string("/etc/dnf/dnf.conf")
                .is_ok_and(|c| c.contains("max_parallel_downloads"));
        let pacman_parallel_on = is_arch
            && std::fs::read_to_string("/etc/pacman.conf")
                .is_ok_and(|c| c.lines().any(|l| l.trim_start().starts_with("ParallelDownloads")));
        let paccache_timer_on = is_arch
            && HostBridge::run_command("systemctl", &["is-enabled", "paccache.timer"])
                .ok()
                .is_some_and(|(c, out, _)| c == 0 && out.trim() == "enabled");

        vec![
            OptimizationItem {
                id: "gnome_snappy_animations".to_string(),
                category: "gnome".to_string(),
                title: "Snappy GNOME Shell (Disable Animations)".to_string(),
                subtitle: "Sets org.gnome.desktop.interface enable-animations=false for instant window transitions".to_string(),
                is_applied: gnome_anim_off,
                applicable: is_gnome,
            },
            OptimizationItem {
                id: "gnome_disable_tracker".to_string(),
                category: "gnome".to_string(),
                title: "Throttle Tracker3 / LocalSearch File Indexing".to_string(),
                subtitle: "Sets crawling-interval=-2 and disables monitors to cut background CPU & disk I/O".to_string(),
                is_applied: gnome_tracker_off,
                applicable: is_gnome,
            },
            OptimizationItem {
                id: "gnome_fractional_scaling".to_string(),
                category: "gnome".to_string(),
                title: "Enable Wayland Fractional & Native XWayland Scaling".to_string(),
                subtitle: "Enables scale-monitor-framebuffer and xwayland-native-scaling in org.gnome.mutter".to_string(),
                is_applied: gnome_frac,
                applicable: is_gnome,
            },
            OptimizationItem {
                id: "gnome_software_bg".to_string(),
                category: "gnome".to_string(),
                title: "Disable GNOME Software Background Auto-Downloads".to_string(),
                subtitle: "Sets org.gnome.software download-updates=false to save RAM and bandwidth".to_string(),
                is_applied: gnome_sw_off,
                applicable: is_gnome,
            },
            OptimizationItem {
                id: "kde_disable_baloo".to_string(),
                category: "kde".to_string(),
                title: "Disable KDE Baloo File Indexer".to_string(),
                subtitle: "Stops baloo_file indexing to reduce background RAM and SSD wear".to_string(),
                is_applied: kde_baloo_off,
                applicable: is_kde,
            },
            OptimizationItem {
                id: "kde_snappy_animations".to_string(),
                category: "kde".to_string(),
                title: "Snappy Plasma Animations (0.25x Duration)".to_string(),
                subtitle: "Sets KDE AnimationDurationFactor=0.25 in kdeglobals".to_string(),
                is_applied: kde_snappy,
                applicable: is_kde,
            },
            OptimizationItem {
                id: "kde_low_latency_kwin".to_string(),
                category: "kde".to_string(),
                title: "KWin Low-Latency Compositing".to_string(),
                subtitle: "Sets LatencyPolicy=Low in kwinrc for reduced input lag".to_string(),
                is_applied: kde_low_lat,
                applicable: is_kde,
            },
            OptimizationItem {
                id: "kde_discover_bg".to_string(),
                category: "kde".to_string(),
                title: "Disable Discover Offline Update Staging".to_string(),
                subtitle: "Sets UseOfflineUpdates=false in plasma-discoverrc".to_string(),
                is_applied: kde_discover_off,
                applicable: is_kde,
            },
            OptimizationItem {
                id: "ubuntu_apt_parallel".to_string(),
                category: "ubuntu".to_string(),
                title: "APT Parallel Host Queue & Retry Tuning".to_string(),
                subtitle: "Writes /etc/apt/apt.conf.d/99mithrandir-tuning for faster apt downloads".to_string(),
                is_applied: ubuntu_apt,
                applicable: is_ubuntu,
            },
            OptimizationItem {
                id: "ubuntu_disable_apport_whoopsie".to_string(),
                category: "ubuntu".to_string(),
                title: "Disable Apport Crash Reporter & Whoopsie Telemetry".to_string(),
                subtitle: "Disables apport.service and whoopsie.service to free background resources".to_string(),
                is_applied: ubuntu_apport_off,
                applicable: is_ubuntu,
            },
            OptimizationItem {
                id: "ubuntu_snap_retention".to_string(),
                category: "ubuntu".to_string(),
                title: "Limit Snap Revision Retention to 2".to_string(),
                subtitle: "Sets snap refresh.retain=2 to reclaim /var/lib/snapd/snaps disk space".to_string(),
                is_applied: ubuntu_snap_ret,
                applicable: is_ubuntu,
            },
            OptimizationItem {
                id: "ubuntu_desktop_sysctl".to_string(),
                category: "ubuntu".to_string(),
                title: "Desktop VM Tuning (Swappiness=10, VFS Cache=50)".to_string(),
                subtitle: "Writes /etc/sysctl.d/99-mithrandir-ubuntu.conf for snappier desktop responsiveness".to_string(),
                is_applied: ubuntu_sysctl,
                applicable: is_ubuntu,
            },
            OptimizationItem {
                id: "distro_fstrim".to_string(),
                category: "distro_safe".to_string(),
                title: "Weekly SSD TRIM Timer (fstrim.timer)".to_string(),
                subtitle: "All Distros: Keeps NVMe/SATA SSD write speeds healthy via weekly TRIM".to_string(),
                is_applied: fstrim_on,
                applicable: true,
            },
            OptimizationItem {
                id: "distro_journal_cap".to_string(),
                category: "distro_safe".to_string(),
                title: "Cap Systemd Journal Size (100 MiB)".to_string(),
                subtitle: "All Distros: Prevents /var/log/journal from growing unbounded".to_string(),
                is_applied: journal_cap_on,
                applicable: true,
            },
            OptimizationItem {
                id: "distro_inotify".to_string(),
                category: "distro_safe".to_string(),
                title: "Raise File Watcher Limit (inotify = 524288)".to_string(),
                subtitle: "All Distros: Prevents ENOSPC errors in IDEs, Rust/Cargo, and bundlers".to_string(),
                is_applied: inotify_on,
                applicable: true,
            },
            OptimizationItem {
                id: "distro_bbr".to_string(),
                category: "distro_safe".to_string(),
                title: "Enable TCP BBR + FQ Congestion Control".to_string(),
                subtitle: "All Distros: Lower network latency & faster throughput via /etc/sysctl.d".to_string(),
                is_applied: bbr_on,
                applicable: true,
            },
            OptimizationItem {
                id: "fedora_dnf_parallel".to_string(),
                category: "distro_safe".to_string(),
                title: "Fedora DNF Parallel Downloads (10) & Fastest Mirror".to_string(),
                subtitle: "Fedora: Appends max_parallel_downloads=10 and fastestmirror=True to /etc/dnf/dnf.conf".to_string(),
                is_applied: dnf_parallel_on,
                applicable: is_fedora,
            },
            OptimizationItem {
                id: "arch_pacman_parallel".to_string(),
                category: "distro_safe".to_string(),
                title: "Arch Pacman Parallel Downloads (10)".to_string(),
                subtitle: "Arch Linux: Enables ParallelDownloads = 10 in /etc/pacman.conf".to_string(),
                is_applied: pacman_parallel_on,
                applicable: is_arch,
            },
            OptimizationItem {
                id: "arch_paccache_timer".to_string(),
                category: "distro_safe".to_string(),
                title: "Arch Weekly Pacman Cache Prune (paccache.timer)".to_string(),
                subtitle: "Arch Linux: Safely trims old package versions while preserving rollback cache".to_string(),
                is_applied: paccache_timer_on,
                applicable: is_arch,
            },
        ]
    }

    pub fn set_optimization(id: &str, enable: bool) -> Result<String, String> {
        match id {
            "gnome_snappy_animations" => {
                Self::gsettings_set("org.gnome.desktop.interface", "enable-animations", if enable { "false" } else { "true" })?;
                Ok(if enable { "GNOME animations disabled" } else { "GNOME animations restored" }.to_string())
            }
            "gnome_disable_tracker" => {
                let interval = if enable { "-2" } else { "-1" };
                let monitors = if enable { "false" } else { "true" };
                Self::gsettings_set("org.freedesktop.Tracker3.Miner.Files", "crawling-interval", interval)?;
                Self::gsettings_set("org.freedesktop.Tracker3.Miner.Files", "enable-monitors", monitors)?;
                Ok(if enable { "Tracker3 indexing throttled" } else { "Tracker3 indexing restored" }.to_string())
            }
            "gnome_fractional_scaling" => {
                let val = if enable {
                    "['scale-monitor-framebuffer', 'xwayland-native-scaling']"
                } else {
                    "[]"
                };
                Self::gsettings_set("org.gnome.mutter", "experimental-features", val)?;
                Ok(if enable { "Fractional scaling enabled" } else { "Fractional scaling reset" }.to_string())
            }
            "gnome_software_bg" => {
                Self::gsettings_set("org.gnome.software", "download-updates", if enable { "false" } else { "true" })?;
                Ok(if enable { "GNOME Software auto-downloads disabled" } else { "GNOME Software auto-downloads enabled" }.to_string())
            }
            "kde_disable_baloo" => {
                let bin = Self::find_balooctl().ok_or_else(|| "balooctl not found".to_string())?;
                let action = if enable { "disable" } else { "enable" };
                let (code, _, err) = HostBridge::run_command(bin, &[action])?;
                if code == 0 {
                    Ok(format!("KDE Baloo {}", if enable { "disabled" } else { "enabled" }))
                } else {
                    Err(format!("{} {} failed: {}", bin, action, err.trim()))
                }
            }
            "kde_snappy_animations" => {
                Self::kwrite("kdeglobals", "KDE", "AnimationDurationFactor", if enable { "0.25" } else { "1.0" })?;
                Ok(if enable { "KDE animations set to 0.25x" } else { "KDE animations restored to 1.0x" }.to_string())
            }
            "kde_low_latency_kwin" => {
                Self::kwrite("kwinrc", "Compositing", "LatencyPolicy", if enable { "Low" } else { "Medium" })?;
                Ok(if enable { "KWin LatencyPolicy set to Low" } else { "KWin LatencyPolicy set to Medium" }.to_string())
            }
            "kde_discover_bg" => {
                Self::kwrite("plasma-discoverrc", "Software", "UseOfflineUpdates", if enable { "false" } else { "true" })?;
                Ok(if enable { "Discover offline updates disabled" } else { "Discover offline updates enabled" }.to_string())
            }
            "ubuntu_apt_parallel" => {
                let cmd = if enable {
                    "printf 'Acquire::Queue-Mode \"host\";\\nAcquire::Retries \"3\";\\n' > /etc/apt/apt.conf.d/99mithrandir-tuning"
                } else {
                    "rm -f /etc/apt/apt.conf.d/99mithrandir-tuning"
                };
                let (code, _, err) = HostBridge::run_privileged(&["sh", "-c", cmd])?;
                if code == 0 {
                    Ok(if enable { "APT parallel tuning applied" } else { "APT parallel tuning removed" }.to_string())
                } else {
                    Err(format!("APT tuning failed: {}", err.trim()))
                }
            }
            "ubuntu_disable_apport_whoopsie" => {
                let cmd = if enable {
                    "systemctl disable --now apport.service whoopsie.service 2>/dev/null || true"
                } else {
                    "systemctl enable --now apport.service whoopsie.service 2>/dev/null || true"
                };
                let (code, _, err) = HostBridge::run_privileged(&["sh", "-c", cmd])?;
                if code == 0 {
                    Ok(if enable { "Apport & Whoopsie disabled" } else { "Apport & Whoopsie enabled" }.to_string())
                } else {
                    Err(format!("Service toggle failed: {}", err.trim()))
                }
            }
            "ubuntu_snap_retention" => {
                let val = if enable { "refresh.retain=2" } else { "refresh.retain=3" };
                let (code, _, err) = HostBridge::run_privileged(&["snap", "set", "system", val])?;
                if code == 0 {
                    Ok(format!("Snap {}", val))
                } else {
                    Err(format!("snap set failed: {}", err.trim()))
                }
            }
            "ubuntu_desktop_sysctl" => {
                let cmd = if enable {
                    "printf 'vm.swappiness=10\\nvm.vfs_cache_pressure=50\\n' > /etc/sysctl.d/99-mithrandir-ubuntu.conf && sysctl --system >/dev/null"
                } else {
                    "rm -f /etc/sysctl.d/99-mithrandir-ubuntu.conf && sysctl --system >/dev/null"
                };
                let (code, _, err) = HostBridge::run_privileged(&["sh", "-c", cmd])?;
                if code == 0 {
                    Ok(if enable { "Desktop sysctl tuning applied" } else { "Desktop sysctl tuning removed" }.to_string())
                } else {
                    Err(format!("sysctl tuning failed: {}", err.trim()))
                }
            }
            "distro_fstrim" => {
                let action = if enable { "enable" } else { "disable" };
                let (code, _, err) = HostBridge::run_privileged(&["systemctl", action, "--now", "fstrim.timer"])?;
                if code == 0 {
                    Ok(if enable { "fstrim.timer enabled" } else { "fstrim.timer disabled" }.to_string())
                } else {
                    Err(format!("fstrim.timer toggle failed: {}", err.trim()))
                }
            }
            "distro_journal_cap" => {
                let cmd = if enable {
                    "mkdir -p /etc/systemd/journald.conf.d && printf '[Journal]\\nSystemMaxUse=100M\\n' > /etc/systemd/journald.conf.d/99-mithrandir.conf && systemctl restart systemd-journald"
                } else {
                    "rm -f /etc/systemd/journald.conf.d/99-mithrandir.conf && systemctl restart systemd-journald"
                };
                let (code, _, err) = HostBridge::run_privileged(&["sh", "-c", cmd])?;
                if code == 0 {
                    Ok(if enable { "Journal capped to 100 MiB" } else { "Journal cap removed" }.to_string())
                } else {
                    Err(format!("Journald config failed: {}", err.trim()))
                }
            }
            "distro_inotify" => {
                let cmd = if enable {
                    "printf 'fs.inotify.max_user_watches=524288\\n' > /etc/sysctl.d/99-mithrandir-inotify.conf && sysctl --system >/dev/null"
                } else {
                    "rm -f /etc/sysctl.d/99-mithrandir-inotify.conf && sysctl --system >/dev/null"
                };
                let (code, _, err) = HostBridge::run_privileged(&["sh", "-c", cmd])?;
                if code == 0 {
                    Ok(if enable { "inotify watches raised to 524288" } else { "inotify sysctl removed" }.to_string())
                } else {
                    Err(format!("inotify sysctl failed: {}", err.trim()))
                }
            }
            "distro_bbr" => {
                let cmd = if enable {
                    "printf 'net.core.default_qdisc=fq\\nnet.ipv4.tcp_congestion_control=bbr\\n' > /etc/sysctl.d/99-mithrandir-bbr.conf && sysctl --system >/dev/null"
                } else {
                    "rm -f /etc/sysctl.d/99-mithrandir-bbr.conf && sysctl --system >/dev/null"
                };
                let (code, _, err) = HostBridge::run_privileged(&["sh", "-c", cmd])?;
                if code == 0 {
                    Ok(if enable { "TCP BBR + FQ enabled" } else { "TCP BBR config removed" }.to_string())
                } else {
                    Err(format!("TCP BBR sysctl failed: {}", err.trim()))
                }
            }
            "fedora_dnf_parallel" => {
                let cmd = if enable {
                    "grep -q '^max_parallel_downloads=' /etc/dnf/dnf.conf || printf '\\nmax_parallel_downloads=10\\nfastestmirror=True\\n' >> /etc/dnf/dnf.conf"
                } else {
                    "sed -i '/^max_parallel_downloads=10$/d;/^fastestmirror=True$/d' /etc/dnf/dnf.conf"
                };
                let (code, _, err) = HostBridge::run_privileged(&["sh", "-c", cmd])?;
                if code == 0 {
                    Ok(if enable { "DNF parallel downloads enabled" } else { "DNF parallel config removed" }.to_string())
                } else {
                    Err(format!("DNF config failed: {}", err.trim()))
                }
            }
            "arch_pacman_parallel" => {
                let cmd = if enable {
                    "sed -i 's/^#\\s*ParallelDownloads.*/ParallelDownloads = 10/' /etc/pacman.conf"
                } else {
                    "sed -i 's/^ParallelDownloads.*/#ParallelDownloads = 5/' /etc/pacman.conf"
                };
                let (code, _, err) = HostBridge::run_privileged(&["sh", "-c", cmd])?;
                if code == 0 {
                    Ok(if enable { "Pacman ParallelDownloads = 10 enabled" } else { "Pacman ParallelDownloads commented" }.to_string())
                } else {
                    Err(format!("pacman.conf update failed: {}", err.trim()))
                }
            }
            "arch_paccache_timer" => {
                let action = if enable { "enable" } else { "disable" };
                let (code, _, err) = HostBridge::run_privileged(&["systemctl", action, "--now", "paccache.timer"])?;
                if code == 0 {
                    Ok(if enable { "paccache.timer enabled" } else { "paccache.timer disabled" }.to_string())
                } else {
                    Err(format!("paccache.timer toggle failed: {}", err.trim()))
                }
            }
            _ => Err("Unknown optimization ID".to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DesktopEnv;

    #[test]
    fn detects_desktop_env_variants() {
        assert_eq!(DesktopEnv::from_desktop_name("ubuntu:GNOME"), DesktopEnv::Gnome);
        assert_eq!(DesktopEnv::from_desktop_name("KDE"), DesktopEnv::Kde);
        assert_eq!(DesktopEnv::from_desktop_name("plasma"), DesktopEnv::Kde);
        assert_eq!(DesktopEnv::from_desktop_name("XFCE"), DesktopEnv::Other);
    }
}
