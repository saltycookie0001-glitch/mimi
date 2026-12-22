// Meetings list rules without the page (bun tests). Rust (meeting.rs) picks the rows and checks every link.
import { dayLabel } from "./alarm-parse";
import { lang, locale } from "./i18n";

/** What Rust sends: no link, only whether Join works. */
export type Row = { id: string; title: string; at: number; join: boolean };

export const ROW_H = 34;
export const MAX_ROWS = 4;
/** Header row, gaps and the panel's own padding. */
export const LIST_BASE = 74;

/** Panel height for n rows (an empty list needs the room of one row for its text). */
export const listHeight = (n: number) => LIST_BASE + Math.max(1, Math.min(n, MAX_ROWS)) * ROW_H;

/** Same clock style as the alarm list: English keeps the PC's 12 or 24 h style, Russian shows 24 h. */
export const clockText = (ms: number) => new Date(ms).toLocaleTimeString(lang() === "en" ? [] : locale(), { hour: "2-digit", minute: "2-digit" });

/** Whole calendar days from today to the day of `ms` (negative = earlier day). */
export const daysAhead = (ms: number, now = new Date()) =>
  Math.round((new Date(ms).setHours(0, 0, 0, 0) - new Date(now).setHours(0, 0, 0, 0)) / 864e5);

/** "Today", "Tomorrow", else "Tue 17". */
export const dayText = (ms: number, now = new Date()) => dayLabel(new Date(ms), daysAhead(ms, now));
