#[macro_use]
mod log;
mod bitlocker;
mod commands;
mod disk;
mod tray;

use commands::AppState;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use tauri::Manager;

fn extract(data: &[u8], path: &PathBuf, mode: u32) {
    if !path.exists() {
        log_info!("[EXTRACT] {} ({} bytes)", path.display(), data.len());
        fs::write(path, data).expect("write failed");
        fs::set_permissions(path, PermissionsExt::from_mode(mode)).expect("chmod failed");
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
        ])
        .run(tauri::generate_context!())
        .expect("error running tauri app");
}
