// Today: small pure helpers for the view (tested with bun): the time line, the title size, the counts.
import { t } from "./i18n";
import { countdown, minutesLeft } from "./alarm-util";
import { dayName, daysBetween, minutesOf, ymd } from "./task-parse";
import { isDue, type Task } from "./today-store";

/** "in 6 h 20 min" for a task of today, nothing when it is due now or has no time, the day name for a later day. */
export function leftText(x: Task, now: Date): string {
  if (!x.time || x.done) return "";
  if (x.date > ymd(now)) return dayName(x.date, now);
  if (isDue(x, now)) return "";
  const mins = minutesOf(x.time) - (now.getHours() * 60 + now.getMinutes());
  return mins > 0 ? countdown(minutesLeft(now.getTime() + mins * 60000 - now.getSeconds() * 1000 - now.getMilliseconds(), now.getTime())) : "";
}

/** The title size class by measured width: s1 one line beside the time, s2 up to two lines, else s3. measure(font, text) gives the width in px. */
export function titleSize(text: string, hasTime: boolean, solo: boolean, measure: (font: string, s: string) => number): "s1" | "s2" | "s3" {
  const f1 = solo ? "800 42px Fraunces, Georgia, serif" : "800 32px Fraunces, Georgia, serif", f2 = solo ? "800 28px Fraunces, Georgia, serif" : "800 24px Fraunces, Georgia, serif";
  const w1 = hasTime ? (solo ? 256 : 284) : 404;
  if (measure(f1, text) <= w1) return "s1";
  return measure(f2, text) <= w1 * 2 - 48 ? "s2" : "s3";
}

/** The mm:ss of the countdown. */
export const fmtCd = (s: number) => String(Math.floor(Math.max(0, s) / 60)).padStart(2, "0") + ":" + String(Math.max(0, s) % 60).padStart(2, "0");

/** Menu tile line: "3 left", "all done" or "nothing yet". */
export function tileText(open: number, done: number): string {
  return open > 0 ? t("today.left", { n: open }) : done > 0 ? t("today.sub_done") : t("today.sub_none");
}

/** Whole days since a date (for a "from yesterday" mark; never a negative word). */
export const daysAgo = (date: string, now: Date) => Math.max(0, daysBetween(date, ymd(now)));
