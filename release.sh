#!/bin/bash
# Build script for BitLocker Tool
# Usage: ./release.sh [version]

set -euo pipefail

VERSION="${1:-$(date +%Y%m%d)}"
ROOT_DIR="$(cd "$(dirname "$0")" && pwd)"
LOG_FILE="$ROOT_DIR/release-$VERSION.log"

log() { echo "[$(date '+%H:%M:%S')] $*" | tee -a "$LOG_FILE"; }

log "=== BitLocker Tool Release $VERSION ==="

# ── Check prerequisites ──
log "[1/7] Checking prerequisites..."
command -v node >/dev/null 2>&1 || { echo "Node.js required"; exit 1; }
command -v cargo >/dev/null 2>&1 || { echo "Rust/Cargo required"; exit 1; }
command -v npm >/dev/null 2>&1 || { echo "npm required"; exit 1; }

# Verify macFUSE is installed
if [ ! -f /Library/Filesystems/macfuse.fs/Contents/Resources/mount_macfuse ]; then
    log "WARNING: macFUSE not found. Mount will not work without it."
    log "Install from: brew install --cask macfuse"
fi

cd "$ROOT_DIR"

# ── Install JS dependencies ──
log "[2/7] Installing npm dependencies..."
npm install 2>&1 | tee -a "$LOG_FILE"

# ── Build frontend ──
log "[3/7] Building frontend..."
npm run build 2>&1 | tee -a "$LOG_FILE"

# ── Build Rust backend ──
log "[4/7] Building Rust backend (release)..."
cd src-tauri
cargo build --release 2>&1 | tee -a "$LOG_FILE"
cd ..

# ── Package app bundle ──
log "[5/7] Packaging .app bundle..."
npx tauri build 2>&1 | tee -a "$LOG_FILE"

# ── Verify outputs ──
log "[6/7] Verifying outputs..."
APP_BUNDLE="src-tauri/target/release/bundle/macos/BitLocker Tool.app"
DMG_FILE="src-tauri/target/release/bundle/dmg/BitLocker Tool_${VERSION}_aarch64.dmg"

if [ -d "$APP_BUNDLE" ]; then
    APP_SIZE=$(du -sh "$APP_BUNDLE" | awk '{print $1}')
    log "  .app: $APP_BUNDLE ($APP_SIZE)"
else
    log "  WARNING: .app bundle not found at $APP_BUNDLE"
    # Check debug bundle as fallback
    DEBUG_APP="src-tauri/target/debug/bundle/macos/BitLocker Tool.app"
    if [ -d "$DEBUG_APP" ]; then
        APP_BUNDLE="$DEBUG_APP"
        APP_SIZE=$(du -sh "$DEBUG_APP" | awk '{print $1}')
        log "  Using debug build: $DEBUG_APP ($APP_SIZE)"
    fi
fi

if [ -f "$DMG_FILE" ]; then
    DMG_SIZE=$(du -sh "$DMG_FILE" | awk '{print $1}')
    log "  .dmg: $DMG_FILE ($DMG_SIZE)"
else
    log "  .dmg not found at $DMG_FILE"
fi

# ── Summary ──
log "[7/7] Release complete!"
log ""
log "=== Build Summary ==="
log "  Version: $VERSION"
log "  Platform: macOS (Apple Silicon)"
log "  App: $APP_BUNDLE"
log "  DMG: $DMG_FILE"
log "  Log: $LOG_FILE"
log ""
log "To distribute: open the .dmg or zip the .app"
