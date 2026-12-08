use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, FlowBox, ListBox, Orientation, ScrolledWindow, SearchEntry,
    SelectionMode, ToggleButton,
};
use libadwaita as adw;
use adw::prelude::*;
use adw::{ActionRow, Clamp, PreferencesGroup};
use std::cell::RefCell;
use std::rc::Rc;
use crate::backend::packages::{PackageItem, PackageManager};

pub struct UninstallerPage;

impl UninstallerPage {
    pub fn build() -> ScrolledWindow {
        let scrolled = ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .build();

        let root_box = GtkBox::builder()
            .orientation(Orientation::Vertical)
            .spacing(20)
            .margin_top(24)
            .margin_bottom(24)
            .margin_start(24)
            .margin_end(24)
            .build();

        // Filter Pills: Native, Flatpak, Snap, pip, uv, Conda, npm, Containers
        let filter_bar = FlowBox::builder()
            .selection_mode(SelectionMode::None)
            .row_spacing(8)
            .column_spacing(8)
            .halign(Align::Center)
            .max_children_per_line(8)
            .build();

        let btn_native = ToggleButton::builder().label("Native System").active(true).css_classes(vec!["pill"]).build();
        let btn_flatpak = ToggleButton::builder().label("Flatpak").group(&btn_native).css_classes(vec!["pill"]).build();
        let btn_snap = ToggleButton::builder().label("Snap").group(&btn_native).css_classes(vec!["pill"]).build();
        let btn_python = ToggleButton::builder().label("pip").group(&btn_native).css_classes(vec!["pill"]).build();
        let btn_uv = ToggleButton::builder().label("uv Tools").group(&btn_native).css_classes(vec!["pill"]).build();
        let btn_conda = ToggleButton::builder().label("Conda").group(&btn_native).css_classes(vec!["pill"]).build();
        let btn_npm = ToggleButton::builder().label("npm").group(&btn_native).css_classes(vec!["pill"]).build();
        let btn_container = ToggleButton::builder().label("Podman / Docker").group(&btn_native).css_classes(vec!["pill"]).build();

        for btn in [
            &btn_native,
            &btn_flatpak,
            &btn_snap,
            &btn_python,
            &btn_uv,
            &btn_conda,
            &btn_npm,
            &btn_container,
        ] {
            filter_bar.insert(btn, -1);
        }
        root_box.append(&filter_bar);

        // Search
        let search_entry = SearchEntry::builder()
            .placeholder_text("Search installed software...")
            .build();
        root_box.append(&search_entry);

        let group = PreferencesGroup::builder()
            .title("Installed Packages")
            .description("Select applications and packages to uninstall")
            .build();

        let list_box = ListBox::builder()
            .css_classes(vec!["boxed-list"])
            .selection_mode(gtk4::SelectionMode::None)
            .build();
        group.add(&list_box);
        root_box.append(&group);

        let clamp = Clamp::builder()
            .maximum_size(920)
            .child(&root_box)
            .build();
        scrolled.set_child(Some(&clamp));

        let current_type = Rc::new(RefCell::new("native".to_string()));
        let packages_cache: Rc<RefCell<Vec<PackageItem>>> = Rc::new(RefCell::new(Vec::new()));
        let search_filter = Rc::new(RefCell::new(String::new()));

        let populate = {
            let list_box = list_box.clone();
            let packages_cache = packages_cache.clone();
            let search_filter = search_filter.clone();

            move || {
                while let Some(child) = list_box.first_child() {
                    list_box.remove(&child);
                }

                let query = search_filter.borrow().to_lowercase();
                let pkgs = packages_cache.borrow();

                let mut count = 0;
                for p in pkgs.iter() {
                    if !query.is_empty() {
                        let match_name = p.name.to_lowercase().contains(&query);
                        let match_desc = p.description.to_lowercase().contains(&query);
                        if !match_name && !match_desc {
                            continue;
                        }
                    }

                    if count >= 100 {
                        break;
                    }
                    count += 1;

                    let row = ActionRow::builder()
                        .title(&p.name)
                        .subtitle(format!("v{} | {} | {}", p.version, p.size_str, p.description))
                        .use_markup(false)
                        .build();

                    let uninst_btn = Button::builder()
                        .label("Uninstall")
                        .css_classes(vec!["destructive-action"])
                        .valign(Align::Center)
                        .build();

                    let pkg_item = p.clone();
                    let row_inner = row.clone();
                    let list_inner = list_box.clone();
                    let cache_inner = packages_cache.clone();

                    uninst_btn.connect_clicked(move |b| {
                        let dialog = adw::AlertDialog::builder()
                            .heading("Uninstall Package?")
                            .body(&format!(
                                "Remove '{}' ({}) from your system?",
                                pkg_item.name, pkg_item.pkg_type
                            ))
                            .build();
                        dialog.add_response("cancel", "Cancel");
                        dialog.add_response("remove", "Uninstall");
                        dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
                        dialog.set_default_response(Some("cancel"));
                        dialog.set_close_response("cancel");

                        let p_clone = pkg_item.clone();
                        let r_inner = row_inner.clone();
                        let l_inner = list_inner.clone();
                        let c_inner = cache_inner.clone();
                        let b_inner = b.clone();
                        dialog.connect_response(None, move |_, resp| {
                            if resp != "remove" {
                                return;
                            }
                            b_inner.set_sensitive(false);
                            b_inner.set_label("Removing...");
                            let p_run = p_clone.clone();
                            let r_run = r_inner.clone();
                            let l_run = l_inner.clone();
                            let c_run = c_inner.clone();
                            let b_run = b_inner.clone();

                            let (tx, rx) = async_channel::unbounded();
                            std::thread::spawn(move || {
                                let res = PackageManager::uninstall_package(&p_run);
                                let _ = tx.send_blocking((res, p_run.name));
                            });

                            glib::MainContext::default().spawn_local(async move {
                                if let Ok((res, removed_name)) = rx.recv().await {
                                    match res {
                                        Ok(_) => {
                                            c_run.borrow_mut().retain(|item| item.name != removed_name);
                                            l_run.remove(&r_run);
                                        }
                                        Err(e) => {
                                            b_run.set_sensitive(true);
                                            b_run.set_label("Uninstall");
                                            crate::backend::indicator::NotificationManager::send_notification(
                                                "Uninstall Failed",
                                                &e,
                                            );
                                        }
                                    }
                                }
                            });
                        });
                        dialog.present(Some(b));
                    });

                    row.add_suffix(&uninst_btn);
                    list_box.append(&row);
                }
            }
        };

        let load_type = {
            let current_type = current_type.clone();
            let packages_cache = packages_cache.clone();
            let populate = populate.clone();

            move |pkg_type: &str| {
                *current_type.borrow_mut() = pkg_type.to_string();
                let p_type = pkg_type.to_string();

                let (tx, rx) = async_channel::unbounded::<Vec<PackageItem>>();
                let p_cache = packages_cache.clone();
                let pop = populate.clone();

                glib::MainContext::default().spawn_local(async move {
                    if let Ok(items) = rx.recv().await {
                        *p_cache.borrow_mut() = items;
                        pop();
                    }
                });

                std::thread::spawn(move || {
                    let items = PackageManager::list_packages(&p_type);
                    let _ = tx.send_blocking(items);
                });
            }
        };

        // Connect mutually exclusive radio pills
        for (btn, pkg_type) in [
            (&btn_native, "native"),
            (&btn_flatpak, "flatpak"),
            (&btn_snap, "snap"),
            (&btn_python, "python"),
            (&btn_uv, "uv"),
            (&btn_conda, "conda"),
            (&btn_npm, "npm"),
            (&btn_container, "container"),
        ] {
            let lt = load_type.clone();
            btn.connect_toggled(move |b| {
                if b.is_active() {
                    lt(pkg_type);
                }
            });
        }

        let search_clone = search_filter.clone();
        let pop_clone = populate.clone();
        search_entry.connect_search_changed(move |e| {
            *search_clone.borrow_mut() = e.text().to_string();
            pop_clone();
        });

        // Initial load
        load_type("native");

        scrolled
    }
}
