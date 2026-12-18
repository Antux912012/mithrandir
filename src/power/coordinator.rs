use crate::kernel::bore;
use crate::power::profiles;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerPreset {
    Battery = 0,
    Balanced = 1,
    LowLatency = 2,
    Gaming = 3,
}

static ACTIVE_PRESET: AtomicU8 = AtomicU8::new(1); // Default to Balanced

impl PowerPreset {
    pub fn name(&self) -> &'static str {
        match self {
            PowerPreset::Battery => "Battery / Silent",
            PowerPreset::Balanced => "Balanced",
            PowerPreset::LowLatency => "Low-Latency / Workstation",
            PowerPreset::Gaming => "Max Performance / Gaming",
        }
    }

    pub fn from_u8(val: u8) -> Self {
        match val {
            0 => PowerPreset::Battery,
            2 => PowerPreset::LowLatency,
            3 => PowerPreset::Gaming,
            _ => PowerPreset::Balanced,
        }
    }

    pub fn as_u8(&self) -> u8 {
        *self as u8
    }
}

pub fn get_active_preset() -> PowerPreset {
    PowerPreset::from_u8(ACTIVE_PRESET.load(Ordering::SeqCst))
}

pub fn set_active_preset(preset: PowerPreset) {
    ACTIVE_PRESET.store(preset.as_u8(), Ordering::SeqCst);
}

/// Applies a complete Mithrandir power & kernel scheduler preset.
pub fn apply_preset(preset: PowerPreset) -> Result<(), String> {
    let (ppd_profile, governor, epp, boost, aspm, bore_val) = match preset {
        PowerPreset::Battery => {
            let gov = if cfg!(target_arch = "aarch64")
                && profiles::get_available_governors().iter().any(|g| g == "schedutil")
            {
                // On ARM64 (cpufreq-dt / scmi_cpufreq / apple-cpufreq), `powersave` pins
                // cores to minimum frequency; `schedutil` scales dynamically on demand.
                "schedutil"
            } else {
                "powersave"
            };
            (
                "power-saver",
                gov,
                "power",
                false,
                "powersupersave",
                false,
            )
        }
        PowerPreset::Balanced => {
            let avail = profiles::get_available_governors();
            let gov = if avail.iter().any(|g| g == "schedutil") {
                "schedutil"
            } else if avail.iter().any(|g| g == "powersave") {
                "powersave"
            } else {
                "performance"
            };
            (
                "balanced",
                gov,
                "balance_performance",
                true,
                "default",
                true,
            )
        }
        PowerPreset::LowLatency => {
            let pstate_active = profiles::get_pstate_mode().as_deref() == Some("active");
            let epp_ok = profiles::is_epp_supported();
            let avail = profiles::get_available_governors();
            let gov = if pstate_active && epp_ok && avail.iter().any(|g| g == "powersave") {
                // In intel_pstate/amd_pstate active mode with EPP, `performance` governor rejects
                // `balance_performance` EPP; `powersave` + `balance_performance` allows HWP/CPPC scaling.
                // On pre-HWP CPUs (e.g. Intel 4th Gen Haswell) without EPP, use `performance`.
                "powersave"
            } else if avail.iter().any(|g| g == "schedutil") {
                "schedutil"
            } else {
                "performance"
            };
            (
                "performance",
                gov,
                "balance_performance",
                true,
                "default",
                true,
            )
        }
        PowerPreset::Gaming => (
            "performance",
            "performance",
            "performance",
            true,
            "default",
            true,
        ),
    };

    // 1. power-profiles-daemon (unprivileged D-Bus call; optional on systems without PPD)
    if let Err(e) = profiles::set_power_profiles_daemon_profile(ppd_profile) {
        tracing::debug!("power-profiles-daemon unavailable or failed: {}", e);
    }

    // 2. Hardware Tunables (sysfs & procfs)
    // Attempt direct write first
    let mut needs_privileged_helper = false;
    let mut non_perm_errors = Vec::new();

    if bore::is_bore_supported() {
        if let Err(e) = bore::set_bore_state(bore_val) {
            if is_permission_error(&e) {
                needs_privileged_helper = true;
            } else {
                non_perm_errors.push(e);
            }
        }
    }

    if let Err(e) = profiles::set_governor(governor) {
        if is_permission_error(&e) {
            needs_privileged_helper = true;
        } else {
            non_perm_errors.push(e);
        }
    }

    let epp_supported = profiles::is_epp_supported();
    if epp_supported {
        if let Err(e) = profiles::set_epp(epp) {
            if is_permission_error(&e) {
                needs_privileged_helper = true;
            } else {
                non_perm_errors.push(e);
            }
        }
    }

    if profiles::find_amd_x3d_mode_path().is_some() {
        let x3d_mode = match preset {
            PowerPreset::Gaming => Some("cache"),
            PowerPreset::LowLatency => Some("frequency"),
            _ => None,
        };
        if let Some(mode) = x3d_mode {
            let _ = profiles::set_amd_x3d_mode(mode);
        }
    }

    if profiles::is_turbo_boost_supported() {
        if let Err(e) = profiles::set_turbo_boost(boost) {
            if is_permission_error(&e) {
                needs_privileged_helper = true;
            } else {
                non_perm_errors.push(e);
            }
        }
    }

    if let Err(e) = profiles::set_aspm_policy(aspm) {
        if is_permission_error(&e) {
            needs_privileged_helper = true;
        } else if !e.contains("Invalid argument") && !e.contains("Operation not supported") {
            non_perm_errors.push(e);
        }
    }

    // 4. If direct write needed root elevation, call privileged helper via pkexec
    if needs_privileged_helper {
        let epp_arg = if epp_supported { Some(epp) } else { None };
        run_privileged_helper(Some(bore_val), Some(governor), epp_arg, Some(boost), Some(aspm), false)?;
    }

    if !non_perm_errors.is_empty() {
        return Err(non_perm_errors.join("; "));
    }

    set_active_preset(preset);
    Ok(())
}

fn is_permission_error(e: &str) -> bool {
    let el = e.to_lowercase();
    el.contains("permission denied") || el.contains("os error 13") || el.contains("operation not permitted")
}

pub fn is_valid_sysfs_token(token: &str) -> bool {
    let t = token.trim();
    !t.is_empty()
        && t.len() <= 64
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Executes the privileged kernel & power state changes via `HostBridge::run_privileged` (compatible with both host and Flatpak sandbox).
pub fn run_privileged_helper(
    bore: Option<bool>,
    governor: Option<&str>,
    epp: Option<&str>,
    boost: Option<bool>,
    aspm: Option<&str>,
    persist: bool,
) -> Result<(), String> {
    let mut cmds = Vec::new();

    if let Some(b) = bore {
        let val = if b { "1" } else { "0" };
        cmds.push(format!(
            "[ -e /proc/sys/kernel/sched_bore ] && echo {} > /proc/sys/kernel/sched_bore || true",
            val
        ));
        if persist {
            cmds.push(format!(
                "mkdir -p /etc/sysctl.d && printf '# Generated by Mithrandir Kernel & Power Manager\\nkernel.sched_bore = {}\\n' > /etc/sysctl.d/99-mithrandir-scheduler.conf",
                val
            ));
        }
    }

    if let Some(g) = governor {
        let trimmed = g.trim();
        if !is_valid_sysfs_token(trimmed) {
            return Err(format!("Invalid CPU governor token: '{}'", trimmed));
        }
        cmds.push(format!(
            "for f in /sys/devices/system/cpu/cpu[0-9]*/cpufreq/scaling_governor; do [ -e \"$f\" ] && echo '{}' > \"$f\" 2>/dev/null || true; done",
            trimmed
        ));
    }

    if let Some(ep) = epp {
        let trimmed = ep.trim();
        if !is_valid_sysfs_token(trimmed) {
            return Err(format!("Invalid EPP token: '{}'", trimmed));
        }
        cmds.push(format!(
            "for f in /sys/devices/system/cpu/cpu[0-9]*/cpufreq/energy_performance_preference; do [ -e \"$f\" ] && echo '{}' > \"$f\" 2>/dev/null || true; done",
            trimmed
        ));
    }

    if let Some(bt) = boost {
        let intel_val = if bt { "0" } else { "1" };
        let amd_val = if bt { "1" } else { "0" };
        cmds.push(format!(
            "[ -e /sys/devices/system/cpu/intel_pstate/no_turbo ] && echo {} > /sys/devices/system/cpu/intel_pstate/no_turbo 2>/dev/null || true; [ -e /sys/devices/system/cpu/cpufreq/boost ] && echo {} > /sys/devices/system/cpu/cpufreq/boost 2>/dev/null || true",
            intel_val, amd_val
        ));
    }

    if let Some(asp) = aspm {
        let trimmed = asp.trim();
        if !is_valid_sysfs_token(trimmed) {
            return Err(format!("Invalid PCIe ASPM policy token: '{}'", trimmed));
        }
        cmds.push(format!(
            "[ -e /sys/module/pcie_aspm/parameters/policy ] && echo '{}' > /sys/module/pcie_aspm/parameters/policy 2>/dev/null || true",
            trimmed
        ));
    }

    if cmds.is_empty() {
        return Ok(());
    }

    if !crate::backend::host_bridge::HostBridge::is_flatpak()
        && std::path::Path::new("/usr/bin/mithrandir").is_file()
    {
        let mut helper_args: Vec<String> = vec![
            "/usr/bin/mithrandir".to_string(),
            "--apply-kernel-state".to_string(),
        ];
        if let Some(b) = bore {
            helper_args.push("--bore".to_string());
            helper_args.push(if b { "1" } else { "0" }.to_string());
        }
        if let Some(g) = governor {
            helper_args.push("--governor".to_string());
            helper_args.push(g.trim().to_string());
        }
        if let Some(ep) = epp {
            helper_args.push("--epp".to_string());
            helper_args.push(ep.trim().to_string());
        }
        if let Some(bt) = boost {
            helper_args.push("--boost".to_string());
            helper_args.push(if bt { "1" } else { "0" }.to_string());
        }
        if let Some(asp) = aspm {
            helper_args.push("--aspm".to_string());
            helper_args.push(asp.trim().to_string());
        }
        if persist {
            helper_args.push("--persist".to_string());
        }
        let arg_refs: Vec<&str> = helper_args.iter().map(|s| s.as_str()).collect();
        let (code, _, stderr) = crate::backend::host_bridge::HostBridge::run_privileged(&arg_refs)?;
        return if code == 0 {
            Ok(())
        } else {
            Err(format!("Privileged helper failed: {}", stderr.trim()))
        };
    }

    let script = cmds.join("; ");
    let (code, _, stderr) = crate::backend::host_bridge::HostBridge::run_privileged(&["sh", "-c", &script])?;
    if code == 0 {
        Ok(())
    } else {
        Err(format!("Privileged helper failed: {}", stderr.trim()))
    }
}

/// Directly applies kernel & power tunables with root privileges (called by `mithrandir --apply-kernel-state`).
pub fn apply_kernel_state_privileged(
    bore: Option<bool>,
    governor: Option<&str>,
    epp: Option<&str>,
    boost: Option<bool>,
    aspm: Option<&str>,
    persist: bool,
) -> Result<(), String> {
    let mut errors = Vec::new();

    if let Some(b) = bore {
        if bore::is_bore_supported() {
            if let Err(e) = bore::set_bore_state(b) {
                errors.push(e);
            }
        }
        if persist {
            if let Err(e) = bore::persist_bore_state(b) {
                errors.push(e);
            }
        }
    }

    if let Some(gov) = governor {
        let trimmed = gov.trim();
        if !is_valid_sysfs_token(trimmed) {
            errors.push(format!("Invalid CPU governor token: '{}'", trimmed));
        } else if let Err(e) = profiles::set_governor(trimmed) {
            errors.push(e);
        }
    }

    if let Some(ep) = epp {
        let trimmed = ep.trim();
        if !is_valid_sysfs_token(trimmed) {
            errors.push(format!("Invalid EPP token: '{}'", trimmed));
        } else if let Err(e) = profiles::set_epp(trimmed) {
            errors.push(e);
        }
    }

    if let Some(bt) = boost {
        if profiles::is_turbo_boost_supported() {
            if let Err(e) = profiles::set_turbo_boost(bt) {
                errors.push(e);
            }
        }
    }

    if let Some(asp) = aspm {
        let trimmed = asp.trim();
        if !is_valid_sysfs_token(trimmed) {
            errors.push(format!("Invalid PCIe ASPM policy token: '{}'", trimmed));
        } else if let Err(e) = profiles::set_aspm_policy(trimmed) {
            errors.push(e);
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}
