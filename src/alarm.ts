// Alarms UI: the ⏰ panel (add, list, Google Calendar link), the 10/2-minute warnings,
// and the siren (police lights + a wailing sound made with Web Audio, no sound file).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { parseAlarm } from "./alarm-parse";
import * as wheels from "./alarm-wheels";

export type Alarm = { id: string; label: string; at: number; days: number[]; source: string; stage: number };
type Cal = { connected: boolean; ok: boolean; events: number; error: string };
type Notice = { text: string; stage: "soon" | "near" | "go"; until: number };

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const input = $<HTMLInputElement>("#al-input"), list = $("#al-list"), msg = $("#al-msg");
const calState = $("#al-cal-state"), calInput = $<HTMLInputElement>("#al-cal-input"), calBtn = $("#al-cal-save");
const homeNext = $("#home-next"), nText = $("#n-text"), rTitle = $("#r-title"), rSub = $("#r-sub");

let alarms: Alarm[] = [];
let ringing: Alarm | null = null;
let notice: Notice | null = null;
let panel = false;
let cal: Cal = { connected: false, ok: false, events: 0, error: "" };
let onLayout = () => {};
let noticeTimer = 0;

export const view = (): "ring" | "notice" | null => (ringing ? "ring" : notice && Date.now() < notice.until ? "notice" : null);
export const noticeStage = () => notice?.stage;
export const panelOpen = () => panel;
/** Keep the panel open while the owner types, even if the mouse moves away. */
export const typing = () => document.hasFocus() && !!document.activeElement?.closest("#alarms");
/** Closes the panel. main.ts calls it while it renders, so it then skips the re-render. */
export function closePanel(relayout = true) { if (panel) { panel = false; if (relayout) onLayout(); } }
/** Card height for the panel: fixed rows plus up to 5 list rows. */
// ponytail: the list shows 3 alarms so the drums fit the 380 px window. Upgrade: a taller window or a scrolling list.
export const panelHeight = () => 260 + Math.max(1, Math.min(LIST_ROWS, alarms.length)) * 34;
const LIST_ROWS = 3;
export function init(layout: () => void) { onLayout = layout; }

// ---- time labels ----
const clock = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
const NAMES = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
function when(a: Alarm) {
  if (a.days.length === 7) return "Every day";
  if (a.days.length === 5 && [1, 2, 3, 4, 5].every((d) => a.days.includes(d))) return "Weekdays";
  if (a.days.length) return a.days.map((d) => NAMES[d]).join(", ");
  const d = new Date(a.at), today = new Date();
  const days = Math.round((new Date(d).setHours(0, 0, 0, 0) - today.setHours(0, 0, 0, 0)) / 864e5);
  return days === 0 ? "Today" : days === 1 ? "Tomorrow" : NAMES[d.getDay()] + " " + d.getDate();
}
const minsLeft = (a: Alarm) => Math.max(0, Math.round((a.at - Date.now()) / 60000));

// ---- sounds (Web Audio, made in code) ----
let ctx: AudioContext | null = null;
let siren: (() => void) | null = null;
function audio() {
  ctx ??= new AudioContext();
  void ctx.resume();
  return ctx;
}
function beep(times: number, freq: number) {
  const c = audio();
  for (let i = 0; i < times; i++) {
    const o = c.createOscillator(), g = c.createGain(), t = c.currentTime + i * 0.22;
    o.type = "sine"; o.frequency.value = freq;
    g.gain.setValueAtTime(0, t); g.gain.linearRampToValueAtTime(0.25, t + 0.02); g.gain.exponentialRampToValueAtTime(0.001, t + 0.35);
    o.connect(g).connect(c.destination); o.start(t); o.stop(t + 0.4);
  }
}
/** A police-style wail: two slightly detuned tones that slide up and down. */
function startSiren() {
  if (siren) return;
  const c = audio(), t = c.currentTime;
  const out = c.createGain(), lp = c.createBiquadFilter(), lfo = c.createOscillator(), depth = c.createGain();
  lp.type = "lowpass"; lp.frequency.value = 2800;
  lfo.frequency.value = 0.55; depth.gain.value = 420;
  out.gain.setValueAtTime(0, t); out.gain.linearRampToValueAtTime(0.2, t + 0.4);
  const tones = (["sawtooth", "square"] as OscillatorType[]).map((type, i) => {
    const o = c.createOscillator();
    o.type = type; o.frequency.value = 960 + i * 4;
    depth.connect(o.frequency); o.connect(lp); o.start(t);
    return o;
  });
  lfo.connect(depth); lfo.start(t);
  lp.connect(out).connect(c.destination);
  siren = () => {
    const e = c.currentTime;
    out.gain.cancelScheduledValues(e); out.gain.setValueAtTime(out.gain.value, e); out.gain.linearRampToValueAtTime(0, e + 0.25);
    for (const o of [...tones, lfo]) o.stop(e + 0.3);
  };
}
function stopSiren() { siren?.(); siren = null; }

// ---- states ----
/** Also used by status.ts for internet and headphone news. */
export function showNotice(text: string, stage: Notice["stage"], ms = 8000) {
  notice = { text, stage, until: Date.now() + ms };
  nText.textContent = text;
  clearTimeout(noticeTimer);
  noticeTimer = window.setTimeout(onLayout, ms + 50);
  onLayout();
}
function ring(a: Alarm) {
  if (ringing?.id === a.id) return;
  ringing = a;
  rTitle.textContent = "🚨 " + a.label;
  updateRing();
  startSiren();
  onLayout();
}
function updateRing() {
  if (!ringing) return;
  const late = Math.floor((Date.now() - ringing.at) / 60000);
  rSub.textContent = `${clock(ringing.at)} · ${late >= 1 ? `late by ${late} min!` : "NOW — go go go!"}`;
}
setInterval(updateRing, 5000);

function setAlarms(next: Alarm[]) {
  alarms = [...next].sort((a, b) => a.at - b.at);
  const r = alarms.find((a) => a.stage === 3);
  if (r) ring(r);
  else if (ringing) { ringing = null; stopSiren(); onLayout(); }
  renderPanel();
  onLayout();
}

// ---- panel ----
function renderPanel() {
  const next = alarms.find((a) => a.stage < 3);
  homeNext.textContent = next ? `${clock(next.at)} ${next.label}` : "Add alarm";
  const rows = alarms.slice(0, LIST_ROWS).map((a) => {
    const el = document.createElement("div");
    el.className = "li";
    const t = document.createElement("b"), txt = document.createElement("span"), name = document.createElement("b"), sub = document.createElement("small");
    t.className = "al-time"; t.textContent = clock(a.at);
    txt.className = "grow";
    name.textContent = a.label;
    sub.textContent = (a.source === "calendar" ? "📅 " : "") + when(a);
    txt.append(name, sub);
    const del = document.createElement("button");
    del.className = "chip"; del.textContent = "×"; del.setAttribute("aria-label", "Delete alarm");
    del.addEventListener("click", () => invoke("alarm_delete", { id: a.id }));
    el.append(t, txt, del);
    return el;
  });
  if (!rows.length) rows.push(Object.assign(document.createElement("div"), { className: "empty", textContent: "No alarms yet. Roll the wheels, then Set" }));
  list.replaceChildren(...rows);
  list.style.setProperty("--rows", String(rows.length));
  calState.textContent = !cal.connected ? "📅 Google Calendar:" : cal.ok ? `📅 Calendar ✓ ${cal.events} meeting${cal.events === 1 ? "" : "s"} soon` : "📅 Calendar: offline, retrying";
  calInput.style.display = cal.connected ? "none" : "";
  calBtn.textContent = cal.connected ? "Disconnect" : "Connect";
}
function say(text: string) { msg.textContent = text; window.setTimeout(() => { if (msg.textContent === text) msg.textContent = ""; }, 4000); }

/** Typed text with a time ("in 25 min Tea", "daily 9:30 Pills") wins; else the drums' time with the text as its name. */
function add(text: string) {
  const typed = parseAlarm(text);
  const r = typeof typed === "string" ? wheels.pick(text) : typed;
  if (typeof r === "string") return say(r);
  invoke<Alarm>("alarm_add", r).then((a) => { input.value = ""; say(`⏰ ${clock(a.at)} ${when(a)}`); }, (e) => say(String(e)));
}

function openPanel() { panel = true; wheels.reset(); onLayout(); setTimeout(() => input.focus(), 250); }
$("#home-alarm").addEventListener("click", openPanel);
$("#c-alarm").addEventListener("click", openPanel);
$("#al-add").addEventListener("click", () => add(input.value));
input.addEventListener("keydown", (e) => { if (e.key === "Enter") add(input.value); if (e.key === "Escape") { input.blur(); closePanel(); } });
for (const b of document.querySelectorAll<HTMLButtonElement>("[data-min]")) {
  b.addEventListener("click", () => add(`in ${b.dataset.min} min ${input.value || "Timer"}`));
}
calBtn.addEventListener("click", () => {
  const url = cal.connected ? "" : calInput.value;
  say(url ? "Connecting…" : "Calendar disconnected");
  invoke("calendar_set", { url }).then(() => { calInput.value = ""; }, (e) => say(String(e)));
});
$("#notice").addEventListener("click", () => { notice = null; onLayout(); });
$("#r-go").addEventListener("click", () => {
  if (!ringing) return;
  const a = ringing;
  invoke("alarm_done", { id: a.id });
  ringing = null; stopSiren();
  showNotice("Go go go! 🏃 You've got this!", "go", 2500);
});
$("#r-snooze").addEventListener("click", () => {
  if (!ringing) return;
  const a = ringing;
  invoke("alarm_snooze", { id: a.id, minutes: 2 });
  ringing = null; stopSiren();
  showNotice(`😴 Snoozed — ringing again at ${clock(Date.now() + 120000)}`, "soon", 2500);
});
window.addEventListener("blur", () => { if (!typing()) onLayout(); });

// ---- events from Rust ----
listen<{ stage: string; alarm: Alarm }>("alarm", ({ payload: { stage, alarm } }) => {
  if (stage === "soon") { showNotice(`⏰ ${alarm.label} at ${clock(alarm.at)} — in ${minsLeft(alarm)} min`, "soon"); beep(1, 880); }
  if (stage === "near") { showNotice(`⚠️ ${alarm.label} in ${minsLeft(alarm) || 1} min! Save your work`, "near"); beep(2, 1100); }
  if (stage === "ring") ring(alarm);
  // The PC slept through it: say so for 15 min (click to hide), so it is never silently lost.
  if (stage === "missed") { showNotice(`😟 Missed: ${alarm.label} at ${clock(alarm.at)} (PC was asleep)`, "near", 15 * 60000); beep(3, 700); }
});
listen<Alarm[]>("alarms", ({ payload }) => setAlarms(payload));
listen<Cal>("calendar", ({ payload }) => { cal = payload; renderPanel(); });
invoke<Alarm[]>("alarms_list").then(setAlarms);
invoke<Cal>("calendar_status").then((c) => { cal = c; renderPanel(); });
