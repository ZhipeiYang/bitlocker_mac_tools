import { invoke } from "@tauri-apps/api/core";
import { listen, emit } from "@tauri-apps/api/event";

let volumes = [];

const $ = (id) => document.getElementById(id);
const scanBtn = $("scan-btn");
const statusText = $("status-text");
const disksContainer = $("disks-container");

const modal = $("modal");
const modalDevice = $("modal-device");
const modalName = $("modal-name");
const modalSize = $("modal-size");
const modalBLPass = $("bitlocker-password");
const modalError = $("modal-error");
const modalProgress = $("modal-progress");
const progressText = $("progress-text");
const modalConfirm = $("modal-confirm");
const modalCancel = $("modal-cancel");
const modalCloseBtn = $("modal-close-btn");

let currentDevice = null;

function setStatus(msg, isError) {
  statusText.textContent = msg;
  statusText.style.color = isError ? "var(--danger)" : "var(--text-secondary)";
}

function escapeHtml(s) {
  const d = document.createElement("div");
  d.textContent = s;
  return d.innerHTML;
}

function formatErrorHtml(msg) {
  if (!msg) return "Unknown error.";
  return msg.split("\n").map(line => {
    const t = line.trim();
    if (!t) return "";
    if (t.startsWith("***") || t.startsWith("Hint:")) {
      return `<div class="error-hint">${escapeHtml(t.replace(/^\*{3}\s*/, "").replace(/^Hint:\s*/, ""))}</div>`;
    }
    return `<div class="error-line">${escapeHtml(t)}</div>`;
  }).join("");
}

function showError(msg) { modalError.innerHTML = formatErrorHtml(msg); modalError.classList.remove("hidden"); }
function hideError() { modalError.classList.add("hidden"); modalError.innerHTML = ""; }
function showProgress(msg) { progressText.textContent = msg; modalProgress.classList.remove("hidden"); }
function hideProgress() { modalProgress.classList.add("hidden"); }

// ── Scan ──
async function scanDisks() {
  scanBtn.disabled = true;
  setStatus("Scanning...");
  try {
    const state = await invoke("list_disks");
    volumes = state.volumes || [];
    renderVolumes();
    setStatus(`${volumes.length} volume(s) found`);
  } catch (err) {
    disksContainer.innerHTML = `<div class="error-inline">${formatErrorHtml(err)}</div>`;
    setStatus("Scan failed", true);
  } finally { scanBtn.disabled = false; }
}

function renderVolumes() {
  if (!volumes.length) {
    disksContainer.innerHTML = '<p class="placeholder">No external drives detected.</p>';
    return;
  }
  let html = `<table class="disk-table"><thead><tr>
    <th>Device</th><th>Name</th><th>Size</th><th>BitLocker</th><th>Status</th><th>Action</th>
  </tr></thead><tbody>`;
  for (let i = 0; i < volumes.length; i++) {
    const v = volumes[i];
    const key = v.device.replace("/dev/", "");
    html += `<tr>
      <td><div class="disk-device">${escapeHtml(key)}</div></td>
      <td><div class="disk-name">${escapeHtml(v.volume_name || v.name || "-")}</div>
        ${v.mount_point ? `<div class="mount-info">Mounted at: ${escapeHtml(v.mount_point)}</div>` : ""}
      </td>
      <td><span class="disk-size">${escapeHtml(v.size)}</span></td>
      <td><span class="bitlocker-badge ${v.is_bitlocker ? "yes" : "no"}">${v.is_bitlocker ? "Yes" : "No"}</span></td>
      <td><span class="status-dot ${v.is_mounted ? "unlocked" : "locked"}"></span>${v.is_mounted ? "Mounted" : v.is_ntfs ? "NTFS" : "Locked"}</td>
      <td>${v.is_mounted
        ? `<button class="action-btn unmount-btn" data-idx="${i}" data-action="unmount">Unmount</button>`
        : v.is_ntfs
          ? `<button class="action-btn ntfs-mount" data-idx="${i}" data-action="mount-ntfs">Mount NTFS</button>`
          : `<button class="action-btn unlock" data-idx="${i}" data-action="unlock">Unlock</button>`
      }</td>
    </tr>`;
  }
  html += "</tbody></table>";
  disksContainer.innerHTML = html;
  attachButtonListeners();
}

function attachButtonListeners() {
  document.querySelectorAll("[data-idx]").forEach(el => {
    const idx = parseInt(el.dataset.idx);
    const vol = volumes[idx];
    if (!vol) return;
    el.addEventListener("click", () => {
      if (el.dataset.action === "unlock") openModal(vol);
      else if (el.dataset.action === "mount-ntfs") handleMountNtfs(vol);
      else if (el.dataset.action === "unmount") handleUnmount(vol);
    });
  });
}

// ── Modal ──
function openModal(vol) {
  currentDevice = vol;
  modalDevice.textContent = vol.device;
  modalName.textContent = vol.volume_name || vol.name || "-";
  modalSize.textContent = vol.size;
  modalBLPass.value = "";
  hideError(); hideProgress();
  modalConfirm.disabled = false;
  modal.classList.remove("hidden");
  setTimeout(() => modalBLPass.focus(), 100);
}

function closeModal() { modal.classList.add("hidden"); currentDevice = null; }
modalCloseBtn.addEventListener("click", closeModal);
modalCancel.addEventListener("click", closeModal);
modal.addEventListener("click", (e) => {
  if (e.target.closest(".modal-content") === null && !e.target.closest(".modal-backdrop")) return;
  closeModal();
});

modalConfirm.addEventListener("click", async () => {
  const vol = currentDevice;
  if (!vol) return;
  const blPw = modalBLPass.value.trim();
  if (!blPw) { showError("Please enter a BitLocker password."); return; }

  hideError(); showProgress("Touch ID authentication…");
  modalConfirm.disabled = true;

  try {
    showProgress("Mounting via Touch ID…");

    const mountPoint = await invoke("unlock_and_mount", {
      device: vol.device,
      password: blPw,
    });
    hideProgress(); showProgress("Mounted successfully!");
    setTimeout(async () => {
      closeModal();
      await scanDisks();
      emit("tray-refresh");
    }, 1500);
  } catch (err) {
    hideProgress();
    showError(typeof err === "string" ? err : err.message || "Failed");
    modalConfirm.disabled = false;
  }
});

modalBLPass.addEventListener("keydown", (e) => { if (e.key === "Enter") modalConfirm.click(); });

// ── Mount NTFS ──
async function handleMountNtfs(vol) {
  setStatus("Mounting NTFS...");
  try {
    const mountPoint = await invoke("mount_ntfs", {
      device: vol.device,
      volumeName: vol.volume_name || vol.name || "NTFS",
    });
    setStatus("NTFS mounted at: " + mountPoint);
    await scanDisks();
    emit("tray-refresh");
  } catch (err) {
    setStatus(typeof err === "string" ? err : err.message || "Mount failed", true);
  }
}

// ── Unmount ──
async function handleUnmount(vol) {
  if (vol.mount_point) {
    setStatus("Unmounting...");
    try {
      if (vol.is_bitlocker || vol.mount_point.includes("BitLocker")) {
        const result = await invoke("unmount_and_lock");
        setStatus("Unmounted: " + result);
      } else {
        const result = await invoke("unmount_ntfs", {
          mountPoint: vol.mount_point,
        });
        setStatus("Unmounted: " + result);
      }
      await scanDisks();
      emit("tray-refresh");
    } catch (err) {
      setStatus(typeof err === "string" ? err : err.message || "Unmount failed", true);
    }
  } else {
    setStatus("No mount point found for this volume", true);
  }
}

// ── Init ──
scanBtn.addEventListener("click", scanDisks);

// ── Dependency check ──
const depBanner = $("dep-banner");
const depTitle = $("dep-title");
const depMessage = $("dep-message");
const depInstallBtn = $("dep-install-btn");
const depRetryBtn = $("dep-retry-btn");

async function checkDependencies() {
  try {
    const status = await invoke("check_dependencies");
    if (status.all_ok) {
      depBanner.classList.add("hidden");
    } else {
      const dep = status.macfuse;
      if (!dep.installed) {
        // macFUSE not installed at all → show install banner
        depTitle.textContent = `${dep.name} Required`;
        depMessage.textContent = dep.detail || "Please install to use BitLocker & NTFS features.";
        depInstallBtn.textContent = "Install";
        depInstallBtn.classList.remove("success");
        depInstallBtn.disabled = false;
        depBanner.classList.remove("hidden");
      } else if (!status.macfuse_extension_loaded) {
        // macFUSE installed but extension not authorized
        depTitle.textContent = `${dep.name} Extension Not Authorized`;
        depMessage.textContent = dep.detail || "Please authorize in System Settings.";
        depInstallBtn.textContent = "Open System Settings";
        depInstallBtn.classList.remove("success");
        depInstallBtn.disabled = false;
        depBanner.classList.remove("hidden");
      } else {
        depBanner.classList.add("hidden");
      }
    }
  } catch (err) {
    console.error("Dependency check failed:", err);
    depBanner.classList.add("hidden");
  }
}

depInstallBtn.addEventListener("click", async () => {
  depInstallBtn.disabled = true;

  // Check current state: if macFUSE installed but extension not loaded, open System Settings
  const currentStatus = await invoke("check_dependencies").catch(() => null);
  if (currentStatus && currentStatus.macfuse.installed && !currentStatus.macfuse_extension_loaded) {
    depInstallBtn.textContent = "Opening...";
    depTitle.textContent = "Authorize System Extension";
    depMessage.textContent = "Opening System Settings → Privacy & Security. Look for the macFUSE entry and click Allow.";
    try {
      await invoke("open_system_settings_security");
    } catch (_) {
      depMessage.textContent = "Please open System Settings → Privacy & Security manually and click Allow for macFUSE.";
    }
    depInstallBtn.disabled = false;
    depInstallBtn.textContent = "Open System Settings";
    return;
  }

  depInstallBtn.textContent = "Installing...";
  depMessage.textContent = "Touch ID verification will be used to authorize the installation.";
  depTitle.textContent = "Installing macFUSE...";

  try {
    const result = await invoke("install_macfuse");
    depTitle.textContent = "Installation Complete";
    depMessage.textContent = result;
    depInstallBtn.textContent = "Installed ✓";
    depInstallBtn.classList.add("success");
    setTimeout(checkDependencies, 3000);
  } catch (err) {
    const msg = typeof err === "string" ? err : err.message || "Unknown error";
    if (msg.toLowerCase().includes("cancel")) {
      depTitle.textContent = "Installation Cancelled";
      depMessage.textContent = "You can try again anytime.";
      depInstallBtn.textContent = "Install";
      depInstallBtn.disabled = false;
    } else {
      depTitle.textContent = "Installation Failed";
      depMessage.textContent = msg;
      depInstallBtn.textContent = "Retry Install";
      depInstallBtn.disabled = false;
    }
  }
});

depRetryBtn.addEventListener("click", () => {
  depRetryBtn.disabled = true;
  depRetryBtn.textContent = "Checking...";
  checkDependencies().finally(() => {
    depRetryBtn.disabled = false;
    depRetryBtn.textContent = "Retry Check";
  });
});

// Check deps on startup
checkDependencies();

scanDisks();

// ── Listen for tray "Unlock BitLocker" event ──
listen("open-unlock-modal", (event) => {
  const data = event.payload;
  let vol = volumes.find(v => v.device === data.device);
  if (!vol) {
    vol = {
      device: data.device,
      volume_name: data.volume_name || "",
      name: "",
      size: data.size || "",
      is_bitlocker: true,
      is_ntfs: false,
      is_mounted: false,
      mount_point: null,
      filesystem_type: "Microsoft Basic Data",
      is_internal: false,
    };
  }
  const modalEl = document.getElementById("modal");
  if (modalEl && modalEl.classList.contains("hidden")) {
    openModal(vol);
  }
});
