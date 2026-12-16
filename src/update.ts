// In-app update: Rust (updater.rs) checks GitHub Releases and says "update-ready"; a chip on the
// main menu installs it. The download is signature-checked before it runs.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t } from "./i18n";

const chip = document.querySelector("#home-update") as HTMLButtonElement;
let busy = false, version: string | null = null, state: "" | "progress" | "busy" | "failed" = "", pct = 0;

function paint() {
  chip.style.display = version ? "" : "none";
  if (!version) return;
  chip.title = t("upd.to", { v: version });
  chip.textContent = state === "progress" ? t("upd.progress", { n: pct }) : state === "busy" ? t("upd.updating") : state === "failed" ? t("upd.retry") : t("upd.update");
}

function show(v: string | null) {
  version = v;
  if (!busy) state = "";
  paint();
}

export function init() {
  show(null);
  invoke<string | null>("update_pending").then(show, () => {});
  void listen<string>("update-ready", ({ payload }) => show(payload));
  void listen<number>("update-progress", ({ payload }) => { pct = payload; state = "progress"; paint(); });
  window.addEventListener("mimi-lang", paint);
  chip.addEventListener("click", () => {
    if (busy) return;
    busy = true; chip.disabled = true;
    state = "busy"; paint();
    // Success restarts Mimi, so only a failure comes back here.
    invoke("update_install").catch(() => { busy = false; chip.disabled = false; state = "failed"; paint(); });
  });
}
