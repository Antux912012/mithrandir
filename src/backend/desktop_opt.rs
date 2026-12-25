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
        if lower.contains("gnome")
            || lower.contains("ubuntu")
            || lower.contains("unity")
            || lower.contains("phosh")
            || lower.contains("gnome-mobile")
        {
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
    pub fn is_mobile_system() -> bool {
        crate::os_info::is_mobile_env()
    }

    pub fn is_ubuntu_like() -> bool {
        let os = detect_os();
        if os.distro == LinuxDistro::Ubuntu {
            return true;
        }
        let os_release_path = if HostBridge::is_flatpak()
            && Path::new("/run/host/etc/os-release").exists()
        {
            "/run/host/etc/os-release"
        } else {
            "/etc/os-release"
        };
        if let Ok(content) = fs::read_to_string(os_release_path) {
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

    fn which_any(cmds: &[&'static str]) -> Option<&'static str> {
        cmds.iter().copied().find(|cmd| HostBridge::which(cmd).is_some())
    }

    fn find_kwriteconfig() -> Option<&'static str> {
        Self::which_any(&["kwriteconfig6", "kwriteconfig5"])
    }

    fn find_kreadconfig() -> Option<&'static str> {
        Self::which_any(&["kreadconfig6", "kreadconfig5"])
    }

    fn find_balooctl() -> Option<&'static str> {
        Self::which_any(&["balooctl6", "balooctl"])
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
        let is_mobile = Self::is_mobile_system();
        let is_immutable = crate::os_info::is_immutable_system();
        let has_gsettings = HostBridge::which("gsettings").is_some();
        let has_systemd = Path::new("/run/systemd/system").exists();

        let mobile_powersave_applied = Self::gsettings_get(
            "org.gnome.settings-daemon.plugins.power",
            "sleep-inactive-battery-type",
        )
        .is_some_and(|v| v.trim_matches('\'') == "suspend")
            && Self::gsettings_get(
                "org.gnome.settings-daemon.plugins.power",
                "sleep-inactive-battery-timeout",
            )
            .is_some_and(|v| v.trim() == "300");
        let mobile_screen_blank_applied =
            Self::gsettings_get("org.gnome.desktop.session", "idle-delay")
                .is_some_and(|v| v.trim() == "uint32 60");
        let mobile_oom_applied =
            Path::new("/etc/sysctl.d/99-mithrandir-mobile-oom.conf").is_file();
        let mobile_journal_applied =
            Path::new("/etc/systemd/journald.conf.d/99-mithrandir-mobile.conf").is_file();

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
        let has_zram = Path::new("/sys/block/zram0").exists();
        let zram_vm_applied = Path::new("/etc/sysctl.d/99-mithrandir-vm.conf").is_file();
        let mglru_path = Path::new("/sys/kernel/mm/lru_gen/enabled");
        let mglru_supported = mglru_path.exists();
        let mglru_enabled = std::fs::read_to_string(mglru_path)
            .ok()
            .is_some_and(|v| {
                let t = v.trim();
                t != "0" && t != "0x0000" && !t.eq_ignore_ascii_case("n")
            });
        let is_arm64 = cfg!(target_arch = "aarch64");
        let arm64_devfreq_supported = is_arm64 && Self::find_arm64_gpu_devfreq().is_some();
        let arm64_devfreq_applied = Self::find_arm64_gpu_devfreq()
            .and_then(|p| std::fs::read_to_string(p.join("governor")).ok())
            .is_some_and(|g| g.trim() == "performance");
        let arm64_cpuidle_supported = is_arm64 && Path::new("/sys/devices/system/cpu/cpu0/cpuidle/state1/disable").exists();
        let arm64_cpuidle_applied = std::fs::read_to_string("/sys/devices/system/cpu/cpu0/cpuidle/state1/disable")
            .ok()
            .is_some_and(|v| v.trim() == "1");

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
                id: "zram_smart_vm".to_string(),
                category: "kernel".to_string(),
                title: if has_zram {
                    "ZRAM-Aware VM Tuning (Swappiness=100, Page-Cluster=0)".to_string()
                } else {
                    "Distro-Agnostic Desktop VM Tuning (Swappiness=10, VFS Cache=50)".to_string()
                },
                subtitle: if has_zram {
                    "Active /sys/block/zram0 detected — optimizes swap compression and page-cluster in 99-mithrandir-vm.conf".to_string()
                } else {
                    "No ZRAM detected — biases kernel to retain filesystem cache in RAM via 99-mithrandir-vm.conf".to_string()
                },
                is_applied: zram_vm_applied,
                applicable: true,
            },
            OptimizationItem {
                id: "enable_mglru".to_string(),
                category: "kernel".to_string(),
                title: "Multi-Gen LRU (MGLRU) Page Reclaim".to_string(),
                subtitle: "Enables /sys/kernel/mm/lru_gen/enabled (0x0007) for smoother memory pressure handling".to_string(),
                is_applied: mglru_enabled,
                applicable: mglru_supported,
            },
            OptimizationItem {
                id: "arm64_devfreq_perf".to_string(),
                category: "kernel".to_string(),
                title: "[Experimental] ARM64 GPU Devfreq Performance Governor".to_string(),
                subtitle: "Sets SoC GPU devfreq governor to performance (restores simple_ondemand when disabled)".to_string(),
                is_applied: arm64_devfreq_applied,
                applicable: arm64_devfreq_supported,
            },
            OptimizationItem {
                id: "arm64_cpuidle_low_latency".to_string(),
                category: "kernel".to_string(),
                title: "[Experimental] ARM64 PSCI Deep-Idle Bypass (Low Latency)".to_string(),
                subtitle: "Disables deep PSCI cpuidle states (> state0) on ARM64 to reduce wakeup jitter".to_string(),
                is_applied: arm64_cpuidle_applied,
                applicable: arm64_cpuidle_supported,
            },
            OptimizationItem {
                id: "mobile_powersave_battery".to_string(),
                category: "mobile".to_string(),
                title: "Mobile Battery Suspend (5 min Timeout)".to_string(),
                subtitle: "Sets sleep-inactive-battery-type='suspend' and timeout=300s (restores 900s when disabled)".to_string(),
                is_applied: mobile_powersave_applied,
                applicable: is_mobile && has_gsettings,
            },
            OptimizationItem {
                id: "mobile_screen_blank".to_string(),
                category: "mobile".to_string(),
                title: "Aggressive Mobile Screen Blank (60s)".to_string(),
                subtitle: "Sets org.gnome.desktop.session idle-delay to 60s to preserve OLED/LCD battery (restores 300s)".to_string(),
                is_applied: mobile_screen_blank_applied,
                applicable: is_mobile && has_gsettings,
            },
            OptimizationItem {
                id: "mobile_oom_tuning".to_string(),
                category: "mobile".to_string(),
                title: "Mobile Low-Memory & Dirty Ratio Tuning".to_string(),
                subtitle: "Writes /etc/sysctl.d/99-mithrandir-mobile-oom.conf (overcommit, watermark_scale_factor, dirty ratios)".to_string(),
                is_applied: mobile_oom_applied,
                applicable: is_mobile && !is_immutable,
            },
            OptimizationItem {
                id: "mobile_journal_cap".to_string(),
                category: "mobile".to_string(),
                title: "Mobile Journald Storage Cap (100 MB)".to_string(),
                subtitle: "Writes /etc/systemd/journald.conf.d/99-mithrandir-mobile.conf (SystemMaxUse=100M, RuntimeMaxUse=50M) to reduce flash wear".to_string(),
                is_applied: mobile_journal_applied,
                applicable: is_mobile && !is_immutable && has_systemd,
            },
        ]
    }

    fn find_arm64_gpu_devfreq() -> Option<std::path::PathBuf> {
        let dir = Path::new("/sys/class/devfreq");
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if name.contains("gpu")
                    || name.contains("mali")
                    || name.contains("panfrost")
                    || name.contains("panthor")
                    || name.contains("adreno")
                    || name.contains("v3d")
                    || name.contains("agx")
                {
                    let p = entry.path();
                    if p.join("governor").exists() {
                        return Some(p);
                    }
                }
            }
        }
        None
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
                let current = Self::gsettings_get("org.gnome.mutter", "experimental-features")
                    .unwrap_or_default();
                let mut features: Vec<String> = current
                    .trim_matches(|c| c == '[' || c == ']' || c == ' ')
                    .split(',')
                    .map(|s| s.trim().trim_matches('\'').to_string())
                    .filter(|s| !s.is_empty() && !s.starts_with("@as"))
                    .collect();
                let scaling_keys = ["scale-monitor-framebuffer", "xwayland-native-scaling"];
                if enable {
                    for k in scaling_keys {
                        if !features.iter().any(|f| f == k) {
                            features.push(k.to_string());
                        }
                    }
                } else {
                    features.retain(|f| !scaling_keys.contains(&f.as_str()));
                }
                let formatted = if features.is_empty() {
                    "@as []".to_string()
                } else {
                    let quoted: Vec<String> = features.iter().map(|f| format!("'{}'", f)).collect();
                    format!("[{}]", quoted.join(", "))
                };
                Self::gsettings_set("org.gnome.mutter", "experimental-features", &formatted)?;
                Ok(if enable { "Fractional scaling enabled" } else { "Fractional scaling disabled (other features preserved)" }.to_string())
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
                let (code, _, err) = if enable {
                    HostBridge::run_privileged_with_stdin(
                        &["tee", "/etc/apt/apt.conf.d/99mithrandir-tuning"],
                        "Acquire::Queue-Mode \"host\";\nAcquire::Retries \"3\";\n",
                    )?
                } else {
                    HostBridge::run_privileged(&["rm", "-f", "/etc/apt/apt.conf.d/99mithrandir-tuning"])?
                };
                if code == 0 {
                    Ok(if enable { "APT parallel tuning applied" } else { "APT parallel tuning removed" }.to_string())
                } else {
                    Err(format!("APT tuning failed: {}", err.trim()))
                }
            }
            "ubuntu_disable_apport_whoopsie" => {
                let action = if enable { "disable" } else { "enable" };
                let (code, _, err) = HostBridge::run_privileged(&[
                    "systemctl",
                    action,
                    "--now",
                    "apport.service",
                    "whoopsie.service",
                ])?;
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
            "zram_smart_vm" => {
                let has_zram = Path::new("/sys/block/zram0").exists();
                if enable {
                    let content = if has_zram {
                        "vm.swappiness=100\nvm.page-cluster=0\n"
                    } else {
                        "vm.swappiness=10\nvm.vfs_cache_pressure=50\n"
                    };
                    let (code, _, err) = HostBridge::run_privileged_with_stdin(
                        &["tee", "/etc/sysctl.d/99-mithrandir-vm.conf"],
                        content,
                    )?;
                    if code != 0 {
                        return Err(format!("Failed to write 99-mithrandir-vm.conf: {}", err.trim()));
                    }
                    let _ = HostBridge::run_privileged(&["sysctl", "-p", "/etc/sysctl.d/99-mithrandir-vm.conf"]);
                    Ok(if has_zram {
                        "ZRAM-aware VM tuning applied (swappiness=100, page-cluster=0)".to_string()
                    } else {
                        "Desktop VM tuning applied (swappiness=10, vfs_cache_pressure=50)".to_string()
                    })
                } else {
                    let (code, _, err) = HostBridge::run_privileged(&["rm", "-f", "/etc/sysctl.d/99-mithrandir-vm.conf"])?;
                    if code != 0 {
                        return Err(format!("Failed to remove 99-mithrandir-vm.conf: {}", err.trim()));
                    }
                    Ok("ZRAM/Desktop VM tuning config removed".to_string())
                }
            }
            "enable_mglru" => {
                let path = "/sys/kernel/mm/lru_gen/enabled";
                if !Path::new(path).exists() {
                    return Err("MGLRU (/sys/kernel/mm/lru_gen/enabled) not supported by this kernel".to_string());
                }
                let val = if enable { "0x0007\n" } else { "0x0000\n" };
                let (code, _, err) = HostBridge::run_privileged_with_stdin(&["tee", path], val)?;
                if code == 0 {
                    Ok(if enable { "MGLRU enabled (0x0007)" } else { "MGLRU disabled" }.to_string())
                } else {
                    Err(format!("Failed to toggle MGLRU: {}", err.trim()))
                }
            }
            "arm64_devfreq_perf" => {
                let Some(dev_path) = Self::find_arm64_gpu_devfreq() else {
                    return Err("No ARM64 GPU devfreq node found".to_string());
                };
                let gov_path = dev_path.join("governor");
                let target = if enable { "performance" } else { "simple_ondemand" };
                let (code, _, err) = HostBridge::run_privileged_with_stdin(
                    &["tee", &gov_path.to_string_lossy()],
                    &format!("{}\n", target),
                )?;
                if code == 0 {
                    Ok(format!("[Experimental] ARM64 GPU devfreq set to {}", target))
                } else {
                    Err(format!("Failed to set ARM64 devfreq governor: {}", err.trim()))
                }
            }
            "arm64_cpuidle_low_latency" => {
                let val = if enable { "1" } else { "0" };
                let script = format!(
                    "for f in /sys/devices/system/cpu/cpu*/cpuidle/state[1-9]*/disable; do [ -w \"$f\" ] && echo {} > \"$f\"; done",
                    val
                );
                let (code, _, err) = HostBridge::run_privileged(&["sh", "-c", &script])?;
                if code == 0 {
                    Ok(if enable {
                        "[Experimental] ARM64 deep PSCI idle states disabled for low latency".to_string()
                    } else {
                        "[Experimental] ARM64 deep PSCI idle states restored".to_string()
                    })
                } else {
                    Err(format!("Failed to toggle ARM64 cpuidle states: {}", err.trim()))
                }
            }
            "mobile_powersave_battery" => {
                if enable {
                    Self::gsettings_set(
                        "org.gnome.settings-daemon.plugins.power",
                        "sleep-inactive-battery-type",
                        "'suspend'",
                    )?;
                    Self::gsettings_set(
                        "org.gnome.settings-daemon.plugins.power",
                        "sleep-inactive-battery-timeout",
                        "300",
                    )?;
                    Ok("Mobile battery suspend set to 5 min (300s)".to_string())
                } else {
                    Self::gsettings_set(
                        "org.gnome.settings-daemon.plugins.power",
                        "sleep-inactive-battery-timeout",
                        "900",
                    )?;
                    Ok("Mobile battery suspend timeout restored to 15 min (900s)".to_string())
                }
            }
            "mobile_screen_blank" => {
                let val = if enable { "uint32 60" } else { "uint32 300" };
                Self::gsettings_set("org.gnome.desktop.session", "idle-delay", val)?;
                Ok(if enable {
                    "Mobile screen blank set to 60s".to_string()
                } else {
                    "Mobile screen blank restored to 300s".to_string()
                })
            }
            "mobile_oom_tuning" => {
                if crate::os_info::is_immutable_system() {
                    return Err("Read-only/immutable root filesystem detected; skipping /etc/sysctl.d write".to_string());
                }
                let conf_path = "/etc/sysctl.d/99-mithrandir-mobile-oom.conf";
                if enable {
                    let content = "vm.overcommit_memory=1\nvm.watermark_scale_factor=200\nvm.dirty_ratio=10\nvm.dirty_background_ratio=5\n";
                    let (code, _, err) =
                        HostBridge::run_privileged_with_stdin(&["tee", conf_path], content)?;
                    if code != 0 {
                        return Err(format!("Failed to write {}: {}", conf_path, err.trim()));
                    }
                    let _ = HostBridge::run_privileged(&["sysctl", "-p", conf_path]);
                    Ok("Mobile OOM & dirty ratio sysctl tuning applied".to_string())
                } else {
                    let (code, _, err) = HostBridge::run_privileged(&["rm", "-f", conf_path])?;
                    if code != 0 {
                        return Err(format!("Failed to remove {}: {}", conf_path, err.trim()));
                    }
                    Ok("Mobile OOM sysctl tuning removed".to_string())
                }
            }
            "mobile_journal_cap" => {
                if crate::os_info::is_immutable_system() {
                    return Err("Read-only/immutable root filesystem detected; skipping journald drop-in write".to_string());
                }
                let conf_dir = "/etc/systemd/journald.conf.d";
                let conf_path = "/etc/systemd/journald.conf.d/99-mithrandir-mobile.conf";
                if enable {
                    let _ = HostBridge::run_privileged(&["mkdir", "-p", conf_dir]);
                    let content = "[Journal]\nSystemMaxUse=100M\nRuntimeMaxUse=50M\n";
                    let (code, _, err) =
                        HostBridge::run_privileged_with_stdin(&["tee", conf_path], content)?;
                    if code != 0 {
                        return Err(format!("Failed to write {}: {}", conf_path, err.trim()));
                    }
                    let _ = HostBridge::run_privileged(&["systemctl", "restart", "systemd-journald"]);
                    Ok("Mobile journald storage cap enabled (100M / 50M)".to_string())
                } else {
                    let (code, _, err) = HostBridge::run_privileged(&["rm", "-f", conf_path])?;
                    if code != 0 {
                        return Err(format!("Failed to remove {}: {}", conf_path, err.trim()));
                    }
                    let _ = HostBridge::run_privileged(&["systemctl", "restart", "systemd-journald"]);
                    Ok("Mobile journald storage cap removed".to_string())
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
        assert_eq!(DesktopEnv::from_desktop_name("phosh"), DesktopEnv::Gnome);
        assert_eq!(DesktopEnv::from_desktop_name("gnome-mobile"), DesktopEnv::Gnome);
        assert_eq!(DesktopEnv::from_desktop_name("KDE"), DesktopEnv::Kde);
        assert_eq!(DesktopEnv::from_desktop_name("plasma"), DesktopEnv::Kde);
        assert_eq!(DesktopEnv::from_desktop_name("XFCE"), DesktopEnv::Other);
    }
}
