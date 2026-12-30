// The eye wobble on a mode change (main.ts render()). Pure, so tests can check it.
import type { Mode } from "./consts";

/** Modes that open to a full panel (menu, card and every panel). */
const EXPANDED = new Set<Mode>(["card", "home", "alarms", "ring", "spotify", "spsetup", "settings", "shelf", "tour", "ask", "gcal", "sysmon", "convert", "update", "kiln", "today"]);
export const isExpanded = (m: Mode) => EXPANDED.has(m);

/** Wobble only for small changes: idle, sleep, mini, peek/notice. Never when either side is expanded, and no wobble for idle<->sleep or into or out of tucked. */
export function shouldWobble(from: Mode, to: Mode): boolean {
  if (isExpanded(from) || isExpanded(to)) return false;
  if (from === "tucked" || to === "tucked") return false;
  return !((from === "idle" && to === "sleep") || (from === "sleep" && to === "idle"));
}
