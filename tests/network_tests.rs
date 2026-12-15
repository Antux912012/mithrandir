use mithrandir::NetworkOptimizer;

#[test]
fn test_dns_presets_cover_all_required_providers_and_variants() {
    let presets = NetworkOptimizer::dns_presets();
    let providers: Vec<&str> = presets.iter().map(|p| p.provider.as_str()).collect();

    assert!(providers.contains(&"Cloudflare"));
    assert!(providers.contains(&"AdGuard Public"));
    assert!(providers.contains(&"Cisco OpenDNS"));
    assert!(providers.contains(&"Google DNS"));
    assert!(providers.contains(&"DNS4EU"));

    // Verify multiple variants exist for multi-variant providers
    let cf_count = presets.iter().filter(|p| p.provider == "Cloudflare").count();
    let ag_count = presets.iter().filter(|p| p.provider == "AdGuard Public").count();
    let od_count = presets.iter().filter(|p| p.provider == "Cisco OpenDNS").count();
    let eu_count = presets.iter().filter(|p| p.provider == "DNS4EU").count();

    assert!(cf_count >= 3);
    assert!(ag_count >= 3);
    assert!(od_count >= 2);
    assert!(eu_count >= 4);

    // Every preset must have valid primary & secondary IPs and non-empty explanation
    for p in &presets {
        assert!(NetworkOptimizer::validate_ip(&p.primary).is_ok(), "Invalid primary IP for {}", p.id);
        assert!(NetworkOptimizer::validate_ip(&p.secondary).is_ok(), "Invalid secondary IP for {}", p.id);
        assert!(!p.description.trim().is_empty(), "Missing explanation for {}", p.id);
    }
}

#[test]
fn test_custom_dns_ip_validation() {
    assert!(NetworkOptimizer::validate_ip("1.1.1.1").is_ok());
    assert!(NetworkOptimizer::validate_ip(" 8.8.8.8 ").is_ok());
    assert!(NetworkOptimizer::validate_ip("2606:4700:4700::1111").is_ok());

    assert!(NetworkOptimizer::validate_ip("").is_err());
    assert!(NetworkOptimizer::validate_ip("999.999.999.999").is_err());
    assert!(NetworkOptimizer::validate_ip("1.1.1.1; rm -rf /").is_err());
    assert!(NetworkOptimizer::validate_ip("-flag").is_err());
}

#[test]
fn test_network_sysctl_validation_and_optimizations_list() {
    assert!(NetworkOptimizer::is_valid_sysctl_kv("net.ipv4.tcp_congestion_control", "bbr"));
    assert!(NetworkOptimizer::is_valid_sysctl_kv("net.core.rmem_max", "16777216"));

    assert!(!NetworkOptimizer::is_valid_sysctl_kv("kernel.sched_bore", "1"));
    assert!(!NetworkOptimizer::is_valid_sysctl_kv("net.ipv4.tcp_fastopen", "3; id"));
    assert!(!NetworkOptimizer::is_valid_sysctl_kv("", "1"));

    let opts = NetworkOptimizer::list_optimizations();
    assert!(opts.len() >= 6);
    assert!(opts.iter().any(|o| o.id == "tcp_bbr"));
}
