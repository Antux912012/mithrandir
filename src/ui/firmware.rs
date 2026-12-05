use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Button, Image, ScrolledWindow};
use libadwaita as adw;
use adw::prelude::*;
use adw::{ActionRow, AlertDialog, PreferencesGroup, PreferencesPage, ResponseAppearance, Toast, ToastOverlay};
use std::cell::RefCell;
use std::rc::Rc;

use crate::backend::firmware::{FirmwareDevice, FirmwareManager, FirmwareUpdate};

pub struct FirmwarePage;

impl FirmwarePage {
    pub fn build(toast_overlay: Option<ToastOverlay>) -> ScrolledWindow {
        let scroller = ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .kinetic_scrolling(true)
            .build();

        let page = PreferencesPage::new();
        let toast_rc = Rc::new(toast_overlay);
        let has_fwupd = FirmwareManager::is_fwupd_available();

        // 1. Firmware & UEFI Actions
        let actions_group = PreferencesGroup::builder()
            .title("Firmware Updates (fwupd) &amp; UEFI")
            .description("Check LVFS firmware updates and reboot directly into BIOS / UEFI Firmware Setup")
            .build();

        let refresh_row = ActionRow::builder()
            .title("LVFS Firmware Metadata")
            .subtitle(if has_fwupd {
                "Refresh firmware update metadata from Linux Vendor Firmware Service"
            } else {
                "fwupdmgr not installed on this system"
            })
            .use_markup(false)
            .build();
        refresh_row.add_prefix(&Image::from_icon_name("view-refresh-symbolic"));

        let refresh_btn = Button::builder()
            .label("Refresh &amp; Scan")
            .valign(Align::Center)
            .sensitive(has_fwupd)
            .build();
        refresh_row.add_suffix(&refresh_btn);
        actions_group.add(&refresh_row);

        let update_row = ActionRow::builder()
            .title("Install Available Firmware Updates")
            .subtitle("Applies pending fwupd capsule updates safely")
            .build();
        update_row.add_prefix(&Image::from_icon_name("application-x-firmware-symbolic"));

        let install_btn = Button::builder()
            .label("Install Updates")
            .css_classes(vec!["suggested-action"])
            .valign(Align::Center)
            .sensitive(has_fwupd)
            .build();
        update_row.add_suffix(&install_btn);
        actions_group.add(&update_row);

        let uefi_row = ActionRow::builder()
            .title("BIOS / UEFI Firmware Setup")
            .subtitle("Restart the computer directly into the system UEFI / BIOS configuration screen")
            .build();
        uefi_row.add_prefix(&Image::from_icon_name("system-run-symbolic"));

        let uefi_btn = Button::builder()
            .label("Restart to BIOS / UEFI")
            .css_classes(vec!["destructive-action"])
            .valign(Align::Center)
            .build();
        uefi_row.add_suffix(&uefi_btn);
        actions_group.add(&uefi_row);
        page.add(&actions_group);

        // 2. Available Updates Group
        let updates_group = PreferencesGroup::builder()
            .title("Available Firmware Updates")
            .description("Pending LVFS updates for detected hardware")
            .build();
        let update_rows: Rc<RefCell<Vec<ActionRow>>> = Rc::new(RefCell::new(Vec::new()));
        page.add(&updates_group);

        // 3. Detected Devices Group
        let devices_group = PreferencesGroup::builder()
            .title("Firmware-Capable Devices")
            .description("Hardware devices tracked by fwupd")
            .build();
        let device_rows: Rc<RefCell<Vec<ActionRow>>> = Rc::new(RefCell::new(Vec::new()));
        page.add(&devices_group);

        let load_fwupd = {
            let updates_group = updates_group.clone();
            let devices_group = devices_group.clone();
            let update_rows = update_rows.clone();
            let device_rows = device_rows.clone();

            move || {
                for r in update_rows.borrow_mut().drain(..) {
                    updates_group.remove(&r);
                }
                for r in device_rows.borrow_mut().drain(..) {
                    devices_group.remove(&r);
                }

                if !has_fwupd {
                    let row = ActionRow::builder()
                        .title("fwupdmgr unavailable")
                        .subtitle("Install fwupd to manage system and peripheral firmware updates")
                        .build();
                    updates_group.add(&row);
                    update_rows.borrow_mut().push(row);
                    return;
                }

                let (tx, rx) = async_channel::unbounded::<(Vec<FirmwareUpdate>, Vec<FirmwareDevice>)>();
                std::thread::spawn(move || {
                    let upds = FirmwareManager::list_updates();
                    let devs = FirmwareManager::list_devices();
                    let _ = tx.send_blocking((upds, devs));
                });

                let ug = updates_group.clone();
                let dg = devices_group.clone();
                let ur = update_rows.clone();
                let dr = device_rows.clone();

                glib::MainContext::default().spawn_local(async move {
                    if let Ok((upds, devs)) = rx.recv().await {
                        if upds.is_empty() {
                            let row = ActionRow::builder()
                                .title("All firmware is up to date")
                                .subtitle("No pending fwupd updates found")
                                .build();
                            ug.add(&row);
                            ur.borrow_mut().push(row);
                        } else {
                            for u in upds {
                                let row = ActionRow::builder()
                                    .title(format!("{} ({} -> {})", u.device_name, u.current_version, u.new_version))
                                    .subtitle(&u.summary)
                                    .use_markup(false)
                                    .build();
                                ug.add(&row);
                                ur.borrow_mut().push(row);
                            }
                        }

                        for d in devs {
                            let state = if d.needs_reboot {
                                "Reboot required"
                            } else if d.updatable {
                                "Updatable"
                            } else {
                                "Read-only"
                            };
                            let row = ActionRow::builder()
                                .title(format!("{} — v{}", d.name, d.version))
                                .subtitle(format!("Vendor: {}  |  Status: {}", d.vendor, state))
                                .use_markup(false)
                                .build();
                            dg.add(&row);
                            dr.borrow_mut().push(row);
                        }
                    }
                });
            }
        };

        {
            let load_cap = load_fwupd.clone();
            let toast_inner = toast_rc.clone();
            refresh_btn.connect_clicked(move |btn| {
                btn.set_sensitive(false);
                btn.set_label("Refreshing...");
                let (tx, rx) = async_channel::unbounded::<Result<String, String>>();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(FirmwareManager::refresh_metadata());
                });
                let load_done = load_cap.clone();
                let toast_done = toast_inner.clone();
                let btn_done = btn.clone();
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        btn_done.set_sensitive(true);
                        btn_done.set_label("Refresh & Scan");
                        match res {
                            Ok(msg) => {
                                load_done();
                                if let Some(ref ov) = *toast_done {
                                    ov.add_toast(Toast::new(&msg));
                                }
                            }
                            Err(err) => {
                                if let Some(ref ov) = *toast_done {
                                    ov.add_toast(Toast::new(&err));
                                }
                            }
                        }
                    }
                });
            });
        }

        {
            let load_cap = load_fwupd.clone();
            let toast_inner = toast_rc.clone();
            install_btn.connect_clicked(move |btn| {
                btn.set_sensitive(false);
                btn.set_label("Updating...");
                let (tx, rx) = async_channel::unbounded::<Result<String, String>>();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(FirmwareManager::install_updates());
                });
                let load_done = load_cap.clone();
                let toast_done = toast_inner.clone();
                let btn_done = btn.clone();
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        btn_done.set_sensitive(true);
                        btn_done.set_label("Install Updates");
                        match res {
                            Ok(msg) => {
                                load_done();
                                if let Some(ref ov) = *toast_done {
                                    ov.add_toast(Toast::new(&msg));
                                }
                            }
                            Err(err) => {
                                if let Some(ref ov) = *toast_done {
                                    ov.add_toast(Toast::new(&err));
                                }
                            }
                        }
                    }
                });
            });
        }

        {
            let toast_inner = toast_rc.clone();
            uefi_btn.connect_clicked(move |btn| {
                let dlg = AlertDialog::builder()
                    .heading("Restart to BIOS / UEFI Setup?")
                    .body("Your computer will reboot immediately into the UEFI/BIOS firmware configuration menu. Save any open work before continuing.")
                    .build();
                dlg.add_response("cancel", "Cancel");
                dlg.add_response("reboot", "Restart Now");
                dlg.set_response_appearance("reboot", ResponseAppearance::Destructive);
                dlg.set_default_response(Some("cancel"));
                dlg.set_close_response("cancel");

                let toast_confirm = toast_inner.clone();
                dlg.connect_response(None, move |_, resp| {
                    if resp == "reboot" {
                        if let Err(err) = FirmwareManager::reboot_to_uefi() {
                            if let Some(ref ov) = *toast_confirm {
                                ov.add_toast(Toast::new(&err));
                            }
                        }
                    }
                });
                dlg.present(Some(btn));
            });
        }

        load_fwupd();
        scroller.set_child(Some(&page));
        scroller
    }
}
