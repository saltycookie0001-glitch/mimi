// Eye jobs: the two beads of the cream face plate show what is going on (music level, alarm gauge, focus time, volume, progress) and react a little.
// Only transform and opacity move: the bead size is the CSS `scale` property, the LED digit windows fade in (opacity), the meters run at 30 fps at most.
// Everything idles while Mimi is tucked or the page is hidden. Moods stay as they are; a job overrides them only while it is active.
import { S } from "./state";
import * as alarm from "./alarm";
import * as focus from "./focus";
import * as strip from "./strip";
import { progress } from "./focus-util";
import { gaugeFill, looksUp, meterPair, pickEyeJob, squints, volHeight, type EyeJob } from "./eyes-util";

const mimi = document.querySelector("#mimi") as HTMLElement, face = document.querySelector(".face") as HTMLElement, plate = document.querySelector(".face-wrap") as HTMLElement;
let job: EyeJob | null = null, prog: number | null = null, lastBeat = 0, lastRim = 0, prevL = 0, glancing = false, blinkT = 0;
const rest = () => S.tucked || document.hidden;
const set = (k: string, v: number, d = 3) => plate.style.setProperty(k, v.toFixed(d)); // on the plate: the LED windows (its pseudo-elements) read them too
/** The two LED digits of the plate (data-l, data-r): a number from 0 to 99, or null to clear. */
function digits(n: number | null, round: (x: number) => number = Math.ceil) {
  if (n === null) { delete plate.dataset.l; delete plate.dataset.r; return; }
  const s = String(Math.min(99, Math.max(0, round(n)))).padStart(2, "0");
  if (plate.dataset.l !== s[0]) plate.dataset.l = s[0];
  if (plate.dataset.r !== s[1]) plate.dataset.r = s[1];
}

/** Real progress (0 to 1) of a download or set-up, or null when there is none. */
export function setProgress(p: number | null) {
  prog = p === null || !Number.isFinite(p) ? null : Math.min(1, Math.max(0, p));
  update();
}

const alarmLeft = () => { const a = job === "gauge" && S.mode === "alarms" ? alarm.next() : alarm.soon() ?? alarm.next(); return a ? a.at - Date.now() : Infinity; };

/** Numbers that change slowly: once a second and at every render. */
function values() {
  if (job === "gauge") { const left = alarmLeft(), f = gaugeFill(left); set("--e1", f); set("--e2", f); digits(Number.isFinite(left) ? left / 60_000 : null); } // digits: minutes left
  else if (job === "timer") {
    const f = focus.info(), p = f?.end_at ? progress(f.end_at, f.len_min, Date.now()) : 0;
    set("--e1", p); set("--e2", p); digits(f?.end_at ? (f.end_at - Date.now()) / 60_000 : null, Math.floor); // digits: whole minutes left, like the LED clock
  }
  else if (job === "volume") {
    const v = Number(mimi.style.getPropertyValue("--vol")) || 0;
    set("--vh", volHeight(v));
    mimi.classList.toggle("squint", squints(v));
  } else if (job === "ring") set("--pp", (prog ?? 0) * 100, 1);
  mimi.classList.toggle("lookup", !S.tucked && looksUp(alarmLeft()));
}

/** Called by render() with the mode that is being shown. */
export function update(mode: string = S.mode) {
  const next = pickEyeJob({ mode, strip: mode === "mini" ? strip.kind() : null, musicPlaying: !!S.media?.playing, focusRunning: focus.running(), progress: prog });
  if (next !== job) {
    job = next;
    if (mode !== "mini") glancing = false; // the keys are gone: no pointerleave will come
    if (next) mimi.dataset.eye = next; else delete mimi.dataset.eye;
    if (next !== "volume") mimi.classList.remove("squint");
    if (next !== "gauge" && next !== "timer") digits(null);
    if (next !== "meter") mimi.style.removeProperty("--beat");
    if (next === null || next === "volume" || next === "ring") { plate.style.removeProperty("--e1"); plate.style.removeProperty("--e2"); }
    if (next === "meter") { set("--e1", 0.12); set("--e2", 0.12); }
  }
  values();
}

/** The sound level (0 to 1) from music.ts: the meters and the rim light. 30 fps at most. */
export function beat(lvl: number) {
  const now = performance.now();
  if (job !== "meter" || rest() || (lvl > 0 && now - lastBeat < 25)) return; // a frame comes every 30 ms or more: 25 keeps it near 30 fps, and a drop to 0 is never skipped
  lastBeat = now;
  const [l, r] = meterPair(0.12 + lvl * 0.88, prevL);
  prevL = l;
  set("--e1", l); set("--e2", r);
  if (Math.abs(lvl - lastRim) >= 0.05 || lvl === 0) { lastRim = lvl; mimi.style.setProperty("--beat", lvl.toFixed(2)); } // the rim only needs coarse steps: fewer style recalculations
}

/** A short blink (a new song). */
export function blink(ms = 180) {
  clearTimeout(blinkT);
  face.classList.add("blink");
  blinkT = window.setTimeout(() => face.classList.remove("blink"), ms);
}

/** True while the eyes look at a strip key: the cursor must not pull them away yet. */
export const glancingAtKey = () => glancing;

export function init() {
  for (const k of document.querySelectorAll<HTMLElement>("#mini-keys .sk")) {
    k.addEventListener("pointerenter", () => {
      const a = face.getBoundingClientRect(), b = k.getBoundingClientRect();
      const dx = Math.max(-6, Math.min(6, (b.left + b.width / 2 - (a.left + a.width / 2)) / 12)), dy = Math.max(-3, Math.min(3, (b.top + b.height / 2 - (a.top + a.height / 2)) / 8));
      glancing = true;
      face.style.transform = `translate(${dx.toFixed(1)}px,${dy.toFixed(1)}px)`;
    });
    k.addEventListener("pointerleave", () => { glancing = false; });
  }
  window.setInterval(() => { if (!rest() && (job === "gauge" || job === "timer" || mimi.classList.contains("lookup") || alarm.soon())) values(); }, 1000);
}
