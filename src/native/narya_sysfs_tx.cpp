// SPDX-FileCopyrightText: 2026 Antonio De Gaetano <antux912012@users.noreply.github.com>
// SPDX-License-Identifier: GPL-3.0-or-later

#include "narya_ffi.h"

#include <cctype>
#include <cerrno>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <string>
#include <string_view>
#include <unistd.h>

namespace {

bool starts_with(std::string_view s, std::string_view prefix) {
    return s.size() >= prefix.size() && s.substr(0, prefix.size()) == prefix;
}

bool contains_traversal(std::string_view s) {
    size_t pos = 0;
    while (pos < s.size()) {
        size_t slash = s.find('/', pos);
        std::string_view part = (slash == std::string_view::npos)
            ? s.substr(pos)
            : s.substr(pos, slash - pos);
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

std::string trim_trailing_newlines(std::string s) {
    while (!s.empty() && (s.back() == '\n' || s.back() == '\r')) {
        s.pop_back();
    }
    return s;
}

bool read_file_nofollow(const char *path, std::string &out, std::string &err) {
    int fd = open(path, O_RDONLY | O_NOFOLLOW | O_CLOEXEC);
    if (fd < 0) {
        err = std::string("open(read) failed: ") + strerror(errno);
        return false;
    }
    out.clear();
    char buf[512];
    for (;;) {
        ssize_t n = read(fd, buf, sizeof(buf));
        if (n == 0) {
            break;
        }
        if (n < 0) {
            if (errno == EINTR) {
                continue;
            }
            err = std::string("read failed: ") + strerror(errno);
            close(fd);
            return false;
        }
        out.append(buf, static_cast<size_t>(n));
        if (out.size() > 65536) {
            break;
        }
    }
    close(fd);
    return true;
}

bool write_file_nofollow(const char *path, const std::string &value, std::string &err) {
    int fd = open(path, O_WRONLY | O_NOFOLLOW | O_CLOEXEC);
    if (fd < 0) {
        err = std::string("open(write) failed: ") + strerror(errno);
        return false;
    }
    size_t offset = 0;
    while (offset < value.size()) {
        ssize_t w = write(fd, value.data() + offset, value.size() - offset);
        if (w < 0) {
            if (errno == EINTR) {
                continue;
            }
            err = std::string("write failed: ") + strerror(errno);
            close(fd);
            return false;
        }
        offset += static_cast<size_t>(w);
    }
    close(fd);
    return true;
}

std::string extract_bracketed_token(const std::string &raw) {
    size_t l = raw.find('[');
    size_t r = raw.find(']', l == std::string::npos ? 0 : l);
    if (l != std::string::npos && r != std::string::npos && r > l + 1) {
        return raw.substr(l + 1, r - l - 1);
    }
    return raw;
}

bool is_aspm_policy_path(const char *path) {
    return path != nullptr && std::string_view(path) == "/sys/module/pcie_aspm/parameters/policy";
}

} // namespace

extern "C" bool narya_is_valid_sysfs_token(const char *token) {
    if (token == nullptr) {
        return false;
    }
    std::string_view sv(token);
    if (sv.empty() || sv.size() > 64) {
        return false;
    }
    for (unsigned char c : sv) {
        if (!std::isalnum(c) && c != '_' && c != '-') {
            return false;
        }
    }
    return true;
}

extern "C" bool narya_is_allowed_sysfs_path(const char *path) {
    if (path == nullptr || path[0] != '/') {
        return false;
    }
    std::string_view sv(path);
    if (contains_traversal(sv)) {
        return false;
    }
    if (sv == "/proc/sys/kernel/sched_bore"
        || sv == "/sys/module/pcie_aspm/parameters/policy"
        || sv == "/sys/devices/system/cpu/intel_pstate/no_turbo"
        || sv == "/sys/devices/system/cpu/cpufreq/boost") {
        return true;
    }
    if (starts_with(sv, "/sys/devices/system/cpu/cpu")) {
        size_t pos = std::string_view("/sys/devices/system/cpu/cpu").size();
        size_t digit_start = pos;
        while (pos < sv.size() && std::isdigit(static_cast<unsigned char>(sv[pos]))) {
            ++pos;
        }
        if (pos > digit_start) {
            std::string_view rest = sv.substr(pos);
            return rest == "/cpufreq/scaling_governor"
                || rest == "/cpufreq/energy_performance_preference";
        }
    }
    if (starts_with(sv, "/sys/bus/platform/drivers/amd_x3d_vcache/")
        && sv.size() > std::string_view("/sys/bus/platform/drivers/amd_x3d_vcache/amd_x3d_mode").size()
        && sv.substr(sv.size() - std::string_view("/amd_x3d_mode").size()) == "/amd_x3d_mode") {
        return true;
    }
    return false;
}

extern "C" bool narya_sysfs_apply_with_readback(
    const char *path,
    const char *value,
    char **previous_value_out,
    char **error_out
) {
    if (previous_value_out != nullptr) {
        *previous_value_out = nullptr;
    }
    if (error_out != nullptr) {
        *error_out = nullptr;
    }

    try {
        if (!narya_is_allowed_sysfs_path(path)) {
            if (error_out != nullptr) {
                *error_out = strdup("Disallowed sysfs/procfs path");
            }
            return false;
        }
        if (!narya_is_valid_sysfs_token(value)) {
            if (error_out != nullptr) {
                *error_out = strdup("Invalid sysfs token");
            }
            return false;
        }

        std::string prev;
        std::string err;
        if (!read_file_nofollow(path, prev, err)) {
            if (error_out != nullptr) {
                *error_out = strdup(err.c_str());
            }
            return false;
        }
        prev = trim_trailing_newlines(std::move(prev));
        if (is_aspm_policy_path(path)) {
            prev = extract_bracketed_token(prev);
        }

        std::string target(value);
        if (!write_file_nofollow(path, target, err)) {
            if (error_out != nullptr) {
                *error_out = strdup(err.c_str());
            }
            return false;
        }

        std::string readback;
        if (!read_file_nofollow(path, readback, err)) {
            std::string rb_err;
            (void)write_file_nofollow(path, prev, rb_err);
            if (error_out != nullptr) {
                *error_out = strdup((std::string("Readback failed: ") + err).c_str());
            }
            return false;
        }
        readback = trim_trailing_newlines(std::move(readback));
        if (is_aspm_policy_path(path)) {
            readback = extract_bracketed_token(readback);
        }

        if (readback != target) {
            std::string rb_err;
            (void)write_file_nofollow(path, prev, rb_err);
            if (error_out != nullptr) {
                *error_out = strdup(("Readback mismatch: expected '" + target + "', got '" + readback + "'").c_str());
            }
            return false;
        }

        if (previous_value_out != nullptr) {
            *previous_value_out = strdup(prev.c_str());
        }
        return true;
    } catch (const std::exception &e) {
        if (error_out != nullptr) {
            *error_out = strdup(e.what());
        }
        return false;
    } catch (...) {
        if (error_out != nullptr) {
            *error_out = strdup("Unknown C++ exception in narya_sysfs_apply_with_readback");
        }
        return false;
    }
}
