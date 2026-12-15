use mithrandir::FirewallManager;

#[test]
fn test_firewall_port_and_range_validation() {
    assert_eq!(FirewallManager::validate_port_spec("22").unwrap(), "22");
    assert_eq!(FirewallManager::validate_port_spec(" 443 ").unwrap(), "443");
    assert_eq!(FirewallManager::validate_port_spec("1714:1764").unwrap(), "1714:1764");

    assert!(FirewallManager::validate_port_spec("").is_err());
    assert!(FirewallManager::validate_port_spec("0").is_err());
    assert!(FirewallManager::validate_port_spec("8080:8000").is_err());
    assert!(FirewallManager::validate_port_spec("22; rm -rf /").is_err());
    assert!(FirewallManager::validate_port_spec("99999").is_err());
}

#[test]
fn test_firewall_source_cidr_validation() {
    assert_eq!(FirewallManager::validate_source_cidr("192.168.1.0/24").unwrap(), "192.168.1.0/24");
    assert_eq!(FirewallManager::validate_source_cidr("10.0.0.5").unwrap(), "10.0.0.5");
    assert_eq!(FirewallManager::validate_source_cidr("fe80::/64").unwrap(), "fe80::/64");

    assert!(FirewallManager::validate_source_cidr("").is_err());
    assert!(FirewallManager::validate_source_cidr("192.168.1.0/33").is_err());
    assert!(FirewallManager::validate_source_cidr("fe80::/129").is_err());
    assert!(FirewallManager::validate_source_cidr("not-an-ip").is_err());
}

#[test]
fn test_firewall_action_protocol_zone_allowlists() {
    assert!(FirewallManager::is_valid_action("allow"));
    assert!(FirewallManager::is_valid_action("deny"));
    assert!(FirewallManager::is_valid_action("reject"));
    assert!(FirewallManager::is_valid_action("limit"));
    assert!(!FirewallManager::is_valid_action("drop; id"));

    assert!(FirewallManager::is_valid_protocol("tcp"));
    assert!(FirewallManager::is_valid_protocol("udp"));
    assert!(FirewallManager::is_valid_protocol("any"));
    assert!(!FirewallManager::is_valid_protocol("icmp; id"));

    assert!(FirewallManager::is_valid_zone("public"));
    assert!(FirewallManager::is_valid_zone("drop"));
    assert!(!FirewallManager::is_valid_zone("custom; id"));
}

#[test]
fn test_ufw_status_and_numbered_rules_parsing() {
    let verbose = "\
Status: active
Logging: on (medium)
Default: deny (incoming), allow (outgoing), disabled (routed)
";
    let mut enabled = false;
    let mut inc = String::new();
    let mut out = String::new();
    let mut log = String::new();
    let mut rules = Vec::new();
    FirewallManager::parse_ufw_status_output(verbose, &mut enabled, &mut inc, &mut out, &mut log, &mut rules);
    assert!(enabled);
    assert_eq!(inc, "deny");
    assert_eq!(out, "allow");
    assert_eq!(log, "medium");

    let numbered = "\
Status: active

     To                         Action      From
     --                         ------      ----
[ 1] 22/tcp                     LIMIT IN    Anywhere                   # SSH rate limit
[ 2] 1714:1764/udp              ALLOW IN    192.168.1.0/24
";
    let parsed = FirewallManager::parse_ufw_numbered(numbered);
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].id, "1");
    assert_eq!(parsed[0].target, "22/tcp");
    assert_eq!(parsed[0].action, "LIMIT");
    assert_eq!(parsed[0].comment, "SSH rate limit");
    assert_eq!(parsed[1].id, "2");
    assert_eq!(parsed[1].source, "192.168.1.0/24");
}
