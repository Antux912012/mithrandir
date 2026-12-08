use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, DropDown, Label, ListBox, Orientation, PasswordEntry,
    PolicyType, ScrolledWindow,
};
use libadwaita as adw;
use adw::prelude::*;
use adw::{
    ActionRow, ButtonContent, Clamp, EntryRow, PreferencesGroup, PreferencesPage, SwitchRow,
};
use std::rc::Rc;

use crate::backend::backup::{
    BackupCapabilities, BackupEngine, BackupManager, CloudProvider, CloudSecrets,
    CloudTargetConfig, LocalBackupJob,
};
use crate::backend::btrfs::{BtrfsManager, RetentionPolicy, SubvolumeTarget};
use crate::backend::indicator::NotificationManager;

pub struct BtrfsPage;

impl BtrfsPage {
    pub fn build() -> ScrolledWindow {
        let scrolled = ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .hscrollbar_policy(PolicyType::Never)
            .build();

        let page = PreferencesPage::new();

        // ---------------------------------------------------------
        // 1. BTRFS Subvolumes, Snapshots, Send/Receive & Health
        // ---------------------------------------------------------
        let btrfs_group = PreferencesGroup::builder()
            .title("BTRFS Snapshots &amp; Subvolume Health")
            .description("Create read-only snapshots, prune old ones, send to external BTRFS drives, and run scrub")
            .build();

        let status_row = ActionRow::builder()
            .title("Filesystem &amp; Backup Capabilities")
            .subtitle("Probing BTRFS, EXT4, LVM2, rsync, restic, borg, and rclone...")
            .use_markup(false)
            .build();

        let create_content = ButtonContent::builder()
            .label("Create Snapshot")
            .icon_name("list-add-symbolic")
            .build();
        let create_btn = Button::builder()
            .child(&create_content)
            .css_classes(vec!["suggested-action"])
            .valign(Align::Center)
            .sensitive(false)
            .build();
        status_row.add_suffix(&create_btn);
        btrfs_group.add(&status_row);

        let target_dd = DropDown::from_strings(&["Root (/)", "Home (/home)"]);
        target_dd.set_valign(Align::Center);
        let target_row = ActionRow::builder()
            .title("Snapshot Target Subvolume")
            .subtitle("Choose whether to snapshot / or /home")
            .build();
        target_row.add_suffix(&target_dd);
        btrfs_group.add(&target_row);

        let ro_switch = SwitchRow::builder()
            .title("Read-Only Snapshot (-r)")
            .subtitle("Recommended: required for `btrfs send` incremental replication")
            .active(true)
            .build();
        btrfs_group.add(&ro_switch);

        let btrfs_dest_row = EntryRow::builder()
            .title("BTRFS Send Destination Directory (External Drive)")
            .build();
        btrfs_group.add(&btrfs_dest_row);

        let btrfs_ops_row = ActionRow::builder()
            .title("Maintenance &amp; Retention")
            .subtitle("Keep last 5 Mithrandir snapshots or verify data integrity with scrub")
            .build();
        let prune_btn = Button::builder()
            .label("Prune (Keep 5)")
            .valign(Align::Center)
            .sensitive(false)
            .build();
        let scrub_btn = Button::builder()
            .label("Run Scrub")
            .valign(Align::Center)
            .sensitive(false)
            .build();
        btrfs_ops_row.add_suffix(&prune_btn);
        btrfs_ops_row.add_suffix(&scrub_btn);
        btrfs_group.add(&btrfs_ops_row);

        let health_row = ActionRow::builder()
            .title("BTRFS Allocation &amp; Scrub Status")
            .subtitle("Loading...")
            .use_markup(false)
            .build();
        btrfs_group.add(&health_row);

        let snap_list_box = ListBox::builder()
            .css_classes(vec!["boxed-list"])
            .selection_mode(gtk4::SelectionMode::None)
            .margin_top(8)
            .build();
        btrfs_group.add(&snap_list_box);
        page.add(&btrfs_group);

        // ---------------------------------------------------------
        // 2. EXT4 & Local Incremental Backups (rsync / LVM / Restic / Borg)
        // ---------------------------------------------------------
        let local_group = PreferencesGroup::builder()
            .title("EXT4 &amp; Local Incremental Backups")
            .description("Hard-linked `rsync --link-dest` (Timeshift-style), optional LVM2 snapshot, or encrypted Restic/Borg")
            .build();

        let local_src_dd = DropDown::from_strings(&["/home", "/"]);
        local_src_dd.set_valign(Align::Center);
        let local_src_row = ActionRow::builder()
            .title("Source Path")
            .subtitle("Directory or filesystem to back up")
            .build();
        local_src_row.add_suffix(&local_src_dd);
        local_group.add(&local_src_row);

        let local_engine_dd = DropDown::from_strings(&[
            "Incremental rsync (--link-dest)",
            "Restic (Encrypted Local)",
            "BorgBackup (Deduplicated)",
        ]);
        local_engine_dd.set_valign(Align::Center);
        let local_engine_row = ActionRow::builder()
            .title("Backup Engine")
            .subtitle("Requires rsync, restic, or borg installed on host")
            .build();
        local_engine_row.add_suffix(&local_engine_dd);
        local_group.add(&local_engine_row);

        let local_dest_row = EntryRow::builder()
            .title("Destination Backup Folder (e.g. /mnt/backup/mithrandir)")
            .build();
        local_group.add(&local_dest_row);

        let lvm_switch = SwitchRow::builder()
            .title("Use LVM2 Read-Only Snapshot (EXT4/XFS)")
            .subtitle("Takes a consistent `lvcreate -s` snapshot before backing up")
            .active(false)
            .sensitive(false)
            .build();
        local_group.add(&lvm_switch);

        let local_pw_box = GtkBox::new(Orientation::Horizontal, 8);
        local_pw_box.set_margin_top(6);
        let local_pw_entry = PasswordEntry::builder()
            .placeholder_text("Repository password (for Restic / Borg)")
            .show_peek_icon(true)
            .hexpand(true)
            .build();
        let local_run_btn = Button::builder()
            .label("Run Local Backup")
            .css_classes(vec!["suggested-action"])
            .build();
        local_pw_box.append(&local_pw_entry);
        local_pw_box.append(&local_run_btn);
        local_group.add(&local_pw_box);
        page.add(&local_group);

        // ---------------------------------------------------------
        // 3. S3 & Cloud Storage Backups (AWS S3, R2, MinIO, B2, rclone)
        // ---------------------------------------------------------
        let cloud_group = PreferencesGroup::builder()
            .title("S3 &amp; Cloud Storage Backups (Encrypted Restic)")
            .description("Zero-knowledge encrypted backups to AWS S3, Cloudflare R2, MinIO, Backblaze B2, or rclone remotes")
            .build();

        let cloud_provider_dd = DropDown::from_strings(&[
            "AWS S3",
            "Cloudflare R2",
            "MinIO (Self-Hosted S3)",
            "Backblaze B2",
            "rclone Remote (GDrive / OneDrive / SFTP / WebDAV)",
        ]);
        cloud_provider_dd.set_valign(Align::Center);
        let cloud_prov_row = ActionRow::builder()
            .title("Cloud Provider")
            .subtitle("Credentials are passed via secure process env/0600 file — never on CLI")
            .build();
        cloud_prov_row.add_suffix(&cloud_provider_dd);
        cloud_group.add(&cloud_prov_row);

        let cloud_endpoint_row = EntryRow::builder()
            .title("Endpoint URL (required for R2/MinIO, e.g. https://<acct>.r2.cloudflarestorage.com)")
            .build();
        cloud_group.add(&cloud_endpoint_row);

        let cloud_region_row = EntryRow::builder()
            .title("Region (e.g. us-east-1 or auto for R2)")
            .build();
        cloud_group.add(&cloud_region_row);

        let cloud_bucket_row = EntryRow::builder()
            .title("Bucket or rclone Remote Name")
            .build();
        cloud_group.add(&cloud_bucket_row);

        let cloud_prefix_row = EntryRow::builder()
            .title("Repository Prefix (e.g. mithrandir/workstation)")
            .build();
        cloud_group.add(&cloud_prefix_row);

        let cloud_http_switch = SwitchRow::builder()
            .title("Allow http:// Endpoint (Local MinIO Only)")
            .subtitle("Disabled for all public cloud providers")
            .active(false)
            .build();
        cloud_group.add(&cloud_http_switch);

        let cloud_src_dd = DropDown::from_strings(&["/home", "/"]);
        cloud_src_dd.set_valign(Align::Center);
        let cloud_src_row = ActionRow::builder()
            .title("Backup Source Path")
            .build();
        cloud_src_row.add_suffix(&cloud_src_dd);
        cloud_group.add(&cloud_src_row);

        let cloud_creds_box = GtkBox::new(Orientation::Vertical, 8);
        cloud_creds_box.set_margin_top(6);
        let access_entry = PasswordEntry::builder()
            .placeholder_text("Access Key ID / B2 Account ID")
            .show_peek_icon(true)
            .build();
        let secret_entry = PasswordEntry::builder()
            .placeholder_text("Secret Access Key / B2 Application Key")
            .show_peek_icon(true)
            .build();
        let repo_pw_entry = PasswordEntry::builder()
            .placeholder_text("Restic Repository Encryption Password (required)")
            .show_peek_icon(true)
            .build();

        let cloud_actions = GtkBox::new(Orientation::Horizontal, 8);
        let cloud_list_btn = Button::builder().label("List Cloud Snapshots").build();
        let cloud_unlock_btn = Button::builder().label("Unlock Repo").build();
        let cloud_run_btn = Button::builder()
            .label("Run Cloud Backup")
            .css_classes(vec!["suggested-action"])
            .hexpand(true)
            .build();
        cloud_actions.append(&cloud_list_btn);
        cloud_actions.append(&cloud_unlock_btn);
        cloud_actions.append(&cloud_run_btn);

        let cloud_out_lbl = Label::builder()
            .label("Enter target details and ephemeral credentials above to back up or inspect snapshots.")
            .xalign(0.0)
            .wrap(true)
            .css_classes(vec!["dim-label"])
            .build();

        cloud_creds_box.append(&access_entry);
        cloud_creds_box.append(&secret_entry);
        cloud_creds_box.append(&repo_pw_entry);
        cloud_creds_box.append(&cloud_actions);
        cloud_creds_box.append(&cloud_out_lbl);
        cloud_group.add(&cloud_creds_box);
        page.add(&cloud_group);

        let clamp = Clamp::builder().maximum_size(880).child(&page).build();
        scrolled.set_child(Some(&clamp));

        // ---------------------------------------------------------
        // Async Refresh & Event Wiring
        // ---------------------------------------------------------
        let populate_btrfs: Rc<dyn Fn()> = {
            let snap_list_box = snap_list_box.clone();
            let btrfs_dest_row = btrfs_dest_row.clone();
            let status_row = status_row.clone();
            let health_row = health_row.clone();
            let create_btn = create_btn.clone();
            let prune_btn = prune_btn.clone();
            let scrub_btn = scrub_btn.clone();
            let lvm_switch = lvm_switch.clone();
            Rc::new(move || {
                let (tx, rx) = async_channel::unbounded::<(
                    bool,
                    BackupCapabilities,
                    Vec<crate::backend::btrfs::BtrfsSnapshot>,
                    Option<crate::backend::btrfs::BtrfsHealth>,
                )>();
                std::thread::spawn(move || {
                    let is_btrfs = BtrfsManager::is_btrfs_available();
                    let caps = BackupManager::detect_capabilities();
                    let snaps = if is_btrfs {
                        BtrfsManager::list_snapshots()
                    } else {
                        Vec::new()
                    };
                    let health = if is_btrfs {
                        Some(BtrfsManager::health_status())
                    } else {
                        None
                    };
                    let _ = tx.send_blocking((is_btrfs, caps, snaps, health));
                });

                let snap_list_box = snap_list_box.clone();
                let btrfs_dest_row = btrfs_dest_row.clone();
                let status_row = status_row.clone();
                let health_row = health_row.clone();
                let create_btn = create_btn.clone();
                let prune_btn = prune_btn.clone();
                let scrub_btn = scrub_btn.clone();
                let lvm_switch = lvm_switch.clone();
                glib::MainContext::default().spawn_local(async move {
                    if let Ok((is_btrfs, caps, snaps, health)) = rx.recv().await {
                        create_btn.set_sensitive(is_btrfs);
                        prune_btn.set_sensitive(is_btrfs);
                        scrub_btn.set_sensitive(is_btrfs);
                        let has_lvm = caps.has_lvcreate && (caps.root_lvm.is_some() || caps.home_lvm.is_some());
                        lvm_switch.set_sensitive(has_lvm);

                        status_row.set_subtitle(&format!(
                            "Root: {} | Home: {} | Tools: {}{}{}{}",
                            caps.root_fstype,
                            caps.home_fstype,
                            if caps.has_rsync { "rsync " } else { "" },
                            if caps.has_restic { "restic " } else { "" },
                            if caps.has_borg { "borg " } else { "" },
                            if caps.has_rclone { "rclone" } else { "" },
                        ));

                        if let Some(h) = health {
                            health_row.set_subtitle(&format!(
                                "{}  •  {}",
                                h.df_summary.lines().next().unwrap_or("ok"),
                                h.scrub_status.lines().next().unwrap_or("ok")
                            ));
                        } else {
                            health_row.set_subtitle("Root is not BTRFS — use EXT4 Incremental or Cloud Backups below.");
                        }

                        while let Some(child) = snap_list_box.first_child() {
                            snap_list_box.remove(&child);
                        }
                        if snaps.is_empty() {
                            let empty = ActionRow::builder()
                                .title("No BTRFS snapshots detected")
                                .subtitle("Create a snapshot or use EXT4/Cloud Backups below")
                                .use_markup(false)
                                .build();
                            snap_list_box.append(&empty);
                        } else {
                            for s in snaps {
                                let row = ActionRow::builder()
                                    .title(&s.path)
                                    .subtitle(&format!("ID: {}  •  {}", s.id, s.timestamp))
                                    .use_markup(false)
                                    .build();

                                if s.read_only {
                                    let send_btn = Button::builder()
                                        .label("Send")
                                        .valign(Align::Center)
                                        .tooltip_text("Replicate snapshot via `btrfs send | receive` to destination folder")
                                        .build();
                                    let sp = s.path.clone();
                                    let dest_r = btrfs_dest_row.clone();
                                    send_btn.connect_clicked(move |b| {
                                        let dest = dest_r.text().to_string();
                                        let sp_c = sp.clone();
                                        let b_c = b.clone();
                                        b.set_sensitive(false);
                                        let (tx_s, rx_s) = async_channel::unbounded();
                                        std::thread::spawn(move || {
                                            let _ = tx_s.send_blocking(BtrfsManager::send_snapshot(&sp_c, &dest, None));
                                        });
                                        glib::MainContext::default().spawn_local(async move {
                                            if let Ok(res) = rx_s.recv().await {
                                                b_c.set_sensitive(true);
                                                match res {
                                                    Ok(()) => NotificationManager::send_notification(
                                                        "BTRFS Send Complete",
                                                        "Snapshot replicated to backup drive.",
                                                    ),
                                                    Err(e) => NotificationManager::send_notification(
                                                        "BTRFS Send Failed",
                                                        &e,
                                                    ),
                                                }
                                            }
                                        });
                                    });
                                    row.add_suffix(&send_btn);
                                }

                                let del_btn = Button::builder()
                                    .icon_name("user-trash-symbolic")
                                    .css_classes(vec!["destructive-action", "flat"])
                                    .valign(Align::Center)
                                    .build();
                                let sp_del = s.path.clone();
                                let r_del = row.clone();
                                let lb_del = snap_list_box.clone();
                                del_btn.connect_clicked(move |b| {
                                    let sp_c = sp_del.clone();
                                    let b_c = b.clone();
                                    let r_c = r_del.clone();
                                    let lb_c = lb_del.clone();
                                    b.set_sensitive(false);
                                    let (tx_d, rx_d) = async_channel::unbounded();
                                    std::thread::spawn(move || {
                                        let _ = tx_d.send_blocking(BtrfsManager::delete_snapshot(&sp_c));
                                    });
                                    glib::MainContext::default().spawn_local(async move {
                                        if let Ok(res) = rx_d.recv().await {
                                            match res {
                                                Ok(()) => lb_c.remove(&r_c),
                                                Err(e) => {
                                                    b_c.set_sensitive(true);
                                                    NotificationManager::send_notification(
                                                        "Delete Snapshot Failed",
                                                        &e,
                                                    );
                                                }
                                            }
                                        }
                                    });
                                });
                                row.add_suffix(&del_btn);
                                snap_list_box.append(&row);
                            }
                        }
                    }
                });
            })
        };

        populate_btrfs();

        {
            let pop = populate_btrfs.clone();
            let create_c = create_content.clone();
            let target_dd = target_dd.clone();
            let ro_switch = ro_switch.clone();
            create_btn.connect_clicked(move |b| {
                b.set_sensitive(false);
                create_c.set_label("Creating...");
                let target = if target_dd.selected() == 1 {
                    SubvolumeTarget::Home
                } else {
                    SubvolumeTarget::Root
                };
                let ro = ro_switch.is_active();
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let ts = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let name = format!("mithrandir-{}", ts);
                    let _ = tx.send_blocking(BtrfsManager::create_snapshot_with_opts(target, &name, ro));
                });
                let b_c = b.clone();
                let cc = create_c.clone();
                let p_c = pop.clone();
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        b_c.set_sensitive(true);
                        cc.set_label("Create Snapshot");
                        match res {
                            Ok(()) => {
                                NotificationManager::send_notification(
                                    "📸 BTRFS Snapshot Created",
                                    "Snapshot created successfully.",
                                );
                                p_c();
                            }
                            Err(e) => NotificationManager::send_notification("⚠️ Snapshot Failed", &e),
                        }
                    }
                });
            });
        }

        {
            let pop = populate_btrfs.clone();
            prune_btn.connect_clicked(move |b| {
                b.set_sensitive(false);
                let b_c = b.clone();
                let p_c = pop.clone();
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let policy = RetentionPolicy {
                        keep_last: 5,
                        prefix: "mithrandir-".to_string(),
                    };
                    let _ = tx.send_blocking(BtrfsManager::prune_snapshots(&policy));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        b_c.set_sensitive(true);
                        match res {
                            Ok(n) => {
                                NotificationManager::send_notification(
                                    "Snapshots Pruned",
                                    &format!("Removed {} older Mithrandir snapshot(s).", n),
                                );
                                p_c();
                            }
                            Err(e) => NotificationManager::send_notification("Prune Failed", &e),
                        }
                    }
                });
            });
        }

        {
            let pop = populate_btrfs.clone();
            scrub_btn.connect_clicked(move |b| {
                b.set_sensitive(false);
                b.set_label("Scrubbing...");
                let b_c = b.clone();
                let p_c = pop.clone();
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(BtrfsManager::run_scrub());
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        b_c.set_sensitive(true);
                        b_c.set_label("Run Scrub");
                        match res {
                            Ok(msg) => {
                                NotificationManager::send_notification("BTRFS Scrub Finished", &msg);
                                p_c();
                            }
                            Err(e) => NotificationManager::send_notification("BTRFS Scrub Failed", &e),
                        }
                    }
                });
            });
        }

        // Local EXT4 / LVM / Restic / Borg backup button
        {
            let local_src_dd = local_src_dd.clone();
            let local_engine_dd = local_engine_dd.clone();
            let local_dest_row = local_dest_row.clone();
            let lvm_switch = lvm_switch.clone();
            let local_pw_entry = local_pw_entry.clone();
            local_run_btn.connect_clicked(move |b| {
                let job = LocalBackupJob {
                    source_path: if local_src_dd.selected() == 1 {
                        "/".to_string()
                    } else {
                        "/home".to_string()
                    },
                    dest_dir: local_dest_row.text().to_string(),
                    engine: match local_engine_dd.selected() {
                        1 => BackupEngine::Restic,
                        2 => BackupEngine::Borg,
                        _ => BackupEngine::RsyncLinkDest,
                    },
                    use_lvm_snapshot: lvm_switch.is_active(),
                    excludes: Vec::new(),
                };
                let pw = local_pw_entry.text().to_string();
                b.set_sensitive(false);
                b.set_label("Backing Up...");
                let b_c = b.clone();
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let pw_opt = if pw.is_empty() { None } else { Some(pw.as_str()) };
                    let _ = tx.send_blocking(BackupManager::run_local_backup(&job, pw_opt));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        b_c.set_sensitive(true);
                        b_c.set_label("Run Local Backup");
                        match res {
                            Ok(msg) => NotificationManager::send_notification("Backup Complete", &msg),
                            Err(e) => NotificationManager::send_notification("Backup Failed", &e),
                        }
                    }
                });
            });
        }

        // Cloud S3 / R2 / MinIO / B2 / rclone helpers
        let build_cloud_cfg_and_secrets = {
            let cloud_provider_dd = cloud_provider_dd.clone();
            let cloud_endpoint_row = cloud_endpoint_row.clone();
            let cloud_region_row = cloud_region_row.clone();
            let cloud_bucket_row = cloud_bucket_row.clone();
            let cloud_prefix_row = cloud_prefix_row.clone();
            let cloud_http_switch = cloud_http_switch.clone();
            let access_entry = access_entry.clone();
            let secret_entry = secret_entry.clone();
            let repo_pw_entry = repo_pw_entry.clone();
            move || -> (CloudTargetConfig, CloudSecrets) {
                let provider = match cloud_provider_dd.selected() {
                    1 => CloudProvider::CloudflareR2,
                    2 => CloudProvider::Minio,
                    3 => CloudProvider::BackblazeB2,
                    4 => CloudProvider::RcloneRemote,
                    _ => CloudProvider::AwsS3,
                };
                let ep = cloud_endpoint_row.text().trim().to_string();
                let reg = cloud_region_row.text().trim().to_string();
                let cfg = CloudTargetConfig {
                    provider,
                    endpoint: if ep.is_empty() { None } else { Some(ep) },
                    region: if reg.is_empty() { None } else { Some(reg) },
                    bucket_or_remote: cloud_bucket_row.text().to_string(),
                    prefix: cloud_prefix_row.text().to_string(),
                    allow_insecure_http: cloud_http_switch.is_active(),
                };
                let secrets = CloudSecrets {
                    access_key: access_entry.text().to_string(),
                    secret_key: secret_entry.text().to_string(),
                    repo_password: repo_pw_entry.text().to_string(),
                };
                (cfg, secrets)
            }
        };

        {
            let get_cfg = build_cloud_cfg_and_secrets.clone();
            let cloud_src_dd = cloud_src_dd.clone();
            let out_lbl = cloud_out_lbl.clone();
            cloud_run_btn.connect_clicked(move |b| {
                let (cfg, secrets) = get_cfg();
                let src = if cloud_src_dd.selected() == 1 { "/" } else { "/home" }.to_string();
                b.set_sensitive(false);
                b.set_label("Uploading...");
                out_lbl.set_label("Running encrypted cloud backup...");
                let b_c = b.clone();
                let lbl_c = out_lbl.clone();
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(BackupManager::run_cloud_backup(&cfg, &secrets, &src));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        b_c.set_sensitive(true);
                        b_c.set_label("Run Cloud Backup");
                        match res {
                            Ok(msg) => {
                                lbl_c.set_label(&msg);
                                NotificationManager::send_notification("Cloud Backup Complete", &msg);
                            }
                            Err(e) => {
                                lbl_c.set_label(&format!("Error: {}", e));
                                NotificationManager::send_notification("Cloud Backup Failed", &e);
                            }
                        }
                    }
                });
            });
        }

        {
            let get_cfg = build_cloud_cfg_and_secrets.clone();
            let out_lbl = cloud_out_lbl.clone();
            cloud_list_btn.connect_clicked(move |b| {
                let (cfg, secrets) = get_cfg();
                b.set_sensitive(false);
                out_lbl.set_label("Fetching cloud snapshot list...");
                let b_c = b.clone();
                let lbl_c = out_lbl.clone();
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(BackupManager::list_cloud_snapshots(&cfg, &secrets));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        b_c.set_sensitive(true);
                        match res {
                            Ok(out) => lbl_c.set_label(if out.is_empty() {
                                "No snapshots found in cloud repository."
                            } else {
                                &out
                            }),
                            Err(e) => lbl_c.set_label(&format!("Error: {}", e)),
                        }
                    }
                });
            });
        }

        {
            let get_cfg = build_cloud_cfg_and_secrets;
            let out_lbl = cloud_out_lbl.clone();
            cloud_unlock_btn.connect_clicked(move |b| {
                let (cfg, secrets) = get_cfg();
                b.set_sensitive(false);
                let b_c = b.clone();
                let lbl_c = out_lbl.clone();
                let (tx, rx) = async_channel::unbounded();
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(BackupManager::unlock_cloud_repo(&cfg, &secrets));
                });
                glib::MainContext::default().spawn_local(async move {
                    if let Ok(res) = rx.recv().await {
                        b_c.set_sensitive(true);
                        match res {
                            Ok(msg) => lbl_c.set_label(&msg),
                            Err(e) => lbl_c.set_label(&format!("Error: {}", e)),
                        }
                    }
                });
            });
        }

        scrolled
    }
}
