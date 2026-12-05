use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Align, Button, Image, ScrolledWindow};
use libadwaita as adw;
use adw::prelude::*;
use adw::{ActionRow, PreferencesGroup, PreferencesPage, SwitchRow, Toast, ToastOverlay};
use std::cell::Cell;
use std::rc::Rc;

use crate::backend::gaming::GamingOptimizer;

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
        let tools = GamingOptimizer::tool_status();

        // 1. Gaming Environment Summary & One-Click Profile
        let summary_group = PreferencesGroup::builder()
            .title("Gaming Environment &amp; Quick Profile")
            .description("Optimize Linux kernel, CPU power, GameMode, and GPU shader caches for gaming")
            .build();

        let tools_row = ActionRow::builder()
            .title("Detected Gaming Stack")
            .subtitle(format!(
                "GameMode: {}  |  MangoHud: {}  |  Gamescope: {}  |  Steam: {}",
                if tools.gamemoded { "Installed" } else { "Missing" },
                if tools.mangohud { "Installed" } else { "Missing" },
                if tools.gamescope { "Installed" } else { "Missing" },
                if tools.steam { "Installed" } else { "Missing" }
            ))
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
            .build();
        apply_all_row.add_suffix(&apply_all_btn);
        summary_group.add(&apply_all_row);
        page.add(&summary_group);

        // 2. Selectable Gaming Optimizations
        let opts_group = PreferencesGroup::builder()
            .title("Selectable Gaming Optimizations")
            .description("Toggle individual performance and compatibility tweaks")
            .build();

        let switches: Rc<Vec<(String, SwitchRow, Rc<Cell<bool>>)>> = {
            let mut list = Vec::new();
            for item in GamingOptimizer::list_optimizations() {
                let sw = SwitchRow::builder()
                    .title(item.title.as_str())
                    .subtitle(glib::markup_escape_text(&item.subtitle).as_str())
                    .active(item.is_applied)
                    .sensitive(item.available)
                    .build();

                let guard = Rc::new(Cell::new(false));
                let opt_id = item.id.clone();
                let toast_inner = toast_rc.clone();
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

                opts_group.add(&sw);
                list.push((item.id, sw, guard));
            }
            Rc::new(list)
        };

        {
            let switches_cap = switches.clone();
            let toast_inner = toast_rc.clone();
            apply_all_btn.connect_clicked(move |_| {
                let mut applied = 0usize;
                for (id, sw, guard) in switches_cap.iter() {
                    if sw.is_sensitive() && !sw.is_active() {
                        if GamingOptimizer::set_optimization(id, true).is_ok() {
                            guard.set(true);
                            sw.set_active(true);
                            guard.set(false);
                            applied += 1;
                        }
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

        page.add(&opts_group);
        scroller.set_child(Some(&page));
        scroller
    }
}
