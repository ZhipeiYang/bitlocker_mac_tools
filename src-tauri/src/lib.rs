#[macro_use]
mod log;
mod bitlocker;
mod commands;
mod deps;
mod disk;
mod tray;

use commands::AppState;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use tauri::Manager;

fn extract(data: &[u8], path: &PathBuf, mode: u32) {
    if !path.exists() {
        log_info!("[EXTRACT] {} ({} bytes)", path.display(), data.len());
        fs::write(path, data).expect("write failed");
        fs::set_permissions(path, PermissionsExt::from_mode(mode)).expect("chmod failed");
    }
}

/// Rewrite hardcoded library paths in the extracted binaries to use
/// @loader_path-relative paths so they always find the bundled dylibs
/// under `<tmp>/lib/`, regardless of DYLD_LIBRARY_PATH (which sudo may
/// strip on newer macOS).
///
/// # Why
///
/// The bundled binaries were compiled on a different machine and contain
/// absolute paths such as `/opt/homebrew/...` that may not exist on the
/// end-user's system.  By rewriting these to `@loader_path/../lib/...`,
/// dyld resolves them relative to the binary's own location under
/// `<tmp>/bin/`, pointing at the bundled libraries in `<tmp>/lib/`.
///
/// # Safety
///
/// `install_name_tool` modifies Mach-O load commands in-place.  This
/// breaks any existing code signature, but the extracted binaries are
/// ad-hoc signed at most, so the operation is harmless and the binary
/// will still execute.
fn patch_binary_links(bin_dir: &PathBuf) {
    let dislocker = bin_dir.join("dislocker-fuse");
    let ntfs = bin_dir.join("ntfs-3g");

    log_info!("[PATCH] Rewriting library paths in dislocker-fuse …");
    for (old, new) in &[
        (
            "/opt/homebrew/opt/mbedtls@3/lib/libmbedcrypto.16.dylib",
            "@loader_path/../lib/libmbedcrypto.16.dylib",
        ),
        (
            "/usr/local/lib/libfuse.2.dylib",
            "@loader_path/../lib/libfuse.2.dylib",
        ),
    ] {
        let _ = Command::new("install_name_tool")
            .args(["-change", old, new, &dislocker.to_string_lossy()])
            .output();
    }

    // Ensure @loader_path/../lib is in the rpath list so @rpath/libdislocker.0.7.dylib
    // can be resolved without DYLD_LIBRARY_PATH.
    // We delete-then-add to keep the operation idempotent.
    let _ = Command::new("install_name_tool")
        .args(["-delete_rpath", "@loader_path/../lib", &dislocker.to_string_lossy()])
        .output();
    let _ = Command::new("install_name_tool")
        .args(["-add_rpath", "@loader_path/../lib", &dislocker.to_string_lossy()])
        .output();

    log_info!("[PATCH] Rewriting library paths in ntfs-3g …");
    for (old, new) in &[
        (
            "/usr/local/lib/libfuse.2.dylib",
            "@loader_path/../lib/libfuse.2.dylib",
        ),
        (
            "/opt/homebrew/lib/libntfs-3g.89.dylib",
            "@loader_path/../lib/libntfs-3g.89.dylib",
        ),
    ] {
        let _ = Command::new("install_name_tool")
            .args(["-change", old, new, &ntfs.to_string_lossy()])
            .output();
    }
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let tmp = std::env::temp_dir().join("com.bitlocker-tool.bin");
            let bin = tmp.join("bin");
            let lib = tmp.join("lib");
            fs::create_dir_all(&bin).unwrap();
            fs::create_dir_all(&lib).unwrap();

            // ── Extract binaries ──
            extract(include_bytes!("../resources/bin/dislocker-fuse"), &bin.join("dislocker-fuse"), 0o755);
            extract(include_bytes!("../resources/bin/dislocker"), &bin.join("dislocker"), 0o755);
            extract(include_bytes!("../resources/bin/ntfs-3g"), &bin.join("ntfs-3g"), 0o755);

            // ── Extract libraries ──
            extract(include_bytes!("../resources/lib/libdislocker.dylib"), &lib.join("libdislocker.dylib"), 0o644);
            extract(include_bytes!("../resources/lib/libdislocker.0.7.3.dylib"), &lib.join("libdislocker.0.7.3.dylib"), 0o644);
            extract(include_bytes!("../resources/lib/libmbedcrypto.16.dylib"), &lib.join("libmbedcrypto.16.dylib"), 0o644);
            extract(include_bytes!("../resources/lib/libntfs-3g.89.dylib"), &lib.join("libntfs-3g.89.dylib"), 0o644);
            extract(include_bytes!("../resources/lib/libntfs-3g.dylib"), &lib.join("libntfs-3g.dylib"), 0o644);
            extract(include_bytes!("../resources/lib/libfuse.2.dylib"), &lib.join("libfuse.2.dylib"), 0o644);

            // ── Symlinks ──
            let link = |from: &PathBuf, to: &str| {
                let t = lib.join(to);
                if !t.exists() { let _ = std::os::unix::fs::symlink(from, &t); }
            };
            link(&lib.join("libdislocker.dylib"), "libdislocker.0.7.dylib");

            // ── Patch binary library paths ──
            // Run unconditionally – the operations are idempotent (already-changed
            // entries are silently skipped, rpath is delete-then-add).
            patch_binary_links(&bin);

            let bins = crate::bitlocker::BinPaths {
                fuse_bin: bin.join("dislocker-fuse").to_string_lossy().to_string(),
                ntfs_bin: bin.join("ntfs-3g").to_string_lossy().to_string(),
                lib_dir: lib.to_string_lossy().to_string(),
            };

            log_info!("[SETUP] all binaries and libs extracted to {:?}", tmp);
            app.manage(AppState { bins });

            // ── Setup system tray ──
            if let Err(e) = crate::tray::setup_tray(app) {
                log_error!("[SETUP] tray setup failed: {}", e);
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_disks,
            commands::unlock_and_mount,
            commands::unmount_and_lock,
            commands::mount_ntfs,
            commands::unmount_ntfs,
            commands::ping,
            commands::check_dependencies,
            commands::install_macfuse,
            commands::open_system_settings_security,
        ])
        .run(tauri::generate_context!())
        .expect("error running tauri app");
}
