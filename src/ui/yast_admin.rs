use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DropDown, Orientation, PolicyType, ScrolledWindow,
    StringList,
};
use libadwaita as adw;
use adw::prelude::*;
use adw::{
    ActionRow, Clamp, EntryRow, PreferencesGroup, PreferencesPage, SwitchRow, Toast, ToastOverlay,
    ViewStack, ViewSwitcher,
};
use std::cell::Cell;
use std::rc::Rc;

use crate::backend::yast_admin::{FirewallBackend, YastAdminManager};

pub struct SystemSecurityPage;

impl SystemSecurityPage {
    pub fn build(toast_overlay: Option<ToastOverlay>) -> GtkBox {
        let root = GtkBox::new(Orientation::Vertical, 0);
        let stack = ViewStack::builder().vexpand(true).hexpand(true).build();
        let switcher = ViewSwitcher::builder()
            .stack(&stack)
            .policy(adw::ViewSwitcherPolicy::Wide)
            .halign(Align::Center)
            .margin_top(12)
            .margin_bottom(6)
            .build();
        root.append(&switcher);
        root.append(&stack);

        let toast_rc = Rc::new(toast_overlay);

        // =========================================================
        // Tab 1: Firewall (firewalld / ufw)
        // =========================================================
        let fw_scroll = ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .hscrollbar_policy(PolicyType::Never)
            .build();
        let fw_page = PreferencesPage::new();

        let fw_status_grp = PreferencesGroup::builder()
            .title("Firewall Status")
            .description("Distro-agnostic firewalld / ufw configuration")
            .build();
        let fw_status_row = ActionRow::builder()
            .title("Active Firewall Backend")
            .subtitle("Probing firewalld / ufw...")
            .use_markup(false)
            .build();
        let fw_refresh_btn = Button::builder()
            .label("Refresh")
            .valign(Align::Center)
            .build();
        fw_status_row.add_suffix(&fw_refresh_btn);
        fw_status_grp.add(&fw_status_row);

        let zone_dd = DropDown::default();
        zone_dd.set_valign(Align::Center);
        let zone_row = ActionRow::builder()
            .title("Default Zone (firewalld)")
            .subtitle("Controls default trust level for network interfaces")
            .build();
        zone_row.add_suffix(&zone_dd);
        fw_status_grp.add(&zone_row);

        let ufw_switch = SwitchRow::builder()
            .title("UFW Firewall Enabled")
            .subtitle("Enable or disable Uncomplicated Firewall")
            .active(false)
            .sensitive(false)
            .build();
        fw_status_grp.add(&ufw_switch);
        fw_page.add(&fw_status_grp);

        let fw_rules_grp = PreferencesGroup::builder()
            .title("Common Services &amp; Port Rules")
            .description("Allow or block common services in firewalld or open TCP/UDP ports in ufw")
            .build();

        let common_svcs = ["ssh", "http", "https", "mdns", "kdeconnect", "samba"];
        let svc_switches: Rc<Vec<(&'static str, SwitchRow)>> = Rc::new(
            common_svcs
                .iter()
                .map(|&svc| {
                    let sw = SwitchRow::builder()
                        .title(svc)
                        .subtitle("Toggle service in default firewalld zone")
                        .sensitive(false)
                        .build();
                    fw_rules_grp.add(&sw);
                    (svc, sw)
                })
                .collect(),
        );

        let ufw_port_row = EntryRow::builder()
            .title("Allow UFW Port (e.g. 22 or 8080)")
            .build();
        let ufw_proto_dd = DropDown::from_strings(&["tcp", "udp"]);
        ufw_proto_dd.set_valign(Align::Center);
        let ufw_allow_btn = Button::builder()
            .label("Allow")
            .css_classes(vec!["suggested-action"])
            .valign(Align::Center)
            .build();
        ufw_port_row.add_suffix(&ufw_proto_dd);
        ufw_port_row.add_suffix(&ufw_allow_btn);
        fw_rules_grp.add(&ufw_port_row);
        fw_page.add(&fw_rules_grp);

        let fw_clamp = Clamp::builder().maximum_size(860).child(&fw_page).build();
        fw_scroll.set_child(Some(&fw_clamp));
        stack.add_titled_with_icon(
            &fw_scroll,
            Some("firewall"),
            "Firewall",
            "security-medium-symbolic",
        );

        // =========================================================
        // Tab 2: Host Identity, Timezone & Locale
        // =========================================================
        let id_scroll = ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .hscrollbar_policy(PolicyType::Never)
            .build();
        let id_page = PreferencesPage::new();

        let host_grp = PreferencesGroup::builder()
            .title("Host Identity")
            .description("System hostname managed via systemd-hostnamed")
            .build();
        let hostname_row = EntryRow::builder().title("Hostname").build();
        let hostname_btn = Button::builder()
            .label("Apply")
            .css_classes(vec!["suggested-action"])
            .valign(Align::Center)
            .build();
        hostname_row.add_suffix(&hostname_btn);
        host_grp.add(&hostname_row);
        id_page.add(&host_grp);

        let time_grp = PreferencesGroup::builder()
            .title("Time &amp; Region")
            .description("Timezone, NTP synchronization, and system locale")
            .build();
        let ntp_switch = SwitchRow::builder()
            .title("Automatic Network Time (NTP)")
            .subtitle("Synchronize clock via systemd-timesyncd / chrony")
            .build();
        time_grp.add(&ntp_switch);

        let tz_dd = DropDown::default();
        tz_dd.set_valign(Align::Center);
        let tz_row = ActionRow::builder()
            .title("Timezone")
            .subtitle("Loading...")
            .build();
        tz_row.add_suffix(&tz_dd);
        time_grp.add(&tz_row);

        let loc_dd = DropDown::default();
        loc_dd.set_valign(Align::Center);
        let loc_row = ActionRow::builder()
            .title("System Locale")
            .subtitle("Loading...")
            .build();
        loc_row.add_suffix(&loc_dd);
        time_grp.add(&loc_row);
        id_page.add(&time_grp);

        let id_clamp = Clamp::builder().maximum_size(860).child(&id_page).build();
        id_scroll.set_child(Some(&id_clamp));
        stack.add_titled_with_icon(
            &id_scroll,
            Some("identity"),
            "Identity & Locale",
            "preferences-system-time-symbolic",
        );

        // =========================================================
        // Tab 3: Users & Boot Audit (Read-Only)
        // =========================================================
        let audit_scroll = ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .hscrollbar_policy(PolicyType::Never)
            .build();
        let audit_page = PreferencesPage::new();

        let users_grp = PreferencesGroup::builder()
            .title("Users &amp; Admin Privileges Audit")
            .description("Read-only audit of human accounts and sudo/wheel/docker group membership")
            .build();
        audit_page.add(&users_grp);

        let boot_grp = PreferencesGroup::builder()
            .title("Bootloader &amp; Kernel Parameters (Read-Only)")
            .description("Active /proc/cmdline, /etc/default/grub, and systemd-boot inspection")
            .build();
        audit_page.add(&boot_grp);

        let audit_clamp = Clamp::builder().maximum_size(860).child(&audit_page).build();
        audit_scroll.set_child(Some(&audit_clamp));
        stack.add_titled_with_icon(
            &audit_scroll,
            Some("audit"),
            "Users & Boot Audit",
            "system-users-symbolic",
        );

        // =========================================================
        // Async Load & Handlers
        // =========================================================
        let guard_fw = Rc::new(Cell::new(false));
        let guard_id = Rc::new(Cell::new(false));
        let current_zone = Rc::new(std::cell::RefCell::new(String::new()));
        let tz_list_rc = Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
        let loc_list_rc = Rc::new(std::cell::RefCell::new(Vec::<String>::new()));

        let refresh_fw: Rc<dyn Fn()> = {
            let fw_status_row = fw_status_row.clone();
            let zone_dd = zone_dd.clone();
            let ufw_switch = ufw_switch.clone();
            let svc_switches = svc_switches.clone();
            let guard_fw = guard_fw.clone();
            let current_zone = current_zone.clone();
            Rc::new(move || {
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(YastAdminManager::detect_firewall());
                });
                let fw_status_row = fw_status_row.clone();
                let zone_dd = zone_dd.clone();
                let ufw_switch = ufw_switch.clone();
                let svc_switches = svc_switches.clone();
                let guard_fw = guard_fw.clone();
                let current_zone = current_zone.clone();
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(st) = rx.recv().await {
                        guard_fw.set(true);
                        match st.backend {
                            FirewallBackend::Firewalld => {
                                fw_status_row.set_subtitle(&format!(
                                    "firewalld ({}) — Default zone: {}",
                                    if st.active { "active" } else { "inactive" },
                                    st.default_zone_or_policy
                                ));
                                *current_zone.borrow_mut() = st.default_zone_or_policy.clone();
                                let refs: Vec<&str> = st.available_zones.iter().map(|s| s.as_str()).collect();
                                zone_dd.set_model(Some(&StringList::new(&refs)));
                                if let Some(pos) = st.available_zones.iter().position(|z| z == &st.default_zone_or_policy) {
                                    zone_dd.set_selected(pos as u32);
                                }
                                zone_dd.set_sensitive(st.active);
                                ufw_switch.set_sensitive(false);
                                for (svc, sw) in svc_switches.iter() {
                                    sw.set_sensitive(st.active);
                                    sw.set_active(st.active_services.iter().any(|s| s == svc));
                                }
                            }
                            FirewallBackend::Ufw => {
                                fw_status_row.set_subtitle(&format!("ufw ({})", st.default_zone_or_policy));
                                zone_dd.set_sensitive(false);
                                ufw_switch.set_sensitive(true);
                                ufw_switch.set_active(st.active);
                                for (_, sw) in svc_switches.iter() {
                                    sw.set_sensitive(false);
                                }
                            }
                            FirewallBackend::None => {
                                fw_status_row.set_subtitle("Neither firewalld nor ufw was detected on this host.");
                                zone_dd.set_sensitive(false);
                                ufw_switch.set_sensitive(false);
                            }
                        }
                        guard_fw.set(false);
                    }
                });
            })
        };

        refresh_fw();
        let rf_btn = refresh_fw.clone();
        fw_refresh_btn.connect_clicked(move |_| rf_btn());

        {
            let guard_fw = guard_fw.clone();
            let toast_rc = toast_rc.clone();
            let refresh_fw = refresh_fw.clone();
            zone_dd.connect_selected_notify(move |dd| {
                if guard_fw.get() {
                    return;
                }
                let Some(item) = dd.selected_item() else { return; };
                let Some(str_obj) = item.downcast_ref::<gtk4::StringObject>() else { return; };
                let z = str_obj.string().to_string();
                let t_c = toast_rc.clone();
                let r_c = refresh_fw.clone();
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(YastAdminManager::set_firewalld_zone(&z));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        match res {
                            Ok(()) => {
                                if let Some(ref o) = *t_c {
                                    o.add_toast(Toast::new("Firewalld default zone updated"));
                                }
                                r_c();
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

        for &(svc, ref sw) in svc_switches.iter() {
            let guard_fw = guard_fw.clone();
            let current_zone = current_zone.clone();
            let toast_rc = toast_rc.clone();
            let svc_name = svc.to_string();
            sw.connect_active_notify(move |row| {
                if guard_fw.get() {
                    return;
                }
                let want = row.is_active();
                let z = current_zone.borrow().clone();
                let s = svc_name.clone();
                let r_c = row.clone();
                let g_c = guard_fw.clone();
                let t_c = toast_rc.clone();
                row.set_sensitive(false);
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(YastAdminManager::toggle_firewalld_service(&z, &s, want));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        r_c.set_sensitive(true);
                        if let Err(e) = res {
                            g_c.set(true);
                            r_c.set_active(!want);
                            g_c.set(false);
                            if let Some(ref o) = *t_c {
                                o.add_toast(Toast::new(&e));
                            }
                        }
                    }
                });
            });
        }

        {
            let guard_fw = guard_fw.clone();
            let toast_rc = toast_rc.clone();
            ufw_switch.connect_active_notify(move |row| {
                if guard_fw.get() {
                    return;
                }
                let want = row.is_active();
                let r_c = row.clone();
                let g_c = guard_fw.clone();
                let t_c = toast_rc.clone();
                row.set_sensitive(false);
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(YastAdminManager::set_ufw_enabled(want));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        r_c.set_sensitive(true);
                        if let Err(e) = res {
                            g_c.set(true);
                            r_c.set_active(!want);
                            g_c.set(false);
                            if let Some(ref o) = *t_c {
                                o.add_toast(Toast::new(&e));
                            }
                        }
                    }
                });
            });
        }

        {
            let ufw_port_row = ufw_port_row.clone();
            let ufw_proto_dd = ufw_proto_dd.clone();
            let toast_rc = toast_rc.clone();
            ufw_allow_btn.connect_clicked(move |b| {
                let port_res = ufw_port_row.text().trim().parse::<u16>();
                let Ok(port) = port_res else {
                    if let Some(ref o) = *toast_rc {
                        o.add_toast(Toast::new("Enter a valid port number (1-65535)"));
                    }
                    return;
                };
                let proto = if ufw_proto_dd.selected() == 1 { "udp" } else { "tcp" }.to_string();
                let b_c = b.clone();
                let t_c = toast_rc.clone();
                b.set_sensitive(false);
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(YastAdminManager::ufw_allow_port(port, &proto));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        b_c.set_sensitive(true);
                        match res {
                            Ok(()) => {
                                if let Some(ref o) = *t_c {
                                    o.add_toast(Toast::new("UFW port rule added"));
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

        // Load Identity, Timezone, Locale, Users & Boot Audit asynchronously
        {
            let (tx, rx) = async_channel::unbounded();
            std::thread::spawn(move || {
                let id_info = YastAdminManager::get_identity_info();
                let tzs = YastAdminManager::list_timezones();
                let locs = YastAdminManager::list_locales();
                let users = YastAdminManager::audit_users();
                let boot = YastAdminManager::audit_boot();
                let _ = tx.send_blocking((id_info, tzs, locs, users, boot));
            });

            let hostname_row = hostname_row.clone();
            let ntp_switch = ntp_switch.clone();
            let tz_dd = tz_dd.clone();
            let tz_row = tz_row.clone();
            let loc_dd = loc_dd.clone();
            let loc_row = loc_row.clone();
            let guard_id_c = guard_id.clone();
            let tz_list_c = tz_list_rc.clone();
            let loc_list_c = loc_list_rc.clone();
            let users_grp = users_grp.clone();
            let boot_grp = boot_grp.clone();

            glib::MainContext::default().spawn_local(async move {
                if let Ok((id_info, tzs, locs, users, boot)) = rx.recv().await {
                    guard_id_c.set(true);
                    hostname_row.set_text(&id_info.hostname);
                    ntp_switch.set_active(id_info.ntp_enabled);
                    tz_row.set_subtitle(&format!("Active: {}", id_info.timezone));
                    loc_row.set_subtitle(&format!("Active: {}  •  Keymap: {}", id_info.locale, id_info.keymap));

                    let tz_refs: Vec<&str> = tzs.iter().map(|s| s.as_str()).collect();
                    tz_dd.set_model(Some(&StringList::new(&tz_refs)));
                    if let Some(pos) = tzs.iter().position(|t| t == &id_info.timezone) {
                        tz_dd.set_selected(pos as u32);
                    }
                    *tz_list_c.borrow_mut() = tzs;

                    let loc_refs: Vec<&str> = locs.iter().map(|s| s.as_str()).collect();
                    loc_dd.set_model(Some(&StringList::new(&loc_refs)));
                    if let Some(pos) = locs.iter().position(|l| l == &id_info.locale) {
                        loc_dd.set_selected(pos as u32);
                    }
                    *loc_list_c.borrow_mut() = locs;
                    guard_id_c.set(false);

                    for u in users {
                        let groups = if u.admin_groups.is_empty() {
                            "Standard user".to_string()
                        } else {
                            format!("Privileged groups: {}", u.admin_groups.join(", "))
                        };
                        let r = ActionRow::builder()
                            .title(&format!("{} (UID {})", u.username, u.uid))
                            .subtitle(&format!("Shell: {}  •  {}", u.shell, groups))
                            .use_markup(false)
                            .build();
                        users_grp.add(&r);
                    }

                    let cmd_row = ActionRow::builder()
                        .title("Active Kernel Parameters (/proc/cmdline)")
                        .subtitle(&boot.cmdline)
                        .use_markup(false)
                        .build();
                    boot_grp.add(&cmd_row);

                    if boot.grub_timeout.is_some() || boot.grub_default.is_some() {
                        let grub_row = ActionRow::builder()
                            .title("GRUB Configuration (/etc/default/grub)")
                            .subtitle(&format!(
                                "Default: {}  •  Timeout: {}s",
                                boot.grub_default.as_deref().unwrap_or("?"),
                                boot.grub_timeout.as_deref().unwrap_or("?")
                            ))
                            .use_markup(false)
                            .build();
                        boot_grp.add(&grub_row);
                    }

                    if let Some(sb) = boot.systemd_boot_summary {
                        let sb_row = ActionRow::builder()
                            .title("systemd-boot Status")
                            .subtitle(&sb)
                            .use_markup(false)
                            .build();
                        boot_grp.add(&sb_row);
                    }

                    for (flag, desc) in boot.notable_flags {
                        let f_row = ActionRow::builder()
                            .title(&flag)
                            .subtitle(&desc)
                            .use_markup(false)
                            .build();
                        boot_grp.add(&f_row);
                    }
                }
            });
        }

        {
            let hostname_row = hostname_row.clone();
            let toast_rc = toast_rc.clone();
            hostname_btn.connect_clicked(move |b| {
                let h = hostname_row.text().to_string();
                let b_c = b.clone();
                let t_c = toast_rc.clone();
                b.set_sensitive(false);
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(YastAdminManager::set_hostname(&h));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        b_c.set_sensitive(true);
                        match res {
                            Ok(()) => {
                                if let Some(ref o) = *t_c {
                                    o.add_toast(Toast::new("Hostname updated"));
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

        {
            let guard_id = guard_id.clone();
            let toast_rc = toast_rc.clone();
            ntp_switch.connect_active_notify(move |row| {
                if guard_id.get() {
                    return;
                }
                let want = row.is_active();
                let r_c = row.clone();
                let g_c = guard_id.clone();
                let t_c = toast_rc.clone();
                row.set_sensitive(false);
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(YastAdminManager::set_ntp(want));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        r_c.set_sensitive(true);
                        if let Err(e) = res {
                            g_c.set(true);
                            r_c.set_active(!want);
                            g_c.set(false);
                            if let Some(ref o) = *t_c {
                                o.add_toast(Toast::new(&e));
                            }
                        }
                    }
                });
            });
        }

        {
            let guard_id = guard_id.clone();
            let tz_list_rc = tz_list_rc.clone();
            let toast_rc = toast_rc.clone();
            tz_dd.connect_selected_notify(move |dd| {
                if guard_id.get() {
                    return;
                }
                let idx = dd.selected() as usize;
                let Some(tz) = tz_list_rc.borrow().get(idx).cloned() else { return; };
                let t_c = toast_rc.clone();
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(YastAdminManager::set_timezone(&tz));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(Err(e)) = rx.recv().await {
                        if let Some(ref o) = *t_c {
                            o.add_toast(Toast::new(&e));
                        }
                    }
                });
            });
        }

        {
            let guard_id = guard_id.clone();
            let loc_list_rc = loc_list_rc.clone();
            let toast_rc = toast_rc.clone();
            loc_dd.connect_selected_notify(move |dd| {
                if guard_id.get() {
                    return;
                }
                let idx = dd.selected() as usize;
                let Some(loc) = loc_list_rc.borrow().get(idx).cloned() else { return; };
                let t_c = toast_rc.clone();
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(YastAdminManager::set_locale(&loc));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(Err(e)) = rx.recv().await {
                        if let Some(ref o) = *t_c {
                            o.add_toast(Toast::new(&e));
                        }
                    }
                });
            });
        }

        root
    }
}
