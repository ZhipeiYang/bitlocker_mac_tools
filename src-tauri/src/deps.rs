//! Dependencies checking and installation.
//!
//! The core runtime dependency is **macFUSE** (the macOS FUSE kernel extension).
//! Without it, dislocker-fuse and ntfs-3g cannot mount any filesystem.
//!
//! Detection methods (tried in order):
//! 1. `/Library/Filesystems/macfuse.fs/` exists
//! 2. `kextstat` output contains "macfuse" or "fuse"
//! 3. `pkgutil --pkg-info io.macfuse` succeeds
//!
//! Installation:
//! - Uses bundled `Install macFUSE.pkg` with `sudo installer -pkg -target /`
//! - Falls back to opening the official download page

use serde::Serialize;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

// ---------------------------------------------------------------------------
// Data types
// ---------------------------------------------------------------------------

/// Detailed status for a single dependency.
#[derive(Debug, Serialize, Clone)]
pub struct DependencyInfo {
    /// Human-readable name, e.g. "macFUSE"
    pub name: String,
    /// Whether it is installed
    pub installed: bool,
    /// Optional version string
    pub version: Option<String>,
    /// Optional error / detail message
    pub detail: Option<String>,
}

/// Aggregate result returned to the frontend.
#[derive(Debug, Serialize)]
pub struct DependencyStatus {
    pub macfuse: DependencyInfo,
    /// Whether the macFUSE system extension (dext/kext) is actually loaded/approved
    pub macfuse_extension_loaded: bool,
    pub all_ok: bool,
}

// ---------------------------------------------------------------------------
// macFUSE detection helpers
// ---------------------------------------------------------------------------

/// Check if macFUSE filesystem bundle exists (definitive).
fn check_macfuse_bundle() -> Option<String> {
    let paths = [
        "/Library/Filesystems/macfuse.fs",
        "/Library/Filesystems/osxfuse.fs",
    ];
    for p in &paths {
        if Path::new(p).exists() {
            // Try to read version from the plist inside the bundle
            let plist = format!("{}/Contents/Info.plist", p);
            if Path::new(&plist).exists() {
                if let Ok(output) = Command::new("plutil")
                    .args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-", &plist])
                    .output()
                {
                    if output.status.success() {
                        let ver = String::from_utf8_lossy(&output.stdout).trim().to_string();
                        if !ver.is_empty() {
                            return Some(ver);
                        }
                    }
                }
            }
            return Some("(bundle present)".to_string());
        }
    }
    None
}

/// Check if the macFUSE kext / system-extension is loaded.
fn check_macfuse_kext() -> Option<String> {
    // On newer macOS (25+), macFUSE uses FSKit system extension
    let systemext = Command::new("systemextensionsctl")
        .args(["list"])
        .output()
        .ok();
    if let Some(output) = systemext {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                if line.contains("macfuse") || line.contains("io.macfuse") {
                    return Some("(system extension loaded)".to_string());
                }
            }
        }
    }

    // Fallback to kextstat for older macFUSE versions
    let output = Command::new("kextstat").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        if line.contains("macfuse") || line.contains("osxfuse") || line.contains("io.macfuse") {
            let ver = extract_kext_version(line);
            return Some(ver);
        }
    }
    None
}

/// Try to extract bundle version from a kextstat line
fn extract_kext_version(line: &str) -> String {
    if let Some(start) = line.find('(') {
        if let Some(end) = line.find(')') {
            let ver = line[start + 1..end].trim();
            if !ver.is_empty() {
                return ver.to_string();
            }
        }
    }
    "(kext loaded)".to_string()
}

/// Check via pkgutil (macFUSE .pkg receipts).
fn check_macfuse_pkgutil() -> Option<String> {
    let pkg_ids = ["io.macfuse", "com.github.osxfuse.pkg.Core"];
    for id in &pkg_ids {
        if let Ok(output) = Command::new("pkgutil").args(["--pkg-info", id]).output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                for line in text.lines() {
                    if let Some(ver) = line.strip_prefix("version: ") {
                        return Some(ver.trim().to_string());
                    }
                }
                return Some("(pkg installed)".to_string());
            }
        }
    }
    None
}

/// Aggregate check: returns (installed, version)
fn check_macfuse_path() -> (bool, Option<String>) {
    // Try in order of reliability
    if let Some(ver) = check_macfuse_bundle() {
        return (true, Some(ver));
    }
    if let Some(ver) = check_macfuse_kext() {
        return (true, Some(ver));
    }
    if let Some(ver) = check_macfuse_pkgutil() {
        return (true, Some(ver));
    }
    (false, None)
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Check all runtime dependencies and return status.
pub fn check_all() -> DependencyStatus {
    let (macfuse_installed, macfuse_ver) = check_macfuse_path();
    let ext_loaded = check_extension_loaded();

    let (status_ok, detail) = if !macfuse_installed {
        (false, Some(
            "macFUSE is not installed. It is required for mounting BitLocker and NTFS drives.".to_string()
        ))
    } else if !ext_loaded {
        (false, Some(
            "macFUSE is installed but the system extension has not been authorized. \
             Open System Settings → Privacy & Security, scroll to Security, \
             and click Allow to enable the macFUSE system extension. \
             A restart may be required.".to_string()
        ))
    } else {
        (true, None)
    };

    let macfuse = DependencyInfo {
        name: "macFUSE".to_string(),
        installed: macfuse_installed,
        version: macfuse_ver,
        detail,
    };

    DependencyStatus {
        macfuse,
        macfuse_extension_loaded: ext_loaded,
        all_ok: status_ok,
    }
}

/// Check whether the macFUSE system extension (dext) or kernel extension (kext)
/// is actually loaded and approved by the user.
fn check_extension_loaded() -> bool {
    // Check FSKit system extension (macFUSE 5.x on macOS 25+)
    if let Ok(output) = Command::new("systemextensionsctl")
        .args(["list"])
        .output()
    {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                if line.contains("macfuse") || line.contains("io.macfuse") {
                    // Check that it's "activated" not "waiting for approval"
                    if line.contains("activated") || line.contains("active") {
                        return true;
                    }
                }
            }
        }
    }

    // Fallback: check kextstat for older macFUSE versions
    if let Ok(output) = Command::new("kextstat").output() {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                if line.contains("macfuse") || line.contains("osxfuse") || line.contains("io.macfuse") {
                    return true;
                }
            }
        }
    }

    false
}

/// Resolve the path to the bundled macFUSE .pkg installer.
///
/// Priority:
/// 1. Path provided externally (from AppState, resolved by Tauri resource system)
/// 2. Dev-mode fallback: `<project>/src-tauri/resources/pkg/Install macFUSE.pkg`
/// 3. Production fallback: `<app>/Resources/pkg/Install macFUSE.pkg`
pub fn resolve_pkg_path(external: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(p) = external {
        if p.exists() {
            return Some(p);
        }
    }

    // Dev-mode: source tree
    let dev_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("pkg")
        .join("Install macFUSE.pkg");
    if dev_path.exists() {
        return Some(dev_path);
    }

    // Production: look relative to the executable
    if let Ok(exe) = std::env::current_exe() {
        // Tauri app bundles put resources in ../Resources relative to the binary
        let res_path = exe.parent()
            .and_then(|p| p.parent())
            .map(|p| p.join("Resources"))
            .unwrap_or_else(|| PathBuf::from("../Resources"));
        let prod_path = res_path.join("pkg").join("Install macFUSE.pkg");
        if prod_path.exists() {
            return Some(prod_path);
        }
    }

    None
}

/// Install macFUSE from the bundled .pkg using macOS `installer`.
pub fn install_macfuse(pkg_path: Option<PathBuf>) -> Result<String, String> {
    let pkg = resolve_pkg_path(pkg_path).ok_or_else(|| {
        "macFUSE installer package not found. Please download macFUSE manually from https://macfuse.io".to_string()
    })?;

    log_info!("[DEPS] Installing macFUSE from: {}", pkg.display());

    // Use sudo -S with Touch ID (pam_tid.so) — no GUI password dialog.
    let output = Command::new("sudo")
        .arg("-S")
        .args(["installer", "-pkg", &pkg.to_string_lossy(), "-target", "/"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output()
        .map_err(|e| format!("Failed to launch installer: {}", e))?;

    if output.status.success() {
        log_info!("[DEPS] macFUSE installed successfully");
        Ok("macFUSE has been installed. You may need to authorize the System Extension in System Settings → Privacy & Security.".to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        log_error!("[DEPS] Installer failed: {}", stderr.trim());
        Err(format!(
            "Installation failed. Please try manually:\n\
             1. Download macFUSE from https://macfuse.io\n\
             2. Open the .dmg and run the installer\n\
             3. Authorize the System Extension\n\n\
             Error: {}",
            stderr.trim()
        ))
    }
}

/// Open the macFUSE download page in the default browser.
pub fn open_macfuse_download_page() -> Result<(), String> {
    Command::new("open")
        .arg("https://macfuse.io")
        .output()
        .map(|_| ())
        .map_err(|e| format!("Failed to open browser: {}", e))
}
