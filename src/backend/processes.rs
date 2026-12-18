use std::sync::{Mutex, OnceLock};
use serde::{Deserialize, Serialize};
use sysinfo::{MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};
use crate::backend::host_bridge::HostBridge;

static PROC_SYSTEM: OnceLock<Mutex<System>> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessItem {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub mem_mb: f64,
    pub mem_percent: f32,
    pub user: String,
    pub cmd: String,
}

pub struct ProcessManager;

impl ProcessManager {
    /// Lists active system processes with accurate instantaneous CPU% and RSS MB.
    pub fn list_processes() -> Vec<ProcessItem> {
        // Attempt fast and accurate host ps inspection
        if let Ok((code, stdout, _)) = HostBridge::run_command("ps", &["-eo", "pid,user,%cpu,%mem,rss,args", "--sort=-%mem"]) {
            if code == 0 && !stdout.trim().is_empty() {
                let mut list = Vec::new();
                for (idx, line) in stdout.lines().enumerate() {
                    if idx == 0 {
                        continue; // Skip header
                    }
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 6 {
                        if let Ok(pid) = parts[0].parse::<u32>() {
                            let user = parts[1].to_string();
                            let cpu = parts[2].parse::<f32>().unwrap_or(0.0);
                            let mem_pct = parts[3].parse::<f32>().unwrap_or(0.0);
                            let rss_kb = parts[4].parse::<f64>().unwrap_or(0.0);
                            let mem_mb = (rss_kb / 1024.0 * 10.0).round() / 10.0;
                            let cmd = parts[5..].join(" ");
                            let first_arg = parts[5].trim_end_matches(':');
                            let name = std::path::Path::new(first_arg)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .filter(|s| !s.is_empty())
                                .unwrap_or(first_arg)
                                .to_string();

                            list.push(ProcessItem {
                                pid,
                                name,
                                cpu_percent: cpu,
                                mem_mb,
                                mem_percent: mem_pct,
                                user,
                                cmd,
                            });
                        }
                    }
                }
                if !list.is_empty() {
                    return list;
                }
            }
        }

        // Persistent sysinfo fallback (preserves delta CPU% across refreshes)
        let lock = PROC_SYSTEM.get_or_init(|| {
            let mut s = System::new_with_specifics(
                RefreshKind::nothing()
                    .with_processes(ProcessRefreshKind::everything())
                    .with_memory(MemoryRefreshKind::everything()),
            );
            s.refresh_processes(ProcessesToUpdate::All, true);
            Mutex::new(s)
        });
        let mut sys = lock.lock().unwrap_or_else(|e| e.into_inner());
        sys.refresh_processes(ProcessesToUpdate::All, true);
        sys.refresh_memory();

        let total_mem = sys.total_memory() as f64;
        let mut list = Vec::new();

        for (pid, proc) in sys.processes() {
            let mem_bytes = proc.memory();
            let mem_mb = (mem_bytes as f64) / (1024.0 * 1024.0);
            let mem_percent = if total_mem > 0.0 {
                ((mem_bytes as f64) / total_mem * 100.0) as f32
            } else {
                0.0
            };

            let cmd = proc
                .cmd()
                .iter()
                .map(|s| s.to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join(" ");

            list.push(ProcessItem {
                pid: pid.as_u32(),
                name: proc.name().to_string_lossy().to_string(),
                cpu_percent: proc.cpu_usage(),
                mem_mb: (mem_mb * 10.0).round() / 10.0,
                mem_percent,
                user: proc
                    .user_id()
                    .map(|u| u.to_string())
                    .unwrap_or_else(|| "user".to_string()),
                cmd,
            });
        }

        list.sort_by(|a, b| b.mem_mb.partial_cmp(&a.mem_mb).unwrap_or(std::cmp::Ordering::Equal));
        list
    }

    pub fn kill_process(pid: u32, force: bool) -> Result<(), String> {
        if pid <= 1 || pid == std::process::id() {
            return Err(format!("Refusing to signal protected PID {}", pid));
        }
        let raw_pid = i32::try_from(pid)
            .map_err(|_| format!("PID {} exceeds maximum valid i32 range", pid))?;
        let sig = if force { libc::SIGKILL } else { libc::SIGTERM };
        let ret = unsafe { libc::kill(raw_pid, sig) };
        if ret == 0 {
            Ok(())
        } else {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() != Some(libc::EPERM) {
                return Err(format!("Could not terminate process {}: {}", pid, err));
            }
            // Attempt privileged kill via HostBridge only on EPERM
            let flag = if force { "-9" } else { "-15" };
            let pid_str = pid.to_string();
            let (code, _, stderr) = HostBridge::run_privileged(&["kill", flag, &pid_str])?;
            if code == 0 {
                Ok(())
            } else {
                Err(format!("Could not terminate process {}: {}", pid, stderr))
            }
        }
    }
}
