// Wake-up yawn: when the owner comes back after 10+ minutes away, Mimi squeezes her eyes shut, yawns and stretches (the eyes only).
// Rust (activity.rs) sees the return and sends "idle-return"; this file decides if she may yawn now.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as prefs from "./prefs";
import * as sounds from "./sounds";
import { YAWN_MS, AFTER_MS, shouldYawn, yawnMood } from "./yawn-util";

let start = -1e9, last = -1e9, hooks = { calm: () => true, layout: () => {} };
const on = () => prefs.getBool("yawn", true);

/** "m-yawn" while she yawns, "m-happy" right after, else "" (main.ts render()). */
export const mood = () => (hooks.calm() ? yawnMood(start, performance.now()) : "");

function go() {
  const now = performance.now();
  start = last = now;
  hooks.layout();
  sounds.play("yawn");
  const wrap = document.querySelector(".face-wrap");
  // The stretch is only the eyes, like every other bounce; reduced motion keeps the face change only.
  if (!matchMedia("(prefers-reduced-motion: reduce)").matches)
    wrap?.animate([{ transform: "scale(1,1)" }, { transform: "scale(.94,1.2)", offset: 0.4 }, { transform: "scale(1,1)" }], { duration: YAWN_MS, easing: "ease-in-out", composite: "add" });
  setTimeout(hooks.layout, YAWN_MS + 20);
  setTimeout(hooks.layout, YAWN_MS + AFTER_MS + 20);
}

export function init(h: typeof hooks) {
  hooks = h;
  void invoke("yawn_enable", { on: on() });
  window.addEventListener("mimi-pref", ((e: CustomEvent<{ key: string; on: boolean }>) => {
    if (e.detail.key === "yawn") void invoke("yawn_enable", { on: e.detail.on });
  }) as EventListener);
  void listen<{ idle_secs: number }>("idle-return", ({ payload }) => {
    if (on() && document.visibilityState === "visible" && shouldYawn(payload.idle_secs, last, performance.now(), hooks.calm())) go();
  });
}
