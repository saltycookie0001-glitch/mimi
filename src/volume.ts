// Settings volume slider: a round knob that sets the Windows master volume (volume_get / volume_set in audio.rs).
// While you drag, the knob leans with the pointer speed and springs upright when you slow down or let go.
import { invoke } from "@tauri-apps/api/core";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const track = $("#st-vol"), knob = $("#st-vol-knob"), pct = $("#st-vol-pct");
const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const KNOB = 14; // px, as the switch knob
let drag = false, lastX = 0, lastT = 0, speed = 0, sentAt = 0, busy = false, sendTimer = 0, relax = 0, wheelAt = 0, value = 0;

function paint(v: number) {
  value = v;
  track.style.setProperty("--v", v.toFixed(3));
  pct.textContent = String(Math.round(v * 100)); // digits only: the LED window has no % glyph
  knob.setAttribute("aria-valuenow", String(Math.round(v * 100)));
  knob.removeAttribute("aria-disabled"); // until the first paint the slider shows no value
}

/** Read the Windows volume (when Settings opens). */
export function sync() {
  if (drag) return;
  invoke<number>("volume_get").then((v) => { if (v >= 0 && !drag) paint(v); }, () => {});
}

function send(final = false) {
  clearTimeout(sendTimer);
  const wait = sentAt + 30 - performance.now();
  if (!final && wait > 0) { sendTimer = window.setTimeout(send, wait); return; } // ~30 ms between calls; the last value still goes
  if (busy) return; // one call at a time, so they cannot land out of order; the end of this one sends the newest value
  busy = true; sentAt = performance.now();
  const sent = value;
  invoke("volume_set", { level: sent }).catch(() => {}).finally(() => { busy = false; if (value !== sent) send(true); });
}

function lean(tilt: number, stretch: number) {
  knob.style.setProperty("--tilt", tilt.toFixed(1) + "deg");
  knob.style.setProperty("--sx", stretch.toFixed(3));
}

function setFrom(x: number) {
  const r = track.getBoundingClientRect();
  paint(Math.min(1, Math.max(0, (x - r.left - KNOB / 2) / (r.width - KNOB))));
  send();
}

function end() {
  if (!drag) return;
  drag = false;
  clearTimeout(relax);
  delete knob.dataset.drag;
  lean(0, 1);
  send(true);
}

export function init() {
  track.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    e.stopPropagation(); // not a tuck drag (gesture.ts would take the pointer capture)
    track.setPointerCapture(e.pointerId);
    drag = true; speed = 0; lastX = e.clientX; lastT = e.timeStamp;
    knob.dataset.drag = "1";
    knob.focus({ preventScroll: true });
    setFrom(e.clientX);
    e.preventDefault();
  });
  track.addEventListener("pointermove", (e) => {
    if (!drag) return;
    if (e.buttons === 0) return end(); // the release was lost
    setFrom(e.clientX);
    const v = (e.clientX - lastX) / Math.max(1, e.timeStamp - lastT); // px per ms
    lastX = e.clientX; lastT = e.timeStamp;
    speed = speed * 0.6 + v * 0.4;
    if (calm()) return;
    lean(Math.max(-18, Math.min(18, speed * 14)), 1 + Math.min(0.25, Math.abs(speed) * 0.2));
    clearTimeout(relax);
    relax = window.setTimeout(() => lean(0, 1), 90); // the pointer stopped: spring back
  });
  track.addEventListener("pointerup", end);
  track.addEventListener("pointercancel", end);
  track.addEventListener("lostpointercapture", end);
  track.addEventListener("keydown", (e) => {
    const d = e.key === "ArrowLeft" || e.key === "ArrowDown" ? -0.02 : e.key === "ArrowRight" || e.key === "ArrowUp" ? 0.02 : 0;
    if (!d && e.key !== "Home" && e.key !== "End") return;
    e.preventDefault();
    paint(e.key === "Home" ? 0 : e.key === "End" ? 1 : Math.min(1, Math.max(0, Math.round((value + d) * 100) / 100)));
    send();
  });
  // The wheel over the slider changes the volume here (the list does not scroll, and music.ts skips Settings).
  track.addEventListener("wheel", (e) => {
    e.preventDefault();
    const now = performance.now();
    if (!e.deltaY || now - wheelAt < 60) return;
    wheelAt = now;
    invoke<number>("volume_step", { delta: e.deltaY < 0 ? 0.04 : -0.04 }).then((v) => { if (v >= 0 && !drag) paint(v); }, () => {});
  }, { passive: false });
  sync();
}
