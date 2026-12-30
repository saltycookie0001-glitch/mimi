// The alarm edit view (design B): big HH:MM with steppers, name, day circles, Once / Daily / Weekdays,
// quick chips, a day stepper for a one-off alarm, and the quiet "Rings in 48 min" line.
// Steppers repeat while held; the wheel and the arrow keys also change the time (Shift = 5 minutes).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { failText, gcView, lastChoice, needsSync, rememberChoice, zone, type GcView } from "./alarm-gcal";
import type { Gs } from "./gcal-util";
import { dayLabel, parseAlarm } from "./alarm-parse";
import { locale, t, te } from "./i18n";
import {
  CIRCLE_ORDER, MAX_DAY, clock, dayChip, dayDiff, daysOfKind, kindOf, minutesLeft, p2, ringsIn, stepMins, targetAt, toggleDay, whenText, type Alarm,
} from "./alarm-util";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const view = $("#al-ev"), name = $<HTMLInputElement>("#ae-name"), note = $("#ae-note");
const lv = $("#al-lv"), hEl = $("#ae-h"), mEl = $("#ae-m"), daysEl = $("#ae-days"), dayBox = $("#ae-day");
const delBtn = $("#ae-del"), saveBtn = $("#ae-save");
const gcSw = $<HTMLInputElement>("#ae-gc"), gcHint = $("#ae-gc-h");

/** Edit view height: padding, time block, quick row, button row. */
export const HEIGHT = 292;
let cur: Alarm | null = null, open = false, touched = false;
let mins = 0, dayOff = 0, days: number[] = [];
let gs: Gs = "off"; // Google login state: the switch needs "on"
let baseDay = 0; // midnight of the day the form was opened: a form left open past midnight keeps its date
/** The time the form means (a one-off counts from the day it was opened). */
const target = () => (days.length ? targetAt(mins, dayOff, days) : targetAt(mins, dayOff, [], new Date(baseDay)));
let done: (text?: string) => void = () => {};
let onLayout = () => {};
const readOnly = () => cur?.source === "calendar";

export const active = () => open;

function paint() {
  hEl.textContent = p2(Math.floor(mins / 60));
  mEl.textContent = p2(mins % 60);
  hEl.setAttribute("aria-valuenow", String(Math.floor(mins / 60)));
  mEl.setAttribute("aria-valuenow", String(mins % 60));
  for (const b of daysEl.querySelectorAll<HTMLElement>("button")) b.classList.toggle("on", days.includes(Number(b.dataset.d)));
  const k = kindOf(days);
  for (const b of view.querySelectorAll<HTMLElement>("[data-rep]")) b.classList.toggle("on", b.dataset.rep === k);
  const once = !days.length;
  dayBox.style.visibility = once ? "visible" : "hidden";
  const date = new Date(targetAt(mins, dayOff, [], new Date(baseDay)));
  dayBox.querySelector("b")!.textContent = dayLabel(date, dayDiff(date));
  const at = target();
  const bad = at <= Date.now();
  note.textContent = readOnly() ? t("alarm.cal_readonly") : bad ? t("alarm.passed") : ringsIn(minutesLeft(at));
  note.classList.toggle("bad", bad && !readOnly());
  view.classList.toggle("ro", readOnly());
  delBtn.hidden = !cur;
  saveBtn.hidden = readOnly();
}

/** The "Add to Google Calendar" switch: its state comes from the alarm (or the last choice) and the login state. */
function paintGc(fresh = false) {
  const v = gcView(gs, cur, lastChoice());
  if (fresh || v.disabled) gcSw.checked = v.checked; // a login change while the form is open must not undo the owner's click
  gcSw.disabled = v.disabled;
  gcHint.textContent = v.hint ? t(v.hint) : "";
}
const gcNow = (): GcView => ({ ...gcView(gs, cur, lastChoice()), checked: gcSw.checked });

function setTime(delta: number) { mins = stepMins(mins, delta); touched = true; paint(); }
function setDay(delta: number) { dayOff = Math.max(0, Math.min(MAX_DAY, dayOff + delta)); touched = true; paint(); }

/** A stepper button: one step on press, then repeat while held (slower first, then faster). */
function hold(btn: HTMLElement, step: () => void) {
  let timer = 0, n = 0;
  const stop = () => clearTimeout(timer);
  const loop = () => { if (!open) return stop(); step(); n++; timer = window.setTimeout(loop, n > 12 ? 50 : 90); };
  btn.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    try { btn.setPointerCapture(e.pointerId); } catch { /* a synthetic event has no live pointer */ }
    n = 0; step();
    clearTimeout(timer);
    timer = window.setTimeout(loop, 400);
  });
  // The release can be lost (Alt-Tab, a closed view): never keep stepping.
  for (const ev of ["pointerup", "pointercancel", "lostpointercapture", "blur"]) btn.addEventListener(ev, stop);
  btn.addEventListener("pointermove", (e) => { if (timer && e.buttons === 0) stop(); });
  window.addEventListener("blur", stop);
  btn.addEventListener("click", (e) => { if (e.detail === 0) step(); }); // the keyboard (Enter, Space)
}

type Parked = { cur: Alarm | null; mins: number; dayOff: number; days: number[]; touched: boolean; baseDay: number; name: string; at: number };
let parked: Parked | null = null;
/** Ctrl+Alt+T closes the list over an open form: the form waits in memory (10 minutes, never on disk) and comes back when the alarm list opens again. */
export function park() { if (open) parked = { cur, mins, dayOff, days: [...days], touched, baseDay, name: name.value, at: Date.now() }; }
export function unpark(): boolean {
  const p = parked; parked = null;
  if (!p || Date.now() - p.at > 600000) return false;
  ({ cur, mins, dayOff, touched, baseDay } = p); days = p.days; open = true;
  name.value = p.name; lv.hidden = true; view.hidden = false;
  paint(); paintGc(true); onLayout();
  return true;
}
export function openEdit(a: Alarm | null) {
  parked = null;
  cur = a; open = true; touched = false;
  baseDay = new Date().setHours(0, 0, 0, 0);
  const base = new Date(a ? a.at : Math.ceil((Date.now() + 30 * 60000) / 300000) * 300000); // new: now + 30 min on a 5-minute mark
  mins = base.getHours() * 60 + base.getMinutes();
  days = a ? [...a.days] : [];
  dayOff = Math.max(0, Math.min(MAX_DAY, dayDiff(base)));
  if (!days.length && target() <= Date.now() && dayOff < MAX_DAY) dayOff++; // a one-off that has passed (switched off): next day
  name.value = a?.label ?? "";
  lv.hidden = true; view.hidden = false;
  paint();
  paintGc(true);
  void invoke<{ state: Gs }>("gcal_status").then((s) => { if (open) { gs = s.state; paintGc(true); } }, () => {});
  onLayout();
  if (!readOnly()) window.setTimeout(() => name.focus(), 250);
}
export function close() {
  if (!open) return;
  open = false; cur = null;
  view.hidden = true; lv.hidden = false;
  onLayout();
}
/** A Google failure that arrives while another form is open waits for that form to close (no resize under the owner's hands). */
let late = "";
const say = (text: string) => { if (open) late = text; else done(text); };
function finish(text?: string) { const p = late; late = ""; parked = null; close(); done(text || p || undefined); }

function save() {
  if (readOnly()) return;
  let label = name.value.trim(), at = target(), repeat = days;
  if (!cur && !touched) { // typed text with a time ("in 25 min Tea", "daily 9:30 Pills") wins while the time was not touched
    const typed = parseAlarm(name.value);
    if (typeof typed !== "string") { label = typed.label; at = typed.at; repeat = typed.days; }
  }
  if (at <= Date.now()) { note.textContent = t("alarm.passed_dot"); note.classList.add("bad"); return; }
  label ||= t("alarm.default_label");
  const call = cur ? invoke<Alarm>("alarm_update", { id: cur.id, label, at, days: repeat }) : invoke<Alarm>("alarm_add", { label, at, days: repeat });
  const v = gcNow(), on = v.checked, tz = zone();
  call.then((a) => {
    finish(`${clock(a.at)} · ${whenText(a)}`);
    if (!v.disabled) rememberChoice(on); // also "off": the next new alarm starts as this one ended
    if (v.disabled && (a.gcal || a.gcal_id)) say(failText(t(v.hint || "alarm.gcal_need"))); // linked, but no login: the event stays as it was
    if (!needsSync(v, on, a)) return;
    // The alarm is saved; Google runs on in the background and only a failure is shown.
    invoke("alarm_gsync", { id: a.id, on, tz }).catch((e) => say(failText(te(e))));
  }, (e) => { note.textContent = te(e); note.classList.add("bad"); });
}

export function init(layout: () => void, back: (text?: string) => void) {
  onLayout = layout; done = back;
  hold($("#ae-h-up"), () => setTime(60)); hold($("#ae-h-dn"), () => setTime(-60));
  let shift = false;
  const mstep = (d: number) => setTime(d * (shift ? 5 : 1));
  window.addEventListener("keydown", (e) => { shift = e.shiftKey; }); window.addEventListener("keyup", (e) => { shift = e.shiftKey; });
  hold($("#ae-m-up"), () => mstep(1)); hold($("#ae-m-dn"), () => mstep(-1));
  for (const [el, unit] of [[hEl, 60], [mEl, 1]] as const) {
    el.addEventListener("keydown", (e) => {
      if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
      e.preventDefault();
      setTime((e.key === "ArrowUp" ? 1 : -1) * unit * (unit === 1 && e.shiftKey ? 5 : 1));
    });
    let acc = 0;
    el.addEventListener("wheel", (e) => {
      e.preventDefault();
      e.stopPropagation();
      // One mouse notch is one event of about 100: one step. Touchpads send many small values: 50 add up to one step.
      let dir = 0;
      if (Math.abs(e.deltaY) >= 40) { dir = Math.sign(e.deltaY); acc = 0; } else { acc += e.deltaY; if (Math.abs(acc) >= 50) { dir = Math.sign(acc); acc = 0; } }
      if (dir) setTime(-dir * unit * (unit === 1 && e.shiftKey ? 5 : 1)); // wheel up = later, as the up arrow
    }, { passive: false });
  }
  for (const d of CIRCLE_ORDER) {
    const b = document.createElement("button");
    b.className = "dc"; b.dataset.d = String(d);
    daysEl.append(b);
    b.addEventListener("click", () => { days = toggleDay(days, d); touched = true; paint(); });
  }
  const label = () => { for (const b of daysEl.querySelectorAll<HTMLElement>("button")) { b.textContent = dayChip(Number(b.dataset.d)); b.setAttribute("aria-label", new Intl.DateTimeFormat(locale(), { weekday: "long" }).format(new Date(2024, 0, 7 + Number(b.dataset.d)))); } };
  label();
  window.addEventListener("mimi-lang", () => { label(); if (open) { paint(); paintGc(); } });
  void listen<{ state: Gs }>("gcal-status", ({ payload: p }) => { gs = p.state; if (open) paintGc(); });
  for (const b of view.querySelectorAll<HTMLElement>("[data-rep]")) b.addEventListener("click", () => { days = daysOfKind(b.dataset.rep as "once", days); touched = true; paint(); });
  for (const b of view.querySelectorAll<HTMLElement>("[data-min]")) {
    b.addEventListener("click", () => {
      const at = new Date(Date.now() + Number(b.dataset.min) * 60000);
      mins = at.getHours() * 60 + at.getMinutes(); dayOff = dayDiff(at, new Date(baseDay)); days = []; touched = true; paint();
    });
  }
  dayBox.querySelectorAll("button")[0].addEventListener("click", () => setDay(-1));
  dayBox.querySelectorAll("button")[1].addEventListener("click", () => setDay(1));
  delBtn.addEventListener("click", () => { if (cur) void invoke("alarm_delete", { id: cur.id }).then(() => finish()); });
  $("#ae-cancel").addEventListener("click", () => finish());
  $("#al-eback").addEventListener("click", () => finish()); // the back key is Cancel
  saveBtn.addEventListener("click", save);
  name.addEventListener("keydown", (e) => { if (e.key === "Enter") save(); });
  name.addEventListener("input", () => { if (!cur) note.classList.remove("bad"); });
  setInterval(() => { if (open) paint(); }, 30000); // keeps "Rings in …" true
}
