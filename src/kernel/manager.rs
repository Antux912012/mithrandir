use std::fs;
use std::path::Path;
use serde::{Deserialize, Serialize};
use crate::backend::distro::{DistroDetector, DistroFamily};
use crate::backend::host_bridge::HostBridge;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledKernel {
    pub version: String,
    pub vmlinuz_path: String,
    pub package_name: Option<String>,
    pub has_initramfs: bool,
    pub is_running: bool,
    pub is_cachyos: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KernelSecurityStatus {
    pub active_lsms: String,
    pub apparmor_active: bool,
    pub squashfs_supported: bool,
    pub cmdline: String,
}

pub struct KernelManager;

impl KernelManager {
    pub fn running_kernel() -> String {
        fs::read_to_string("/proc/sys/kernel/osrelease")
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| crate::kernel::bore::get_kernel_release())
    }

    pub fn security_status() -> KernelSecurityStatus {
        let active_lsms = fs::read_to_string("/sys/kernel/security/lsm")
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "unavailable".to_string());
        let apparmor_active = active_lsms
            .split(',')
            .any(|m| m.trim().eq_ignore_ascii_case("apparmor"));
        let squashfs_supported = fs::read_to_string("/proc/filesystems")
            .map(|s| s.lines().any(|l| l.split_whitespace().last() == Some("squashfs")))
            .unwrap_or(false)
            || Path::new("/sys/module/squashfs").exists();
        let cmdline = fs::read_to_string("/proc/cmdline")
            .map(|s| s.trim().to_string())
            .unwrap_or_default();

        KernelSecurityStatus {
            active_lsms,
            apparmor_active,
            squashfs_supported,
            cmdline,
        }
    }

    pub fn list_installed_kernels() -> Vec<InstalledKernel> {
        let running = Self::running_kernel();
        let mut kernels = Vec::new();

        if let Ok(entries) = fs::read_dir("/boot") {
            for entry in entries.flatten() {
                let fname = entry.file_name().to_string_lossy().to_string();
                if let Some(ver) = fname.strip_prefix("vmlinuz-") {
                    if ver.ends_with(".old") || ver.ends_with(".bak") || ver == "rescue" || ver.contains("rescue") {
                        continue;
                    }
                    let vmlinuz_path = entry.path().to_string_lossy().to_string();
                    let has_initramfs = Path::new(&format!("/boot/initrd.img-{}", ver)).exists()
                        || Path::new(&format!("/boot/initramfs-{}.img", ver)).exists()
                        || Path::new(&format!("/boot/initramfs-{}.img", ver.split('-').next().unwrap_or(ver))).exists();
                    let package_name = Self::resolve_owning_package(&vmlinuz_path);
                    let is_cachyos = ver.to_lowercase().contains("cachyos");
                    let is_running = Self::is_kernel_running(ver, &vmlinuz_path, &running);

                    kernels.push(InstalledKernel {
                        version: ver.to_string(),
                        vmlinuz_path,
                        package_name,
                        has_initramfs,
                        is_running,
                        is_cachyos,
                    });
                }
            }
        }

        kernels.sort_by(|a, b| b.version.cmp(&a.version));
        kernels
    }

    fn resolve_owning_package(path: &str) -> Option<String> {
        let distro = DistroDetector::detect();
        match distro.family {
            DistroFamily::Debian => {
                if let Ok((0, stdout, _)) = HostBridge::run_command("dpkg-query", &["-S", path]) {
                    return stdout.split(':').next().map(|s| s.trim().to_string());
                }
            }
            DistroFamily::Fedora => {
                if let Ok((0, stdout, _)) =
                    HostBridge::run_command("rpm", &["-qf", "--qf", "%{NAME}-%{VERSION}-%{RELEASE}", path])
                {
                    let pkg = stdout.trim();
                    if !pkg.is_empty() && !pkg.contains("not owned") {
                        return Some(pkg.to_string());
                    }
                }
            }
            DistroFamily::Arch => {
                if let Ok((0, stdout, _)) = HostBridge::run_command("pacman", &["-Qoq", path]) {
                    let pkg = stdout.trim();
                    if !pkg.is_empty() {
                        return Some(pkg.to_string());
                    }
                }
            }
            _ => {}
        }
        None
    }

    fn is_kernel_running(ver: &str, vmlinuz_path: &str, running: &str) -> bool {
        if ver == running {
            return true;
        }
        // Arch / CachyOS / Manjaro name images /boot/vmlinuz-<pkgbase> (e.g. vmlinuz-linux-cachyos)
        // while `uname -r` is <version>-<pkgbase>. Check /usr/lib/modules/<running>/pkgbase.
        for base in ["/usr/lib/modules", "/lib/modules"] {
            let pkgbase_path = format!("{}/{}/pkgbase", base, running);
            if let Ok(pkgbase) = fs::read_to_string(&pkgbase_path) {
                if pkgbase.trim() == ver {
                    return true;
                }
            }
            let mod_vmlinuz = format!("{}/{}/vmlinuz", base, running);
            if let (Ok(meta_boot), Ok(meta_mod)) = (fs::metadata(vmlinuz_path), fs::metadata(&mod_vmlinuz)) {
                if meta_boot.len() > 0 && meta_boot.len() == meta_mod.len() {
                    if let (Ok(b1), Ok(b2)) = (fs::read(vmlinuz_path), fs::read(&mod_vmlinuz)) {
                        if b1 == b2 {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    fn is_valid_pkg_name(name: &str) -> bool {
        !name.is_empty()
            && !name.starts_with('-')
            && name.len() <= 128
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-' | '_'))
    }

    pub fn remove_kernel(kernel: &InstalledKernel) -> Result<String, String> {
        if kernel.is_running {
            return Err(format!("Refusing to remove the currently running kernel ({})", kernel.version));
        }
        let installed = Self::list_installed_kernels();
        if installed.len() <= 1 && installed.iter().any(|k| k.version == kernel.version) {
            return Err("Refusing to remove the only installed kernel on the system".to_string());
        }

        let distro = DistroDetector::detect();
        let res = match distro.family {
            DistroFamily::Debian => {
                let pkg = kernel
                    .package_name
                    .clone()
                    .unwrap_or_else(|| format!("linux-image-{}", kernel.version));
                if !Self::is_valid_pkg_name(&pkg) {
                    return Err(format!("Invalid kernel package name: {}", pkg));
                }
                let headers = format!("linux-headers-{}", kernel.version);
                let mut args = vec!["apt-get", "remove", "-y", "--purge", pkg.as_str()];
                let has_headers = Self::is_valid_pkg_name(&headers)
                    && HostBridge::run_command("dpkg", &["-s", &headers])
                        .map(|(c, _, _)| c == 0)
                        .unwrap_or(false);
                if has_headers {
                    args.push(headers.as_str());
                }
                HostBridge::run_privileged(&args)?
            }
            DistroFamily::Fedora => {
                let pkg = kernel
                    .package_name
                    .clone()
                    .unwrap_or_else(|| format!("kernel-core-{}", kernel.version));
                if !Self::is_valid_pkg_name(&pkg) {
                    return Err(format!("Invalid kernel package name: {}", pkg));
                }
                HostBridge::run_privileged(&["dnf", "remove", "-y", &pkg])?
            }
            DistroFamily::Arch => {
                let pkg = kernel
                    .package_name
                    .as_deref()
                    .ok_or_else(|| format!("No pacman package owns {}", kernel.vmlinuz_path))?;
                if !Self::is_valid_pkg_name(pkg) {
                    return Err(format!("Invalid kernel package name: {}", pkg));
                }
                HostBridge::run_privileged(&["pacman", "-R", "--noconfirm", pkg])?
            }
            _ => return Err("Unsupported distro family for automated kernel removal".to_string()),
        };

        if res.0 == 0 {
            Ok(format!("Removed kernel {}", kernel.version))
        } else {
            Err(format!("Kernel removal failed ({}): {}", res.0, res.2.trim()))
        }
    }

    pub fn dkms_status() -> Option<String> {
        let (code, stdout, _) = HostBridge::run_command("dkms", &["status"]).ok()?;
        if code == 0 {
            let trimmed = stdout.trim();
            if trimmed.is_empty() {
                Some("No DKMS modules registered".to_string())
            } else {
                Some(trimmed.to_string())
            }
        } else {
            None
        }
    }

    pub fn rebuild_dkms() -> Result<String, String> {
        let ver = Self::running_kernel();
        let (code, _, err) = HostBridge::run_privileged(&["dkms", "autoinstall", "-k", &ver])?;
        if code == 0 {
            Ok(format!("DKMS modules rebuilt for {}", ver))
        } else {
            Err(format!("dkms autoinstall failed ({}): {}", code, err.trim()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::KernelManager;

    #[test]
    fn refuses_to_remove_running_kernel() {
        let k = super::InstalledKernel {
            version: "7.3.7-test".to_string(),
            vmlinuz_path: "/boot/vmlinuz-7.3.7-test".to_string(),
            package_name: None,
            has_initramfs: true,
            is_running: true,
            is_cachyos: true,
        };
        assert!(KernelManager::remove_kernel(&k).is_err());
    }
}
