// The alarm list (design D): a "Next alarm" card with a live countdown, then the "Later" rows.
// Each row is a button (opens the edit view) beside its own on/off switch; the calendar link row sits at the bottom.
import { invoke } from "@tauri-apps/api/core";
import { t, te, tp } from "./i18n";
import { zone } from "./alarm-gcal";
import { clock, countdown, isOn, laterOf, minutesLeft, pickNext, whenText, type Alarm } from "./alarm-util";

export type Cal = { connected: boolean; ok: boolean; events: number; error: string; ical: boolean };
const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const hero = $("#al-hero"), later = $("#al-later"), laterCap = $("#al-later-cap");
const hOpen = $("#al-h-open"), hIn = $("#al-h-in"), hSub = $("#al-h-sub"), hSw = $<HTMLInputElement>("#al-h-sw");
const msg = $("#al-msg"), calState = $("#al-cal-state"), calInput = $<HTMLInputElement>("#al-cal-input"), calBtn = $("#al-cal-save");

const ROWS = 4; // the Later list shows this many rows, then scrolls
let all: Alarm[] = [], next: Alarm | undefined, cal: Cal = { connected: false, ok: false, events: 0, error: "", ical: false };
let onEdit: (a: Alarm | null) => void = () => {};

/** Panel height: top padding, the cards, the calendar row, bottom padding. */
export function height() {
  const rows = Math.min(ROWS, laterOf(all, next).length);
  return 20 + (next ? 84 : 0) + 8 + 28 + (rows ? 8 + rows * 36 : 0) + 8 + 30 + 16;
}
export const nextAlarm = () => next;

export function say(text: string) { msg.textContent = text; window.setTimeout(() => { if (msg.textContent === text) msg.textContent = ""; }, 4000); }
/** "Weekdays", "Today, calendar". */
const meta = (a: Alarm) => [whenText(a), a.source === "calendar" ? t("alarm.calendar") : ""].filter(Boolean).join(", ");
const toggle = (a: Alarm, on: boolean) => { void invoke("alarm_set_off", { id: a.id, off: !on, tz: zone() }); };

function row(a: Alarm) {
  const el = document.createElement("div");
  el.className = "al-row" + (isOn(a) ? "" : " off");
  const open = document.createElement("button");
  open.className = "al-open"; open.dataset.id = a.id; open.dataset.k = "open";
  const tm = document.createElement("b"), name = document.createElement("span"), small = document.createElement("small");
  tm.className = "al-t"; tm.textContent = clock(a.at);
  name.className = "al-n"; name.textContent = a.label;
  small.textContent = " · " + meta(a);
  name.append(small);
  open.append(tm, name);
  open.addEventListener("click", () => onEdit(a));
  const sw = document.createElement("input");
  sw.type = "checkbox"; sw.className = "sw"; sw.checked = isOn(a); sw.dataset.id = a.id; sw.dataset.k = "sw";
  sw.setAttribute("aria-label", t("alarm.toggle_aria"));
  sw.addEventListener("change", () => toggle(a, sw.checked));
  el.append(open, sw);
  return el;
}

/** The countdown line; render() and a once-a-minute timer call it. */
export function tick() {
  if (next) hIn.textContent = countdown(minutesLeft(next.at));
}

export function render(list: Alarm[]) {
  const keep = (document.activeElement as HTMLElement | null)?.dataset; // keep the keyboard focus on the same control
  all = list;
  next = pickNext(list);
  const rest = laterOf(list, next);
  hero.hidden = !next;
  if (next) {
    const a = next;
    hOpen.textContent = clock(a.at);
    hSub.textContent = `${a.label} · ${meta(a)}`;
    hSw.checked = true;
    hSw.onchange = () => toggle(a, hSw.checked);
    hOpen.onclick = () => onEdit(a);
    tick();
  }
  laterCap.textContent = !all.length ? t("alarm.empty") : next ? t("alarm.later") : t("alarm.title");
  laterCap.hidden = !!next && !rest.length;
  later.replaceChildren(...rest.map(row));
  later.style.maxHeight = ROWS * 36 + "px";
  calState.textContent = !cal.connected ? t("alarm.cal_link") : cal.ok ? tp("alarm.cal_ok", cal.events) : t("alarm.cal_offline");
  calInput.style.display = cal.ical ? "none" : "";
  calBtn.textContent = cal.ical ? t("alarm.disconnect") : t("alarm.connect");
  if (keep?.id) (later.querySelector(`[data-id="${keep.id}"][data-k="${keep.k}"]`) as HTMLElement | null)?.focus({ preventScroll: true });
}

export function setCal(c: Cal) { cal = c; render(all); }

export function init(edit: (a: Alarm | null) => void) {
  onEdit = edit;
  $("#al-new").addEventListener("click", () => onEdit(null));
  calBtn.addEventListener("click", () => {
    const url = cal.ical ? "" : calInput.value;
    say(url ? t("alarm.connecting") : t("alarm.cal_off"));
    invoke("calendar_set", { url }).then(() => { calInput.value = ""; }, (e) => say(te(e)));
  });
  // The countdown moves once a minute, on the minute.
  const loop = () => { tick(); window.setTimeout(loop, 60000 - (Date.now() % 60000) + 50); };
  loop();
}
