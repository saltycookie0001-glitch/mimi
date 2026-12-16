// Seasons and birthday looks: pure date rules (tested with bun).
import { locale } from "./i18n";
// ponytail: northern-hemisphere seasons only. Upgrade: a hemisphere switch in Settings.
export type Season = "winter" | "spring" | "summer" | "autumn";
export type Look = { season: Season; birthday: boolean; newYear: boolean };

const DAYS = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]; // February counts 29: a 29 February birthday is allowed
export const daysIn = (month: number) => DAYS[month - 1] ?? 31;
/** Short month name (1 to 12) in the language in use. */
export const monthName = (month: number) => new Intl.DateTimeFormat(locale(), { month: "short" }).format(new Date(2000, month - 1, 1));
const leap = (y: number) => (y % 4 === 0 && y % 100 !== 0) || y % 400 === 0;
const pad = (n: number) => String(n).padStart(2, "0");

/** "MM-DD" with a real month and day (29 February is allowed), else "". */
export function cleanBirthday(s: string): string {
  const m = /^(\d\d)-(\d\d)$/.exec(s);
  if (!m) return "";
  const mo = Number(m[1]), d = Number(m[2]);
  return mo >= 1 && mo <= 12 && d >= 1 && d <= daysIn(mo) ? s : "";
}
export const birthdayOf = (month: number, day: number) => (month ? pad(month) + "-" + pad(Math.min(Math.max(day, 1), daysIn(month))) : "");

export function look(date: Date, birthday: string): Look {
  const mo = date.getMonth() + 1, d = date.getDate();
  const season: Season = mo === 12 || mo <= 2 ? "winter" : mo <= 5 ? "spring" : mo <= 8 ? "summer" : "autumn";
  const b = cleanBirthday(birthday);
  // 29 February in a year without it is celebrated on 28 February.
  const bd = b === "02-29" && !leap(date.getFullYear()) ? "02-28" : b;
  return { season, birthday: bd !== "" && bd === pad(mo) + "-" + pad(d), newYear: mo === 1 && d === 1 };
}

/** The decoration that sits on top: the party hat on a birthday, else the season's (summer wears shades instead). */
export function topDeco(l: Look): "party" | "winter" | "spring" | "autumn" | "" {
  return l.birthday ? "party" : l.season === "summer" ? "" : l.season;
}
