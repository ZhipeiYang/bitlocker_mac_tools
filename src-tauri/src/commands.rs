use crate::bitlocker;
use crate::deps;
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
pub fn check_dependencies() -> Result<deps::DependencyStatus, String> {
    log_info!("[CMD] check_dependencies");
    Ok(deps::check_all())
}

#[tauri::command]
pub async fn install_macfuse() -> Result<String, String> {
    log_info!("[CMD] install_macfuse");
    deps::install_macfuse(None)
}

#[tauri::command]
pub fn open_system_settings_security() -> Result<(), String> {
    log_info!("[CMD] open_system_settings_security");
    std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security")
        .output()
        .map(|_| ())
        .map_err(|e| format!("Failed to open System Settings: {}", e))
}

#[tauri::command]
pub fn list_disks() -> Result<disk::DiskState, String> {
    log_info!("[CMD] list_disks");
    let volumes = disk::list_volumes()?;
    Ok(disk::DiskState { dislocker_available: true, volumes })
}

#[tauri::command]
pub async fn unlock_and_mount(
    state: tauri::State<'_, AppState>,
    device: String,
    password: String,
) -> Result<String, String> {
    log_info!("[CMD] unlock_and_mount: device={}", device);
    bitlocker::unlock_and_mount(&state.bins, &device, &password)
}

#[tauri::command]
pub async fn unmount_and_lock() -> Result<String, String> {
    bitlocker::unmount_and_lock()
}

#[tauri::command]
pub async fn mount_ntfs(
    state: tauri::State<'_, AppState>,
    device: String,
    volume_name: String,
) -> Result<String, String> {
    log_info!("[CMD] mount_ntfs: device={}, volume_name={}", device, volume_name);
    bitlocker::mount_ntfs(&state.bins, &device, &volume_name)
}

#[tauri::command]
pub async fn unmount_ntfs(
    mount_point: String,
) -> Result<String, String> {
    log_info!("[CMD] unmount_ntfs: mount_point={}", mount_point);
    bitlocker::unmount_ntfs(&mount_point)
}
