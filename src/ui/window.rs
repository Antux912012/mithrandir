use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Button, Image, Label, ListBox, ListBoxRow, Orientation, PolicyType,
    ScrolledWindow, Stack,
};
use libadwaita as adw;
use adw::prelude::*;
use adw::{
    AboutDialog, ApplicationWindow, Breakpoint, BreakpointCondition, BreakpointConditionLengthType,
    HeaderBar, LengthUnit, NavigationPage, NavigationSplitView, ToastOverlay, ToolbarView,
    WindowTitle,
};
use std::rc::Rc;
use crate::backend::settings::AppSettings;
use crate::ui::ai::AIPage;
use crate::ui::autostart::AutostartPage;
use crate::ui::btrfs::BtrfsPage;
use crate::ui::cleaner::CleanerPage;
use crate::ui::dashboard::DashboardPage;
use crate::ui::desktop_opt::DesktopOptPage;
use crate::ui::firmware::FirmwarePage;
use crate::ui::gaming::GamingPage;
use crate::ui::hardware::HardwarePage;
use crate::ui::kernel_power::KernelPowerPage;
use crate::ui::network::NetworkPage;
use crate::ui::preferences::PreferencesDialog;
use crate::ui::processes::ProcessesPage;
use crate::ui::services::ServicesPage;
use crate::ui::theme::ThemeManager;
use crate::ui::uninstaller::UninstallerPage;

pub struct MithrandirWindow;

impl MithrandirWindow {
    pub fn build(app: &adw::Application) -> ApplicationWindow {
        ThemeManager::apply_theme();

        let window = ApplicationWindow::builder()
            .application(app)
            .title("Mithrandir")
            .icon_name("io.github.antux912012.Mithrandir")
            .default_width(980)
            .default_height(680)
            .build();

        // Responsive min-size standard for mobile Linux devices (Phosh / Librem 5 / PinePhone)
        window.set_size_request(360, 480);

        let toast_overlay = ToastOverlay::new();
        let split_view = NavigationSplitView::builder()
            .min_sidebar_width(220.0)
            .max_sidebar_width(270.0)
            .sidebar_width_fraction(0.26)
            .build();

        // ---------------------------------------------------------
        // Content Pane (Right): HeaderBar + Stack
        // ---------------------------------------------------------
        let content_toolbar = ToolbarView::new();
        let content_header = HeaderBar::new();
        let content_title = WindowTitle::new("Overview", "System health, sensors & quick boost");
        content_header.set_title_widget(Some(&content_title));

        let sidebar_toggle_btn = Button::builder()
            .icon_name("sidebar-show-symbolic")
            .tooltip_text("Toggle Sidebar")
            .build();
        sidebar_toggle_btn.add_css_class("flat");
        content_header.pack_start(&sidebar_toggle_btn);

        let pref_btn = Button::builder()
            .icon_name("emblem-system-symbolic")
            .tooltip_text("Preferences")
            .build();
        content_header.pack_end(&pref_btn);

        let info_btn = Button::builder()
            .icon_name("dialog-information-symbolic")
            .tooltip_text("About Mithrandir")
            .build();
        content_header.pack_end(&info_btn);

        content_toolbar.add_top_bar(&content_header);

        let stack = Stack::builder()
            .hexpand(true)
            .vexpand(true)
            .transition_type(gtk4::StackTransitionType::Crossfade)
            .transition_duration(150)
            .build();

        let built_pages: Rc<std::cell::RefCell<std::collections::HashSet<&'static str>>> =
            Rc::new(std::cell::RefCell::new(std::collections::HashSet::new()));
        let ensure_page: Rc<dyn Fn(&str)> = {
            let stack_ref = stack.clone();
            let toast_ref = toast_overlay.clone();
            let built_ref = built_pages.clone();
            Rc::new(move |id: &str| {
                if built_ref.borrow().contains(id) {
                    return;
                }
                match id {
                    "dashboard" => {
                        let p = DashboardPage::build(Some(toast_ref.clone()));
                        stack_ref.add_titled(&p, Some("dashboard"), "Overview");
                        built_ref.borrow_mut().insert("dashboard");
                    }
                    "cleaner" => {
                        let p = CleanerPage::build();
                        stack_ref.add_titled(&p, Some("cleaner"), "Smart Cleaner");
                        built_ref.borrow_mut().insert("cleaner");
                    }
                    "ai" => {
                        let p = AIPage::build(Some(toast_ref.clone()));
                        stack_ref.add_titled(&p, Some("ai"), "Elrond AI");
                        built_ref.borrow_mut().insert("ai");
                    }
                    "kernel_power" => {
                        let p = KernelPowerPage::build(Some(toast_ref.clone()));
                        stack_ref.add_titled(&p, Some("kernel_power"), "Kernel & Power");
                        built_ref.borrow_mut().insert("kernel_power");
                    }
                    "hardware" => {
                        let p = HardwarePage::build(Some(toast_ref.clone()));
                        stack_ref.add_titled(&p, Some("hardware"), "Hardware");
                        built_ref.borrow_mut().insert("hardware");
                    }
                    "processes" => {
                        let p = ProcessesPage::build();
                        stack_ref.add_titled(&p, Some("processes"), "Processes");
                        built_ref.borrow_mut().insert("processes");
                    }
                    "services" => {
                        let p = ServicesPage::build(Some(toast_ref.clone()));
                        stack_ref.add_titled(&p, Some("services"), "Services");
                        built_ref.borrow_mut().insert("services");
                    }
                    "autostart" => {
                        let p = AutostartPage::build();
                        stack_ref.add_titled(&p, Some("autostart"), "Startup Apps");
                        built_ref.borrow_mut().insert("autostart");
                    }
                    "uninstaller" => {
                        let p = UninstallerPage::build();
                        stack_ref.add_titled(&p, Some("uninstaller"), "Uninstaller");
                        built_ref.borrow_mut().insert("uninstaller");
                    }
                    "btrfs" => {
                        let p = BtrfsPage::build();
                        stack_ref.add_titled(&p, Some("btrfs"), "BTRFS Snapshots");
                        built_ref.borrow_mut().insert("btrfs");
                    }
                    "desktop_opt" => {
                        let p = DesktopOptPage::build(Some(toast_ref.clone()));
                        stack_ref.add_titled(&p, Some("desktop_opt"), "Desktop & Distro");
                        built_ref.borrow_mut().insert("desktop_opt");
                    }
                    "gaming" => {
                        let p = GamingPage::build(Some(toast_ref.clone()));
                        stack_ref.add_titled(&p, Some("gaming"), "Gaming");
                        built_ref.borrow_mut().insert("gaming");
                    }
                    "network" => {
                        let p = NetworkPage::build(Some(toast_ref.clone()));
                        stack_ref.add_titled(&p, Some("network"), "Networking");
                        built_ref.borrow_mut().insert("network");
                    }
                    "firmware" => {
                        let p = FirmwarePage::build(Some(toast_ref.clone()));
                        stack_ref.add_titled(&p, Some("firmware"), "Firmware & UEFI");
                        built_ref.borrow_mut().insert("firmware");
                    }
                    _ => {}
                }
            })
        };

        content_toolbar.set_content(Some(&stack));
        let content_nav_page = NavigationPage::builder()
            .title("Overview")
            .child(&content_toolbar)
            .build();
        split_view.set_content(Some(&content_nav_page));

        // ---------------------------------------------------------
        // Sidebar Pane (Left): Grouped Navigation List
        // ---------------------------------------------------------
        let sidebar_toolbar = ToolbarView::new();
        let sidebar_header = HeaderBar::new();
        let sidebar_title = WindowTitle::new("Mithrandir", "");
        sidebar_header.set_title_widget(Some(&sidebar_title));
        sidebar_toolbar.add_top_bar(&sidebar_header);

        let sidebar_scroller = ScrolledWindow::builder()
            .hexpand(false)
            .vexpand(true)
            .hscrollbar_policy(PolicyType::Never)
            .vscrollbar_policy(PolicyType::Automatic)
            .build();

        let list_box = ListBox::builder()
            .selection_mode(gtk4::SelectionMode::Single)
            .build();
        list_box.add_css_class("navigation-sidebar");

        // Grouped information architecture: Overview & Care, Performance & Hardware, System & Recovery
        struct NavSpec {
            id: &'static str,
            label: &'static str,
            subtitle: &'static str,
            icon: &'static str,
            section: Option<&'static str>,
        }

        let pages = [
            NavSpec {
                id: "dashboard",
                label: "Overview",
                subtitle: "System health, sensors & quick boost",
                icon: "utilities-system-monitor-symbolic",
                section: Some("OVERVIEW & CARE"),
            },
            NavSpec {
                id: "cleaner",
                label: "Smart Cleaner",
                subtitle: "Reclaim caches, logs & temporary clutter",
                icon: "edit-clear-all-symbolic",
                section: None,
            },
            NavSpec {
                id: "ai",
                label: "Elrond AI",
                subtitle: "Elrond Vulkan llama.cpp, local agents & diagnostics",
                icon: "ai-elrond-symbolic",
                section: None,
            },
            NavSpec {
                id: "kernel_power",
                label: "Kernel & Power",
                subtitle: "BORE scheduler, installed kernels, DKMS & CPU governors",
                icon: "speedometer-symbolic",
                section: Some("PERFORMANCE & HARDWARE"),
            },
            NavSpec {
                id: "gaming",
                label: "Gaming",
                subtitle: "Proton sysctl, GameMode, shader cache & performance",
                icon: "applications-games-symbolic",
                section: None,
            },
            NavSpec {
                id: "network",
                label: "Networking",
                subtitle: "TCP/IP tuning, one-click DNS presets & latency tester",
                icon: "preferences-system-network-symbolic",
                section: None,
            },
            NavSpec {
                id: "hardware",
                label: "Hardware",
                subtitle: "Battery health, NVMe, RAM, display & PCI",
                icon: "computer-symbolic",
                section: None,
            },
            NavSpec {
                id: "processes",
                label: "Processes",
                subtitle: "Inspect & manage running processes",
                icon: "view-list-bullet-symbolic",
                section: None,
            },
            NavSpec {
                id: "services",
                label: "Services",
                subtitle: "Manage systemd units",
                icon: "emblem-system-symbolic",
                section: Some("SYSTEM & UPDATES"),
            },
            NavSpec {
                id: "autostart",
                label: "Startup Apps",
                subtitle: "Control login applications",
                icon: "system-run-symbolic",
                section: None,
            },
            NavSpec {
                id: "uninstaller",
                label: "Uninstaller",
                subtitle: "Native, Flatpak, Snap, pip, uv, Conda, npm & Containers",
                icon: "system-software-install-symbolic",
                section: None,
            },
            NavSpec {
                id: "btrfs",
                label: "BTRFS Snapshots",
                subtitle: "Create & restore filesystem snapshots",
                icon: "drive-harddisk-symbolic",
                section: None,
            },
            NavSpec {
                id: "desktop_opt",
                label: "Desktop & Distro",
                subtitle: "GNOME, KDE Plasma & Ubuntu-family tuning",
                icon: "preferences-desktop-display-symbolic",
                section: None,
            },
            NavSpec {
                id: "firmware",
                label: "Firmware & UEFI",
                subtitle: "fwupd LVFS updates & reboot to BIOS / UEFI",
                icon: "application-x-firmware-symbolic",
                section: None,
            },
        ];

        // Map section headers by row widget name
        let rail_collapsed = Rc::new(std::cell::Cell::new(false));
        let mut section_map: std::collections::HashMap<&'static str, &'static str> =
            std::collections::HashMap::new();
        for spec in &pages {
            if let Some(sec) = spec.section {
                section_map.insert(spec.id, sec);
            }
        }
        let section_map_rc = Rc::new(section_map);
        let rail_for_hdr = rail_collapsed.clone();
        list_box.set_header_func(move |row, _before| {
            if rail_for_hdr.get() {
                row.set_header(None::<&gtk4::Widget>);
                return;
            }
            let name = row.widget_name();
            if let Some(sec_title) = section_map_rc.get(name.as_str()) {
                let hdr = Label::builder()
                    .label(*sec_title)
                    .xalign(0.0)
                    .build();
                hdr.add_css_class("sidebar-section-header");
                row.set_header(Some(&hdr));
            } else {
                row.set_header(None::<&gtk4::Widget>);
            }
        });

        let initial_settings = AppSettings::get();
        let mut nav_items: Vec<(ListBoxRow, &'static str, &'static str, &'static str)> = Vec::new();
        let mut rail_widgets: Vec<(ListBoxRow, GtkBox, Label, &'static str)> = Vec::new();

        for spec in &pages {
            let row = ListBoxRow::new();
            row.set_widget_name(spec.id);
            row.set_tooltip_text(Some(spec.label));
            let row_box = GtkBox::builder()
                .orientation(Orientation::Horizontal)
                .spacing(12)
                .margin_top(7)
                .margin_bottom(7)
                .margin_start(8)
                .margin_end(8)
                .build();

            let icon = Image::from_icon_name(spec.icon);
            icon.set_pixel_size(18);

            let lbl = Label::builder()
                .label(spec.label)
                .hexpand(true)
                .xalign(0.0)
                .build();

            row_box.append(&icon);
            row_box.append(&lbl);
            row.set_child(Some(&row_box));

            let is_disabled = initial_settings.disabled_tabs.iter().any(|t| t == spec.id);
            row.set_visible(!is_disabled);

            list_box.append(&row);
            nav_items.push((row.clone(), spec.id, spec.label, spec.subtitle));
            rail_widgets.push((row, row_box, lbl, spec.label));
        }

        let nav_items_rc = Rc::new(nav_items);
        let rail_widgets_rc = Rc::new(rail_widgets);
        sidebar_scroller.set_child(Some(&list_box));
        sidebar_toolbar.set_content(Some(&sidebar_scroller));

        let sidebar_nav_page = NavigationPage::builder()
            .title("Mithrandir")
            .child(&sidebar_toolbar)
            .build();
        split_view.set_sidebar(Some(&sidebar_nav_page));

        // Navigation row selection: lookup by widget_name
        {
            let stack_for_nav = stack.clone();
            let title_for_nav = content_title.clone();
            let nav_page_for_nav = content_nav_page.clone();
            let split_for_nav = split_view.clone();
            let nav_items_lookup = nav_items_rc.clone();
            let ensure_for_nav = ensure_page.clone();

            list_box.connect_row_selected(move |_, row_opt| {
                if let Some(row) = row_opt {
                    let row_id = row.widget_name();
                    if let Some((_, id, label, subtitle)) =
                        nav_items_lookup.iter().find(|(_, id, _, _)| *id == row_id.as_str())
                    {
                        ensure_for_nav(id);
                        stack_for_nav.set_visible_child_name(id);
                        title_for_nav.set_title(label);
                        title_for_nav.set_subtitle(subtitle);
                        nav_page_for_nav.set_title(label);
                        if split_for_nav.is_collapsed() {
                            split_for_nav.set_show_content(true);
                        }
                    }
                }
            });
        }

        // Select first visible item at startup
        for (row, id, label, subtitle) in nav_items_rc.iter() {
            if !initial_settings.disabled_tabs.iter().any(|t| t == id) {
                ensure_page(id);
                list_box.select_row(Some(row));
                stack.set_visible_child_name(id);
                content_title.set_title(label);
                content_title.set_subtitle(subtitle);
                break;
            }
        }

        // Sidebar collapse/expand toggle: icon-only rail on desktop, sheet toggle on narrow screens
        {
            let split_for_toggle = split_view.clone();
            let rail_state = rail_collapsed.clone();
            let rail_items = rail_widgets_rc.clone();
            let lb_for_toggle = list_box.clone();
            let sb_title = sidebar_title.clone();
            let toggle_btn_ref = sidebar_toggle_btn.clone();

            sidebar_toggle_btn.connect_clicked(move |_| {
                if split_for_toggle.is_collapsed() {
                    let showing_content = split_for_toggle.shows_content();
                    split_for_toggle.set_show_content(!showing_content);
                } else {
                    let next = !rail_state.get();
                    rail_state.set(next);
                    if next {
                        split_for_toggle.set_min_sidebar_width(60.0);
                        split_for_toggle.set_max_sidebar_width(60.0);
                        sb_title.set_visible(false);
                        toggle_btn_ref.set_tooltip_text(Some("Expand Sidebar"));
                    } else {
                        split_for_toggle.set_min_sidebar_width(220.0);
                        split_for_toggle.set_max_sidebar_width(260.0);
                        sb_title.set_visible(true);
                        toggle_btn_ref.set_tooltip_text(Some("Collapse Sidebar"));
                    }
                    for (_row, row_box, lbl, _label_text) in rail_items.iter() {
                        lbl.set_visible(!next);
                        if next {
                            row_box.set_halign(gtk4::Align::Center);
                            row_box.set_spacing(0);
                            row_box.set_margin_start(2);
                            row_box.set_margin_end(2);
                        } else {
                            row_box.set_halign(gtk4::Align::Fill);
                            row_box.set_spacing(12);
                            row_box.set_margin_start(8);
                            row_box.set_margin_end(8);
                        }
                    }
                    lb_for_toggle.invalidate_headers();
                }
            });
        }

        // Adaptive breakpoint for narrow/mobile viewports (<= 720sp)
        let breakpoint = Breakpoint::new(BreakpointCondition::new_length(
            BreakpointConditionLengthType::MaxWidth,
            720.0,
            LengthUnit::Sp,
        ));
        {
            let split_bp_apply = split_view.clone();
            let win_bp_apply = window.clone();
            let btn_bp_apply = sidebar_toggle_btn.clone();
            breakpoint.connect_apply(move |_| {
                win_bp_apply.add_css_class("mobile-compact");
                split_bp_apply.set_collapsed(true);
                btn_bp_apply.set_tooltip_text(Some("Toggle Navigation"));
            });
            let split_bp_unapply = split_view.clone();
            let win_bp_unapply = window.clone();
            breakpoint.connect_unapply(move |_| {
                win_bp_unapply.remove_css_class("mobile-compact");
                split_bp_unapply.set_collapsed(false);
            });
        }
        window.add_breakpoint(breakpoint);

        if crate::os_info::is_mobile_env() {
            split_view.set_collapsed(true);
            split_view.set_show_content(true);
        }

        toast_overlay.set_child(Some(&split_view));
        window.set_content(Some(&toast_overlay));

        // Connect Preferences
        let win_weak = window.downgrade();
        let nav_items_for_pref = nav_items_rc.clone();
        let list_box_for_pref = list_box.clone();
        let st_for_pref = stack.clone();
        let ensure_for_pref = ensure_page.clone();
        pref_btn.connect_clicked(move |_| {
            if let Some(win) = win_weak.upgrade() {
                let nav_ref = nav_items_for_pref.clone();
                let lb_ref = list_box_for_pref.clone();
                let st_ref = st_for_pref.clone();
                let ens_ref = ensure_for_pref.clone();
                let dlg = PreferencesDialog::build(&win, move || {
                    let cfg = AppSettings::get();
                    let mut first_visible = None;
                    for (row, id, _, _) in nav_ref.iter() {
                        let is_disabled = cfg.disabled_tabs.iter().any(|t| t == id);
                        row.set_visible(!is_disabled);
                        if !is_disabled && first_visible.is_none() {
                            first_visible = Some((row.clone(), *id));
                        }
                    }
                    if let Some(selected) = lb_ref.selected_row() {
                        if !selected.is_visible() {
                            if let Some((first_row, first_id)) = first_visible {
                                ens_ref(first_id);
                                lb_ref.select_row(Some(&first_row));
                                st_ref.set_visible_child_name(first_id);
                            }
                        }
                    }
                });
                dlg.present(Some(&win));
            }
        });

        // Connect About dialog
        let win_weak_about = window.downgrade();
        info_btn.connect_clicked(move |_| {
            if let Some(win) = win_weak_about.upgrade() {
                let about = AboutDialog::builder()
                    .application_name("Mithrandir")
                    .application_icon("io.github.antux912012.Mithrandir")
                    .developer_name("Antonio De Gaetano")
                    .developers(vec!["Antonio De Gaetano <https://github.com/Antux912012>".to_string()])
                    .copyright("© 2026 Antonio De Gaetano")
                    .version(env!("CARGO_PKG_VERSION"))
                    .comments("Native GNU/Linux System Optimizer, Cache Cleaner, Elrond Vulkan AI Assistant, Desktop/Distro Tuner & Kernel/Power Manager in Rust (GTK4 & Libadwaita).")
                    .website("https://antux912012.github.io")
                    .issue_url("https://github.com/Antux912012/mithrandir/issues")
                    .support_url("https://github.com/Antux912012/mithrandir/discussions")
                    .license_type(gtk4::License::Gpl30Only)
                    .build();
                about.add_link("Personal Website & Portfolio", "https://antux912012.github.io");
                about.add_link("Developer GitHub Profile (@Antux912012)", "https://github.com/Antux912012");
                about.add_link("Mithrandir Repository on GitHub", "https://github.com/Antux912012/mithrandir");
                about.add_link("Imladris Scientific Studio (Middle-Earth Suite)", "https://github.com/Antux912012/imladris");
                about.add_link("Belfalas Presentation Studio (Middle-Earth Suite)", "https://github.com/Antux912012/Belfalas");
                about.add_link("Imladris on Web (Middle-Earth Suite)", "https://github.com/Antux912012/imladris-on-web");
                about.add_link("Debian CachyOS Kernel Updater", "https://github.com/Antux912012/debian-cachy-os-kernel-updater");
                about.add_link("Flatpak Package (FlatPark)", "https://flatpark.org/apps/io.github.antux912012.Mithrandir/");
                about.add_link("Snap Store (Snapcraft.io)", "https://snapcraft.io/mithrandir");
                about.add_credit_section(
                    Some("Middle-Earth Suite & Sister Projects"),
                    &[
                        "Imladris — Native GTK4 Scientific Studio for Quarto, R, Python & Jupyter",
                        "Belfalas — Dedicated GTK4 Visual, Markdown & Beamer Presentation Studio",
                        "Imladris on Web — Collaborative Browser Workbench",
                        "Debian CachyOS Kernel Updater — Automated CachyOS Kernel Builder & Signer",
                    ],
                );
                about.present(Some(&win));
            }
        });

        // Handle window close request: respect keep_in_background preference
        window.connect_close_request(move |w| {
            if AppSettings::get().keep_in_background {
                w.set_visible(false);
                gtk4::glib::Propagation::Stop
            } else {
                if let Some(app) = w.application() {
                    app.quit();
                }
                gtk4::glib::Propagation::Proceed
            }
        });

        if let Ok(capture_dir) = std::env::var("MITHRANDIR_CAPTURE_DIR") {
            use gtk4::gdk::prelude::TextureExt;
            use gtk4::gsk::prelude::GskRendererExt;
            use std::cell::Cell;
            use std::path::PathBuf;
            use std::time::Duration;

            let out_dir = PathBuf::from(capture_dir);
            let _ = std::fs::create_dir_all(&out_dir);

            if std::env::var("MITHRANDIR_CAPTURE_RAIL").is_ok() {
                let step = Rc::new(Cell::new(0usize));
                let win_cap = window.clone();
                let btn_cap = sidebar_toggle_btn.clone();
                gtk4::glib::timeout_add_local(Duration::from_millis(700), move || {
                    let idx = step.get();
                    if idx == 0 {
                        btn_cap.emit_clicked();
                        let w_ref = win_cap.clone().upcast::<gtk4::Widget>();
                        let out = out_dir.join("rail-collapsed.png");
                        gtk4::glib::timeout_add_local_once(Duration::from_millis(400), move || {
                            let paintable = gtk4::WidgetPaintable::new(Some(&w_ref));
                            let snap = gtk4::Snapshot::new();
                            gtk4::gdk::prelude::PaintableExt::snapshot(
                                &paintable,
                                &snap,
                                w_ref.width().max(1) as f64,
                                w_ref.height().max(1) as f64,
                            );
                            if let Some(node) = snap.to_node() {
                                if let Some(renderer) = w_ref.native().and_then(|n| n.renderer()) {
                                    let _ = renderer.render_texture(&node, None).save_to_png(out);
                                }
                            }
                        });
                        step.set(1);
                        gtk4::glib::ControlFlow::Continue
                    } else if idx == 1 {
                        btn_cap.emit_clicked();
                        let w_ref = win_cap.clone().upcast::<gtk4::Widget>();
                        let out = out_dir.join("rail-expanded.png");
                        let win_quit = win_cap.clone();
                        gtk4::glib::timeout_add_local_once(Duration::from_millis(400), move || {
                            let paintable = gtk4::WidgetPaintable::new(Some(&w_ref));
                            let snap = gtk4::Snapshot::new();
                            gtk4::gdk::prelude::PaintableExt::snapshot(
                                &paintable,
                                &snap,
                                w_ref.width().max(1) as f64,
                                w_ref.height().max(1) as f64,
                            );
                            if let Some(node) = snap.to_node() {
                                if let Some(renderer) = w_ref.native().and_then(|n| n.renderer()) {
                                    let _ = renderer.render_texture(&node, None).save_to_png(out);
                                }
                            }
                            if let Some(app) = win_quit.application() {
                                app.quit();
                            }
                        });
                        gtk4::glib::ControlFlow::Break
                    } else {
                        gtk4::glib::ControlFlow::Break
                    }
                });
                return window;
            }

            let pages: Vec<(&'static str, &'static str)> = vec![
                ("dashboard", "01-dashboard.png"),
                ("kernel_power", "02-kernel-power.png"),
                ("cleaner", "03-cleaner.png"),
                ("uninstaller", "04-uninstaller.png"),
                ("ai", "06-ai-optimizer.png"),
            ];

            let step = Rc::new(Cell::new(0usize));
            let win_cap = window.clone();
            let lb_cap = list_box.clone();
            let nav_cap = nav_items_rc.clone();

            gtk4::glib::timeout_add_local(Duration::from_millis(900), move || {
                let idx = step.get();

                if idx < pages.len() {
                    let (tab_id, file_name) = pages[idx];
                    if let Some((row, _, _, _)) = nav_cap.iter().find(|(_, id, _, _)| *id == tab_id) {
                        lb_cap.select_row(Some(row));
                    }
                    let w_ref = win_cap.clone().upcast::<gtk4::Widget>();
                    let fname = file_name.to_string();
                    let out_dir_inner = out_dir.clone();
                    gtk4::glib::timeout_add_local_once(Duration::from_millis(600), move || {
                        let paintable = gtk4::WidgetPaintable::new(Some(&w_ref));
                        let snap = gtk4::Snapshot::new();
                        let width = w_ref.width().max(1) as f64;
                        let height = w_ref.height().max(1) as f64;
                        gtk4::gdk::prelude::PaintableExt::snapshot(&paintable, &snap, width, height);
                        if let Some(node) = snap.to_node() {
                            if let Some(renderer) = w_ref.native().and_then(|n| n.renderer()) {
                                let tex = renderer.render_texture(&node, None);
                                let _ = tex.save_to_png(out_dir_inner.join(fname));
                            }
                        }
                    });
                    step.set(idx + 1);
                    gtk4::glib::ControlFlow::Continue
                } else {
                    let dlg = PreferencesDialog::build(&win_cap, || {});
                    dlg.present(Some(&win_cap));
                    let dlg_w = dlg.clone().upcast::<gtk4::Widget>();
                    let out_dir_pref = out_dir.clone();
                    let win_quit = win_cap.clone();
                    gtk4::glib::timeout_add_local_once(Duration::from_millis(400), move || {
                        let paintable = gtk4::WidgetPaintable::new(Some(&dlg_w));
                        let snap = gtk4::Snapshot::new();
                        let width = dlg_w.width().max(1) as f64;
                        let height = dlg_w.height().max(1) as f64;
                        gtk4::gdk::prelude::PaintableExt::snapshot(&paintable, &snap, width, height);
                        if let Some(node) = snap.to_node() {
                            if let Some(renderer) = dlg_w.native().and_then(|n| n.renderer()) {
                                let tex = renderer.render_texture(&node, None);
                                let _ = tex.save_to_png(out_dir_pref.join("07-preferences.png"));
                            }
                        }
                        dlg.close();
                        if let Some(app) = win_quit.application() {
                            app.quit();
                        }
                    });
                    gtk4::glib::ControlFlow::Break
                }
            });
        }

        window
    }
}
