# PROJECT KNOWLEDGE BASE

**Generated:** 2026-07-02
**Commit:** 7323886
**Branch:** detect_macfuse

## OVERVIEW
Tauri v2 desktop app for unlocking BitLocker-encrypted drives and mounting NTFS volumes on macOS via dislocker-fuse + ntfs-3g, with Touch ID sudo auth.

## STRUCTURE
```
./
├── src-tauri/           # Rust backend (Tauri v2)
│   ├── src/
│   │   ├── main.rs      # Entry point → lib::run()
│   │   ├── lib.rs       # App setup, binary extraction, Tauri builder
│   │   ├── commands.rs  # Tauri #[command] handlers → IPC bridge
│   │   ├── bitlocker.rs # Core unlock/mount/unmount logic (sudo + Touch ID)
│   │   ├── disk.rs      # Volume enumeration via diskutil
│   │   ├── deps.rs      # macFUSE dependency check + installer
│   │   ├── tray.rs      # System tray menu + event handling
│   │   └── log.rs       # Structured eprintln! macros (log_info!, log_error!)
│   ├── resources/       # Bundled binaries (dislocker-fuse, ntfs-3g) + libs + macFUSE .pkg
│   ├── Cargo.toml       # Single crate, deps: tauri, serde, serde_json
│   └── tauri.conf.json
├── src/
│   ├── main.js          # Frontend logic (vanilla JS, Tauri IPC via invoke())
│   └── style.css        # macOS-native styling (no framework)
├── index.html           # SPA shell, Vite entry
├── package.json         # Vite + @tauri-apps/cli
├── vite.config.js
└── release.sh           # Full build pipeline (npm install → cargo build → tauri build)
```

## WHERE TO LOOK
| Task | Location | Notes |
|------|----------|-------|
| Add a new Tauri command | `src-tauri/src/commands.rs` + register in `lib.rs::invoke_handler` | Pattern: `#[tauri::command]` fn → AppState access via `tauri::State` |
| Modify BitLocker unlock flow | `src-tauri/src/bitlocker.rs` | Uses `sudo -S` + null stdin for Touch ID. Error strings pattern-match stderr for user-facing messages. |
| Change UI behavior | `src/main.js` | Vanilla DOM manipulation. IPC via `invoke("command_name", { args })`. Tray events via `listen("event-name")`. |
| Add disk detection logic | `src-tauri/src/disk.rs` | Parses `diskutil list external` + `diskutil info` output. VolumeInfo struct flows to frontend via serde. |
| Modify dependency checks | `src-tauri/src/deps.rs` | macFUSE detection: bundle path → systemextensionsctl → kextstat → pkgutil. Install via bundled .pkg + sudo installer. |
| Tray menu items | `src-tauri/src/tray.rs` | Dynamic menu rebuilt via `refresh_tray_menu()` after mount/unmount. Events emitted to frontend via `app.emit()`. |
| Change bundled binaries | `src-tauri/resources/` + update `lib.rs::extract()` calls | Binaries embedded via `include_bytes!`, extracted to tmpdir on startup. Library paths patched with `install_name_tool`. |
| Build/release | `release.sh` | Checks macFUSE presence, runs npm install → npm build → cargo build --release → tauri build. |

## CODE MAP
| Symbol | Type | Location | Role |
|--------|------|----------|------|
| `main` | fn | main.rs:3 | Binary entry, delegates to lib::run() |
| `run` | fn | lib.rs:90 | Tauri::Builder setup, binary extraction, patch_binary_links, tray init |
| `AppState` | struct | commands.rs:5 | Managed state holding BinPaths |
| `BinPaths` | struct | bitlocker.rs:3 | Paths to dislocker-fuse, ntfs-3g, lib dir |
| `unlock_and_mount` | fn | bitlocker.rs:77 | Core: decrypt via dislocker-fuse → mount via ntfs-3g |
| `unmount_and_lock` | fn | bitlocker.rs:109 | Kill FUSE procs + diskutil unmount |
| `mount_ntfs` | fn | bitlocker.rs:118 | Plain NTFS mount via ntfs-3g |
| `unmount_ntfs` | fn | bitlocker.rs:153 | Unmount specific NTFS volume |
| `list_volumes` | fn | disk.rs:25 | Parse diskutil → Vec<VolumeInfo> |
| `VolumeInfo` | struct | disk.rs:5 | Device info sent to frontend |
| `check_all` | fn | deps.rs:164 | Aggregate macFUSE dependency status |
| `install_macfuse` | fn | deps.rs:272 | Run bundled .pkg via sudo installer |
| `setup_tray` | fn | tray.rs:8 | Build dynamic tray menu, register event listener |
| `log_info!` | macro | log.rs:17 | eprintln with timestamp + file:line |

## CONVENTIONS
- **Error handling**: `Result<T, String>` everywhere — no custom error types. Error strings contain user-facing messages.
- **Privileged execution**: `sudo -S` with `Stdio::null()` stdin → Touch ID via `pam_tid.so`. Never spawn a GUI password dialog.
- **Commands**: Every public API is a `#[tauri::command]` in `commands.rs` → registered in `lib.rs::invoke_handler`.
- **Logging**: Custom `log_info!`/`log_error!`/`log_warn!`/`log_debug!` macros → `eprintln!`. No external logging crate.
- **State management**: `AppState` (BinPaths) as Tauri managed state. No global mutable state.
- **Binary bundling**: `include_bytes!` in `lib.rs` → extract to `std::env::temp_dir()/com.bitlocker-tool.bin/` on startup.
- **Library path patching**: `install_name_tool` rewrites absolute Homebrew paths to `@loader_path/../lib/` relative paths.

## ANTI-PATTERNS (THIS PROJECT)
- **Never** use `unwrap()` in production paths — all fallible operations return `Result<T, String>`.
- **Never** hardcode absolute paths for bundled binaries — always resolve through `AppState.bins` or `include_bytes!`.
- **Never** introduce a GUI password dialog for sudo — use Touch ID (`pam_tid.so`) pattern from `bitlocker.rs`.

## COMMANDS
```bash
# Development
npm install && npm run tauri dev

# Build
npm install && npm run tauri build

# Full release pipeline (includes macFUSE check)
./release.sh [version]

# Rust-only build (no packaging)
cd src-tauri && cargo build --release
```

## NOTES
- **macFUSE required at runtime** — app checks via `check_dependencies()` on startup and shows install banner if missing.
- **macOS 26+ (Sequoia)** target, Apple Silicon native. Intel supported.
- **dislocker-fuse** decrypts BitLocker on-the-fly via FUSE; **ntfs-3g** presents decrypted NTFS as macOS volume.
- Mount points: `/Volumes/BitLocker` (FUSE decryption) → `/Volumes/BitLockerData` (final NTFS mount).
- Plain NTFS volumes mount at `/Volumes/NTFS-<name>`.
- Close button hides window instead of quitting — app lives in system tray.
