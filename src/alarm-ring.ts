// The ringing view: time, name, Snooze and the "Slide to stop" track.
// Mouse and touch: drag the knob past 85 % of the track to stop; let go earlier and it springs back.
// Keyboard: hold Enter or Space for 1 s on the track (the knob fills as you hold).
// The pointer is captured on the track and pointerdown stops here, or gesture.ts would capture it on <html> (like volume.ts).
import { holdProgress, slideDone } from "./alarm-util";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const track = $("#r-track"), knob = $("#r-knob");
const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const room = () => Math.max(0, track.clientWidth - knob.offsetWidth - 8); // the knob sits 4 px from each end

let onStop = () => {};
let drag: { startX: number; base: number } | null = null;
let x = 0, hold = 0, holdT0 = 0;

function paint(px: number) {
  x = px;
  const m = room();
  track.style.setProperty("--x", px.toFixed(1) + "px");
  track.style.setProperty("--p", (m ? Math.min(1, px / m) : 0).toFixed(3));
}
/** Back to the start: with a short ease-out unless motion is reduced. */
function springBack() {
  if (!calm()) { track.dataset.back = "1"; window.setTimeout(() => delete track.dataset.back, 380); }
  paint(0);
}
export function reset() {
  drag = null; cancelHold();
  delete track.dataset.drag; delete track.dataset.back;
  paint(0);
}
function release() {
  if (!drag) return;
  drag = null;
  delete track.dataset.drag;
  if (slideDone(x, room())) { paint(room()); onStop(); } else springBack();
}

function cancelHold() {
  if (!hold) return;
  cancelAnimationFrame(hold); hold = 0;
  delete track.dataset.drag;
  springBack();
}
function holdStep(now: number) {
  const p = holdProgress(now - holdT0);
  paint(p * room());
  if (p >= 1) { hold = 0; delete track.dataset.drag; onStop(); return; }
  hold = requestAnimationFrame(holdStep);
}

export function init(stop: () => void) {
  onStop = stop;
  track.addEventListener("pointerdown", (e) => {
    e.stopPropagation(); // not a tuck drag or a click that closes Mimi (gesture.ts)
    if (e.button !== 0 || hold || !(e.target as Element).closest("#r-knob")) return;
    try { track.setPointerCapture(e.pointerId); } catch { /* a synthetic event has no live pointer */ }
    drag = { startX: e.clientX, base: x };
    track.dataset.drag = "1";
    track.focus({ preventScroll: true });
    e.preventDefault();
  });
  track.addEventListener("pointermove", (e) => {
    if (!drag) return;
    if (e.buttons === 0) return release(); // the release was lost
    paint(Math.min(room(), Math.max(0, drag.base + e.clientX - drag.startX)));
  });
  window.addEventListener("blur", () => { if (drag) { drag = null; delete track.dataset.drag; springBack(); } }); // focus lost mid-drag: spring back, never stop
  track.addEventListener("pointerup", release);
  track.addEventListener("pointercancel", release);
  track.addEventListener("lostpointercapture", release);
  track.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" && e.key !== " ") return;
    e.preventDefault();
    if (e.repeat || hold || drag) return;
    track.dataset.drag = "1";
    holdT0 = performance.now();
    hold = requestAnimationFrame(holdStep);
  });
  track.addEventListener("keyup", (e) => { if (e.key === "Enter" || e.key === " ") cancelHold(); });
  track.addEventListener("blur", cancelHold);
}
