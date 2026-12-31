// SPDX-FileCopyrightText: 2026 Antonio De Gaetano <antux912012@users.noreply.github.com>
// SPDX-License-Identifier: GPL-3.0-or-later

//! Build script that compiles the C++20 Narya static library and, when `gui` is
//! enabled, compiles the bundled Papirus icon GResource for Mithrandir.

use std::env;
use std::path::PathBuf;
use std::process::Command;

const NARYA_HEADER: &str = "src/native/narya_ffi.h";
const NARYA_SOURCES: &[&str] = &[
    "src/native/narya_cleaner.cpp",
    "src/native/narya_psi.cpp",
    "src/native/narya_sysfs_tx.cpp",
];

fn compile_narya_cpp(out_dir: &PathBuf) {
    println!("cargo:rerun-if-changed={NARYA_HEADER}");
    for src in NARYA_SOURCES {
        println!("cargo:rerun-if-changed={src}");
    }

    let cxx = env::var("CXX").unwrap_or_else(|_| "g++".to_string());
    let ar = env::var("AR").unwrap_or_else(|_| "ar".to_string());

    let mut objects = Vec::with_capacity(NARYA_SOURCES.len());
    for src in NARYA_SOURCES {
        let stem = PathBuf::from(src)
            .file_stem()
            .expect("source file has stem")
            .to_string_lossy()
            .into_owned();
        let obj = out_dir.join(format!("{stem}.o"));

        let status = Command::new(&cxx)
            .args([
                "-std=c++20",
                "-O2",
                "-fPIC",
                "-Wall",
                "-Wextra",
                "-Wpedantic",
                "-Werror",
                "-Isrc/native",
                "-c",
                src,
                "-o",
            ])
            .arg(&obj)
            .status()
            .unwrap_or_else(|e| panic!("Failed to execute {cxx} for {src}: {e}"));

        assert!(
            status.success(),
            "{cxx} failed compiling {src} with status {status}"
        );
        objects.push(obj);
    }

    let archive = out_dir.join("libmithrandir_narya.a");
    let status = Command::new(&ar)
        .arg("rcs")
        .arg(&archive)
        .args(&objects)
        .status()
        .unwrap_or_else(|e| panic!("Failed to execute {ar}: {e}"));

    assert!(status.success(), "{ar} exited with status {status}");

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=mithrandir_narya");
    println!("cargo:rustc-link-lib=stdc++");
}

fn main() {
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("Cargo must set OUT_DIR"));
    compile_narya_cpp(&out_dir);

    println!("cargo:rerun-if-changed=data/mithrandir.gresource.xml");
    println!("cargo:rerun-if-changed=data/icons/papirus");

    if env::var_os("CARGO_FEATURE_GUI").is_none() {
        return;
    }

    let target_file = out_dir.join("mithrandir.gresource");

    let status = Command::new("glib-compile-resources")
        .arg("--sourcedir=data")
        .arg(format!("--target={}", target_file.display()))
        .arg("data/mithrandir.gresource.xml")
        .status()
        .expect("Failed to execute glib-compile-resources");

    assert!(
        status.success(),
        "glib-compile-resources exited with status {status}"
    );
}
