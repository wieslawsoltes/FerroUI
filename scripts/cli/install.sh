#!/usr/bin/env bash
# Installs the prebuilt `ferroui` CLI binary from GitHub Releases with SHA-256 verification.
#
#   curl -fsSL https://raw.githubusercontent.com/wieslawsoltes/FerroUI/main/scripts/cli/install.sh | bash
#   FERROUI_VERSION=v0.7.0-preview.1 FERROUI_INSTALL_DIR=$HOME/.local/bin ./install.sh
set -euo pipefail

REPO="${FERROUI_REPO:-wieslawsoltes/FerroUI}"
VERSION="${FERROUI_VERSION:-latest}"
INSTALL_DIR="${FERROUI_INSTALL_DIR:-$HOME/.local/bin}"

OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS" in
  Darwin) os_part="apple-darwin" ;;
  Linux)  os_part="unknown-linux-gnu" ;;
  *) echo "error: unsupported OS: $OS" >&2; exit 1 ;;
esac

case "$ARCH" in
  arm64|aarch64) arch_part="aarch64" ;;
  x86_64|amd64)  arch_part="x86_64" ;;
  *) echo "error: unsupported architecture: $ARCH" >&2; exit 1 ;;
esac

TARGET="${arch_part}-${os_part}"
ASSET="ferroui-${TARGET}.tar.gz"
SHA_ASSET="${ASSET}.sha256"

if [ "$VERSION" = "latest" ]; then
  BASE_URL="https://github.com/${REPO}/releases/latest/download"
else
  BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "Downloading ${ASSET} from ${BASE_URL}..."
curl --proto '=https' --tlsv1.2 -fsSL "${BASE_URL}/${ASSET}" -o "${TMP_DIR}/${ASSET}"
curl --proto '=https' --tlsv1.2 -fsSL "${BASE_URL}/${SHA_ASSET}" -o "${TMP_DIR}/${SHA_ASSET}"

EXPECTED_SHA="$(awk '{print $1}' "${TMP_DIR}/${SHA_ASSET}")"
if command -v sha256sum >/dev/null 2>&1; then
  ACTUAL_SHA="$(sha256sum "${TMP_DIR}/${ASSET}" | awk '{print $1}')"
elif command -v shasum >/dev/null 2>&1; then
  ACTUAL_SHA="$(shasum -a 256 "${TMP_DIR}/${ASSET}" | awk '{print $1}')"
else
  echo "error: neither sha256sum nor shasum found" >&2
  exit 1
fi

if [ "$ACTUAL_SHA" != "$EXPECTED_SHA" ]; then
  echo "error: SHA-256 verification failed (expected ${EXPECTED_SHA}, got ${ACTUAL_SHA})" >&2
  exit 1
fi

tar -xzf "${TMP_DIR}/${ASSET}" -C "${TMP_DIR}"
mkdir -p "${INSTALL_DIR}"
install -m 755 "${TMP_DIR}/ferroui" "${INSTALL_DIR}/ferroui"

echo "Installed ferroui to ${INSTALL_DIR}/ferroui"
case ":${PATH}:" in
  *":${INSTALL_DIR}:"*) ;;
  *) echo "Add ${INSTALL_DIR} to your PATH: export PATH=\"${INSTALL_DIR}:\$PATH\"" ;;
esac
"${INSTALL_DIR}/ferroui" --version
