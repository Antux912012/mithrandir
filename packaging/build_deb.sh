#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"

cd "${ROOT_DIR}"

VERSION=$(grep -m1 '^version' "${ROOT_DIR}/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/')
APP_ID="io.github.antux912012.Mithrandir"
DEB_BUILDER_IMAGE="${DEB_BUILDER_IMAGE:-localhost/ubuntu-26.04-builder:latest}"
TARGET_ARCH="${1:-}"
if [[ "${TARGET_ARCH}" == "--arch" ]]; then
  TARGET_ARCH="${2:-}"
fi
if [[ -z "${TARGET_ARCH}" ]]; then
  HOST_ARCH=$(uname -m)
  if [[ "${HOST_ARCH}" == "aarch64" || "${HOST_ARCH}" == "arm64" ]]; then
    TARGET_ARCH="arm64"
  else
    TARGET_ARCH="amd64"
  fi
fi

if [[ "${TARGET_ARCH}" == "aarch64" || "${TARGET_ARCH}" == "arm64" ]]; then
  DEB_ARCH="arm64"
  RUST_TARGET="aarch64-unknown-linux-gnu"
  BIN_PATH="${ROOT_DIR}/target/${RUST_TARGET}/release/mithrandir"
  RUST_IMAGE="localhost/mithrandir-arm64-builder:latest"
  CARGO_CMD="PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_PATH=/usr/lib/aarch64-linux-gnu/pkgconfig CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc cargo build --release --features gui --target ${RUST_TARGET}"
else
  DEB_ARCH="amd64"
  RUST_TARGET=""
  BIN_PATH="${ROOT_DIR}/target/release/mithrandir"
  HELPER_PATH="${ROOT_DIR}/target/release/mithrandir-glamdring-helper"
  RUST_IMAGE="${DEB_BUILDER_IMAGE}"
  CARGO_CMD="cargo build --release --features 'gui,ai'"
fi
DEB_NAME="mithrandir_${VERSION}_${DEB_ARCH}.deb"
PKG_DIR="${ROOT_DIR}/target/pkg-deb-${DEB_ARCH}"

echo "==> Building Mithrandir Debian package (${DEB_NAME})..."

if [[ ! -f "${BIN_PATH}" ]]; then
  echo "==> Compiling release binary (${DEB_ARCH})..."
  podman run --rm --network=none \
    -v /run/media/antonio/DevDisk/Projects/.cargo-podman-cache:/root/.cargo \
    -v "${ROOT_DIR}:/workspace" -w /workspace "${RUST_IMAGE}" \
    bash -c "${CARGO_CMD}"
fi

rm -rf "${PKG_DIR}"
mkdir -p "${PKG_DIR}/DEBIAN"
mkdir -p "${PKG_DIR}/usr/bin"
mkdir -p "${PKG_DIR}/usr/libexec"
mkdir -p "${PKG_DIR}/usr/share/applications"
mkdir -p "${PKG_DIR}/usr/share/glib-2.0/schemas"
mkdir -p "${PKG_DIR}/usr/share/metainfo"
mkdir -p "${PKG_DIR}/usr/share/polkit-1/actions"
mkdir -p "${PKG_DIR}/usr/lib/udev/rules.d"
mkdir -p "${PKG_DIR}/usr/share/icons/hicolor"

install -m 755 "${BIN_PATH}" "${PKG_DIR}/usr/bin/mithrandir"
if [[ -f "${HELPER_PATH:-${ROOT_DIR}/target/release/mithrandir-glamdring-helper}" ]]; then
  install -m 755 "${HELPER_PATH:-${ROOT_DIR}/target/release/mithrandir-glamdring-helper}" "${PKG_DIR}/usr/libexec/mithrandir-glamdring-helper"
fi
install -m 644 "${ROOT_DIR}/data/${APP_ID}.desktop" "${PKG_DIR}/usr/share/applications/${APP_ID}.desktop"
install -m 644 "${ROOT_DIR}/data/${APP_ID}.gschema.xml" "${PKG_DIR}/usr/share/glib-2.0/schemas/${APP_ID}.gschema.xml"
install -m 644 "${ROOT_DIR}/data/${APP_ID}.metainfo.xml" "${PKG_DIR}/usr/share/metainfo/${APP_ID}.metainfo.xml"
install -m 644 "${ROOT_DIR}/data/${APP_ID}.policy" "${PKG_DIR}/usr/share/polkit-1/actions/${APP_ID}.policy"
install -m 644 "${ROOT_DIR}/data/99-mithrandir-power.rules" "${PKG_DIR}/usr/lib/udev/rules.d/99-mithrandir-power.rules"
cp -r "${ROOT_DIR}/data/icons/hicolor/"* "${PKG_DIR}/usr/share/icons/hicolor/"

cat > "${PKG_DIR}/DEBIAN/control" <<EOF
Package: mithrandir
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${DEB_ARCH}
Maintainer: Antonio De Gaetano <antux912012@users.noreply.github.com>
Depends: libgtk-4-1, libadwaita-1-0, libglib2.0-0, policykit-1 | pkexec, hicolor-icon-theme
Homepage: https://github.com/Antux912012/mithrandir
Description: Native GTK4 & Libadwaita GNU/Linux System Optimizer & Cleaner
 Mithrandir is a high-performance system maintenance suite, deep cache cleaner,
 BORE scheduler manager, and hardware power utility written in Rust.
EOF

podman run --rm --network=none \
  -v "${ROOT_DIR}:/workspace" -w /workspace "${DEB_BUILDER_IMAGE}" \
  dpkg-deb --build --root-owner-group "target/pkg-deb-${DEB_ARCH}" "${DEB_NAME}"

echo "==> Debian package generated successfully at:"
echo "    ${ROOT_DIR}/${DEB_NAME}"
