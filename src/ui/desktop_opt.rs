use gtk4::glib;
use gtk4::{Image, ScrolledWindow};
use libadwaita as adw;
use adw::prelude::*;
use adw::{ActionRow, PreferencesGroup, PreferencesPage, SwitchRow, Toast, ToastOverlay};
use std::cell::Cell;
use std::rc::Rc;

use crate::backend::desktop_opt::{DesktopEnv, DesktopOptimizer, OptimizationItem};
use crate::os_info::detect_os;

pub struct DesktopOptPage;

impl DesktopOptPage {
    pub fn build(toast_overlay: Option<ToastOverlay>) -> ScrolledWindow {
        let scroller = ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .kinetic_scrolling(true)
            .build();

        let page = PreferencesPage::new();
        let toast_rc = Rc::new(toast_overlay);
        let de = DesktopEnv::detect();
        let os = detect_os();
        let is_ubuntu = DesktopOptimizer::is_ubuntu_like();

        // Environment Header Group
        let env_group = PreferencesGroup::builder()
            .title("Detected Environment")
            .description("Tailored optimizations for GNOME, KDE Plasma, and Ubuntu / Ubuntu-like distributions")
            .build();

        let env_row = ActionRow::builder()
            .title(format!("Desktop: {}  |  Distro: {}", de.label(), os.pretty_name))
            .subtitle(if is_ubuntu {
                "Ubuntu / Ubuntu-like family detected — APT, Snap, and desktop sysctl tuning enabled"
            } else {
                "Non-Ubuntu distro detected — Desktop Environment optimizations remain available"
            })
            .use_markup(false)
            .build();
        env_row.add_prefix(&Image::from_icon_name("preferences-system-symbolic"));
        env_group.add(&env_row);
        page.add(&env_group);

        let gnome_group = PreferencesGroup::builder()
            .title("GNOME Optimizations")
            .description(if de == DesktopEnv::Gnome {
                "Active GNOME session detected"
            } else {
                "GNOME session not currently active"
            })
            .build();
        let kde_group = PreferencesGroup::builder()
            .title("KDE Plasma Optimizations")
            .description(if de == DesktopEnv::Kde {
                "Active KDE Plasma session detected"
            } else {
                "KDE Plasma session not currently active"
            })
            .build();
        let ubuntu_group = PreferencesGroup::builder()
            .title("Ubuntu &amp; Ubuntu-Like Optimizations")
            .description(if is_ubuntu {
                "Active Ubuntu-family distribution detected"
            } else {
                "Ubuntu-family distribution not detected"
            })
            .build();
        let kernel_group = PreferencesGroup::builder()
            .title("Memory, Kernel &amp; Experimental Platform Optimizations")
            .description("Distro-agnostic ZRAM/MGLRU memory tuning and experimental ARM64 controls")
            .build();
        let is_mobile = DesktopOptimizer::is_mobile_system();
        let mobile_group = PreferencesGroup::builder()
            .title("GNU/Linux Mobile Optimizations")
            .description(if is_mobile {
                "Mobile Linux environment detected (Nura OS / postmarketOS / Ubuntu Touch / Mobian / Droidian / PureOS)"
            } else {
                "Mobile Linux environment not detected"
            })
            .build();

        page.add(&gnome_group);
        page.add(&kde_group);
        page.add(&ubuntu_group);
        page.add(&mobile_group);
        page.add(&kernel_group);

        // Probe gsettings / kreadconfig / systemctl off the main thread
        let (tx, rx) = async_channel::unbounded::<Vec<OptimizationItem>>();
        std::thread::spawn(move || {
            let _ = tx.send_blocking(DesktopOptimizer::list_optimizations());
        });

        let gg = gnome_group.clone();
        let kg = kde_group.clone();
        let ug = ubuntu_group.clone();
        let mg = mobile_group.clone();
        let kerg = kernel_group.clone();
        glib::MainContext::default().spawn_local(async move {
            if let Ok(items) = rx.recv().await {
                for item in items {
                    let sw = SwitchRow::builder()
                        .title(glib::markup_escape_text(&item.title).as_str())
                        .subtitle(glib::markup_escape_text(&item.subtitle).as_str())
                        .active(item.is_applied)
                        .sensitive(item.applicable)
                        .build();

                    let guard = Rc::new(Cell::new(false));
                    let opt_id = item.id.clone();
                    let toast_inner = toast_rc.clone();

                    sw.connect_active_notify(move |row| {
                        if guard.get() {
                            return;
                        }
                        let desired = row.is_active();
                        match DesktopOptimizer::set_optimization(&opt_id, desired) {
                            Ok(msg) => {
                                if let Some(ref ov) = *toast_inner {
                                    ov.add_toast(Toast::new(&msg));
                                }
                            }
                            Err(err) => {
                                guard.set(true);
                                row.set_active(!desired);
                                guard.set(false);
                                if let Some(ref ov) = *toast_inner {
                                    ov.add_toast(Toast::new(&err));
                                }
                            }
                        }
                    });

                    match item.category.as_str() {
                        "gnome" => gg.add(&sw),
                        "kde" => kg.add(&sw),
                        "mobile" => mg.add(&sw),
                        "kernel" => kerg.add(&sw),
                        _ => ug.add(&sw),
                    }
                }
            }
        });

        scroller.set_child(Some(&page));
        scroller
    }
}
