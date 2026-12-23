use std::path::Path;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphicsCapabilities {
    pub vulkan_available: bool,
    pub opengl_available: bool,
    pub dri_device_found: bool,
    pub card_name: String,
    pub active_renderer: String,
}

pub struct GraphicsManager;

impl GraphicsManager {
    /// Detects if Vulkan ICD drivers or runtime libraries are present.
    pub fn is_vulkan_available() -> bool {
        let icd_paths = [
            "/usr/share/vulkan/icd.d",
            "/etc/vulkan/icd.d",
            "/run/host/usr/share/vulkan/icd.d",
        ];

        for path in &icd_paths {
            if let Ok(entries) = std::fs::read_dir(path) {
                if entries.filter_map(Result::ok).any(|e| {
                    let p = e.path();
                    let is_json = p.extension().is_some_and(|ext| ext == "json");
                    let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                    // Ignore software/virtual Vulkan ICDs (Lavapipe, VirtIO)
                    is_json && !name.contains("lvp_icd") && !name.contains("virtio_icd")
                }) {
                    return true;
                }
            }
        }

        Path::new("/usr/lib/x86_64-linux-gnu/libvulkan.so.1").exists()
            || Path::new("/usr/lib/aarch64-linux-gnu/libvulkan.so.1").exists()
            || Path::new("/usr/lib64/libvulkan.so.1").exists()
            || Path::new("/usr/lib/libvulkan.so.1").exists()
    }

    /// Detects if OpenGL / DRM hardware acceleration devices exist.
    pub fn is_opengl_available() -> bool {
        Path::new("/dev/dri/renderD128").exists() || Path::new("/dev/dri/card0").exists()
    }

    /// Scans graphics capabilities on the host.
    pub fn detect_capabilities() -> GraphicsCapabilities {
        let vulkan = Self::is_vulkan_available();
        let opengl = Self::is_opengl_available();
        let dri = Path::new("/dev/dri").is_dir();

        let card_name = crate::backend::monitor::SystemMonitor::get_gpu_info()
            .map(|g| g.name)
            .unwrap_or_else(|| "Unknown Graphics Device".to_string());

        let active_renderer = std::env::var("GSK_RENDERER").unwrap_or_else(|_| "auto".to_string());

        GraphicsCapabilities {
            vulkan_available: vulkan,
            opengl_available: opengl,
            dri_device_found: dri,
            card_name,
            active_renderer,
        }
    }

    /// Applies GSK renderer environment variable for GTK4 scene graph rendering.
    pub fn apply_acceleration_settings(hw_accel_enabled: bool, preferred_renderer: &str) {
        // Respect explicit user overrides (e.g. from launcher or shell env).
        if std::env::var_os("GSK_RENDERER").is_some() {
            return;
        }

        if !hw_accel_enabled || preferred_renderer == "cairo" || preferred_renderer == "software" {
            // Force CPU software rendering (Cairo)
            std::env::set_var("GSK_RENDERER", "cairo");
            return;
        }

        match preferred_renderer {
            "vulkan" => {
                if Self::is_vulkan_available() {
                    std::env::set_var("GSK_RENDERER", "vulkan");
                } else if Self::is_opengl_available() {
                    std::env::set_var("GSK_RENDERER", "gl");
                } else {
                    std::env::set_var("GSK_RENDERER", "cairo");
                }
            }
            "gl" | "opengl" => {
                if Self::is_opengl_available() {
                    std::env::set_var("GSK_RENDERER", "gl");
                } else {
                    std::env::set_var("GSK_RENDERER", "cairo");
                }
            }
            _ => {
                // Auto mode: avoid forcing Vulkan inside Flatpak/Snap sandboxes where
                // runtime libvulkan.so.1 can cause syncobj stalls or launch failures.
                let is_sandboxed = Path::new("/.flatpak-info").exists()
                    || std::env::var_os("SNAP").is_some();
                if is_sandboxed {
                    if !Self::is_opengl_available() {
                        std::env::set_var("GSK_RENDERER", "cairo");
                    }
                    // Otherwise let GTK4 pick its native sandbox-safe renderer.
                } else if Self::is_opengl_available() {
                    std::env::set_var("GSK_RENDERER", "gl");
                } else if Self::is_vulkan_available() {
                    std::env::set_var("GSK_RENDERER", "vulkan");
                } else {
                    std::env::set_var("GSK_RENDERER", "cairo");
                }
            }
        }
    }
}
