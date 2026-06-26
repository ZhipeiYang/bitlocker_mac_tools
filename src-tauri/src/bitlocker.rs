use std::process::Command;

pub struct BinPaths {
    pub fuse_bin: String,
    pub ntfs_bin: String,
    pub lib_dir: String,
}

// ---------------------------------------------------------------------------
// Privileged execution via sudo with Touch ID
//
// On Apple Silicon Macs, Touch ID can be used for sudo authentication by
// enabling `pam_tid.so` in `/etc/pam.d/sudo_local`:
//
//     auth       sufficient     pam_tid.so
//
// When configured, `sudo -S` reads the password from stdin – but if
// pam_tid successfully authenticates via Touch ID, the password is never
// requested and the user sees only the system Touch ID prompt.
//
// We pass `Stdio::null()` for stdin so that if Touch ID fails (e.g. too
// many attempts, or not configured), sudo receives EOF / empty password
// and the operation fails with a clear authentication error – no GUI
// password dialog appears.
// ---------------------------------------------------------------------------

/// Run a command as root using `sudo -S` (Touch ID / null stdin).
fn run_privileged(args: &[&str]) -> Result<String, String> {
    let output = Command::new("sudo")
        .arg("-S")
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output()
        .map_err(|e| format!("sudo failed: {}", e))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        let err = String::from_utf8_lossy(&output.stderr);
        let err_lower = err.to_lowercase();
        if err_lower.contains("incorrect password") || err_lower.contains("authentication failed") {
            return Err("Touch ID authentication failed or was cancelled.".to_string());
        }
        Err(format!("Failed: {}", err.trim()))
    }
}

/// Run a binary as root with DYLD_LIBRARY_PATH set, via sudo -S.
fn run_privileged_env(bin: &str, ld: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new("sudo")
        .arg("-S")
        .arg(bin)
        .args(args)
        .env("DYLD_LIBRARY_PATH", ld)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output()
        .map_err(|e| format!("sudo failed: {}", e))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        let err = String::from_utf8_lossy(&output.stderr);
        let out = String::from_utf8_lossy(&output.stdout);
        let combined = format!("{} {}", out, err).to_lowercase();
        if combined.contains("unable to grab") || combined.contains("vmk or fvek") {
            return Err("Incorrect BitLocker password.".to_string());
        }
        if combined.contains("incorrect password") || combined.contains("authentication failed") {
            return Err("Touch ID authentication failed or was cancelled.".to_string());
        }
        Err(format!("Failed: {}", err.trim()))
    }
}

pub fn unlock_and_mount(bins: &BinPaths, device: &str, passwd: &str) -> Result<String, String> {
    let fp = &bins.fuse_bin;
    let np = &bins.ntfs_bin;
    let ld = &bins.lib_dir;
    let pass = format!("-u{}", passwd);
    let fm = "/Volumes/BitLocker";
    let dm = "/Volumes/BitLockerData";

    // Clean up any stale processes / mount points (non-privileged kill first)
    let _ = Command::new("pkill").args(["-9", "ntfs-3g", "dislocker-fuse"]).output();
    let _ = run_privileged(&["pkill", "-9", "ntfs-3g"]);
    let _ = run_privileged(&["pkill", "-9", "dislocker-fuse"]);
    let _ = run_privileged(&["diskutil", "unmount", dm]);
    let _ = run_privileged(&["diskutil", "unmount", fm]);
    let _ = run_privileged(&["rm", "-rf", fm, dm]);
    run_privileged(&["mkdir", "-p", fm, dm])?;

    log_info!("[MOUNT] Step 1: dislocker-fuse (Touch ID may prompt)...");
    run_privileged_env(fp, ld, &["-V", device, &pass, "--", fm])?;
    log_info!("[MOUNT] FUSE OK");

    let df = format!("{}/dislocker-file", fm);
    log_info!("[MOUNT] Step 2: ntfs-3g (Touch ID may prompt)...");
    run_privileged_env(np, ld, &[
        "-o", "allow_other,local,auto_xattr,volname=BitLocker",
        &df,
        dm,
    ])?;
    log_info!("[MOUNT] OK");
    Ok(dm.to_string())
}

pub fn unmount_and_lock() -> Result<String, String> {
    let _ = run_privileged(&["pkill", "-9", "ntfs-3g"]);
    let _ = run_privileged(&["pkill", "-9", "dislocker-fuse"]);
    let _ = run_privileged(&["diskutil", "unmount", "/Volumes/BitLockerData"]);
    let _ = run_privileged(&["diskutil", "unmount", "/Volumes/BitLocker"]);
    Ok("Unmounted and locked.".to_string())
}

/// Mount a non-BitLocker NTFS volume using ntfs-3g directly
pub fn mount_ntfs(bins: &BinPaths, device: &str, volume_name: &str) -> Result<String, String> {
    let np = &bins.ntfs_bin;
    let ld = &bins.lib_dir;

    // Clean up any leftover
    let _ = run_privileged(&["pkill", "-9", "ntfs-3g"]);

    // Build mount point: /Volumes/NTFS-<volume_name>
    let safe_name = if volume_name.is_empty() {
        device.replace('/', "_")
    } else {
        volume_name.to_string()
    };
    let safe_name: String = safe_name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let mount_point = format!("/Volumes/NTFS-{}", safe_name);

    log_info!("[NTFS] Mount point: {}", mount_point);

    run_privileged(&["mkdir", "-p", &mount_point])?;

    log_info!("[NTFS] Mounting {} -> {} via ntfs-3g", device, mount_point);
    run_privileged_env(np, ld, &[
        "-o", "allow_other,local,auto_xattr,volname=NTFS",
        device,
        &mount_point,
    ])?;

    log_info!("[NTFS] Mount OK at {}", mount_point);
    Ok(mount_point)
}

/// Unmount a specific mount point (used for plain NTFS mounts)
pub fn unmount_ntfs(mount_point: &str) -> Result<String, String> {
    log_info!("[NTFS] Unmounting {}", mount_point);
    let _ = run_privileged(&["pkill", "-9", "ntfs-3g"]);
    let _ = run_privileged(&["diskutil", "unmount", mount_point]);
    let _ = run_privileged(&["umount", mount_point]);
    Ok(format!("Unmounted {}.", mount_point))
}
