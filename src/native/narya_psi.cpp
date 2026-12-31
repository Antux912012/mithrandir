// SPDX-FileCopyrightText: 2026 Antonio De Gaetano <antux912012@users.noreply.github.com>
// SPDX-License-Identifier: GPL-3.0-or-later

#include "narya_ffi.h"

#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <sstream>
#include <string>

namespace {

bool parse_kv_double(const std::string &token, const std::string &prefix, double &out) {
    if (token.rfind(prefix, 0) != 0) {
        return false;
    }
    const char *start = token.c_str() + prefix.size();
    char *end = nullptr;
    double val = std::strtod(start, &end);
    if (end == start) {
        return false;
    }
    out = val;
    return true;
}

bool parse_kv_u64(const std::string &token, const std::string &prefix, uint64_t &out) {
    if (token.rfind(prefix, 0) != 0) {
        return false;
    }
    const char *start = token.c_str() + prefix.size();
    char *end = nullptr;
    unsigned long long val = std::strtoull(start, &end, 10);
    if (end == start) {
        return false;
    }
    out = static_cast<uint64_t>(val);
    return true;
}

} // namespace

extern "C" void narya_read_psi_memory(NaryaPsiMemory *out_psi) {
    if (out_psi == nullptr) {
        return;
    }
    out_psi->available = false;
    out_psi->some_avg10 = 0.0;
    out_psi->some_avg60 = 0.0;
    out_psi->some_avg300 = 0.0;
    out_psi->full_avg10 = 0.0;
    out_psi->full_total_us = 0;

    try {
        std::ifstream ifs("/proc/pressure/memory");
        if (!ifs.is_open()) {
            return;
        }
        std::string line;
        bool saw_some = false;
        while (std::getline(ifs, line)) {
            std::istringstream iss(line);
            std::string kind;
            if (!(iss >> kind)) {
                continue;
            }
            if (kind == "some") {
                saw_some = true;
                std::string tok;
                while (iss >> tok) {
                    (void)parse_kv_double(tok, "avg10=", out_psi->some_avg10);
                    (void)parse_kv_double(tok, "avg60=", out_psi->some_avg60);
                    (void)parse_kv_double(tok, "avg300=", out_psi->some_avg300);
                }
            } else if (kind == "full") {
                std::string tok;
                while (iss >> tok) {
                    (void)parse_kv_double(tok, "avg10=", out_psi->full_avg10);
                    (void)parse_kv_u64(tok, "total=", out_psi->full_total_us);
                }
            }
        }
        out_psi->available = saw_some;
    } catch (...) {
        out_psi->available = false;
    }
}
