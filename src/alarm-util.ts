// Pure helpers of the alarm panel (no DOM, no Tauri): next-alarm pick, countdown text, repeat days, slide rule.
import { lang, locale, t } from "./i18n";
import { dayLabel, weekday } from "./alarm-parse";

export type Alarm = { id: string; label: string; at: number; days: number[]; source: string; stage: number; link?: string; off?: boolean; gcal?: boolean; gcal_id?: string };
export type Kind = "once" | "daily" | "weekdays" | "custom";

export const ALL_DAYS = [0, 1, 2, 3, 4, 5, 6];
export const WEEKDAYS = [1, 2, 3, 4, 5];
/** Day circles start on Monday; stored days count from Sunday = 0. */
export const CIRCLE_ORDER = [1, 2, 3, 4, 5, 6, 0];
export const MAX_DAY = 13; // a one-off alarm can be set two weeks ahead
export const SNOOZE_MIN = 5; // the ring's Snooze button

export const p2 = (n: number) => String(n).padStart(2, "0");
export const isOn = (a: Alarm) => !a.off;
/** English keeps the PC's own clock style (12 or 24 h); Russian and Azerbaijani always show 24 h. */
export const clock = (ms: number) => new Date(ms).toLocaleTimeString(lang() === "en" ? [] : locale(), { hour: "2-digit", minute: "2-digit" });

/** The alarm that rings next: on, not ringing yet, earliest. */
export const pickNext = (list: Alarm[]) => list.filter((a) => isOn(a) && a.stage < 3).sort((a, b) => a.at - b.at)[0];
/** The rest for the "Later" list: switched-on ones by time, then switched-off ones. */
export function laterOf(list: Alarm[], next?: Alarm) {
  const rest = list.filter((a) => a !== next);
  return [...rest.filter(isOn).sort((a, b) => a.at - b.at), ...rest.filter((a) => !isOn(a)).sort((a, b) => a.at - b.at)];
}

export const minutesLeft = (at: number, now = Date.now()) => Math.max(0, Math.ceil((at - now) / 60000));
/** "48 min", "2 h 5 min", "1 d 3 h" (zero parts left out). */
export function duration(mins: number) {
  const d = Math.floor(mins / 1440), h = Math.floor(mins / 60) % 24, m = mins % 60;
  const parts = d ? [t("alarm.u_d", { n: d }), h ? t("alarm.u_h", { n: h }) : ""] : mins >= 60 ? [t("alarm.u_h", { n: h }), m ? t("alarm.u_min", { n: m }) : ""] : [t("alarm.u_min", { n: m })];
  return parts.filter(Boolean).join(" ");
}
export const countdown = (mins: number) => (mins < 1 ? t("alarm.in_lt_min") : t("alarm.in", { t: duration(mins) }));
export const ringsIn = (mins: number) => (mins < 1 ? t("alarm.rings_lt_min") : t("alarm.rings_in", { t: duration(mins) }));

// ---- repeat days ----
export function kindOf(days: number[]): Kind {
  const s = new Set(days);
  if (!s.size) return "once";
  if (s.size === 7) return "daily";
  if (s.size === 5 && WEEKDAYS.every((d) => s.has(d))) return "weekdays";
  return "custom";
}
export const daysOfKind = (k: Kind, keep: number[] = []) => (k === "once" ? [] : k === "daily" ? [...ALL_DAYS] : k === "weekdays" ? [...WEEKDAYS] : [...keep]);
export const toggleDay = (days: number[], d: number) => (days.includes(d) ? days.filter((x) => x !== d) : [...days, d]).sort((a, b) => a - b);
/** Capital first letter: "Пн", "B.e" (Azerbaijani, see weekday()), and "M" for English circles (en keeps one letter). */
export const dayChip = (d: number) => {
  const w = weekday(d), c = w.charAt(0).toLocaleUpperCase(locale()) + w.slice(1);
  return lang() === "en" ? c.charAt(0) : c;
};
/** "Every day", "Weekdays", "Mon, Wed", or for a one-off alarm "Today" / "Tomorrow" / "Tue 17". */
export function whenText(a: { days: number[]; at: number }, now = new Date()) {
  const k = kindOf(a.days);
  if (k === "daily") return t("alarm.every_day");
  if (k === "weekdays") return t("alarm.weekdays");
  if (k === "custom") return CIRCLE_ORDER.filter((d) => a.days.includes(d)).map(weekday).join(", ");
  const d = new Date(a.at);
  return dayLabel(d, dayDiff(d, now));
}
/** Whole calendar days from `now` to `d` (local dates). */
export const dayDiff = (d: Date, now = new Date()) => Math.round((new Date(d).setHours(0, 0, 0, 0) - new Date(now).setHours(0, 0, 0, 0)) / 864e5);

// ---- time arithmetic ----
/** Minutes of the day (0..1439) moved by `delta`, wrapping around midnight. */
export const stepMins = (mins: number, delta: number) => (((mins + delta) % 1440) + 1440) % 1440;
/** The next time the form means: a repeat gives the next matching day after now; a one-off gives that clock time `dayOff` days ahead (may be in the past). */
export function targetAt(mins: number, dayOff: number, days: number[], now = new Date()): number {
  const d = new Date(now);
  d.setHours(Math.floor(mins / 60), mins % 60, 0, 0);
  if (!days.length) { d.setDate(d.getDate() + dayOff); return d.getTime(); }
  for (let i = 0; i < 8 && (!days.includes(d.getDay()) || d <= now); i++) d.setDate(d.getDate() + 1);
  return d.getTime();
}

/** The countdown on the menu card: hours and minutes under 100 hours, then whole days ("3d"). */
export const HOME_DAYS_AT = 100 * 60; // minutes
export function homeCountdown(min: number): { text: string; days: boolean } {
  const m = Math.max(0, Math.floor(min));
  if (m >= HOME_DAYS_AT) return { text: Math.floor(m / 1440) + "d", days: true };
  return { text: p2(Math.floor(m / 60)) + ":" + p2(m % 60), days: false };
}
