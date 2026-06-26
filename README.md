# BitLocker Tool

Unlock and mount BitLocker-encrypted drives on macOS — no disk space required for decrypted data.

## Features

- **Direct FUSE mount** — decrypts on-the-fly, no intermediate file, zero extra disk space
- **Touch ID authentication** — uses macOS biometric authentication for privileged operations
- **Read-Write support** — can modify files on the mounted BitLocker volume
- **All dependencies bundled** — dislocker-fuse, ntfs-3g, all libraries included in the app
- **Native macOS UI** — built with Tauri, macOS 26+ native design

## Prerequisites

- macOS 26 (Sequoia) or later
- Apple Silicon (M1/M2/M3/M4) or Intel Mac
- macFUSE 5.x installed ([macfuse.io](https://macfuse.io))
  - System Extension must be authorized after installation
- BitLocker-encrypted external drive

## Installation

Download the latest `.dmg` from the Releases page, or build from source:

```bash
git clone <repo-url> bitlocker-tool
cd bitlocker-tool

# Build
npm install
cd src-tauri && cargo build --release && cd ..

# Package
npx tauri build
```

The `.app` and `.dmg` will be in:
```
src-tauri/target/release/bundle/macos/
src-tauri/target/release/bundle/dmg/
```

## Usage

1. Connect your BitLocker-encrypted USB drive
2. Open BitLocker Tool
3. Click **Scan Drives** to detect the drive
4. Click **Unlock** on the detected BitLocker volume
5. Enter your **BitLocker password**
6. Authenticate with **Touch ID** when prompted
7. The volume mounts at `/Volumes/BitLockerData` and appears in Finder
8. Click **Unmount** to safely eject

## How it works

```
BitLocker drive → dislocker-fuse(decrypt) → ntfs-3g(FUSE mount) → Finder
```

- `dislocker-fuse` reads from the encrypted device, decrypts on-the-fly via FUSE
- `ntfs-3g` presents the decrypted NTFS filesystem as a standard macOS volume
- All binaries and libraries are embedded in the app bundle (~2MB)

## Building from Source

### Requirements

- Node.js 18+
- Rust toolchain (rustup)
- Xcode Command Line Tools
- macOS 26 SDK

### Steps

```bash
# Install dependencies
npm install

# Development mode
npm run tauri dev

# Production build
npm run tauri build
```

## Dependencies (bundled)

| Component | Source | License |
|-----------|--------|---------|
| dislocker 0.7.3 | [github.com/Aorimn/dislocker](https://github.com/Aorimn/dislocker) | GPL-2.0 |
| ntfs-3g 2022.10.3 | [github.com/tuxera/ntfs-3g](https://github.com/tuxera/ntfs-3g) | GPL-2.0 |
| libfuse 2.9.9 (macFUSE) | [osxfuse.github.io](https://osxfuse.github.io) | LGPL-2.1 |
| MbedTLS 3.6.6 | [github.com/Mbed-TLS/mbedtls](https://github.com/Mbed-TLS/mbedtls) | Apache-2.0 |

## License

GPL-2.0
