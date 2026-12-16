# Changelog

All notable changes to **Mithrandir** are documented in this file.

## [1.7.0] - 2026-12-16

### Fixed
- **Startup Screen Reader Activation (`src/ai/manager.rs`)**:
  - `AiEngineManager::detect_orca_runtime()` previously called `HostBridge::which("orca")` first, resolving to `/usr/bin/orca` (the GNOME Screen Reader) and running `/usr/bin/orca status` on startup. Added `is_gnome_screen_reader()` to exclude `/usr/bin/orca`, `/bin/orca`, and GNOME Screen Reader Python scripts, and prioritized `~/.config/orca/linux-orca-cli-shim/orca` and `orca-ide`.
- **Arch / CachyOS Running Kernel Protection (`src/kernel/manager.rs`)**:
  - Added `is_kernel_running()` checking `/usr/lib/modules/<uname -r>/pkgbase` and matching `vmlinuz` binaries so Arch/CachyOS kernels (`/boot/vmlinuz-linux*`) are never misidentified as non-running, and refused removal of the last remaining kernel.
- **NetworkManager DNS Elevation & `/etc/resolv.conf` Safety (`src/backend/network.rs`)**:
  - Fixed `apply_dns()` and `reset_dns_auto()` `pkexec` fallbacks that omitted `"nmcli"` before `"connection" "modify"`.
  - Added a symlink guard before writing `/etc/resolv.conf` directly.
- **GNOME Fractional Scaling Preservation (`src/backend/desktop_opt.rs`)**:
  - Disabling `gnome_fractional_scaling` now removes only `scale-monitor-framebuffer` and `xwayland-native-scaling`, preserving existing `org.gnome.mutter experimental-features` (such as `variable-refresh-rate`).
- **UI Pango & Timer Lifecycle (`src/ui/firmware.rs`, `src/ui/gaming.rs`, `src/ui/ai.rs`, `src/ui/dashboard.rs`, `src/ui/services.rs`, `src/ui/processes.rs`)**:
  - Fixed literal `"Refresh &amp; Scan"` button label in Firmware, escaped dynamic Pango markup strings, and handled `TryRecvError::Disconnected` in worker polling loops.

### Added & Improved
- **Intel 4th Gen (Haswell) → Modern Intel (Core Ultra / `xe`) Consistency (`src/hardware/memory.rs`, `src/power/`, `src/backend/monitor.rs`, `src/backend/graphics.rs`)**:
  - Fixed `deduce_memory_specs()` to classify Intel 2nd–5th Gen (`2xxx`–`5xxx`, including Haswell) as `DDR3 / DDR3L` (`204-pin SO-DIMM`) and Core Ultra (`Core(TM) Ultra`) / `12xxx+` as `DDR5`.
  - Guarded `set_epp()` with `is_epp_supported()`, disabled `epp_row` in the UI on pre-HWP CPUs, and fixed `PowerPreset::LowLatency` on pre-HWP `intel_pstate` vs `intel_pstate=active` / `amd_pstate=active`.
  - Added `xe` DRM GPU load telemetry (`device/tile0/gt0/freq0/act_freq`) and `i915` `gt_act_freq_mhz` preference; excluded software Vulkan ICDs (`lvp_icd`, `virtio_icd`).
- **AMD, ZRAM & MGLRU Tuning (`src/power/`, `src/backend/desktop_opt.rs`, `src/backend/smart_boost.rs`, `src/backend/gaming.rs`)**:
  - Added **Ryzen X3D 3D V-Cache** switching (`amd_x3d_mode`: `cache` in `Gaming`, `frequency` in `LowLatency`) and `amdgpu` VRAM telemetry.
  - Added distro-agnostic **ZRAM-Aware VM Tuning** (`zram_smart_vm`) and **Multi-Gen LRU (`enable_mglru`)** (`0x0007`), replacing the redundant `ubuntu_desktop_sysctl`.
  - Updated `SmartBoostEngine` auto-boost to use `drop_caches=1` (pagecache only) and `gaming_vm_max_map_count` reset to `1048576`.
- **Experimental ARM64 (`aarch64`) Support (`src/hardware/system.rs`, `src/backend/monitor.rs`, `src/power/coordinator.rs`, `src/backend/desktop_opt.rs`)**:
  - Added `[Experimental] ARM64 GPU Devfreq Performance Governor` (`arm64_devfreq_perf`) and `[Experimental] ARM64 PSCI Deep-Idle Bypass` (`arm64_cpuidle_low_latency`).
  - Updated `PowerPreset::Battery` on `aarch64` to use `schedutil` when available, added `/proc/device-tree/model` board identification, and added SoC GPU detection (`panfrost`, `panthor`, `asahi`, `msm`, `v3d`, `etnaviv`, `tegra`).
- **Performance & Distro-Agnosticism (`src/ui/dashboard.rs`, `src/backend/monitor.rs`, `src/os_info.rs`, `src/backend/packages.rs`, `src/backend/cleaner.rs`)**:
  - Replaced 500ms/300ms dashboard polling timers with `connect_map`/`connect_unmap` and `async_channel::bounded(1)` + `spawn_local`.
  - Cached DRM card metadata, skipped `nvidia-smi` on runtime-suspended Optimus dGPUs (12s cache), filtered `hwmon` CPU sensors to `Package id 0`/`Tctl`/`Tdie`, and cached `os_info::detect_os()`.
  - Added `zypper` (openSUSE) and `apk` (Alpine) package/cache support.

## [1.6.0] - 2026-12-15

### Added
- **Networking & One-Click DNS Optimizer** (`src/backend/network.rs`, `src/ui/network.rs`):
  - One-click DNS presets with variants and explanations for Cloudflare, AdGuard Public, Cisco OpenDNS, Google DNS, and DNS4EU.
  - Custom IPv4/IPv6 DNS configuration with strict IP validation, NetworkManager (`nmcli`) / `systemd-resolved` / `/etc/resolv.conf` support, and one-click DHCP reset.
  - Concurrent UDP:53 Network & DNS Benchmark Tester that measures latency and recommends the fastest reliable DNS.
  - Kernel TCP/IP stack optimizations (TCP BBR, Fair Queue, TCP Fast Open, MTU probing, 16 MB socket buffers) with `/etc/sysctl.d/99-mithrandir-network.conf` persistence.
- **Advanced Firewall Management** (`src/backend/firewall.rs`, `src/ui/network.rs`):
  - Multi-backend UFW and `firewalld` management (enable/disable, default incoming policies, logging levels, firewalld zones, Lockdown Mode, and Reset with confirmation modal).
  - Quick service presets (rate-limited SSH, HTTP, HTTPS, KDE Connect, LocalSend) and custom port/range/CIDR rule builder with active rule inspection and deletion.
- **Orca-Style AI Engine & Profile Orchestrator** (`src/ai/manager.rs`, `src/ui/ai.rs`):
  - Multi-profile AI account management (`0o600` persistence), specialized agent roles (`GeneralAssistant`, `SystemDiagnostics`, `PerformanceTuner`, `SecurityAuditor`), Orca CLI runtime bridge, and task dispatch history.

### Security & Fixes
- Eliminated main-thread `pkexec` / `walkdir` UI freezes, fixed `std::env::set_var` multi-threaded data race, hardened `SafetyGuard` and AI command confirmation modals, and removed shell interpolation in privileged helpers.

## [1.4.0] - 2026-11-22

### Added
- **Plymouth Boot Splash Management & Theme Switcher** (`src/backend/plymouth.rs`, `src/ui/plymouth.rs`):
  - Discovers installed Plymouth themes across `/usr/share/plymouth/themes` and `/run/host/usr/share/plymouth/themes`, parsing `[Plymouth Theme]` INI manifests and resolving PNG preview thumbnails.
  - Cross-distro initramfs rebuild orchestration with live streaming build log console (`update-initramfs` on Debian/Ubuntu, `dracut` / `plymouth-set-default-theme -R` on Fedora/RHEL/openSUSE/Mandriva, `mkinitcpio` / `booster` on Arch/CachyOS, and read-only declarative guidance on immutable OSTree/NixOS).
  - Boot pipeline readiness audit checking `quiet`, `splash`, `GRUB_GFXPAYLOAD_LINUX=keep`, Arch `/etc/mkinitcpio.conf` `plymouth` hook, and NVIDIA KMS (`nvidia-drm.modeset=1`), with one-click GRUB flag remediation.
  - Safe bounded 6-second theme preview with guaranteed `EXIT/INT/TERM` `plymouth quit` teardown.
  - Custom theme archive importer (`.tar.gz`, `.tar.xz`, `.zip`, or folder) with unprivileged staging validation, 50 MiB size cap, symlink/traversal rejection, and `.plymouth` manifest verification.
  - Automatic `/etc/plymouth/plymouthd.conf.bak` snapshots, `ShowDelay` / `DeviceTimeout` tuning, and one-click rollback.
  - Added `--plymouth-status` and `--plymouth-apply <theme>` CLI flags and `io.github.antux912012.Mithrandir.manage-plymouth` Polkit policy action.
- **GRUB2 & Coreboot Personalisation** (`src/backend/coreboot.rs`, `src/backend/grub.rs`, `src/ui/grub.rs`):
  - GRUB theme discovery (`theme.txt`), background wallpaper (`GRUB_BACKGROUND`), 16-color palette presets (`Nord Frost`, `Matrix Terminal`, `Solarized Dark`, `Gruvbox Warm`, `High Contrast`) + custom FG/BG pickers, `.pf2` font discovery + `grub-mkfont` TTF/OTF converter, `GRUB_GFXMODE`, `GRUB_GFXPAYLOAD_LINUX`, `GRUB_TERMINAL_OUTPUT`, and `GRUB_TIMEOUT_STYLE`.
  - Coreboot firmware detection via DMI and `/sys/firmware/coreboot` (Dasharo, MrChromebox, Libreboot, System76, Star Labs), live `nvramtool` CMOS/NVRAM option editing, baseline 4:2:0 JPEG CBFS bootsplash staging command generator, and Coreboot GRUB2 payload `etc/grub.cfg` snippet generator.
- **Comprehensive Battery Diagnostic Report** (`src/hardware/battery.rs`, `src/ui/hardware/battery_view.rs`, `src/hardware/system.rs`):
  - Reports charge/discharge cycle count with wear classification, capacity wear %, AC adapter status, ETA, live/nominal/max voltage rails, power (W) & current (mA), mAh capacities using real battery voltage, thermal telemetry, charge start/stop thresholds, cell count estimate, and EC/BIOS/ACPI firmware details.
  - Added inline expandable report preview, **Copy Report**, **Export (.md)** to `~/Documents`, and `--battery-report` CLI flag.

### Fixed
- **GRUB Submenu & BLS Entry Resolution**: Fixed `parse_structured_menu_entries` to emit exact `1>0` submenu indices instead of flat indices, and added BootLoaderSpec (`/boot/loader/entries/*.conf`) parsing for Fedora/RHEL.
- **GRUB Single-Prompt Atomic Writes & Flatpak Backup Fix**: Consolidated backup, restore, and save operations into single `pkexec` invocations with atomic temp-file writes, fixing Flatpak `.bak` overwrite issues and skipping `mkconfig` when restoring only `grub.cfg.bak`.
- **GRUB Parsing, Validation & UI Performance**: Fixed `GRUB_TIMEOUT=-1` UI clamping, `export` / inline-comment / `# KEY=` parsing, duplicate active key generation, Fedora `grubby --remove-args` diffing, and eliminated periodic `which` subprocesses from the GTK main thread.
- **Immutable OSTree Detection**: Updated `is_immutable_system()` to also detect `/run/ostree-booted`.
- **Battery UI Units**: Fixed power rate unit label (`W` instead of `Wh`) and dynamic cell count display.

---

## [1.3.2] - 2026-11-20
- Hardened Flatpak & `/tmp` cache cleaner with `symlink_metadata()` checks and active session file protection.
- Improved error propagation for kernel/power/systemd operations and BTRFS snapshot validation.
- Removed AI API keys from `curl` command-line arguments and reduced background polling overhead.

## [1.3.1] - 2026-11-13
- Bundled 58 Papirus symbolic SVG icons via GResource.

## [1.3.0] - 2026-11-13
- Added distro-aware GRUB strategy (Debian drop-ins, Fedora BLS + `grubby`, Arch/openSUSE/Gentoo direct atomic updates) and Flatpak `/run/host` path translation.
