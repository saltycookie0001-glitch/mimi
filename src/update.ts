// In-app update: Rust (updater.rs) checks GitHub Releases and says "update-ready"; a chip on the
// main menu installs it. The download is signature-checked before it runs.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

const chip = document.querySelector("#home-update") as HTMLButtonElement;
let busy = false;

function show(version: string | null) {
  chip.style.display = version ? "" : "none";
  if (version && !busy) chip.textContent = `Update to ${version}`;
}

export function init() {
  show(null);
  invoke<string | null>("update_pending").then(show, () => {});
  void listen<string>("update-ready", ({ payload }) => show(payload));
  void listen<number>("update-progress", ({ payload }) => { chip.textContent = `Updating… ${payload}%`; });
  chip.addEventListener("click", () => {
    if (busy) return;
    busy = true; chip.disabled = true;
    chip.textContent = "Updating…";
    // Success restarts Mimi, so only a failure comes back here.
    invoke("update_install").catch(() => { busy = false; chip.disabled = false; chip.textContent = "Update failed: retry"; });
  });
}
