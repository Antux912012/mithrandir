use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Image, ListBox, Orientation, ScrolledWindow, StringList};
use libadwaita as adw;
use adw::prelude::*;
use adw::{
    ActionRow, AlertDialog, ComboRow, EntryRow, ExpanderRow, PreferencesGroup, PreferencesPage,
    ResponseAppearance, SwitchRow, Toast, ToastOverlay,
};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::backend::firewall::{FirewallBackend, FirewallManager, FirewallStatus};
use crate::backend::network::{DnsVariant, NetworkOptimization, NetworkOptimizer, NetworkStatus};

pub struct NetworkPage;

impl NetworkPage {
    pub fn build(toast_overlay: Option<ToastOverlay>) -> ScrolledWindow {
        let scroller = ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .kinetic_scrolling(true)
            .build();

        let page = PreferencesPage::new();
        let toast_rc = Rc::new(toast_overlay);

        // =========================================================
        // 1. Live Network & Active DNS Status
        // =========================================================
        let status_group = PreferencesGroup::builder()
            .title("Network &amp; Active DNS Status")
            .description("Live connection, DNS resolver backend, and active nameservers")
            .build();

        let status_row = ActionRow::builder()
            .title("Detecting network configuration...")
            .subtitle("Checking active interface, DNS servers, and internet reachability")
            .use_markup(false)
            .build();
        status_row.add_prefix(&Image::from_icon_name("preferences-system-network-symbolic"));

        let status_actions = GtkBox::builder()
            .orientation(Orientation::Horizontal)
            .spacing(8)
            .valign(Align::Center)
            .build();

        let reset_dns_btn = Button::builder()
            .label("Reset to DHCP")
            .tooltip_text("Restore automatic ISP/router DNS via NetworkManager")
            .valign(Align::Center)
            .build();

        let refresh_status_btn = Button::builder()
            .icon_name("view-refresh-symbolic")
            .tooltip_text("Refresh network status")
            .valign(Align::Center)
            .build();

        status_actions.append(&reset_dns_btn);
        status_actions.append(&refresh_status_btn);
        status_row.add_suffix(&status_actions);
        status_group.add(&status_row);
        page.add(&status_group);

        let refresh_status = {
            let status_row_c = status_row.clone();
            Rc::new(move || {
                let sr = status_row_c.clone();
                let (tx, rx) = async_channel::bounded::<NetworkStatus>(1);
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(NetworkOptimizer::get_status());
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(st) = rx.recv().await {
                        let conn_label = match (&st.active_connection, &st.active_interface) {
                            (Some(c), Some(i)) => format!("{} ({})", c, i),
                            (None, Some(i)) => format!("Interface {}", i),
                            _ => "No active network interface".to_string(),
                        };
                        let dns_label = if st.current_dns.is_empty() {
                            "None detected".to_string()
                        } else {
                            st.current_dns.join(", ")
                        };
                        let reach_label = if st.internet_reachable {
                            "Online"
                        } else if st.gateway_reachable {
                            "Gateway only (DNS unreachable)"
                        } else {
                            "Offline"
                        };
                        sr.set_title(&format!("{} — {}", conn_label, reach_label));
                        sr.set_subtitle(&format!(
                            "Active DNS: {}  |  Backend: {}",
                            dns_label, st.backend
                        ));
                    }
                });
            })
        };

        refresh_status();

        {
            let refresh_c = refresh_status.clone();
            refresh_status_btn.connect_clicked(move |_| {
                refresh_c();
            });
        }

        {
            let toast_c = toast_rc.clone();
            let refresh_c = refresh_status.clone();
            reset_dns_btn.connect_clicked(move |btn| {
                btn.set_sensitive(false);
                let btn_c = btn.clone();
                let toast_inner = toast_c.clone();
                let refresh_inner = refresh_c.clone();
                let (tx, rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(NetworkOptimizer::reset_dns_auto());
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        btn_c.set_sensitive(true);
                        match res {
                            Ok(msg) => {
                                refresh_inner();
                                if let Some(ref o) = *toast_inner {
                                    o.add_toast(Toast::new(&msg));
                                }
                            }
                            Err(e) => {
                                if let Some(ref o) = *toast_inner {
                                    o.add_toast(Toast::new(&e));
                                }
                            }
                        }
                    }
                });
            });
        }

        // =========================================================
        // 2. Network & DNS Latency Tester (Recommender)
        // =========================================================
        let tester_group = PreferencesGroup::builder()
            .title("Network &amp; DNS Benchmark Tester")
            .description("Probes gateway connectivity and measures real DNS query latency to recommend the fastest provider")
            .build();

        let tester_row = ActionRow::builder()
            .title("Benchmark DNS Providers")
            .subtitle("Tests Cloudflare, AdGuard, Cisco OpenDNS, Google DNS, and DNS4EU concurrently")
            .use_markup(false)
            .build();
        tester_row.add_prefix(&Image::from_icon_name("speedometer-symbolic"));

        let run_test_btn = Button::builder()
            .label("Run Network Test")
            .css_classes(vec!["suggested-action"])
            .valign(Align::Center)
            .build();
        tester_row.add_suffix(&run_test_btn);
        tester_group.add(&tester_row);

        let test_results_box = ListBox::builder()
            .selection_mode(gtk4::SelectionMode::None)
            .css_classes(vec!["boxed-list"])
            .margin_top(6)
            .visible(false)
            .build();
        tester_group.add(&test_results_box);
        page.add(&tester_group);

        {
            let results_box_c = test_results_box.clone();
            let tester_row_c = tester_row.clone();
            let toast_c = toast_rc.clone();
            let refresh_c = refresh_status.clone();

            run_test_btn.connect_clicked(move |btn| {
                btn.set_sensitive(false);
                btn.set_label("Testing...");
                tester_row_c.set_subtitle("Running concurrent UDP DNS latency probes (3 probes per server)...");

                while let Some(child) = results_box_c.first_child() {
                    results_box_c.remove(&child);
                }
                results_box_c.set_visible(false);

                let btn_c = btn.clone();
                let rb = results_box_c.clone();
                let tr = tester_row_c.clone();
                let toast_inner = toast_c.clone();
                let refresh_inner = refresh_c.clone();

                let (tx, rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(NetworkOptimizer::run_network_and_dns_test());
                });

                glib::MainContext::default().spawn_local(async move {
                    if let Ok(report) = rx.recv().await {
                        btn_c.set_sensitive(true);
                        btn_c.set_label("Run Network Test");
                        tr.set_subtitle(&report.summary);

                        let presets = NetworkOptimizer::dns_presets();
                        rb.set_visible(!report.results.is_empty());

                        for r in report.results.iter().take(6) {
                            let row = ActionRow::builder()
                                .title(format!("{} — {}", r.provider, r.variant_name))
                                .subtitle(format!("{}  |  {}", r.primary_ip, r.reason))
                                .use_markup(false)
                                .build();

                            if r.recommended {
                                row.add_prefix(&Image::from_icon_name("starred-symbolic"));
                            } else if r.success_count > 0 {
                                row.add_prefix(&Image::from_icon_name("emblem-ok-symbolic"));
                            } else {
                                row.add_prefix(&Image::from_icon_name("dialog-warning-symbolic"));
                            }

                            if let Some(preset) = presets.iter().find(|p| p.id == r.variant_id) {
                                let apply_rec_btn = Button::builder()
                                    .label(if r.recommended { "Apply Recommended" } else { "Apply" })
                                    .valign(Align::Center)
                                    .build();
                                if r.recommended {
                                    apply_rec_btn.add_css_class("suggested-action");
                                }

                                let p_ip = preset.primary.clone();
                                let s_ip = preset.secondary.clone();
                                let t_apply = toast_inner.clone();
                                let ref_apply = refresh_inner.clone();

                                apply_rec_btn.connect_clicked(move |ab| {
                                    ab.set_sensitive(false);
                                    let ab_c = ab.clone();
                                    let p_c = p_ip.clone();
                                    let s_c = s_ip.clone();
                                    let t_c = t_apply.clone();
                                    let ref_c = ref_apply.clone();
                                    let (atx, arx) = async_channel::bounded(1);
                                    std::thread::spawn(move || {
                                        let _ = atx.send_blocking(NetworkOptimizer::apply_dns(&p_c, Some(&s_c)));
                                    });
                                    glib::MainContext::default().spawn_local(async move {
                                        if let Ok(res) = arx.recv().await {
                                            ab_c.set_sensitive(true);
                                            match res {
                                                Ok(msg) => {
                                                    ref_c();
                                                    if let Some(ref o) = *t_c {
                                                        o.add_toast(Toast::new(&msg));
                                                    }
                                                }
                                                Err(e) => {
                                                    if let Some(ref o) = *t_c {
                                                        o.add_toast(Toast::new(&format!("DNS error: {}", e)));
                                                    }
                                                }
                                            }
                                        }
                                    });
                                });
                                row.add_suffix(&apply_rec_btn);
                            }

                            rb.append(&row);
                        }
                    }
                });
            });
        }

        // =========================================================
        // 3. One-Click DNS Providers & Variants
        // =========================================================
        let dns_group = PreferencesGroup::builder()
            .title("One-Click DNS Providers &amp; Variants")
            .description("Select a privacy, security, ad-blocking, or family-safe DNS resolver in one click")
            .build();

        // Preserve provider display order
        let provider_order = [
            ("Cloudflare", "Ultra-fast global anycast DNS with Standard, Malware, and Family variants"),
            ("AdGuard Public", "Network-wide ad & tracker blocking, Non-filtering, and Family Protection"),
            ("Cisco OpenDNS", "Enterprise-grade reliability with phishing defense and FamilyShield"),
            ("Google DNS", "Global anycast public DNS with full DNSSEC support"),
            ("DNS4EU", "European Union GDPR-compliant public DNS with Protective, Ad-Block, Child, and Unfiltered modes"),
        ];

        let mut grouped: BTreeMap<String, Vec<DnsVariant>> = BTreeMap::new();
        for variant in NetworkOptimizer::dns_presets() {
            grouped.entry(variant.provider.clone()).or_default().push(variant);
        }

        for (provider_name, provider_desc) in provider_order {
            if let Some(variants) = grouped.get(provider_name) {
                let expander = ExpanderRow::builder()
                    .title(glib::markup_escape_text(provider_name).as_str())
                    .subtitle(glib::markup_escape_text(provider_desc).as_str())
                    .expanded(provider_name == "Cloudflare" || provider_name == "DNS4EU")
                    .build();
                expander.add_prefix(&Image::from_icon_name("network-server-symbolic"));

                for v in variants {
                    let tags_str = v.tags.join(" • ");
                    let v_row = ActionRow::builder()
                        .title(format!("{}  [{}]", v.variant_name, tags_str))
                        .subtitle(format!(
                            "{}\nPrimary: {}  |  Secondary: {}",
                            v.description, v.primary, v.secondary
                        ))
                        .use_markup(false)
                        .build();

                    let apply_btn = Button::builder()
                        .label("Apply")
                        .css_classes(vec!["pill"])
                        .valign(Align::Center)
                        .build();

                    let p_ip = v.primary.clone();
                    let s_ip = v.secondary.clone();
                    let label_name = format!("{} ({})", v.provider, v.variant_name);
                    let toast_c = toast_rc.clone();
                    let refresh_c = refresh_status.clone();

                    apply_btn.connect_clicked(move |btn| {
                        btn.set_sensitive(false);
                        btn.set_label("Applying...");
                        let btn_c = btn.clone();
                        let p_c = p_ip.clone();
                        let s_c = s_ip.clone();
                        let ln = label_name.clone();
                        let toast_inner = toast_c.clone();
                        let refresh_inner = refresh_c.clone();

                        let (tx, rx) = async_channel::bounded(1);
                        std::thread::spawn(move || {
                            let _ = tx.send_blocking(NetworkOptimizer::apply_dns(&p_c, Some(&s_c)));
                        });

                        glib::MainContext::default().spawn_local(async move {
                            if let Ok(res) = rx.recv().await {
                                btn_c.set_sensitive(true);
                                btn_c.set_label("Apply");
                                match res {
                                    Ok(_) => {
                                        refresh_inner();
                                        if let Some(ref o) = *toast_inner {
                                            o.add_toast(Toast::new(&format!("Switched DNS to {}", ln)));
                                        }
                                    }
                                    Err(e) => {
                                        if let Some(ref o) = *toast_inner {
                                            o.add_toast(Toast::new(&format!("Failed to apply DNS: {}", e)));
                                        }
                                    }
                                }
                            }
                        });
                    });

                    v_row.add_suffix(&apply_btn);
                    expander.add_row(&v_row);
                }

                dns_group.add(&expander);
            }
        }
        page.add(&dns_group);

        // =========================================================
        // 4. Custom DNS Configuration
        // =========================================================
        let custom_group = PreferencesGroup::builder()
            .title("Custom DNS Server")
            .description("Enter any valid IPv4 or IPv6 DNS server addresses and apply in one click")
            .build();

        let primary_entry = EntryRow::builder()
            .title("Primary DNS IP")
            .build();
        let secondary_entry = EntryRow::builder()
            .title("Secondary DNS IP (Optional)")
            .build();

        let custom_apply_row = ActionRow::builder()
            .title("Apply Custom DNS")
            .subtitle("Validates IP addresses and updates your active connection")
            .build();
        let custom_apply_btn = Button::builder()
            .label("Apply Custom DNS")
            .css_classes(vec!["suggested-action"])
            .valign(Align::Center)
            .build();
        custom_apply_row.add_suffix(&custom_apply_btn);

        custom_group.add(&primary_entry);
        custom_group.add(&secondary_entry);
        custom_group.add(&custom_apply_row);
        page.add(&custom_group);

        {
            let p_entry = primary_entry.clone();
            let s_entry = secondary_entry.clone();
            let toast_c = toast_rc.clone();
            let refresh_c = refresh_status.clone();

            custom_apply_btn.connect_clicked(move |btn| {
                let p_text = p_entry.text().to_string();
                let s_text = s_entry.text().to_string();
                if let Err(e) = NetworkOptimizer::validate_ip(&p_text) {
                    if let Some(ref o) = *toast_c {
                        o.add_toast(Toast::new(&e));
                    }
                    return;
                }
                if !s_text.trim().is_empty() {
                    if let Err(e) = NetworkOptimizer::validate_ip(&s_text) {
                        if let Some(ref o) = *toast_c {
                            o.add_toast(Toast::new(&e));
                        }
                        return;
                    }
                }

                btn.set_sensitive(false);
                let btn_c = btn.clone();
                let toast_inner = toast_c.clone();
                let refresh_inner = refresh_c.clone();

                let (tx, rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let sec = if s_text.trim().is_empty() { None } else { Some(s_text.as_str()) };
                    let _ = tx.send_blocking(NetworkOptimizer::apply_dns(&p_text, sec));
                });

                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        btn_c.set_sensitive(true);
                        match res {
                            Ok(msg) => {
                                refresh_inner();
                                if let Some(ref o) = *toast_inner {
                                    o.add_toast(Toast::new(&msg));
                                }
                            }
                            Err(e) => {
                                if let Some(ref o) = *toast_inner {
                                    o.add_toast(Toast::new(&format!("Custom DNS error: {}", e)));
                                }
                            }
                        }
                    }
                });
            });
        }

        // =========================================================
        // 5. Kernel Network Stack Optimizations
        // =========================================================
        let opt_group = PreferencesGroup::builder()
            .title("Network Stack Optimizations")
            .description("Tune Linux TCP/IP sysctl parameters (BBR, Fair Queue, Fast Open, MTU probing, socket buffers)")
            .build();

        let opt_all_row = ActionRow::builder()
            .title("Optimize All Network Settings")
            .subtitle("Applies TCP BBR, Fair Queue, Fast Open, MTU probing & 16 MB buffers and persists across reboots")
            .use_markup(false)
            .build();
        let opt_all_btn = Button::builder()
            .label("Optimize Network")
            .css_classes(vec!["suggested-action"])
            .valign(Align::Center)
            .sensitive(false)
            .build();
        opt_all_row.add_suffix(&opt_all_btn);
        opt_group.add(&opt_all_row);
        page.add(&opt_group);

        let switches: Rc<RefCell<Vec<(String, SwitchRow, Rc<Cell<bool>>)>>> =
            Rc::new(RefCell::new(Vec::new()));

        let (tx_opt, rx_opt) = async_channel::bounded::<Vec<NetworkOptimization>>(1);
        std::thread::spawn(move || {
            let _ = tx_opt.send_blocking(NetworkOptimizer::list_optimizations());
        });

        {
            let opt_group_c = opt_group.clone();
            let opt_all_btn_c = opt_all_btn.clone();
            let switches_c = switches.clone();
            let toast_c = toast_rc.clone();

            glib::MainContext::default().spawn_local(async move {
                if let Ok(items) = rx_opt.recv().await {
                    for item in items {
                        let sub = format!(
                            "{} ({} = {}, current: {})",
                            item.subtitle, item.sysctl_key, item.target_value, item.current_value
                        );
                        let sw = SwitchRow::builder()
                            .title(glib::markup_escape_text(&item.title).as_str())
                            .subtitle(glib::markup_escape_text(&sub).as_str())
                            .active(item.is_applied)
                            .sensitive(item.available)
                            .build();

                        let guard = Rc::new(Cell::new(false));
                        let guard_c = guard.clone();
                        let opt_id = item.id.clone();
                        let toast_inner = toast_c.clone();

                        sw.connect_active_notify(move |row| {
                            if guard_c.get() {
                                return;
                            }
                            let enable = row.is_active();
                            row.set_sensitive(false);
                            let row_c = row.clone();
                            let guard_err = guard_c.clone();
                            let id_c = opt_id.clone();
                            let t_c = toast_inner.clone();

                            let (tx, rx) = async_channel::bounded(1);
                            std::thread::spawn(move || {
                                let _ = tx.send_blocking(NetworkOptimizer::apply_optimization(&id_c, enable));
                            });
                            glib::MainContext::default().spawn_local(async move {
                                if let Ok(res) = rx.recv().await {
                                    row_c.set_sensitive(true);
                                    match res {
                                        Ok(msg) => {
                                            if let Some(ref o) = *t_c {
                                                o.add_toast(Toast::new(&msg));
                                            }
                                        }
                                        Err(e) => {
                                            guard_err.set(true);
                                            row_c.set_active(!enable);
                                            guard_err.set(false);
                                            if let Some(ref o) = *t_c {
                                                o.add_toast(Toast::new(&e));
                                            }
                                        }
                                    }
                                }
                            });
                        });

                        opt_group_c.add(&sw);
                        switches_c.borrow_mut().push((item.id, sw, guard));
                    }

                    opt_all_btn_c.set_sensitive(true);
                }
            });
        }

        {
            let switches_c = switches.clone();
            let toast_c = toast_rc.clone();
            opt_all_btn.connect_clicked(move |btn| {
                btn.set_sensitive(false);
                btn.set_label("Optimizing...");
                let btn_c = btn.clone();
                let sw_c = switches_c.clone();
                let t_c = toast_c.clone();

                let (tx, rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(NetworkOptimizer::apply_all_optimizations());
                });

                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        btn_c.set_sensitive(true);
                        btn_c.set_label("Optimize Network");
                        match res {
                            Ok(msg) => {
                                for (_, sw, guard) in sw_c.borrow().iter() {
                                    if sw.is_sensitive() {
                                        guard.set(true);
                                        sw.set_active(true);
                                        guard.set(false);
                                    }
                                }
                                if let Some(ref o) = *t_c {
                                    o.add_toast(Toast::new(&msg));
                                }
                            }
                            Err(e) => {
                                if let Some(ref o) = *t_c {
                                    o.add_toast(Toast::new(&e));
                                }
                            }
                        }
                    }
                });
            });
        }

        // =========================================================
        // 6. Advanced Firewall Management
        // =========================================================
        let fw_group = PreferencesGroup::builder()
            .title("Firewall Management &amp; Advanced Rules")
            .description("Configure UFW / firewalld policies, logging, rate-limiting, zones, and custom port/CIDR rules")
            .build();

        let fw_switch = SwitchRow::builder()
            .title("System Firewall Protection")
            .subtitle("Detecting firewall backend...")
            .build();
        fw_switch.add_prefix(&Image::from_icon_name("security-high-symbolic"));
        fw_group.add(&fw_switch);

        let fw_actions_row = ActionRow::builder()
            .title("Security Profiles &amp; Rule Inspection")
            .subtitle("Apply strict lockdown, inspect live rules, or reset to defaults")
            .build();

        let fw_actions_box = GtkBox::builder()
            .orientation(Orientation::Horizontal)
            .spacing(8)
            .valign(Align::Center)
            .build();

        let fw_inspect_btn = Button::builder()
            .label("Inspect Rules")
            .tooltip_text("Refresh firewall status and rules (prompts for elevation on UFW)")
            .build();
        let fw_lockdown_btn = Button::builder()
            .label("Lockdown")
            .css_classes(vec!["suggested-action"])
            .tooltip_text("Enable firewall, deny all unsolicited incoming traffic, and enable logging")
            .build();
        let fw_reset_btn = Button::builder()
            .label("Reset")
            .css_classes(vec!["destructive-action"])
            .tooltip_text("Reset firewall rules to safe defaults")
            .build();

        fw_actions_box.append(&fw_inspect_btn);
        fw_actions_box.append(&fw_lockdown_btn);
        fw_actions_box.append(&fw_reset_btn);
        fw_actions_row.add_suffix(&fw_actions_box);
        fw_group.add(&fw_actions_row);

        // Policy, Logging & Zone ComboRows
        let incoming_model = StringList::new(&["Deny (Recommended)", "Reject", "Allow"]);
        let incoming_row = ComboRow::builder()
            .title("Default Incoming Policy")
            .subtitle("Action for unsolicited incoming connections")
            .model(&incoming_model)
            .selected(0)
            .build();
        fw_group.add(&incoming_row);

        let logging_model = StringList::new(&["Off", "Low (Recommended)", "Medium", "High", "Full"]);
        let logging_row = ComboRow::builder()
            .title("Firewall Logging Level")
            .subtitle("Controls kernel packet drop logging verbosity")
            .model(&logging_model)
            .selected(1)
            .build();
        fw_group.add(&logging_row);

        let zone_names = ["public", "home", "work", "trusted", "dmz", "drop", "block"];
        let zone_model = StringList::new(&zone_names);
        let zone_row = ComboRow::builder()
            .title("Firewalld Active Zone")
            .subtitle("Zone profile when using firewalld")
            .model(&zone_model)
            .visible(false)
            .build();
        fw_group.add(&zone_row);

        // Quick Service Rules Expander
        let quick_rules_exp = ExpanderRow::builder()
            .title("Quick Service &amp; Desktop Rules")
            .subtitle("One-click rules for SSH rate-limiting, web servers, KDE Connect, LocalSend, and mDNS")
            .build();
        quick_rules_exp.add_prefix(&Image::from_icon_name("system-run-symbolic"));

        let quick_presets: [(&str, &str, &str, &str, &str); 5] = [
            ("SSH (Rate-Limited)", "Protects port 22/tcp against brute-force login attempts", "limit", "22", "tcp"),
            ("HTTP + HTTPS", "Allows incoming web traffic on port 80 and 443 (port 80/tcp)", "allow", "80", "tcp"),
            ("HTTPS (443/tcp)", "Allows encrypted incoming web traffic on port 443/tcp", "allow", "443", "tcp"),
            ("KDE Connect (1714:1764)", "Allows KDE Connect / GSConnect discovery and transfer", "allow", "1714:1764", "any"),
            ("LocalSend (53317)", "Allows LocalSend local network file sharing", "allow", "53317", "any"),
        ];

        // Custom Rule Builder Expander
        let custom_rule_exp = ExpanderRow::builder()
            .title("Custom Port / CIDR Rule Builder")
            .subtitle("Create allow, deny, reject, or rate-limit rules for specific ports, ranges, and subnets")
            .build();
        custom_rule_exp.add_prefix(&Image::from_icon_name("list-add-symbolic"));

        let rule_action_model = StringList::new(&["Allow", "Deny", "Reject", "Limit (Rate-Limit)"]);
        let rule_action_combo = ComboRow::builder()
            .title("Rule Action")
            .model(&rule_action_model)
            .selected(0)
            .build();
        let rule_port_entry = EntryRow::builder()
            .title("Port or Range (e.g. 22 or 8000:8080)")
            .build();
        let rule_proto_model = StringList::new(&["TCP", "UDP", "TCP + UDP"]);
        let rule_proto_combo = ComboRow::builder()
            .title("Protocol")
            .model(&rule_proto_model)
            .selected(0)
            .build();
        let rule_source_entry = EntryRow::builder()
            .title("Source IP / CIDR (Optional, e.g. 192.168.1.0/24)")
            .build();
        let add_rule_row = ActionRow::builder()
            .title("Add Firewall Rule")
            .subtitle("Validates port range and CIDR before applying")
            .build();
        let add_rule_btn = Button::builder()
            .label("Add Rule")
            .css_classes(vec!["suggested-action"])
            .valign(Align::Center)
            .build();
        add_rule_row.add_suffix(&add_rule_btn);

        custom_rule_exp.add_row(&rule_action_combo);
        custom_rule_exp.add_row(&rule_port_entry);
        custom_rule_exp.add_row(&rule_proto_combo);
        custom_rule_exp.add_row(&rule_source_entry);
        custom_rule_exp.add_row(&add_rule_row);

        fw_group.add(&quick_rules_exp);
        fw_group.add(&custom_rule_exp);

        let fw_rules_list = ListBox::builder()
            .selection_mode(gtk4::SelectionMode::None)
            .css_classes(vec!["boxed-list"])
            .margin_top(6)
            .visible(false)
            .build();
        fw_group.add(&fw_rules_list);
        page.add(&fw_group);

        let fw_guard = Rc::new(Cell::new(false));
        let apply_fw_status_to_ui: Rc<dyn Fn(FirewallStatus)> = {
            let fw_sw = fw_switch.clone();
            let fw_g = fw_guard.clone();
            let inc_r = incoming_row.clone();
            let log_r = logging_row.clone();
            let z_r = zone_row.clone();
            let rules_lb = fw_rules_list.clone();
            let toast_c = toast_rc.clone();

            let populate_fn: Rc<RefCell<Option<Rc<dyn Fn(FirewallStatus)>>>> = Rc::new(RefCell::new(None));
            let populate_self = populate_fn.clone();

            let cb = Rc::new(move |st: FirewallStatus| {
                fw_g.set(true);
                fw_sw.set_active(st.enabled);
                let supported = st.backend != FirewallBackend::None && st.backend != FirewallBackend::Nftables;
                fw_sw.set_sensitive(supported);
                inc_r.set_sensitive(supported);
                log_r.set_sensitive(supported);

                let zone_info = st
                    .active_zone
                    .as_deref()
                    .map(|z| format!("  |  Zone: {}", z))
                    .unwrap_or_default();
                let sub = format!(
                    "{}  |  Incoming: {}  |  Outgoing: {}  |  Logging: {}{}",
                    st.backend_name, st.default_incoming, st.default_outgoing, st.logging_level, zone_info
                );
                fw_sw.set_subtitle(glib::markup_escape_text(&sub).as_str());

                let inc_idx = match st.default_incoming.as_str() {
                    "reject" => 1,
                    "allow" => 2,
                    _ => 0,
                };
                inc_r.set_selected(inc_idx);

                let log_idx = match st.logging_level.as_str() {
                    "off" => 0,
                    "medium" => 2,
                    "high" => 3,
                    "full" | "all" => 4,
                    _ => 1,
                };
                log_r.set_selected(log_idx);

                if st.backend == FirewallBackend::Firewalld {
                    z_r.set_visible(true);
                    if let Some(ref az) = st.active_zone {
                        if let Some(pos) = zone_names.iter().position(|z| *z == az.as_str()) {
                            z_r.set_selected(pos as u32);
                        }
                    }
                } else {
                    z_r.set_visible(false);
                }
                fw_g.set(false);

                while let Some(child) = rules_lb.first_child() {
                    rules_lb.remove(&child);
                }
                rules_lb.set_visible(!st.rules.is_empty());

                for rule in st.rules {
                    let r_title = format!("{} {} ({})", rule.action, rule.target, rule.direction);
                    let r_sub = if rule.comment.is_empty() {
                        format!("From: {}", rule.source)
                    } else {
                        format!("From: {}  |  {}", rule.source, rule.comment)
                    };
                    let row = ActionRow::builder()
                        .title(&r_title)
                        .subtitle(&r_sub)
                        .use_markup(false)
                        .build();

                    let del_btn = Button::builder()
                        .icon_name("user-trash-symbolic")
                        .css_classes(vec!["destructive-action", "flat"])
                        .tooltip_text("Delete rule")
                        .valign(Align::Center)
                        .build();

                    let rid = rule.id.clone();
                    let t_del = toast_c.clone();
                    let pop_ref = populate_self.clone();
                    del_btn.connect_clicked(move |btn| {
                        btn.set_sensitive(false);
                        let btn_c = btn.clone();
                        let rid_c = rid.clone();
                        let t_c = t_del.clone();
                        let pop_c = pop_ref.clone();

                        let (tx, rx) = async_channel::bounded(1);
                        std::thread::spawn(move || {
                            let res = FirewallManager::delete_rule(&rid_c);
                            let st_after = FirewallManager::get_status_privileged();
                            let _ = tx.send_blocking((res, st_after));
                        });
                        glib::MainContext::default().spawn_local(async move {
                            if let Ok((res, st_after)) = rx.recv().await {
                                btn_c.set_sensitive(true);
                                match res {
                                    Ok(msg) => {
                                        if let Ok(s) = st_after {
                                            if let Some(ref f) = *pop_c.borrow() {
                                                f(s);
                                            }
                                        }
                                        if let Some(ref o) = *t_c {
                                            o.add_toast(Toast::new(&msg));
                                        }
                                    }
                                    Err(e) => {
                                        if let Some(ref o) = *t_c {
                                            o.add_toast(Toast::new(&e));
                                        }
                                    }
                                }
                            }
                        });
                    });

                    row.add_suffix(&del_btn);
                    rules_lb.append(&row);
                }
            });

            *populate_fn.borrow_mut() = Some(cb.clone());
            cb
        };

        // Initial unprivileged firewall status probe
        {
            let apply_cb = apply_fw_status_to_ui.clone();
            let (tx, rx) = async_channel::bounded(1);
            std::thread::spawn(move || {
                let _ = tx.send_blocking(FirewallManager::get_status());
            });
            glib::MainContext::default().spawn_local(async move {
                if let Ok(st) = rx.recv().await {
                    apply_cb(st);
                }
            });
        }

        // Quick Service Preset Buttons
        for (title, subtitle, action, port, proto) in quick_presets {
            let q_row = ActionRow::builder()
                .title(title)
                .subtitle(subtitle)
                .use_markup(false)
                .build();
            let q_btn = Button::builder()
                .label("Apply")
                .css_classes(vec!["pill"])
                .valign(Align::Center)
                .build();

            let toast_c = toast_rc.clone();
            let apply_cb = apply_fw_status_to_ui.clone();
            q_btn.connect_clicked(move |btn| {
                btn.set_sensitive(false);
                let btn_c = btn.clone();
                let t_c = toast_c.clone();
                let cb_c = apply_cb.clone();
                let (tx, rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let res = FirewallManager::add_rule(action, port, proto, None);
                    let st = if res.is_ok() {
                        FirewallManager::get_status_privileged().ok()
                    } else {
                        None
                    };
                    let _ = tx.send_blocking((res, st));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok((res, st)) = rx.recv().await {
                        btn_c.set_sensitive(true);
                        match res {
                            Ok(msg) => {
                                if let Some(s) = st {
                                    cb_c(s);
                                }
                                if let Some(ref o) = *t_c {
                                    o.add_toast(Toast::new(&msg));
                                }
                            }
                            Err(e) => {
                                if let Some(ref o) = *t_c {
                                    o.add_toast(Toast::new(&e));
                                }
                            }
                        }
                    }
                });
            });
            q_row.add_suffix(&q_btn);
            quick_rules_exp.add_row(&q_row);
        }

        // Inspect Rules (elevated for UFW)
        {
            let apply_cb = apply_fw_status_to_ui.clone();
            let toast_c = toast_rc.clone();
            fw_inspect_btn.connect_clicked(move |btn| {
                btn.set_sensitive(false);
                let btn_c = btn.clone();
                let cb_c = apply_cb.clone();
                let t_c = toast_c.clone();
                let (tx, rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(FirewallManager::get_status_privileged());
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        btn_c.set_sensitive(true);
                        match res {
                            Ok(st) => cb_c(st),
                            Err(e) => {
                                if let Some(ref o) = *t_c {
                                    o.add_toast(Toast::new(&e));
                                }
                            }
                        }
                    }
                });
            });
        }

        // Master Firewall Toggle
        {
            let fw_g = fw_guard.clone();
            let toast_c = toast_rc.clone();
            let apply_cb = apply_fw_status_to_ui.clone();
            fw_switch.connect_active_notify(move |row| {
                if fw_g.get() {
                    return;
                }
                let enable = row.is_active();
                row.set_sensitive(false);
                let row_c = row.clone();
                let g_c = fw_g.clone();
                let t_c = toast_c.clone();
                let cb_c = apply_cb.clone();
                let (tx, rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let res = FirewallManager::set_enabled(enable);
                    let st = if res.is_ok() {
                        FirewallManager::get_status_privileged().ok()
                    } else {
                        None
                    };
                    let _ = tx.send_blocking((res, st));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok((res, st)) = rx.recv().await {
                        row_c.set_sensitive(true);
                        match res {
                            Ok(msg) => {
                                if let Some(s) = st {
                                    cb_c(s);
                                }
                                if let Some(ref o) = *t_c {
                                    o.add_toast(Toast::new(&msg));
                                }
                            }
                            Err(e) => {
                                g_c.set(true);
                                row_c.set_active(!enable);
                                g_c.set(false);
                                if let Some(ref o) = *t_c {
                                    o.add_toast(Toast::new(&e));
                                }
                            }
                        }
                    }
                });
            });
        }

        // Lockdown Button
        {
            let toast_c = toast_rc.clone();
            let apply_cb = apply_fw_status_to_ui.clone();
            fw_lockdown_btn.connect_clicked(move |btn| {
                btn.set_sensitive(false);
                let btn_c = btn.clone();
                let t_c = toast_c.clone();
                let cb_c = apply_cb.clone();
                let (tx, rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let res = FirewallManager::apply_lockdown_preset();
                    let st = if res.is_ok() {
                        FirewallManager::get_status_privileged().ok()
                    } else {
                        None
                    };
                    let _ = tx.send_blocking((res, st));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok((res, st)) = rx.recv().await {
                        btn_c.set_sensitive(true);
                        match res {
                            Ok(msg) => {
                                if let Some(s) = st {
                                    cb_c(s);
                                }
                                if let Some(ref o) = *t_c {
                                    o.add_toast(Toast::new(&msg));
                                }
                            }
                            Err(e) => {
                                if let Some(ref o) = *t_c {
                                    o.add_toast(Toast::new(&e));
                                }
                            }
                        }
                    }
                });
            });
        }

        // Reset Firewall Button (with Confirmation Modal)
        {
            let toast_c = toast_rc.clone();
            let apply_cb = apply_fw_status_to_ui.clone();
            fw_reset_btn.connect_clicked(move |btn| {
                let dialog = AlertDialog::builder()
                    .heading("Reset Firewall Rules?")
                    .body("This will remove all custom firewall rules and restore safe default policies (deny incoming, allow outgoing).")
                    .build();
                dialog.add_response("cancel", "Cancel");
                dialog.add_response("reset", "Reset Firewall");
                dialog.set_response_appearance("reset", ResponseAppearance::Destructive);
                dialog.set_default_response(Some("cancel"));
                dialog.set_close_response("cancel");

                let btn_c = btn.clone();
                let t_c = toast_c.clone();
                let cb_c = apply_cb.clone();
                dialog.connect_response(None, move |_, resp| {
                    if resp != "reset" {
                        return;
                    }
                    btn_c.set_sensitive(false);
                    let btn_fin = btn_c.clone();
                    let t_fin = t_c.clone();
                    let cb_fin = cb_c.clone();
                    let (tx, rx) = async_channel::bounded(1);
                    std::thread::spawn(move || {
                        let res = FirewallManager::reset_firewall();
                        let st = if res.is_ok() {
                            FirewallManager::get_status_privileged().ok()
                        } else {
                            None
                        };
                        let _ = tx.send_blocking((res, st));
                    });
                    glib::MainContext::default().spawn_local(async move {
                        if let Ok((res, st)) = rx.recv().await {
                            btn_fin.set_sensitive(true);
                            match res {
                                Ok(msg) => {
                                    if let Some(s) = st {
                                        cb_fin(s);
                                    }
                                    if let Some(ref o) = *t_fin {
                                        o.add_toast(Toast::new(&msg));
                                    }
                                }
                                Err(e) => {
                                    if let Some(ref o) = *t_fin {
                                        o.add_toast(Toast::new(&e));
                                    }
                                }
                            }
                        }
                    });
                });
                dialog.present(Some(btn));
            });
        }

        // Default Incoming Policy Combo
        {
            let fw_g = fw_guard.clone();
            let toast_c = toast_rc.clone();
            incoming_row.connect_selected_notify(move |combo| {
                if fw_g.get() {
                    return;
                }
                let policy = match combo.selected() {
                    1 => "reject",
                    2 => "allow",
                    _ => "deny",
                };
                let t_c = toast_c.clone();
                let (tx, rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(FirewallManager::set_default_incoming(policy));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        if let Some(ref o) = *t_c {
                            match res {
                                Ok(msg) => o.add_toast(Toast::new(&msg)),
                                Err(e) => o.add_toast(Toast::new(&e)),
                            }
                        }
                    }
                });
            });
        }

        // Logging Level Combo
        {
            let fw_g = fw_guard.clone();
            let toast_c = toast_rc.clone();
            logging_row.connect_selected_notify(move |combo| {
                if fw_g.get() {
                    return;
                }
                let level = match combo.selected() {
                    0 => "off",
                    2 => "medium",
                    3 => "high",
                    4 => "full",
                    _ => "low",
                };
                let t_c = toast_c.clone();
                let (tx, rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(FirewallManager::set_logging(level));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        if let Some(ref o) = *t_c {
                            match res {
                                Ok(msg) => o.add_toast(Toast::new(&msg)),
                                Err(e) => o.add_toast(Toast::new(&e)),
                            }
                        }
                    }
                });
            });
        }

        // Firewalld Zone Combo
        {
            let fw_g = fw_guard.clone();
            let toast_c = toast_rc.clone();
            zone_row.connect_selected_notify(move |combo| {
                if fw_g.get() {
                    return;
                }
                let idx = combo.selected() as usize;
                let Some(zone) = zone_names.get(idx).copied() else {
                    return;
                };
                let t_c = toast_c.clone();
                let (tx, rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(FirewallManager::set_zone(zone));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        if let Some(ref o) = *t_c {
                            match res {
                                Ok(msg) => o.add_toast(Toast::new(&msg)),
                                Err(e) => o.add_toast(Toast::new(&e)),
                            }
                        }
                    }
                });
            });
        }

        // Custom Rule Add Button
        {
            let act_c = rule_action_combo.clone();
            let port_e = rule_port_entry.clone();
            let proto_c = rule_proto_combo.clone();
            let src_e = rule_source_entry.clone();
            let toast_c = toast_rc.clone();
            let apply_cb = apply_fw_status_to_ui.clone();

            add_rule_btn.connect_clicked(move |btn| {
                let action = match act_c.selected() {
                    1 => "deny",
                    2 => "reject",
                    3 => "limit",
                    _ => "allow",
                };
                let proto = match proto_c.selected() {
                    1 => "udp",
                    2 => "any",
                    _ => "tcp",
                };
                let port_text = port_e.text().to_string();
                let src_text = src_e.text().to_string();

                if let Err(e) = FirewallManager::validate_port_spec(&port_text) {
                    if let Some(ref o) = *toast_c {
                        o.add_toast(Toast::new(&e));
                    }
                    return;
                }
                if !src_text.trim().is_empty() {
                    if let Err(e) = FirewallManager::validate_source_cidr(&src_text) {
                        if let Some(ref o) = *toast_c {
                            o.add_toast(Toast::new(&e));
                        }
                        return;
                    }
                }

                btn.set_sensitive(false);
                let btn_c = btn.clone();
                let t_c = toast_c.clone();
                let cb_c = apply_cb.clone();
                let (tx, rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let src_opt = if src_text.trim().is_empty() {
                        None
                    } else {
                        Some(src_text.as_str())
                    };
                    let res = FirewallManager::add_rule(action, &port_text, proto, src_opt);
                    let st = if res.is_ok() {
                        FirewallManager::get_status_privileged().ok()
                    } else {
                        None
                    };
                    let _ = tx.send_blocking((res, st));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok((res, st)) = rx.recv().await {
                        btn_c.set_sensitive(true);
                        match res {
                            Ok(msg) => {
                                if let Some(s) = st {
                                    cb_c(s);
                                }
                                if let Some(ref o) = *t_c {
                                    o.add_toast(Toast::new(&msg));
                                }
                            }
                            Err(e) => {
                                if let Some(ref o) = *t_c {
                                    o.add_toast(Toast::new(&e));
                                }
                            }
                        }
                    }
                });
            });
        }

        scroller.set_child(Some(&page));
        scroller
    }
}
