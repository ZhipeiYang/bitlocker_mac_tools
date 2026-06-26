#!/bin/bash
# ============================================================================
# Build script: Download / compile macFUSE from source and bundle the
# installer .pkg into the project's resources directory.
#
# macFUSE is open source (LGPL-2.1).
#   Source: https://github.com/macfuse/macfuse
#   Releases: https://github.com/macfuse/macfuse/releases
#
# Since macFUSE is a macOS kernel extension / system extension, compiling
# from source requires:
#   - macOS 14+ SDK
#   - Xcode 15+ command line tools
#   - The macFUSE build system (Xcode project with submodules)
#
# This script provides TWO methods:
#   Method A (default):  Download the official release .dmg, extract the .pkg
#   Method B (source):   Clone source repo and build (requires full Xcode)
#
# Usage:  bash scripts/build-macfuse.sh [--from-source]
# ============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
RESOURCES_DIR="$PROJECT_DIR/src-tauri/resources"
PKG_DIR="$RESOURCES_DIR/pkg"

MACFUSE_VERSION="5.2.0"
MACFUSE_TAG="macfuse-${MACFUSE_VERSION}"

# --------------------------------------------------------------------------
# Colors
# --------------------------------------------------------------------------
RED='\033[0;31m'; GREEN='\033[0;32m'; YELLOW='\033[1;33m'; NC='\033[0m'
info()  { echo -e "${GREEN}[INFO]${NC} $*"; }
warn()  { echo -e "${YELLOW}[WARN]${NC} $*"; }
error() { echo -e "${RED}[ERROR]${NC} $*"; }

# --------------------------------------------------------------------------
# Extract .pkg from .dmg
# --------------------------------------------------------------------------
extract_pkg_from_dmg() {
    local dmg="$1"
    local mountpoint="/tmp/macfuse_mount_$$"

    info "Mounting DMG at $mountpoint ..."
    hdiutil attach "$dmg" -mountpoint "$mountpoint" -nobrowse -quiet
    trap "hdiutil detach '$mountpoint' -quiet 2>/dev/null; rm -rf '$mountpoint'" EXIT

    # Find the .pkg inside
    local pkg_src
    pkg_src=$(find "$mountpoint" -maxdepth 2 -name "*.pkg" -type d | head -1)
    if [ -z "$pkg_src" ]; then
        pkg_src=$(find "$mountpoint" -maxdepth 2 -name "*.pkg" -type f | head -1)
    fi

    if [ -z "$pkg_src" ]; then
        error "No .pkg found in the DMG"
        ls -la "$mountpoint"
        hdiutil detach "$mountpoint" -quiet
        exit 1
    fi

    info "Found installer: $pkg_src"

    mkdir -p "$PKG_DIR"
    local pkg_dest="$PKG_DIR/Install macFUSE.pkg"
    cp -R "$pkg_src" "$pkg_dest"
    info "Copied to: $pkg_dest"

    hdiutil detach "$mountpoint" -quiet
    trap - EXIT
    echo "$pkg_dest"
}

# --------------------------------------------------------------------------
# Method A: Download official release .dmg
# --------------------------------------------------------------------------
method_download() {
    local dmg_url="https://github.com/macfuse/macfuse/releases/download/${MACFUSE_TAG}/${MACFUSE_TAG}.dmg"
    local sha256_url="${dmg_url}.sha256"
    local dmg_file="/tmp/${MACFUSE_TAG}.dmg"

    info "Method A: Downloading macFUSE ${MACFUSE_VERSION} release DMG ..."
    info "  URL: $dmg_url"

    if [ -f "$dmg_file" ]; then
        info "Already downloaded at $dmg_file"
    else
        curl -L --retry 5 -o "$dmg_file" "$dmg_url"
        info "Download complete"
    fi

    # Verify SHA256 (optional - download checksum)
    info "Verifying SHA256 checksum ..."
    local expected_sha="09a4b4c23c1930af45335fc119696797da41562dec1630602d2db637f4804f27"
    local actual_sha
    actual_sha=$(shasum -a 256 "$dmg_file" | cut -d' ' -f1)
    if [ "$expected_sha" != "$actual_sha" ]; then
        error "SHA256 mismatch!"
        error "  Expected: $expected_sha"
        error "  Actual:   $actual_sha"
        exit 1
    fi
    info "SHA256 OK"

    extract_pkg_from_dmg "$dmg_file"
}

# --------------------------------------------------------------------------
# Method B: Build from source
# --------------------------------------------------------------------------
method_source() {
    local src_dir="/tmp/macfuse-source-$$"
    local repo_url="https://github.com/macfuse/macfuse.git"

    info "Method B: Cloning macFUSE source (tag: ${MACFUSE_TAG}) ..."
    git clone --depth 1 --branch "$MACFUSE_TAG" "$repo_url" "$src_dir"
    cd "$src_dir"

    info "Initializing submodules ..."
    git submodule update --init --recursive

    info "Building ..."
    # macFUSE uses an Xcode project; the main build script is build.sh
    if [ -f "./build.sh" ]; then
        bash ./build.sh
    else
        # Fallback: use xcodebuild directly
        xcodebuild -configuration Release \
            -scheme macFUSE \
            -derivedDataPath /tmp/macfuse-build-$$ \
            build 2>&1 | tail -20
    fi

    info "Looking for built .pkg ..."
    local pkg_path
    pkg_path=$(find /tmp/macfuse-build-$$ -name "*.pkg" -type d 2>/dev/null | head -1)

    if [ -z "$pkg_path" ]; then
        # Try the default build output location
        pkg_path=$(find "$src_dir" -name "*.pkg" -type d 2>/dev/null | head -1)
    fi

    if [ -n "$pkg_path" ]; then
        mkdir -p "$PKG_DIR"
        cp -R "$pkg_path" "$PKG_DIR/Install macFUSE.pkg"
        info "Installer bundled at: $PKG_DIR/Install macFUSE.pkg"
    else
        error "Could not find built .pkg. Build may have failed or output location is unknown."
        error "Please check the build output manually."
        exit 1
    fi
}

# --------------------------------------------------------------------------
# Main
# --------------------------------------------------------------------------
main() {
    echo ""
    echo "======================================================"
    echo "  macFUSE ${MACFUSE_VERSION} — Bundle Installer"
    echo "  Project: $(basename "$PROJECT_DIR")"
    echo "======================================================"
    echo ""

    mkdir -p "$PKG_DIR"

    if [ "${1:-}" = "--from-source" ]; then
        method_source
    else
        method_download
    fi

    echo ""
    info "Done! macFUSE installer is ready at:"
    info "  $PKG_DIR/"
    ls -lh "$PKG_DIR/"
    echo ""
    info "The app will use this .pkg to install macFUSE when"
    info "the user clicks \"Install\" in the dependency banner."
    echo ""
}

main "$@"
