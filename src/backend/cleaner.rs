use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;
use crate::backend::host_bridge::HostBridge;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanCategory {
    pub id: String,
    pub name: String,
    pub description: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub file_count: usize,
    pub size_mb: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanResult {
    pub freed_bytes: u64,
    pub freed_mb: f64,
    pub freed_files: usize,
}

pub struct CleanerEngine;

impl CleanerEngine {
    const USER_CACHE_EXCLUSIONS: &'static [&'static str] = &[
        "thumbnails",
        "mozilla",
        "google-chrome",
        "chromium",
        "BraveSoftware",
        "microsoft-edge",
        "pip",
    ];

    /// Strict allowlist check: only known user cache roots, Flatpak/Snap cache
    /// subdirectories, Trash, and explicit package cache directories are permitted.
    pub fn is_path_safe(target: &Path) -> bool {
        if let Ok(meta) = fs::symlink_metadata(target) {
            if meta.file_type().is_symlink() {
                return false;
            }
        }

        let canonical = if target.exists() {
            match target.canonicalize() {
                Ok(c) => c,
                Err(_) => return false,
            }
        } else {
            crate::cleaners::flatpak_guard::normalize_lexical(target)
        };

        if let Ok(home) = std::env::var("HOME") {
            if !home.is_empty() {
                let home_p = Path::new(&home);
                let home_canon = home_p.canonicalize().unwrap_or_else(|_| home_p.to_path_buf());
                for base in [home_p, home_canon.as_path()] {
                    if canonical == base
                        || canonical.starts_with(base.join(".ssh"))
                        || canonical.starts_with(base.join(".gnupg"))
                    {
                        return false;
                    }
                    let allowed_roots = [
                        base.join(".cache"),
                        base.join(".npm/_cacache"),
                        base.join(".cargo/registry/cache"),
                        base.join(".config/stremio/stremio-cache"),
                        base.join(".local/share/Trash"),
                    ];
                    if allowed_roots.iter().any(|r| canonical.starts_with(r)) {
                        return true;
                    }
                    // Allow inner cache subdirs for Flatpak (~/.var/app/*/cache)
                    if let Ok(rel) = canonical.strip_prefix(base.join(".var/app")) {
                        let comps: Vec<_> = rel.components().collect();
                        if comps.len() >= 2 && comps[1].as_os_str() == "cache" {
                            return true;
                        }
                    }
                    // Allow inner cache subdirs for Snap (~/snap/*/<rev>/.cache)
                    if let Ok(rel) = canonical.strip_prefix(base.join("snap")) {
                        let comps: Vec<_> = rel.components().collect();
                        if comps.len() >= 3 && comps[2].as_os_str() == ".cache" {
                            return true;
                        }
                    }
                }
            }
        }

        if Self::PKG_CACHE_DIRS.iter().any(|p| canonical.starts_with(p)) {
            return true;
        }

        false
    }

    /// Returns the base directory used for 7-day soft quarantine batches.
    pub fn quarantine_base_dir() -> Option<PathBuf> {
        let home = std::env::var("HOME").ok().filter(|h| !h.is_empty())?;
        Some(PathBuf::from(home).join(".local/share/mithrandir/quarantine"))
    }

    /// Moves files from `allowed_root/rel_path` into the Mithrandir quarantine directory
    /// using the C++20 `openat2` engine.
    pub fn quarantine_category_subdir(
        allowed_root: &Path,
        rel_path: &str,
        min_age_seconds: u64,
    ) -> Result<crate::native_ffi::CleanSummary, String> {
        let qbase = Self::quarantine_base_dir()
            .ok_or_else(|| "HOME environment variable is not set".to_string())?;
        let root_str = allowed_root
            .to_str()
            .ok_or_else(|| "Non-UTF8 allowed_root".to_string())?;
        let qbase_str = qbase
            .to_str()
            .ok_or_else(|| "Non-UTF8 quarantine_base_dir".to_string())?;
        crate::native_ffi::quarantine_dir_contents(root_str, rel_path, qbase_str, min_age_seconds)
    }

    /// Restores files from the newest quarantine batch back to `~/.cache`.
    pub fn undo_last_quarantine() -> Result<usize, String> {
        let qbase = Self::quarantine_base_dir()
            .ok_or_else(|| "HOME environment variable is not set".to_string())?;
        if !qbase.is_dir() {
            return Err("No quarantine batches found".to_string());
        }
        let mut batches: Vec<PathBuf> = fs::read_dir(&qbase)
            .map_err(|e| format!("Failed reading quarantine dir: {e}"))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        batches.sort();
        let Some(latest) = batches.pop() else {
            return Err("No quarantine batches available to restore".to_string());
        };
        let home = std::env::var("HOME")
            .ok()
            .filter(|h| !h.is_empty())
            .ok_or_else(|| "HOME environment variable is not set".to_string())?;
        let restore_root = PathBuf::from(home).join(".cache/restored-from-quarantine");
        fs::create_dir_all(&restore_root)
            .map_err(|e| format!("Failed creating restore dir: {e}"))?;
        let mut restored = 0usize;
        let mut failed = 0usize;
        for entry in WalkDir::new(&latest).min_depth(1).into_iter().flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let Ok(rel) = entry.path().strip_prefix(&latest) else {
                continue;
            };
            let dest = restore_root.join(rel);
            if let Some(parent) = dest.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if fs::rename(entry.path(), &dest).is_ok() {
                restored += 1;
            } else {
                failed += 1;
            }
        }
        if failed == 0 {
            let _ = fs::remove_dir_all(&latest);
            Ok(restored)
        } else {
            Err(format!(
                "Restored {restored} file(s); {failed} file(s) could not be moved and remain in {}",
                latest.display()
            ))
        }
    }

    pub fn scan_path(path: &Path) -> (u64, usize) {
        Self::scan_path_excluding(path, &[])
    }

    pub fn scan_path_excluding(path: &Path, exclude_subdirs: &[&str]) -> (u64, usize) {
        if !path.exists() {
            return (0, 0);
        }

        WalkDir::new(path)
            .into_iter()
            .filter_entry(|e| {
                if e.depth() == 1 && e.file_type().is_dir() {
                    let fname = e.file_name().to_string_lossy();
                    !exclude_subdirs.contains(&fname.as_ref())
                } else {
                    true
                }
            })
            .par_bridge()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .map(|e| e.metadata().map(|m| m.len()).unwrap_or(0))
            .fold(|| (0u64, 0usize), |(s, c), len| (s + len, c + 1))
            .reduce(|| (0, 0), |(s1, c1), (s2, c2)| (s1 + s2, c1 + c2))
    }

    pub const PKG_CACHE_DIRS: &'static [&'static str] = &[
        "/var/cache/libdnf5",
        "/var/cache/dnf",
        "/var/cache/apt/archives",
        "/var/cache/pacman/pkg",
        "/var/cache/zypp",
        "/var/cache/apk",
    ];

    pub fn get_category_definitions() -> Vec<CleanCategory> {
        let home = std::env::var("HOME")
            .ok()
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| "/nonexistent".to_string());
        let home_p = PathBuf::from(&home);

        let pkg_cache_path = Self::PKG_CACHE_DIRS
            .iter()
            .map(Path::new)
            .find(|p| p.exists())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("/var/cache"));

        let cats = [
            ("thumbnails", "Thumbnail Cache", "Cached image and video thumbnails", home_p.join(".cache/thumbnails")),
            ("user_cache", "User Application Cache", "Application cache files in ~/.cache (excluding browsers, dev, thumbnails)", home_p.join(".cache")),
            ("browser_cache", "Web Browser Caches", "Firefox, Chrome, Chromium, Brave, and Edge caches", home_p.join(".cache/mozilla")),
            ("stremio_cache", "Stremio Streaming Cache", "Torrent parts and media stream cache", home_p.join(".config/stremio/stremio-cache")),
            ("dev_cache", "Developer & Package Caches", "Pip, Cargo, and npm package cache directories", home_p.join(".cache/pip")),
            ("flatpak_cache", "Flatpak Applications Cache", "Safe application caches in ~/.var/app/*/cache (preserves configs, profiles & running apps)", home_p.join(".var/app")),
            ("snap_cache", "Snap Package Cache", "Snap cache data in ~/snap", home_p.join("snap")),
            ("trash", "Trash Bin", "Deleted files in user Trash", home_p.join(".local/share/Trash")),
            ("tmp", "Temporary Files", "Volatile user files in /tmp", PathBuf::from("/tmp")),
            ("package_cache", "Package Manager Cache", "Cached APT, DNF, or Pacman package archives", pkg_cache_path),
        ];

        cats.into_iter()
            .map(|(id, name, desc, path)| CleanCategory {
                id: id.to_string(),
                name: name.to_string(),
                description: desc.to_string(),
                path,
                size_bytes: 0,
                file_count: 0,
                size_mb: 0.0,
            })
            .collect()
    }

    fn browser_cache_dirs(home: &Path) -> [PathBuf; 5] {
        [
            home.join(".cache/mozilla"),
            home.join(".cache/google-chrome"),
            home.join(".cache/chromium"),
            home.join(".cache/BraveSoftware"),
            home.join(".cache/microsoft-edge"),
        ]
    }

    fn dev_cache_dirs(home: &Path) -> [PathBuf; 3] {
        [
            home.join(".cache/pip"),
            home.join(".npm/_cacache"),
            home.join(".cargo/registry/cache"),
        ]
    }

    fn stremio_cache_dirs(home: &Path) -> [PathBuf; 2] {
        [
            home.join(".config/stremio/stremio-cache"),
            PathBuf::from("/tmp/stremio-cache"),
        ]
    }

    /// Returns only `.cache` directories inside `~/snap/<app>/<rev>/.cache` (including `common/.cache`),
    /// preserving all Snap application user configs and profiles.
    pub fn snap_cache_dirs(snap_root: &Path) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        let Ok(apps) = fs::read_dir(snap_root) else {
            return dirs;
        };
        for app_entry in apps.flatten() {
            let app_path = app_entry.path();
            if !app_path.is_dir() {
                continue;
            }
            let Ok(revs) = fs::read_dir(&app_path) else {
                continue;
            };
            for rev_entry in revs.flatten() {
                let cache_dir = rev_entry.path().join(".cache");
                if cache_dir.is_dir() {
                    dirs.push(cache_dir);
                }
            }
        }
        dirs
    }

    fn sum_dirs(dirs: &[PathBuf]) -> (u64, usize) {
        dirs.iter().fold((0u64, 0usize), |(sb, sc), p| {
            let (b, c) = Self::scan_path(p);
            (sb + b, sc + c)
        })
    }

    fn clean_dirs(dirs: &[PathBuf]) -> (u64, usize) {
        dirs.iter().fold((0u64, 0usize), |(sb, sc), p| {
            let (b, c) = Self::clean_path(p);
            (sb + b, sc + c)
        })
    }

    pub fn get_categories() -> Vec<CleanCategory> {
        let home = std::env::var("HOME")
            .ok()
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| "/nonexistent".to_string());
        let home_ref = PathBuf::from(&home);

        Self::get_category_definitions()
            .into_par_iter()
            .map(|mut cat| {
                let (size_bytes, file_count) = match cat.id.as_str() {
                    "tmp" => Self::scan_user_tmp(),
                    "user_cache" => {
                        Self::scan_path_excluding(&cat.path, Self::USER_CACHE_EXCLUSIONS)
                    }
                    "browser_cache" => Self::sum_dirs(&Self::browser_cache_dirs(&home_ref)),
                    "stremio_cache" => Self::sum_dirs(&Self::stremio_cache_dirs(&home_ref)),
                    "dev_cache" => Self::sum_dirs(&Self::dev_cache_dirs(&home_ref)),
                    "flatpak_cache" => {
                        let (app_b, app_c) = crate::cleaners::scan_flatpak_cache(&cat.path)
                            .unwrap_or((0, 0));
                        let (sys_b, sys_c) = crate::cleaners::scan_system_flatpak_caches();
                        (app_b + sys_b, app_c + sys_c)
                    }
                    "snap_cache" => Self::sum_dirs(&Self::snap_cache_dirs(&cat.path)),
                    "package_cache" => {
                        let pkg_dirs: Vec<PathBuf> = Self::PKG_CACHE_DIRS
                            .iter()
                            .map(PathBuf::from)
                            .filter(|p| p.exists())
                            .collect();
                        Self::sum_dirs(&pkg_dirs)
                    }
                    _ => Self::scan_path(&cat.path),
                };

                cat.size_bytes = size_bytes;
                cat.file_count = file_count;
                cat.size_mb = ((size_bytes as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0;
                cat
            })
            .collect()
    }

    #[cfg(unix)]
    fn is_safe_tmp_entry(entry: &walkdir::DirEntry, current_uid: u32) -> bool {
        use std::os::unix::fs::MetadataExt;
        let fname = entry.file_name().to_string_lossy();
        if entry.depth() == 1
            && (fname.starts_with(".X")
                || fname == ".ICE-unix"
                || fname.starts_with("ssh-")
                || fname.starts_with("tmux-")
                || fname.starts_with("wayland-")
                || fname.starts_with("pulse-")
                || fname.starts_with("pipewire-")
                || fname.starts_with("dbus-")
                || fname.starts_with("mithrandir-"))
        {
            return false;
        }
        if let Ok(meta) = entry.path().symlink_metadata() {
            if entry.file_type().is_dir() {
                return meta.uid() == current_uid;
            }
            meta.is_file() && meta.uid() == current_uid
        } else {
            false
        }
    }

    pub fn scan_user_tmp() -> (u64, usize) {
        #[cfg(unix)]
        {
            let current_uid = unsafe { libc::geteuid() };
            let tmp = Path::new("/tmp");
            if !tmp.exists() {
                return (0, 0);
            }

            WalkDir::new(tmp)
                .min_depth(1)
                .into_iter()
                .filter_entry(|e| Self::is_safe_tmp_entry(e, current_uid))
                .par_bridge()
                .filter_map(|e| e.ok())
                .filter(|e| e.file_type().is_file())
                .map(|e| e.path().symlink_metadata().map(|m| m.len()).unwrap_or(0))
                .fold(|| (0u64, 0usize), |(s, c), len| (s + len, c + 1))
                .reduce(|| (0, 0), |(s1, c1), (s2, c2)| (s1 + s2, c1 + c2))
        }
        #[cfg(not(unix))]
        {
            (0, 0)
        }
    }

    pub fn clean_path(path: &Path) -> (u64, usize) {
        Self::clean_path_excluding(path, &[])
    }

    pub fn clean_path_excluding(path: &Path, exclude_subdirs: &[&str]) -> (u64, usize) {
        if !Self::is_path_safe(path) || !path.exists() {
            return (0, 0);
        }
        let Ok(root_meta) = fs::symlink_metadata(path) else {
            return (0, 0);
        };
        if root_meta.file_type().is_symlink() {
            return (0, 0);
        }
        #[cfg(unix)]
        if path.starts_with("/tmp") || path.starts_with("/var/tmp") {
            use std::os::unix::fs::MetadataExt;
            let current_uid = unsafe { libc::geteuid() };
            if root_meta.uid() != current_uid {
                return (0, 0);
            }
        }

        WalkDir::new(path)
            .min_depth(1)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                if e.depth() == 1 && e.file_type().is_dir() {
                    let fname = e.file_name().to_string_lossy();
                    !exclude_subdirs.contains(&fname.as_ref())
                } else {
                    true
                }
            })
            .par_bridge()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .map(|e| {
                let len = e.path().symlink_metadata().map(|m| m.len()).unwrap_or(0);
                if fs::remove_file(e.path()).is_ok() {
                    (len, 1usize)
                } else {
                    (0, 0)
                }
            })
            .reduce(|| (0, 0), |(s1, c1), (s2, c2)| (s1 + s2, c1 + c2))
    }

    pub fn clean_user_tmp() -> (u64, usize) {
        #[cfg(unix)]
        {
            let current_uid = unsafe { libc::geteuid() };
            let tmp = Path::new("/tmp");
            if !tmp.exists() {
                return (0, 0);
            }

            WalkDir::new(tmp)
                .min_depth(1)
                .follow_links(false)
                .into_iter()
                .filter_entry(|e| Self::is_safe_tmp_entry(e, current_uid))
                .par_bridge()
                .filter_map(|e| e.ok())
                .filter(|e| e.file_type().is_file())
                .map(|e| {
                    let Ok(meta) = e.path().symlink_metadata() else {
                        return (0, 0);
                    };
                    // Only remove /tmp files older than 1 hour to avoid deleting active locks/builds/downloads
                    let is_stale = meta
                        .modified()
                        .ok()
                        .and_then(|m| std::time::SystemTime::now().duration_since(m).ok())
                        .is_some_and(|age| age.as_secs() >= 3600);
                    if !is_stale {
                        return (0, 0);
                    }
                    let size = meta.len();
                    if fs::remove_file(e.path()).is_ok() {
                        (size, 1usize)
                    } else {
                        (0, 0)
                    }
                })
                .reduce(|| (0, 0), |(s1, c1), (s2, c2)| (s1 + s2, c1 + c2))
        }
        #[cfg(not(unix))]
        {
            (0, 0)
        }
    }

    pub fn clean_category(cat_id: &str) -> CleanResult {
        Self::clean_category_checked(cat_id).unwrap_or(CleanResult {
            freed_bytes: 0,
            freed_mb: 0.0,
            freed_files: 0,
        })
    }

    pub fn clean_category_checked(cat_id: &str) -> Result<CleanResult, String> {
        let home = std::env::var("HOME")
            .ok()
            .filter(|h| !h.is_empty())
            .ok_or_else(|| "HOME environment variable is not set".to_string())?;
        let home_p = PathBuf::from(&home);

        let (bytes, count) = match cat_id {
            "thumbnails" => match Self::quarantine_category_subdir(&home_p, ".cache/thumbnails", 0) {
                Ok(summary) => (summary.bytes_moved, summary.files_moved as usize),
                Err(e) => {
                    eprintln!("Warning: quarantine move failed ({e}); falling back to direct removal");
                    Self::clean_path(&home_p.join(".cache/thumbnails"))
                }
            },
            "user_cache" => {
                Self::clean_path_excluding(&home_p.join(".cache"), Self::USER_CACHE_EXCLUSIONS)
            }
            "browser_cache" => Self::clean_dirs(&Self::browser_cache_dirs(&home_p)),
            "stremio_cache" => Self::clean_dirs(&Self::stremio_cache_dirs(&home_p)),
            "dev_cache" => Self::clean_dirs(&Self::dev_cache_dirs(&home_p)),
            "flatpak_cache" => {
                let (app_b, app_c) = crate::cleaners::clean_flatpak_cache(&home_p.join(".var/app"))?;
                let (sys_b, sys_c) = crate::cleaners::clean_system_flatpak_caches();
                (app_b + sys_b, app_c + sys_c)
            }
            "snap_cache" => Self::clean_dirs(&Self::snap_cache_dirs(&home_p.join("snap"))),
            "trash" => Self::clean_path(&home_p.join(".local/share/Trash")),
            "tmp" => Self::clean_user_tmp(),
            "package_cache" => {
                let pkg_dirs: Vec<PathBuf> = Self::PKG_CACHE_DIRS
                    .iter()
                    .map(PathBuf::from)
                    .filter(|p| p.exists())
                    .collect();
                let (before_b, before_c) = Self::sum_dirs(&pkg_dirs);
                let cmd: &[&str] = if HostBridge::which("apt-get").is_some() {
                    &["apt-get", "clean"]
                } else if HostBridge::which("dnf").is_some() {
                    &["dnf", "clean", "all"]
                } else if HostBridge::which("pacman").is_some() {
                    &["pacman", "-Sc", "--noconfirm"]
                } else if HostBridge::which("zypper").is_some() {
                    &["zypper", "clean", "--all"]
                } else if HostBridge::which("apk").is_some() {
                    &["apk", "cache", "clean"]
                } else {
                    return Err("No supported package manager cache cleaner found".to_string());
                };
                let (code, _, stderr) = HostBridge::run_privileged(cmd)?;
                if code != 0 {
                    return Err(format!("Package cache cleanup cancelled or failed (code {}): {}", code, stderr.trim()));
                }
                let (after_b, after_c) = Self::sum_dirs(&pkg_dirs);
                (before_b.saturating_sub(after_b), before_c.saturating_sub(after_c))
            }
            _ => (0, 0),
        };

        Ok(CleanResult {
            freed_bytes: bytes,
            freed_mb: ((bytes as f64 / (1024.0 * 1024.0)) * 10.0).round() / 10.0,
            freed_files: count,
        })
    }
}
