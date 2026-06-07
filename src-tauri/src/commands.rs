use crate::bitlocker;
use crate::disk;

pub struct AppState {
    pub bins: bitlocker::BinPaths,
}

#[tauri::command]
pub fn ping(msg: String) -> Result<String, String> {
    log_info!("[PING] frontend says: {}", msg);
    Ok("pong".to_string())
}

#[tauri::command]
pub fn list_disks() -> Result<disk::DiskState, String> {
    log_info!("[CMD] list_disks");
    let volumes = disk::list_volumes()?;
    Ok(disk::DiskState { dislocker_available: true, volumes })
}

#[tauri::command]
pub fn unlock_and_mount(
    state: tauri::State<'_, AppState>,
    device: String,
    password: String,
) -> Result<String, String> {
    log_info!("[CMD] unlock_and_mount: device={}", device);
    bitlocker::unlock_and_mount(&state.bins, &device, &password)
}

#[tauri::command]
pub fn unmount_and_lock() -> Result<String, String> {
    bitlocker::unmount_and_lock()
}

#[tauri::command]
pub fn mount_ntfs(
    state: tauri::State<'_, AppState>,
    device: String,
    volume_name: String,
) -> Result<String, String> {
    log_info!("[CMD] mount_ntfs: device={}, volume_name={}", device, volume_name);
    bitlocker::mount_ntfs(&state.bins, &device, &volume_name)
}

#[tauri::command]
pub fn unmount_ntfs(
    mount_point: String,
) -> Result<String, String> {
    log_info!("[CMD] unmount_ntfs: mount_point={}", mount_point);
    bitlocker::unmount_ntfs(&mount_point)
}
