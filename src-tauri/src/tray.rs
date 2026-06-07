use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Listener, Manager};

use crate::bitlocker;
use crate::disk;

pub fn setup_tray(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let icon = app
        .default_window_icon()
        .cloned()
        .unwrap_or_else(|| {
            tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))
                .expect("failed to decode tray icon")
        });

    let menu = build_tray_menu(app.handle())?;

    TrayIconBuilder::with_id("main")
        .icon(icon)
        .tooltip("BitLocker & NTFS Tool")
        .menu(&menu)
        .on_menu_event(handle_tray_menu_event)
        .build(app)?;

    // Listen for frontend requests to refresh the tray menu
    // (after async operations like BitLocker unlock complete)
    let handle = app.handle().clone();
    app.listen("tray-refresh", move |_| {
        refresh_tray_menu(&handle);
    });

    Ok(())
}

fn build_tray_menu(app: &AppHandle) -> Result<Menu<tauri::Wry>, Box<dyn std::error::Error>> {
    let volumes = disk::list_volumes().unwrap_or_default();

    // Pre-create separators so they live long enough for the references
    let sep = PredefinedMenuItem::separator(app)?;

    // Title item (disabled — informational only)
    let title = MenuItem::with_id(app, "title", "BitLocker & NTFS Tool", false, None::<&str>)?;

    // Build volume items
    let mut vol_items: Vec<MenuItem<tauri::Wry>> = Vec::new();
    for vol in &volumes {
        let display = if vol.volume_name.is_empty() {
            vol.device.replace("/dev/", "")
        } else {
            vol.volume_name.clone()
        };

        if vol.is_mounted {
            let label = format!("Unmount {}", display);
            let id = format!("unmount_{}", vol.device.replace("/dev/", ""));
            vol_items.push(MenuItem::with_id(app, &id, &label, true, None::<&str>)?);
        } else if vol.is_ntfs && !vol.is_bitlocker {
            let label = format!("Mount {}", display);
            let id = format!("mount_{}", vol.device.replace("/dev/", ""));
            vol_items.push(MenuItem::with_id(app, &id, &label, true, None::<&str>)?);
        } else if vol.is_bitlocker && !vol.is_mounted {
            // BitLocker needs password → show window with unlock modal
            let label = format!("Unlock {}", display);
            let id = format!("unlock_{}", vol.device.replace("/dev/", ""));
            vol_items.push(MenuItem::with_id(app, &id, &label, true, None::<&str>)?);
        }
    }

    // Build standard items
    let show_item = MenuItem::with_id(app, "show_window", "Show Window", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, Some("CmdOrCtrl+Q"))?;

    // Assemble all menu item references
    let mut all_items: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = Vec::new();
    all_items.push(&title);
    all_items.push(&sep);

    for item in &vol_items {
        all_items.push(item as &dyn tauri::menu::IsMenuItem<tauri::Wry>);
    }

    if !vol_items.is_empty() {
        all_items.push(&sep);
    }

    all_items.push(&show_item);
    all_items.push(&sep);
    all_items.push(&quit_item);

    let menu = Menu::with_items(app, &all_items)?;
    Ok(menu)
}

fn handle_tray_menu_event(app: &AppHandle, event: tauri::menu::MenuEvent) {
    let id = event.id().as_ref();
    match id {
        "show_window" => {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }
        "quit" => {
            app.exit(0);
        }
        _ if id.starts_with("mount_") => {
            let dev_short = id.strip_prefix("mount_").unwrap_or("");
            let device = format!("/dev/{}", dev_short);
            log_info!("[TRAY] Mount NTFS: {}", device);
            if let Some(state) = app.try_state::<crate::commands::AppState>() {
                let vols = disk::list_volumes().unwrap_or_default();
                let vol_name = vols
                    .iter()
                    .find(|v| v.device == device)
                    .map(|v| v.volume_name.as_str())
                    .unwrap_or("Volume");
                match bitlocker::mount_ntfs(&state.bins, &device, vol_name) {
                    Ok(mp) => log_info!("[TRAY] Mounted at {}", mp),
                    Err(e) => log_error!("[TRAY] Mount failed: {}", e),
                }
            }
            refresh_tray_menu(app);
        }
        _ if id.starts_with("unmount_") => {
            let dev_short = id.strip_prefix("unmount_").unwrap_or("");
            let device = format!("/dev/{}", dev_short);
            log_info!("[TRAY] Unmount: {}", device);
            let vols = disk::list_volumes().unwrap_or_default();
            if let Some(vol) = vols.iter().find(|v| v.device == device) {
                if let Some(ref mp) = vol.mount_point {
                    if vol.is_bitlocker || mp.contains("BitLocker") {
                        let _ = bitlocker::unmount_and_lock();
                    } else {
                        let _ = bitlocker::unmount_ntfs(mp);
                    }
                }
            }
            refresh_tray_menu(app);
        }
        _ if id.starts_with("unlock_") => {
            let dev_short = id.strip_prefix("unlock_").unwrap_or("");
            let device = format!("/dev/{}", dev_short);
            log_info!("[TRAY] Unlock BitLocker: {}", device);

            // Look up volume details
            let vols = disk::list_volumes().unwrap_or_default();
            let vol_info = vols.iter().find(|v| v.device == device);

            // Show the main window
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
                let _ = window.unminimize();
            }

            // Emit event to frontend so it opens the unlock modal
            let payload = serde_json::json!({
                "device": device,
                "volume_name": vol_info.map(|v| &v.volume_name).unwrap_or(&String::new()),
                "size": vol_info.map(|v| &v.size).unwrap_or(&String::new()),
            });
            let _ = app.emit("open-unlock-modal", payload);
        }
        _ => {}
    }
}

fn refresh_tray_menu(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id("main") {
        match build_tray_menu(app) {
            Ok(new_menu) => {
                let _ = tray.set_menu(Some(new_menu));
            }
            Err(e) => {
                log_error!("[TRAY] Failed to rebuild menu: {}", e);
            }
        }
    }
}
