use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Button, Image, ScrolledWindow};
use libadwaita as adw;
use adw::prelude::*;
use adw::{ActionRow, PreferencesGroup, PreferencesPage, SwitchRow, Toast, ToastOverlay};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::backend::gaming::{GamingOptimization, GamingOptimizer, GamingToolStatus};

pub struct GamingPage;

impl GamingPage {
    pub fn build(toast_overlay: Option<ToastOverlay>) -> ScrolledWindow {
        let scroller = ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .kinetic_scrolling(true)
            .build();

        let page = PreferencesPage::new();
        let toast_rc = Rc::new(toast_overlay);

        // 1. Gaming Environment Summary & One-Click Profile
        let summary_group = PreferencesGroup::builder()
            .title("Gaming Environment &amp; Quick Profile")
            .description("Optimize Linux kernel, CPU power, GameMode, and GPU shader caches for gaming")
            .build();

        let tools_row = ActionRow::builder()
            .title("Detected Gaming Stack")
            .subtitle("Scanning GameMode, MangoHud, Gamescope, and Steam...")
            .use_markup(false)
            .build();
        tools_row.add_prefix(&Image::from_icon_name("applications-games-symbolic"));
        summary_group.add(&tools_row);

        let apply_all_row = ActionRow::builder()
            .title("Apply All Recommended Gaming Tweaks")
            .subtitle("Activates all available kernel, power, and shader cache optimizations at once")
            .build();
        let apply_all_btn = Button::builder()
            .label("Optimize for Gaming")
            .css_classes(vec!["suggested-action"])
            .valign(Align::Center)
            .sensitive(false)
            .build();
        apply_all_row.add_suffix(&apply_all_btn);
        summary_group.add(&apply_all_row);
        page.add(&summary_group);

        // 2. Selectable Gaming Optimizations
        let opts_group = PreferencesGroup::builder()
            .title("Selectable Gaming Optimizations")
            .description("Toggle individual performance and compatibility tweaks")
            .build();
        page.add(&opts_group);

        let switches: Rc<RefCell<Vec<(String, SwitchRow, Rc<Cell<bool>>)>>> =
            Rc::new(RefCell::new(Vec::new()));

        let (tx, rx) = async_channel::unbounded::<(GamingToolStatus, Vec<GamingOptimization>)>();
        std::thread::spawn(move || {
            let tools = GamingOptimizer::tool_status();
            let items = GamingOptimizer::list_optimizations();
            let _ = tx.send_blocking((tools, items));
        });

        let tools_row_cap = tools_row.clone();
        let opts_group_cap = opts_group.clone();
        let switches_cap = switches.clone();
        let apply_btn_cap = apply_all_btn.clone();
        let toast_load = toast_rc.clone();

        glib::MainContext::default().spawn_local(async move {
            if let Ok((tools, items)) = rx.recv().await {
                tools_row_cap.set_subtitle(&format!(
                    "GameMode: {}  |  MangoHud: {}  |  Gamescope: {}  |  Steam: {}",
                    if tools.gamemoded { "Installed" } else { "Missing" },
                    if tools.mangohud { "Installed" } else { "Missing" },
                    if tools.gamescope { "Installed" } else { "Missing" },
                    if tools.steam { "Installed" } else { "Missing" }
                ));

                for item in items {
                    let sw = SwitchRow::builder()
                        .title(glib::markup_escape_text(&item.title).as_str())
                        .subtitle(glib::markup_escape_text(&item.subtitle).as_str())
                        .active(item.is_applied)
                        .sensitive(item.available)
                        .build();

                    let guard = Rc::new(Cell::new(false));
                    let opt_id = item.id.clone();
                    let toast_inner = toast_load.clone();
                    let guard_cap = guard.clone();

                    sw.connect_active_notify(move |row| {
                        if guard_cap.get() {
                            return;
                        }
                        let desired = row.is_active();
                        match GamingOptimizer::set_optimization(&opt_id, desired) {
                            Ok(msg) => {
                                if let Some(ref ov) = *toast_inner {
                                    ov.add_toast(Toast::new(&msg));
                                }
                            }
                            Err(err) => {
                                guard_cap.set(true);
                                row.set_active(!desired);
                                guard_cap.set(false);
                                if let Some(ref ov) = *toast_inner {
                                    ov.add_toast(Toast::new(&err));
                                }
                            }
                        }
                    });

                    opts_group_cap.add(&sw);
                    switches_cap.borrow_mut().push((item.id, sw, guard));
                }
                apply_btn_cap.set_sensitive(true);
            }
        });

        {
            let switches_cap = switches.clone();
            let toast_inner = toast_rc.clone();
            apply_all_btn.connect_clicked(move |_| {
                let mut applied = 0usize;
                for (id, sw, guard) in switches_cap.borrow().iter() {
                    if sw.is_sensitive() && !sw.is_active() && GamingOptimizer::set_optimization(id, true).is_ok() {
                        guard.set(true);
                        sw.set_active(true);
                        guard.set(false);
                        applied += 1;
                    }
                }
                if let Some(ref ov) = *toast_inner {
                    let msg = if applied > 0 {
                        format!("Applied {} gaming optimization(s)", applied)
                    } else {
                        "All available gaming optimizations are already active".to_string()
                    };
                    ov.add_toast(Toast::new(&msg));
                }
            });
        }

        scroller.set_child(Some(&page));
        scroller
    }
}
