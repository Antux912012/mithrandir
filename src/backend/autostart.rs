use std::fs;
use std::path::{Path, PathBuf};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutostartEntry {
    pub file_name: String,
    pub path: String,
    pub name: String,
    pub exec: String,
    pub comment: String,
    pub icon: String,
    pub enabled: bool,
    pub is_user: bool,
}

pub struct AutostartManager;

impl AutostartManager {
    fn get_user_autostart_dir() -> PathBuf {
        match std::env::var("HOME") {
            Ok(home) if !home.is_empty() => PathBuf::from(home).join(".config/autostart"),
            _ => PathBuf::from("/nonexistent/.config/autostart"),
        }
    }

    fn require_user_autostart_dir() -> Result<PathBuf, String> {
        let home = std::env::var("HOME")
            .ok()
            .filter(|h| !h.is_empty())
            .ok_or_else(|| "HOME environment variable is not set".to_string())?;
        Ok(PathBuf::from(home).join(".config/autostart"))
    }

    fn validate_desktop_filename(file_name: &str) -> Result<&str, String> {
        if file_name.is_empty()
            || file_name.contains('/')
            || file_name.contains('\\')
            || file_name.contains("..")
            || !file_name.ends_with(".desktop")
        {
            return Err(format!("Invalid autostart file name: '{}'", file_name));
        }
        Ok(file_name)
    }

    pub fn is_mithrandir_autostart_enabled() -> bool {
        let dir = Self::get_user_autostart_dir();
        let path = dir.join("io.github.antux912012.Mithrandir.desktop");
        let legacy_path = dir.join("io.github.antonio.Mithrandir.desktop");
        let active_path = if path.exists() {
            path
        } else if legacy_path.exists() {
            legacy_path
        } else {
            return false;
        };

        if let Ok(content) = fs::read_to_string(&active_path) {
            for line in content.lines() {
                if line.trim() == "Hidden=true" || line.trim() == "X-GNOME-Autostart-enabled=false" {
                    return false;
                }
            }
            true
        } else {
            false
        }
    }

    pub fn set_mithrandir_autostart(enabled: bool) -> Result<(), String> {
        let dir = Self::get_user_autostart_dir();
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("io.github.antux912012.Mithrandir.desktop");
        let legacy_path = dir.join("io.github.antonio.Mithrandir.desktop");

        if enabled {
            let exec_cmd = if crate::backend::host_bridge::HostBridge::is_flatpak() {
                "flatpak run io.github.antux912012.Mithrandir --keep-alive"
            } else {
                "mithrandir --keep-alive"
            };
            let content = format!(
                "[Desktop Entry]\n\
                 Type=Application\n\
                 Name=Mithrandir\n\
                 Comment=Start Mithrandir in background on login\n\
                 Exec={}\n\
                 Icon=io.github.antux912012.Mithrandir\n\
                 Terminal=false\n\
                 Hidden=false\n\
                 X-GNOME-Autostart-enabled=true\n",
                exec_cmd
            );
            fs::write(path, content).map_err(|e| e.to_string())?;
            if legacy_path.exists() {
                let _ = fs::remove_file(legacy_path);
            }
        } else {
            if path.exists() {
                let _ = fs::remove_file(path);
            }
            if legacy_path.exists() {
                let _ = fs::remove_file(legacy_path);
            }
        }
        Ok(())
    }

    pub fn list_entries() -> Vec<AutostartEntry> {
        let mut entries = Vec::new();
        let user_dir = Self::get_user_autostart_dir();
        let sys_dir = PathBuf::from("/etc/xdg/autostart");

        let mut seen = std::collections::HashSet::new();

        if user_dir.exists() {
            if let Ok(read_dir) = fs::read_dir(&user_dir) {
                for entry in read_dir.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) == Some("desktop") {
                        let fname = entry.file_name().to_string_lossy().to_string();
                        if let Some(item) = Self::parse_desktop_file(&path, true) {
                            seen.insert(fname);
                            entries.push(item);
                        }
                    }
                }
            }
        }

        if sys_dir.exists() {
            if let Ok(read_dir) = fs::read_dir(&sys_dir) {
                for entry in read_dir.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) == Some("desktop") {
                        let fname = entry.file_name().to_string_lossy().to_string();
                        if !seen.contains(&fname) {
                            if let Some(item) = Self::parse_desktop_file(&path, false) {
                                entries.push(item);
                            }
                        }
                    }
                }
            }
        }

        entries.sort_by_key(|a| a.name.to_lowercase());
        entries
    }

    fn parse_desktop_file(path: &Path, is_user: bool) -> Option<AutostartEntry> {
        let content = fs::read_to_string(path).ok()?;
        let mut name = String::new();
        let mut exec = String::new();
        let mut comment = String::new();
        let mut icon = String::new();
        let mut hidden = false;
        let mut autostart_enabled = true;

        for line in content.lines() {
            let l = line.trim();
            if l.starts_with("Name=") && name.is_empty() {
                name = l[5..].to_string();
            } else if l.starts_with("Exec=") && exec.is_empty() {
                exec = l[5..].to_string();
            } else if l.starts_with("Comment=") && comment.is_empty() {
                comment = l[8..].to_string();
            } else if l.starts_with("Icon=") && icon.is_empty() {
                icon = l[5..].to_string();
            } else if l == "Hidden=true" {
                hidden = true;
            } else if l == "X-GNOME-Autostart-enabled=false" {
                autostart_enabled = false;
            }
        }

        if name.is_empty() {
            name = path.file_stem()?.to_string_lossy().to_string();
        }

        let enabled = !hidden && autostart_enabled;

        Some(AutostartEntry {
            file_name: path.file_name()?.to_string_lossy().to_string(),
            path: path.to_string_lossy().to_string(),
            name,
            exec,
            comment,
            icon,
            enabled,
            is_user,
        })
    }

    pub fn toggle_entry(entry: &AutostartEntry, enable: bool) -> Result<(), String> {
        let file_name = Self::validate_desktop_filename(&entry.file_name)?;
        let user_dir = Self::require_user_autostart_dir()?;
        fs::create_dir_all(&user_dir).map_err(|e| e.to_string())?;
        let user_file = user_dir.join(file_name);

        let content = if user_file.exists() {
            fs::read_to_string(&user_file).unwrap_or_default()
        } else if Path::new(&entry.path).exists() {
            fs::read_to_string(&entry.path).unwrap_or_default()
        } else {
            String::new()
        };

        let mut lines: Vec<String> = content
            .lines()
            .filter(|l| {
                let t = l.trim_start();
                !t.starts_with("Hidden=") && !t.starts_with("X-GNOME-Autostart-enabled=")
            })
            .map(|s| s.to_string())
            .collect();

        let (hidden_line, gnome_line) = if enable {
            ("Hidden=false".to_string(), "X-GNOME-Autostart-enabled=true".to_string())
        } else {
            ("Hidden=true".to_string(), "X-GNOME-Autostart-enabled=false".to_string())
        };

        if let Some(pos) = lines.iter().position(|l| l.trim() == "[Desktop Entry]") {
            lines.insert(pos + 1, gnome_line);
            lines.insert(pos + 1, hidden_line);
        } else {
            lines.push(hidden_line);
            lines.push(gnome_line);
        }

        fs::write(user_file, lines.join("\n") + "\n").map_err(|e| e.to_string())
    }

    pub fn add_entry(name: &str, exec: &str, comment: &str) -> Result<(), String> {
        let sanitize = |s: &str| -> String {
            s.chars()
                .filter(|c| !matches!(c, '\r' | '\n' | '\0'))
                .collect::<String>()
        };
        let clean_name = sanitize(name).trim().to_string();
        let clean_exec = sanitize(exec).trim().to_string();
        let clean_comment = sanitize(comment).trim().to_string();

        if clean_name.is_empty() || clean_exec.is_empty() {
            return Err("Name and Exec must not be empty".to_string());
        }

        let safe_name: String = clean_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        if !safe_name.chars().any(|c| c.is_ascii_alphanumeric()) {
            return Err("Entry name must contain at least one alphanumeric character".to_string());
        }

        let user_dir = Self::require_user_autostart_dir()?;
        fs::create_dir_all(&user_dir).map_err(|e| e.to_string())?;

        let file_path = user_dir.join(format!("{}.desktop", safe_name));

        let content = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name={}\n\
             Exec={}\n\
             Comment={}\n\
             Terminal=false\n\
             Hidden=false\n\
             X-GNOME-Autostart-enabled=true\n",
            clean_name, clean_exec, clean_comment
        );

        fs::write(file_path, content).map_err(|e| e.to_string())
    }

    pub fn remove_entry(entry: &AutostartEntry) -> Result<(), String> {
        let file_name = Self::validate_desktop_filename(&entry.file_name)?;
        let user_dir = Self::require_user_autostart_dir()?;
        let user_file = user_dir.join(file_name);
        if user_file.exists() {
            fs::remove_file(user_file).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
