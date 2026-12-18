use std::net::IpAddr;

use serde::{Deserialize, Serialize};

use crate::backend::host_bridge::HostBridge;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FirewallBackend {
    Ufw,
    Firewalld,
    Nftables,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirewallRule {
    pub id: String,
    pub action: String,
    pub direction: String,
    pub target: String,
    pub source: String,
    pub comment: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirewallStatus {
    pub backend: FirewallBackend,
    pub backend_name: String,
    pub enabled: bool,
    pub default_incoming: String,
    pub default_outgoing: String,
    pub logging_level: String,
    pub active_zone: Option<String>,
    pub available_zones: Vec<String>,
    pub rules: Vec<FirewallRule>,
}

pub struct FirewallManager;

impl FirewallManager {
    /// Detects the active/available firewall backend on the host.
    pub fn detect_backend() -> FirewallBackend {
        // Prefer active service if both are installed
        if HostBridge::which("firewall-cmd").is_some() {
            if let Ok((0, _, _)) = HostBridge::run_command("firewall-cmd", &["--state"]) {
                return FirewallBackend::Firewalld;
            }
        }
        if HostBridge::which("ufw").is_some() {
            return FirewallBackend::Ufw;
        }
        if HostBridge::which("firewall-cmd").is_some() {
            return FirewallBackend::Firewalld;
        }
        if HostBridge::which("nft").is_some() {
            return FirewallBackend::Nftables;
        }
        FirewallBackend::None
    }

    /// Validates a port number (`"22"`) or port range (`"1714:1764"`).
    pub fn validate_port_spec(port: &str) -> Result<String, String> {
        let trimmed = port.trim();
        if trimmed.is_empty() {
            return Err("Port specification cannot be empty".to_string());
        }
        if let Some((start_s, end_s)) = trimmed.split_once(':') {
            let start: u16 = start_s
                .parse()
                .map_err(|_| format!("Invalid start port in range: '{}'", trimmed))?;
            let end: u16 = end_s
                .parse()
                .map_err(|_| format!("Invalid end port in range: '{}'", trimmed))?;
            if start == 0 || end == 0 || start >= end {
                return Err(format!("Invalid port range: '{}' (must be 1..65535 and start < end)", trimmed));
            }
            Ok(format!("{}:{}", start, end))
        } else {
            let p: u16 = trimmed
                .parse()
                .map_err(|_| format!("Invalid port number: '{}'", trimmed))?;
            if p == 0 {
                return Err("Port 0 is not allowed".to_string());
            }
            Ok(p.to_string())
        }
    }

    /// Validates an IPv4/IPv6 address or CIDR subnet (`"192.168.1.0/24"`).
    pub fn validate_source_cidr(source: &str) -> Result<String, String> {
        let trimmed = source.trim();
        if trimmed.is_empty() {
            return Err("Source IP/CIDR cannot be empty".to_string());
        }
        if let Some((ip_s, prefix_s)) = trimmed.split_once('/') {
            let ip: IpAddr = ip_s
                .parse()
                .map_err(|_| format!("Invalid IP address in CIDR: '{}'", trimmed))?;
            let prefix: u8 = prefix_s
                .parse()
                .map_err(|_| format!("Invalid CIDR prefix: '{}'", trimmed))?;
            let max_prefix = if ip.is_ipv4() { 32 } else { 128 };
            if prefix > max_prefix {
                return Err(format!("CIDR prefix /{} exceeds max /{} for IP", prefix, max_prefix));
            }
            Ok(format!("{}/{}", ip, prefix))
        } else {
            let ip: IpAddr = trimmed
                .parse()
                .map_err(|_| format!("Invalid source IP address: '{}'", trimmed))?;
            Ok(ip.to_string())
        }
    }

    pub fn is_valid_action(action: &str) -> bool {
        matches!(action, "allow" | "deny" | "reject" | "limit")
    }

    pub fn is_valid_protocol(proto: &str) -> bool {
        matches!(proto, "tcp" | "udp" | "any")
    }

    pub fn is_valid_zone(zone: &str) -> bool {
        matches!(
            zone,
            "public" | "home" | "work" | "trusted" | "dmz" | "drop" | "block" | "internal" | "external"
        )
    }

    /// Reads current firewall status, policies, logging, and active rules.
    pub fn get_status() -> FirewallStatus {
        let backend = Self::detect_backend();
        match backend {
            FirewallBackend::Ufw => Self::get_ufw_status(),
            FirewallBackend::Firewalld => Self::get_firewalld_status(),
            FirewallBackend::Nftables => FirewallStatus {
                backend,
                backend_name: "nftables (CLI)".to_string(),
                enabled: HostBridge::run_command("nft", &["list", "ruleset"])
                    .map(|(c, out, _)| c == 0 && !out.trim().is_empty())
                    .unwrap_or(false),
                default_incoming: "custom".to_string(),
                default_outgoing: "allow".to_string(),
                logging_level: "custom".to_string(),
                active_zone: None,
                available_zones: Vec::new(),
                rules: Vec::new(),
            },
            FirewallBackend::None => FirewallStatus {
                backend,
                backend_name: "Not Installed (install ufw or firewalld)".to_string(),
                enabled: false,
                default_incoming: "unknown".to_string(),
                default_outgoing: "unknown".to_string(),
                logging_level: "off".to_string(),
                active_zone: None,
                available_zones: Vec::new(),
                rules: Vec::new(),
            },
        }
    }

    fn get_ufw_status() -> FirewallStatus {
        let mut enabled = false;
        let mut default_incoming = "deny".to_string();
        let mut default_outgoing = "allow".to_string();
        let mut logging_level = "low".to_string();
        let mut rules = Vec::new();

        // Try unprivileged first, then only parse if readable (ufw status needs root on most distros)
        if let Ok((0, out, _)) = HostBridge::run_command("ufw", &["status", "verbose"]) {
            Self::parse_ufw_status_output(
                &out,
                &mut enabled,
                &mut default_incoming,
                &mut default_outgoing,
                &mut logging_level,
                &mut rules,
            );
        } else if let Ok((0, out, _)) = HostBridge::run_command("systemctl", &["is-active", "ufw"]) {
            enabled = out.trim() == "active";
        }

        // Also check numbered rules if available
        if let Ok((0, num_out, _)) = HostBridge::run_command("ufw", &["status", "numbered"]) {
            let numbered = Self::parse_ufw_numbered(&num_out);
            if !numbered.is_empty() {
                rules = numbered;
            }
        }

        FirewallStatus {
            backend: FirewallBackend::Ufw,
            backend_name: "UFW (Uncomplicated Firewall)".to_string(),
            enabled,
            default_incoming,
            default_outgoing,
            logging_level,
            active_zone: None,
            available_zones: Vec::new(),
            rules,
        }
    }

    /// Queries UFW status with elevation when unprivileged `ufw status` is restricted.
    pub fn get_status_privileged() -> Result<FirewallStatus, String> {
        let backend = Self::detect_backend();
        if backend != FirewallBackend::Ufw {
            return Ok(Self::get_status());
        }

        let (code, out, err) = HostBridge::run_privileged(&["ufw", "status", "verbose"])?;
        if code != 0 {
            return Err(format!("ufw status failed: {}", err.trim()));
        }

        let mut enabled = false;
        let mut default_incoming = "deny".to_string();
        let mut default_outgoing = "allow".to_string();
        let mut logging_level = "low".to_string();
        let mut rules = Vec::new();

        Self::parse_ufw_status_output(
            &out,
            &mut enabled,
            &mut default_incoming,
            &mut default_outgoing,
            &mut logging_level,
            &mut rules,
        );

        if let Ok((0, num_out, _)) = HostBridge::run_privileged(&["ufw", "status", "numbered"]) {
            let numbered = Self::parse_ufw_numbered(&num_out);
            if !numbered.is_empty() {
                rules = numbered;
            }
        }

        Ok(FirewallStatus {
            backend: FirewallBackend::Ufw,
            backend_name: "UFW (Uncomplicated Firewall)".to_string(),
            enabled,
            default_incoming,
            default_outgoing,
            logging_level,
            active_zone: None,
            available_zones: Vec::new(),
            rules,
        })
    }

    pub fn parse_ufw_status_output(
        out: &str,
        enabled: &mut bool,
        default_incoming: &mut String,
        default_outgoing: &mut String,
        logging_level: &mut String,
        _rules: &mut Vec<FirewallRule>,
    ) {
        for line in out.lines() {
            let trimmed = line.trim();
            if let Some(st) = trimmed.strip_prefix("Status:") {
                *enabled = st.trim().eq_ignore_ascii_case("active");
            } else if let Some(log) = trimmed.strip_prefix("Logging:") {
                let l = log.trim().to_lowercase();
                if l.starts_with("on (") {
                    if let Some(inner) = l.strip_prefix("on (").and_then(|s| s.strip_suffix(')')) {
                        *logging_level = inner.to_string();
                    }
                } else if l.starts_with("off") {
                    *logging_level = "off".to_string();
                }
            } else if let Some(def) = trimmed.strip_prefix("Default:") {
                for part in def.split(',') {
                    let p = part.trim().to_lowercase();
                    if let Some(val) = p.strip_suffix("(incoming)") {
                        *default_incoming = val.trim().to_string();
                    } else if let Some(val) = p.strip_suffix("(outgoing)") {
                        *default_outgoing = val.trim().to_string();
                    }
                }
            }
        }
    }

    pub fn parse_ufw_numbered(out: &str) -> Vec<FirewallRule> {
        let mut rules = Vec::new();
        for line in out.lines() {
            let trimmed = line.trim();
            if !trimmed.starts_with('[') {
                continue;
            }
            if let Some((idx_part, rest)) = trimmed.split_once(']') {
                let id = idx_part.trim_start_matches('[').trim().to_string();
                if id.parse::<u32>().is_err() {
                    continue;
                }
                let body = rest.trim();
                let (main_part, comment) = if let Some((m, c)) = body.split_once('#') {
                    (m.trim(), c.trim().to_string())
                } else {
                    (body, String::new())
                };
                let tokens: Vec<&str> = main_part.split_whitespace().collect();
                if tokens.len() >= 3 {
                    let target = tokens[0].to_string();
                    let action = tokens[1].to_string();
                    let direction = tokens[2].to_string();
                    let source = if tokens.len() > 3 {
                        tokens[3..].join(" ")
                    } else {
                        "Anywhere".to_string()
                    };
                    rules.push(FirewallRule {
                        id,
                        action,
                        direction,
                        target,
                        source,
                        comment,
                    });
                }
            }
        }
        rules
    }

    fn get_firewalld_status() -> FirewallStatus {
        let enabled = HostBridge::run_command("firewall-cmd", &["--state"])
            .map(|(c, out, _)| c == 0 && out.trim() == "running")
            .unwrap_or(false);

        let active_zone = HostBridge::run_command("firewall-cmd", &["--get-default-zone"])
            .ok()
            .filter(|(c, _, _)| *c == 0)
            .map(|(_, out, _)| out.trim().to_string())
            .filter(|s| !s.is_empty());

        let available_zones = HostBridge::run_command("firewall-cmd", &["--get-zones"])
            .ok()
            .filter(|(c, _, _)| *c == 0)
            .map(|(_, out, _)| out.split_whitespace().map(|s| s.to_string()).collect())
            .unwrap_or_else(|| vec!["public".into(), "home".into(), "work".into(), "drop".into()]);

        let logging_level = HostBridge::run_command("firewall-cmd", &["--get-log-denied"])
            .ok()
            .filter(|(c, _, _)| *c == 0)
            .map(|(_, out, _)| out.trim().to_string())
            .unwrap_or_else(|| "off".to_string());

        let mut rules = Vec::new();
        if enabled {
            if let Ok((0, ports_out, _)) = HostBridge::run_command("firewall-cmd", &["--list-ports"]) {
                for p in ports_out.split_whitespace() {
                    rules.push(FirewallRule {
                        id: format!("port:{}", p),
                        action: "ALLOW".to_string(),
                        direction: "IN".to_string(),
                        target: p.to_string(),
                        source: "Anywhere".to_string(),
                        comment: "firewalld port".to_string(),
                    });
                }
            }
            if let Ok((0, svc_out, _)) = HostBridge::run_command("firewall-cmd", &["--list-services"]) {
                for s in svc_out.split_whitespace() {
                    rules.push(FirewallRule {
                        id: format!("svc:{}", s),
                        action: "ALLOW".to_string(),
                        direction: "IN".to_string(),
                        target: s.to_string(),
                        source: "Anywhere".to_string(),
                        comment: "firewalld service".to_string(),
                    });
                }
            }
            if let Ok((0, rich_out, _)) = HostBridge::run_command("firewall-cmd", &["--list-rich-rules"]) {
                for line in rich_out.lines() {
                    let rule = line.trim();
                    if rule.is_empty() {
                        continue;
                    }
                    let action = if rule.contains("accept") {
                        "ALLOW"
                    } else if rule.contains("reject") {
                        "REJECT"
                    } else {
                        "DROP"
                    };
                    rules.push(FirewallRule {
                        id: format!("rich:{}", rule),
                        action: action.to_string(),
                        direction: "IN".to_string(),
                        target: rule.to_string(),
                        source: "Rich Rule".to_string(),
                        comment: "firewalld rich rule".to_string(),
                    });
                }
            }
        }

        let default_incoming = match active_zone.as_deref() {
            Some("drop") => "drop".to_string(),
            Some("block") => "reject".to_string(),
            Some("trusted") => "allow".to_string(),
            _ => "deny (filtered)".to_string(),
        };

        FirewallStatus {
            backend: FirewallBackend::Firewalld,
            backend_name: "firewalld".to_string(),
            enabled,
            default_incoming,
            default_outgoing: "allow".to_string(),
            logging_level,
            active_zone,
            available_zones,
            rules,
        }
    }

    pub fn set_enabled(enable: bool) -> Result<String, String> {
        match Self::detect_backend() {
            FirewallBackend::Ufw => {
                let args = if enable {
                    vec!["ufw", "--force", "enable"]
                } else {
                    vec!["ufw", "disable"]
                };
                let (code, _, err) = HostBridge::run_privileged(&args)?;
                if code == 0 {
                    Ok(if enable { "UFW firewall enabled" } else { "UFW firewall disabled" }.to_string())
                } else {
                    Err(format!("UFW toggle failed: {}", err.trim()))
                }
            }
            FirewallBackend::Firewalld => {
                let args = if enable {
                    ["systemctl", "enable", "--now", "firewalld"]
                } else {
                    ["systemctl", "disable", "--now", "firewalld"]
                };
                let (code, _, err) = HostBridge::run_privileged(&args)?;
                if code == 0 {
                    Ok(if enable { "firewalld enabled" } else { "firewalld disabled" }.to_string())
                } else {
                    Err(format!("firewalld toggle failed: {}", err.trim()))
                }
            }
            _ => Err("No supported firewall backend (ufw or firewalld) found".to_string()),
        }
    }

    pub fn set_default_incoming(policy: &str) -> Result<String, String> {
        if !matches!(policy, "allow" | "deny" | "reject") {
            return Err(format!("Invalid incoming policy: '{}'", policy));
        }
        match Self::detect_backend() {
            FirewallBackend::Ufw => {
                let (code, _, err) = HostBridge::run_privileged(&["ufw", "default", policy, "incoming"])?;
                if code == 0 {
                    Ok(format!("Set default incoming policy to '{}'", policy))
                } else {
                    Err(format!("UFW default policy failed: {}", err.trim()))
                }
            }
            FirewallBackend::Firewalld => {
                let target_zone = match policy {
                    "allow" => "trusted",
                    "reject" => "block",
                    _ => "public",
                };
                Self::set_zone(target_zone)
            }
            _ => Err("No supported firewall backend found".to_string()),
        }
    }

    pub fn set_logging(level: &str) -> Result<String, String> {
        match Self::detect_backend() {
            FirewallBackend::Ufw => {
                if !matches!(level, "off" | "low" | "medium" | "high" | "full") {
                    return Err(format!("Invalid UFW logging level: '{}'", level));
                }
                let (code, _, err) = HostBridge::run_privileged(&["ufw", "logging", level])?;
                if code == 0 {
                    Ok(format!("Set UFW logging to '{}'", level))
                } else {
                    Err(format!("UFW logging failed: {}", err.trim()))
                }
            }
            FirewallBackend::Firewalld => {
                let mapped = match level {
                    "off" => "off",
                    "low" | "medium" => "unicast",
                    "high" | "full" | "all" => "all",
                    _ => return Err(format!("Invalid firewalld log-denied level: '{}'", level)),
                };
                let (code, _, err) = HostBridge::run_privileged(&["firewall-cmd", "--set-log-denied", mapped])?;
                if code == 0 {
                    Ok(format!("Set firewalld log-denied to '{}'", mapped))
                } else {
                    Err(format!("firewalld logging failed: {}", err.trim()))
                }
            }
            _ => Err("No supported firewall backend found".to_string()),
        }
    }

    pub fn set_zone(zone: &str) -> Result<String, String> {
        if !Self::is_valid_zone(zone) {
            return Err(format!("Unsupported firewalld zone: '{}'", zone));
        }
        if Self::detect_backend() != FirewallBackend::Firewalld {
            return Err("Zones are only supported with firewalld".to_string());
        }
        let (code, _, err) = HostBridge::run_privileged(&["firewall-cmd", "--set-default-zone", zone])?;
        if code == 0 {
            Ok(format!("Switched default firewalld zone to '{}'", zone))
        } else {
            Err(format!("Failed to set firewalld zone: {}", err.trim()))
        }
    }

    /// Adds a firewall rule with strict port/protocol/CIDR validation.
    pub fn add_rule(
        action: &str,
        port_spec: &str,
        protocol: &str,
        source_cidr: Option<&str>,
    ) -> Result<String, String> {
        if !Self::is_valid_action(action) {
            return Err(format!("Invalid firewall action: '{}'", action));
        }
        if !Self::is_valid_protocol(protocol) {
            return Err(format!("Invalid protocol: '{}'", protocol));
        }
        let valid_port = Self::validate_port_spec(port_spec)?;
        let valid_source = match source_cidr {
            Some(s) if !s.trim().is_empty() => Some(Self::validate_source_cidr(s)?),
            _ => None,
        };

        match Self::detect_backend() {
            FirewallBackend::Ufw => {
                let mut args: Vec<String> = vec!["ufw".into(), action.into()];
                if let Some(ref src) = valid_source {
                    args.push("from".into());
                    args.push(src.clone());
                    args.push("to".into());
                    args.push("any".into());
                    args.push("port".into());
                    args.push(valid_port.clone());
                    if protocol != "any" {
                        args.push("proto".into());
                        args.push(protocol.into());
                    }
                } else if protocol == "any" {
                    args.push(valid_port.clone());
                } else {
                    args.push(format!("{}/{}", valid_port, protocol));
                }

                let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
                let (code, _, err) = HostBridge::run_privileged(&refs)?;
                if code == 0 {
                    Ok(format!("Added UFW rule: {} {} ({})", action.to_uppercase(), valid_port, protocol))
                } else {
                    Err(format!("UFW add rule failed: {}", err.trim()))
                }
            }
            FirewallBackend::Firewalld => {
                // firewalld uses '-' instead of ':' for port ranges
                let fd_port = valid_port.replace(':', "-");
                let protos = if protocol == "any" {
                    vec!["tcp", "udp"]
                } else {
                    vec![protocol]
                };

                for p in protos {
                    let port_arg = format!("{}/{}", fd_port, p);
                    if action == "allow" && valid_source.is_none() {
                        let (code, _, err) = HostBridge::run_privileged(&[
                            "firewall-cmd",
                            "--permanent",
                            "--add-port",
                            &port_arg,
                        ])?;
                        if code != 0 {
                            return Err(format!("firewalld add-port failed: {}", err.trim()));
                        }
                    } else {
                        let family = match &valid_source {
                            Some(s) if s.contains(':') => "ipv6",
                            _ => "ipv4",
                        };
                        let fd_action = match action {
                            "allow" => "accept",
                            "reject" => "reject",
                            "limit" => "accept",
                            _ => "drop",
                        };
                        let mut rich = format!("rule family=\"{}\" ", family);
                        if let Some(ref src) = valid_source {
                            rich.push_str(&format!("source address=\"{}\" ", src));
                        }
                        rich.push_str(&format!("port port=\"{}\" protocol=\"{}\" ", fd_port, p));
                        if action == "limit" {
                            rich.push_str("limit value=\"6/m\" ");
                        }
                        rich.push_str(fd_action);
                        let (code, _, err) = HostBridge::run_privileged(&[
                            "firewall-cmd",
                            "--permanent",
                            "--add-rich-rule",
                            &rich,
                        ])?;
                        if code != 0 {
                            return Err(format!("firewalld rich-rule failed: {}", err.trim()));
                        }
                    }
                }
                let _ = HostBridge::run_privileged(&["firewall-cmd", "--reload"]);
                Ok(format!("Added firewalld rule for {} ({})", valid_port, protocol))
            }
            _ => Err("No supported firewall backend found".to_string()),
        }
    }

    pub fn delete_rule(rule_id: &str) -> Result<String, String> {
        match Self::detect_backend() {
            FirewallBackend::Ufw => {
                let num: u32 = rule_id
                    .trim()
                    .parse()
                    .map_err(|_| format!("Invalid UFW rule number: '{}'", rule_id))?;
                let num_s = num.to_string();
                let (code, _, err) = HostBridge::run_privileged(&["ufw", "--force", "delete", &num_s])?;
                if code == 0 {
                    Ok(format!("Deleted UFW rule #{}", num_s))
                } else {
                    Err(format!("Failed to delete UFW rule #{}: {}", num_s, err.trim()))
                }
            }
            FirewallBackend::Firewalld => {
                if let Some(port) = rule_id.strip_prefix("port:") {
                    let Some((port_part, proto)) = port.split_once('/') else {
                        return Err(format!("Invalid firewalld port specification: '{}'", port));
                    };
                    if proto != "tcp" && proto != "udp" {
                        return Err(format!("Invalid firewalld protocol: '{}'", proto));
                    }
                    let colon_port = port_part.replace('-', ":");
                    let validated_port = Self::validate_port_spec(&colon_port)?.replace(':', "-");
                    let clean_port = format!("{}/{}", validated_port, proto);
                    let (code, _, err) = HostBridge::run_privileged(&[
                        "firewall-cmd",
                        "--permanent",
                        "--remove-port",
                        &clean_port,
                    ])?;
                    if code == 0 {
                        let _ = HostBridge::run_privileged(&["firewall-cmd", "--reload"]);
                        return Ok(format!("Removed firewalld port {}", clean_port));
                    }
                    return Err(format!("Failed to remove port {}: {}", clean_port, err.trim()));
                }
                if let Some(svc) = rule_id.strip_prefix("svc:") {
                    if !svc.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                        return Err("Invalid firewalld service name".to_string());
                    }
                    let (code, _, err) = HostBridge::run_privileged(&[
                        "firewall-cmd",
                        "--permanent",
                        "--remove-service",
                        svc,
                    ])?;
                    if code == 0 {
                        let _ = HostBridge::run_privileged(&["firewall-cmd", "--reload"]);
                        return Ok(format!("Removed firewalld service {}", svc));
                    }
                    return Err(format!("Failed to remove service {}: {}", svc, err.trim()));
                }
                if let Some(rich) = rule_id.strip_prefix("rich:") {
                    let trimmed = rich.trim();
                    if trimmed.is_empty()
                        || trimmed.starts_with('-')
                        || trimmed.contains('\n')
                        || trimmed.contains('\r')
                        || trimmed.contains('\0')
                    {
                        return Err("Invalid firewalld rich rule".to_string());
                    }
                    let (code, _, err) = HostBridge::run_privileged(&[
                        "firewall-cmd",
                        "--permanent",
                        "--remove-rich-rule",
                        trimmed,
                    ])?;
                    if code == 0 {
                        let _ = HostBridge::run_privileged(&["firewall-cmd", "--reload"]);
                        return Ok("Removed firewalld rich rule".to_string());
                    }
                    return Err(format!("Failed to remove rich rule: {}", err.trim()));
                }
                Err("Unsupported firewalld rule identifier".to_string())
            }
            _ => Err("No supported firewall backend found".to_string()),
        }
    }

    /// Applies strict lockdown mode (drop unsolicited incoming traffic + enable logging).
    pub fn apply_lockdown_preset() -> Result<String, String> {
        Self::set_enabled(true)?;
        Self::set_default_incoming("deny")?;
        let _ = Self::set_logging("low");
        if Self::detect_backend() == FirewallBackend::Firewalld {
            Self::set_zone("drop")?;
        }
        Ok("Lockdown preset active: unsolicited incoming traffic blocked and logged".to_string())
    }

    /// Resets firewall rules to safe defaults.
    pub fn reset_firewall() -> Result<String, String> {
        match Self::detect_backend() {
            FirewallBackend::Ufw => {
                let (code, _, err) = HostBridge::run_privileged(&["ufw", "--force", "reset"])?;
                if code != 0 {
                    return Err(format!("UFW reset failed: {}", err.trim()));
                }
                let _ = HostBridge::run_privileged(&["ufw", "default", "deny", "incoming"]);
                let _ = HostBridge::run_privileged(&["ufw", "default", "allow", "outgoing"]);
                let _ = HostBridge::run_privileged(&["ufw", "--force", "enable"]);
                Ok("UFW reset to safe defaults (deny incoming, allow outgoing, enabled)".to_string())
            }
            FirewallBackend::Firewalld => {
                Self::set_zone("public")?;
                let _ = HostBridge::run_privileged(&["firewall-cmd", "--reload"]);
                Ok("firewalld reset to 'public' zone".to_string())
            }
            _ => Err("No supported firewall backend found".to_string()),
        }
    }
}
