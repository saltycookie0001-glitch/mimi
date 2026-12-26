// Weather moods and confetti: a tiny canvas under the island's content (rain, snow, a thunder flash, a birthday burst).
// It runs only while there is something to draw, the window is visible and Mimi is not tucked or ringing; otherwise no frames at all.
import * as prefs from "./prefs";
import * as weather from "./weather";
import { CONFETTI_MS, COLORS, count, flashDue, make, step, type FxKind, type Particle } from "./fx-util";

const mimi = document.querySelector("#mimi") as HTMLElement;
const cv = document.querySelector("#fx") as HTMLCanvasElement;
const ctx = cv.getContext("2d");
const reduced = matchMedia("(prefers-reduced-motion: reduce)");
const FRAME_MS = 33; // 30 fps
let ps: Particle[] = [], kind: FxKind = "", raf = 0, last = 0, confettiEnd = 0, lastFlash = performance.now(), flash = 0;

const wfx = () => prefs.getBool("wfx", true);
/** What falls now: a burst of confetti first, else the weather (when the owner keeps the effect on). */
function wanted(now: number): FxKind {
  if (reduced.matches || document.visibilityState !== "visible" || mimi.classList.contains("tucked") || mimi.classList.contains("ringing") || mimi.classList.contains("near") || !ctx) return "";
  if (now < confettiEnd) return "confetti";
  return wfx() ? weather.kind() : "";
}

/** Re-checks what to draw; main.ts render() and the events below call it. */
export function update() {
  const now = performance.now(), k = wanted(now);
  if (k !== kind) {
    kind = k; ps = []; flash = 0;
    if (!kind) ctx?.clearRect(0, 0, cv.width, cv.height); // frame() can end the loop itself: always wipe the last picture
  }
  if (kind && !raf) { last = 0; raf = requestAnimationFrame(frame); }
  else if (!kind && raf) { cancelAnimationFrame(raf); raf = 0; }
}

/** A short burst of confetti (birthday, New Year). Reduced motion: nothing. */
export function confetti(): boolean {
  confettiEnd = performance.now() + CONFETTI_MS;
  update();
  if (kind !== "confetti") { confettiEnd = 0; return false; } // hidden, tucked, ringing or reduced motion
  setTimeout(update, CONFETTI_MS + 100);
  return true;
}

// The island size comes from a ResizeObserver, not from clientWidth every frame (that read forces a layout). The canvas is resized only when the size really changed.
let W = mimi.clientWidth, H = mimi.clientHeight, lastDpr = 0;
if (typeof ResizeObserver !== "undefined") new ResizeObserver(() => { W = mimi.clientWidth; H = mimi.clientHeight; }).observe(mimi, { box: "border-box" }); // clientWidth (with the padding), not the content box: the canvas covers the padding box
function fit(): [number, number] {
  const dpr = devicePixelRatio || 1;
  if (cv.width !== Math.round(W * dpr) || cv.height !== Math.round(H * dpr) || dpr !== lastDpr) { lastDpr = dpr; cv.width = Math.round(W * dpr); cv.height = Math.round(H * dpr); }
  return [W, H];
}

function frame(t: number) {
  raf = 0;
  const k = wanted(performance.now());
  if (k !== kind) return update();
  raf = requestAnimationFrame(frame);
  if (!ctx || t - last < FRAME_MS) return;
  const dt = last ? (t - last) / 1000 : FRAME_MS / 1000;
  last = t;
  const [w, h] = fit(), dpr = devicePixelRatio || 1, want = count(kind, w, h);
  // Confetti keeps coming from above until the last 0.6 s; rain and snow start spread over the island.
  if (kind !== "confetti" || t < confettiEnd - 600) while (ps.length < want) ps.push(make(kind, w, h, kind === "confetti", Math.random));
  ps.length = Math.min(ps.length, want);
  ps = ps.map((p) => step(p, dt, kind, w, h, Math.random)).filter((p): p is Particle => !!p);
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);
  draw(ctx, t);
}

function draw(c: CanvasRenderingContext2D, t: number) {
  if (kind === "snow") {
    c.fillStyle = "rgba(255,255,255,.42)";
    for (const p of ps) { c.beginPath(); c.arc(p.x, p.y, p.r, 0, 6.3); c.fill(); }
  } else if (kind === "confetti") {
    for (const p of ps) { c.fillStyle = COLORS[p.c]; c.globalAlpha = 0.85; c.fillRect(p.x, p.y, p.r * 1.6, p.r * (0.5 + Math.abs(Math.sin(p.a)))); }
    c.globalAlpha = 1;
  } else {
    c.strokeStyle = "rgba(150,190,235,.45)";
    c.lineWidth = 1;
    c.beginPath();
    for (const p of ps) { c.moveTo(p.x, p.y); c.lineTo(p.x + p.vx * 0.03 * (p.r / 7), p.y - p.r); }
    c.stroke();
    if (kind === "thunder") {
      if (!flash && flashDue(t, lastFlash, Math.random())) { flash = t; lastFlash = t; }
      if (flash && t - flash < 120) { c.fillStyle = "rgba(255,255,255,.12)"; c.fillRect(0, 0, cv.clientWidth, cv.clientHeight); } else flash = 0;
    }
  }
}

export function init() {
  window.addEventListener("mimi-wx", update);
  window.addEventListener("mimi-pref", ((e: CustomEvent<{ key: string }>) => { if (e.detail.key === "wfx") update(); }) as EventListener);
  document.addEventListener("visibilitychange", update);
  reduced.addEventListener("change", update);
  update();
}
