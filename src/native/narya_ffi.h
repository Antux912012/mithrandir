// SPDX-FileCopyrightText: 2026 Antonio De Gaetano <antux912012@users.noreply.github.com>
// SPDX-License-Identifier: GPL-3.0-or-later

#ifndef MITHRANDIR_NARYA_FFI_H
#define MITHRANDIR_NARYA_FFI_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

void narya_free(char *ptr);

typedef struct {
    bool ok;
    uint64_t bytes_moved;
    uint64_t files_moved;
    uint64_t skipped_symlinks;
    char *quarantine_batch_dir;
    char *error_message;
} NaryaCleanResult;

void narya_quarantine_dir_contents(
    const char *allowed_root,
    const char *target_rel_path,
    const char *quarantine_base_dir,
    uint64_t min_age_seconds,
    NaryaCleanResult *out_result
);
void narya_clean_result_clear(NaryaCleanResult *res);

typedef struct {
    bool available;
    double some_avg10;
    double some_avg60;
    double some_avg300;
    double full_avg10;
    uint64_t full_total_us;
} NaryaPsiMemory;

void narya_read_psi_memory(NaryaPsiMemory *out_psi);

bool narya_is_valid_sysfs_token(const char *token);
bool narya_is_allowed_sysfs_path(const char *path);
bool narya_sysfs_apply_with_readback(
    const char *path,
    const char *value,
    char **previous_value_out,
    char **error_out
);

#ifdef __cplusplus
}
#endif
#endif /* MITHRANDIR_NARYA_FFI_H */
