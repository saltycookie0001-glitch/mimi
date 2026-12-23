// In-app update: Rust (updater.rs) checks GitHub Releases and says "update-ready"; a chip on the
// small dot on the main menu installs it. The download is signature-checked before it runs.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t } from "./i18n";
import * as eyes from "./eyes";

const chip = document.querySelector("#home-update") as HTMLButtonElement;
let busy = false, version: string | null = null, state: "" | "progress" | "busy" | "failed" = "", pct = 0;

/** The update key is a small amber dot on the Settings key (home.css .upd-dot): the text is its tooltip and label. */
function paint() {
  chip.hidden = !version;
  if (!version) return;
  const text = state === "progress" ? t("upd.progress", { n: pct }) : state === "busy" ? t("upd.updating") : state === "failed" ? t("upd.retry") : t("upd.update");
  chip.setAttribute("aria-label", t("upd.to", { v: version }) + ". " + text); // no title: a tooltip at the right edge is cut by the window
  chip.dataset.state = state; // busy, progress and failed show in the dot (home.css)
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
  void listen<number>("update-progress", ({ payload }) => { pct = payload; state = "progress"; paint(); eyes.setProgress(payload / 100); });
  window.addEventListener("mimi-lang", paint);
  chip.addEventListener("click", () => {
    if (busy) return;
    busy = true; chip.disabled = true;
    state = "busy"; paint();
    // Success restarts Mimi, so only a failure comes back here.
    invoke("update_install").catch(() => { busy = false; chip.disabled = false; state = "failed"; paint(); eyes.setProgress(null); });
  });
}
