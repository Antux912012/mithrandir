use std::fs;
use std::path::{Path, PathBuf};
use serde::{Deserialize, Serialize};
use crate::backend::host_bridge::HostBridge;
use crate::power::coordinator::{apply_preset, get_active_preset, PowerPreset};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GamingToolStatus {
    pub gamemoded: bool,
    pub mangohud: bool,
    pub gamescope: bool,
    pub steam: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GamingOptimization {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub is_applied: bool,
    pub available: bool,
}

const GAMING_SYSCTL_PATH: &str = "/etc/sysctl.d/99-mithrandir-gaming.conf";

pub struct GamingOptimizer;

impl GamingOptimizer {
    fn has_cmd(cmd: &str) -> bool {
        HostBridge::which(cmd).is_some()
    }

    pub fn tool_status() -> GamingToolStatus {
        GamingToolStatus {
            gamemoded: Self::has_cmd("gamemoded"),
            mangohud: Self::has_cmd("mangohud"),
            gamescope: Self::has_cmd("gamescope"),
            steam: Self::has_cmd("steam") || Path::new("/usr/bin/steam").exists(),
        }
    }

    fn read_sysctl(proc_rel: &str) -> Option<String> {
        let path = format!("/proc/sys/{}", proc_rel);
        fs::read_to_string(path).ok().map(|s| s.trim().to_string())
    }

    fn env_conf_path() -> Option<PathBuf> {
        std::env::var("HOME")
            .ok()
            .filter(|h| !h.is_empty())
            .map(|h| Path::new(&h).join(".config/environment.d/99-mithrandir-gaming.conf"))
    }

    fn write_gaming_sysctl(max_map: bool, split_lock: bool, nmi_off: bool) -> Result<(), String> {
        let mut lines = Vec::new();
        if max_map {
            lines.push("vm.max_map_count=2147483642");
        }
        if split_lock {
            lines.push("kernel.split_lock_mitigate=0");
        }
        if nmi_off {
            lines.push("kernel.nmi_watchdog=0");
        }

        if lines.is_empty() {
            let (code, _, err) = HostBridge::run_privileged(&["rm", "-f", GAMING_SYSCTL_PATH])?;
            if code != 0 {
                return Err(format!("Failed to remove {}: {}", GAMING_SYSCTL_PATH, err.trim()));
            }
            return Ok(());
        }

        let body = lines.join("\n") + "\n";
        let (code, _, err) = HostBridge::run_privileged_with_stdin(&["tee", GAMING_SYSCTL_PATH], &body)?;
        if code != 0 {
            return Err(format!("sysctl write failed ({}): {}", code, err.trim()));
        }
        let (pcode, _, perr) = HostBridge::run_privileged(&["sysctl", "-p", GAMING_SYSCTL_PATH])?;
        if pcode == 0 {
            Ok(())
        } else {
            Err(format!("sysctl apply failed ({}): {}", pcode, perr.trim()))
        }
    }

    pub fn list_optimizations() -> Vec<GamingOptimization> {
        let tools = Self::tool_status();
        let active_preset = get_active_preset();
        let max_map_on = Self::read_sysctl("vm/max_map_count")
            .and_then(|v| v.parse::<u64>().ok())
            .is_some_and(|v| v >= 2147483642);
        let split_lock_off = Self::read_sysctl("kernel/split_lock_mitigate")
            .is_some_and(|v| v == "0");
        let nmi_off = Self::read_sysctl("kernel/nmi_watchdog")
            .is_some_and(|v| v == "0");
        let gamemode_on = HostBridge::run_command("systemctl", &["--user", "is-active", "gamemoded"])
            .ok()
            .is_some_and(|(c, out, _)| c == 0 && out.trim() == "active");
        let shader_env_on = Self::env_conf_path().is_some_and(|p| p.is_file());

        vec![
            GamingOptimization {
                id: "gaming_power_profile".to_string(),
                title: "Max Performance Power & CPU Governor".to_string(),
                subtitle: "Activates Gaming Power Preset (performance governor, EPP performance, Turbo Boost)".to_string(),
                is_applied: active_preset == PowerPreset::Gaming,
                available: true,
            },
            GamingOptimization {
                id: "gaming_vm_max_map_count".to_string(),
                title: "SteamOS vm.max_map_count (2147483642)".to_string(),
                subtitle: "Prevents out-of-memory crashes in Proton, DX12, and modern AAA games".to_string(),
                is_applied: max_map_on,
                available: true,
            },
            GamingOptimization {
                id: "gaming_split_lock_mitigate".to_string(),
                title: "Disable Split-Lock Mitigation (split_lock_mitigate=0)".to_string(),
                subtitle: "Eliminates severe frame-time stalls in affected Windows/Proton titles".to_string(),
                is_applied: split_lock_off,
                available: Path::new("/proc/sys/kernel/split_lock_mitigate").exists(),
            },
            GamingOptimization {
                id: "gaming_nmi_watchdog_off".to_string(),
                title: "Disable NMI Watchdog (nmi_watchdog=0)".to_string(),
                subtitle: "Reduces periodic interrupt jitter and frees a hardware PMU counter".to_string(),
                is_applied: nmi_off,
                available: Path::new("/proc/sys/kernel/nmi_watchdog").exists(),
            },
            GamingOptimization {
                id: "gaming_gamemode_service".to_string(),
                title: "Enable Feral GameMode Daemon (gamemoded)".to_string(),
                subtitle: if tools.gamemoded {
                    "Enables systemd --user gamemoded for automatic priority and I/O boosting".to_string()
                } else {
                    "gamemoded not installed on this system".to_string()
                },
                is_applied: gamemode_on,
                available: tools.gamemoded,
            },
            GamingOptimization {
                id: "gaming_shader_cache_env".to_string(),
                title: "Expand GPU Shader Disk Cache (12 GB)".to_string(),
                subtitle: "Sets MESA_SHADER_CACHE_MAX_SIZE=12G and NVIDIA __GL_SHADER_DISK_CACHE_SIZE".to_string(),
                is_applied: shader_env_on,
                available: true,
            },
        ]
    }

    pub fn set_optimization(id: &str, enable: bool) -> Result<String, String> {
        let mut max_map = Self::read_sysctl("vm/max_map_count")
            .and_then(|v| v.parse::<u64>().ok())
            .is_some_and(|v| v >= 2147483642);
        let mut split_lock = Self::read_sysctl("kernel/split_lock_mitigate").is_some_and(|v| v == "0");
        let mut nmi_off = Self::read_sysctl("kernel/nmi_watchdog").is_some_and(|v| v == "0");

        match id {
            "gaming_power_profile" => {
                let target = if enable { PowerPreset::Gaming } else { PowerPreset::Balanced };
                apply_preset(target)?;
                Ok(if enable {
                    "Gaming performance power preset activated"
                } else {
                    "Balanced power preset restored"
                }
                .to_string())
            }
            "gaming_vm_max_map_count" => {
                max_map = enable;
                Self::write_gaming_sysctl(max_map, split_lock, nmi_off)?;
                if !enable {
                    let _ = HostBridge::run_privileged(&["sysctl", "-w", "vm.max_map_count=1048576"]);
                }
                Ok(if enable {
                    "vm.max_map_count set to 2147483642"
                } else {
                    "vm.max_map_count restored to modern distro default (1048576)"
                }
                .to_string())
            }
            "gaming_split_lock_mitigate" => {
                split_lock = enable;
                Self::write_gaming_sysctl(max_map, split_lock, nmi_off)?;
                if !enable {
                    let _ = HostBridge::run_privileged(&["sysctl", "-w", "kernel.split_lock_mitigate=1"]);
                }
                Ok(if enable {
                    "kernel.split_lock_mitigate disabled for gaming"
                } else {
                    "kernel.split_lock_mitigate restored (1)"
                }
                .to_string())
            }
            "gaming_nmi_watchdog_off" => {
                nmi_off = enable;
                Self::write_gaming_sysctl(max_map, split_lock, nmi_off)?;
                if !enable {
                    let _ = HostBridge::run_privileged(&["sysctl", "-w", "kernel.nmi_watchdog=1"]);
                }
                Ok(if enable {
                    "kernel.nmi_watchdog disabled"
                } else {
                    "kernel.nmi_watchdog restored (1)"
                }
                .to_string())
            }
            "gaming_gamemode_service" => {
                let args = if enable {
                    ["--user", "enable", "--now", "gamemoded"]
                } else {
                    ["--user", "disable", "--now", "gamemoded"]
                };
                let (code, _, err) = HostBridge::run_command("systemctl", &args)?;
                if code == 0 {
                    Ok(if enable { "GameMode service enabled" } else { "GameMode service disabled" }.to_string())
                } else {
                    Err(format!("systemctl --user failed: {}", err.trim()))
                }
            }
            "gaming_shader_cache_env" => {
                let path = Self::env_conf_path()
                    .ok_or_else(|| "HOME directory unavailable".to_string())?;
                if enable {
                    if let Some(parent) = path.parent() {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    let content = "MESA_SHADER_CACHE_MAX_SIZE=12G\n__GL_SHADER_DISK_CACHE_SIZE=12884901888\n__GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1\n";
                    fs::write(&path, content).map_err(|e| e.to_string())?;
                    Ok("Shader disk cache expanded to 12 GB (takes effect on next login/game)".to_string())
                } else {
                    let _ = fs::remove_file(&path);
                    Ok("Gaming shader cache override removed".to_string())
                }
            }
            _ => Err("Unknown gaming optimization ID".to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GamingOptimizer;

    #[test]
    fn lists_gaming_optimizations() {
        let items = GamingOptimizer::list_optimizations();
        assert!(items.len() >= 5);
        assert!(items.iter().any(|i| i.id == "gaming_vm_max_map_count"));
    }
}
