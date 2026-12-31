use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, CheckButton, Label, Orientation, ScrolledWindow};
use libadwaita as adw;
use adw::prelude::*;
use adw::{ActionRow, Clamp, PreferencesGroup};
use std::cell::RefCell;
use std::rc::Rc;
use crate::backend::cleaner::CleanerEngine;

struct CleanerRowWidgets {
    cat_id: String,
    check: CheckButton,
    size_label: Label,
}

pub struct CleanerPage;

impl CleanerPage {
    pub fn build() -> ScrolledWindow {
        Self::build_with_toast(None)
    }

    pub fn build_with_toast(toast_overlay: Option<adw::ToastOverlay>) -> ScrolledWindow {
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

        // Top Action Buttons
        let btn_box = GtkBox::builder()
            .orientation(Orientation::Horizontal)
            .spacing(12)
            .halign(Align::End)
            .build();

        let scan_btn = Button::builder()
            .label("Scan System")
            .css_classes(vec!["suggested-action"])
            .build();

        let clean_btn = Button::builder()
            .label("Clean Selected")
            .css_classes(vec!["destructive-action"])
            .sensitive(false)
            .build();

        let undo_btn = Button::builder()
            .label("Undo Last Clean")
            .tooltip_text("Restore files from the latest quarantine batch")
            .build();

        btn_box.append(&undo_btn);
        btn_box.append(&scan_btn);
        btn_box.append(&clean_btn);
        root_box.append(&btn_box);

        let toast_undo = toast_overlay.clone();
        undo_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            btn.set_label("Restoring...");
            let (tx, rx) = async_channel::unbounded::<Result<usize, String>>();
            std::thread::spawn(move || {
                let _ = tx.send_blocking(CleanerEngine::undo_last_quarantine());
            });
            let btn_inner = btn.clone();
            let toast_inner = toast_undo.clone();
            glib::MainContext::default().spawn_local(async move {
                if let Ok(res) = rx.recv().await {
                    btn_inner.set_sensitive(true);
                    btn_inner.set_label("Undo Last Clean");
                    let msg = match res {
                        Ok(n) => format!("Restored {n} file(s) from quarantine."),
                        Err(e) => format!("Undo unavailable: {e}"),
                    };
                    if let Some(ref ov) = toast_inner {
                        ov.add_toast(adw::Toast::new(&msg));
                    }
                    crate::backend::indicator::NotificationManager::send_notification(
                        "Mithrandir Cleaner",
                        &msg,
                    );
                }
            });
        });

        // Group
        let group = PreferencesGroup::builder()
            .title("Cleaning Categories")
            .description("Select items to scan and safely clean across System, Flatpaks, and Snaps")
            .build();
        root_box.append(&group);

        let initial_cats = CleanerEngine::get_category_definitions();
        let rows_state: Rc<RefCell<Vec<CleanerRowWidgets>>> = Rc::new(RefCell::new(Vec::new()));
        let has_scanned = Rc::new(std::cell::Cell::new(false));

        for cat in &initial_cats {
            let subtitle_text = format!("{}\nPath: {}", cat.description, cat.path.display());
            let row = ActionRow::builder()
                .title(gtk4::glib::markup_escape_text(&cat.name))
                .subtitle(gtk4::glib::markup_escape_text(&subtitle_text))
                .build();

            let check = CheckButton::builder()
                .active(false)
                .valign(Align::Center)
                .build();
            row.add_prefix(&check);

            let c_btn_toggle = clean_btn.clone();
            let r_state_toggle = rows_state.clone();
            let scanned_toggle = has_scanned.clone();
            check.connect_toggled(move |_| {
                let any_checked = r_state_toggle.borrow().iter().any(|r| r.check.is_active());
                c_btn_toggle.set_sensitive(scanned_toggle.get() && any_checked);
            });

            let size_label = Label::builder()
                .label("Not scanned")
                .css_classes(vec!["dim-label"])
                .valign(Align::Center)
                .build();
            row.add_suffix(&size_label);

            group.add(&row);

            rows_state.borrow_mut().push(CleanerRowWidgets {
                cat_id: cat.id.clone(),
                check,
                size_label,
            });
        }

        // Scan button action
        let scan_btn_clone = scan_btn.clone();
        let clean_btn_clone = clean_btn.clone();
        let rows_state_clone = rows_state.clone();
        let has_scanned_clone = has_scanned.clone();

        scan_btn.connect_clicked(move |_| {
            scan_btn_clone.set_sensitive(false);
            scan_btn_clone.set_label("Scanning...");

            let (tx, rx) = async_channel::unbounded::<Vec<crate::backend::cleaner::CleanCategory>>();
            let s_btn = scan_btn_clone.clone();
            let c_btn = clean_btn_clone.clone();
            let r_state = rows_state_clone.clone();
            let scanned_done = has_scanned_clone.clone();

            glib::MainContext::default().spawn_local(async move {
                if let Ok(results) = rx.recv().await {
                    s_btn.set_sensitive(true);
                    s_btn.set_label("Scan System");
                    scanned_done.set(true);
                    let any_checked = r_state.borrow().iter().any(|r| r.check.is_active());
                    c_btn.set_sensitive(any_checked);

                    let rows = r_state.borrow();
                    for r in rows.iter() {
                        if let Some(cat) = results.iter().find(|c| c.id == r.cat_id) {
                            r.size_label.set_label(&format!("{:.1} MB ({} files)", cat.size_mb, cat.file_count));
                        }
                    }
                }
            });

            std::thread::spawn(move || {
                let scanned = CleanerEngine::get_categories();
                let _ = tx.send_blocking(scanned);
            });
        });

        // Clean button action
        let clean_btn_for_clean = clean_btn.clone();
        let rows_state_for_clean = rows_state.clone();

        clean_btn.connect_clicked(move |_| {
            clean_btn_for_clean.set_sensitive(false);
            clean_btn_for_clean.set_label("Cleaning...");

            let selected_ids: Vec<String> = rows_state_for_clean
                .borrow()
                .iter()
                .filter(|r| r.check.is_active())
                .map(|r| r.cat_id.clone())
                .collect();

            let (tx, rx) = async_channel::unbounded::<(f64, Vec<String>, Vec<String>)>();
            let c_btn = clean_btn_for_clean.clone();
            let r_state = rows_state_for_clean.clone();
            let toast_clean = toast_overlay.clone();

            glib::MainContext::default().spawn_local(async move {
                if let Ok((freed, cleaned_ids, errors)) = rx.recv().await {
                    c_btn.set_sensitive(false);
                    c_btn.set_label("Clean Selected");

                    let rows = r_state.borrow();
                    for r in rows.iter() {
                        if cleaned_ids.contains(&r.cat_id) {
                            r.size_label.set_label("Cleaned (0 MB)");
                        } else if r.check.is_active() {
                            r.size_label.set_label("Skipped / Failed");
                        }
                    }
                    let summary = if errors.is_empty() {
                        format!("Freed {:.1} MB of system clutter.", freed)
                    } else {
                        format!("Freed {:.1} MB. Errors: {}", freed, errors.join("; "))
                    };
                    if let Some(ref ov) = toast_clean {
                        ov.add_toast(adw::Toast::new(&summary));
                    }
                    crate::backend::indicator::NotificationManager::send_notification(
                        "Clean Complete",
                        &summary,
                    );
                }
            });

            std::thread::spawn(move || {
                let mut freed_mb = 0.0;
                let mut cleaned_ids = Vec::new();
                let mut errors = Vec::new();
                for id in selected_ids {
                    match CleanerEngine::clean_category_checked(&id) {
                        Ok(res) => {
                            freed_mb += res.freed_mb;
                            cleaned_ids.push(id);
                        }
                        Err(e) => errors.push(e),
                    }
                }
                let _ = tx.send_blocking((freed_mb, cleaned_ids, errors));
            });
        });

        let clamp = Clamp::builder()
            .maximum_size(840)
            .child(&root_box)
            .build();

        scrolled.set_child(Some(&clamp));
        scrolled
    }
}
