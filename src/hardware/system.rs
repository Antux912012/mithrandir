use std::fs;
use super::resolve_sys_path;

#[derive(Debug, Clone)]
pub struct SystemInfo {
    pub vendor: String,
    pub product_name: String,
    pub product_version: String,
    pub bios_vendor: String,
    pub bios_version: String,
    pub bios_date: String,
    pub ec_firmware_release: String,
    pub is_coreboot: bool,
    pub board_name: String,
    pub chassis_type: String,
    pub cpu_model: String,
    pub cpu_cores: usize,
    pub cpu_threads: usize,
}

impl SystemInfo {
    pub fn collect() -> Self {
        let dt_model = fs::read_to_string(resolve_sys_path("/proc/device-tree/model"))
            .ok()
            .map(|s| s.trim_matches('\0').trim().to_string())
            .filter(|s| !s.is_empty());

        let vendor = read_sysfs_string("/sys/class/dmi/id/sys_vendor").unwrap_or_else(|| {
            if dt_model.as_deref().is_some_and(|m| m.contains("Raspberry Pi")) {
                "Raspberry Pi Foundation".into()
            } else if dt_model.as_deref().is_some_and(|m| m.contains("Apple")) {
                "Apple Inc.".into()
            } else {
                "Unknown Vendor".into()
            }
        });
        let product_name = read_sysfs_string("/sys/class/dmi/id/product_name")
            .or_else(|| dt_model.clone())
            .unwrap_or_else(|| "Unknown Model".into());
        let product_version = read_sysfs_string("/sys/class/dmi/id/product_version").unwrap_or_else(|| "Standard".into());
        let bios_vendor = read_sysfs_string("/sys/class/dmi/id/bios_vendor").unwrap_or_else(|| {
            if dt_model.is_some() { "Device Tree (DTB)".into() } else { "Unknown Vendor".into() }
        });
        let bios_version = read_sysfs_string("/sys/class/dmi/id/bios_version").unwrap_or_else(|| "Unknown BIOS".into());
        let bios_date = read_sysfs_string("/sys/class/dmi/id/bios_date").unwrap_or_else(|| "Unknown Date".into());
        let ec_firmware_release = read_sysfs_string("/sys/class/dmi/id/ec_firmware_release").unwrap_or_else(|| "Not reported".into());
        let has_cb_sysfs = resolve_sys_path("/sys/firmware/coreboot").exists();
        let is_coreboot = has_cb_sysfs
            || bios_vendor.to_lowercase().contains("coreboot")
            || bios_vendor.to_lowercase().contains("dasharo")
            || bios_vendor.to_lowercase().contains("mrchromebox")
            || bios_vendor.to_lowercase().contains("libreboot")
            || bios_version.to_lowercase().contains("coreboot");
        let board_name = read_sysfs_string("/sys/class/dmi/id/board_name")
            .or(dt_model)
            .unwrap_or_else(|| "Unknown Board".into());
        let raw_chassis = read_sysfs_string("/sys/class/dmi/id/chassis_type").unwrap_or_else(|| "3".into());
        let chassis_type = decode_chassis_type(&raw_chassis);

        let (cpu_model, cpu_cores, cpu_threads) = parse_cpuinfo();

        Self {
            vendor,
            product_name,
            product_version,
            bios_vendor,
            bios_version,
            bios_date,
            ec_firmware_release,
            is_coreboot,
            board_name,
            chassis_type,
            cpu_model,
            cpu_cores,
            cpu_threads,
        }
    }

    pub fn full_device_name(&self) -> String {
        if self.product_version.to_lowercase() != "none"
            && !self.product_version.is_empty()
            && self.product_version.to_lowercase() != "standard"
        {
            format!("{} {}", self.vendor, self.product_version)
        } else {
            format!("{} {}", self.vendor, self.product_name)
        }
    }

    pub fn replacement_search_query(&self) -> String {
        format!("{} {} parts replacement", self.vendor, self.product_version)
    }
}

fn read_sysfs_string(path_str: &str) -> Option<String> {
    let path = resolve_sys_path(path_str);
    if path.exists() {
        if let Ok(content) = fs::read_to_string(path) {
            let trimmed = content.trim().to_string();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

pub fn decode_chassis_type(code_str: &str) -> String {
    let code: u32 = code_str.parse().unwrap_or(0);
    match code {
        3 => "Desktop".into(),
        8 => "Portable".into(),
        9 => "Laptop".into(),
        10 => "Notebook".into(),
        11 => "Hand Held".into(),
        12 => "Docking Station".into(),
        13 => "All in One".into(),
        14 => "Sub Notebook".into(),
        30 => "Tablet".into(),
        31 => "Convertible 2-in-1".into(),
        32 => "Detachable".into(),
        _ => "Personal Computer".into(),
    }
}

pub fn parse_cpuinfo() -> (String, usize, usize) {
    let mut model = "Unknown CPU".to_string();
    let mut arm_hw = String::new();
    let mut threads = 0;
    let mut core_ids = std::collections::HashSet::new();
    let mut has_ht = false;

    let path = resolve_sys_path("/proc/cpuinfo");
    if let Ok(content) = fs::read_to_string(path) {
        for line in content.lines() {
            if line.starts_with("model name") || line.starts_with("Model") {
                if let Some(pos) = line.find(':') {
                    if model == "Unknown CPU" {
                        let val = line[pos + 1..].trim();
                        if !val.is_empty() {
                            model = val.to_string();
                        }
                    }
                }
            } else if line.starts_with("Hardware") {
                if let Some(pos) = line.find(':') {
                    let val = line[pos + 1..].trim();
                    if !val.is_empty() && arm_hw.is_empty() {
                        arm_hw = val.to_string();
                    }
                }
            } else if line.starts_with("flags") && line.contains(" ht ") {
                has_ht = true;
            } else if line.starts_with("processor") {
                threads += 1;
            } else if line.starts_with("core id") {
                if let Some(pos) = line.find(':') {
                    let id_str = line[pos + 1..].trim();
                    core_ids.insert(id_str.to_string());
                }
            }
        }
    }

    if model == "Unknown CPU" {
        if !arm_hw.is_empty() {
            model = arm_hw;
        } else if let Ok(dt_model) = fs::read_to_string(resolve_sys_path("/proc/device-tree/model")) {
            let clean = dt_model.trim_matches('\0').trim();
            if !clean.is_empty() {
                model = clean.to_string();
            }
        } else if cfg!(target_arch = "aarch64") {
            model = "ARM64 Processor".to_string();
        }
    }

    let cores = if !core_ids.is_empty() {
        core_ids.len()
    } else if threads > 0 {
        if has_ht && !cfg!(target_arch = "aarch64") {
            (threads / 2).max(1)
        } else {
            threads
        }
    } else {
        1
    };

    (
        model,
        if cores == 0 { 1 } else { cores },
        if threads == 0 { 1 } else { threads },
    )
}
