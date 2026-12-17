// Alarms UI: the ⏰ panel (add, list, Google Calendar link), the 10/2-minute warnings,
// and the siren (police lights + a wailing sound made with Web Audio, no sound file).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { dayLabel, parseAlarm, weekday } from "./alarm-parse";
import { lang, locale, t, te, tp } from "./i18n";
import * as wheels from "./alarm-wheels";
import * as join from "./join";

export type Alarm = { id: string; label: string; at: number; days: number[]; source: string; stage: number; link?: string };
type Cal = { connected: boolean; ok: boolean; events: number; error: string; ical: boolean };
export type NoticeStage = "soon" | "near" | "go";
/** A chip button and/or a colour dot on the notice (used by Join, and later features). */
export type NoticeExtra = { action?: { label: string; run: () => void }; swatch?: string };
type Notice = { text: string; stage: NoticeStage; until: number; action?: NoticeExtra["action"] };

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const input = $<HTMLInputElement>("#al-input"), list = $("#al-list"), msg = $("#al-msg");
const calState = $("#al-cal-state"), calInput = $<HTMLInputElement>("#al-cal-input"), calBtn = $("#al-cal-save");
const homeNext = $("#home-next"), nText = $("#n-text"), rTitle = $("#r-title"), rSub = $("#r-sub");
const nAction = $<HTMLButtonElement>("#n-action"), nSw = $("#n-sw"), rJoin = $<HTMLButtonElement>("#r-join");

let alarms: Alarm[] = [];
let ringing: Alarm | null = null;
let notice: Notice | null = null;
let panel = false;
let cal: Cal = { connected: false, ok: false, events: 0, error: "", ical: false };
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
// English keeps the PC's own clock style (12 or 24 h); Russian always shows 24 h.
const clock = (ms: number) => new Date(ms).toLocaleTimeString(lang() === "ru" ? locale() : [], { hour: "2-digit", minute: "2-digit" });
function when(a: Alarm) {
  if (a.days.length === 7) return t("alarm.every_day");
  if (a.days.length === 5 && [1, 2, 3, 4, 5].every((d) => a.days.includes(d))) return t("alarm.weekdays");
  if (a.days.length) return a.days.map(weekday).join(", ");
  const d = new Date(a.at), today = new Date();
  return dayLabel(d, Math.round((new Date(d).setHours(0, 0, 0, 0) - today.setHours(0, 0, 0, 0)) / 864e5));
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
/** The text sits in a span; when it is wider than its box it slides back and forth (a gentle marquee) instead of clipping. */
let mqTimer = 0;
function setNoticeText(text: string) {
  const s = document.createElement("span");
  s.className = "mq";
  s.textContent = text;
  nText.replaceChildren(s);
  nText.classList.remove("marq");
  scheduleMarquee();
}
function scheduleMarquee() {
  clearTimeout(mqTimer);
  mqTimer = window.setTimeout(() => {
    const s = nText.firstElementChild as HTMLElement | null;
    if (!s) return;
    nText.classList.remove("marq"); // measure the plain width
    const over = s.offsetWidth - nText.clientWidth;
    if (over > 2) {
      nText.style.setProperty("--shift", `-${over + 14}px`);
      nText.style.setProperty("--dur", `${(3 + over / 32).toFixed(1)}s`);
      nText.classList.add("marq");
    }
  }, 700); // after the island has grown to its notice size
}

/** Also used by status.ts for internet and headphone news. */
export function showNotice(text: string, stage: NoticeStage, ms = 8000, extra?: NoticeExtra) {
  notice = { text, stage, until: Date.now() + ms, action: extra?.action };
  setNoticeText(text);
  nAction.hidden = !extra?.action;
  nAction.textContent = extra?.action?.label ?? "";
  nSw.hidden = !extra?.swatch;
  if (extra?.swatch) nSw.style.background = extra.swatch;
  clearTimeout(noticeTimer);
  noticeTimer = window.setTimeout(onLayout, ms + 50);
  onLayout();
}
function ring(a: Alarm) {
  if (ringing?.id === a.id) return;
  ringing = a;
  rTitle.textContent = "🚨 " + a.label;
  rJoin.hidden = !a.link;
  updateRing();
  startSiren();
  onLayout();
}
function updateRing() {
  if (!ringing) return;
  const late = Math.floor((Date.now() - ringing.at) / 60000);
  rSub.textContent = `${clock(ringing.at)} · ${late >= 1 ? t("ring.late", { n: late }) : t("ring.now")}`;
  $("#r-snooze").textContent = ringing.link ? t("ring.snooze") : t("ring.snooze_2_min"); // short label: room for the Join chip
}
window.addEventListener("mimi-lang", () => { renderPanel(); updateRing(); });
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
  homeNext.textContent = next ? `${clock(next.at)} ${next.label}` : t("home.add_alarm");
  const rows = alarms.slice(0, LIST_ROWS).map((a) => {
    const el = document.createElement("div");
    el.className = "li";
    const tm = document.createElement("b"), txt = document.createElement("span"), name = document.createElement("b"), sub = document.createElement("small");
    tm.className = "al-time"; tm.textContent = clock(a.at);
    txt.className = "grow";
    name.textContent = a.label;
    sub.textContent = (a.source === "calendar" ? "📅 " : "") + when(a);
    txt.append(name, sub);
    const del = document.createElement("button");
    del.className = "chip"; del.textContent = "×"; del.setAttribute("aria-label", t("alarm.delete_aria"));
    del.addEventListener("click", () => invoke("alarm_delete", { id: a.id }));
    el.append(tm, txt, del);
    return el;
  });
  if (!rows.length) rows.push(Object.assign(document.createElement("div"), { className: "empty", textContent: t("alarm.empty") }));
  list.replaceChildren(...rows);
  list.style.setProperty("--rows", String(rows.length));
  calState.textContent = !cal.connected ? t("alarm.cal_link") : cal.ok ? tp("alarm.cal_ok", cal.events) : t("alarm.cal_offline");
  calInput.style.display = cal.ical ? "none" : "";
  calBtn.textContent = cal.ical ? t("alarm.disconnect") : t("alarm.connect");
}
function say(text: string) { msg.textContent = text; window.setTimeout(() => { if (msg.textContent === text) msg.textContent = ""; }, 4000); }

/** Typed text with a time ("in 25 min Tea", "daily 9:30 Pills") wins; else the drums' time with the text as its name. */
function add(text: string) {
  const typed = parseAlarm(text);
  const r = typeof typed === "string" ? wheels.pick(text) : typed;
  if (typeof r === "string") return say(r);
  invoke<Alarm>("alarm_add", r).then((a) => { input.value = ""; say(`⏰ ${clock(a.at)} ${when(a)}`); }, (e) => say(te(e)));
}

function openPanel() { panel = true; wheels.reset(); onLayout(); setTimeout(() => input.focus(), 250); }
$("#home-alarm").addEventListener("click", openPanel);
$("#c-alarm").addEventListener("click", openPanel);
$("#al-add").addEventListener("click", () => add(input.value));
input.addEventListener("keydown", (e) => { if (e.key === "Enter") add(input.value); if (e.key === "Escape") { input.blur(); closePanel(); } });
for (const b of document.querySelectorAll<HTMLButtonElement>("[data-min]")) {
  b.addEventListener("click", () => add(`in ${b.dataset.min} min ${input.value || t("alarm.timer")}`));
}
calBtn.addEventListener("click", () => {
  const url = cal.ical ? "" : calInput.value;
  say(url ? t("alarm.connecting") : t("alarm.cal_off"));
  invoke("calendar_set", { url }).then(() => { calInput.value = ""; }, (e) => say(te(e)));
});
$("#notice").addEventListener("click", (e) => {
  const n = notice;
  if (n?.action && (e.target as Element).closest("#n-action")) {
    n.action.run();
    if (notice !== n) return; // the action showed its own notice
  }
  notice = null;
  onLayout();
});
$("#r-go").addEventListener("click", () => {
  if (!ringing) return;
  const a = ringing;
  invoke("alarm_done", { id: a.id });
  ringing = null; stopSiren();
  showNotice(t("alarm.go_go"), "go", 2500);
});
rJoin.addEventListener("click", () => {
  if (!ringing) return;
  const a = ringing;
  // Like "I'm going!", but only when the browser really got the link: a failed Join keeps ringing.
  void join.go(a.id).then((ok) => {
    if (!ok || ringing?.id !== a.id) return;
    invoke("alarm_done", { id: a.id });
    ringing = null; stopSiren();
  });
});
$("#r-snooze").addEventListener("click", () => {
  if (!ringing) return;
  const a = ringing;
  invoke("alarm_snooze", { id: a.id, minutes: 2 });
  ringing = null; stopSiren();
  showNotice(t("alarm.snoozed", { time: clock(Date.now() + 120000) }), "soon", 2500);
});
window.addEventListener("blur", () => { if (!typing()) onLayout(); });

// ---- events from Rust ----
listen<{ stage: string; alarm: Alarm }>("alarm", ({ payload: { stage, alarm } }) => {
  if (stage === "soon") { showNotice(t("alarm.soon", { label: alarm.label, time: clock(alarm.at), n: minsLeft(alarm) }), "soon"); beep(1, 880); }
  if (stage === "near") { showNotice(t("alarm.near", { label: alarm.label, n: minsLeft(alarm) || 1 }), "near"); beep(2, 1100); }
  if (stage === "join") join.offer(alarm);
  if (stage === "ring") ring(alarm);
  // The PC slept through it: say so for 15 min (click to hide), so it is never silently lost.
  if (stage === "missed") { showNotice(t("alarm.missed", { label: alarm.label, time: clock(alarm.at) }), "near", 15 * 60000); beep(3, 700); }
});
listen<Alarm[]>("alarms", ({ payload }) => setAlarms(payload));
listen<Cal>("calendar", ({ payload }) => { cal = payload; renderPanel(); });
invoke<Alarm[]>("alarms_list").then(setAlarms);
invoke<Cal>("calendar_status").then((c) => { cal = c; renderPanel(); });
