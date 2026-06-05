import { invoke } from "@tauri-apps/api/core";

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
      <td><span class="status-dot ${v.is_mounted ? "unlocked" : "locked"}"></span>${v.is_mounted ? "Mounted" : "Locked"}</td>
      <td>${v.is_mounted
        ? `<button class="action-btn unmount-btn" data-idx="${i}" data-action="unmount">Unmount</button>`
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

  hideError(); showProgress("Authenticating via Touch ID...");
  modalConfirm.disabled = true;

  try {
    showProgress("Mounting (may ask for Touch ID)...");

    const mountPoint = await invoke("unlock_and_mount", {
      device: vol.device,
      password: blPw,
    });
    hideProgress(); showProgress("Mounted successfully!");
    setTimeout(async () => { closeModal(); await scanDisks(); }, 1500);
  } catch (err) {
    hideProgress();
    showError(typeof err === "string" ? err : err.message || "Failed");
    modalConfirm.disabled = false;
  }
});

modalBLPass.addEventListener("keydown", (e) => { if (e.key === "Enter") modalConfirm.click(); });

// ── Unmount ──
async function handleUnmount(vol) {
  setStatus("Unmounting...");
  try {
    const result = await invoke("unmount_and_lock");
    setStatus("Unmounted: " + result);
    await scanDisks();
  } catch (err) {
    setStatus(typeof err === "string" ? err : err.message || "Unmount failed", true);
  }
}

// ── Init ──
scanBtn.addEventListener("click", scanDisks);
scanDisks();
