use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use serde::{Deserialize, Serialize};
use crate::backend::cleaner::CleanerEngine;
use crate::backend::monitor::SystemMonitor;
use crate::native_ffi::{self, NaryaPsiMemory};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoostStatus {
    pub ram_percent: f64,
    pub ram_used_mb: f64,
    pub ram_total_mb: f64,
    pub temp_bytes: u64,
    pub temp_size_mb: f64,
    pub temp_count: usize,
    pub temp_size_str: String,
    pub psi: PsiTelemetry,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct PsiTelemetry {
    pub available: bool,
    pub some_avg10: f64,
    pub some_avg60: f64,
    pub some_avg300: f64,
    pub full_avg10: f64,
    pub full_total_us: u64,
}

impl From<NaryaPsiMemory> for PsiTelemetry {
    fn from(p: NaryaPsiMemory) -> Self {
        Self {
            available: p.available,
            some_avg10: p.some_avg10,
            some_avg60: p.some_avg60,
            some_avg300: p.some_avg300,
            full_avg10: p.full_avg10,
            full_total_us: p.full_total_us,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoostResult {
    pub success: bool,
    pub already_running: bool,
    pub ram_reclaimed_mb: f64,
    pub disk_freed_mb: f64,
    pub current_ram_percent: f64,
    pub psi: PsiTelemetry,
}

static IS_BOOSTING: AtomicBool = AtomicBool::new(false);
static LAST_AUTO_BOOST: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_TRIGGER: Mutex<Option<Instant>> = Mutex::new(None);

struct BoostGuard;

impl Drop for BoostGuard {
    fn drop(&mut self) {
        IS_BOOSTING.store(false, Ordering::SeqCst);
    }
}

pub struct SmartBoostEngine;

impl SmartBoostEngine {
    /// Enforces a debounce window on manual or tray boost actions. Returns true if allowed.
    pub fn check_debounce(min_interval_ms: u64) -> bool {
        let mut lock = LAST_TRIGGER.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if let Some(last) = *lock {
            if now.duration_since(last) < Duration::from_millis(min_interval_ms) {
                return false;
            }
        }
        *lock = Some(now);
        true
    }

    pub fn get_temporary_files_size() -> (u64, usize) {
        let (thumb_bytes, thumb_count) = match std::env::var("HOME") {
            Ok(home) if !home.is_empty() => {
                CleanerEngine::scan_path(&Path::new(&home).join(".cache/thumbnails"))
            }
            _ => (0, 0),
        };
        let (tmp_bytes, tmp_count) = CleanerEngine::scan_user_tmp();

        (thumb_bytes + tmp_bytes, thumb_count + tmp_count)
    }

    pub fn get_boost_status() -> BoostStatus {
        let mem = SystemMonitor::get_memory_info();
        let (temp_bytes, temp_count) = Self::get_temporary_files_size();
        let temp_size_mb = (temp_bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0;

        let temp_size_str = if temp_size_mb >= 1024.0 {
            format!("{:.2} GB", temp_size_mb / 1024.0)
        } else if temp_size_mb > 0.0 {
            format!("{:.1} MB", temp_size_mb)
        } else {
            "0 MB".to_string()
        };

        let psi = PsiTelemetry::from(native_ffi::read_psi_memory());

        BoostStatus {
            ram_percent: mem.percent,
            ram_used_mb: mem.used_mb,
            ram_total_mb: mem.total_mb,
            temp_bytes,
            temp_size_mb,
            temp_count,
            temp_size_str,
            psi,
        }
    }

    pub fn execute_boost(clean_temp: bool, _drop_caches: bool) -> BoostResult {
        Self::execute_boost_internal(clean_temp)
    }

    fn execute_boost_internal(clean_temp: bool) -> BoostResult {
        // Prevent re-entrancy / notification cascades
        if IS_BOOSTING.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            let mem = SystemMonitor::get_memory_info();
            return BoostResult {
                success: false,
                already_running: true,
                ram_reclaimed_mb: 0.0,
                disk_freed_mb: 0.0,
                current_ram_percent: mem.percent,
                psi: PsiTelemetry::from(native_ffi::read_psi_memory()),
            };
        }
        let _guard = BoostGuard;

        let mem_before = SystemMonitor::get_memory_info();
        let (temp_before, _) = Self::get_temporary_files_size();

        let mut clean_ok = true;
        if clean_temp {
            if let Ok(home) = std::env::var("HOME") {
                if !home.is_empty() {
                    let thumb_path = Path::new(&home).join(".cache/thumbnails");
                    CleanerEngine::clean_path(&thumb_path);
                }
            }
            CleanerEngine::clean_user_tmp();
        } else {
            clean_ok = true;
        }

        let mem_after = SystemMonitor::get_memory_info();
        let (temp_after, _) = Self::get_temporary_files_size();
        let psi = PsiTelemetry::from(native_ffi::read_psi_memory());

        let ram_reclaimed = (mem_before.used_mb - mem_after.used_mb).max(0.0);
        let disk_freed_mb = ((temp_before.saturating_sub(temp_after)) as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0;

        BoostResult {
            success: clean_ok,
            already_running: false,
            ram_reclaimed_mb: (ram_reclaimed * 10.0).round() / 10.0,
            disk_freed_mb,
            current_ram_percent: mem_after.percent,
            psi,
        }
    }

    /// Evaluates whether an automated background boost is needed and enforces cooldown.
    pub fn evaluate_auto_boost(
        ram_threshold: f64,
        temp_threshold_mb: f64,
        cooldown_minutes: u64,
    ) -> Option<BoostResult> {
        let now = Instant::now();
        let cooldown = Duration::from_secs(cooldown_minutes * 60);

        {
            let lock = LAST_AUTO_BOOST.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(last) = *lock {
                if now.duration_since(last) < cooldown {
                    return None;
                }
            }
        }

        let status = Self::get_boost_status();
        let ram_exceeded = status.ram_percent >= ram_threshold;
        let temp_exceeded = status.temp_size_mb >= temp_threshold_mb;

        if ram_exceeded || temp_exceeded {
            *LAST_AUTO_BOOST.lock().unwrap_or_else(|e| e.into_inner()) = Some(now);
            let res = Self::execute_boost_internal(temp_exceeded);
            if !res.already_running {
                return Some(res);
            }
        }

        None
    }
}
