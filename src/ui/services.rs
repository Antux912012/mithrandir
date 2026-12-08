use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Image, ListBox, Orientation, ScrolledWindow, SearchEntry,
};
use libadwaita as adw;
use adw::prelude::*;
use adw::{ActionRow, Clamp, PreferencesGroup, Toast, ToastOverlay};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;
use crate::backend::services::{ServiceInfo, ServiceManager};

pub struct ServicesPage;

impl ServicesPage {
    pub fn build(toast_overlay: Option<ToastOverlay>) -> ScrolledWindow {
        let scrolled = ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .build();

        let root_box = GtkBox::builder()
            .orientation(Orientation::Vertical)
            .spacing(24)
            .margin_top(24)
            .margin_bottom(24)
            .margin_start(24)
            .margin_end(24)
            .build();

        let header_box = GtkBox::builder()
            .orientation(Orientation::Horizontal)
            .spacing(12)
            .halign(Align::End)
            .build();

        let search_entry = SearchEntry::builder()
            .placeholder_text("Search systemd services...")
            .hexpand(true)
            .build();

        let refresh_btn = Button::builder()
            .label("Refresh Services")
            .build();

        header_box.append(&search_entry);
        header_box.append(&refresh_btn);
        root_box.append(&header_box);

        let group = PreferencesGroup::builder()
            .title("System Services")
            .description("Monitor and manage systemd services on the host system")
            .build();

        let list_box = ListBox::builder()
            .css_classes(vec!["boxed-list"])
            .selection_mode(gtk4::SelectionMode::None)
            .build();
        group.add(&list_box);
        root_box.append(&group);

        let boot_group = PreferencesGroup::builder()
            .title("Systemd Boot Profiler (systemd-analyze)")
            .description("Firmware, kernel, userspace boot time and slowest initialization units")
            .build();
        let boot_time_row = ActionRow::builder()
            .title("Boot Time Breakdown")
            .subtitle("Analyzing boot sequence...")
            .use_markup(false)
            .build();
        boot_group.add(&boot_time_row);
        root_box.append(&boot_group);

        {
            let (tx_b, rx_b) = async_channel::unbounded();
            std::thread::spawn(move || {
                let _ = tx_b.send_blocking(crate::backend::yast_admin::YastAdminManager::profile_boot());
            });
            let bg = boot_group.clone();
            let btr = boot_time_row.clone();
            glib::MainContext::default().spawn_local(async move {
                if let Ok(prof) = rx_b.recv().await {
                    btr.set_subtitle(&prof.time_summary);
                    for (unit, dur) in prof.slowest_units.into_iter().take(12) {
                        let u_row = ActionRow::builder()
                            .title(&unit)
                            .subtitle(&format!("Startup duration: {}", dur))
                            .use_markup(false)
                            .build();
                        bg.add(&u_row);
                    }
                }
            });
        }

        let clamp = Clamp::builder()
            .maximum_size(880)
            .child(&root_box)
            .build();
        scrolled.set_child(Some(&clamp));

        let all_services: Rc<RefCell<Vec<ServiceInfo>>> = Rc::new(RefCell::new(Vec::new()));
        let filter_text: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
        let populate_self_rc: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));

        let populate: Rc<dyn Fn()> = {
            let list_box = list_box.clone();
            let all_services = all_services.clone();
            let filter_text = filter_text.clone();
            let populate_self_rc = populate_self_rc.clone();

            Rc::new(move || {
                while let Some(child) = list_box.first_child() {
                    list_box.remove(&child);
                }

                let query = filter_text.borrow().to_lowercase();
                let services = all_services.borrow();

                let mut count = 0;
                for s in services.iter() {
                    if !query.is_empty() {
                        let unit_match = s.unit.to_lowercase().contains(&query);
                        let desc_match = s.description.to_lowercase().contains(&query);
                        if !unit_match && !desc_match {
                            continue;
                        }
                    }

                    if count >= 80 {
                        break;
                    }
                    count += 1;

                    let row = ActionRow::builder()
                        .title(&s.unit)
                        .subtitle(format!("{} [{}]", s.description, s.active))
                        .use_markup(false)
                        .build();

                    let icon_name = if s.is_running {
                        "emblem-default-symbolic"
                    } else {
                        "action-unavailable-symbolic"
                    };
                    let img = Image::from_icon_name(icon_name);
                    img.set_pixel_size(18);
                    row.add_prefix(&img);

                    let toggle_btn = Button::builder()
                        .label(if s.is_running { "Stop" } else { "Start" })
                        .css_classes(if s.is_running {
                            vec!["destructive-action"]
                        } else {
                            vec!["suggested-action"]
                        })
                        .valign(Align::Center)
                        .build();

                    let unit_str = s.unit.clone();
                    let is_running = s.is_running;
                    let all_services_toggle = all_services.clone();
                    let populate_toggle = populate_self_rc.clone();
                    let toast_toggle = toast_overlay.clone();
                    toggle_btn.connect_clicked(move |b| {
                        b.set_sensitive(false);
                        b.set_label(if is_running { "Stopping..." } else { "Starting..." });
                        let action = if is_running { "stop" } else { "start" };
                        let unit_run = unit_str.clone();
                        let (tx, rx) = async_channel::unbounded();
                        std::thread::spawn(move || {
                            let res = ServiceManager::manage_service(&unit_run, action);
                            let updated = ServiceManager::list_services();
                            let _ = tx.send_blocking((res, updated));
                        });
                        let all_s = all_services_toggle.clone();
                        let pop_rc = populate_toggle.clone();
                        let toast_ref = toast_toggle.clone();
                        glib::MainContext::default().spawn_local(async move {
                            if let Ok((res, updated)) = rx.recv().await {
                                if let Err(e) = res {
                                    if let Some(ref overlay) = toast_ref {
                                        overlay.add_toast(Toast::new(&format!("Service action failed: {}", e)));
                                    }
                                }
                                *all_s.borrow_mut() = updated;
                                if let Some(ref f) = *pop_rc.borrow() {
                                    f();
                                }
                            }
                        });
                    });

                    row.add_suffix(&toggle_btn);
                    list_box.append(&row);
                }
            })
        };
        *populate_self_rc.borrow_mut() = Some(populate.clone());

        let refresh_data = {
            let all_services = all_services.clone();
            let populate = populate.clone();
            let refresh_btn = refresh_btn.clone();

            move || {
                refresh_btn.set_sensitive(false);
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    let s = ServiceManager::list_services();
                    let _ = tx.send(s);
                });

                let all_services_inner = all_services.clone();
                let populate_inner = populate.clone();
                let ref_btn = refresh_btn.clone();

                glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
                    if let Ok(services) = rx.try_recv() {
                        *all_services_inner.borrow_mut() = services;
                        populate_inner();
                        ref_btn.set_sensitive(true);
                        glib::ControlFlow::Break
                    } else {
                        glib::ControlFlow::Continue
                    }
                });
            }
        };

        let filter_clone = filter_text.clone();
        let populate_clone = populate.clone();
        search_entry.connect_search_changed(move |e| {
            *filter_clone.borrow_mut() = e.text().to_string();
            populate_clone();
        });

        let ref_clone = refresh_data.clone();
        refresh_btn.connect_clicked(move |_| {
            ref_clone();
        });

        refresh_data();

        scrolled
    }
}
