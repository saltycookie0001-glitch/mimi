// Alarm time drums (design A "Wheels", picked 2026-12-16): Day | Hour : Minute.
// Roll the mouse wheel over a drum (1 step a notch; Shift on Minute = 5 min), or click the faded
// value above or below. Minutes roll into hours, hours into days. Once / Daily / Weekdays.
import { dayLabel as dayName, type NewAlarm } from "./alarm-parse";
import { t } from "./i18n";

type Unit = "d" | "h" | "m";
type Rep = "Once" | "Daily" | "Weekdays";
const MAX_DAY = 13; // two weeks ahead
const REPEAT: Record<Rep, number[]> = { Once: [], Daily: [0, 1, 2, 3, 4, 5, 6], Weekdays: [1, 2, 3, 4, 5] };

let day = 0, mins = 0, rep: Rep = "Once";
const acc: Record<Unit, number> = { d: 0, h: 0, m: 0 };
const box = document.querySelector("#al-wheels") as HTMLElement;
const inText = document.querySelector("#al-in") as HTMLElement;
const drum = (u: Unit) => box.querySelector(`[data-unit="${u}"]`) as HTMLElement;

const p2 = (n: number) => String(n).padStart(2, "0");
function dayLabel(i: number) {
  if (i < 0 || i > MAX_DAY) return "";
  const d = new Date();
  d.setDate(d.getDate() + i);
  return dayName(d, i);
}

/** Rolls a drum's three values one row in the direction it moved (later values come up from below).
 *  A new step during a roll starts from where the values are now, so fast scrolling stays smooth. */
const ROW = 22;
function roll(u: Unit, dir: number) {
  for (const el of drum(u).children as unknown as HTMLElement[]) {
    const now = new DOMMatrixReadOnly(getComputedStyle(el).transform).m42; // the offset left from a running roll
    el.getAnimations().forEach((a) => a.cancel());
    el.animate([{ transform: `translateY(${now + dir * ROW}px)` }, { transform: "translateY(0)" }],
      { duration: 280, easing: "cubic-bezier(.22,1,.36,1)" }); // ease-out, no bounce
  }
}

function step(u: Unit, n: number) {
  const before = { d: day, h: Math.floor(mins / 60), m: mins % 60 };
  if (u === "d") day = Math.max(0, Math.min(MAX_DAY, day + n));
  else {
    let t = mins + n * (u === "h" ? 60 : 1), d = day;
    while (t < 0) { t += 1440; d--; }
    while (t >= 1440) { t -= 1440; d++; }
    if (d < 0) { d = 0; t = 0; }
    if (d > MAX_DAY) { d = MAX_DAY; t = 1439; }
    day = d; mins = t;
  }
  paint();
  // Animate every drum that changed: minutes rolling over also move the hour (and the day).
  const after = { d: day, h: Math.floor(mins / 60), m: mins % 60 };
  for (const k of ["d", "h", "m"] as Unit[]) if (after[k] !== before[k]) roll(k, Math.sign(n));
}

/** The next time the drums mean, as a Date (repeats: the next matching day). */
function target(): Date {
  const now = new Date(), d = new Date(now);
  d.setHours(0, 0, 0, 0);
  const days = REPEAT[rep];
  if (!days.length) { d.setDate(d.getDate() + day); d.setMinutes(mins); return d; }
  d.setMinutes(mins);
  for (let i = 0; i < 8 && (!days.includes(d.getDay()) || d <= now); i++) d.setDate(d.getDate() + 1);
  return d;
}

function paint() {
  const h = Math.floor(mins / 60), m = mins % 60;
  const set = (u: Unit, prev: string, cur: string, next: string) => {
    const [a, b, c] = drum(u).children as unknown as HTMLElement[];
    a.textContent = prev; b.textContent = cur; c.textContent = next;
  };
  set("d", dayLabel(day - 1), dayLabel(day), dayLabel(day + 1));
  set("h", p2((h + 23) % 24), p2(h), p2((h + 1) % 24));
  set("m", p2((m + 59) % 60), p2(m), p2((m + 1) % 60));
  drum("d").classList.toggle("off", rep !== "Once"); // a repeat ignores the day
  for (const b of box.querySelectorAll<HTMLElement>("[data-rep]")) b.classList.toggle("on", b.dataset.rep === rep);
  const left = Math.round((target().getTime() - Date.now()) / 60000);
  inText.textContent = left <= 0 ? t("alarm.passed")
    : t("alarm.in", { t: [left >= 1440 ? t("alarm.u_d", { n: Math.floor(left / 1440) }) : "", left >= 60 ? t("alarm.u_h", { n: Math.floor(left / 60) % 24 }) : "", t("alarm.u_min", { n: left % 60 })].filter(Boolean).join(" ") });
  inText.classList.toggle("bad", left <= 0);
}

/** Start from now + 30 min, on a 5-minute mark. Called when the panel opens. */
export function reset() {
  const n = new Date();
  let t = Math.ceil((n.getHours() * 60 + n.getMinutes() + 30) / 5) * 5;
  day = 0;
  if (t >= 1440) { t -= 1440; day = 1; }
  mins = t; rep = "Once";
  paint();
}

/** The alarm the drums describe, or a message why not. */
export function pick(label: string): NewAlarm | string {
  const at = target();
  if (at.getTime() <= Date.now()) return t("alarm.passed_dot");
  return { label: label.trim() || t("alarm.default_label"), at: at.getTime(), days: REPEAT[rep] };
}

for (const u of ["d", "h", "m"] as Unit[]) {
  const el = drum(u);
  el.addEventListener("wheel", (e) => {
    e.preventDefault();
    e.stopPropagation(); // not the volume wheel (music.ts)
    // One mouse notch = one event of about 100 (120 on some PCs) = exactly 1 step.
    // Touchpads send many small values: add them up to 50 for 1 step.
    let dir = 0;
    if (Math.abs(e.deltaY) >= 40) { dir = Math.sign(e.deltaY); acc[u] = 0; }
    else {
      acc[u] += e.deltaY;
      if (Math.abs(acc[u]) >= 50) { dir = Math.sign(acc[u]); acc[u] = 0; }
    }
    if (dir) step(u, dir * (u === "m" && e.shiftKey ? 5 : 1));
  }, { passive: false });
  const [up, , down] = el.children as unknown as HTMLElement[];
  up.addEventListener("click", () => step(u, -1));
  down.addEventListener("click", () => step(u, 1));
}
for (const b of box.querySelectorAll<HTMLElement>("[data-rep]")) b.addEventListener("click", () => { rep = b.dataset.rep as Rep; paint(); });
setInterval(paint, 30000); // keeps "in … min" true
window.addEventListener("mimi-lang", paint);
reset();
