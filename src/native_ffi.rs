// SPDX-FileCopyrightText: 2026 Antonio De Gaetano <antux912012@users.noreply.github.com>
// SPDX-License-Identifier: GPL-3.0-or-later

//! Safe Rust wrappers around the C++20 Narya static library (`src/native/`).

use std::ffi::{c_char, CStr, CString};
use std::ptr;

#[repr(C)]
struct RawNaryaCleanResult {
    ok: bool,
    bytes_moved: u64,
    files_moved: u64,
    skipped_symlinks: u64,
    quarantine_batch_dir: *mut c_char,
    error_message: *mut c_char,
}

impl Default for RawNaryaCleanResult {
    fn default() -> Self {
        Self {
            ok: false,
            bytes_moved: 0,
            files_moved: 0,
            skipped_symlinks: 0,
            quarantine_batch_dir: ptr::null_mut(),
            error_message: ptr::null_mut(),
        }
    }
}

impl Drop for RawNaryaCleanResult {
    fn drop(&mut self) {
        // SAFETY: `self` is a valid initialized `RawNaryaCleanResult`.
        unsafe { narya_clean_result_clear(self) };
    }
}

/// Summary returned by [`quarantine_dir_contents`].
#[derive(Debug, Clone, Default)]
pub struct CleanSummary {
    pub bytes_moved: u64,
    pub files_moved: u64,
    pub skipped_symlinks: u64,
    pub quarantine_batch_dir: Option<String>,
}

/// Linux kernel Pressure Stall Information (PSI) for memory.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct NaryaPsiMemory {
    pub available: bool,
    pub some_avg10: f64,
    pub some_avg60: f64,
    pub some_avg300: f64,
    pub full_avg10: f64,
    pub full_total_us: u64,
}

extern "C" {
    fn narya_free(ptr: *mut c_char);
    fn narya_quarantine_dir_contents(
        allowed_root: *const c_char,
        target_rel_path: *const c_char,
        quarantine_base_dir: *const c_char,
        min_age_seconds: u64,
        out_result: *mut RawNaryaCleanResult,
    );
    fn narya_clean_result_clear(res: *mut RawNaryaCleanResult);
    fn narya_read_psi_memory(out_psi: *mut NaryaPsiMemory);
    fn narya_is_valid_sysfs_token(token: *const c_char) -> bool;
    fn narya_is_allowed_sysfs_path(path: *const c_char) -> bool;
    fn narya_sysfs_apply_with_readback(
        path: *const c_char,
        value: *const c_char,
        previous_value_out: *mut *mut c_char,
        error_out: *mut *mut c_char,
    ) -> bool;
}

unsafe fn take_owned_c_string(ptr: *mut c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: Caller guarantees `ptr` is non-null and allocated with `strdup()`.
    let s = unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() };
    // SAFETY: `ptr` was allocated by Narya C++ code using `strdup()`.
    unsafe { narya_free(ptr) };
    Some(s)
}

/// Moves regular files from `allowed_root/target_rel_path` into a timestamped
/// batch directory beneath `quarantine_base_dir` using `openat2` symlink protection.
pub fn quarantine_dir_contents(
    allowed_root: &str,
    target_rel_path: &str,
    quarantine_base_dir: &str,
    min_age_seconds: u64,
) -> Result<CleanSummary, String> {
    let c_root = CString::new(allowed_root).map_err(|_| "allowed_root contains NUL byte".to_string())?;
    let c_rel = CString::new(target_rel_path).map_err(|_| "target_rel_path contains NUL byte".to_string())?;
    let c_qbase =
        CString::new(quarantine_base_dir).map_err(|_| "quarantine_base_dir contains NUL byte".to_string())?;

    let mut raw = RawNaryaCleanResult::default();
    // SAFETY: All pointers are valid NUL-terminated strings and `raw` is initialized.
    unsafe {
        narya_quarantine_dir_contents(
            c_root.as_ptr(),
            c_rel.as_ptr(),
            c_qbase.as_ptr(),
            min_age_seconds,
            &mut raw,
        );
    }

    if raw.ok {
        let batch_dir = if raw.quarantine_batch_dir.is_null() {
            None
        } else {
            // SAFETY: Non-null C string owned by `raw`; copied before Drop clears it.
            Some(unsafe { CStr::from_ptr(raw.quarantine_batch_dir).to_string_lossy().into_owned() })
        };
        Ok(CleanSummary {
            bytes_moved: raw.bytes_moved,
            files_moved: raw.files_moved,
            skipped_symlinks: raw.skipped_symlinks,
            quarantine_batch_dir: batch_dir,
        })
    } else {
        let msg = if raw.error_message.is_null() {
            "Unknown quarantine error".to_string()
        } else {
            // SAFETY: Non-null C string owned by `raw`; copied before Drop clears it.
            unsafe { CStr::from_ptr(raw.error_message).to_string_lossy().into_owned() }
        };
        Err(msg)
    }
}

/// Reads `/proc/pressure/memory` via the C++20 Narya engine.
pub fn read_psi_memory() -> NaryaPsiMemory {
    let mut psi = NaryaPsiMemory::default();
    // SAFETY: `psi` is a valid initialized `NaryaPsiMemory` struct.
    unsafe { narya_read_psi_memory(&mut psi) };
    psi
}

/// Validates a sysfs token (1..=64 ASCII chars matching `[A-Za-z0-9_-]`).
pub fn is_valid_sysfs_token(token: &str) -> bool {
    let Ok(c_tok) = CString::new(token) else {
        return false;
    };
    // SAFETY: `c_tok` is a valid NUL-terminated string.
    unsafe { narya_is_valid_sysfs_token(c_tok.as_ptr()) }
}

/// Returns `true` only if `path` is within the hardcoded sysfs/procfs allowlist.
pub fn is_allowed_sysfs_path(path: &str) -> bool {
    let Ok(c_path) = CString::new(path) else {
        return false;
    };
    // SAFETY: `c_path` is a valid NUL-terminated string.
    unsafe { narya_is_allowed_sysfs_path(c_path.as_ptr()) }
}

/// Writes `value` to an allowlisted sysfs/procfs `path`, verifies readback,
/// and returns the previous value on success.
pub fn sysfs_apply_with_readback(path: &str, value: &str) -> Result<String, String> {
    let c_path = CString::new(path).map_err(|_| "path contains NUL byte".to_string())?;
    let c_val = CString::new(value).map_err(|_| "value contains NUL byte".to_string())?;

    let mut prev_ptr: *mut c_char = ptr::null_mut();
    let mut err_ptr: *mut c_char = ptr::null_mut();

    // SAFETY: All inputs are valid NUL-terminated strings and output pointers are valid.
    let ok = unsafe {
        narya_sysfs_apply_with_readback(c_path.as_ptr(), c_val.as_ptr(), &mut prev_ptr, &mut err_ptr)
    };

    // SAFETY: Both pointers are either null or allocated with `strdup()`.
    let prev = unsafe { take_owned_c_string(prev_ptr) };
    let err = unsafe { take_owned_c_string(err_ptr) };

    if ok {
        Ok(prev.unwrap_or_default())
    } else {
        Err(err.unwrap_or_else(|| "sysfs apply failed".to_string()))
    }
}
