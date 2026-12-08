use serde::{Deserialize, Serialize};
use crate::backend::host_bridge::HostBridge;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlatpakAppPerm {
    pub app_id: String,
    pub name: String,
    pub network: bool,
    pub ipc: bool,
    pub wayland: bool,
    pub x11: bool,
    pub pulseaudio: bool,
    pub devices_all: bool,
    pub dri: bool,
    pub home: bool,
    pub host: bool,
    pub xdg_videos: bool,
    pub xdg_documents: bool,
    pub xdg_download: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapPlugPerm {
    pub snap_name: String,
    pub interface: String,
    pub plug: String,
    pub slot: String,
    pub connected: bool,
}

pub struct SandboxPermManager;

impl SandboxPermManager {
    pub fn is_valid_app_id(id: &str) -> bool {
        !id.is_empty()
            && id.len() <= 160
            && !id.starts_with('-')
            && id.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    }

    pub fn is_valid_snap_plug(plug_ref: &str) -> bool {
        let Some((snap, plug)) = plug_ref.split_once(':') else {
            return false;
        };
        let valid_tok = |t: &str| {
            !t.is_empty()
                && t.len() <= 80
                && !t.starts_with('-')
                && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        };
        valid_tok(snap) && valid_tok(plug)
    }

    pub fn list_flatpak_apps() -> Vec<FlatpakAppPerm> {
        let Ok((0, stdout, _)) =
            HostBridge::run_command("flatpak", &["list", "--app", "--columns=application,name"])
        else {
            return Vec::new();
        };

        let mut apps = Vec::new();
        for line in stdout.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let mut parts = trimmed.split('\t');
            let app_id = parts.next().unwrap_or("").trim().to_string();
            let name = parts.next().unwrap_or(&app_id).trim().to_string();
            if !Self::is_valid_app_id(&app_id) {
                continue;
            }
            apps.push(Self::read_flatpak_perms(&app_id, &name));
        }
        apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        apps
    }

    pub fn read_flatpak_perms(app_id: &str, name: &str) -> FlatpakAppPerm {
        let mut perm = FlatpakAppPerm {
            app_id: app_id.to_string(),
            name: name.to_string(),
            network: false,
            ipc: false,
            wayland: false,
            x11: false,
            pulseaudio: false,
            devices_all: false,
            dri: false,
            home: false,
            host: false,
            xdg_videos: false,
            xdg_documents: false,
            xdg_download: false,
        };

        if let Ok((0, base_meta, _)) =
            HostBridge::run_command("flatpak", &["info", "--show-permissions", app_id])
        {
            Self::apply_keyfile_perms(&base_meta, &mut perm);
        }
        if let Ok((0, user_ov, _)) =
            HostBridge::run_command("flatpak", &["override", "--user", "--show", app_id])
        {
            Self::apply_keyfile_perms(&user_ov, &mut perm);
        }
        perm
    }

    fn apply_keyfile_perms(text: &str, perm: &mut FlatpakAppPerm) {
        for line in text.lines() {
            let l = line.trim();
            if let Some(val) = l.strip_prefix("shared=") {
                for tok in val.split(';').filter(|s| !s.is_empty()) {
                    match tok {
                        "network" => perm.network = true,
                        "!network" => perm.network = false,
                        "ipc" => perm.ipc = true,
                        "!ipc" => perm.ipc = false,
                        _ => {}
                    }
                }
            } else if let Some(val) = l.strip_prefix("sockets=") {
                for tok in val.split(';').filter(|s| !s.is_empty()) {
                    match tok {
                        "wayland" => perm.wayland = true,
                        "!wayland" => perm.wayland = false,
                        "x11" | "fallback-x11" => perm.x11 = true,
                        "!x11" | "!fallback-x11" => perm.x11 = false,
                        "pulseaudio" => perm.pulseaudio = true,
                        "!pulseaudio" => perm.pulseaudio = false,
                        _ => {}
                    }
                }
            } else if let Some(val) = l.strip_prefix("devices=") {
                for tok in val.split(';').filter(|s| !s.is_empty()) {
                    match tok {
                        "all" => perm.devices_all = true,
                        "!all" => perm.devices_all = false,
                        "dri" => perm.dri = true,
                        "!dri" => perm.dri = false,
                        _ => {}
                    }
                }
            } else if let Some(val) = l.strip_prefix("filesystems=") {
                for tok in val.split(';').filter(|s| !s.is_empty()) {
                    let clean = tok.split(':').next().unwrap_or(tok);
                    match clean {
                        "home" => perm.home = true,
                        "!home" => perm.home = false,
                        "host" => perm.host = true,
                        "!host" => perm.host = false,
                        "xdg-videos" => perm.xdg_videos = true,
                        "!xdg-videos" => perm.xdg_videos = false,
                        "xdg-documents" => perm.xdg_documents = true,
                        "!xdg-documents" => perm.xdg_documents = false,
                        "xdg-download" => perm.xdg_download = true,
                        "!xdg-download" => perm.xdg_download = false,
                        _ => {}
                    }
                }
            }
        }
    }

    pub fn set_flatpak_perm(app_id: &str, perm_key: &str, enabled: bool) -> Result<(), String> {
        if !Self::is_valid_app_id(app_id) {
            return Err(format!("Invalid Flatpak App ID: {}", app_id));
        }

        let flag = match (perm_key, enabled) {
            ("network", true) => "--share=network",
            ("network", false) => "--unshare=network",
            ("ipc", true) => "--share=ipc",
            ("ipc", false) => "--unshare=ipc",
            ("wayland", true) => "--socket=wayland",
            ("wayland", false) => "--nosocket=wayland",
            ("x11", true) => "--socket=x11",
            ("x11", false) => "--nosocket=x11",
            ("pulseaudio", true) => "--socket=pulseaudio",
            ("pulseaudio", false) => "--nosocket=pulseaudio",
            ("devices_all", true) => "--device=all",
            ("devices_all", false) => "--nodevice=all",
            ("dri", true) => "--device=dri",
            ("dri", false) => "--nodevice=dri",
            ("home", true) => "--filesystem=home",
            ("home", false) => "--nofilesystem=home",
            ("host", true) => "--filesystem=host",
            ("host", false) => "--nofilesystem=host",
            ("xdg_videos", true) => "--filesystem=xdg-videos",
            ("xdg_videos", false) => "--nofilesystem=xdg-videos",
            ("xdg_documents", true) => "--filesystem=xdg-documents",
            ("xdg_documents", false) => "--nofilesystem=xdg-documents",
            ("xdg_download", true) => "--filesystem=xdg-download",
            ("xdg_download", false) => "--nofilesystem=xdg-download",
            _ => return Err(format!("Unknown Flatpak permission key: {}", perm_key)),
        };

        let (code, _, stderr) =
            HostBridge::run_command("flatpak", &["override", "--user", flag, app_id])?;
        if code == 0 {
            Ok(())
        } else {
            Err(format!("flatpak override failed ({}): {}", code, stderr.trim()))
        }
    }

    pub fn reset_flatpak_perms(app_id: &str) -> Result<(), String> {
        if !Self::is_valid_app_id(app_id) {
            return Err(format!("Invalid Flatpak App ID: {}", app_id));
        }
        let (code, _, stderr) =
            HostBridge::run_command("flatpak", &["override", "--user", "--reset", app_id])?;
        if code == 0 {
            Ok(())
        } else {
            Err(format!("flatpak override reset failed ({}): {}", code, stderr.trim()))
        }
    }

    pub fn list_snap_plugs() -> Vec<SnapPlugPerm> {
        let Ok((0, stdout, _)) = HostBridge::run_command("snap", &["connections", "--all"]) else {
            return Vec::new();
        };

        let mut list = Vec::new();
        for (idx, line) in stdout.lines().enumerate() {
            if idx == 0 {
                continue;
            }
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 3 {
                continue;
            }
            let interface = cols[0].to_string();
            let plug = cols[1].to_string();
            let slot = cols[2].to_string();
            if plug == "-" || !Self::is_valid_snap_plug(&plug) {
                continue;
            }
            let snap_name = plug.split(':').next().unwrap_or("").to_string();
            let connected = slot != "-";
            list.push(SnapPlugPerm {
                snap_name,
                interface,
                plug,
                slot,
                connected,
            });
        }
        list.sort_by(|a, b| a.plug.cmp(&b.plug));
        list
    }

    pub fn toggle_snap_plug(plug_ref: &str, connect: bool) -> Result<(), String> {
        if !Self::is_valid_snap_plug(plug_ref) {
            return Err(format!("Invalid Snap plug reference: {}", plug_ref));
        }
        let action = if connect { "connect" } else { "disconnect" };
        let (code, _, stderr) = HostBridge::run_privileged(&["snap", action, plug_ref])?;
        if code == 0 {
            Ok(())
        } else {
            Err(format!("snap {} {} failed ({}): {}", action, plug_ref, code, stderr.trim()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FlatpakAppPerm, SandboxPermManager};

    #[test]
    fn validates_app_ids_and_snap_plugs() {
        assert!(SandboxPermManager::is_valid_app_id("io.github.antux912012.Mithrandir"));
        assert!(!SandboxPermManager::is_valid_app_id("../evil"));
        assert!(!SandboxPermManager::is_valid_app_id("--flag"));
        assert!(SandboxPermManager::is_valid_snap_plug("rec-go:network"));
        assert!(!SandboxPermManager::is_valid_snap_plug("rec-go;rm"));
        assert!(!SandboxPermManager::is_valid_snap_plug("no-colon"));
    }

    #[test]
    fn parses_flatpak_keyfile_overrides() {
        let mut perm = FlatpakAppPerm {
            app_id: "org.example.App".to_string(),
            name: "Example".to_string(),
            network: false,
            ipc: false,
            wayland: false,
            x11: false,
            pulseaudio: false,
            devices_all: false,
            dri: false,
            home: false,
            host: false,
            xdg_videos: false,
            xdg_documents: false,
            xdg_download: false,
        };
        SandboxPermManager::apply_keyfile_perms(
            "[Context]\nshared=network;ipc;\nsockets=wayland;pulseaudio;\ndevices=dri;\nfilesystems=xdg-videos;home;\n",
            &mut perm,
        );
        assert!(perm.network && perm.ipc && perm.wayland && perm.pulseaudio && perm.dri && perm.xdg_videos && perm.home);
        SandboxPermManager::apply_keyfile_perms(
            "[Context]\nshared=!network;\nfilesystems=!home;\n",
            &mut perm,
        );
        assert!(!perm.network && !perm.home);
    }
}
