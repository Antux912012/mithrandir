// SPDX-FileCopyrightText: 2026 Antonio De Gaetano <antux912012@users.noreply.github.com>
// SPDX-License-Identifier: GPL-3.0-or-later

#include "narya_ffi.h"

#include <cerrno>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <dirent.h>
#include <fcntl.h>
#include <linux/openat2.h>
#include <string>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <unistd.h>

namespace {

char *dup_string(const std::string &s) {
    return strdup(s.c_str());
}

bool has_parent_traversal(const char *rel) {
    if (rel == nullptr || rel[0] == '\0' || rel[0] == '/') {
        return true;
    }
    std::string_view sv(rel);
    size_t pos = 0;
    while (pos < sv.size()) {
        size_t slash = sv.find('/', pos);
        std::string_view part = (slash == std::string_view::npos)
            ? sv.substr(pos)
            : sv.substr(pos, slash - pos);
        if (part == "..") {
            return true;
        }
        if (slash == std::string_view::npos) {
            break;
        }
        pos = slash + 1;
    }
    return false;
}

bool mkdir_p(const std::string &path, mode_t mode) {
    if (path.empty()) {
        return false;
    }
    std::string cur;
    cur.reserve(path.size());
    for (size_t i = 0; i < path.size(); ++i) {
        cur.push_back(path[i]);
        if (path[i] == '/' || i + 1 == path.size()) {
            if (cur == "/") {
                continue;
            }
            if (mkdir(cur.c_str(), mode) != 0 && errno != EEXIST) {
                return false;
            }
        }
    }
    struct stat st{};
    return lstat(path.c_str(), &st) == 0 && S_ISDIR(st.st_mode);
}

int open_beneath_dir(int root_fd, const char *rel_path) {
    struct open_how how{};
    how.flags = O_RDONLY | O_DIRECTORY | O_CLOEXEC;
    how.resolve = RESOLVE_NO_SYMLINKS | RESOLVE_BENEATH;
    long fd = syscall(SYS_openat2, root_fd, rel_path, &how, sizeof(how));
    if (fd >= 0 || errno != ENOSYS) {
        return static_cast<int>(fd);
    }
    // Component-by-component openat fallback for kernels/seccomp without openat2.
    int cur = dup(root_fd);
    if (cur < 0) {
        return -1;
    }
    std::string_view sv(rel_path);
    size_t pos = 0;
    while (pos < sv.size()) {
        size_t slash = sv.find('/', pos);
        std::string part = std::string(
            (slash == std::string_view::npos) ? sv.substr(pos) : sv.substr(pos, slash - pos)
        );
        if (!part.empty() && part != ".") {
            if (part == "..") {
                close(cur);
                errno = EXDEV;
                return -1;
            }
            int next = openat(cur, part.c_str(), O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
            close(cur);
            if (next < 0) {
                return -1;
            }
            cur = next;
        }
        if (slash == std::string_view::npos) {
            break;
        }
        pos = slash + 1;
    }
    return cur;
}

bool copy_file_fd_to_fd(int src_fd, int dst_fd) {
    char buf[16384];
    for (;;) {
        ssize_t n = read(src_fd, buf, sizeof(buf));
        if (n == 0) {
            return true;
        }
        if (n < 0) {
            if (errno == EINTR) {
                continue;
            }
            return false;
        }
        ssize_t written = 0;
        while (written < n) {
            ssize_t w = write(dst_fd, buf + written, static_cast<size_t>(n - written));
            if (w < 0) {
                if (errno == EINTR) {
                    continue;
                }
                return false;
            }
            written += w;
        }
    }
}

void move_dir_contents_recursive(
    int src_dir_fd,
    int dst_dir_fd,
    time_t now_sec,
    uint64_t min_age_seconds,
    NaryaCleanResult *out_result
) {
    int dup_fd = dup(src_dir_fd);
    if (dup_fd < 0) {
        return;
    }
    DIR *dir = fdopendir(dup_fd);
    if (dir == nullptr) {
        close(dup_fd);
        return;
    }

    struct dirent *entry = nullptr;
    while ((entry = readdir(dir)) != nullptr) {
        if (strcmp(entry->d_name, ".") == 0 || strcmp(entry->d_name, "..") == 0) {
            continue;
        }

        struct stat st{};
        if (fstatat(src_dir_fd, entry->d_name, &st, AT_SYMLINK_NOFOLLOW) != 0) {
            continue;
        }

        if (S_ISLNK(st.st_mode)) {
            out_result->skipped_symlinks += 1;
            continue;
        }

        if (S_ISDIR(st.st_mode)) {
            int sub_src = openat(src_dir_fd, entry->d_name, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
            if (sub_src < 0) {
                continue;
            }
            if (mkdirat(dst_dir_fd, entry->d_name, 0700) != 0 && errno != EEXIST) {
                close(sub_src);
                continue;
            }
            int sub_dst = openat(dst_dir_fd, entry->d_name, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
            if (sub_dst >= 0) {
                move_dir_contents_recursive(sub_src, sub_dst, now_sec, min_age_seconds, out_result);
                close(sub_dst);
            }
            close(sub_src);
            (void)unlinkat(src_dir_fd, entry->d_name, AT_REMOVEDIR);
            continue;
        }

        if (!S_ISREG(st.st_mode)) {
            continue;
        }

        if (min_age_seconds > 0 && st.st_mtime > 0) {
            if (st.st_mtime > now_sec) {
                continue;
            }
            uint64_t age = static_cast<uint64_t>(now_sec - st.st_mtime);
            if (age < min_age_seconds) {
                continue;
            }
        }

        if (renameat(src_dir_fd, entry->d_name, dst_dir_fd, entry->d_name) == 0) {
            out_result->bytes_moved += static_cast<uint64_t>(st.st_size);
            out_result->files_moved += 1;
        } else if (errno == EXDEV) {
            int sfd = openat(src_dir_fd, entry->d_name, O_RDONLY | O_NOFOLLOW | O_CLOEXEC);
            if (sfd < 0) {
                continue;
            }
            int dfd = openat(dst_dir_fd, entry->d_name, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0600);
            if (dfd < 0) {
                close(sfd);
                continue;
            }
            bool copied = copy_file_fd_to_fd(sfd, dfd);
            close(sfd);
            close(dfd);
            if (copied) {
                if (unlinkat(src_dir_fd, entry->d_name, 0) == 0) {
                    out_result->bytes_moved += static_cast<uint64_t>(st.st_size);
                    out_result->files_moved += 1;
                } else {
                    (void)unlinkat(dst_dir_fd, entry->d_name, 0);
                }
            } else {
                (void)unlinkat(dst_dir_fd, entry->d_name, 0);
            }
        }
    }

    closedir(dir);
}

} // namespace

extern "C" void narya_free(char *ptr) {
    free(ptr);
}

extern "C" void narya_clean_result_clear(NaryaCleanResult *res) {
    if (res == nullptr) {
        return;
    }
    free(res->quarantine_batch_dir);
    free(res->error_message);
    res->quarantine_batch_dir = nullptr;
    res->error_message = nullptr;
    res->ok = false;
    res->bytes_moved = 0;
    res->files_moved = 0;
    res->skipped_symlinks = 0;
}

extern "C" void narya_quarantine_dir_contents(
    const char *allowed_root,
    const char *target_rel_path,
    const char *quarantine_base_dir,
    uint64_t min_age_seconds,
    NaryaCleanResult *out_result
) {
    if (out_result == nullptr) {
        return;
    }
    out_result->ok = false;
    out_result->bytes_moved = 0;
    out_result->files_moved = 0;
    out_result->skipped_symlinks = 0;
    out_result->quarantine_batch_dir = nullptr;
    out_result->error_message = nullptr;

    try {
        if (allowed_root == nullptr || target_rel_path == nullptr || quarantine_base_dir == nullptr) {
            out_result->error_message = dup_string("Null path argument");
            return;
        }
        if (has_parent_traversal(target_rel_path)) {
            out_result->error_message = dup_string("Invalid relative path (absolute or '..' traversal rejected)");
            return;
        }

        int root_fd = open(allowed_root, O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW);
        if (root_fd < 0) {
            out_result->error_message = dup_string(std::string("Failed to open allowed_root: ") + strerror(errno));
            return;
        }

        int target_fd = open_beneath_dir(root_fd, target_rel_path);
        close(root_fd);
        if (target_fd < 0) {
            out_result->error_message = dup_string(std::string("openat2 rejected target_rel_path: ") + strerror(errno));
            return;
        }

        auto now = std::chrono::system_clock::now();
        auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(now.time_since_epoch()).count();
        std::string batch_dir = std::string(quarantine_base_dir) + "/batch-" + std::to_string(ns) + "-" + std::to_string(getpid());
        if (!mkdir_p(batch_dir, 0700)) {
            close(target_fd);
            out_result->error_message = dup_string(std::string("Failed to create quarantine dir: ") + strerror(errno));
            return;
        }

        int dst_fd = open(batch_dir.c_str(), O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW);
        if (dst_fd < 0) {
            close(target_fd);
            out_result->error_message = dup_string(std::string("Failed to open quarantine dir: ") + strerror(errno));
            return;
        }

        time_t now_sec = std::chrono::system_clock::to_time_t(now);
        move_dir_contents_recursive(target_fd, dst_fd, now_sec, min_age_seconds, out_result);
        close(dst_fd);
        close(target_fd);

        if (out_result->files_moved == 0) {
            (void)rmdir(batch_dir.c_str());
        } else {
            out_result->quarantine_batch_dir = dup_string(batch_dir);
        }
        out_result->ok = true;
    } catch (const std::exception &e) {
        out_result->ok = false;
        out_result->error_message = dup_string(e.what());
    } catch (...) {
        out_result->ok = false;
        out_result->error_message = dup_string("Unknown C++ exception in narya_quarantine_dir_contents");
    }
}
