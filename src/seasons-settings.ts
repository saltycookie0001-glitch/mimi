// Settings row "Birthday": a month stepper and a day stepper (no year). Stored as "MM-DD" on this PC only.
import * as prefs from "./prefs";
import { monthName, birthdayOf, cleanBirthday, daysIn } from "./seasons-util";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const mText = $("#st-bd-m"), dText = $("#st-bd-d"), clear = $("#st-bd-x");
let month = 0, day = 1; // month 0 = not set

function save() {
  prefs.setStr("birthday", birthdayOf(month, day));
  window.dispatchEvent(new CustomEvent("mimi-pref", { detail: { key: "birthday", on: month > 0 } }));
  paint();
}

function paint() {
  mText.textContent = month ? monthName(month) : "–";
  dText.textContent = month ? String(day) : "–";
  clear.hidden = !month;
  for (const b of document.querySelectorAll<HTMLButtonElement>("#st-bd-day button")) b.disabled = !month;
}

export function init() {
  const b = cleanBirthday(prefs.getStr("birthday"));
  if (b) { month = Number(b.slice(0, 2)); day = Number(b.slice(3)); }
  const step = (id: string, f: () => void) => $(id).addEventListener("click", f);
  step("#st-bd-mb", () => { month = (month + 12) % 13; if (month) day = Math.min(day, daysIn(month)); save(); }); // 0 ("–") sits between December and January
  step("#st-bd-mf", () => { month = (month + 1) % 13; if (month) day = Math.min(day, daysIn(month)); save(); });
  step("#st-bd-db", () => { if (month) { day = day <= 1 ? daysIn(month) : day - 1; save(); } });
  step("#st-bd-df", () => { if (month) { day = day >= daysIn(month) ? 1 : day + 1; save(); } });
  clear.addEventListener("click", () => { month = 0; save(); });
  window.addEventListener("mimi-lang", paint);
  paint();
}
