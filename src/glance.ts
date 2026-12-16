// Eyes glance at a window that just opened (Rust winwatch.rs sends "glance" with its centre), then go back to the cursor.
// Skipped while the owner is using Mimi, while she is tucked or showing a panel.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as prefs from "./prefs";

const face = document.querySelector(".face") as HTMLElement;
const LOOK_MS = 1200;
let on = prefs.getBool("glance", true), until = 0, timer = 0;
let hooks = { look: (_x: number, _y: number) => {}, calm: () => true, cursor: (): { x: number; y: number } | null => null };

/** True while the eyes look at the new window: the cursor must not pull them back yet. */
export const active = () => performance.now() < until;

function end() {
  until = 0;
  face.style.transition = "";
  const c = hooks.cursor();
  if (c) hooks.look(c.x, c.y);
  else face.style.transform = "";
}

export function init(h: typeof hooks) {
  hooks = h;
  void invoke("winwatch_enable", { on });
  window.addEventListener("mimi-pref", ((e: CustomEvent<{ key: string; on: boolean }>) => {
    if (e.detail.key !== "glance") return;
    on = e.detail.on;
    void invoke("winwatch_enable", { on });
  }) as EventListener);
  void listen<{ x: number; y: number }>("glance", ({ payload }) => {
    if (!on || !hooks.calm() || !Number.isFinite(payload.x) || !Number.isFinite(payload.y)) return;
    face.style.transition = "transform .35s ease-out"; // a slow turn instead of the quick cursor follow
    hooks.look(payload.x, payload.y);
    until = performance.now() + LOOK_MS;
    clearTimeout(timer);
    timer = window.setTimeout(end, LOOK_MS);
  });
}
