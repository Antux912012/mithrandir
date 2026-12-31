use std::fs;
use std::path::Path;
use zbus::blocking::Connection;

pub const DEFAULT_CPU_SYSFS_DIR: &str = "/sys/devices/system/cpu";
pub const DEFAULT_PCIE_ASPM_PATH: &str = "/sys/module/pcie_aspm/parameters/policy";

pub const INTEL_NO_TURBO_REL: &str = "intel_pstate/no_turbo";
pub const AMD_BOOST_REL: &str = "cpufreq/boost";

pub const HADESS_DEST: &str = "net.hadess.PowerProfiles";
pub const HADESS_PATH: &str = "/net/hadess/PowerProfiles";
pub const HADESS_INTERFACE: &str = "net.hadess.PowerProfiles";

pub const UPOWER_DEST: &str = "org.freedesktop.UPower.PowerProfiles";
pub const UPOWER_PATH: &str = "/org/freedesktop/UPower/PowerProfiles";
pub const UPOWER_INTERFACE: &str = "org.freedesktop.UPower.PowerProfiles";

// ================= CPU FREQUENCY GOVERNORS =================

pub fn get_available_governors() -> Vec<String> {
    get_available_governors_at(Path::new(DEFAULT_CPU_SYSFS_DIR))
}

pub fn get_available_governors_at(cpu_dir: &Path) -> Vec<String> {
    let p = cpu_dir.join("cpu0/cpufreq/scaling_available_governors");
    if let Ok(content) = fs::read_to_string(p) {
        return content
            .split_whitespace()
            .map(|s| s.to_string())
            .collect();
    }
    vec![
        "performance".to_string(),
        "powersave".to_string(),
        "schedutil".to_string(),
        "ondemand".to_string(),
    ]
}

pub fn get_current_governor() -> Option<String> {
    get_current_governor_at(Path::new(DEFAULT_CPU_SYSFS_DIR))
}

pub fn get_current_governor_at(cpu_dir: &Path) -> Option<String> {
    let p = cpu_dir.join("cpu0/cpufreq/scaling_governor");
    fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

pub fn set_governor(governor: &str) -> Result<(), String> {
    set_governor_at(Path::new(DEFAULT_CPU_SYSFS_DIR), governor)
}

pub fn is_cpu_online(cpu_entry: &Path) -> bool {
    let online_path = cpu_entry.join("online");
    // cpu0 typically has no `online` file and is always online
    match fs::read_to_string(&online_path) {
        Ok(s) => s.trim() != "0",
        Err(_) => true,
    }
}

fn write_online_cpu_cpufreq(cpu_dir: &Path, attr: &str, value: &str) -> Result<(), String> {
    let mut any_written = false;
    let mut errors: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(cpu_dir) {
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().to_string();
            if fname.starts_with("cpu")
                && fname[3..].chars().all(|c| c.is_ascii_digit())
                && is_cpu_online(&entry.path())
            {
                let attr_path = entry.path().join("cpufreq").join(attr);
                if attr_path.exists() {
                    match fs::write(&attr_path, value.trim()) {
                        Ok(_) => any_written = true,
                        Err(e) => {
                            errors.push(format!(
                                "Failed to write {} on {}: {}",
                                attr,
                                attr_path.display(),
                                e
                            ));
                        }
                    }
                }
            }
        }
    }
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    if !any_written {
        return Err(format!("No cpufreq {} files found", attr));
    }
    Ok(())
}

pub fn set_governor_at(cpu_dir: &Path, governor: &str) -> Result<(), String> {
    let trimmed = governor.trim();
    if !crate::power::coordinator::is_valid_sysfs_token(trimmed) {
        return Err(format!("Invalid CPU governor token: '{}'", trimmed));
    }
    write_online_cpu_cpufreq(cpu_dir, "scaling_governor", trimmed)
}

// ================= ENERGY PERFORMANCE PREFERENCE (EPP) =================

pub fn get_available_epp() -> Vec<String> {
    get_available_epp_at(Path::new(DEFAULT_CPU_SYSFS_DIR))
}

pub fn get_available_epp_at(cpu_dir: &Path) -> Vec<String> {
    let p = cpu_dir.join("cpu0/cpufreq/energy_performance_available_preferences");
    if let Ok(content) = fs::read_to_string(p) {
        return content
            .split_whitespace()
            .map(|s| s.to_string())
            .collect();
    }
    Vec::new()
}

pub fn get_current_epp() -> Option<String> {
    get_current_epp_at(Path::new(DEFAULT_CPU_SYSFS_DIR))
}

pub fn get_current_epp_at(cpu_dir: &Path) -> Option<String> {
    let p = cpu_dir.join("cpu0/cpufreq/energy_performance_preference");
    fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

pub fn is_epp_supported() -> bool {
    is_epp_supported_at(Path::new(DEFAULT_CPU_SYSFS_DIR))
}

pub fn is_epp_supported_at(cpu_dir: &Path) -> bool {
    if let Ok(entries) = fs::read_dir(cpu_dir) {
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().to_string();
            if fname.starts_with("cpu")
                && fname[3..].chars().all(|c| c.is_ascii_digit())
                && entry.path().join("cpufreq/energy_performance_preference").exists()
            {
                return true;
            }
        }
    }
    false
}

/// Returns the active pstate driver mode (`"active"`, `"passive"`, `"guided"`, etc.)
/// for `intel_pstate` or `amd_pstate` if present.
pub fn get_pstate_mode() -> Option<String> {
    get_pstate_mode_at(Path::new(DEFAULT_CPU_SYSFS_DIR))
}

pub fn get_pstate_mode_at(cpu_dir: &Path) -> Option<String> {
    for rel in ["intel_pstate/status", "amd_pstate/status"] {
        if let Ok(s) = fs::read_to_string(cpu_dir.join(rel)) {
            let mode = s.trim().to_string();
            if !mode.is_empty() && mode != "off" && mode != "disable" {
                return Some(mode);
            }
        }
    }
    None
}

/// Checks whether Ryzen X3D 3D V-Cache mode switching (`/sys/bus/platform/drivers/amd_x3d_vcache/*/amd_x3d_mode`) is supported.
pub fn find_amd_x3d_mode_path() -> Option<std::path::PathBuf> {
    let dir = Path::new("/sys/bus/platform/drivers/amd_x3d_vcache");
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let candidate = entry.path().join("amd_x3d_mode");
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn set_amd_x3d_mode(mode: &str) -> Result<(), String> {
    let trimmed = mode.trim();
    if !crate::native_ffi::is_valid_sysfs_token(trimmed) {
        return Err(format!("Invalid amd_x3d_mode token: '{}'", trimmed));
    }
    let Some(path) = find_amd_x3d_mode_path() else {
        return Err("amd_x3d_vcache not supported on this CPU".to_string());
    };
    fs::write(&path, trimmed)
        .map_err(|e| format!("Failed to set amd_x3d_mode to {}: {}", trimmed, e))
}

pub fn set_epp(epp: &str) -> Result<(), String> {
    set_epp_at(Path::new(DEFAULT_CPU_SYSFS_DIR), epp)
}

pub fn set_epp_at(cpu_dir: &Path, epp: &str) -> Result<(), String> {
    let trimmed = epp.trim();
    if !crate::power::coordinator::is_valid_sysfs_token(trimmed) {
        return Err(format!("Invalid EPP token: '{}'", trimmed));
    }
    write_online_cpu_cpufreq(cpu_dir, "energy_performance_preference", trimmed)
}

// ================= CPU TURBO BOOST =================

pub fn is_turbo_boost_supported() -> bool {
    is_turbo_boost_supported_at(Path::new(DEFAULT_CPU_SYSFS_DIR))
}

pub fn is_turbo_boost_supported_at(cpu_dir: &Path) -> bool {
    cpu_dir.join(INTEL_NO_TURBO_REL).exists() || cpu_dir.join(AMD_BOOST_REL).exists()
}

pub fn is_turbo_boost_enabled() -> Option<bool> {
    is_turbo_boost_enabled_at(Path::new(DEFAULT_CPU_SYSFS_DIR))
}

pub fn is_turbo_boost_enabled_at(cpu_dir: &Path) -> Option<bool> {
    // Intel: 0 = Turbo enabled, 1 = Turbo disabled
    let intel_path = cpu_dir.join(INTEL_NO_TURBO_REL);
    if let Ok(content) = fs::read_to_string(&intel_path) {
        return match content.trim() {
            "0" => Some(true),
            "1" => Some(false),
            _ => None,
        };
    }

    // AMD: 1 = Boost enabled, 0 = Boost disabled
    let amd_path = cpu_dir.join(AMD_BOOST_REL);
    if let Ok(content) = fs::read_to_string(&amd_path) {
        return match content.trim() {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        };
    }

    None
}

pub fn set_turbo_boost(enable: bool) -> Result<(), String> {
    set_turbo_boost_at(Path::new(DEFAULT_CPU_SYSFS_DIR), enable)
}

pub fn set_turbo_boost_at(cpu_dir: &Path, enable: bool) -> Result<(), String> {
    let mut updated = false;

    let intel_path = cpu_dir.join(INTEL_NO_TURBO_REL);
    if intel_path.exists() {
        let val = if enable { "0\n" } else { "1\n" };
        fs::write(&intel_path, val)
            .map_err(|e| format!("Failed to set Intel Turbo Boost: {}", e))?;
        updated = true;
    }

    let amd_path = cpu_dir.join(AMD_BOOST_REL);
    if amd_path.exists() {
        let val = if enable { "1\n" } else { "0\n" };
        fs::write(&amd_path, val)
            .map_err(|e| format!("Failed to set AMD Boost: {}", e))?;
        updated = true;
    }

    if !updated {
        return Err("No CPU turbo boost control interface detected".to_string());
    }
    Ok(())
}

// ================= PCIE ASPM =================

pub fn get_current_aspm_policy() -> Option<String> {
    get_current_aspm_policy_at(Path::new(DEFAULT_PCIE_ASPM_PATH))
}

pub fn get_current_aspm_policy_at(aspm_path: &Path) -> Option<String> {
    let content = fs::read_to_string(aspm_path).ok()?;
    if let (Some(start), Some(end)) = (content.find('['), content.find(']')) {
        if end > start + 1 {
            return Some(content[start + 1..end].trim().to_string());
        }
    }
    let trimmed = content.trim();
    if !trimmed.is_empty() {
        Some(trimmed.to_string())
    } else {
        None
    }
}

pub fn set_aspm_policy(policy: &str) -> Result<(), String> {
    set_aspm_policy_at(Path::new(DEFAULT_PCIE_ASPM_PATH), policy)
}

pub fn set_aspm_policy_at(aspm_path: &Path, policy: &str) -> Result<(), String> {
    let trimmed = policy.trim();
    if !crate::power::coordinator::is_valid_sysfs_token(trimmed) {
        return Err(format!("Invalid PCIe ASPM policy token: '{}'", trimmed));
    }
    if aspm_path.exists() {
        fs::write(aspm_path, trimmed)
            .map_err(|e| format!("Failed to write PCIe ASPM policy to {}: {}", aspm_path.display(), e))
    } else {
        Ok(()) // Gracefully ignore if ASPM tunable does not exist
    }
}

// ================= POWER PROFILES DAEMON (D-BUS) =================

static SYSTEM_BUS: std::sync::Mutex<Option<Connection>> = std::sync::Mutex::new(None);

fn system_connection() -> Result<Connection, String> {
    let mut guard = SYSTEM_BUS
        .lock()
        .map_err(|_| "System D-Bus mutex poisoned".to_string())?;
    if let Some(ref conn) = *guard {
        return Ok(conn.clone());
    }
    let conn = Connection::system().map_err(|e| format!("System D-Bus unavailable: {}", e))?;
    *guard = Some(conn.clone());
    Ok(conn)
}

pub fn get_power_profiles_daemon_active_profile() -> Result<String, String> {
    let conn = system_connection()?;

    // Try net.hadess.PowerProfiles first
    if let Ok(proxy) = zbus::blocking::Proxy::new(&conn, HADESS_DEST, HADESS_PATH, HADESS_INTERFACE) {
        if let Ok(active) = proxy.get_property::<String>("ActiveProfile") {
            return Ok(active);
        }
    }

    // Try org.freedesktop.UPower.PowerProfiles fallback
    if let Ok(proxy) = zbus::blocking::Proxy::new(&conn, UPOWER_DEST, UPOWER_PATH, UPOWER_INTERFACE) {
        if let Ok(active) = proxy.get_property::<String>("ActiveProfile") {
            return Ok(active);
        }
    }

    Err("power-profiles-daemon is not active or reachable on system bus".to_string())
}

pub fn set_power_profiles_daemon_profile(profile: &str) -> Result<(), String> {
    let conn = system_connection()?;

    // Try net.hadess.PowerProfiles
    if let Ok(proxy) = zbus::blocking::Proxy::new(&conn, HADESS_DEST, HADESS_PATH, HADESS_INTERFACE) {
        if proxy.set_property("ActiveProfile", profile).is_ok() {
            return Ok(());
        }
    }

    // Try org.freedesktop.UPower.PowerProfiles fallback
    if let Ok(proxy) = zbus::blocking::Proxy::new(&conn, UPOWER_DEST, UPOWER_PATH, UPOWER_INTERFACE) {
        if proxy.set_property("ActiveProfile", profile).is_ok() {
            return Ok(());
        }
    }

    Err(format!(
        "Failed to set profile '{}' via power-profiles-daemon D-Bus",
        profile
    ))
}
