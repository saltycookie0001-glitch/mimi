// Alarms: the panel (list and edit views, alarm-list.ts and alarm-edit.ts), the 10/2-minute warnings
// and the ring (alarm-ring.ts, sound in alarm-sound.ts).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t } from "./i18n";
import { soonAlarm } from "./strip-util";
import { SNOOZE_MIN, clock, minutesLeft, pickNext, whenText, type Alarm } from "./alarm-util";
import { led, splitClock } from "./led";
import * as marquee from "./marquee";
import * as homeCard from "./home-next";
import * as list from "./alarm-list";
import * as edit from "./alarm-edit";
import * as ringUi from "./alarm-ring";
import { beep, startSiren, stopSiren } from "./alarm-sound";
import * as join from "./join";

export type { Alarm } from "./alarm-util";
export type NoticeStage = "soon" | "near" | "go";
/** A chip button and/or a colour dot on the notice (used by Join, and later features). */
export type NoticeAction = { label: string; run: () => void };
/** actions: up to two chip buttons (Today: Done and "10 min later"); action stays for the one-key notices. */
export type NoticeExtra = { action?: NoticeAction; actions?: NoticeAction[]; swatch?: string; silent?: boolean };
type Notice = { text: string; stage: NoticeStage; until: number; actions: NoticeAction[] };

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const homeNext = $("#home-next"), nText = $("#n-text"), rTitle = $("#r-title"), rSub = $("#r-sub"), rTime = $("#r-time"), rAp = $("#r-ap");
const nAction = $<HTMLButtonElement>("#n-action"), nAction2 = $<HTMLButtonElement>("#n-action2"), nSw = $("#n-sw"), rJoin = $<HTMLButtonElement>("#r-join");

let alarms: Alarm[] = [];
let ringing: Alarm | null = null;
let notice: Notice | null = null;
let panel = false;
let onLayout = () => {};
let noticeTimer = 0;

export const view = (): "ring" | "notice" | null => (ringing ? "ring" : notice && Date.now() < notice.until ? "notice" : null);
export const noticeStage = () => notice?.stage;
export const panelOpen = () => panel;
/** The alarm in its "soon" or "near" stage (the live strip shows it). */
export const soon = () => soonAlarm(alarms);
/** The first alarm that is on and still ahead (the list is sorted by time). */
export const next = () => alarms.find((x) => !x.off && x.at > Date.now());
/** Keep the panel open while the owner types, even if the mouse moves away. */
export const typing = () => document.hasFocus() && !!document.activeElement?.closest("#alarms");
/** Closes the panel. main.ts calls it while it renders, so it then skips the re-render. */
export function closePanel(relayout = true) { if (panel) { panel = false; edit.close(); if (relayout) onLayout(); } }
/** Island height for the panel: the list grows with its rows (it scrolls past 4); the edit view is fixed. */
export const panelHeight = () => (edit.active() ? edit.HEIGHT : list.height());
export function init(layout: () => void) { onLayout = layout; }

// ---- states ----
/** The text sits in a span; when it is wider than its box it slides out and back once (marquee.ts) instead of clipping. */
let mqTimer = 0;
function setNoticeText(text: string) {
  const s = document.createElement("span");
  s.className = "mq";
  s.textContent = text;
  nText.replaceChildren(s);
  nText.classList.remove("marq", "go");
  scheduleMarquee();
}
function scheduleMarquee() {
  clearTimeout(mqTimer);
  mqTimer = window.setTimeout(() => {
    const s = nText.firstElementChild as HTMLElement | null;
    if (!s) return;
    nText.classList.remove("marq", "go"); // measure the plain width
    if (marquee.apply(nText, s)) marquee.replay(nText); // one slide out and back, then it rests
  }, 700); // after the island has grown to its notice size
}

/** Also used by status.ts for internet and headphone news. */
export function showNotice(text: string, stage: NoticeStage, ms = 8000, extra?: NoticeExtra) {
  const actions = (extra?.actions ?? (extra?.action ? [extra.action] : [])).slice(0, 2);
  notice = { text, stage, until: Date.now() + ms, actions };
  setNoticeText(text);
  for (const [i, b] of [nAction, nAction2].entries()) { b.hidden = !actions[i]; b.textContent = actions[i]?.label ?? ""; }
  nSw.hidden = !extra?.swatch;
  if (extra?.swatch) nSw.style.background = extra.swatch;
  clearTimeout(noticeTimer);
  noticeTimer = window.setTimeout(onLayout, ms + 50);
  onLayout();
}
function ring(a: Alarm) {
  if (ringing?.id === a.id) return;
  ringing = a;
  rJoin.hidden = !a.link;
  updateRing();
  startSiren();
  onLayout();
  ringUi.start();
  window.setTimeout(ringUi.focusStop, 300); // the Stop key has the focus; Enter or Space works after 0.8 s (ring-guard.ts)
}
function updateRing() {
  if (!ringing) return;
  const late = Math.floor((Date.now() - ringing.at) / 60000);
  const [hm, ap] = splitClock(clock(ringing.at));
  led(rTime, hm);
  rTime.setAttribute("aria-label", clock(ringing.at)); // with AM or PM
  rAp.textContent = ap;
  rTitle.textContent = ringing.label;
  rSub.textContent = [whenText(ringing), late >= 1 ? t("ring.late", { n: late }) : ""].filter(Boolean).join(" · ");
  $("#r-snooze span").textContent = ringing.link ? t("ring.snooze") : t("ring.snooze_5_min"); // short label: room for the Join key
}
window.addEventListener("mimi-lang", () => { renderAll(); updateRing(); });
setInterval(updateRing, 5000);

function setAlarms(next: Alarm[]) {
  alarms = [...next].sort((a, b) => a.at - b.at);
  const r = alarms.find((a) => a.stage === 3);
  if (r) ring(r);
  else if (ringing) { ringing = null; stopSiren(); onLayout(); }
  renderAll();
  onLayout();
}
function renderAll() {
  const next = pickNext(alarms);
  homeNext.textContent = next ? `${clock(next.at)} ${next.label}` : t("home.add_alarm");
  list.render(alarms);
  homeCard.paint(next);
}

/** Stops the ring: the Stop key was pressed (Enter and Space press it too). */
function stopRing() {
  if (!ringing) return;
  void invoke("alarm_done", { id: ringing.id });
  ringing = null; stopSiren();
  showNotice(t("alarm.go_go"), "go", 2500);
}

// ---- panel ----
export function openPanel() { panel = true; if (!edit.unpark()) edit.close(); onLayout(); }
/** Ctrl+Alt+T: an open alarm form is kept in memory before the panel closes. */
export const parkEdit = () => edit.park();
function back(text?: string) { if (text) list.say(text); renderAll(); onLayout(); }
$("#home-alarm").addEventListener("click", openPanel);
$("#c-alarm").addEventListener("click", openPanel);
$("#home-upnext").addEventListener("click", openPanel);
setInterval(() => homeCard.paint(pickNext(alarms)), 20000); // the LED countdown on the menu
$("#al-back").addEventListener("click", () => closePanel()); // the back key: the same as Esc on the list
// Esc works from anywhere while the panel is open (also with the focus on the body); not on the ring, and an open editor closes first.
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || e.defaultPrevented || !panel || ringing) return;
  e.preventDefault(); // gesture.ts must not close the island too (the panel is gone and the mode is home by then)
  (document.activeElement as HTMLElement | null)?.blur();
  $(edit.active() ? "#al-eback" : "#al-back").click(); // the same keys as a click: the editor cancels with finish(), the list goes Home
});
$("#notice").addEventListener("click", (e) => {
  const n = notice, i = ["n-action", "n-action2"].indexOf((e.target as Element).closest("#n-action, #n-action2")?.id ?? "");
  if (n && i >= 0 && n.actions[i]) {
    n.actions[i].run();
    if (notice !== n) return; // the action showed its own notice
  }
  notice = null;
  onLayout();
});
rJoin.addEventListener("click", () => {
  if (!ringing) return;
  const a = ringing;
  // Like stopping, but only when the browser really got the link: a failed Join keeps ringing.
  void join.go(a.id).then((ok) => {
    if (!ok || ringing?.id !== a.id) return;
    invoke("alarm_done", { id: a.id });
    ringing = null; stopSiren();
  });
});
$("#r-snooze").addEventListener("click", () => {
  if (!ringing) return;
  const a = ringing;
  invoke("alarm_snooze", { id: a.id, minutes: SNOOZE_MIN });
  ringing = null; stopSiren();
  showNotice(t("alarm.snoozed", { time: clock(Date.now() + SNOOZE_MIN * 60000) }), "soon", 2500);
});
window.addEventListener("blur", () => { if (!typing()) onLayout(); });
ringUi.init(stopRing);
list.init((a) => edit.openEdit(a), () => onLayout());
edit.init(() => onLayout(), back);

// ---- events from Rust ----
listen<{ stage: string; alarm: Alarm }>("alarm", ({ payload: { stage, alarm } }) => {
  if (stage === "soon") { showNotice(t("alarm.soon", { label: alarm.label, time: clock(alarm.at), n: minutesLeft(alarm.at) }), "soon"); beep(1, 880); }
  if (stage === "near") { showNotice(t("alarm.near", { label: alarm.label, n: minutesLeft(alarm.at) || 1 }), "near"); beep(2, 1100); }
  if (stage === "join") join.offer(alarm);
  if (stage === "ring") ring(alarm);
  // The PC slept through it: say so for 15 min (click to hide), so it is never silently lost.
  if (stage === "missed") { showNotice(t("alarm.missed", { label: alarm.label, time: clock(alarm.at) }), "near", 15 * 60000); beep(3, 700); }
});
listen<Alarm[]>("alarms", ({ payload }) => setAlarms(payload));
listen<list.Cal>("calendar", ({ payload }) => list.setCal(payload));
invoke<Alarm[]>("alarms_list").then(setAlarms);
invoke<list.Cal>("calendar_status").then(list.setCal);