#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"

VERSION=$(grep -m1 '^version' "${ROOT_DIR}/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/')
APP_ID="io.github.antux912012.Mithrandir"
FEDORA_BUILDER_IMAGE="${FEDORA_BUILDER_IMAGE:-localhost/fedora-latest-builder:latest}"
TARGET_ARCH="${1:-}"
if [[ "${TARGET_ARCH}" == "--arch" ]]; then
  TARGET_ARCH="${2:-}"
fi
if [[ -z "${TARGET_ARCH}" ]]; then
  HOST_ARCH=$(uname -m)
  if [[ "${HOST_ARCH}" == "aarch64" || "${HOST_ARCH}" == "arm64" ]]; then
    TARGET_ARCH="aarch64"
  else
    TARGET_ARCH="x86_64"
  fi
fi

if [[ "${TARGET_ARCH}" == "aarch64" || "${TARGET_ARCH}" == "arm64" ]]; then
  RPM_ARCH="aarch64"
  BIN_REL="target/aarch64-unknown-linux-gnu/release/mithrandir"
  BIN_PATH="${ROOT_DIR}/${BIN_REL}"
  RUST_IMAGE="localhost/mithrandir-arm64-builder:latest"
  CARGO_CMD="PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_PATH=/usr/lib/aarch64-linux-gnu/pkgconfig CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc cargo build --release --features gui --target aarch64-unknown-linux-gnu"
else
  RPM_ARCH="x86_64"
  BIN_REL="target/release/mithrandir"
  HELPER_REL="target/release/mithrandir-glamdring-helper"
  BIN_PATH="${ROOT_DIR}/${BIN_REL}"
  RUST_IMAGE="localhost/mithrandir-rust-builder:latest"
  CARGO_CMD="cargo build --release --features 'gui,ai'"
fi
RPM_NAME="mithrandir-${VERSION}-1.${RPM_ARCH}.rpm"

echo "==> Building Mithrandir RPM package (${RPM_NAME})..."

if [[ ! -f "${BIN_PATH}" ]]; then
  echo "==> Release binary not found, compiling first (${RPM_ARCH})..."
  podman run --rm --network=none \
    -v /run/media/antonio/DevDisk/Projects/.cargo-podman-cache:/root/.cargo \
    -v "${ROOT_DIR}:/workspace" -w /workspace "${RUST_IMAGE}" \
    bash -c "${CARGO_CMD}"
fi

RPM_TOP="${ROOT_DIR}/target/pkg-rpm-${RPM_ARCH}"
rm -rf "${RPM_TOP}"
mkdir -p "${RPM_TOP}"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}

cat > "${RPM_TOP}/SPECS/mithrandir.spec" << EOF
%global debug_package %{nil}
Name:           mithrandir
Version:        ${VERSION}
Release:        1%{?dist}
Summary:        Native GTK4 & Libadwaita Linux System Optimizer, Cleaner & CachyOS Power Manager
License:        GPL-3.0-or-later
URL:            https://github.com/Antux912012/mithrandir
Requires:       gtk4 libadwaita glib2 polkit hicolor-icon-theme

%description
Blazing-fast native GNU/Linux system optimizer, multi-threaded deep cache
cleaner, CachyOS BORE scheduler controller, hardware inspector, and AI
optimization assistant written in Rust with GTK4 and Libadwaita.

%install
mkdir -p %{buildroot}%{_bindir}
mkdir -p %{buildroot}%{_libexecdir}
mkdir -p %{buildroot}%{_datadir}/applications
mkdir -p %{buildroot}%{_datadir}/glib-2.0/schemas
mkdir -p %{buildroot}%{_datadir}/metainfo
mkdir -p %{buildroot}%{_datadir}/polkit-1/actions
mkdir -p %{buildroot}%{_datadir}/icons/hicolor
mkdir -p %{buildroot}%{_udevrulesdir}

install -m 755 /workspace/${BIN_REL} %{buildroot}%{_bindir}/mithrandir
if [ -f /workspace/${HELPER_REL:-target/release/mithrandir-glamdring-helper} ]; then
  install -m 755 /workspace/${HELPER_REL:-target/release/mithrandir-glamdring-helper} %{buildroot}%{_libexecdir}/mithrandir-glamdring-helper
fi
ln -sf /usr/bin/mithrandir %{buildroot}%{_bindir}/mithrandir-rs
install -m 644 /workspace/data/${APP_ID}.desktop %{buildroot}%{_datadir}/applications/${APP_ID}.desktop
install -m 644 /workspace/data/${APP_ID}.gschema.xml %{buildroot}%{_datadir}/glib-2.0/schemas/${APP_ID}.gschema.xml
install -m 644 /workspace/data/${APP_ID}.metainfo.xml %{buildroot}%{_datadir}/metainfo/${APP_ID}.metainfo.xml
install -m 644 /workspace/data/${APP_ID}.policy %{buildroot}%{_datadir}/polkit-1/actions/${APP_ID}.policy
install -m 644 /workspace/data/99-mithrandir-power.rules %{buildroot}%{_udevrulesdir}/99-mithrandir-power.rules
cp -r /workspace/data/icons/hicolor/* %{buildroot}%{_datadir}/icons/hicolor/

%post
/usr/bin/glib-compile-schemas %{_datadir}/glib-2.0/schemas >/dev/null 2>&1 || :
/usr/bin/gtk-update-icon-cache -f -t %{_datadir}/icons/hicolor >/dev/null 2>&1 || :

%files
%{_bindir}/mithrandir
%{_bindir}/mithrandir-rs
%{_libexecdir}/mithrandir-glamdring-helper
%{_datadir}/applications/${APP_ID}.desktop
%{_datadir}/glib-2.0/schemas/${APP_ID}.gschema.xml
%{_datadir}/metainfo/${APP_ID}.metainfo.xml
%{_datadir}/polkit-1/actions/${APP_ID}.policy
%{_udevrulesdir}/99-mithrandir-power.rules
%{_datadir}/icons/hicolor/*
EOF

podman run --rm --network=none \
  -v "${ROOT_DIR}:/workspace" -w /workspace "${FEDORA_BUILDER_IMAGE}" \
  rpmbuild -bb --define "_topdir /workspace/target/pkg-rpm-${RPM_ARCH}" --target "${RPM_ARCH}" "/workspace/target/pkg-rpm-${RPM_ARCH}/SPECS/mithrandir.spec"

BUILT_RPM=$(find "${RPM_TOP}/RPMS" -name "mithrandir-*.rpm" | head -n1)
cp "${BUILT_RPM}" "${ROOT_DIR}/${RPM_NAME}"

echo "==> RPM package generated successfully at:"
echo "    ${ROOT_DIR}/${RPM_NAME}"
