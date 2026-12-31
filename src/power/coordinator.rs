use crate::kernel::bore;
use crate::native_ffi;
use crate::power::profiles;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};

const GLAMDRING_HELPER_PATH: &str = "/usr/libexec/mithrandir-glamdring-helper";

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

/// Returns `true` on immutable Linux hosts where direct `/etc` mutation should be skipped.
pub fn is_immutable_distro() -> bool {
    Path::new("/run/ostree-booted").exists()
        || Path::new("/run/bootc").exists()
        || Path::new("/etc/NIXOS").exists()
}

/// Generates a declarative `sysctl.d` snippet for immutable hosts.
pub fn declarative_bore_snippet(enable: bool) -> String {
    let val = if enable { "1" } else { "0" };
    format!("# /etc/sysctl.d/99-mithrandir-scheduler.conf\nkernel.sched_bore = {val}\n")
}

/// Applies a complete Mithrandir power & kernel scheduler preset.
pub fn apply_preset(preset: PowerPreset) -> Result<(), String> {
    let (ppd_profile, governor, epp, boost, aspm, bore_val) = match preset {
        PowerPreset::Battery => {
            let gov = if cfg!(target_arch = "aarch64")
                && profiles::get_available_governors().iter().any(|g| g == "schedutil")
            {
                "schedutil"
            } else {
                "powersave"
            };
            ("power-saver", gov, "power", false, "powersupersave", false)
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
            ("balanced", gov, "balance_performance", true, "default", true)
        }
        PowerPreset::LowLatency => {
            let pstate_active = profiles::get_pstate_mode().as_deref() == Some("active");
            let epp_ok = profiles::is_epp_supported();
            let avail = profiles::get_available_governors();
            let gov = if pstate_active && epp_ok && avail.iter().any(|g| g == "powersave") {
                "powersave"
            } else if avail.iter().any(|g| g == "schedutil") {
                "schedutil"
            } else {
                "performance"
            };
            ("performance", gov, "balance_performance", true, "default", true)
        }
        PowerPreset::Gaming => ("performance", "performance", "performance", true, "default", true),
    };

    if let Err(e) = profiles::set_power_profiles_daemon_profile(ppd_profile) {
        tracing::debug!("power-profiles-daemon unavailable or failed: {}", e);
    }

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

    let mut x3d_mode_arg: Option<&str> = None;
    if profiles::find_amd_x3d_mode_path().is_some() {
        let x3d_mode = match preset {
            PowerPreset::Gaming => Some("cache"),
            PowerPreset::LowLatency => Some("frequency"),
            _ => None,
        };
        if let Some(mode) = x3d_mode {
            x3d_mode_arg = Some(mode);
            if let Err(e) = profiles::set_amd_x3d_mode(mode) {
                if is_permission_error(&e) {
                    needs_privileged_helper = true;
                } else {
                    non_perm_errors.push(e);
                }
            }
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

    if needs_privileged_helper {
        let epp_arg = if epp_supported { Some(epp) } else { None };
        run_privileged_helper_ext(
            Some(bore_val),
            Some(governor),
            epp_arg,
            Some(boost),
            Some(aspm),
            x3d_mode_arg,
            false,
        )?;
    }

    if !non_perm_errors.is_empty() {
        return Err(non_perm_errors.join("; "));
    }

    set_active_preset(preset);
    Ok(())
}

fn is_permission_error(e: &str) -> bool {
    let el = e.to_lowercase();
    el.contains("permission denied")
        || el.contains("os error 13")
        || el.contains("operation not permitted")
}

pub fn is_valid_sysfs_token(token: &str) -> bool {
    native_ffi::is_valid_sysfs_token(token.trim())
}

/// Executes privileged kernel and power state changes through
/// `/usr/libexec/mithrandir-glamdring-helper` with zero shell invocation.
pub fn run_privileged_helper(
    bore: Option<bool>,
    governor: Option<&str>,
    epp: Option<&str>,
    boost: Option<bool>,
    aspm: Option<&str>,
    persist: bool,
) -> Result<(), String> {
    run_privileged_helper_ext(bore, governor, epp, boost, aspm, None, persist)
}

/// Extended variant of [`run_privileged_helper`] that also forwards `--set-amd-x3d`.
pub fn run_privileged_helper_ext(
    bore: Option<bool>,
    governor: Option<&str>,
    epp: Option<&str>,
    boost: Option<bool>,
    aspm: Option<&str>,
    amd_x3d: Option<&str>,
    persist: bool,
) -> Result<(), String> {
    let mut helper_args: Vec<String> = vec![GLAMDRING_HELPER_PATH.to_string()];

    if let Some(b) = bore {
        let val = if b { "1" } else { "0" };
        helper_args.push("--set-bore".to_string());
        helper_args.push(val.to_string());
        if persist {
            if is_immutable_distro() {
                return Err(format!(
                    "Immutable distro detected. Apply this snippet declaratively:\n{}",
                    declarative_bore_snippet(b)
                ));
            }
            helper_args.push("--persist-sysctl".to_string());
            helper_args.push(val.to_string());
        }
    }

    if let Some(g) = governor {
        let trimmed = g.trim();
        if !is_valid_sysfs_token(trimmed) {
            return Err(format!("Invalid CPU governor token: '{}'", trimmed));
        }
        helper_args.push("--set-governor".to_string());
        helper_args.push(trimmed.to_string());
    }

    if let Some(ep) = epp {
        let trimmed = ep.trim();
        if !is_valid_sysfs_token(trimmed) {
            return Err(format!("Invalid EPP token: '{}'", trimmed));
        }
        helper_args.push("--set-epp".to_string());
        helper_args.push(trimmed.to_string());
    }

    if let Some(bt) = boost {
        helper_args.push("--set-turbo".to_string());
        helper_args.push(if bt { "1" } else { "0" }.to_string());
    }

    if let Some(asp) = aspm {
        let trimmed = asp.trim();
        if !is_valid_sysfs_token(trimmed) {
            return Err(format!("Invalid PCIe ASPM policy token: '{}'", trimmed));
        }
        helper_args.push("--set-aspm".to_string());
        helper_args.push(trimmed.to_string());
    }

    if let Some(x3d) = amd_x3d {
        let trimmed = x3d.trim();
        if trimmed != "cache" && trimmed != "frequency" {
            return Err(format!("Invalid AMD X3D mode token: '{}'", trimmed));
        }
        helper_args.push("--set-amd-x3d".to_string());
        helper_args.push(trimmed.to_string());
    }

    if helper_args.len() == 1 {
        return Ok(());
    }

    let arg_refs: Vec<&str> = helper_args.iter().map(|s| s.as_str()).collect();
    let (code, stdout, stderr) = crate::backend::host_bridge::HostBridge::run_privileged(&arg_refs)?;
    if code == 0 {
        Ok(())
    } else {
        let detail = if !stderr.trim().is_empty() {
            stderr.trim().to_string()
        } else {
            stdout.trim().to_string()
        };
        Err(format!("Glamdring helper failed (exit {code}): {detail}"))
    }
}

/// Directly applies kernel & power tunables with root privileges.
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
