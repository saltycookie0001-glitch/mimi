// The alarm list (design D): a "Next alarm" card with a live countdown, then the "Later" rows.
// Each row is a button (opens the edit view) beside its own on/off switch; the calendar link row sits at the bottom.
import { invoke } from "@tauri-apps/api/core";
import { t, tp, locale } from "./i18n";
import { zone } from "./alarm-gcal";
import { clock, countdown, isOn, laterOf, minutesLeft, pickNext, whenText, type Alarm } from "./alarm-util";
import { mono } from "./mono";
import { led, splitClock } from "./led";

export type Cal = { connected: boolean; ok: boolean; events: number; error: string; ical: boolean; list?: unknown[] };
const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const hero = $("#al-hero"), later = $("#al-later"), laterCap = $("#al-later-cap"), empty = $("#al-empty"), armed = $("#al-armed");
const hOpen = $("#al-h-open"), hIn = $("#al-h-in"), hSub = $("#al-h-sub"), hTag = $("#al-h-tag"), hSw = $<HTMLInputElement>("#al-h-sw");
const more = $<HTMLButtonElement>("#al-more"), moreT = $("#al-more-t");
const msg = $("#al-msg"), calState = $("#al-cal-state"), calBtn = $("#al-cal-save");

const FOLD = 2, ROWS = 3; // the list shows FOLD rows; "More" shows ROWS, then it scrolls (the 380 px window leaves room for 3)
const TOP = 56, HERO = 72, ROW = 44, RGAP = 4, FOOT = 24, CAL = 28, GAP = 8, PAD = 16; // alarm-list.css. Most: 56 + 80 + 148 + 32 + 8 + 28 + 16 = 368 (3 rows, More row, calendar row) fits the 380 px window with the shadow
let all: Alarm[] = [], next: Alarm | undefined, cal: Cal = { connected: false, ok: false, events: 0, error: "", ical: false };
let onEdit: (a: Alarm | null) => void = () => {};
let onLayout: () => void = () => {};
let expanded = false;
const rowsShown = () => Math.min(expanded ? ROWS : FOLD, laterOf(all, next).length);

/** Panel height: top bar, hero card, rows, the empty line, the More row, the calendar row, bottom padding (the sizes are in alarm-list.css). */
export function height() {
  const rows = rowsShown();
  return TOP + (next ? HERO + GAP : 0) + (rows ? rows * ROW + (rows - 1) * RGAP + GAP : 0) + (all.length ? 0 : 28 + GAP) + (more.hidden && !msg.textContent ? 0 : FOOT + GAP) + GAP + CAL + PAD; // the More row is there only when it has a button or a message
}

/** The time of a row: "17:47", or "05:47" with a small PM. A LED window (hero) takes the digits only. */
function paintClock(el: HTMLElement, ms: number, window_?: boolean) {
  const [hm, ap] = splitClock(clock(ms));
  if (window_) { const w = el.querySelector<HTMLElement>(".lw") ?? el.appendChild(Object.assign(document.createElement("span"), { className: "lw" })); led(w, hm); } else el.textContent = hm;
  el.querySelector("small")?.remove();
  if (ap) { const s = document.createElement("small"); s.className = "ampm"; s.textContent = ap; el.append(s); }
}
export const nextAlarm = () => next;

export function say(text: string) { msg.textContent = text; onLayout(); window.setTimeout(() => { if (msg.textContent === text) { msg.textContent = ""; onLayout(); } }, 4000); }
/** "Weekdays", "Today, calendar". */
const meta = (a: Alarm) => [whenText(a), a.source === "calendar" ? t("alarm.calendar") : ""].filter(Boolean).join(", ");
const lc = (s: string) => s.toLocaleLowerCase(locale());
const toggle = (a: Alarm, on: boolean) => { void invoke("alarm_set_off", { id: a.id, off: !on, tz: zone() }); };

function row(a: Alarm) {
  const el = document.createElement("div");
  el.className = "al-row" + (isOn(a) ? "" : " off");
  const open = document.createElement("button");
  open.className = "al-open"; open.dataset.id = a.id; open.dataset.k = "open";
  const tm = document.createElement("b"), name = document.createElement("span"), small = document.createElement("small");
  tm.className = "al-t n"; paintClock(tm, a.at);
  name.className = "al-n"; name.textContent = a.label;
  small.className = "al-m"; mono(small, lc(meta(a)));
  const two = document.createElement("span"); // two lines: the name, and under it when it repeats
  two.className = "al-x"; two.append(name, small);
  open.append(tm, two);
  open.addEventListener("click", () => onEdit(a));
  const sw = document.createElement("input");
  sw.type = "checkbox"; sw.className = "sw al-dot"; sw.checked = isOn(a); sw.dataset.id = a.id; sw.dataset.k = "sw";
  sw.setAttribute("aria-label", t("alarm.toggle_aria"));
  sw.addEventListener("change", () => toggle(a, sw.checked));
  el.append(open, sw);
  return el;
}

/** The countdown line; render() and a once-a-minute timer call it. */
export function tick() {
  if (next) mono(hIn, countdown(minutesLeft(next.at)));
}

export function render(list: Alarm[]) {
  const keep = (document.activeElement as HTMLElement | null)?.dataset; // keep the keyboard focus on the same control
  all = list;
  next = pickNext(list);
  const rest = laterOf(list, next);
  hero.hidden = !next;
  if (next) {
    const a = next;
    paintClock(hOpen, a.at, true);
    hSub.textContent = a.label;
    mono(hTag, lc(meta(a)));
    hTag.hidden = !hTag.textContent;
    hSw.checked = true;
    hSw.onchange = () => toggle(a, hSw.checked);
    hOpen.onclick = () => onEdit(a);
    hOpen.setAttribute("aria-label", `${clock(a.at)} ${a.label}`); // the LED dots alone read as "1109"
    tick();
  }
  laterCap.textContent = t("alarm.empty");
  empty.hidden = all.length > 0;
  const on = all.filter(isOn).length;
  mono(armed, on ? t("alarm.armed", { n: on }) : "");
  if (rest.length <= FOLD) expanded = false;
  more.hidden = rest.length <= FOLD;
  more.setAttribute("aria-expanded", String(expanded));
  moreT.dataset.i18n = expanded ? "alarm.less" : "conv.more"; // a language change keeps the right word
  moreT.textContent = t(expanded ? "alarm.less" : "conv.more");
  later.replaceChildren(...rest.map(row));
  later.style.maxHeight = (rowsShown() ? rowsShown() * ROW + (rowsShown() - 1) * RGAP + 4 : 0) + "px"; // + 4: the padding for the key shadow
  later.style.overflowY = expanded ? "auto" : "hidden"; // folded: no wheel scroll to rows that cannot be used
  [...later.children].forEach((el, i) => { (el as HTMLElement).inert = !expanded && i >= FOLD; }); // folded rows leave the tab order
  later.classList.toggle("some", rest.length > 0);
  // Calendar Link is the main path (any provider): the row says "Calendar", the count of linked calendars, and opens the Calendar Link dialog. Google sync lives under Advanced in Settings.
  const n = cal.list?.length ?? 0;
  calState.textContent = !cal.connected ? t("alarm.cal_link") : !cal.ok ? t("alarm.cal_offline") : n ? t("alarm.cal_link") + ": " + tp("set.cal_n", n) : tp("alarm.cal_ok", cal.events);
  calBtn.textContent = n || cal.ical ? t("set.add") : t("cl.title");
  if (keep?.id) (later.querySelector(`[data-id="${keep.id}"][data-k="${keep.k}"]`) as HTMLElement | null)?.focus({ preventScroll: true });
}

export function setCal(c: Cal) { cal = c; render(all); }

export function init(edit: (a: Alarm | null) => void, layout: () => void) {
  onEdit = edit;
  onLayout = layout;
  more.addEventListener("click", () => { expanded = !expanded; render(all); onLayout(); });
  $("#al-new").addEventListener("click", () => onEdit(null));
  calBtn.addEventListener("click", () => window.dispatchEvent(new CustomEvent("mimi-open-calink", { detail: "alarms" }))); // gcal.ts shows the dialog
  // The countdown moves once a minute, on the minute.
  const loop = () => { tick(); window.setTimeout(loop, 60000 - (Date.now() % 60000) + 50); };
  loop();
}
