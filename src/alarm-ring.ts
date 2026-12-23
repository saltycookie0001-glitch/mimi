// The ringing view (Kiln Soft): the Stop key. Snooze and Join are in alarm.ts. There is no slide to stop (the owner chose the plain look).
// The keys sit in #r-track (data-keep): a press there stops here, or gesture.ts would capture the pointer on <html> (like volume.ts) or close Mimi.
// Keyboard: the Stop key gets the focus after the ring starts; ring-guard.ts decides which key presses count (not a stray Enter from another window).
import { createGuard } from "./ring-guard";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const keys = $("#r-track"), stopKey = $<HTMLButtonElement>("#r-stop");
const guard = createGuard();

/** The ring starts (alarm.ts). */
export const start = () => guard.start(performance.now(), document.activeElement === stopKey); // the key may keep the focus from the last ring
export const focusStop = () => stopKey.focus({ preventScroll: true });
export function init(stop: () => void) {
  keys.addEventListener("pointerdown", (e) => {
    e.stopPropagation(); // not a tuck drag or a click that closes Mimi (gesture.ts)
  });
  stopKey.addEventListener("focus", () => guard.focus(performance.now()));
  stopKey.addEventListener("keydown", (e) => { if ((e.key === "Enter" || e.key === " ") && !guard.keydown(performance.now(), e.repeat)) e.preventDefault(); });
  stopKey.addEventListener("click", (e) => { if (guard.click(e.detail)) stop(); });
}
