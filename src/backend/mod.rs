pub mod monitor;
pub mod cleaner;
pub mod smart_boost;
pub mod processes;
pub mod autostart;
pub mod services;
pub mod packages;
pub mod btrfs;
pub mod coreboot;
pub mod indicator;
pub mod host_bridge;
pub mod distro;
pub mod diagnostics;
pub mod desktop_opt;
pub mod firmware;
pub mod gaming;
pub mod settings;
pub mod graphics;
pub mod network;
pub mod firewall;

pub use monitor::{BatteryInfo, SystemMonitor};
pub use cleaner::{CleanerEngine, CleanCategory};
pub use smart_boost::SmartBoostEngine;
pub use processes::{ProcessManager, ProcessItem};
pub use autostart::{AutostartManager, AutostartEntry};
pub use services::{ServiceManager, ServiceInfo};
pub use packages::{PackageManager, PackageItem};
pub use btrfs::{BtrfsManager, BtrfsSnapshot};
pub use coreboot::{CorebootCmosOption, CorebootManager, CorebootPersonalisationConfig, CorebootStatus};
pub use indicator::{NotificationManager, BackgroundDaemon};
pub use host_bridge::HostBridge;
pub use distro::{DistroDetector, DistroFamily};
pub use diagnostics::DiagnosticsCollector;
pub use desktop_opt::{DesktopEnv, DesktopOptimizer, OptimizationItem};
pub use firmware::{FirmwareDevice, FirmwareManager, FirmwareUpdate};
pub use gaming::{GamingOptimization, GamingOptimizer, GamingToolStatus};
pub use settings::AppSettings;
pub use graphics::{GraphicsManager, GraphicsCapabilities};
pub use network::{
    DnsBenchmarkResult, DnsVariant, NetworkOptimization, NetworkOptimizer, NetworkStatus,
    NetworkTestReport,
};
pub use firewall::{FirewallBackend, FirewallManager, FirewallRule, FirewallStatus};
