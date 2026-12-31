use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Mutex, OnceLock};
use serde::{Deserialize, Serialize};
use crate::backend::host_bridge::HostBridge;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ElrondComputeMode {
    Auto,
    Vulkan,
    Cpu,
}

impl ElrondComputeMode {
    pub fn from_index(idx: u32) -> Self {
        match idx {
            1 => Self::Vulkan,
            2 => Self::Cpu,
            _ => Self::Auto,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ElrondHardwareTier {
    Tier1NvidiaDgpu = 1,
    Tier2AmdDgpu = 2,
    Tier3IntelArcDgpu = 3,
    Tier4ModernIgpu = 4,
    Tier5LegacyOrCpu = 5,
}

impl ElrondHardwareTier {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tier1NvidiaDgpu => "Tier 1: NVIDIA dGPU (Vulkan)",
            Self::Tier2AmdDgpu => "Tier 2: AMD dGPU (Vulkan)",
            Self::Tier3IntelArcDgpu => "Tier 3: Intel Arc dGPU (Vulkan)",
            Self::Tier4ModernIgpu => "Tier 4: Modern iGPU (Vulkan)",
            Self::Tier5LegacyOrCpu => "Tier 5: CPU Fallback",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElrondVulkanDevice {
    pub device_id: String,
    pub device_name: String,
    pub total_vram_mib: i64,
    pub free_vram_mib: i64,
    pub tier: ElrondHardwareTier,
    pub is_software_renderer: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElrondHardwareProbeResult {
    pub llama_binary: Option<String>,
    pub total_ram_mib: i64,
    pub physical_cores: usize,
    pub devices: Vec<ElrondVulkanDevice>,
    pub selected_device: Option<ElrondVulkanDevice>,
    pub effective_tier: ElrondHardwareTier,
}

impl ElrondHardwareProbeResult {
    pub fn summary_badge(&self, mode: ElrondComputeMode) -> String {
        if mode == ElrondComputeMode::Cpu {
            return format!(
                "Manual CPU Mode ({} cores, {} MiB RAM)",
                self.physical_cores, self.total_ram_mib
            );
        }
        if let Some(dev) = &self.selected_device {
            if self.effective_tier != ElrondHardwareTier::Tier5LegacyOrCpu {
                return format!(
                    "{} — {} ({} MiB free VRAM)",
                    self.effective_tier.label(),
                    dev.device_name,
                    dev.free_vram_mib
                );
            }
        }
        format!(
            "{} ({} cores, {} MiB RAM)",
            ElrondHardwareTier::Tier5LegacyOrCpu.label(),
            self.physical_cores,
            self.total_ram_mib
        )
    }
}

pub struct ElrondHardwareProbe;

impl ElrondHardwareProbe {
    pub fn read_total_ram_mib() -> i64 {
        if let Ok(contents) = fs::read_to_string("/proc/meminfo") {
            for line in contents.lines() {
                if let Some(rest) = line.strip_prefix("MemTotal:") {
                    if let Some(kb_str) = rest.split_whitespace().next() {
                        if let Ok(kb) = kb_str.parse::<i64>() {
                            return kb / 1024;
                        }
                    }
                }
            }
        }
        0
    }

    pub fn physical_cores() -> usize {
        // Count unique topology siblings (accurate on both x86 HT/SMT and ARM64 big.LITTLE)
        let mut unique_cores = std::collections::HashSet::new();
        if let Ok(entries) = fs::read_dir("/sys/devices/system/cpu") {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("cpu") && name[3..].chars().all(|c| c.is_ascii_digit()) {
                    let topo = entry.path().join("topology");
                    let siblings = fs::read_to_string(topo.join("core_cpus_list"))
                        .or_else(|_| fs::read_to_string(topo.join("thread_siblings_list")));
                    if let Ok(s) = siblings {
                        let trimmed = s.trim();
                        if !trimmed.is_empty() {
                            unique_cores.insert(trimmed.to_string());
                        }
                    }
                }
            }
        }
        if !unique_cores.is_empty() {
            return unique_cores.len();
        }

        let threads = std::thread::available_parallelism()
            .map(|n| n.get().max(1))
            .unwrap_or(2);
        if cfg!(target_arch = "aarch64") {
            threads
        } else {
            (threads / 2).max(1)
        }
    }

    pub fn classify_device(name: &str, total_vram_mib: i64) -> (ElrondHardwareTier, bool) {
        let lower = name.to_lowercase();
        if lower.contains("llvmpipe") || lower.contains("swiftshader") || lower.contains("lavapipe") {
            return (ElrondHardwareTier::Tier5LegacyOrCpu, true);
        }
        if lower.contains("nvidia") || lower.contains("geforce") || lower.contains("quadro") || lower.contains("rtx") {
            return (ElrondHardwareTier::Tier1NvidiaDgpu, false);
        }
        if lower.contains("amd") || lower.contains("radeon") {
            if total_vram_mib >= 4096 && !lower.contains("graphics") && !lower.contains("vega") {
                return (ElrondHardwareTier::Tier2AmdDgpu, false);
            }
            if lower.contains("rx ") {
                return (ElrondHardwareTier::Tier2AmdDgpu, false);
            }
            return (ElrondHardwareTier::Tier4ModernIgpu, false);
        }
        if lower.contains("arc ") || (lower.contains("intel") && total_vram_mib >= 4096) {
            return (ElrondHardwareTier::Tier3IntelArcDgpu, false);
        }
        if lower.contains("intel") {
            return (ElrondHardwareTier::Tier4ModernIgpu, false);
        }
        (ElrondHardwareTier::Tier4ModernIgpu, false)
    }

    pub fn parse_llama_devices(output: &str) -> Vec<ElrondVulkanDevice> {
        let mut devices = Vec::new();
        for line in output.lines() {
            let trimmed = line.trim();
            // Typical format: "  Vulkan0: Intel(R) Graphics (ARL) (15360 MiB, 14800 MiB free)"
            if let Some((id_part, rest)) = trimmed.split_once(':') {
                let dev_id = id_part.trim().to_string();
                if !dev_id.to_lowercase().contains("vulkan") {
                    continue;
                }
                let rest_trim = rest.trim();
                let mut total_mib = 0i64;
                let mut free_mib = 0i64;
                let mut dev_name = rest_trim.to_string();

                if let Some(last_paren) = rest_trim.rfind('(') {
                    let meta = rest_trim[last_paren + 1..].trim_end_matches(')');
                    if meta.contains("MiB") {
                        dev_name = rest_trim[..last_paren].trim().to_string();
                        let nums: Vec<i64> = meta
                            .split(|c: char| !c.is_ascii_digit())
                            .filter(|s| !s.is_empty())
                            .filter_map(|s| s.parse::<i64>().ok())
                            .collect();
                        if !nums.is_empty() {
                            total_mib = nums[0];
                            free_mib = *nums.get(1).unwrap_or(&nums[0]);
                        }
                    }
                }

                let (tier, is_sw) = Self::classify_device(&dev_name, total_mib);
                devices.push(ElrondVulkanDevice {
                    device_id: dev_id,
                    device_name: dev_name,
                    total_vram_mib: total_mib,
                    free_vram_mib: free_mib,
                    tier,
                    is_software_renderer: is_sw,
                });
            }
        }
        devices
    }

    pub fn probe() -> ElrondHardwareProbeResult {
        let llama_binary = ElrondEngineController::find_llama_server_binary();
        let total_ram_mib = Self::read_total_ram_mib();
        let physical_cores = Self::physical_cores();

        let mut devices = Vec::new();
        if let Some(ref bin) = llama_binary {
            if let Ok((0, stdout, stderr)) = HostBridge::run_command(bin, &["--list-devices"]) {
                let combined = format!("{}\n{}", stdout, stderr);
                devices = Self::parse_llama_devices(&combined);
            }
        }

        let selected_device = devices
            .iter()
            .filter(|d| !d.is_software_renderer)
            .min_by_key(|d| d.tier)
            .cloned();

        let effective_tier = selected_device
            .as_ref()
            .map(|d| d.tier)
            .unwrap_or(ElrondHardwareTier::Tier5LegacyOrCpu);

        ElrondHardwareProbeResult {
            llama_binary,
            total_ram_mib,
            physical_cores,
            devices,
            selected_device,
            effective_tier,
        }
    }
}

pub struct ElrondOptimizer;

impl ElrondOptimizer {
    pub fn build_optimized_args(
        model_path: &str,
        probe: &ElrondHardwareProbeResult,
        mode: ElrondComputeMode,
        port: u16,
    ) -> Vec<String> {
        let mut args = vec![
            "-m".to_string(),
            model_path.to_string(),
            "-c".to_string(),
            "4096".to_string(),
            "-np".to_string(),
            "1".to_string(),
            "--host".to_string(),
            "127.0.0.1".to_string(),
            "--port".to_string(),
            port.to_string(),
        ];

        let dev = if mode == ElrondComputeMode::Cpu {
            None
        } else {
            probe.selected_device.as_ref()
        };
        let tier = dev
            .map(|d| d.tier)
            .unwrap_or(ElrondHardwareTier::Tier5LegacyOrCpu);

        let phys = probe.physical_cores.max(1);
        let gpu_threads = (phys / 2).max(1).to_string();
        let cpu_threads = phys.saturating_sub(1).max(1).to_string();

        match (dev, tier) {
            (Some(d), ElrondHardwareTier::Tier1NvidiaDgpu | ElrondHardwareTier::Tier2AmdDgpu) => {
                args.extend([
                    "-dev".to_string(),
                    d.device_id.clone(),
                    "-ngl".to_string(),
                    "auto".to_string(),
                    "--fit".to_string(),
                    "on".to_string(),
                    "--fit-target".to_string(),
                    "256".to_string(),
                    "--flash-attn".to_string(),
                    "on".to_string(),
                ]);
                if d.free_vram_mib < 12288 {
                    args.extend(["-ctk".to_string(), "q8_0".to_string(), "-ctv".to_string(), "q8_0".to_string()]);
                }
                args.extend([
                    "-b".to_string(),
                    "512".to_string(),
                    "-ub".to_string(),
                    "512".to_string(),
                    "-t".to_string(),
                    gpu_threads,
                ]);
            }
            (Some(d), ElrondHardwareTier::Tier3IntelArcDgpu) => {
                args.extend([
                    "-dev".to_string(),
                    d.device_id.clone(),
                    "-ngl".to_string(),
                    "auto".to_string(),
                    "--fit".to_string(),
                    "on".to_string(),
                    "--fit-target".to_string(),
                    "512".to_string(),
                    "--flash-attn".to_string(),
                    "on".to_string(),
                    "-ctk".to_string(),
                    "q8_0".to_string(),
                    "-ctv".to_string(),
                    "q8_0".to_string(),
                    "-b".to_string(),
                    "512".to_string(),
                    "-ub".to_string(),
                    "256".to_string(),
                    "-t".to_string(),
                    gpu_threads,
                ]);
            }
            (Some(d), ElrondHardwareTier::Tier4ModernIgpu) => {
                args.extend([
                    "-dev".to_string(),
                    d.device_id.clone(),
                    "-ngl".to_string(),
                    "auto".to_string(),
                    "--fit".to_string(),
                    "on".to_string(),
                    "--fit-target".to_string(),
                    "512".to_string(),
                    "--flash-attn".to_string(),
                    "on".to_string(),
                    "-ctk".to_string(),
                    "q8_0".to_string(),
                    "-ctv".to_string(),
                    "q8_0".to_string(),
                    "-b".to_string(),
                    "256".to_string(),
                    "-ub".to_string(),
                    "128".to_string(),
                    "-t".to_string(),
                    gpu_threads,
                ]);
            }
            _ => {
                args.extend([
                    "-ngl".to_string(),
                    "0".to_string(),
                    "-b".to_string(),
                    "256".to_string(),
                    "-t".to_string(),
                    cpu_threads,
                ]);
            }
        }

        args
    }
}

static MANAGED_CHILD: OnceLock<Mutex<Option<Child>>> = OnceLock::new();
static STDERR_RING: OnceLock<Mutex<Vec<u8>>> = OnceLock::new();
const MAX_STDERR_RING: usize = 16 * 1024;

pub struct ElrondEngineController;

impl ElrondEngineController {
    pub const DEFAULT_PORT: u16 = 8081;

    fn child_lock() -> &'static Mutex<Option<Child>> {
        MANAGED_CHILD.get_or_init(|| Mutex::new(None))
    }

    pub fn last_stderr_tail() -> String {
        let lock = STDERR_RING.get_or_init(|| Mutex::new(Vec::new()));
        let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        String::from_utf8_lossy(&guard).into_owned()
    }

    pub fn find_llama_server_binary() -> Option<String> {
        let mut candidates = vec![
            "/usr/local/bin/llama-server".to_string(),
            "/usr/bin/llama-server".to_string(),
            "/app/bin/llama-server".to_string(),
        ];
        if let Ok(home) = std::env::var("HOME") {
            candidates.insert(0, format!("{}/.local/bin/llama-server", home));
            candidates.push(format!("{}/.local/share/elrond/bin/llama-server", home));
        }
        for c in &candidates {
            if Path::new(c).is_file() {
                return Some(c.clone());
            }
        }
        if let Some(p) = HostBridge::which("llama-server") {
            return Some(p);
        }
        None
    }

    pub fn discover_gguf_models() -> Vec<PathBuf> {
        let mut found = Vec::new();
        let Ok(home) = std::env::var("HOME") else {
            return found;
        };
        let dirs = [
            PathBuf::from(&home).join(".local/share/elrond/models"),
            PathBuf::from(&home).join(".local/share/imladris/models"),
            PathBuf::from(&home).join(".local/share/belfalas/models"),
            PathBuf::from(&home).join(".cache/lm-studio/models"),
            PathBuf::from(&home).join("models"),
        ];
        for dir in &dirs {
            Self::collect_gguf_recursive(dir, 0, &mut found);
        }
        found.sort();
        found.dedup();
        found
    }

    fn collect_gguf_recursive(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if depth > 3 || !dir.is_dir() {
            return;
        }
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    Self::collect_gguf_recursive(&p, depth + 1, out);
                } else if p.extension().and_then(|e| e.to_str()) == Some("gguf") {
                    out.push(p);
                }
            }
        }
    }

    pub fn is_running() -> bool {
        let mut guard = Self::child_lock().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(child) = guard.as_mut() {
            match child.try_wait() {
                Ok(None) => return true,
                _ => {
                    *guard = None;
                }
            }
        }
        false
    }

    pub fn start_managed_server(model_path: &str, mode: ElrondComputeMode) -> Result<String, String> {
        let bin = Self::find_llama_server_binary().ok_or_else(|| {
            "llama-server binary not found in PATH or ~/.local/bin/llama-server".to_string()
        })?;
        if !Path::new(model_path).is_file() {
            return Err(format!("GGUF model file not found: {}", model_path));
        }

        Self::stop_managed_server();

        let probe = ElrondHardwareProbe::probe();
        let args = ElrondOptimizer::build_optimized_args(model_path, &probe, mode, Self::DEFAULT_PORT);
        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();

        let mut cmd = HostBridge::wrap_command(&bin, &arg_refs);
        let mut child = cmd
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to launch llama-server: {}", e))?;

        if let Some(mut stderr) = child.stderr.take() {
            std::thread::spawn(move || {
                use std::io::Read;
                let ring = STDERR_RING.get_or_init(|| Mutex::new(Vec::new()));
                let mut buf = [0u8; 1024];
                while let Ok(n) = stderr.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    let mut guard = ring.lock().unwrap_or_else(|e| e.into_inner());
                    guard.extend_from_slice(&buf[..n]);
                    if guard.len() > MAX_STDERR_RING {
                        let excess = guard.len() - MAX_STDERR_RING;
                        guard.drain(0..excess);
                    }
                }
            });
        }

        let mut guard = Self::child_lock().lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(child);

        Ok(format!(
            "Elrond llama.cpp started on http://127.0.0.1:{}/v1 ({})",
            Self::DEFAULT_PORT,
            probe.summary_badge(mode)
        ))
    }

    pub fn stop_managed_server() {
        let mut guard = Self::child_lock().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(mut child) = guard.take() {
            #[cfg(unix)]
            {
                let pid = child.id() as i32;
                if pid > 1 {
                    // SAFETY: `pid` belongs to our spawned child process.
                    unsafe { libc::kill(pid, libc::SIGTERM) };
                }
            }
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            while std::time::Instant::now() < deadline {
                if let Ok(Some(_)) = child.try_wait() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
