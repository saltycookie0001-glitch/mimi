// Break reminder 20-20-20: Rust (breaks.rs) counts use and says when a break is due; this file shows
// the countdown as a notice with slow blinks, then "Eyes rested!". A click on the notice skips the break.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { panelOpen, showNotice, view } from "./alarm";
import { BREAK_SECS, doneText, breakText } from "./break-text";
import * as prefs from "./prefs";

let left = 0, timer = 0, shown = "";
let hooks = { layout: () => {}, tucked: () => false };

/** True during the countdown: main.ts gives Mimi slow blinks. */
export const active = () => left > 0;

function end(rested: boolean) {
  clearInterval(timer);
  timer = 0; left = 0; // reset the id too (a stale id blocks the next break)
  if (rested) showNotice(doneText(), "go", 3000);
  else hooks.layout();
}

function show() {
  shown = breakText(left);
  showNotice(shown, "go", 1800); // short life: if this file stops, the notice goes away by itself
}

function tick() {
  // Our own notice must still be on screen: a click (skip), a ring or another notice ends the break.
  if (view() !== "notice" || document.querySelector("#n-text")?.textContent !== shown) return end(false);
  if (--left <= 0) return end(true);
  show();
}

function begin() {
  left = BREAK_SECS;
  void invoke("breaks_taken").catch(() => {});
  show();
  timer = window.setInterval(tick, 1000);
}

export function init(h: typeof hooks) {
  hooks = h;
  const enable = (on: boolean) => invoke("breaks_enable", { on }).catch(() => {});
  enable(prefs.getBool("breaks", true));
  window.addEventListener("mimi-pref", (e) => {
    const d = (e as CustomEvent<{ key: string; on: boolean }>).detail;
    if (d.key === "breaks") enable(d.on);
  });
  // Rust asks again every minute while a break is due, so a tucked Mimi shows it after she comes back.
  // ponytail: the reminder does not know about calls or videos (only input counts). Upgrade: treat media playing as use.
  void listen("break-start", () => {
    // Not while the owner types in a field (the notice would cover it); Rust asks again in a minute.
    if (left > 0 || hooks.tucked() || panelOpen() || view() !== null || document.activeElement instanceof HTMLInputElement) return;
    begin();
  });
}
