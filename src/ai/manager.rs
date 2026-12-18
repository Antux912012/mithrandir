use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::ai::client::{AIClient, ChatMessage, ChatResponse};
use crate::backend::host_bridge::HostBridge;
use crate::backend::settings::AppSettings;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiProfile {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub system_prompt: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiAgentRole {
    GeneralAssistant,
    SystemDiagnostics,
    PerformanceTuner,
    SecurityAuditor,
}

impl AiAgentRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::GeneralAssistant => "General Assistant",
            Self::SystemDiagnostics => "System Diagnostics",
            Self::PerformanceTuner => "Performance & Kernel Tuner",
            Self::SecurityAuditor => "Security & Firewall Auditor",
        }
    }

    pub fn system_prompt(&self) -> &'static str {
        match self {
            Self::GeneralAssistant => {
                "You are Mithrandir's Linux system assistant. Provide accurate, concise, safe GNU/Linux commands and explanations."
            }
            Self::SystemDiagnostics => {
                "You are a Linux System Diagnostics specialist. Analyze systemd units, journalctl errors, memory, storage, and hardware telemetry to pinpoint root causes."
            }
            Self::PerformanceTuner => {
                "You are a Linux Kernel & Performance Tuner. Focus on BORE scheduler, CPU governors, EPP, TCP BBR, and memory/cache tuning."
            }
            Self::SecurityAuditor => {
                "You are a Linux Security & Firewall Auditor. Focus on UFW/firewalld rules, DNS privacy, file permissions, and safe non-destructive remediation."
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiTaskStatus {
    Running,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiTaskRecord {
    pub id: u64,
    pub title: String,
    pub role: String,
    pub profile_name: String,
    pub provider: String,
    pub model: String,
    pub status: AiTaskStatus,
    pub duration_ms: u64,
    pub summary: String,
    pub proposed_command: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrcaRuntimeStatus {
    pub orca_cli_installed: bool,
    pub orca_path: Option<String>,
    pub orca_status_summary: String,
    pub managed_accounts_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct AiProfileStore {
    active_profile_id: Option<String>,
    profiles: Vec<AiProfile>,
}

static TASK_HISTORY: OnceLock<Mutex<Vec<AiTaskRecord>>> = OnceLock::new();
static NEXT_TASK_ID: OnceLock<Mutex<u64>> = OnceLock::new();

pub struct AiEngineManager;

impl AiEngineManager {
    fn store_path() -> Option<PathBuf> {
        let home = std::env::var("HOME").ok().filter(|h| !h.is_empty())?;
        Some(PathBuf::from(home).join(".config/io.github.antux912012.Mithrandir/ai_profiles.json"))
    }

    fn load_store() -> AiProfileStore {
        if let Some(path) = Self::store_path() {
            if path.exists() {
                if let Ok(content) = fs::read_to_string(&path) {
                    if let Ok(store) = serde_json::from_str::<AiProfileStore>(&content) {
                        if !store.profiles.is_empty() {
                            return store;
                        }
                    }
                }
            }
        }
        Self::default_store()
    }

    fn save_store(store: &AiProfileStore) {
        let Some(path) = Self::store_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(content) = serde_json::to_string_pretty(store) {
            let tmp_name = format!(
                ".{}.tmp.{}",
                path.file_name().and_then(|n| n.to_str()).unwrap_or("ai_profiles.json"),
                std::process::id()
            );
            let tmp_path = path.with_file_name(tmp_name);
            #[cfg(unix)]
            {
                use std::io::Write;
                use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
                if let Ok(mut file) = fs::OpenOptions::new()
                    .create(true)
                    .write(true)
                    .truncate(true)
                    .mode(0o600)
                    .open(&tmp_path)
                {
                    if file.write_all(content.as_bytes()).is_ok() && file.sync_all().is_ok() {
                        let _ = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600));
                        if fs::rename(&tmp_path, &path).is_err() {
                            let _ = fs::remove_file(&tmp_path);
                        }
                    } else {
                        let _ = fs::remove_file(&tmp_path);
                    }
                }
            }
            #[cfg(not(unix))]
            {
                if fs::write(&tmp_path, content).is_ok() {
                    if fs::rename(&tmp_path, &path).is_err() {
                        let _ = fs::remove_file(&tmp_path);
                    }
                }
            }
        }
    }

    fn default_store() -> AiProfileStore {
        let cur = AppSettings::get();
        let default_profile = AiProfile {
            id: "default-active".to_string(),
            name: "Active Configuration".to_string(),
            provider: cur.ai_provider.clone(),
            base_url: cur.ai_endpoint.clone(),
            model: cur.ai_model.clone(),
            api_key: cur.ai_api_key.clone(),
            system_prompt: AiAgentRole::GeneralAssistant.system_prompt().to_string(),
        };
        let elrond_profile = AiProfile {
            id: "elrond-vulkan".to_string(),
            name: "Elrond Local (Vulkan llama.cpp)".to_string(),
            provider: "elrond".to_string(),
            base_url: "http://127.0.0.1:8081/v1".to_string(),
            model: "local-gguf".to_string(),
            api_key: String::new(),
            system_prompt: AiAgentRole::SystemDiagnostics.system_prompt().to_string(),
        };
        AiProfileStore {
            active_profile_id: Some("default-active".to_string()),
            profiles: vec![default_profile, elrond_profile],
        }
    }

    pub fn list_profiles() -> Vec<AiProfile> {
        Self::load_store().profiles
    }

    pub fn get_active_profile_id() -> Option<String> {
        Self::load_store().active_profile_id
    }

    pub fn save_profile(profile: AiProfile) -> Result<Vec<AiProfile>, String> {
        if profile.name.trim().is_empty() {
            return Err("Profile name cannot be empty".to_string());
        }
        let mut store = Self::load_store();
        if let Some(existing) = store.profiles.iter_mut().find(|p| p.id == profile.id) {
            *existing = profile.clone();
        } else {
            store.profiles.push(profile.clone());
        }
        store.active_profile_id = Some(profile.id);
        Self::save_store(&store);
        Ok(store.profiles)
    }

    pub fn select_profile(profile_id: &str) -> Result<AiProfile, String> {
        let mut store = Self::load_store();
        let profile = store
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
            .ok_or_else(|| format!("AI profile '{}' not found", profile_id))?;

        store.active_profile_id = Some(profile.id.clone());
        Self::save_store(&store);

        // Sync to AppSettings so existing UI & optimizer stay consistent
        AppSettings::update(|cfg| {
            cfg.ai_provider = profile.provider.clone();
            cfg.ai_endpoint = profile.base_url.clone();
            cfg.ai_model = profile.model.clone();
            cfg.ai_api_key = profile.api_key.clone();
        });

        Ok(profile)
    }

    pub fn delete_profile(profile_id: &str) -> Result<Vec<AiProfile>, String> {
        let mut store = Self::load_store();
        if store.profiles.len() <= 1 {
            return Err("Cannot delete the last remaining AI profile".to_string());
        }
        let before = store.profiles.len();
        store.profiles.retain(|p| p.id != profile_id);
        if store.profiles.len() == before {
            return Err(format!("AI profile '{}' not found", profile_id));
        }
        if store.active_profile_id.as_deref() == Some(profile_id) {
            store.active_profile_id = store.profiles.first().map(|p| p.id.clone());
        }
        Self::save_store(&store);
        Ok(store.profiles)
    }

    pub fn make_profile_id(name: &str) -> String {
        let slug: String = name
            .trim()
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("{}-{}", slug.trim_matches('-'), ts)
    }

    /// Returns `true` if `path` points to the GNOME Screen Reader (`/usr/bin/orca`)
    /// rather than the Orca AI CLI (`orca.dev` / `orca-ide`).
    /// Executing the GNOME Screen Reader with `status` or `account list` launches
    /// the desktop screen reader on startup.
    pub fn is_gnome_screen_reader(path: &Path) -> bool {
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if canonical == Path::new("/usr/bin/orca") || canonical == Path::new("/bin/orca") {
            return true;
        }
        if let Ok(mut file) = fs::File::open(&canonical) {
            let mut buf = [0u8; 1024];
            if let Ok(n) = file.read(&mut buf) {
                let header = String::from_utf8_lossy(&buf[..n]);
                let lower = header.to_ascii_lowercase();
                if lower.starts_with("#!")
                    && lower.contains("python")
                    && (lower.contains("the orca team")
                        || lower.contains("starting orca")
                        || lower.contains("orca_state")
                        || lower.contains("pyatspi"))
                {
                    return true;
                }
            }
        }
        false
    }

    /// Probes Orca CLI (`orca.dev` / `orca-ide`) availability and managed accounts/runtime status.
    pub fn detect_orca_runtime() -> OrcaRuntimeStatus {
        let shim_candidate = std::env::var("HOME")
            .ok()
            .map(|home| PathBuf::from(home).join(".config/orca/linux-orca-cli-shim/orca"))
            .filter(|p| p.exists() && !Self::is_gnome_screen_reader(p))
            .map(|p| p.to_string_lossy().to_string());

        let orca_path = shim_candidate
            .or_else(|| HostBridge::which("orca-ide"))
            .or_else(|| {
                let opt_bin = Path::new("/opt/Orca/resources/bin/orca-ide");
                if opt_bin.exists() {
                    Some(opt_bin.to_string_lossy().to_string())
                } else {
                    None
                }
            })
            .or_else(|| {
                HostBridge::which("orca")
                    .filter(|p| !Self::is_gnome_screen_reader(Path::new(p)))
            });

        let mut status_summary = "Built-in Mithrandir AI Orchestrator active".to_string();
        let mut accounts_count = Self::list_profiles().len();

        if let Some(ref bin) = orca_path {
            if let Ok((0, out, _)) = HostBridge::run_command(bin, &["status"]) {
                let first_line = out.lines().next().unwrap_or("Orca runtime reachable").trim();
                status_summary = format!("Orca CLI connected: {}", first_line);
            } else {
                status_summary = "Orca CLI installed (runtime standby)".to_string();
            }
            if let Ok((0, acc_out, _)) = HostBridge::run_command(bin, &["account", "list"]) {
                let count = acc_out.lines().filter(|l| !l.trim().is_empty()).count();
                if count > 0 {
                    accounts_count = count;
                }
            }
        }

        OrcaRuntimeStatus {
            orca_cli_installed: orca_path.is_some(),
            orca_path,
            orca_status_summary: status_summary,
            managed_accounts_count: accounts_count,
        }
    }

    fn tasks_mutex() -> &'static Mutex<Vec<AiTaskRecord>> {
        TASK_HISTORY.get_or_init(|| Mutex::new(Vec::new()))
    }

    fn next_id() -> u64 {
        let m = NEXT_TASK_ID.get_or_init(|| Mutex::new(1));
        let mut lock = m.lock().unwrap_or_else(|e| e.into_inner());
        let id = *lock;
        *lock += 1;
        id
    }

    pub fn list_tasks() -> Vec<AiTaskRecord> {
        Self::tasks_mutex()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn clear_tasks() {
        Self::tasks_mutex()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    /// Dispatches an AI prompt under a specific role and records execution telemetry in task history.
    pub fn dispatch_task(
        title: &str,
        role: AiAgentRole,
        client: &AIClient,
        user_messages: &[ChatMessage],
    ) -> Result<ChatResponse, String> {
        let id = Self::next_id();
        let start = Instant::now();

        let mut full_messages = Vec::with_capacity(user_messages.len() + 1);
        if !user_messages.iter().any(|m| m.role == "system") {
            full_messages.push(ChatMessage {
                role: "system".to_string(),
                content: role.system_prompt().to_string(),
            });
        }
        full_messages.extend_from_slice(user_messages);

        let res = client.chat(&full_messages);
        let duration_ms = start.elapsed().as_millis() as u64;

        let record = match &res {
            Ok(resp) => AiTaskRecord {
                id,
                title: title.to_string(),
                role: role.as_str().to_string(),
                profile_name: client.model.clone(),
                provider: client.provider.clone(),
                model: resp.model.clone(),
                status: AiTaskStatus::Completed,
                duration_ms,
                summary: resp.content.chars().take(120).collect::<String>(),
                proposed_command: resp.proposed_command.clone(),
            },
            Err(e) => AiTaskRecord {
                id,
                title: title.to_string(),
                role: role.as_str().to_string(),
                profile_name: client.model.clone(),
                provider: client.provider.clone(),
                model: client.model.clone(),
                status: AiTaskStatus::Failed,
                duration_ms,
                summary: e.clone(),
                proposed_command: None,
            },
        };

        {
            let mut lock = Self::tasks_mutex().lock().unwrap_or_else(|e| e.into_inner());
            lock.insert(0, record);
            if lock.len() > 25 {
                lock.truncate(25);
            }
        }

        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn detects_gnome_screen_reader_and_allows_orca_cli_shim() {
        let dir = tempfile::tempdir().expect("tempdir");

        let screen_reader = dir.path().join("orca-sr");
        {
            let mut f = fs::File::create(&screen_reader).expect("create sr");
            writeln!(
                f,
                "#!/usr/bin/python3\n# Orca\n# Copyright 2010-2012 The Orca Team\n\"\"\"The main entry point for starting Orca.\"\"\""
            )
            .expect("write sr");
        }
        assert!(AiEngineManager::is_gnome_screen_reader(&screen_reader));

        let cli_shim = dir.path().join("orca-cli");
        {
            let mut f = fs::File::create(&cli_shim).expect("create shim");
            writeln!(f, "#!/usr/bin/env bash\nexec '/opt/Orca/resources/bin/orca-ide' \"$@\"")
                .expect("write shim");
        }
        assert!(!AiEngineManager::is_gnome_screen_reader(&cli_shim));
    }
}
