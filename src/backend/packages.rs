use serde::{Deserialize, Serialize};
use crate::backend::distro::{DistroDetector, DistroFamily};
use crate::backend::host_bridge::HostBridge;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageItem {
    pub id: String,
    pub name: String,
    pub version: String,
    pub size_str: String,
    pub description: String,
    pub pkg_type: String, // "native", "flatpak", "snap", "python"
}

pub struct PackageManager;

impl PackageManager {
    pub fn list_packages(pkg_type: &str) -> Vec<PackageItem> {
        match pkg_type {
            "native" => Self::list_native_packages(),
            "flatpak" => Self::list_flatpak_packages(),
            "snap" => Self::list_snap_packages(),
            "python" => Self::list_python_packages(),
            "uv" => Self::list_uv_tools(),
            "conda" => Self::list_conda_envs(),
            "npm" => Self::list_npm_packages(),
            "container" => Self::list_container_images(),
            _ => Vec::new(),
        }
    }

    fn resolve_tool_bin(tool: &str, home_rel_candidates: &[&str]) -> Option<String> {
        if let Some(p) = HostBridge::which(tool) {
            return Some(p);
        }
        if let Ok(home) = std::env::var("HOME") {
            for rel in home_rel_candidates {
                let candidate = std::path::Path::new(&home).join(rel);
                if candidate.is_file() {
                    return Some(candidate.to_string_lossy().to_string());
                }
            }
        }
        None
    }

    fn list_native_packages() -> Vec<PackageItem> {
        let distro = DistroDetector::detect();
        let mut list = Vec::new();

        match distro.family {
            DistroFamily::Debian => {
                if let Ok((code, stdout, _)) = HostBridge::run_command(
                    "dpkg-query",
                    &["-W", "-f=${Package}\t${Version}\t${Installed-Size}\t${binary:Summary}\n"],
                ) {
                    if code == 0 {
                        for line in stdout.lines() {
                            let parts: Vec<&str> = line.split('\t').collect();
                            if parts.len() >= 4 {
                                let name = parts[0].to_string();
                                let version = parts[1].to_string();
                                let size_kb = parts[2].parse::<f64>().unwrap_or(0.0);
                                let size_str = if size_kb > 1024.0 {
                                    format!("{:.1} MB", size_kb / 1024.0)
                                } else {
                                    format!("{:.0} KB", size_kb)
                                };
                                let desc = parts[3].to_string();

                                list.push(PackageItem {
                                    id: name.clone(),
                                    name,
                                    version,
                                    size_str,
                                    description: desc,
                                    pkg_type: "native".to_string(),
                                });
                            }
                        }
                    }
                }
            }
            DistroFamily::Fedora => {
                if let Ok((code, stdout, _)) = HostBridge::run_command(
                    "rpm",
                    &["-qa", "--qf", "%{NAME}\t%{VERSION}-%{RELEASE}\t%{SIZE}\t%{SUMMARY}\n"],
                ) {
                    if code == 0 {
                        for line in stdout.lines() {
                            let parts: Vec<&str> = line.split('\t').collect();
                            if parts.len() >= 4 {
                                let name = parts[0].to_string();
                                let version = parts[1].to_string();
                                let size_b = parts[2].parse::<f64>().unwrap_or(0.0);
                                let size_str = format!("{:.1} MB", size_b / (1024.0 * 1024.0));
                                let desc = parts[3].to_string();

                                list.push(PackageItem {
                                    id: name.clone(),
                                    name,
                                    version,
                                    size_str,
                                    description: desc,
                                    pkg_type: "native".to_string(),
                                });
                            }
                        }
                    }
                }
            }
            DistroFamily::Arch => {
                if let Ok((code, stdout, _)) = HostBridge::run_command("pacman", &["-Qe"]) {
                    if code == 0 {
                        for line in stdout.lines() {
                            let parts: Vec<&str> = line.split_whitespace().collect();
                            if parts.len() >= 2 {
                                list.push(PackageItem {
                                    id: parts[0].to_string(),
                                    name: parts[0].to_string(),
                                    version: parts[1].to_string(),
                                    size_str: "native".to_string(),
                                    description: "Arch Linux Package".to_string(),
                                    pkg_type: "native".to_string(),
                                });
                            }
                        }
                    }
                }
            }
            DistroFamily::Alpine => {
                if let Ok((code, stdout, _)) = HostBridge::run_command("apk", &["info", "-v"]) {
                    if code == 0 {
                        for line in stdout.lines() {
                            if let Some((name, version)) = parse_apk_info_line(line) {
                                list.push(PackageItem {
                                    id: name.clone(),
                                    name,
                                    version,
                                    size_str: "apk".to_string(),
                                    description: "Alpine / Nura OS Package".to_string(),
                                    pkg_type: "native".to_string(),
                                });
                            }
                        }
                    }
                }
            }
            _ => {
                // Fallback attempt: dpkg or rpm
                if let Ok((code, stdout, _)) = HostBridge::run_command("dpkg-query", &["-W", "-f=${Package}\t${Version}\t${Installed-Size}\t${binary:Summary}\n"]) {
                    if code == 0 {
                        for line in stdout.lines() {
                            let parts: Vec<&str> = line.split('\t').collect();
                            if parts.len() >= 4 {
                                list.push(PackageItem {
                                    id: parts[0].to_string(),
                                    name: parts[0].to_string(),
                                    version: parts[1].to_string(),
                                    size_str: format!("{:.1} MB", parts[2].parse::<f64>().unwrap_or(0.0) / 1024.0),
                                    description: parts[3].to_string(),
                                    pkg_type: "native".to_string(),
                                });
                            }
                        }
                    }
                }
            }
        }

        list.sort_by_key(|a| a.name.to_lowercase());
        list
    }

    fn list_flatpak_packages() -> Vec<PackageItem> {
        let mut list = Vec::new();
        if let Ok((code, stdout, _)) = HostBridge::run_command("flatpak", &["list", "--app", "--columns=application,version,size,description"]) {
            if code == 0 {
                for line in stdout.lines() {
                    let parts: Vec<&str> = line.split('\t').collect();
                    if parts.len() >= 4 {
                        list.push(PackageItem {
                            id: parts[0].to_string(),
                            name: parts[0].to_string(),
                            version: parts[1].to_string(),
                            size_str: parts[2].to_string(),
                            description: parts[3].to_string(),
                            pkg_type: "flatpak".to_string(),
                        });
                    }
                }
            }
        }
        list
    }

    fn list_snap_packages() -> Vec<PackageItem> {
        let mut list = Vec::new();
        if let Ok((0, stdout, _)) = HostBridge::run_command("snap", &["list"]) {
            for (idx, line) in stdout.lines().enumerate() {
                if idx == 0 {
                    continue;
                }
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 4 {
                    let tracking = parts.get(3).copied().unwrap_or("-");
                    let publisher = parts.get(4).copied().unwrap_or("-");
                    list.push(PackageItem {
                        id: parts[0].to_string(),
                        name: parts[0].to_string(),
                        version: parts[1].to_string(),
                        size_str: format!("rev {}", parts[2]),
                        description: format!("Snap ({}, {})", tracking, publisher),
                        pkg_type: "snap".to_string(),
                    });
                }
            }
        }
        list.sort_by_key(|a| a.name.to_lowercase());
        list
    }

    fn list_python_packages() -> Vec<PackageItem> {
        let mut list = Vec::new();
        let pip_bin = Self::resolve_tool_bin("pip", &[".local/bin/pip"])
            .or_else(|| Self::resolve_tool_bin("pip3", &[".local/bin/pip3"]));
        if let Some(bin) = pip_bin {
            if let Ok((0, stdout, _)) = HostBridge::run_command(&bin, &["list", "--format=json"]) {
                if let Ok(val) = serde_json::from_str::<Vec<serde_json::Value>>(&stdout) {
                    for item in val {
                        let name = item["name"].as_str().unwrap_or("").to_string();
                        let ver = item["version"].as_str().unwrap_or("").to_string();
                        if !name.is_empty() {
                            list.push(PackageItem {
                                id: name.clone(),
                                name,
                                version: ver,
                                size_str: "pip".to_string(),
                                description: "Python (pip) Package".to_string(),
                                pkg_type: "python".to_string(),
                            });
                        }
                    }
                }
            }
        }
        list.sort_by_key(|a| a.name.to_lowercase());
        list
    }

    fn list_uv_tools() -> Vec<PackageItem> {
        let mut list = Vec::new();
        if let Some(bin) = Self::resolve_tool_bin("uv", &[".local/bin/uv", ".cargo/bin/uv"]) {
            if let Ok((0, stdout, _)) = HostBridge::run_command(&bin, &["tool", "list"]) {
                list = Self::parse_uv_tool_list(&stdout);
            }
        }
        list
    }

    pub fn parse_uv_tool_list(stdout: &str) -> Vec<PackageItem> {
        let mut list = Vec::new();
        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('-') {
                continue;
            }
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if !parts.is_empty() {
                let name = parts[0].to_string();
                let ver = parts
                    .get(1)
                    .map(|v| v.trim_start_matches('v').to_string())
                    .unwrap_or_else(|| "-".to_string());
                list.push(PackageItem {
                    id: name.clone(),
                    name,
                    version: ver,
                    size_str: "uv tool".to_string(),
                    description: "uv Isolated CLI Tool".to_string(),
                    pkg_type: "uv".to_string(),
                });
            }
        }
        list.sort_by_key(|a| a.name.to_lowercase());
        list
    }

    fn find_conda_bin() -> Option<String> {
        Self::resolve_tool_bin(
            "conda",
            &[
                "miniconda3/bin/conda",
                "anaconda3/bin/conda",
                "miniforge3/bin/conda",
                "mambaforge/bin/conda",
                ".conda/bin/conda",
            ],
        )
        .or_else(|| Self::resolve_tool_bin("mamba", &["miniforge3/bin/mamba", "mambaforge/bin/mamba"]))
        .or_else(|| Self::resolve_tool_bin("micromamba", &[".local/bin/micromamba"]))
    }

    fn list_conda_envs() -> Vec<PackageItem> {
        let mut list = Vec::new();
        if let Some(bin) = Self::find_conda_bin() {
            if let Ok((0, stdout, _)) = HostBridge::run_command(&bin, &["env", "list", "--json"]) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&stdout) {
                    if let Some(envs) = val.get("envs").and_then(|e| e.as_array()) {
                        for env_val in envs {
                            if let Some(path_str) = env_val.as_str() {
                                let name = std::path::Path::new(path_str)
                                    .file_name()
                                    .map(|s| s.to_string_lossy().to_string())
                                    .unwrap_or_else(|| path_str.to_string());
                                let is_base = !path_str.contains("/envs/");
                                list.push(PackageItem {
                                    id: path_str.to_string(),
                                    name: if is_base {
                                        format!("base ({})", name)
                                    } else {
                                        name
                                    },
                                    version: if is_base { "base" } else { "env" }.to_string(),
                                    size_str: "conda".to_string(),
                                    description: path_str.to_string(),
                                    pkg_type: "conda".to_string(),
                                });
                            }
                        }
                    }
                }
            }
        }
        list.sort_by_key(|a| a.name.to_lowercase());
        list
    }

    fn list_npm_packages() -> Vec<PackageItem> {
        let mut list = Vec::new();
        if let Some(bin) = Self::resolve_tool_bin("npm", &[".nvm/current/bin/npm", ".local/bin/npm"]) {
            if let Ok((0, stdout, _)) =
                HostBridge::run_command(&bin, &["list", "-g", "--depth=0", "--json"])
            {
                list = Self::parse_npm_list_json(&stdout);
            }
        }
        list
    }

    pub fn parse_npm_list_json(stdout: &str) -> Vec<PackageItem> {
        let mut list = Vec::new();
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(stdout) {
            if let Some(deps) = val.get("dependencies").and_then(|d| d.as_object()) {
                for (name, info) in deps {
                    let ver = info["version"].as_str().unwrap_or("-").to_string();
                    list.push(PackageItem {
                        id: name.clone(),
                        name: name.clone(),
                        version: ver,
                        size_str: "npm -g".to_string(),
                        description: "Global npm Package".to_string(),
                        pkg_type: "npm".to_string(),
                    });
                }
            }
        }
        list.sort_by_key(|a| a.name.to_lowercase());
        list
    }

    fn list_container_images() -> Vec<PackageItem> {
        let mut list = Vec::new();
        for engine in ["podman", "docker"] {
            if Self::resolve_tool_bin(engine, &[]).is_none() {
                continue;
            }
            if let Ok((0, stdout, _)) = HostBridge::run_command(
                engine,
                &[
                    "images",
                    "--format",
                    "{{.Repository}}:{{.Tag}}\t{{.ID}}\t{{.Size}}\t{{.CreatedSince}}",
                ],
            ) {
                list.extend(Self::parse_container_images(engine, &stdout));
            }
        }
        list.sort_by_key(|a| a.name.to_lowercase());
        list
    }

    pub fn parse_container_images(engine: &str, stdout: &str) -> Vec<PackageItem> {
        let mut list = Vec::new();
        for line in stdout.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() >= 3 {
                let repo_tag = parts[0].trim();
                let img_id = parts[1].trim();
                let size = parts[2].trim();
                let created = parts.get(3).map(|s| s.trim()).unwrap_or("-");
                list.push(PackageItem {
                    id: format!("{}|{}", engine, img_id),
                    name: repo_tag.to_string(),
                    version: img_id.chars().take(12).collect(),
                    size_str: size.to_string(),
                    description: format!("{} image ({})", engine, created),
                    pkg_type: "container".to_string(),
                });
            }
        }
        list
    }

    pub fn validate_uninstall_target(pkg: &PackageItem) -> Result<(), String> {
        if pkg.id.is_empty() || pkg.id.starts_with('-') || pkg.id.contains('\0') {
            return Err(format!("Invalid package identifier: '{}'", pkg.id));
        }

        match pkg.pkg_type.as_str() {
            "native" => {
                if !pkg
                    .id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+' | ':'))
                {
                    return Err(format!("Invalid native package identifier: '{}'", pkg.id));
                }
                let lower = pkg.id.to_ascii_lowercase();
                let base_name = lower.split(':').next().unwrap_or(&lower);
                const PROTECTED_BASE_PKGS: &[&str] = &[
                    "linux",
                    "linux-image",
                    "linux-generic",
                    "kernel",
                    "kernel-core",
                    "systemd",
                    "glibc",
                    "libc6",
                    "bash",
                    "sudo",
                    "coreutils",
                    "dpkg",
                    "rpm",
                    "apt",
                    "dnf",
                    "pacman",
                    "flatpak",
                    "grub",
                    "grub2",
                    "grub-common",
                    "initramfs-tools",
                    "dracut",
                    "base",
                ];
                if PROTECTED_BASE_PKGS.contains(&base_name) || base_name.starts_with("linux-image-") {
                    return Err(format!(
                        "Refusing to remove critical base OS package '{}'",
                        pkg.id
                    ));
                }
            }
            "flatpak" => {
                if pkg.id.contains("..")
                    || !pkg
                        .id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '/' | ':'))
                {
                    return Err(format!("Invalid Flatpak reference: '{}'", pkg.id));
                }
            }
            "snap" => {
                if !pkg
                    .id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-')
                {
                    return Err(format!("Invalid Snap package name: '{}'", pkg.id));
                }
            }
            "pip" => {
                if !pkg
                    .id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                {
                    return Err(format!("Invalid pip package name: '{}'", pkg.id));
                }
            }
            "cargo" => {
                if !pkg
                    .id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                {
                    return Err(format!("Invalid cargo package name: '{}'", pkg.id));
                }
            }
            "npm" | "brew" => {
                if pkg.id.contains("..")
                    || !pkg
                        .id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@' | '/'))
                {
                    return Err(format!("Invalid {} package name: '{}'", pkg.pkg_type, pkg.id));
                }
            }
            "conda" => {
                if pkg.version == "base" {
                    return Err("Refusing to remove the base Conda environment".to_string());
                }
                let home = std::env::var("HOME")
                    .map_err(|_| "HOME environment variable not set".to_string())?;
                let canon_home = std::fs::canonicalize(&home)
                    .map_err(|e| format!("Failed to resolve HOME: {}", e))?;
                let canon_env = std::fs::canonicalize(&pkg.id)
                    .map_err(|e| format!("Invalid Conda environment path '{}': {}", pkg.id, e))?;
                let has_envs_component = canon_env.components().any(|c| c.as_os_str() == "envs");
                if !canon_env.starts_with(&canon_home) || !has_envs_component || canon_env == canon_home {
                    return Err(format!(
                        "Refusing to remove Conda environment outside $HOME/*/envs/*: '{}'",
                        pkg.id
                    ));
                }
            }
            _ => {
                return Err(format!("Unsupported package type: {}", pkg.pkg_type));
            }
        }
        Ok(())
    }

    pub fn uninstall_package(pkg: &PackageItem) -> Result<(), String> {
        Self::validate_uninstall_target(pkg)?;
        let distro = DistroDetector::detect();
        let res = match pkg.pkg_type.as_str() {
            "native" => match distro.family {
                DistroFamily::Debian => HostBridge::run_privileged(&["apt-get", "remove", "-y", &pkg.id]),
                DistroFamily::Fedora => HostBridge::run_privileged(&["dnf", "remove", "-y", &pkg.id]),
                DistroFamily::Arch => HostBridge::run_privileged(&["pacman", "-R", "--noconfirm", &pkg.id]),
                DistroFamily::Suse => HostBridge::run_privileged(&["zypper", "--non-interactive", "remove", &pkg.id]),
                DistroFamily::Alpine => HostBridge::run_privileged(&["apk", "del", &pkg.id]),
                _ => Err(format!("Unsupported native package manager for distro family: {:?}", distro.family)),
            },
            "flatpak" => HostBridge::run_command("flatpak", &["uninstall", "-y", &pkg.id]),
            "snap" => HostBridge::run_privileged(&["snap", "remove", &pkg.id]),
            "python" => {
                let bin = Self::resolve_tool_bin("pip", &[".local/bin/pip"])
                    .or_else(|| Self::resolve_tool_bin("pip3", &[".local/bin/pip3"]))
                    .unwrap_or_else(|| "pip".to_string());
                let first = HostBridge::run_command(&bin, &["uninstall", "-y", &pkg.id])?;
                if first.0 != 0 && first.2.contains("externally-managed-environment") {
                    HostBridge::run_command(
                        &bin,
                        &["uninstall", "-y", "--break-system-packages", &pkg.id],
                    )
                } else {
                    Ok(first)
                }
            }
            "uv" => {
                let bin = Self::resolve_tool_bin("uv", &[".local/bin/uv", ".cargo/bin/uv"])
                    .ok_or_else(|| "uv binary not found".to_string())?;
                HostBridge::run_command(&bin, &["tool", "uninstall", &pkg.id])
            }
            "conda" => {
                if pkg.version == "base" {
                    return Err("Refusing to remove the base Conda environment".to_string());
                }
                let bin = Self::find_conda_bin()
                    .ok_or_else(|| "conda/mamba binary not found".to_string())?;
                HostBridge::run_command(&bin, &["env", "remove", "-y", "-p", &pkg.id])
            }
            "npm" => {
                let bin = Self::resolve_tool_bin("npm", &[".nvm/current/bin/npm", ".local/bin/npm"])
                    .unwrap_or_else(|| "npm".to_string());
                let first = HostBridge::run_command(&bin, &["uninstall", "-g", &pkg.id])?;
                if first.0 != 0
                    && (first.2.contains("EACCES") || first.2.contains("permission denied"))
                {
                    // Never pass a user-writable $HOME binary to pkexec; only elevate system npm.
                    if bin == "npm" || bin.starts_with("/usr/") {
                        HostBridge::run_privileged(&["npm", "uninstall", "-g", &pkg.id])
                    } else {
                        Err("Permission denied uninstalling user-local npm package; refused to elevate user-writable npm binary".to_string())
                    }
                } else {
                    Ok(first)
                }
            }
            "container" => {
                let (engine, img_id) = pkg
                    .id
                    .split_once('|')
                    .ok_or_else(|| "Invalid container image identifier".to_string())?;
                if engine != "podman" && engine != "docker" {
                    return Err(format!("Unsupported container engine: '{}'", engine));
                }
                if img_id.is_empty() || img_id.starts_with('-') {
                    return Err(format!("Invalid container image ID: '{}'", img_id));
                }
                HostBridge::run_command(engine, &["rmi", "-f", img_id])
            }
            _ => return Err("Unknown package type".to_string()),
        }?;

        if res.0 == 0 {
            Ok(())
        } else {
            Err(format!("Uninstallation failed with exit code {}: {}", res.0, res.2))
        }
    }
}

fn parse_apk_info_line(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bytes = trimmed.as_bytes();
    for i in (1..bytes.len().saturating_sub(1)).rev() {
        if bytes[i] == b'-' && bytes[i + 1].is_ascii_digit() {
            let name = &trimmed[..i];
            let version = &trimmed[i + 1..];
            if !name.is_empty() && !version.is_empty() {
                return Some((name.to_string(), version.to_string()));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{parse_apk_info_line, PackageManager};

    #[test]
    fn parses_apk_info_lines() {
        assert_eq!(
            parse_apk_info_line("postmarketos-ui-phosh-1.2.3-r0"),
            Some(("postmarketos-ui-phosh".to_string(), "1.2.3-r0".to_string()))
        );
        assert_eq!(
            parse_apk_info_line("busybox-1.36.1-r29"),
            Some(("busybox".to_string(), "1.36.1-r29".to_string()))
        );
        assert_eq!(
            parse_apk_info_line("libstdc++-14.2.0-r4"),
            Some(("libstdc++".to_string(), "14.2.0-r4".to_string()))
        );
        assert_eq!(parse_apk_info_line(""), None);
    }

    #[test]
    fn parses_uv_tool_list() {
        let sample = "ruff v0.8.4\n- ruff\npytest v8.3.4\n- pytest\n";
        let items = PackageManager::parse_uv_tool_list(sample);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "pytest");
        assert_eq!(items[0].version, "8.3.4");
    }

    #[test]
    fn parses_npm_global_json() {
        let sample = r#"{"dependencies":{"typescript":{"version":"5.7.2"}}}"#;
        let items = PackageManager::parse_npm_list_json(sample);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "typescript");
        assert_eq!(items[0].version, "5.7.2");
    }

    #[test]
    fn parses_container_images() {
        let sample = "localhost/ubuntu-snap-builder:latest\tec6323793647\t828 MB\t27 hours ago\n";
        let items = PackageManager::parse_container_images("podman", sample);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "podman|ec6323793647");
        assert_eq!(items[0].size_str, "828 MB");
    }
}
