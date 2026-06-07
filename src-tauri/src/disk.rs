use serde::Serialize;
use std::process::Command;

#[derive(Debug, Serialize, Clone)]
pub struct VolumeInfo {
    pub device: String,
    pub name: String,
    pub size: String,
    pub filesystem_type: String,
    pub is_bitlocker: bool,
    pub is_ntfs: bool,
    pub volume_name: String,
    pub is_mounted: bool,
    pub mount_point: Option<String>,
    pub is_internal: bool,
}

#[derive(Debug, Serialize)]
pub struct DiskState {
    pub volumes: Vec<VolumeInfo>,
    pub dislocker_available: bool,
}

/// List all external volumes using diskutil
pub fn list_volumes() -> Result<Vec<VolumeInfo>, String> {
    log_info!("[DISK] list_volumes: running diskutil list external");
    let output = Command::new("diskutil")
        .args(["list", "external"])
        .output()
        .map_err(|e| {
            log_error!("[DISK] diskutil exec FAILED: {}", e);
            format!("Failed to run diskutil: {}", e)
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        log_error!("[DISK] diskutil FAILED: {}", stderr);
        return Err(stderr.to_string());
    }

    let text = String::from_utf8_lossy(&output.stdout);
    log_info!("[DISK] diskutil output:\n{}", text);

    let mut volumes = Vec::new();

    for line in text.lines() {
        // Detect partition lines: start with 3 spaces + digit + ':'
        if line.len() >= 6
            && line.as_bytes().get(0) == Some(&b' ')
            && line.as_bytes().get(4) == Some(&b':')
        {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 5 {
                log_info!("[DISK]   skipped (too few tokens): {:?}", parts);
                continue;
            }

            // Last token = identifier (e.g. disk6s2)
            let id_field = parts.last().unwrap().to_string();

            // Tokens: [N:, TYPE..., SIZE_A, SIZE_B, ID]
            //     or: [N:, TYPE + NAME..., SIZE_A, SIZE_B, ID]
            let size_a = parts[parts.len() - 3];
            let size_b = parts[parts.len() - 2];
            let size_field = format!("{} {}", size_a, size_b);

            // Everything from index 1 to len-4 = TYPE + NAME
            let type_tokens: Vec<&str> = if parts.len() >= 5 {
                parts[1..parts.len() - 3].iter().copied().collect()
            } else {
                continue;
            };
            let type_field = type_tokens.join(" ");

            if id_field.is_empty() || type_field.is_empty() {
                continue;
            }

            // Skip the column header line
            if id_field == "IDENTIFIER" || type_field == "TYPE" {
                log_info!("[DISK]   skipping (header line)");
                continue;
            }

            // Only flag as BitLocker via content type check
            let is_bitlocker = type_field == "Microsoft Basic Data";
            // We'll refine is_ntfs after enrichment below
            let is_ntfs = false;

            log_info!(
                "[DISK]   type='{}' size='{}' id='{}'",
                type_field, size_field, id_field
            );

            // Skip system partitions
            let skip_types = [
                "GUID_partition_scheme",
                "FDisk_partition_scheme",
                "Apple_partition_scheme",
                "Apple_APFS",
                "Apple_APFS_ISC",
                "Apple_APFS_Recovery",
                "Apple_APFS_Update",
                "Apple_HFS",
                "Apple_HFSX",
                "APFS Container Scheme",
                "APFS Volume",
            ];
            if skip_types.contains(&type_field.as_str())
                || type_field.starts_with("EFI")
                || type_field.starts_with("Apple_APFS")
            {
                log_info!("[DISK]   skipping (system): {}", type_field);
                continue;
            }


            log_info!(
                "[DISK]   -> /dev/{} type='{}' size='{}' bitlocker={}",
                id_field, type_field, size_field, is_bitlocker
            );

            volumes.push(VolumeInfo {
                device: format!("/dev/{}", id_field),
                name: String::new(),
                size: size_field,
                filesystem_type: type_field,
                is_bitlocker,
                is_ntfs,
                volume_name: String::new(),
                is_mounted: false,
                mount_point: None,
                is_internal: false,
            });
        } else {
            let trimmed = line.trim();
            if trimmed.starts_with("/dev/") {
                log_info!("[DISK]   disk header: {}", trimmed);
            }
        }
    }

    log_info!("[DISK] Found {} raw volumes, enriching...", volumes.len());

    for vol in &mut volumes {
        log_info!("[DISK]   getting detail for {}...", vol.device);
        if let Ok(info) = get_volume_detail(&vol.device) {
            let vol_name = info.volume_name.clone();
            let is_mounted = info.is_mounted;
            let mount_pt = info.mount_point.clone();
            let is_bl = info.is_bitlocker;
            let is_ntfs = info.is_ntfs;

            vol.volume_name = info.volume_name;
            vol.is_mounted = info.is_mounted;
            vol.mount_point = info.mount_point;
            vol.is_ntfs = is_ntfs;
            if !vol.is_bitlocker && is_bl {
                vol.is_bitlocker = true;
            }
            // If File System Personality shows NTFS → it's a plain NTFS volume, NOT BitLocker
            if is_ntfs {
                vol.is_ntfs = true;
                vol.is_bitlocker = false; // NTFS personality overrides BitLocker
            }
            log_info!(
                "[DISK]     -> name='{}', mounted={}, mount_point={:?}, ntfs={}, bitlocker={}",
                vol_name, is_mounted, mount_pt, vol.is_ntfs, vol.is_bitlocker
            );
        } else {
            log_info!("[DISK]     -> diskutil info failed");
        }
    }

    // Check for existing FUSE mounts (dislocker-fuse + ntfs-3g)
    let (fuse_mount, ntfs_mounts) = check_fuse_mounts();
    if let Some(ref mp) = fuse_mount {
        for vol in &mut volumes {
            if vol.is_bitlocker || vol.filesystem_type == "Microsoft Basic Data" {
                vol.is_mounted = true;
                vol.mount_point = Some(mp.clone());
                log_info!("[DISK]   -> marked {} as mounted at {}", vol.device, mp);
                break;
            }
        }
    }
    // Mark any plain NTFS volumes found via ntfs-3g mounts
    // Match by mount point name -> volume name (same sanitization as in bitlocker::mount_ntfs)
    for vol in &mut volumes {
        let safe_vol_name: String = vol
            .volume_name
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        let expected_mp = format!("/Volumes/NTFS-{}", safe_vol_name);
        let alt_mp = format!("/Volumes/NTFS-{}", vol.device.replace('/', "_"));

        for mp in &ntfs_mounts {
            if *mp == expected_mp || *mp == alt_mp {
                vol.is_mounted = true;
                vol.mount_point = Some(mp.clone());
                if !vol.is_bitlocker {
                    vol.is_ntfs = true;
                }
                log_info!("[DISK]   -> matched {} to NTFS mount at {}", vol.device, mp);
                break;
            }
        }
    }

    log_info!("[DISK] list_volumes returning {} volumes", volumes.len());
    Ok(volumes)
}

/// Check for active FUSE mounts.
/// Returns (BitLocker mount_point, list of mount points for plain NTFS mounts)
fn check_fuse_mounts() -> (Option<String>, Vec<String>) {
    let output = Command::new("mount").output().ok();
    let text = match output {
        Some(ref o) => String::from_utf8_lossy(&o.stdout).to_string(),
        None => return (None, vec![]),
    };
    let mut bl_mount: Option<String> = None;
    let mut ntfs_mounts: Vec<String> = vec![];

    for line in text.lines() {
        // BitLocker FUSE mount (ntfs-3g on dislocker-file)
        if line.contains("BitLockerData") && line.contains("macfuse") {
            if let Some(mp_start) = line.find(" on ") {
                let rest = &line[mp_start + 4..];
                if let Some(end) = rest.find(" (") {
                    bl_mount = Some(rest[..end].to_string());
                }
            }
        }
        // Plain NTFS mount via ntfs-3g: "ntfs-3g on /Volumes/NTFS-... (macfuse, ...)"
        if line.starts_with("ntfs-3g") && line.contains(" on /Volumes/NTFS-") {
            if let Some(mp_start) = line.find(" on ") {
                let rest = &line[mp_start + 4..];
                if let Some(end) = rest.find(" (") {
                    let mp = rest[..end].to_string();
                    ntfs_mounts.push(mp);
                }
            }
        }
    }
    (bl_mount, ntfs_mounts)
}

struct VolumeDetail {
    volume_name: String,
    is_mounted: bool,
    mount_point: Option<String>,
    is_bitlocker: bool,
    is_ntfs: bool,
}

/// Get detailed info about a volume using `diskutil info`
fn get_volume_detail(device: &str) -> Result<VolumeDetail, String> {
    let output = Command::new("diskutil")
        .args(["info", device])
        .output()
        .map_err(|_| "diskutil info failed".to_string())?;

    if !output.status.success() {
        return Ok(VolumeDetail {
            volume_name: String::new(),
            is_mounted: false,
            mount_point: None,
            is_bitlocker: false,
            is_ntfs: false,
        });
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let mut detail = VolumeDetail {
        volume_name: String::new(),
        is_mounted: false,
        mount_point: None,
        is_bitlocker: false,
        is_ntfs: false,
    };

    for line in text.lines() {
        if let Some((key, value)) = line.split_once(':') {
            let k = key.trim();
            let v = value.trim();
            match k {
                "Volume Name" => detail.volume_name = v.to_string(),
                "Mounted" => detail.is_mounted = v == "Yes",
                "Mount Point" => {
                    if !v.is_empty() && v != "-" {
                        detail.mount_point = Some(v.to_string());
                    }
                }
                "Content (IOContent)" => {
                    if v.contains("Microsoft Basic Data") {
                        detail.is_bitlocker = true;
                    }
                }
                "File System Personality" => {
                    let fs = v.to_lowercase();
                    if fs.contains("ntfs") || fs.contains("windows_ntfs") {
                        detail.is_ntfs = true;
                    }
                }
                _ => {}
            }
        }
    }

    Ok(detail)
}

/// Get the dislocker mount directory for a given device and base path
pub fn dislocker_dir_for(device: &str, base_dir: &str) -> String {
    let safe = device.replace('/', "_");
    format!("{}/com.bitlocker-tool{}_dislocker", base_dir, safe)
}

