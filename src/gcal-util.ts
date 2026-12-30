// Meeting form rules without the page (bun tests). The limits repeat the checks in src-tauri/src/gcal/api.rs,
// which is the real gate: Rust validates again.
import type { Key } from "./i18n";

export type Gs = "off" | "on" | "expired";
export type Unit = "d" | "h" | "m";
export const LENGTHS = [15, 30, 45, 60, 90];
export const TITLE_MAX = 200;
export const MAX_DAY = 90;
export const FORM_H = 176;
export const SETUP_H = 236;
/** Extra height of the "Saved" block (a text line and a chip line replace the one footer line). */
export const DONE_EXTRA = 32;

export const stateKey = (s: Gs): Key => (s === "on" ? "set.connected" : s === "expired" ? "gc.log_in_again" : "set.not_connected");
export const buttonKey = (s: Gs): Key => (s === "on" ? "set.disconnect" : "alarm.connect");

export type When = { day: number; mins: number };

/** Now + 30 min, on a 5-minute mark (the alarm panel does the same). */
export function defaultWhen(now = new Date()): When {
  const t = Math.ceil((now.getHours() * 60 + now.getMinutes() + 30) / 5) * 5;
  return t >= 1440 ? { day: 1, mins: t - 1440 } : { day: 0, mins: t };
}

/** One step of a unit (day, hour, 5 minutes). Minutes roll into hours and hours into days; the day stays 0 to MAX_DAY. */
export function bump(w: When, unit: Unit, dir: number): When {
  if (unit === "d") return { day: Math.max(0, Math.min(MAX_DAY, w.day + dir)), mins: w.mins };
  let mins = w.mins + dir * (unit === "h" ? 60 : 5), day = w.day;
  while (mins < 0) { mins += 1440; day--; }
  while (mins >= 1440) { mins -= 1440; day++; }
  return day < 0 ? { day: 0, mins: 0 } : day > MAX_DAY ? { day: MAX_DAY, mins: 1439 } : { day, mins };
}

/** Local day + minutes of the day -> epoch milliseconds. */
export const startMs = (w: When, now = new Date()) => new Date(now.getFullYear(), now.getMonth(), now.getDate() + w.day, 0, w.mins).getTime();

export const tzName = (): string | undefined => {
  try { return Intl.DateTimeFormat().resolvedOptions().timeZone || undefined; } catch { return undefined; }
};

/** A new Google event id for one filled form (api.rs form_id). Sent again until a confirmed save: no second event. */
export const newEventId = () => "mimif" + Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, "0")).join("");

/** What gcal_create takes (camelCase, like serde in api.rs). The title is trimmed here and checked again in Rust. */
export function payload(title: string, w: When, minutes: number, meet: boolean, id: string, now = new Date()) {
  return { title: title.trim().slice(0, TITLE_MAX), startMs: startMs(w, now), minutes, meet, tz: tzName(), id };
}
