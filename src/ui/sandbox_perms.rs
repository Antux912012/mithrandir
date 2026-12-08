use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DropDown, Label, Orientation, PolicyType, ScrolledWindow,
    StringList,
};
use libadwaita as adw;
use adw::prelude::*;
use adw::{ActionRow, Clamp, PreferencesGroup, PreferencesPage, SwitchRow, Toast, ToastOverlay};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::backend::sandbox_perms::{FlatpakAppPerm, SandboxPermManager, SnapPlugPerm};

pub struct SandboxPermsPage;

impl SandboxPermsPage {
    pub fn build(toast_overlay: Option<ToastOverlay>) -> ScrolledWindow {
        let scroller = ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .hscrollbar_policy(PolicyType::Never)
            .build();

        let page = PreferencesPage::new();
        let toast_rc = Rc::new(toast_overlay);

        // ---------------------------------------------------------
        // Flatpak Permissions (Flatseal-style)
        // ---------------------------------------------------------
        let fp_group = PreferencesGroup::builder()
            .title("Flatpak Permissions (Flatseal)")
            .description("Manage per-application sandbox overrides via `flatpak override --user`")
            .build();

        let refresh_btn = Button::builder()
            .label("Refresh Apps & Plugs")
            .css_classes(vec!["flat"])
            .build();
        fp_group.set_header_suffix(Some(&refresh_btn));

        let app_dropdown = DropDown::builder().valign(Align::Center).build();
        let app_row = ActionRow::builder()
            .title("Application")
            .subtitle("Select an installed Flatpak application")
            .build();
        app_row.add_suffix(&app_dropdown);
        fp_group.add(&app_row);

        let reset_btn = Button::builder()
            .label("Reset Overrides")
            .css_classes(vec!["destructive-action", "flat"])
            .valign(Align::Center)
            .build();
        let reset_row = ActionRow::builder()
            .title("Restore Manifest Defaults")
            .subtitle("Clears all user permission overrides for the selected app")
            .build();
        reset_row.add_suffix(&reset_btn);
        fp_group.add(&reset_row);

        let perm_defs: &[(&str, &str, &str)] = &[
            ("network", "Network Access", "Allow outbound/inbound network sockets (share=network)"),
            ("ipc", "IPC Namespace", "Share IPC memory with host/X11 (share=ipc)"),
            ("wayland", "Wayland Windowing", "Native Wayland display socket"),
            ("x11", "X11 / XWayland", "Legacy X11 display socket access"),
            ("pulseaudio", "PulseAudio / PipeWire Audio", "Audio playback & capture socket"),
            ("dri", "GPU Acceleration (DRI)", "Hardware OpenGL/Vulkan rendering (/dev/dri)"),
            ("devices_all", "All Devices (/dev)", "Webcams, USB hardware, gamepads (device=all)"),
            ("home", "Home Folder (~)", "Read/write access to entire home directory"),
            ("host", "Host Filesystem (/)", "Broad read/write host access (use sparingly)"),
            ("xdg_videos", "Videos Folder (xdg-videos)", "Access ~/Videos"),
            ("xdg_documents", "Documents Folder (xdg-documents)", "Access ~/Documents"),
            ("xdg_download", "Downloads Folder (xdg-download)", "Access ~/Downloads"),
        ];

        let fp_switches: Rc<Vec<(&'static str, SwitchRow)>> = Rc::new(
            perm_defs
                .iter()
                .map(|&(key, title, sub)| {
                    let row = SwitchRow::builder().title(title).subtitle(sub).build();
                    fp_group.add(&row);
                    (key, row)
                })
                .collect(),
        );
        page.add(&fp_group);

        // ---------------------------------------------------------
        // Snap Interface Permissions
        // ---------------------------------------------------------
        let snap_group = PreferencesGroup::builder()
            .title("Snap Interface Permissions")
            .description("Connect or disconnect strict-confinement Snap plugs (requires administrator privileges)")
            .build();
        let snap_list_box = GtkBox::new(Orientation::Vertical, 6);
        snap_group.add(&snap_list_box);
        page.add(&snap_group);

        let clamp = Clamp::builder().maximum_size(860).child(&page).build();
        scroller.set_child(Some(&clamp));

        let fp_apps: Rc<RefCell<Vec<FlatpakAppPerm>>> = Rc::new(RefCell::new(Vec::new()));
        let guard_ui = Rc::new(Cell::new(false));

        let sync_switches = {
            let fp_apps = fp_apps.clone();
            let fp_switches = fp_switches.clone();
            let guard_ui = guard_ui.clone();
            move |idx: u32| {
                guard_ui.set(true);
                let apps = fp_apps.borrow();
                if let Some(app) = apps.get(idx as usize) {
                    for (key, row) in fp_switches.iter() {
                        row.set_sensitive(true);
                        let val = match *key {
                            "network" => app.network,
                            "ipc" => app.ipc,
                            "wayland" => app.wayland,
                            "x11" => app.x11,
                            "pulseaudio" => app.pulseaudio,
                            "dri" => app.dri,
                            "devices_all" => app.devices_all,
                            "home" => app.home,
                            "host" => app.host,
                            "xdg_videos" => app.xdg_videos,
                            "xdg_documents" => app.xdg_documents,
                            "xdg_download" => app.xdg_download,
                            _ => false,
                        };
                        row.set_active(val);
                    }
                } else {
                    for (_, row) in fp_switches.iter() {
                        row.set_active(false);
                        row.set_sensitive(false);
                    }
                }
                guard_ui.set(false);
            }
        };

        let reload_all: Rc<dyn Fn()> = {
            let fp_apps = fp_apps.clone();
            let app_dropdown = app_dropdown.clone();
            let sync_switches = sync_switches.clone();
            let snap_list_box = snap_list_box.clone();
            let toast_rc = toast_rc.clone();
            let guard_ui = guard_ui.clone();
            let refresh_btn = refresh_btn.clone();
            Rc::new(move || {
                refresh_btn.set_sensitive(false);
                let (tx, rx) = async_channel::unbounded::<(Vec<FlatpakAppPerm>, Vec<SnapPlugPerm>)>();
                std::thread::spawn(move || {
                    let apps = SandboxPermManager::list_flatpak_apps();
                    let plugs = SandboxPermManager::list_snap_plugs();
                    let _ = tx.send_blocking((apps, plugs));
                });

                let fp_apps = fp_apps.clone();
                let app_dropdown = app_dropdown.clone();
                let sync_switches = sync_switches.clone();
                let snap_list_box = snap_list_box.clone();
                let toast_rc = toast_rc.clone();
                let guard_ui = guard_ui.clone();
                let refresh_btn = refresh_btn.clone();

                glib::MainContext::default().spawn_local(async move {
                    if let Ok((apps, plugs)) = rx.recv().await {
                        refresh_btn.set_sensitive(true);
                        guard_ui.set(true);
                        let labels: Vec<String> = apps
                            .iter()
                            .map(|a| format!("{} ({})", a.name, a.app_id))
                            .collect();
                        let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
                        app_dropdown.set_model(Some(&StringList::new(&label_refs)));
                        *fp_apps.borrow_mut() = apps;
                        if !fp_apps.borrow().is_empty() {
                            app_dropdown.set_selected(0);
                        }
                        guard_ui.set(false);
                        sync_switches(app_dropdown.selected());

                        while let Some(child) = snap_list_box.first_child() {
                            snap_list_box.remove(&child);
                        }
                        if plugs.is_empty() {
                            let empty = Label::new(Some("No Snap plugs detected (snapd not installed or no snaps present)."));
                            empty.add_css_class("dim-label");
                            empty.set_halign(Align::Start);
                            snap_list_box.append(&empty);
                        } else {
                            for p in plugs {
                                let row = SwitchRow::builder()
                                    .title(&p.plug)
                                    .subtitle(&format!("Interface: {}  •  Slot: {}", p.interface, p.slot))
                                    .active(p.connected)
                                    .build();
                                let plug_ref = p.plug.clone();
                                let toast_inner = toast_rc.clone();
                                let guard_snap = Rc::new(Cell::new(false));
                                let guard_snap_c = guard_snap.clone();
                                row.connect_active_notify(move |r| {
                                    if guard_snap_c.get() {
                                        return;
                                    }
                                    let want = r.is_active();
                                    let pr = plug_ref.clone();
                                    let row_c = r.clone();
                                    let t_c = toast_inner.clone();
                                    let g_c = guard_snap_c.clone();
                                    r.set_sensitive(false);
                                    let (tx, rx) = async_channel::unbounded();
                                    std::thread::spawn(move || {
                                        let _ = tx.send_blocking(SandboxPermManager::toggle_snap_plug(&pr, want));
                                    });
                                    glib::MainContext::default().spawn_local(async move {
                                        if let Ok(res) = rx.recv().await {
                                            row_c.set_sensitive(true);
                                            match res {
                                                Ok(()) => {
                                                    if let Some(ref o) = *t_c {
                                                        o.add_toast(Toast::new(if want {
                                                            "Snap plug connected"
                                                        } else {
                                                            "Snap plug disconnected"
                                                        }));
                                                    }
                                                }
                                                Err(e) => {
                                                    g_c.set(true);
                                                    row_c.set_active(!want);
                                                    g_c.set(false);
                                                    if let Some(ref o) = *t_c {
                                                        o.add_toast(Toast::new(&e));
                                                    }
                                                }
                                            }
                                        }
                                    });
                                });
                                snap_list_box.append(&row);
                            }
                        }
                    }
                });
            })
        };

        {
            let sync_switches = sync_switches.clone();
            let guard_ui = guard_ui.clone();
            app_dropdown.connect_selected_notify(move |dd| {
                if !guard_ui.get() {
                    sync_switches(dd.selected());
                }
            });
        }

        for &(key, ref row) in fp_switches.iter() {
            let fp_apps = fp_apps.clone();
            let app_dropdown = app_dropdown.clone();
            let guard_ui = guard_ui.clone();
            let toast_rc = toast_rc.clone();
            let perm_key = key.to_string();
            row.connect_active_notify(move |r| {
                if guard_ui.get() {
                    return;
                }
                let idx = app_dropdown.selected() as usize;
                let Some(app_id) = fp_apps.borrow().get(idx).map(|a| a.app_id.clone()) else {
                    return;
                };
                let want = r.is_active();
                let pk = perm_key.clone();
                let row_c = r.clone();
                let guard_c = guard_ui.clone();
                let toast_c = toast_rc.clone();
                let apps_c = fp_apps.clone();
                r.set_sensitive(false);
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(SandboxPermManager::set_flatpak_perm(&app_id, &pk, want));
                });
                let pk_ui = perm_key.clone();
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        row_c.set_sensitive(true);
                        match res {
                            Ok(()) => {
                                if let Some(app) = apps_c.borrow_mut().get_mut(idx) {
                                    match pk_ui.as_str() {
                                        "network" => app.network = want,
                                        "ipc" => app.ipc = want,
                                        "wayland" => app.wayland = want,
                                        "x11" => app.x11 = want,
                                        "pulseaudio" => app.pulseaudio = want,
                                        "dri" => app.dri = want,
                                        "devices_all" => app.devices_all = want,
                                        "home" => app.home = want,
                                        "host" => app.host = want,
                                        "xdg_videos" => app.xdg_videos = want,
                                        "xdg_documents" => app.xdg_documents = want,
                                        "xdg_download" => app.xdg_download = want,
                                        _ => {}
                                    }
                                }
                            }
                            Err(e) => {
                                guard_c.set(true);
                                row_c.set_active(!want);
                                guard_c.set(false);
                                if let Some(ref o) = *toast_c {
                                    o.add_toast(Toast::new(&e));
                                }
                            }
                        }
                    }
                });
            });
        }

        {
            let fp_apps = fp_apps.clone();
            let app_dropdown = app_dropdown.clone();
            let reload_all = reload_all.clone();
            let toast_rc = toast_rc.clone();
            reset_btn.connect_clicked(move |b| {
                let idx = app_dropdown.selected() as usize;
                let Some(app_id) = fp_apps.borrow().get(idx).map(|a| a.app_id.clone()) else {
                    return;
                };
                b.set_sensitive(false);
                let b_c = b.clone();
                let r_c = reload_all.clone();
                let t_c = toast_rc.clone();
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(SandboxPermManager::reset_flatpak_perms(&app_id));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        b_c.set_sensitive(true);
                        match res {
                            Ok(()) => {
                                if let Some(ref o) = *t_c {
                                    o.add_toast(Toast::new("Flatpak permissions reset to manifest defaults"));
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

        let reload_btn = reload_all.clone();
        refresh_btn.connect_clicked(move |_| reload_btn());
        reload_all();

        scroller
    }
}
