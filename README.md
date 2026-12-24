<!-- gnome51-latest-release -->
> **Latest Release (`v1.7.2` — GNOME 51 / Python 3.14):** Migrated to `org.gnome.Platform//51` with harmonized version metadata, updated Flatpak/Snapcraft packaging, and AppStream release notes.  
> [GitHub Release](https) · [Snapcraft](//github.com/Antux912012/mithrandir/releases/tag/v1.7.1-gnome51:https://snapcraft.io/mithrandir)
<!-- /gnome51-latest-release -->

<p align="center">
  <img src="data/icons/hicolor/scalable/apps/io.github.antux912012.Mithrandir.svg" width="128" height="128" alt="Mithrandir Application Icon" />
</p>

<h1 align="center">Mithrandir 🦀</h1>

<p align="center">
  <strong>Native GTK4 & Libadwaita GNU/Linux System Optimizer, Deep Cleaner, BORE Scheduler & Power Manager</strong><br>
  <em>Blazing-fast native execution, instant startup, and low memory overhead written in Rust.</em>
</p>

<p align="center">
  <a href="#-installation"><img src="https://img.shields.io/badge/version-1.7.0-brightgreen.svg" alt="Version" /></a>
  <a href="https://www.gnu.org/licenses/gpl-3.0"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-blue.svg" alt="License: GPL-3.0-or-later" /></a>
  <a href="https://gtk.org/"><img src="https://img.shields.io/badge/GUI-GTK%204%20%7C%20Libadwaita-brightgreen.svg" alt="GTK4 & Libadwaita" /></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-1.80%2B-informational.svg" alt="Rust 1.80+" /></a>
  <a href="https://github.com/Antux912012/mithrandir"><img src="https://img.shields.io/badge/Platform-GNU%2FLinux%20(x86__64%20%7C%20arm64)-orange.svg" alt="Platform" /></a>
</p>

<p align="center">
  <a href="https://snapcraft.io/mithrandir"><img src="https://snapcraft.io/en/dark/install.svg" alt="Get it from the Snap Store" /></a>
</p>

---

> [!IMPORTANT]
> **Trademark & Non-Affiliation Disclaimer**: Mithrandir is an independent open-source utility developed by Antonio (`Antux912012`) and is not affiliated with, endorsed by, or sponsored by the CachyOS, GNOME, Debian, Fedora, or Arch Linux projects.

**Mithrandir** is a blazing-fast, native system optimizer, deep cleaner, telemetry monitor, BORE kernel scheduler controller, and hardware power optimizer written in **Rust** with **GTK4** and **Libadwaita**, engineered for instant startup, minimal memory footprint, and robust multi-distribution compatibility.

> [!NOTE]
> **What's New in v1.7.0:**
> - 🔒 **Security & Reliability Hardening**: Enforced strict Polkit `--apply-kernel-state` privilege scoping + sysfs token validation, shell-free `SafetyGuard` command execution, symlink-safe `/tmp` & Flatpak cache cleaning, `127.0.0.1`-bound Elrond `llama-server` with graceful shutdown, lazy tab construction, atomic `0600` settings/profile writes, and `EPERM`-gated process signaling.
> - 📦 **Full Multi-Arch (`x86_64` & `aarch64`) + NixOS Flake**: Added native `aarch64` / `arm64` packaging support across `.deb`, `.rpm`, `.flatpak`, AUR `PKGBUILD`, Snap (`snapcraft.yaml`), and `flake.nix` (`x86_64-linux` & `aarch64-linux`).
> - 🔇 **Startup Screen Reader Fix**: Fixed `detect_orca_runtime()` accidentally invoking `/usr/bin/orca` (GNOME Screen Reader) instead of the Orca AI CLI shim (`orca-ide`).
> - 💻 **Intel 4th Gen (Haswell) → Core Ultra Consistency**: Added Intel `xe` GPU frequency load telemetry, `i915` `gt_act_freq_mhz` probing, Haswell `DDR3/DDR3L` & pre-HWP EPP handling, Core Ultra `(TM)` memory detection, and `Package id 0` single-file thermal polling.
> - 🔥 **AMD, ZRAM & MGLRU Tuning**: Added Ryzen X3D 3D V-Cache switching (`amd_x3d_mode`), `amdgpu` VRAM telemetry, distro-agnostic **ZRAM-aware VM tuning**, and **Multi-Gen LRU (MGLRU)** support.
> - 🧪 **Experimental ARM64 (`aarch64`) Optimizations**: Added experimental ARM64 GPU `devfreq` performance & PSCI `cpuidle` low-latency toggles, `schedutil` Battery scaling, Device Tree board/CPU identification, and SoC GPU (`panfrost`, `panthor`, `asahi`, `msm`, `v3d`, `tegra`) detection.
> - 🛡️ **System Safety & Distro-Agnostic Hardening**: Added Arch/CachyOS `pkgbase` running-kernel protection, NetworkManager `pkexec` & Mutter experimental-feature preservation fixes, event-driven dashboard telemetry (`async_channel` + `connect_map`), and `zypper` / `apk` support.

---

## 📸 Screenshots

| 📊 Real-Time Dashboard & Telemetry | ⚡ Kernel & Power Management |
| :---: | :---: |
| ![Dashboard](data/screenshots/01-dashboard.png) | ![Kernel & Power](data/screenshots/02-kernel-power.png) |

| 🧹 Multi-Category Deep Cache Cleaner | 📦 Multi-Backend Package Uninstaller |
| :---: | :---: |
| ![Cleaner](data/screenshots/03-cleaner.png) | ![Uninstaller](data/screenshots/04-uninstaller.png) |

| 🤖 Elrond AI Optimizer & Vulkan `llama.cpp` | ⚙️ GNOME Accent Colors & Acceleration |
| :---: | :---: |
| ![AI Optimizer](data/screenshots/06-ai-optimizer.png) | ![Preferences](data/screenshots/07-preferences.png) |

---

## ⚡ Current Feature Matrix

| Feature / Area | Capabilities | Status |
| :--- | :--- | :--- |
| **System Dashboard & Telemetry** | CPU, Dual GPU, Network Rx/Tx, Thermal Zones, Battery Wh/Health, Host Specs | ✅ Active |
| **Hardware Inspection & Guide** | Check Your Hardware integration: Battery FRU/health, NVMe/SATA, RAM SODIMM, EDID display, PCI network & parts replacement | ✅ Active |
| **Elrond AI (Vulkan `llama.cpp`)** | Hardware-tiered Vulkan GPU `llama-server` orchestration, local agents & APIs | ✅ Active |
| **Kernel, BORE & DKMS** | BORE runtime/persist toggle, installed kernel cleanup, LSM/SquashFS & DKMS | ✅ Active |
| **Gaming Optimizer** | SteamOS `vm.max_map_count`, split-lock, NMI watchdog, GameMode, 12GB shader cache | ✅ Active |
| **Firmware & UEFI (`fwupd`)** | LVFS metadata refresh, capsule updates & Reboot to BIOS/UEFI Setup | ✅ Active |
| **Desktop & Distro Tuning** | GNOME, KDE Plasma & Ubuntu/Ubuntu-like (`apt`, `snap`, `sysctl`, `apport`) | ✅ Active |
| **Smart Boost (RAM & Cache trim)**| Standby cache trimming, debounced re-entrancy guard, automated threshold daemon | ✅ Active |
| **Multi-Threaded Cache Cleaner** | Thumbnails, Browser, Stremio, Dev, Trash, Journal, Flatpak sandbox safe cache | ✅ Active |
| **Process & Task Explorer** | Live accurate CPU% & RAM, filter, search, kill/terminate signals | ✅ Active |
| **Startup Applications** | XDG desktop autostart entry management | ✅ Active |
| **Systemd Services Manager** | Unit inspection, start/stop/restart, and live systemd service status | ✅ Active |
| **Unified Package Uninstaller** | Native (`apt`/`dnf`/`pacman`), Flatpak, Snap, `pip`, `uv`, Conda, `npm`, Podman/Docker | ✅ Active |
| **System Tray & Background Mode** | Pure Rust StatusNotifierItem (SNI) + DBusMenu with auto dark/light theme | ✅ Active |
| **BTRFS Snapshots** | Automated snapshots, subvolume inspection & rollback management | ✅ Active |

---

### 🛡️ System Tray & Background Architecture (GTK4 + Pure Rust D-Bus)

Standard `libappindicator` links against GTK3 (`GtkMenu`), which causes fatal runtime symbol conflicts when loaded into a GTK4 process. Mithrandir solves this natively:
- **Pure Rust D-Bus SNI (`ksni`)**: Implements `org.kde.StatusNotifierItem` and `com.canonical.dbusmenu` entirely in Rust without GTK3 C bindings.
- **Freedesktop Symbolic Icons**: 16x16 monochrome symbolic icon (`mithrandir-status-symbolic.svg`) with transparent background that automatically adapts to both dark and light desktop panels.
- **Seamless Window Interception**: Closing the window hides it (`set_hide_on_close(true)`) while keeping the `GApplication` event loop active via `app.hold()`.
- **Tray Menu Actions**:
  1. **Run Smartboost**: Triggers RAM and disk cache reclamation with desktop notifications and re-entrancy locking.
  2. **Battery Power Saver**: Hardware-level power optimization toggle synced bidirectionally between the GTK4 UI and panel menu.
  3. **Open Mithrandir**: Restores and focuses the main Libadwaita window.
  4. **Quit Mithrandir**: Cleanly shuts down background threads and exits the application.
- **Autostart & Background Launch**: Pass `--background` or `--minimized` to initialize the app in the background without popping up the main window.

### ⚡ Hardware Power Saver & Multi-Distro Adaptability (`src/os_info.rs`)

Mithrandir includes hardware-level battery and power saving controls synced across the Libadwaita UI and the panel indicator:
- **Intel P-State & CPU EPP**: Toggles `intel_pstate/no_turbo` (`"1"` vs `"0"`) and dynamically switches CPU Energy Performance Preference (`energy_performance_preference`) between `"power"` and `"balance_performance"`.
- **PCIe ASPM**: Switches PCIe Active State Power Management policy to `"powersupersave"` for deep NVMe and bus power management.
- **Zero-Password Udev Optimization**: Generates `99-mithrandir-power.rules` dynamically targeting the correct administrative group (`wheel` for Fedora/Arch/openSUSE, `sudo` for Debian/Ubuntu).
- **SELinux & Immutability Awareness**: Native `/etc/os-release` detection (`src/os_info.rs`) automatically recognizes NixOS and immutable trees, gracefully skipping direct `/etc` modifications with clear user guidance.

### 🔒 Flatpak Sandbox Permissions

When packaged as a Flatpak (`io.github.antux912012.Mithrandir`), Mithrandir requests the following permissions:
- `--filesystem=home` and `--filesystem=~/.var/app`: Required to scan and clean user caches, thumbnails, developer build caches, XDG autostart entries, and per-app Flatpak caches (`~/.var/app/*/cache` only).
- `--talk-name=org.freedesktop.Flatpak`: Required to bridge system diagnostics, package management, BTRFS snapshots, and GRUB/kernel operations to the host via `flatpak-spawn --host`.
- `--system-talk-name=org.freedesktop.systemd1`, `--system-talk-name=org.freedesktop.UPower.PowerProfiles`, `--system-talk-name=net.hadess.PowerProfiles`: Required for systemd service inspection and system power profile switching.
- `--talk-name=org.kde.StatusNotifierWatcher`: Required for StatusNotifierItem system tray integration.

---

## 📦 Installation

Pre-built standalone packages are ready in the repository root:

### Flatpak Bundle (`.flatpak` — `x86_64` & `aarch64`)
Install the sandboxed single-file bundle:
```bash
# x86_64 (amd64)
flatpak install --user mithrandir_1.7.0_x86_64.flatpak

# aarch64 (arm64)
flatpak install --user mithrandir_1.7.0_aarch64.flatpak
```
Run via Flatpak:
```bash
flatpak run io.github.antux912012.Mithrandir
```

### Debian / Ubuntu Package (`.deb` — `amd64` & `arm64`)
```bash
# x86_64 (amd64)
sudo dpkg -i mithrandir_1.7.0_amd64.deb

# aarch64 (arm64)
sudo dpkg -i mithrandir_1.7.0_arm64.deb
```

### Fedora / RHEL / openSUSE Package (`.rpm` — `x86_64` & `aarch64`)
```bash
# x86_64
sudo dnf install ./mithrandir-1.7.0-1.x86_64.rpm

# aarch64
sudo dnf install ./mithrandir-1.7.0-1.aarch64.rpm
```

### NixOS / Nix Flakes (`x86_64-linux` & `aarch64-linux`)
```bash
# Run directly without installing
nix run github:Antux912012/mithrandir

# Or build from local checkout
nix build .#default
```

### Arch Linux / CachyOS (AUR)
```bash
# Using an AUR helper
yay -S mithrandir
# Or building manually from packaging/aur
cd packaging/aur && makepkg -si
```

### Snap (Snapcraft / Snap Store, `strict` confinement on `core26`)
```bash
# Install locally built snap:
sudo snap install --dangerous mithrandir_*.snap

# Build reproducibly in an ubuntu:latest Podman container:
podman run --rm --network=host -v "$PWD:/workspace" -w /workspace \
  localhost/ubuntu-snap-builder:latest snapcraft pack --destructive-mode
```

#### Snapcraft & Snap Store Publishing Policy
- **Confinement & Base**: Built on `core26` with `confinement: strict`, `grade: stable`, and `extensions: [gnome]`, using `adopt-info: mithrandir` + AppStream `io.github.antux912012.Mithrandir.metainfo.xml` for Snap Store metadata compliance.
- **Interfaces (`plugs`)**: `home` (user cache cleaning), `network` (optional update/diagnostic checks), `password-manager-service` (keyring), and read-only telemetry interfaces (`system-observe`, `hardware-observe`, `mount-observe`) for hardware and system diagnostics under strict confinement.

---

## 🚀 CLI Usage

Mithrandir can be run as a full Libadwaita GUI app or invoked directly from the terminal:

```bash
# Launch the Libadwaita GUI
mithrandir

# Launch minimized directly into the system tray / background
mithrandir --background

# Perform instant one-click performance boost
mithrandir --smart-boost

# View live system telemetry
mithrandir --monitor

# Inspect CachyOS BORE kernel & power status
mithrandir --kernel

# Scan cleanable clutter and caches
mithrandir --clean
```

---

## 🛠️ Building from Source

### Quick Build with Makefile
```bash
# Build all targets (release binary, Flatpak, Deb, RPM, AppImage)
make all

# Build only the Flatpak bundle
make flatpak

# Build only the Debian package
make deb

# Build only the RPM package
make rpm

# Build only the AppImage package
make appimage

# Run unit & integration test suite
make test
```

---

## 🙏 Acknowledgments & Project Inspirations

Mithrandir was built with gratitude for the open-source Linux ecosystem and draws inspiration from the following outstanding projects:

- **[Stacer](https://github.com/oguzhaninan/Stacer)** (`oguzhaninan/Stacer`) — Inspiration for the real-time hardware telemetry dashboard, system cleaner, and service/process management workflows.
- **[BleachBit](https://github.com/bleachbit/bleachbit)** (`bleachbit/bleachbit`) — Inspiration for safe, multi-category system and browser cache cleaning.
- **[CachyOS](https://github.com/CachyOS)** (`CachyOS`) — Inspiration for BORE (`sched_bore`) scheduler integration, interactive latency tuning, and kernel/power optimization profiles.
- **[GNOME & Libadwaita](https://gitlab.gnome.org/GNOME/libadwaita)** / **[gtk4-rs](https://github.com/gtk-rs/gtk4-rs)** — Native GNOME Human Interface Guidelines (HIG) and Rust GTK4/Libadwaita bindings.
- **[sysinfo](https://github.com/GuillaumeGomez/sysinfo)** & **[ksni](https://github.com/iovxw/ksni)** — Pure-Rust hardware telemetry and StatusNotifierItem (`org.kde.StatusNotifierItem`) tray support without GTK3 symbol conflicts.

---

## 🔮 Project Roadmap & Future Rebranding

- **Deprecation of Standard Mithrandir**: The legacy Python/GTK4 version ([Mithrandir](https://github.com/Antux912012/mithrandir)) has been superseded by this native Rust implementation.
- **Continuous Improvements**: Active feature development, deep hardware integrations, system cleaners, and package management continue exclusively in Mithrandir.

---

<p align="center">
  <a href="https://lounge.ai/@antux912012"><img src="https://lounge.ai/api/badge/antux912012" alt="Antonio De Gaetano on AI Lounge" height="28"></a>
</p>
