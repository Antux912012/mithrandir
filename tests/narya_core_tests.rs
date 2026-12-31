// SPDX-FileCopyrightText: 2026 Antonio De Gaetano <antux912012@users.noreply.github.com>
// SPDX-License-Identifier: GPL-3.0-or-later

use mithrandir::native_ffi;
use std::fs;
use std::os::unix::fs::symlink;

#[test]
fn sysfs_token_validation() {
    assert!(native_ffi::is_valid_sysfs_token("powersave"));
    assert!(native_ffi::is_valid_sysfs_token("balance_performance"));
    assert!(native_ffi::is_valid_sysfs_token("0"));
    assert!(!native_ffi::is_valid_sysfs_token(""));
    assert!(!native_ffi::is_valid_sysfs_token("powersave; id"));
    assert!(!native_ffi::is_valid_sysfs_token(&"a".repeat(65)));
}

#[test]
fn sysfs_path_allowlist() {
    assert!(native_ffi::is_allowed_sysfs_path(
        "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor"
    ));
    assert!(native_ffi::is_allowed_sysfs_path(
        "/proc/sys/kernel/sched_bore"
    ));
    assert!(!native_ffi::is_allowed_sysfs_path("/etc/passwd"));
    assert!(!native_ffi::is_allowed_sysfs_path("/sys/../etc/shadow"));
    assert!(!native_ffi::is_allowed_sysfs_path(
        "/sys/devices/system/cpu/../../etc/shadow"
    ));
}

#[test]
fn psi_reader_does_not_panic() {
    let psi = native_ffi::read_psi_memory();
    assert!(psi.some_avg10 >= 0.0);
    assert!(psi.full_avg10 >= 0.0);
}

#[test]
fn quarantine_rejects_parent_traversal() {
    let root = tempfile::tempdir().expect("temp root");
    let qdir = tempfile::tempdir().expect("temp quarantine");
    let res = native_ffi::quarantine_dir_contents(
        root.path().to_str().unwrap(),
        "../escape",
        qdir.path().to_str().unwrap(),
        0,
    );
    assert!(res.is_err());
}

#[test]
fn quarantine_skips_external_symlink_and_moves_regular_file() {
    let root = tempfile::tempdir().expect("temp root");
    let outside = tempfile::tempdir().expect("temp outside");
    let qdir = tempfile::tempdir().expect("temp quarantine");

    let target = root.path().join("cache");
    fs::create_dir_all(&target).expect("mkdir cache");
    let regular = target.join("junk.tmp");
    fs::write(&regular, b"hello").expect("write junk");

    let secret = outside.path().join("secret.txt");
    fs::write(&secret, b"keep-me").expect("write secret");
    symlink(&secret, target.join("evil_link")).expect("create symlink");

    let summary = native_ffi::quarantine_dir_contents(
        root.path().to_str().unwrap(),
        "cache",
        qdir.path().to_str().unwrap(),
        0,
    )
    .expect("quarantine ok");

    assert_eq!(summary.files_moved, 1);
    assert_eq!(summary.bytes_moved, 5);
    assert_eq!(summary.skipped_symlinks, 1);
    assert!(!regular.exists());
    assert!(secret.exists());
    assert!(summary.quarantine_batch_dir.is_some());
}
