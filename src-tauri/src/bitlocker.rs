use std::io::Write;
use std::process::Command;

pub struct BinPaths {
    pub fuse_bin: String,
    pub ntfs_bin: String,
    pub lib_dir: String,
}

/// sudo -S with empty password.
/// pam_tid.so.2 triggers Touch ID; empty password is ignored if Touch ID succeeds.
fn run(args: &[&str]) -> Result<String, String> {
    let mut child = Command::new("sudo").arg("-S").args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn().map_err(|e| format!("spawn: {}", e))?;
    if let Some(mut s) = child.stdin.take() { let _ = writeln!(s, ""); }
    let out = child.wait_with_output().map_err(|e| format!("wait: {}", e))?;
    if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).to_string()) }
    else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(format!("Failed: {}", err.trim()))
    }
}

fn run_env(bin: &str, ld: &str, args: &[&str]) -> Result<String, String> {
    let mut child = Command::new("sudo").arg("-S").arg(bin).args(args)
        .env("DYLD_LIBRARY_PATH", ld)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn().map_err(|e| format!("spawn: {}", e))?;
    if let Some(mut s) = child.stdin.take() { let _ = writeln!(s, ""); }
    let out = child.wait_with_output().map_err(|e| format!("wait: {}", e))?;
    if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).to_string()) }
    else {
        let err = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let c = format!("{} {}", stdout, err).to_lowercase();
        if c.contains("unable to grab") || c.contains("vmk or fvek") {
            return Err("Incorrect BitLocker password.".to_string());
        }
        Err(format!("Failed: {}", err.trim()))
    }
}

pub fn unlock_and_mount(bins: &BinPaths, device: &str, passwd: &str) -> Result<String, String> {
    let fp = &bins.fuse_bin; let np = &bins.ntfs_bin; let ld = &bins.lib_dir;
    let pass = format!("-u{}", passwd);
    let fm = "/Volumes/BitLocker"; let dm = "/Volumes/BitLockerData";

    let _ = Command::new("pkill").args(["-9", "ntfs-3g", "dislocker-fuse"]).output();
    let _ = run(&["pkill", "-9", "ntfs-3g"]);
    let _ = run(&["pkill", "-9", "dislocker-fuse"]);
    let _ = run(&["diskutil", "unmount", dm]);
    let _ = run(&["diskutil", "unmount", fm]);
    let _ = run(&["rm", "-rf", fm, dm]);
    run(&["mkdir", "-p", fm, dm])?;

    log_info!("[MOUNT] Step 1: dislocker-fuse (Touch ID)...");
    run_env(fp, ld, &["-V", device, &pass, "--", fm])?;
    log_info!("[MOUNT] FUSE OK");

    let df = format!("{}/dislocker-file", fm);
    log_info!("[MOUNT] Step 2: ntfs-3g (Touch ID)...");
    run_env(np, ld, &["-o", "allow_other,local,auto_xattr,volname=BitLocker", &df, dm])?;
    log_info!("[MOUNT] OK");
    Ok(dm.to_string())
}

pub fn unmount_and_lock() -> Result<String, String> {
    let _ = run(&["pkill", "-9", "ntfs-3g"]);
    let _ = run(&["pkill", "-9", "dislocker-fuse"]);
    let _ = run(&["diskutil", "unmount", "/Volumes/BitLockerData"]);
    let _ = run(&["diskutil", "unmount", "/Volumes/BitLocker"]);
    Ok("Unmounted and locked.".to_string())
}

/// Mount a non-BitLocker NTFS volume using ntfs-3g directly
pub fn mount_ntfs(bins: &BinPaths, device: &str, volume_name: &str) -> Result<String, String> {
    let np = &bins.ntfs_bin;
    let ld = &bins.lib_dir;

    // Clean up any leftover
    let _ = run(&["pkill", "-9", "ntfs-3g"]);

    // Build mount point: /Volumes/NTFS-<volume_name>
    let safe_name = if volume_name.is_empty() {
        device.replace('/', "_")
    } else {
        volume_name.to_string()
    };
    // Sanitize: only keep alphanumeric, underscore, hyphen
    let safe_name: String = safe_name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let mount_point = format!("/Volumes/NTFS-{}", safe_name);

    log_info!("[NTFS] Mount point: {}", mount_point);

    // Make sure mount point exists
    run(&["mkdir", "-p", &mount_point])?;

    log_info!("[NTFS] Mounting {} -> {} via ntfs-3g", device, mount_point);
    run_env(np, ld, &[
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
    let _ = run(&["pkill", "-9", "ntfs-3g"]);
    let _ = run(&["diskutil", "unmount", mount_point]);
    // Also try umount as fallback
    let _ = run(&["umount", mount_point]);
    Ok(format!("Unmounted {}.", mount_point))
}
