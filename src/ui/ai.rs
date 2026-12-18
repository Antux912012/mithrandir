use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Entry, FlowBox, Frame, Image, Orientation, ProgressBar,
    ScrolledWindow, SelectionMode, TextView, WrapMode,
};
use libadwaita as adw;
use adw::prelude::*;
use adw::{ActionRow, Clamp, ComboRow, ExpanderRow, PasswordEntryRow, PreferencesGroup, Toast, ToastOverlay};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;
use crate::ai::{
    AIClient, AIOptimizerEngine, AiAgentRole, AiEngineManager, AiTaskStatus, ChatMessage,
    ElrondComputeMode, ElrondEngineController, ElrondHardwareProbe, LocalAgentBridge,
    LocalServerDetector, SafetyGuard,
};
use crate::backend::host_bridge::HostBridge;
use crate::backend::settings::AppSettings;

fn provider_info_from_index(idx: u32) -> (&'static str, &'static str, &'static str) {
    match idx {
        0 => ("antigravity", "agent://antigravity", "antigravity-local"),
        1 => ("openclaude", "agent://openclaude", "claude-session"),
        2 => ("pi-agent", "agent://pi-agent", "pi-session"),
        3 => ("codex", "agent://codex", "codex-session"),
        4 => ("cursor", "agent://cursor", "cursor-agent"),
        5 => ("lmstudio", "http://localhost:1234/v1", "nemotron"),
        6 => ("ollama", "http://localhost:11434/v1", "nemotron"),
        7 => ("llamacpp", "http://localhost:8080/v1", "default"),
        8 => ("elrond", "http://127.0.0.1:8081/v1", "local-gguf"),
        9 => ("openai", "https://api.openai.com/v1", "gpt-4o-mini"),
        10 => ("claude", "https://api.anthropic.com/v1", "claude-3-7-sonnet-latest"),
        11 => ("gemini", "https://generativelanguage.googleapis.com/v1beta", "gemini-2.0-flash"),
        _ => ("custom", "http://localhost:8000/v1", "default"),
    }
}

fn provider_index_from_id(id: &str) -> u32 {
    match id {
        "antigravity" => 0,
        "openclaude" => 1,
        "pi-agent" => 2,
        "codex" => 3,
        "cursor" => 4,
        "lmstudio" => 5,
        "ollama" => 6,
        "llamacpp" => 7,
        "elrond" => 8,
        "openai" => 9,
        "claude" => 10,
        "gemini" => 11,
        "custom" => 12,
        _ => 9,
    }
}

fn execute_ai_fix_command(cmd: &str) -> Result<(i32, String, String), String> {
    let (needs_elevation, bin, args) = SafetyGuard::parse_allowlisted_command(cmd)
        .map_err(|reason| format!("Blocked by SafetyGuard: {}", reason))?;

    let resolved_bin = if bin == "mithrandir"
        && !HostBridge::is_flatpak()
        && std::path::Path::new("/usr/bin/mithrandir").is_file()
    {
        "/usr/bin/mithrandir".to_string()
    } else {
        bin
    };

    if needs_elevation {
        let mut argv: Vec<&str> = Vec::with_capacity(args.len() + 1);
        argv.push(&resolved_bin);
        for a in &args {
            argv.push(a.as_str());
        }
        HostBridge::run_privileged(&argv)
    } else {
        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        HostBridge::run_command(&resolved_bin, &arg_refs)
    }
}

fn confirm_and_run_ai_command(
    parent_widget: &impl IsA<gtk4::Widget>,
    cmd: String,
    on_start: impl FnOnce() + 'static,
    on_finish: impl FnOnce(Result<(i32, String, String), String>) + 'static,
) {
    let parsed = match SafetyGuard::parse_allowlisted_command(&cmd) {
        Ok(p) => p,
        Err(reason) => {
            on_finish(Err(format!("Blocked by SafetyGuard: {}", reason)));
            return;
        }
    };

    let is_privileged = parsed.0;
    let heading = if is_privileged {
        "Confirm Privileged Command Execution"
    } else {
        "Confirm AI Command Execution"
    };
    let body = if is_privileged {
        format!(
            "This AI-proposed command requests administrator (root) privileges via pkexec:\n\n{}\n\nOnly proceed if you understand and trust this command.",
            cmd.trim()
        )
    } else {
        format!(
            "Execute the following AI-proposed command?\n\n{}",
            cmd.trim()
        )
    };

    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body(&body)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("execute", "Execute");
    dialog.set_response_appearance("execute", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let on_start_cell = std::rc::Rc::new(std::cell::RefCell::new(Some(on_start)));
    let on_finish_cell = std::rc::Rc::new(std::cell::RefCell::new(Some(on_finish)));

    dialog.connect_response(None, move |_, response| {
        if response != "execute" {
            return;
        }
        if let Some(f) = on_start_cell.borrow_mut().take() {
            f();
        }
        let cmd_run = cmd.clone();
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || {
            let res = execute_ai_fix_command(&cmd_run);
            let _ = tx.send_blocking(res);
        });
        let on_finish_c = on_finish_cell.clone();
        glib::MainContext::default().spawn_local(async move {
            if let Ok(res) = rx.recv().await {
                if let Some(f) = on_finish_c.borrow_mut().take() {
                    f(res);
                }
            }
        });
    });

    dialog.present(Some(parent_widget));
}

pub struct AIPage;

impl AIPage {
    pub fn build(toast_overlay: Option<ToastOverlay>) -> ScrolledWindow {
        let scroller = ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .kinetic_scrolling(true)
            .build();

        let root_box = GtkBox::builder()
            .orientation(Orientation::Vertical)
            .spacing(20)
            .margin_top(24)
            .margin_bottom(24)
            .margin_start(24)
            .margin_end(24)
            .build();

        let toast_rc = Rc::new(toast_overlay);

        // ---------------------------------------------------------
        // 1. One-Click Elrond AI Optimization Triage
        // ---------------------------------------------------------
        let optimizer_group = PreferencesGroup::builder()
            .title("Elrond AI System Optimizer")
            .description("Real-time GNU/Linux tuning and automated diagnostic fixes via Elrond Vulkan llama.cpp, local agents, or model APIs")
            .build();

        let triage_action_row = ActionRow::builder()
            .title("System Health &amp; Performance Triage")
            .subtitle("Analyze kernel schedulers, memory pressure, storage caches, and systemd units")
            .build();
        triage_action_row.add_prefix(&Image::from_icon_name("ai-elrond-symbolic"));

        let run_triage_btn = Button::builder()
            .label("Run AI Optimization Triage")
            .css_classes(vec!["suggested-action"])
            .valign(Align::Center)
            .build();
        triage_action_row.add_suffix(&run_triage_btn);
        optimizer_group.add(&triage_action_row);

        let triage_progress = ProgressBar::builder()
            .pulse_step(0.1)
            .margin_top(8)
            .margin_bottom(8)
            .margin_start(12)
            .margin_end(12)
            .build();
        let triage_progress_row = ActionRow::builder()
            .child(&triage_progress)
            .visible(false)
            .build();
        optimizer_group.add(&triage_progress_row);

        let recs_box = GtkBox::builder()
            .orientation(Orientation::Vertical)
            .spacing(10)
            .margin_top(4)
            .margin_bottom(8)
            .build();
        let recs_row = ActionRow::builder()
            .child(&recs_box)
            .visible(false)
            .build();
        optimizer_group.add(&recs_row);

        root_box.append(&optimizer_group);

        // ---------------------------------------------------------
        // 2. Local Agents & Local Runners Detection
        // ---------------------------------------------------------
        let agents_group = PreferencesGroup::builder()
            .title("Local Coding Agents &amp; Model Servers")
            .description("Automatically bridges to local sessions (Antigravity, OpenClaude, Pi-Agent, Codex) or local runners (LM Studio, Ollama, llama.cpp)")
            .build();

        let agents_expander = ExpanderRow::builder()
            .title("Detected Local Agents & Local Runners")
            .subtitle("Scanning active local sessions and runners...")
            .use_markup(false)
            .build();

        let scan_btn = Button::builder()
            .label("Scan Local Agents")
            .css_classes(vec!["pill"])
            .valign(Align::Center)
            .build();
        agents_expander.add_suffix(&scan_btn);

        agents_group.add(&agents_expander);

        // ---------------------------------------------------------
        // 2b. Elrond Managed Engine (llama.cpp + Vulkan)
        // ---------------------------------------------------------
        let elrond_group = PreferencesGroup::builder()
            .title("Elrond Managed Engine (llama.cpp + Vulkan)")
            .description("Hardware-tiered Vulkan GPU offload with automatic CPU fallback on localhost:8081")
            .build();

        let elrond_hw_row = ActionRow::builder()
            .title("Hardware & Vulkan Acceleration")
            .subtitle("Probing Vulkan GPU and CPU capabilities...")
            .use_markup(false)
            .build();
        elrond_hw_row.add_prefix(&Image::from_icon_name("ai-elrond-symbolic"));

        let probe_hw_btn = Button::builder()
            .label("Probe Vulkan")
            .css_classes(vec!["pill"])
            .valign(Align::Center)
            .build();
        elrond_hw_row.add_suffix(&probe_hw_btn);
        elrond_group.add(&elrond_hw_row);

        let compute_modes = gtk4::StringList::new(&[
            "Auto (Vulkan GPU Preferred)",
            "Force Vulkan GPU",
            "Force CPU Only",
        ]);
        let compute_row = ComboRow::builder()
            .title("Compute Backend")
            .subtitle("Automatically selects Tier 1–4 Vulkan GPU or falls back to CPU")
            .model(&compute_modes)
            .selected(0)
            .build();
        elrond_group.add(&compute_row);

        let gguf_row = ActionRow::builder()
            .title("Local GGUF Model Path")
            .subtitle("Scanning ~/.local/share/elrond/models and ~/models...")
            .build();
        let gguf_entry = Entry::builder()
            .placeholder_text("/path/to/model.gguf")
            .hexpand(true)
            .valign(Align::Center)
            .build();
        gguf_row.add_suffix(&gguf_entry);
        elrond_group.add(&gguf_row);

        let engine_ctrl_row = ActionRow::builder()
            .title("Elrond llama-server Status")
            .subtitle(if ElrondEngineController::is_running() {
                "Running on http://127.0.0.1:8081/v1"
            } else {
                "Checking llama-server binary..."
            })
            .build();
        let engine_toggle_btn = Button::builder()
            .label(if ElrondEngineController::is_running() {
                "Stop Engine"
            } else {
                "Start Elrond Engine"
            })
            .css_classes(vec!["suggested-action"])
            .valign(Align::Center)
            .build();
        engine_ctrl_row.add_suffix(&engine_toggle_btn);
        elrond_group.add(&engine_ctrl_row);

        {
            let (tx, rx) = async_channel::unbounded::<(
                crate::ai::ElrondHardwareProbeResult,
                Vec<std::path::PathBuf>,
            )>();
            std::thread::spawn(move || {
                let probe = ElrondHardwareProbe::probe();
                let models = ElrondEngineController::discover_gguf_models();
                let _ = tx.send_blocking((probe, models));
            });

            let hw_row_cap = elrond_hw_row.clone();
            let gguf_row_cap = gguf_row.clone();
            let gguf_entry_cap = gguf_entry.clone();
            let ctrl_row_cap = engine_ctrl_row.clone();
            glib::MainContext::default().spawn_local(async move {
                if let Ok((probe, models)) = rx.recv().await {
                    hw_row_cap.set_subtitle(&probe.summary_badge(ElrondComputeMode::Auto));
                    if models.is_empty() {
                        gguf_row_cap.set_subtitle(
                            "Place .gguf models in ~/.local/share/elrond/models or ~/models",
                        );
                    } else {
                        gguf_row_cap.set_subtitle(&format!(
                            "Detected {} local .gguf model(s)",
                            models.len()
                        ));
                        if gguf_entry_cap.text().trim().is_empty() {
                            if let Some(first) = models.first() {
                                gguf_entry_cap.set_text(&first.to_string_lossy());
                            }
                        }
                    }
                    if !ElrondEngineController::is_running() {
                        ctrl_row_cap.set_subtitle(if probe.llama_binary.is_some() {
                            "Stopped — ready to launch with Vulkan optimization"
                        } else {
                            "llama-server binary not detected in PATH or ~/.local/bin"
                        });
                    }
                }
            });
        }

        {
            let elrond_hw_row = elrond_hw_row.clone();
            let compute_row = compute_row.clone();
            probe_hw_btn.connect_clicked(move |btn| {
                let mode = ElrondComputeMode::from_index(compute_row.selected());
                btn.set_sensitive(false);
                elrond_hw_row.set_subtitle("Probing Vulkan GPU and CPU capabilities...");
                let (tx, rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let res = ElrondHardwareProbe::probe();
                    let _ = tx.send_blocking(res);
                });
                let row_cap = elrond_hw_row.clone();
                let btn_cap = btn.clone();
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        row_cap.set_subtitle(&res.summary_badge(mode));
                    }
                    btn_cap.set_sensitive(true);
                });
            });
        }

        {
            let compute_row = compute_row.clone();
            let gguf_entry = gguf_entry.clone();
            let engine_ctrl_row = engine_ctrl_row.clone();
            let toast_rc = toast_rc.clone();
            engine_toggle_btn.connect_clicked(move |btn| {
                if ElrondEngineController::is_running() {
                    btn.set_sensitive(false);
                    let (tx, rx) = async_channel::bounded(1);
                    std::thread::spawn(move || {
                        ElrondEngineController::stop_managed_server();
                        let _ = tx.send_blocking(());
                    });
                    let row_cap = engine_ctrl_row.clone();
                    let btn_cap = btn.clone();
                    glib::MainContext::default().spawn_local(async move {
                        let _ = rx.recv().await;
                        btn_cap.set_label("Start Elrond Engine");
                        btn_cap.remove_css_class("destructive-action");
                        btn_cap.add_css_class("suggested-action");
                        row_cap.set_subtitle("Stopped");
                        btn_cap.set_sensitive(true);
                    });
                    return;
                }

                let model_path = gguf_entry.text().trim().to_string();
                let mode = ElrondComputeMode::from_index(compute_row.selected());
                btn.set_sensitive(false);
                engine_ctrl_row.set_subtitle("Starting Elrond llama-server...");
                let (tx, rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let res = ElrondEngineController::start_managed_server(&model_path, mode);
                    let _ = tx.send_blocking(res);
                });
                let row_cap = engine_ctrl_row.clone();
                let btn_cap = btn.clone();
                let toast_cap = toast_rc.clone();
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        match res {
                            Ok(msg) => {
                                btn_cap.set_label("Stop Engine");
                                btn_cap.remove_css_class("suggested-action");
                                btn_cap.add_css_class("destructive-action");
                                row_cap.set_subtitle(&msg);
                                if let Some(ref toast_ov) = *toast_cap {
                                    toast_ov.add_toast(Toast::new(&msg));
                                }
                            }
                            Err(err) => {
                                row_cap.set_subtitle(&err);
                                if let Some(ref toast_ov) = *toast_cap {
                                    toast_ov.add_toast(Toast::new(&err));
                                }
                            }
                        }
                    }
                    btn_cap.set_sensitive(true);
                });
            });
        }

        // ---------------------------------------------------------
        // 3. Provider & Model Configuration
        // ---------------------------------------------------------
        let provider_group = PreferencesGroup::builder()
            .title("AI Provider &amp; Model Settings")
            .description("Configure active LLM source (OpenAI, Claude, Gemini, Cursor, LM Studio, Ollama, or Local Agent Session)")
            .build();

        let provider_model = gtk4::StringList::new(&[
            "Google DeepMind Antigravity (Local Agent Session)",
            "OpenClaude (Local Agent Session)",
            "Pi-Agent (Local Agent Session)",
            "Codex (Local Agent Session)",
            "Cursor (IDE / Background Agent)",
            "LM Studio (Local Offline — localhost:1234)",
            "Ollama (Local Offline — localhost:11434)",
            "llama.cpp Server (Local Offline — localhost:8080)",
            "Elrond Managed llama.cpp (Vulkan — localhost:8081)",
            "OpenAI API (Cloud)",
            "Anthropic Claude API (Cloud)",
            "Google Gemini API (Cloud)",
            "Custom OpenAI-Compatible API",
        ]);

        let saved_cfg = AppSettings::get();
        let initial_provider_idx = provider_index_from_id(&saved_cfg.ai_provider);

        let provider_expander = ExpanderRow::builder()
            .title("Configure AI Provider &amp; Model")
            .subtitle(glib::markup_escape_text(&format!("Active: {} ({})", saved_cfg.ai_provider, saved_cfg.ai_model)).as_str())
            .expanded(false)
            .build();
        provider_expander.add_prefix(&Image::from_icon_name("emblem-system-symbolic"));

        let provider_row = ComboRow::builder()
            .title("Active Provider / Source")
            .subtitle("Select inference backend or local agent session")
            .model(&provider_model)
            .selected(initial_provider_idx)
            .build();
        provider_expander.add_row(&provider_row);

        let url_row = ActionRow::builder()
            .title("Endpoint URL / Agent ID")
            .subtitle("API Base URL or Local Agent Protocol")
            .build();
        let url_entry = Entry::builder()
            .text(&saved_cfg.ai_endpoint)
            .hexpand(true)
            .valign(Align::Center)
            .build();
        url_row.add_suffix(&url_entry);
        provider_expander.add_row(&url_row);

        let key_row = PasswordEntryRow::builder()
            .title("API Key (Optional for local agents / local runners)")
            .text(&saved_cfg.ai_api_key)
            .build();
        provider_expander.add_row(&key_row);

        let model_row = ActionRow::builder()
            .title("Model Identifier")
            .subtitle("Model identifier passed in API requests (e.g. gpt-4o, claude-3-7-sonnet, nemotron)")
            .build();
        let model_entry = Entry::builder()
            .text(&saved_cfg.ai_model)
            .hexpand(true)
            .valign(Align::Center)
            .build();
        model_row.add_suffix(&model_entry);
        provider_expander.add_row(&model_row);

        let test_row = ActionRow::builder()
            .title("Connection Diagnostic")
            .subtitle("Verify connectivity with selected provider or local session")
            .build();
        let test_btn = Button::builder()
            .label("Test Connection")
            .valign(Align::Center)
            .build();
        test_row.add_suffix(&test_btn);
        provider_expander.add_row(&test_row);

        provider_group.add(&provider_expander);

        // ---------------------------------------------------------
        // 4. Interactive Linux Assistant
        // ---------------------------------------------------------
        let task_group = PreferencesGroup::builder()
            .title("Interactive Linux Assistant")
            .description("Ask system optimization, kernel tuning, or administration questions")
            .build();

        let prompt_row = ActionRow::builder()
            .title("Optimization or Command Prompt")
            .build();

        let prompt_entry = Entry::builder()
            .placeholder_text("e.g. 'Optimize BORE scheduler' or 'Find files over 100MB'")
            .hexpand(true)
            .valign(Align::Center)
            .build();

        let ask_btn = Button::builder()
            .label("Ask AI")
            .css_classes(vec!["suggested-action"])
            .valign(Align::Center)
            .build();

        prompt_row.add_suffix(&prompt_entry);
        prompt_row.add_suffix(&ask_btn);
        task_group.add(&prompt_row);

        // Quick Optimization Chips (responsive wrapping FlowBox)
        let chips_box = FlowBox::builder()
            .selection_mode(SelectionMode::None)
            .min_children_per_line(2)
            .max_children_per_line(6)
            .row_spacing(6)
            .column_spacing(6)
            .margin_top(6)
            .margin_bottom(8)
            .margin_start(12)
            .margin_end(12)
            .build();

        let chips = [
            ("Tune BORE Scheduler", "How do I optimize the CachyOS BORE scheduler for gaming and responsiveness?"),
            ("Reclaim Standby RAM", "Analyze memory pressure and show safe command to drop caches"),
            ("Triage Failed Services", "Inspect failed systemd services and show safe fix"),
            ("Find Large Files", "Find files exceeding 100MB in my home directory"),
            ("Check Listening Ports", "Display active listening network sockets and ports"),
        ];

        for (label, query) in chips {
            let chip_btn = Button::builder()
                .label(label)
                .css_classes(vec!["pill", "chip-button"])
                .build();

            let pe_c = prompt_entry.clone();
            let q_str = query.to_string();
            chip_btn.connect_clicked(move |_| {
                pe_c.set_text(&q_str);
            });
            chips_box.insert(&chip_btn, -1);
        }
        task_group.add(&ActionRow::builder().child(&chips_box).build());

        let response_view = TextView::builder()
            .editable(false)
            .cursor_visible(false)
            .wrap_mode(WrapMode::Word)
            .monospace(true)
            .height_request(140)
            .build();
        response_view.buffer().set_text(
            "Select an AI provider above and click 'Run AI Optimization Triage' to analyze system diagnostics.",
        );

        let frame = Frame::builder()
            .child(&response_view)
            .margin_start(12)
            .margin_end(12)
            .margin_top(8)
            .margin_bottom(8)
            .build();
        task_group.add(&ActionRow::builder().child(&frame).build());

        let proposed_row = ActionRow::builder()
            .title("Proposed Terminal Fix")
            .subtitle("No command proposed yet")
            .use_markup(false)
            .build();

        let exec_fix_btn = Button::builder()
            .label("Execute Fix")
            .css_classes(vec!["suggested-action"])
            .valign(Align::Center)
            .sensitive(false)
            .build();

        proposed_row.add_suffix(&exec_fix_btn);
        task_group.add(&proposed_row);

        // ---------------------------------------------------------
        // 3b. Orca-Style AI Engine & Profile Manager
        // ---------------------------------------------------------
        let orca_group = PreferencesGroup::builder()
            .title("AI Engine &amp; Profile Orchestrator")
            .description("Manage named AI accounts/profiles, agent roles, Orca runtime bridge, and task history")
            .build();

        let orca_status_row = ActionRow::builder()
            .title("AI Orchestrator Runtime")
            .subtitle("Checking Orca CLI & managed AI profiles...")
            .use_markup(false)
            .build();
        orca_status_row.add_prefix(&Image::from_icon_name("ai-elrond-symbolic"));
        orca_group.add(&orca_status_row);

        let profiles_state = Rc::new(RefCell::new(AiEngineManager::list_profiles()));
        let profile_names: Vec<String> = profiles_state
            .borrow()
            .iter()
            .map(|p| format!("{} ({})", p.name, p.provider))
            .collect();
        let profile_name_refs: Vec<&str> = profile_names.iter().map(|s| s.as_str()).collect();
        let profile_model = gtk4::StringList::new(&profile_name_refs);

        let active_prof_id = AiEngineManager::get_active_profile_id();
        let initial_prof_idx = active_prof_id
            .as_deref()
            .and_then(|id| profiles_state.borrow().iter().position(|p| p.id == id))
            .unwrap_or(0) as u32;

        let profile_combo = ComboRow::builder()
            .title("Active AI Profile / Account")
            .subtitle("Instantly switch between saved provider accounts and local models")
            .model(&profile_model)
            .selected(initial_prof_idx)
            .build();

        let delete_prof_btn = Button::builder()
            .icon_name("user-trash-symbolic")
            .css_classes(vec!["destructive-action", "flat"])
            .tooltip_text("Delete selected AI profile")
            .valign(Align::Center)
            .build();
        profile_combo.add_suffix(&delete_prof_btn);
        orca_group.add(&profile_combo);

        let save_prof_row = ActionRow::builder()
            .title("Save Current Settings as Profile")
            .subtitle("Stores provider, endpoint, model, and API key (0600)")
            .build();
        let save_prof_entry = Entry::builder()
            .placeholder_text("Profile name (e.g. Work Claude)")
            .hexpand(true)
            .valign(Align::Center)
            .build();
        let save_prof_btn = Button::builder()
            .label("Save Profile")
            .css_classes(vec!["pill"])
            .valign(Align::Center)
            .build();
        save_prof_row.add_suffix(&save_prof_entry);
        save_prof_row.add_suffix(&save_prof_btn);
        orca_group.add(&save_prof_row);

        let role_model = gtk4::StringList::new(&[
            "General Assistant",
            "System Diagnostics",
            "Performance & Kernel Tuner",
            "Security & Firewall Auditor",
        ]);
        let role_combo = ComboRow::builder()
            .title("Active Agent Role")
            .subtitle("Sets the specialized system prompt for dispatched AI tasks")
            .model(&role_model)
            .selected(0)
            .build();
        orca_group.add(&role_combo);

        let task_history_exp = ExpanderRow::builder()
            .title("AI Task Dispatch History")
            .subtitle("0 tasks recorded in this session")
            .use_markup(false)
            .build();
        task_history_exp.add_prefix(&Image::from_icon_name("view-list-symbolic"));

        let clear_tasks_btn = Button::builder()
            .label("Clear")
            .css_classes(vec!["flat"])
            .valign(Align::Center)
            .build();
        task_history_exp.add_suffix(&clear_tasks_btn);
        orca_group.add(&task_history_exp);

        root_box.append(&task_group);
        root_box.append(&provider_group);
        root_box.append(&orca_group);
        root_box.append(&agents_group);
        root_box.append(&elrond_group);

        let clamp = Clamp::builder()
            .maximum_size(900)
            .child(&root_box)
            .build();
        scroller.set_child(Some(&clamp));

        // ---------------------------------------------------------
        // Signal Connectors & Logic
        // ---------------------------------------------------------

        // Populate Local Agents & Servers asynchronously so startup never blocks
        let expander_rows: Rc<RefCell<Vec<ActionRow>>> = Rc::new(RefCell::new(Vec::new()));
        let populate_local_status = {
            let ae = agents_expander.clone();
            let rows_rc = expander_rows.clone();
            move || {
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let agents = LocalAgentBridge::detect_agents();
                    let servers = LocalServerDetector::scan_local_servers();
                    let _ = tx.send_blocking((agents, servers));
                });

                let ae_inner = ae.clone();
                let rows_inner = rows_rc.clone();
                glib::MainContext::default().spawn_local(async move {
                    if let Ok((agents, servers)) = rx.recv().await {
                        for old_row in rows_inner.borrow_mut().drain(..) {
                            ae_inner.remove(&old_row);
                        }

                        let mut active_count = 0;

                        for agent in &agents {
                            let r = ActionRow::builder()
                                .title(&agent.name)
                                .subtitle(format!(
                                    "{} | {}",
                                    if agent.installed { "Installed" } else { "Not Found" },
                                    agent.session_info
                                ))
                                .use_markup(false)
                                .build();

                            let icon_name = if agent.session_detected {
                                active_count += 1;
                                "emblem-ok-symbolic"
                            } else if agent.installed {
                                "emblem-default-symbolic"
                            } else {
                                "dialog-information-symbolic"
                            };
                            r.add_prefix(&Image::from_icon_name(icon_name));
                            ae_inner.add_row(&r);
                            rows_inner.borrow_mut().push(r);
                        }

                        for server in &servers {
                            let r = ActionRow::builder()
                                .title(&server.name)
                                .subtitle(format!(
                                    "Port: {} | {} | Models: {}",
                                    server.port,
                                    if server.is_online { "Online" } else { "Offline" },
                                    if server.detected_models.is_empty() {
                                        "None detected".to_string()
                                    } else {
                                        server.detected_models.join(", ")
                                    }
                                ))
                                .use_markup(false)
                                .build();

                            let icon_name = if server.is_online {
                                active_count += 1;
                                "emblem-ok-symbolic"
                            } else {
                                "dialog-information-symbolic"
                            };
                            r.add_prefix(&Image::from_icon_name(icon_name));
                            ae_inner.add_row(&r);
                            rows_inner.borrow_mut().push(r);
                        }

                        ae_inner.set_subtitle(&format!(
                            "{} active local agent(s) / runner server(s) detected",
                            active_count
                        ));
                    }
                });
            }
        };
        populate_local_status();

        // Scan button
        {
            let p_status = populate_local_status.clone();
            let toast_rc_scan = toast_rc.clone();
            scan_btn.connect_clicked(move |_| {
                p_status();
                if let Some(ref o) = *toast_rc_scan {
                    o.add_toast(Toast::new("Local agents & runner scan updated"));
                }
            });
        }

        // Provider sync
        {
            let ue = url_entry.clone();
            let me = model_entry.clone();
            provider_row.connect_selected_notify(move |combo| {
                let (prov_id, default_url, default_model) = provider_info_from_index(combo.selected());

                ue.set_text(default_url);
                me.set_text(default_model);

                AppSettings::update(|cfg| {
                    cfg.ai_provider = prov_id.to_string();
                    cfg.ai_endpoint = default_url.to_string();
                    cfg.ai_model = default_model.to_string();
                });
            });
        }

        // Save on entry change
        {
            url_entry.connect_changed(move |e| {
                let val = e.text().to_string();
                AppSettings::update(|cfg| cfg.ai_endpoint = val);
            });

            key_row.connect_changed(move |e| {
                let val = e.text().to_string();
                AppSettings::update(|cfg| cfg.ai_api_key = val);
            });

            model_entry.connect_changed(move |e| {
                let val = e.text().to_string();
                AppSettings::update(|cfg| cfg.ai_model = val);
            });
        }

        // Test connection
        {
            let ue = url_entry.clone();
            let ke = key_row.clone();
            let me = model_entry.clone();
            let pr = provider_row.clone();
            let toast_rc_test = toast_rc.clone();
            let tb = test_btn.clone();

            test_btn.connect_clicked(move |_| {
                tb.set_sensitive(false);
                tb.set_label("Testing...");

                let (prov_name, _, _) = provider_info_from_index(pr.selected());
                let url = ue.text().to_string();
                let key = ke.text().to_string();
                let model = me.text().to_string();

                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    let client = AIClient::new(prov_name, &url, &key, &model);
                    let messages = vec![ChatMessage {
                        role: "user".to_string(),
                        content: "Ping: respond with 'OK'".to_string(),
                    }];
                    let res = client.chat(&messages);
                    let _ = tx.send(res);
                });

                let tb_c = tb.clone();
                let toast_c = toast_rc_test.clone();

                glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
                    match rx.try_recv() {
                        Ok(res) => {
                            tb_c.set_sensitive(true);
                            tb_c.set_label("Test Connection");
                            match res {
                                Ok(_) => {
                                    if let Some(ref o) = *toast_c {
                                        o.add_toast(Toast::new("Connection successful!"));
                                    }
                                }
                                Err(e) => {
                                    if let Some(ref o) = *toast_c {
                                        o.add_toast(Toast::new(&format!("Connection failed: {}", e)));
                                    }
                                }
                            }
                            glib::ControlFlow::Break
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            tb_c.set_sensitive(true);
                            tb_c.set_label("Test Connection");
                            glib::ControlFlow::Break
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    }
                });
            });
        }

        // Active proposed command storage
        let active_cmd_rc: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

        // Probe Orca runtime asynchronously
        {
            let status_r = orca_status_row.clone();
            let (tx, rx) = async_channel::bounded(1);
            std::thread::spawn(move || {
                let _ = tx.send_blocking(AiEngineManager::detect_orca_runtime());
            });
            glib::MainContext::default().spawn_local(async move {
                if let Ok(rt) = rx.recv().await {
                    status_r.set_subtitle(&format!(
                        "{}  |  {} managed profile(s)",
                        rt.orca_status_summary, rt.managed_accounts_count
                    ));
                }
            });
        }

        // Helper to refresh AI Task History rows
        let task_rows_rc: Rc<RefCell<Vec<ActionRow>>> = Rc::new(RefCell::new(Vec::new()));
        let refresh_task_history: Rc<dyn Fn()> = {
            let exp = task_history_exp.clone();
            let rows_c = task_rows_rc.clone();
            Rc::new(move || {
                for old in rows_c.borrow_mut().drain(..) {
                    exp.remove(&old);
                }
                let tasks = AiEngineManager::list_tasks();
                exp.set_subtitle(&format!("{} task(s) recorded in this session", tasks.len()));
                for t in tasks.iter().take(10) {
                    let status_lbl = match t.status {
                        AiTaskStatus::Completed => "Completed",
                        AiTaskStatus::Failed => "Failed",
                        AiTaskStatus::Running => "Running",
                    };
                    let row = ActionRow::builder()
                        .title(format!("[{}] {} ({} ms)", status_lbl, t.title, t.duration_ms))
                        .subtitle(format!("{} • {} ({}) — {}", t.role, t.provider, t.model, t.summary))
                        .use_markup(false)
                        .build();
                    let icon = match t.status {
                        AiTaskStatus::Completed => "emblem-ok-symbolic",
                        AiTaskStatus::Failed => "dialog-warning-symbolic",
                        AiTaskStatus::Running => "emblem-synchronizing-symbolic",
                    };
                    row.add_prefix(&Image::from_icon_name(icon));
                    exp.add_row(&row);
                    rows_c.borrow_mut().push(row);
                }
            })
        };

        {
            let refresh_c = refresh_task_history.clone();
            clear_tasks_btn.connect_clicked(move |_| {
                AiEngineManager::clear_tasks();
                refresh_c();
            });
        }

        // Profile selector -> syncs to existing Provider/URL/Key/Model UI controls
        let profile_guard = Rc::new(std::cell::Cell::new(false));
        {
            let profs_c = profiles_state.clone();
            let p_guard = profile_guard.clone();
            let pr = provider_row.clone();
            let ue = url_entry.clone();
            let ke = key_row.clone();
            let me = model_entry.clone();
            let p_exp = provider_expander.clone();
            let toast_c = toast_rc.clone();

            profile_combo.connect_selected_notify(move |combo| {
                if p_guard.get() {
                    return;
                }
                let idx = combo.selected() as usize;
                let pid_opt = profs_c.borrow().get(idx).map(|p| p.id.clone());
                if let Some(pid) = pid_opt {
                    match AiEngineManager::select_profile(&pid) {
                        Ok(prof) => {
                            pr.set_selected(provider_index_from_id(&prof.provider));
                            ue.set_text(&prof.base_url);
                            me.set_text(&prof.model);
                            if !prof.api_key.is_empty() {
                                ke.set_text(&prof.api_key);
                            }
                            p_exp.set_subtitle(&glib::markup_escape_text(&format!("Active: {} ({})", prof.provider, prof.model)));
                            if let Some(ref o) = *toast_c {
                                o.add_toast(Toast::new(&format!("Switched AI profile to '{}'", prof.name)));
                            }
                        }
                        Err(e) => {
                            if let Some(ref o) = *toast_c {
                                o.add_toast(Toast::new(&e));
                            }
                        }
                    }
                }
            });
        }

        // Save Profile button
        {
            let profs_c = profiles_state.clone();
            let p_guard = profile_guard.clone();
            let p_combo = profile_combo.clone();
            let p_model = profile_model.clone();
            let name_e = save_prof_entry.clone();
            let pr = provider_row.clone();
            let ue = url_entry.clone();
            let ke = key_row.clone();
            let me = model_entry.clone();
            let toast_c = toast_rc.clone();

            save_prof_btn.connect_clicked(move |_| {
                let name = name_e.text().trim().to_string();
                if name.is_empty() {
                    if let Some(ref o) = *toast_c {
                        o.add_toast(Toast::new("Enter a profile name first"));
                    }
                    return;
                }
                let (prov_id, _, _) = provider_info_from_index(pr.selected());
                let prof = crate::ai::AiProfile {
                    id: AiEngineManager::make_profile_id(&name),
                    name: name.clone(),
                    provider: prov_id.to_string(),
                    base_url: ue.text().to_string(),
                    model: me.text().to_string(),
                    api_key: ke.text().to_string(),
                    system_prompt: String::new(),
                };
                match AiEngineManager::save_profile(prof) {
                    Ok(updated) => {
                        p_guard.set(true);
                        while p_model.n_items() > 0 {
                            p_model.remove(0);
                        }
                        for p in &updated {
                            p_model.append(&format!("{} ({})", p.name, p.provider));
                        }
                        let last_idx = updated.len().saturating_sub(1) as u32;
                        *profs_c.borrow_mut() = updated;
                        p_combo.set_selected(last_idx);
                        p_guard.set(false);
                        name_e.set_text("");
                        if let Some(ref o) = *toast_c {
                            o.add_toast(Toast::new(&format!("Saved AI profile '{}'", name)));
                        }
                    }
                    Err(e) => {
                        if let Some(ref o) = *toast_c {
                            o.add_toast(Toast::new(&e));
                        }
                    }
                }
            });
        }

        // Delete Profile button
        {
            let profs_c = profiles_state.clone();
            let p_guard = profile_guard.clone();
            let p_combo = profile_combo.clone();
            let p_model = profile_model.clone();
            let toast_c = toast_rc.clone();

            delete_prof_btn.connect_clicked(move |_| {
                let idx = p_combo.selected() as usize;
                let pid_opt = profs_c.borrow().get(idx).map(|p| p.id.clone());
                let Some(pid) = pid_opt else {
                    return;
                };
                match AiEngineManager::delete_profile(&pid) {
                    Ok(updated) => {
                        p_guard.set(true);
                        while p_model.n_items() > 0 {
                            p_model.remove(0);
                        }
                        for p in &updated {
                            p_model.append(&format!("{} ({})", p.name, p.provider));
                        }
                        *profs_c.borrow_mut() = updated;
                        p_combo.set_selected(0);
                        p_guard.set(false);
                        if let Some(ref o) = *toast_c {
                            o.add_toast(Toast::new("Deleted AI profile"));
                        }
                    }
                    Err(e) => {
                        if let Some(ref o) = *toast_c {
                            o.add_toast(Toast::new(&e));
                        }
                    }
                }
            });
        }

        // Connect Ask AI button (dispatches via AiEngineManager for role & task history)
        {
            let pe = prompt_entry.clone();
            let ue = url_entry.clone();
            let ke = key_row.clone();
            let me = model_entry.clone();
            let pr = provider_row.clone();
            let rc = role_combo.clone();
            let rv = response_view.clone();
            let p_row = proposed_row.clone();
            let eb = exec_fix_btn.clone();
            let ab = ask_btn.clone();
            let cmd_rc = active_cmd_rc.clone();
            let refresh_tasks = refresh_task_history.clone();

            ask_btn.connect_clicked(move |_| {
                let prompt = pe.text().to_string();
                if prompt.trim().is_empty() {
                    return;
                }

                ab.set_sensitive(false);
                ab.set_label("Thinking...");
                eb.set_sensitive(false);
                p_row.set_subtitle("Thinking...");

                let (prov_name, _, _) = provider_info_from_index(pr.selected());
                let url = ue.text().to_string();
                let key = ke.text().to_string();
                let model = me.text().to_string();
                let role = match rc.selected() {
                    1 => AiAgentRole::SystemDiagnostics,
                    2 => AiAgentRole::PerformanceTuner,
                    3 => AiAgentRole::SecurityAuditor,
                    _ => AiAgentRole::GeneralAssistant,
                };
                let short_title: String = prompt.trim().chars().take(48).collect();

                let (tx, rx) = async_channel::bounded(1);

                std::thread::spawn(move || {
                    let client = AIClient::new(prov_name, &url, &key, &model);
                    let messages = vec![
                        ChatMessage {
                            role: "system".to_string(),
                            content: format!(
                                "{} Propose concise, safe terminal solutions. If a command fix applies, format it as PROPOSED_COMMAND: <cmd>.",
                                role.system_prompt()
                            ),
                        },
                        ChatMessage {
                            role: "user".to_string(),
                            content: prompt,
                        },
                    ];
                    let res = AiEngineManager::dispatch_task(&short_title, role, &client, &messages);
                    let _ = tx.send_blocking(res);
                });

                let ab_c = ab.clone();
                let rv_c = rv.clone();
                let pr_c = p_row.clone();
                let eb_c = eb.clone();
                let cmd_rc_c = cmd_rc.clone();
                let refresh_c = refresh_tasks.clone();

                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        ab_c.set_sensitive(true);
                        ab_c.set_label("Ask AI");
                        refresh_c();

                        match res {
                            Ok(chat_resp) => {
                                rv_c.buffer().set_text(&chat_resp.content);
                                if let Some(ref cmd) = chat_resp.proposed_command {
                                    pr_c.set_subtitle(cmd);
                                    eb_c.set_sensitive(true);
                                    *cmd_rc_c.borrow_mut() = Some(cmd.clone());
                                } else {
                                    pr_c.set_subtitle("No command proposed");
                                    eb_c.set_sensitive(false);
                                    *cmd_rc_c.borrow_mut() = None;
                                }
                            }
                            Err(e) => {
                                rv_c.buffer().set_text(&format!("Error: {}", e));
                                pr_c.set_subtitle("Query failed");
                                eb_c.set_sensitive(false);
                                *cmd_rc_c.borrow_mut() = None;
                            }
                        }
                    }
                });
            });
        }

        // Connect Execute Fix button
        {
            let cmd_rc = active_cmd_rc.clone();
            let toast_rc_exec = toast_rc.clone();
            let eb = exec_fix_btn.clone();

            exec_fix_btn.connect_clicked(move |btn| {
                if let Some(cmd) = cmd_rc.borrow().clone() {
                    let (safe, reason) = SafetyGuard::is_command_safe(&cmd);
                    if !safe {
                        if let Some(ref o) = *toast_rc_exec {
                            o.add_toast(Toast::new(&format!("Execution blocked: {}", reason)));
                        }
                        return;
                    }

                    let eb_start = eb.clone();
                    let eb_finish = eb.clone();
                    let toast_clone = toast_rc_exec.clone();
                    confirm_and_run_ai_command(
                        btn,
                        cmd,
                        move || {
                            eb_start.set_sensitive(false);
                            eb_start.set_label("Executing...");
                        },
                        move |res| {
                            eb_finish.set_sensitive(true);
                            eb_finish.set_label("Execute Fix");
                            match res {
                                Ok((0, _, _)) => {
                                    if let Some(ref o) = *toast_clone {
                                        o.add_toast(Toast::new("Command executed successfully!"));
                                    }
                                }
                                Ok((code, _, err)) => {
                                    if let Some(ref o) = *toast_clone {
                                        o.add_toast(Toast::new(&format!("Command failed (code {}): {}", code, err.trim())));
                                    }
                                }
                                Err(e) => {
                                    if let Some(ref o) = *toast_clone {
                                        o.add_toast(Toast::new(&format!("Execution error: {}", e)));
                                    }
                                }
                            }
                        },
                    );
                }
            });
        }

        // Connect Run AI Optimization Triage button
        {
            let run_btn = run_triage_btn.clone();
            let tp = triage_progress.clone();
            let tpr = triage_progress_row.clone();
            let rb = recs_box.clone();
            let rr = recs_row.clone();
            let pr = provider_row.clone();
            let ue = url_entry.clone();
            let ke = key_row.clone();
            let me = model_entry.clone();
            let toast_rc_triage = toast_rc.clone();

            run_triage_btn.connect_clicked(move |_| {
                run_btn.set_sensitive(false);
                run_btn.set_label("Analyzing System...");
                tpr.set_visible(true);
                tp.pulse();

                let (prov_name, _, _) = provider_info_from_index(pr.selected());
                let url = ue.text().to_string();
                let key = ke.text().to_string();
                let model = me.text().to_string();

                let (tx, rx) = mpsc::channel();

                std::thread::spawn(move || {
                    let client = AIClient::new(prov_name, &url, &key, &model);
                    let report = AIOptimizerEngine::run_ai_optimization(&client);
                    let _ = tx.send(report);
                });

                let run_btn_c = run_btn.clone();
                let tp_c = tp.clone();
                let tpr_c = tpr.clone();
                let rb_c = rb.clone();
                let rr_c = rr.clone();
                let toast_c = toast_rc_triage.clone();

                glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
                    tp_c.pulse();
                    match rx.try_recv() {
                        Ok(res) => {
                            run_btn_c.set_sensitive(true);
                            run_btn_c.set_label("Run AI Optimization Triage");
                            tpr_c.set_visible(false);

                            while let Some(child) = rb_c.first_child() {
                                rb_c.remove(&child);
                            }

                            match res {
                                Ok(report) => {
                                    rr_c.set_visible(true);
                                    if let Some(ref o) = *toast_c {
                                        o.add_toast(Toast::new("AI Optimization Triage completed!"));
                                    }

                                    let summary_row = ActionRow::builder()
                                        .title("System Health & Telemetry Status")
                                        .subtitle(format!(
                                            "CPU: {} | RAM: {} | Kernel: {}",
                                            report.cpu_summary, report.memory_summary, report.kernel_summary
                                        ))
                                        .use_markup(false)
                                        .build();
                                    summary_row.add_prefix(&Image::from_icon_name("utilities-system-monitor-symbolic"));
                                    rb_c.append(&summary_row);

                                    let insight_row = ActionRow::builder()
                                    .title("AI Optimization Tuning Insights")
                                    .subtitle(&report.ai_insights)
                                    .use_markup(false)
                                    .build();
                                insight_row.add_prefix(&Image::from_icon_name("starred-symbolic"));
                                rb_c.append(&insight_row);

                                for rec in report.recommendations {
                                    let subtitle_text = if let Some(ref cmd) = rec.proposed_command {
                                        format!("[{}] {}\nCommand: {}", rec.category, rec.description, cmd.trim())
                                    } else {
                                        format!("[{}] {}", rec.category, rec.description)
                                    };
                                    let r_row = ActionRow::builder()
                                        .title(&rec.title)
                                        .subtitle(&subtitle_text)
                                        .use_markup(false)
                                        .build();

                                    let icon_name = match rec.severity.as_str() {
                                        "warning" => "dialog-warning-symbolic",
                                        "recommendation" => "emblem-favorite-symbolic",
                                        _ => "dialog-information-symbolic",
                                    };
                                    r_row.add_prefix(&Image::from_icon_name(icon_name));

                                    if let Some(cmd) = rec.proposed_command {
                                        let exec_btn = Button::builder()
                                            .label("Apply Fix")
                                            .css_classes(vec!["suggested-action", "pill"])
                                            .valign(Align::Center)
                                            .build();

                                        let toast_fix = toast_c.clone();
                                        let cmd_str = cmd.clone();
                                        exec_btn.connect_clicked(move |b| {
                                            let b_start = b.clone();
                                            let b_finish = b.clone();
                                            let toast_run = toast_fix.clone();
                                            confirm_and_run_ai_command(
                                                b,
                                                cmd_str.clone(),
                                                move || b_start.set_sensitive(false),
                                                move |r| {
                                                    b_finish.set_sensitive(true);
                                                    match r {
                                                        Ok((0, _, _)) => {
                                                            if let Some(ref o) = *toast_run {
                                                                o.add_toast(Toast::new("Optimization applied successfully!"));
                                                            }
                                                        }
                                                        Ok((code, _, err)) => {
                                                            if let Some(ref o) = *toast_run {
                                                                o.add_toast(Toast::new(&format!("Fix failed ({}): {}", code, err.trim())));
                                                            }
                                                        }
                                                        Err(e) => {
                                                            if let Some(ref o) = *toast_run {
                                                                o.add_toast(Toast::new(&format!("Fix blocked/failed: {}", e)));
                                                            }
                                                        }
                                                    }
                                                },
                                            );
                                        });

                                        r_row.add_suffix(&exec_btn);
                                    }

                                    rb_c.append(&r_row);
                                }
                            }
                            Err(e) => {
                                if let Some(ref o) = *toast_c {
                                    o.add_toast(Toast::new(&format!("Optimization triage failed: {}", e)));
                                }
                            }
                        }
                        glib::ControlFlow::Break
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            run_btn_c.set_sensitive(true);
                            run_btn_c.set_label("Run AI Optimization Triage");
                            tpr_c.set_visible(false);
                            glib::ControlFlow::Break
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    }
                });
            });
        }

        scroller
    }
}
