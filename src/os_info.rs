use std::fs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxDistro {
    Debian,
    Ubuntu,
    Fedora,
    Arch,
    CachyOS,
    OpenSuse,
    Gentoo,
    Mandriva,
    NixOS,
    Alpine,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsDetails {
    pub id: String,
    pub pretty_name: String,
    pub distro: LinuxDistro,
    pub version_id: Option<String>,
}

/// Parses /etc/os-release content natively into structured OS details.
pub fn parse_os_release(content: &str) -> OsDetails {
    let mut id = "linux".to_string();
    let mut pretty_name = "GNU/Linux".to_string();
    let mut id_like = Vec::new();
    let mut version_id = None;

    for line in content.lines() {
        let line = line.trim();
        if let Some(val) = line.strip_prefix("ID=") {
            id = val.trim_matches('"').trim_matches('\'').to_lowercase();
        } else if let Some(val) = line.strip_prefix("PRETTY_NAME=") {
            pretty_name = val.trim_matches('"').trim_matches('\'').to_string();
        } else if let Some(val) = line.strip_prefix("ID_LIKE=") {
            id_like = val
                .trim_matches('"')
                .trim_matches('\'')
                .split_whitespace()
                .map(|s| s.to_string())
                .collect();
        } else if let Some(val) = line.strip_prefix("VERSION_ID=") {
            version_id = Some(val.trim_matches('"').trim_matches('\'').to_string());
        }
    }

    let distro = match id.as_str() {
        "debian" => LinuxDistro::Debian,
        "ubuntu" | "linuxmint" | "pop" | "ubuntu-touch" | "ubports" => LinuxDistro::Ubuntu,
        "fedora" | "rhel" | "rocky" | "almalinux" | "centos" | "nobara" => LinuxDistro::Fedora,
        "arch" | "manjaro" | "endeavouros" => LinuxDistro::Arch,
        "cachyos" => LinuxDistro::CachyOS,
        "opensuse" | "opensuse-tumbleweed" | "opensuse-leap" | "suse" => LinuxDistro::OpenSuse,
        "gentoo" | "funtoo" | "calculate" => LinuxDistro::Gentoo,
        "openmandriva" | "mandriva" | "mageia" | "rosa" => LinuxDistro::Mandriva,
        "nixos" => LinuxDistro::NixOS,
        "alpine" | "postmarketos" | "pmos" | "nura" | "nuraos" => LinuxDistro::Alpine,
        _ => {
            if id_like.iter().any(|s| s == "fedora" || s == "rhel") {
                LinuxDistro::Fedora
            } else if id_like.iter().any(|s| s == "debian" || s == "ubuntu") {
                LinuxDistro::Debian
            } else if id_like.iter().any(|s| s == "arch") {
                LinuxDistro::Arch
            } else if id_like.iter().any(|s| s == "suse") {
                LinuxDistro::OpenSuse
            } else if id_like.iter().any(|s| s == "gentoo") {
                LinuxDistro::Gentoo
            } else if id_like.iter().any(|s| s == "mandriva" || s == "mageia") {
                LinuxDistro::Mandriva
            } else if id_like
                .iter()
                .any(|s| s == "alpine" || s == "postmarketos" || s == "nura")
            {
                LinuxDistro::Alpine
            } else {
                LinuxDistro::Unknown
            }
        }
    };

    OsDetails {
        id,
        pretty_name,
        distro,
        version_id,
    }
}

static OS_DETAILS_CACHE: std::sync::OnceLock<OsDetails> = std::sync::OnceLock::new();

/// Detects the current Linux distribution from /etc/os-release or host mount points (cached).
pub fn detect_os() -> OsDetails {
    OS_DETAILS_CACHE
        .get_or_init(|| {
            let candidates: [&str; 4] = if std::path::Path::new("/.flatpak-info").exists() {
                [
                    "/run/host/etc/os-release",
                    "/run/host/usr/lib/os-release",
                    "/etc/os-release",
                    "/usr/lib/os-release",
                ]
            } else {
                [
                    "/etc/os-release",
                    "/usr/lib/os-release",
                    "/run/host/etc/os-release",
                    "/run/host/usr/lib/os-release",
                ]
            };

            for path in &candidates {
                if let Ok(content) = fs::read_to_string(path) {
                    return parse_os_release(&content);
                }
            }

            parse_os_release("")
        })
        .clone()
}

impl OsDetails {
    /// Returns true if the detected OS is Nura OS or postmarketOS (formerly postmarketOS).
    pub fn is_nura_or_pmos(&self) -> bool {
        matches!(self.id.as_str(), "postmarketos" | "pmos" | "nura" | "nuraos")
            || {
                let pretty = self.pretty_name.to_lowercase();
                pretty.contains("postmarketos") || pretty.contains("nura")
            }
    }

    /// Returns true if the detected OS is Ubuntu Touch (UBports / Lomiri).
    pub fn is_ubuntu_touch(&self) -> bool {
        matches!(self.id.as_str(), "ubuntu-touch" | "ubports")
            || {
                let pretty = self.pretty_name.to_lowercase();
                pretty.contains("ubuntu touch") || pretty.contains("ubports")
            }
    }

    /// Returns true if the detected OS is a known GNU/Linux mobile distribution.
    pub fn is_linux_mobile_distro(&self) -> bool {
        self.is_nura_or_pmos()
            || self.is_ubuntu_touch()
            || matches!(self.id.as_str(), "mobian" | "droidian" | "pureos")
            || {
                let pretty = self.pretty_name.to_lowercase();
                pretty.contains("mobian")
                    || pretty.contains("droidian")
                    || pretty.contains("pureos")
            }
    }
}

/// Helper to check whether a desktop name corresponds to a GNU/Linux mobile shell.
pub fn is_mobile_desktop_name(val: &str) -> bool {
    let lower = val.to_lowercase();
    lower.contains("phosh")
        || lower.contains("gnome-mobile")
        || lower.contains("plasma-mobile")
        || lower.contains("sxmo")
        || lower.contains("lomiri")
        || lower.contains("ubuntu-touch")
        || lower.contains("unity8")
}

/// Returns true if running in a GNU/Linux mobile environment (Nura OS / postmarketOS,
/// Ubuntu Touch / Lomiri, Mobian, Droidian, PureOS, Phosh / GNOME Mobile / Plasma Mobile / Sxmo,
/// or devicetree handset chassis). Strictly excludes Android.
pub fn is_mobile_env() -> bool {
    if detect_os().is_linux_mobile_distro() {
        return true;
    }

    for var in ["XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP"] {
        if let Ok(val) = std::env::var(var) {
            if is_mobile_desktop_name(&val) {
                return true;
            }
        }
    }

    if let Ok(chassis) = fs::read_to_string("/sys/firmware/devicetree/base/chassis-type") {
        if chassis.trim_matches('\0').trim() == "handset" {
            return true;
        }
    }

    false
}

/// Returns the primary administrative group ('wheel' vs 'sudo') for a given distro.
pub fn get_admin_group_for_distro(distro: LinuxDistro) -> &'static str {
    match distro {
        LinuxDistro::Arch
        | LinuxDistro::CachyOS
        | LinuxDistro::Fedora
        | LinuxDistro::OpenSuse
        | LinuxDistro::Gentoo
        | LinuxDistro::Mandriva
        | LinuxDistro::Alpine => "wheel",
        _ => "sudo",
    }
}

/// Returns the administrative group for the active host.
pub fn get_admin_group() -> &'static str {
    let details = detect_os();
    get_admin_group_for_distro(details.distro)
}

/// Checks if the host has an immutable root filesystem (e.g., NixOS, ostree, or locked Ubuntu Touch).
pub fn is_immutable_system() -> bool {
    let details = detect_os();
    details.distro == LinuxDistro::NixOS
        || (details.is_ubuntu_touch() && !std::path::Path::new("/userdata/.writable_image").exists())
        || std::path::Path::new("/run/current-system").exists()
        || std::path::Path::new("/run/ostree-booted").exists()
        || std::path::Path::new("/run/host/run/ostree-booted").exists()
}

/// Checks if SELinux is active (common on Fedora, RHEL, CentOS, openSUSE).
pub fn is_selinux_active() -> bool {
    std::path::Path::new("/sys/fs/selinux").exists()
}

/// Dynamically generates 99-mithrandir-power.rules content targeting the appropriate admin group.
pub fn generate_udev_rule() -> String {
    let group = get_admin_group();
    generate_udev_rule_for_group(group)
}

/// Generates udev rules for a specific administrator group.
pub fn generate_udev_rule_for_group(group: &str) -> String {
    let safe_group = if !group.is_empty()
        && group.len() <= 32
        && group
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        group
    } else {
        "wheel"
    };
    format!(
        "# Mithrandir-RS Hardware Power Saver permissions\n\
        # Dynamically generated for group: {safe_group}\n\
        SUBSYSTEM==\"cpu\", ACTION==\"add\", RUN+=\"/bin/sh -c 'for f in /sys/devices/system/cpu/intel_pstate/no_turbo /sys/devices/system/cpu/cpufreq/boost /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor /sys/devices/system/cpu/cpu*/cpufreq/energy_performance_preference; do [ -e \\\"$f\\\" ] && chgrp {safe_group} \\\"$f\\\" && chmod g+w \\\"$f\\\"; done'\"\n\
        SUBSYSTEM==\"module\", KERNEL==\"pcie_aspm\", ACTION==\"add\", RUN+=\"/bin/sh -c '[ -e /sys/module/pcie_aspm/parameters/policy ] && chgrp {safe_group} /sys/module/pcie_aspm/parameters/policy && chmod g+w /sys/module/pcie_aspm/parameters/policy'\"\n",
        safe_group = safe_group
    )
}

/// Installs or updates the udev rule on the system.
/// Gracefully skips and notifies if run on NixOS or an immutable system.
pub fn install_udev_rule() -> Result<String, String> {
    let details = detect_os();
    if details.distro == LinuxDistro::NixOS || is_immutable_system() {
        return Err("NixOS detected: /etc is immutable. Please enable power saver services in your configuration.nix".to_string());
    }

    let rule_content = generate_udev_rule();
    let target_path = "/etc/udev/rules.d/99-mithrandir-power.rules";

    // Attempt direct write first
    if fs::write(target_path, &rule_content).is_ok() {
        return Ok(format!("Successfully installed udev rule to {}", target_path));
    }

    // Fall back to pkexec via HostBridge (no shell interpolation, Flatpak-compatible)
    let _ = crate::backend::host_bridge::HostBridge::run_privileged(&["mkdir", "-p", "/etc/udev/rules.d"]);
    let (code, _, stderr) = crate::backend::host_bridge::HostBridge::run_privileged_with_stdin(
        &["tee", target_path],
        &rule_content,
    )?;

    if code == 0 {
        let _ = crate::backend::host_bridge::HostBridge::run_privileged(&["udevadm", "control", "--reload"]);
        Ok(format!("Successfully installed udev rule to {}", target_path))
    } else {
        Err(format!("Failed to install udev rule: {}", stderr.trim()))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        get_admin_group_for_distro, is_mobile_desktop_name, parse_os_release, LinuxDistro,
    };

    #[test]
    fn detects_nura_os_as_alpine_and_nura_or_pmos() {
        let os = parse_os_release("ID=nura\nPRETTY_NAME=\"Nura OS\"\nID_LIKE=alpine\n");
        assert_eq!(os.distro, LinuxDistro::Alpine);
        assert!(os.is_nura_or_pmos());
        assert!(os.is_linux_mobile_distro());
    }

    #[test]
    fn detects_postmarketos_as_alpine_and_nura_or_pmos() {
        let os = parse_os_release("ID=postmarketos\nPRETTY_NAME=\"postmarketOS edge\"\nID_LIKE=alpine\n");
        assert_eq!(os.distro, LinuxDistro::Alpine);
        assert!(os.is_nura_or_pmos());
        assert!(os.is_linux_mobile_distro());
    }

    #[test]
    fn detects_id_like_alpine_as_alpine() {
        let os = parse_os_release("ID=custom-mobile\nPRETTY_NAME=\"Custom Mobile\"\nID_LIKE=\"alpine\"\n");
        assert_eq!(os.distro, LinuxDistro::Alpine);
        assert!(!os.is_nura_or_pmos());
    }

    #[test]
    fn alpine_uses_wheel_admin_group() {
        assert_eq!(get_admin_group_for_distro(LinuxDistro::Alpine), "wheel");
    }

    #[test]
    fn detects_ubuntu_touch_and_mobile_shells() {
        let os = parse_os_release("ID=ubuntu-touch\nPRETTY_NAME=\"Ubuntu Touch 24.04\"\n");
        assert_eq!(os.distro, LinuxDistro::Ubuntu);
        assert!(os.is_ubuntu_touch());
        assert!(os.is_linux_mobile_distro());
        assert_eq!(get_admin_group_for_distro(os.distro), "sudo");

        let mobian = parse_os_release("ID=mobian\nPRETTY_NAME=\"Mobian GNU/Linux\"\nID_LIKE=debian\n");
        assert_eq!(mobian.distro, LinuxDistro::Debian);
        assert!(mobian.is_linux_mobile_distro());

        assert!(is_mobile_desktop_name("Lomiri"));
        assert!(is_mobile_desktop_name("Phosh:GNOME"));
        assert!(is_mobile_desktop_name("gnome-mobile"));
        assert!(is_mobile_desktop_name("unity8"));
        assert!(!is_mobile_desktop_name("GNOME"));
    }
}
