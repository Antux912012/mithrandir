use std::fs;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::backend::host_bridge::HostBridge;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsVariant {
    pub id: String,
    pub provider: String,
    pub variant_name: String,
    pub primary: String,
    pub secondary: String,
    pub ipv6_primary: Option<String>,
    pub ipv6_secondary: Option<String>,
    pub description: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkStatus {
    pub active_connection: Option<String>,
    pub active_interface: Option<String>,
    pub current_dns: Vec<String>,
    pub backend: String,
    pub gateway_reachable: bool,
    pub internet_reachable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkOptimization {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub sysctl_key: String,
    pub target_value: String,
    pub current_value: String,
    pub is_applied: bool,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsBenchmarkResult {
    pub variant_id: String,
    pub provider: String,
    pub variant_name: String,
    pub primary_ip: String,
    pub latency_ms: Option<f64>,
    pub success_count: u8,
    pub total_probes: u8,
    pub recommended: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkTestReport {
    pub gateway_ok: bool,
    pub internet_ok: bool,
    pub dns_resolution_ok: bool,
    pub results: Vec<DnsBenchmarkResult>,
    pub best_variant_id: Option<String>,
    pub summary: String,
}

pub struct NetworkOptimizer;

impl NetworkOptimizer {
    /// Returns all built-in DNS providers and their variants with clear explanations.
    pub fn dns_presets() -> Vec<DnsVariant> {
        vec![
            // Cloudflare
            DnsVariant {
                id: "cloudflare_standard".to_string(),
                provider: "Cloudflare".to_string(),
                variant_name: "Standard (1.1.1.1)".to_string(),
                primary: "1.1.1.1".to_string(),
                secondary: "1.0.0.1".to_string(),
                ipv6_primary: Some("2606:4700:4700::1111".to_string()),
                ipv6_secondary: Some("2606:4700:4700::1001".to_string()),
                description: "Ultra-fast global anycast DNS with strict no-logging privacy and DNSSEC validation.".to_string(),
                tags: vec!["Fast".into(), "Privacy".into(), "DNSSEC".into()],
            },
            DnsVariant {
                id: "cloudflare_malware".to_string(),
                provider: "Cloudflare".to_string(),
                variant_name: "Malware Blocking (1.1.1.2)".to_string(),
                primary: "1.1.1.2".to_string(),
                secondary: "1.0.0.2".to_string(),
                ipv6_primary: Some("2606:4700:4700::1112".to_string()),
                ipv6_secondary: Some("2606:4700:4700::1002".to_string()),
                description: "Blocks known malware, ransomware, and phishing domains at the DNS level.".to_string(),
                tags: vec!["Security".into(), "Anti-Malware".into()],
            },
            DnsVariant {
                id: "cloudflare_family".to_string(),
                provider: "Cloudflare".to_string(),
                variant_name: "Family (Malware + Adult Filter)".to_string(),
                primary: "1.1.1.3".to_string(),
                secondary: "1.0.0.3".to_string(),
                ipv6_primary: Some("2606:4700:4700::1113".to_string()),
                ipv6_secondary: Some("2606:4700:4700::1003".to_string()),
                description: "Blocks malware, phishing, and adult content for family-safe browsing.".to_string(),
                tags: vec!["Family".into(), "Security".into()],
            },
            // AdGuard Public DNS
            DnsVariant {
                id: "adguard_default".to_string(),
                provider: "AdGuard Public".to_string(),
                variant_name: "Default (Ad & Tracker Blocking)".to_string(),
                primary: "94.140.14.14".to_string(),
                secondary: "94.140.15.15".to_string(),
                ipv6_primary: Some("2a10:50c0::ad1:ff".to_string()),
                ipv6_secondary: Some("2a10:50c0::ad2:ff".to_string()),
                description: "Blocks advertisements, online trackers, analytics, and phishing domains network-wide.".to_string(),
                tags: vec!["Ad-Block".into(), "Anti-Tracker".into()],
            },
            DnsVariant {
                id: "adguard_unfiltered".to_string(),
                provider: "AdGuard Public".to_string(),
                variant_name: "Non-Filtering".to_string(),
                primary: "94.140.14.140".to_string(),
                secondary: "94.140.14.141".to_string(),
                ipv6_primary: Some("2a10:50c0::1:ff".to_string()),
                ipv6_secondary: Some("2a10:50c0::2:ff".to_string()),
                description: "Pure unfiltered AdGuard DNS without ad-blocking or content filtering.".to_string(),
                tags: vec!["Unfiltered".into(), "Privacy".into()],
            },
            DnsVariant {
                id: "adguard_family".to_string(),
                provider: "AdGuard Public".to_string(),
                variant_name: "Family Protection".to_string(),
                primary: "94.140.14.15".to_string(),
                secondary: "94.140.15.16".to_string(),
                ipv6_primary: Some("2a10:50c0::bad1:ff".to_string()),
                ipv6_secondary: Some("2a10:50c0::bad2:ff".to_string()),
                description: "Blocks ads, trackers, and adult websites, and enforces Safe Search on major search engines.".to_string(),
                tags: vec!["Family".into(), "Ad-Block".into()],
            },
            // Cisco OpenDNS
            DnsVariant {
                id: "opendns_home".to_string(),
                provider: "Cisco OpenDNS".to_string(),
                variant_name: "Home (Standard)".to_string(),
                primary: "208.67.222.222".to_string(),
                secondary: "208.67.220.220".to_string(),
                ipv6_primary: Some("2620:119:35::35".to_string()),
                ipv6_secondary: Some("2620:119:53::53".to_string()),
                description: "High-reliability Cisco DNS with built-in phishing protection and typosquatting defense.".to_string(),
                tags: vec!["Reliable".into(), "Anti-Phishing".into()],
            },
            DnsVariant {
                id: "opendns_familyshield".to_string(),
                provider: "Cisco OpenDNS".to_string(),
                variant_name: "FamilyShield".to_string(),
                primary: "208.67.222.123".to_string(),
                secondary: "208.67.220.123".to_string(),
                ipv6_primary: Some("2620:119:35::123".to_string()),
                ipv6_secondary: Some("2620:119:53::123".to_string()),
                description: "Pre-configured parental control DNS blocking adult content, proxies, and phishing sites.".to_string(),
                tags: vec!["Family".into(), "Parental Control".into()],
            },
            // Google Public DNS
            DnsVariant {
                id: "google_standard".to_string(),
                provider: "Google DNS".to_string(),
                variant_name: "Standard (8.8.8.8)".to_string(),
                primary: "8.8.8.8".to_string(),
                secondary: "8.8.4.4".to_string(),
                ipv6_primary: Some("2001:4860:4860::8888".to_string()),
                ipv6_secondary: Some("2001:4860:4860::8844".to_string()),
                description: "Global anycast DNS with full DNSSEC support, DDoS resilience, and broad CDN peering.".to_string(),
                tags: vec!["Global".into(), "DNSSEC".into()],
            },
            // DNS4EU (European Union Public DNS)
            DnsVariant {
                id: "dns4eu_protective".to_string(),
                provider: "DNS4EU".to_string(),
                variant_name: "Protective (Malware & Phishing)".to_string(),
                primary: "86.54.11.1".to_string(),
                secondary: "86.54.11.201".to_string(),
                ipv6_primary: Some("2a13:1001::86:54:11:1".to_string()),
                ipv6_secondary: Some("2a13:1001::86:54:11:201".to_string()),
                description: "EU-hosted, GDPR-compliant public DNS blocking malicious domains, phishing, and botnets.".to_string(),
                tags: vec!["EU / GDPR".into(), "Security".into()],
            },
            DnsVariant {
                id: "dns4eu_adblock".to_string(),
                provider: "DNS4EU".to_string(),
                variant_name: "Protective + Ad Blocking".to_string(),
                primary: "86.54.11.13".to_string(),
                secondary: "86.54.11.213".to_string(),
                ipv6_primary: Some("2a13:1001::86:54:11:13".to_string()),
                ipv6_secondary: Some("2a13:1001::86:54:11:213".to_string()),
                description: "EU-hosted GDPR-compliant DNS combining malware protection with ad and tracker blocking.".to_string(),
                tags: vec!["EU / GDPR".into(), "Ad-Block".into()],
            },
            DnsVariant {
                id: "dns4eu_child".to_string(),
                provider: "DNS4EU".to_string(),
                variant_name: "Protective + Child Protection".to_string(),
                primary: "86.54.11.12".to_string(),
                secondary: "86.54.11.212".to_string(),
                ipv6_primary: Some("2a13:1001::86:54:11:12".to_string()),
                ipv6_secondary: Some("2a13:1001::86:54:11:212".to_string()),
                description: "EU-hosted GDPR-compliant DNS blocking malware and adult/inappropriate content.".to_string(),
                tags: vec!["EU / GDPR".into(), "Family".into()],
            },
            DnsVariant {
                id: "dns4eu_unfiltered".to_string(),
                provider: "DNS4EU".to_string(),
                variant_name: "Unfiltered".to_string(),
                primary: "86.54.11.100".to_string(),
                secondary: "86.54.11.200".to_string(),
                ipv6_primary: Some("2a13:1001::86:54:11:100".to_string()),
                ipv6_secondary: Some("2a13:1001::86:54:11:200".to_string()),
                description: "EU-hosted GDPR-compliant DNS with zero filtering or domain blocking.".to_string(),
                tags: vec!["EU / GDPR".into(), "Unfiltered".into()],
            },
        ]
    }

    /// Validates an IPv4 or IPv6 address string strictly in Rust.
    pub fn validate_ip(ip_str: &str) -> Result<IpAddr, String> {
        let trimmed = ip_str.trim();
        if trimmed.is_empty() {
            return Err("DNS IP address cannot be empty".to_string());
        }
        trimmed
            .parse::<IpAddr>()
            .map_err(|_| format!("Invalid IP address: '{}'", trimmed))
    }

    /// Detects active NetworkManager connection name and primary interface.
    pub fn detect_active_connection() -> (Option<String>, Option<String>) {
        if let Ok((0, out, _)) = HostBridge::run_command(
            "nmcli",
            &["-t", "-f", "NAME,DEVICE,STATE", "connection", "show", "--active"],
        ) {
            for line in out.lines() {
                // nmcli -t escapes literal ':' in connection names as '\:'
                let placeholder = "\x00";
                let escaped = line.replace("\\:", placeholder);
                let parts: Vec<&str> = escaped.split(':').collect();
                if parts.len() >= 3 && parts[2] == "activated" && parts[1] != "lo" {
                    let conn = parts[0].replace(placeholder, ":").trim().to_string();
                    let dev = parts[1].replace(placeholder, ":").trim().to_string();
                    if !conn.is_empty() && !dev.is_empty() {
                        return (Some(conn), Some(dev));
                    }
                }
            }
        }
        (None, Self::detect_default_interface())
    }

    fn detect_default_interface() -> Option<String> {
        if let Ok((0, out, _)) = HostBridge::run_command("ip", &["route", "show", "default"]) {
            for line in out.lines() {
                let tokens: Vec<&str> = line.split_whitespace().collect();
                if let Some(idx) = tokens.iter().position(|&t| t == "dev") {
                    if let Some(dev) = tokens.get(idx + 1) {
                        return Some((*dev).to_string());
                    }
                }
            }
        }
        None
    }

    /// Reads currently configured DNS servers from resolvectl or /etc/resolv.conf.
    pub fn get_current_dns() -> Vec<String> {
        let mut servers = Vec::new();
        if let Ok((0, out, _)) = HostBridge::run_command("resolvectl", &["dns"]) {
            for line in out.lines() {
                if let Some((_, rhs)) = line.split_once(':') {
                    for token in rhs.split_whitespace() {
                        if token.parse::<IpAddr>().is_ok() && !servers.contains(&token.to_string()) {
                            servers.push(token.to_string());
                        }
                    }
                }
            }
        }

        if servers.is_empty() {
            if let Ok(content) = fs::read_to_string("/etc/resolv.conf") {
                for line in content.lines() {
                    let trimmed = line.trim();
                    if let Some(rest) = trimmed.strip_prefix("nameserver") {
                        if let Some(ip) = rest.split_whitespace().next() {
                            if ip.parse::<IpAddr>().is_ok() && !servers.contains(&ip.to_string()) {
                                servers.push(ip.to_string());
                            }
                        }
                    }
                }
            }
        }
        servers
    }

    pub fn get_status() -> NetworkStatus {
        let (conn, iface) = Self::detect_active_connection();
        let current_dns = Self::get_current_dns();
        let backend = if conn.is_some() {
            "NetworkManager (nmcli)".to_string()
        } else if HostBridge::which("resolvectl").is_some() {
            "systemd-resolved".to_string()
        } else {
            "/etc/resolv.conf".to_string()
        };

        let gateway_reachable = Self::check_gateway_reachable();
        let internet_reachable = Self::probe_dns_udp("1.1.1.1", Duration::from_millis(800)).is_some()
            || Self::probe_dns_udp("8.8.8.8", Duration::from_millis(800)).is_some();

        NetworkStatus {
            active_connection: conn,
            active_interface: iface,
            current_dns,
            backend,
            gateway_reachable,
            internet_reachable,
        }
    }

    fn check_gateway_reachable() -> bool {
        if let Ok((0, out, _)) = HostBridge::run_command("ip", &["route", "show", "default"]) {
            for line in out.lines() {
                let tokens: Vec<&str> = line.split_whitespace().collect();
                if let Some(idx) = tokens.iter().position(|&t| t == "via") {
                    if let Some(gw) = tokens.get(idx + 1) {
                        if gw.parse::<IpAddr>().is_ok() {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    /// Applies custom primary and optional secondary DNS servers (IPv4 and/or IPv6) in one click.
    pub fn apply_dns(primary: &str, secondary: Option<&str>) -> Result<String, String> {
        let p_ip = Self::validate_ip(primary)?;
        let s_ip = match secondary {
            Some(s) if !s.trim().is_empty() => Some(Self::validate_ip(s)?),
            _ => None,
        };

        let mut all_ips = vec![p_ip];
        if let Some(s) = s_ip {
            all_ips.push(s);
        }

        let v4_list: Vec<String> = all_ips.iter().filter(|ip| ip.is_ipv4()).map(|ip| ip.to_string()).collect();
        let v6_list: Vec<String> = all_ips.iter().filter(|ip| ip.is_ipv6()).map(|ip| ip.to_string()).collect();
        let dns_summary: Vec<String> = all_ips.iter().map(|ip| ip.to_string()).collect();
        let dns_display = dns_summary.join(" ");

        // 1. Prefer NetworkManager if an active connection exists
        let (conn_opt, iface_opt) = Self::detect_active_connection();
        if let Some(conn) = conn_opt {
            if !conn.starts_with('-') && !conn.contains('\0') {
                let mut nm_args: Vec<String> = vec!["connection".into(), "modify".into(), conn.clone()];
                if !v4_list.is_empty() {
                    nm_args.push("ipv4.ignore-auto-dns".into());
                    nm_args.push("yes".into());
                    nm_args.push("ipv4.dns".into());
                    nm_args.push(v4_list.join(" "));
                }
                if !v6_list.is_empty() {
                    nm_args.push("ipv6.ignore-auto-dns".into());
                    nm_args.push("yes".into());
                    nm_args.push("ipv6.dns".into());
                    nm_args.push(v6_list.join(" "));
                }
                let arg_refs: Vec<&str> = nm_args.iter().map(|s| s.as_str()).collect();
                let apply_res = HostBridge::run_command("nmcli", &arg_refs);
                let ok_unpriv = matches!(&apply_res, Ok((0, _, _)));
                if !ok_unpriv {
                    let mut priv_args: Vec<&str> = Vec::with_capacity(arg_refs.len() + 1);
                    priv_args.push("nmcli");
                    priv_args.extend_from_slice(&arg_refs);
                    let (code, _, err) = HostBridge::run_privileged(&priv_args)?;
                    if code != 0 {
                        return Err(format!("nmcli modify failed: {}", err.trim()));
                    }
                    let _ = HostBridge::run_privileged(&["nmcli", "connection", "up", &conn]);
                } else {
                    let _ = HostBridge::run_command("nmcli", &["connection", "up", &conn]);
                }
                return Ok(format!("Applied DNS ({}) to NetworkManager connection '{}'", dns_display, conn));
            }
        }

        // 2. Fallback to systemd-resolved (resolvectl)
        if let Some(iface) = iface_opt {
            if !iface.starts_with('-') && HostBridge::which("resolvectl").is_some() {
                let mut args: Vec<String> = vec!["resolvectl".to_string(), "dns".to_string(), iface.clone()];
                for ip in &all_ips {
                    args.push(ip.to_string());
                }
                let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
                let (code, _, err) = HostBridge::run_privileged(&refs)?;
                if code == 0 {
                    return Ok(format!("Applied DNS ({}) via systemd-resolved on {}", dns_display, iface));
                }
                return Err(format!("resolvectl failed: {}", err.trim()));
            }
        }

        // 3. Fallback to /etc/resolv.conf via privileged tee (no shell interpolation)
        if std::fs::symlink_metadata("/etc/resolv.conf")
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Err(
                "/etc/resolv.conf is a symlink managed by systemd-resolved/resolvconf; configure DNS via NetworkManager or systemd-resolved instead.".to_string(),
            );
        }
        let mut resolv_content = String::from("# Generated by Mithrandir Network Optimizer\n");
        for ip in &all_ips {
            resolv_content.push_str(&format!("nameserver {}\n", ip));
        }
        let (code, _, err) = HostBridge::run_privileged_with_stdin(&["tee", "/etc/resolv.conf"], &resolv_content)?;
        if code == 0 {
            Ok(format!("Applied DNS ({}) to /etc/resolv.conf", dns_display))
        } else {
            Err(format!("Failed to write /etc/resolv.conf: {}", err.trim()))
        }
    }

    /// Resets DNS (IPv4 and IPv6) to automatic DHCP-provided settings on the active NetworkManager connection.
    pub fn reset_dns_auto() -> Result<String, String> {
        let (conn_opt, _) = Self::detect_active_connection();
        if let Some(conn) = conn_opt {
            if !conn.starts_with('-') && !conn.contains('\0') {
                let nm_args = [
                    "connection",
                    "modify",
                    &conn,
                    "ipv4.ignore-auto-dns",
                    "no",
                    "ipv4.dns",
                    "",
                    "ipv6.ignore-auto-dns",
                    "no",
                    "ipv6.dns",
                    "",
                ];
                let res = HostBridge::run_command("nmcli", &nm_args);
                if !matches!(&res, Ok((0, _, _))) {
                    let mut priv_args = Vec::with_capacity(nm_args.len() + 1);
                    priv_args.push("nmcli");
                    priv_args.extend_from_slice(&nm_args);
                    let (code, _, err) = HostBridge::run_privileged(&priv_args)?;
                    if code != 0 {
                        return Err(format!("Failed to reset DNS: {}", err.trim()));
                    }
                    let _ = HostBridge::run_privileged(&["nmcli", "connection", "up", &conn]);
                } else {
                    let _ = HostBridge::run_command("nmcli", &["connection", "up", &conn]);
                }
                return Ok(format!("Restored automatic DHCP DNS on '{}'", conn));
            }
        }
        Err("No active NetworkManager connection found to reset to DHCP".to_string())
    }

    fn read_sysctl(key: &str) -> Option<String> {
        let path = format!("/proc/sys/{}", key.replace('.', "/"));
        fs::read_to_string(path).ok().map(|s| s.trim().to_string())
    }

    /// Lists kernel TCP/IP network optimizations with live status.
    pub fn list_optimizations() -> Vec<NetworkOptimization> {
        let bbr_avail = fs::read_to_string("/proc/sys/net/ipv4/tcp_available_congestion_control")
            .map(|s| s.contains("bbr"))
            .unwrap_or(false)
            || Path::new("/lib/modules").exists();

        let defs = [
            (
                "tcp_bbr",
                "TCP BBR Congestion Control",
                "Improves throughput and reduces bufferbloat latency on modern broadband & Wi-Fi",
                "net.ipv4.tcp_congestion_control",
                "bbr",
                bbr_avail,
            ),
            (
                "fq_qdisc",
                "Fair Queue (FQ) Packet Scheduler",
                "Required companion qdisc for BBR pacing and lower tail latency",
                "net.core.default_qdisc",
                "fq",
                true,
            ),
            (
                "tcp_fastopen",
                "TCP Fast Open (Client + Server)",
                "Reduces TCP handshake round-trips for faster repeat connections",
                "net.ipv4.tcp_fastopen",
                "3",
                true,
            ),
            (
                "tcp_mtu_probing",
                "TCP MTU Path Probing",
                "Prevents black-hole packet drops on VPNs and PPPoE links",
                "net.ipv4.tcp_mtu_probing",
                "1",
                true,
            ),
            (
                "rmem_max",
                "High-Throughput Socket Receive Buffer (16 MB)",
                "Increases max TCP receive window for gigabit downloads",
                "net.core.rmem_max",
                "16777216",
                true,
            ),
            (
                "wmem_max",
                "High-Throughput Socket Send Buffer (16 MB)",
                "Increases max TCP send window for high-bandwidth uploads",
                "net.core.wmem_max",
                "16777216",
                true,
            ),
        ];

        defs.into_iter()
            .map(|(id, title, subtitle, sysctl_key, target_value, available)| {
                let current_value = Self::read_sysctl(sysctl_key).unwrap_or_else(|| "unknown".to_string());
                let is_applied = current_value == target_value;
                NetworkOptimization {
                    id: id.to_string(),
                    title: title.to_string(),
                    subtitle: subtitle.to_string(),
                    sysctl_key: sysctl_key.to_string(),
                    target_value: target_value.to_string(),
                    current_value,
                    is_applied,
                    available,
                }
            })
            .collect()
    }

    /// Validates a sysctl key/value pair against strict allowlists before applying.
    pub fn is_valid_sysctl_kv(key: &str, val: &str) -> bool {
        let valid_key = !key.is_empty()
            && key.starts_with("net.")
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_'));
        let valid_val = !val.is_empty()
            && val.len() <= 32
            && val
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
        valid_key && valid_val
    }

    pub fn apply_optimization(id: &str, enable: bool) -> Result<String, String> {
        let opts = Self::list_optimizations();
        let opt = opts
            .into_iter()
            .find(|o| o.id == id)
            .ok_or_else(|| format!("Unknown network optimization: {}", id))?;

        let value = if enable {
            opt.target_value.as_str()
        } else {
            match id {
                "tcp_bbr" => "cubic",
                "fq_qdisc" => "fq_codel",
                "tcp_fastopen" => "1",
                "tcp_mtu_probing" => "0",
                "rmem_max" | "wmem_max" => "212992",
                _ => return Err("Unsupported reset target".to_string()),
            }
        };

        if !Self::is_valid_sysctl_kv(&opt.sysctl_key, value) {
            return Err("Invalid sysctl key or value".to_string());
        }

        let kv = format!("{}={}", opt.sysctl_key, value);
        let (code, _, err) = HostBridge::run_privileged(&["sysctl", "-w", &kv])?;
        if code == 0 {
            Ok(format!("Set {} = {}", opt.sysctl_key, value))
        } else {
            Err(format!("sysctl failed: {}", err.trim()))
        }
    }

    pub fn apply_all_optimizations() -> Result<String, String> {
        let opts = Self::list_optimizations();
        let mut args = vec!["sysctl".to_string(), "-w".to_string()];
        let mut conf = String::from("# Generated by Mithrandir Network Optimizer\n");
        let mut count = 0usize;

        for opt in opts {
            if !opt.available {
                continue;
            }
            if !Self::is_valid_sysctl_kv(&opt.sysctl_key, &opt.target_value) {
                continue;
            }
            args.push(format!("{}={}", opt.sysctl_key, opt.target_value));
            conf.push_str(&format!("{} = {}\n", opt.sysctl_key, opt.target_value));
            count += 1;
        }

        if count == 0 {
            return Ok("No applicable network optimizations found".to_string());
        }

        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let (code, _, err) = HostBridge::run_privileged(&arg_refs)?;
        if code != 0 {
            return Err(format!("Failed to apply sysctl optimizations: {}", err.trim()));
        }

        let persist_res = HostBridge::run_privileged_with_stdin(
            &["tee", "/etc/sysctl.d/99-mithrandir-network.conf"],
            &conf,
        );
        match persist_res {
            Ok((0, _, _)) => Ok(format!("Applied and persisted {} network optimizations", count)),
            _ => Ok(format!(
                "Applied {} network optimizations for this session (reboot persistence skipped)",
                count
            )),
        }
    }

    /// Sends a minimal DNS A-record query for `example.com` over UDP:53 and measures RTT in ms.
    pub fn probe_dns_udp(server_ip: &str, timeout: Duration) -> Option<f64> {
        let ip: IpAddr = server_ip.trim().parse().ok()?;
        let target = SocketAddr::new(ip, 53);
        let bind_addr = if ip.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
        let socket = UdpSocket::bind(bind_addr).ok()?;
        socket.set_read_timeout(Some(timeout)).ok()?;
        socket.set_write_timeout(Some(timeout)).ok()?;
        socket.connect(target).ok()?;

        static DNS_TXID: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0x1337);
        let seq = DNS_TXID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| (d.subsec_nanos() & 0xFFFF) as u16)
            .unwrap_or(0xA55A);
        let txid = seq ^ nanos;
        let tx0 = (txid >> 8) as u8;
        let tx1 = (txid & 0xFF) as u8;

        // Minimal DNS query packet: RD=1, QDCOUNT=1, QNAME=example.com, QTYPE=A, QCLASS=IN
        let query: [u8; 29] = [
            tx0, tx1, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e',
            0x03, b'c', b'o', b'm', 0x00,
            0x00, 0x01, 0x00, 0x01,
        ];

        let mut buf = [0u8; 512];
        let start = Instant::now();
        socket.send(&query).ok()?;
        let n = socket.recv(&mut buf).ok()?;
        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        let is_response = n >= 12 && (buf[2] & 0x80) != 0;
        let rcode = if n >= 12 { buf[3] & 0x0F } else { 0xFF };
        if is_response && rcode == 0 && buf[0] == tx0 && buf[1] == tx1 {
            Some((elapsed_ms * 10.0).round() / 10.0)
        } else {
            None
        }
    }

    /// Benchmarks all primary DNS presets concurrently and recommends the fastest reliable DNS.
    pub fn run_network_and_dns_test() -> NetworkTestReport {
        let gateway_ok = Self::check_gateway_reachable();
        let presets = Self::dns_presets();

        // Probe one representative or all presets concurrently (3 probes each)
        let mut results: Vec<DnsBenchmarkResult> = std::thread::scope(|s| {
            let handles: Vec<_> = presets
                .iter()
                .map(|preset| {
                    s.spawn(move || {
                        let total_probes = 3u8;
                        let mut latencies = Vec::new();
                        for _ in 0..total_probes {
                            if let Some(ms) = Self::probe_dns_udp(&preset.primary, Duration::from_millis(900)) {
                                latencies.push(ms);
                            }
                        }
                        let success_count = latencies.len() as u8;
                        let avg_ms = if latencies.is_empty() {
                            None
                        } else {
                            let avg = latencies.iter().sum::<f64>() / latencies.len() as f64;
                            Some((avg * 10.0).round() / 10.0)
                        };
                        DnsBenchmarkResult {
                            variant_id: preset.id.clone(),
                            provider: preset.provider.clone(),
                            variant_name: preset.variant_name.clone(),
                            primary_ip: preset.primary.clone(),
                            latency_ms: avg_ms,
                            success_count,
                            total_probes,
                            recommended: false,
                            reason: if let Some(ms) = avg_ms {
                                format!("{:.1} ms avg ({}/{} probes)", ms, success_count, total_probes)
                            } else {
                                "Unreachable / timed out".to_string()
                            },
                        }
                    })
                })
                .collect();

            handles
                .into_iter()
                .filter_map(|h| h.join().ok())
                .collect()
        });

        // Sort by highest success_count first, then lowest latency_ms
        results.sort_by(|a, b| {
            b.success_count
                .cmp(&a.success_count)
                .then_with(|| match (a.latency_ms, b.latency_ms) {
                    (Some(la), Some(lb)) => la.partial_cmp(&lb).unwrap_or(std::cmp::Ordering::Equal),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                })
        });

        let dns_resolution_ok = results.iter().any(|r| r.success_count > 0);
        let internet_ok = dns_resolution_ok;
        let mut best_variant_id = None;

        if let Some(best) = results.first_mut() {
            if best.success_count > 0 {
                best.recommended = true;
                best.reason = format!(
                    "Recommended: {:.1} ms avg ({}/{} probes)",
                    best.latency_ms.unwrap_or(0.0),
                    best.success_count,
                    best.total_probes
                );
                best_variant_id = Some(best.variant_id.clone());
            }
        }

        let summary = if let Some(best) = results.first().filter(|r| r.recommended) {
            format!(
                "Network online. Fastest DNS: {} — {} ({}, {:.1} ms)",
                best.provider,
                best.variant_name,
                best.primary_ip,
                best.latency_ms.unwrap_or(0.0)
            )
        } else if gateway_ok {
            "Local gateway reachable, but external DNS probes timed out. Check firewall or ISP connection.".to_string()
        } else {
            "No active internet or DNS connectivity detected.".to_string()
        };

        NetworkTestReport {
            gateway_ok,
            internet_ok,
            dns_resolution_ok,
            results,
            best_variant_id,
            summary,
        }
    }
}
