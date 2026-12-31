#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"

cd "${ROOT_DIR}"

VERSION=$(grep -m1 '^version' "${ROOT_DIR}/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/')
APP_ID="io.github.antux912012.Mithrandir"
FEDORA_BUILDER_IMAGE="${FEDORA_BUILDER_IMAGE:-localhost/fedora-latest-builder:latest}"
TARGET_ARCH="${1:-}"
if [[ "${TARGET_ARCH}" == "--arch" ]]; then
  TARGET_ARCH="${2:-}"
fi
if [[ -z "${TARGET_ARCH}" ]]; then
  TARGET_ARCH=$(uname -m)
fi
if [[ "${TARGET_ARCH}" == "aarch64" || "${TARGET_ARCH}" == "arm64" ]]; then
  FP_ARCH="aarch64"
  BIN_PATH="${ROOT_DIR}/target/aarch64-unknown-linux-gnu/release/mithrandir"
  RUST_IMAGE="localhost/mithrandir-arm64-builder:latest"
  CARGO_CMD="PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_PATH=/usr/lib/aarch64-linux-gnu/pkgconfig CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc cargo build --release --features gui --target aarch64-unknown-linux-gnu"
else
  FP_ARCH="x86_64"
  BIN_PATH="${ROOT_DIR}/target/release/mithrandir"
  HELPER_PATH="${ROOT_DIR}/target/release/mithrandir-glamdring-helper"
  RUST_IMAGE="localhost/mithrandir-rust-builder:latest"
  CARGO_CMD="cargo build --release --features 'gui,ai'"
fi
BUNDLE_PATH="${ROOT_DIR}/mithrandir_${VERSION}_${FP_ARCH}.flatpak"

echo "==> Staging Mithrandir Flatpak build (v${VERSION}, ${FP_ARCH})..."

# Ensure release binary exists
if [[ ! -f "${BIN_PATH}" ]]; then
  echo "==> Building Release Binary with GTK4 and Libadwaita (${FP_ARCH})..."
  podman run --rm --network=none \
    -v /run/media/antonio/DevDisk/Projects/.cargo-podman-cache:/root/.cargo \
    -v "${ROOT_DIR}:/workspace" -w /workspace "${RUST_IMAGE}" \
    bash -c "${CARGO_CMD}"
fi

echo "==> Validating Desktop Entry and AppStream MetaInfo inside Podman container..."
podman run --rm --network=none \
  -v "${ROOT_DIR}:/workspace" -w /workspace "${FEDORA_BUILDER_IMAGE}" \
  bash -c "desktop-file-validate data/${APP_ID}.desktop && appstreamcli validate --no-net --explain data/${APP_ID}.metainfo.xml"

BUILD_DIR="${ROOT_DIR}/target/pkg-flatpak-${FP_ARCH}"
REPO_DIR="${ROOT_DIR}/target/repo-flatpak-${FP_ARCH}"
rm -rf "${BUILD_DIR}" "${REPO_DIR}"
mkdir -p "${BUILD_DIR}" "${REPO_DIR}"

echo "==> Initializing Flatpak environment with native flatpak tool (${FP_ARCH})..."
flatpak build-init --arch="${FP_ARCH}" "${BUILD_DIR}" "${APP_ID}" org.gnome.Platform org.gnome.Platform 51

echo "==> Staging application files into /app..."
mkdir -p "${BUILD_DIR}/files"/{bin,libexec,share/applications,share/glib-2.0/schemas,share/metainfo,share/icons/hicolor,share/mithrandir/screenshots,share/app-info/media/${APP_ID}}
install -m 755 "${BIN_PATH}" "${BUILD_DIR}/files/bin/mithrandir"
if [[ -f "${HELPER_PATH:-${ROOT_DIR}/target/release/mithrandir-glamdring-helper}" ]]; then
  install -m 755 "${HELPER_PATH:-${ROOT_DIR}/target/release/mithrandir-glamdring-helper}" "${BUILD_DIR}/files/libexec/mithrandir-glamdring-helper"
fi
install -m 644 "${ROOT_DIR}/data/${APP_ID}.desktop" "${BUILD_DIR}/files/share/applications/${APP_ID}.desktop"
install -m 644 "${ROOT_DIR}/data/${APP_ID}.gschema.xml" "${BUILD_DIR}/files/share/glib-2.0/schemas/${APP_ID}.gschema.xml"
install -m 644 "${ROOT_DIR}/data/${APP_ID}.metainfo.xml" "${BUILD_DIR}/files/share/metainfo/${APP_ID}.metainfo.xml"
cp -r "${ROOT_DIR}/data/icons/hicolor/"* "${BUILD_DIR}/files/share/icons/hicolor/"

# Stage screenshots for Software Center and offline media caches
if [[ -d "${ROOT_DIR}/data/screenshots" ]]; then
  echo "==> Staging application screenshots into AppStream media paths..."
  cp "${ROOT_DIR}/data/screenshots/"* "${BUILD_DIR}/files/share/mithrandir/screenshots/"
  cp "${ROOT_DIR}/data/screenshots/"* "${BUILD_DIR}/files/share/app-info/media/${APP_ID}/"
fi

glib-compile-schemas "${BUILD_DIR}/files/share/glib-2.0/schemas"

# Generate AppStream catalog metadata and cached icons for Software Center
echo "==> Composing AppStream metadata catalog for Software Centers..."
podman run --rm --network=none \
  -v "${ROOT_DIR}:/workspace" "${FEDORA_BUILDER_IMAGE}" \
  appstream-compose --prefix="/workspace/target/pkg-flatpak-${FP_ARCH}/files" --basename="${APP_ID}" --origin=flatpak "${APP_ID}"

echo "==> Finalizing Flatpak permissions and metadata..."
flatpak build-finish "${BUILD_DIR}" \
  --command=mithrandir \
  --share=network \
  --share=ipc \
  --socket=fallback-x11 \
  --socket=wayland \
  --device=dri \
  --filesystem=home \
  --filesystem=~/.var/app \
  --talk-name=org.freedesktop.Flatpak \
  --system-talk-name=org.freedesktop.systemd1 \
  --talk-name=org.freedesktop.secrets \
  --talk-name=org.kde.StatusNotifierWatcher \
  --system-talk-name=org.freedesktop.UPower.PowerProfiles \
  --system-talk-name=net.hadess.PowerProfiles

echo "==> Exporting to OSTree repository..."
flatpak build-export --arch="${FP_ARCH}" "${REPO_DIR}" "${BUILD_DIR}" master

echo "==> Updating OSTree repository AppStream catalog and summary..."
flatpak build-update-repo --generate-static-deltas "${REPO_DIR}"

echo "==> Exporting Flatpak Single-File Bundle..."
flatpak build-bundle --arch="${FP_ARCH}" "${REPO_DIR}" "${BUNDLE_PATH}" "${APP_ID}" master
if [[ "${FP_ARCH}" == "x86_64" ]]; then
  cp "${BUNDLE_PATH}" "${ROOT_DIR}/mithrandir_${VERSION}.flatpak"
fi

echo "==> Flatpak bundle generated successfully at:"
echo "    ${BUNDLE_PATH}"
