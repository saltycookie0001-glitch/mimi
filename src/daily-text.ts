import { t } from "./i18n";
// Words of the daily hello and the listening recap (pure, tested with bun). The notice shows 46 characters.
export type Top = { title: string; artist: string; secs: number };
export const NOTICE_MAX = 46;

/** "1 h 12 min", "42 min", "<1 min". */
export function fmtDuration(secs: number): string {
  const m = Math.floor(secs / 60), h = Math.floor(m / 60);
  if (h > 0) return m % 60 ? t("dur.h_min", { h, m: m % 60 }) : t("dur.h", { h });
  return m > 0 ? t("dur.min", { m }) : t("dur.lt1");
}

/** Cut at `max` characters with an ellipsis (counts letters, not UTF-16 halves). */
export function clip(s: string, max: number): string {
  const a = [...s.replace(/\s+/g, " ").trim()];
  return a.length <= max ? a.join("") : a.slice(0, Math.max(0, max - 1)).join("").trimEnd() + "…";
}

/** The first word for the hour: morning to 11, afternoon 12-16, evening 17-21, late one 22-04. */
export function hello(hour: number): string {
  return t(hour >= 5 && hour < 12 ? "daily.morning" : hour >= 12 && hour < 17 ? "daily.afternoon" : hour >= 17 && hour < 22 ? "daily.evening" : "daily.late");
}

/** The daily hello. Yesterday's top song is added when there is one; only the title is cut to fit. */
export function greetingLine(hour: number, y: Top | null): string {
  const base = hello(hour);
  if (!y?.title) return base;
  const head = `${base} ♪ `; // a note, not "Yesterday:": the song gets the room
  return head + clip(y.title, Math.max(6, NOTICE_MAX - [...head].length));
}

/** The end-of-day recap: time and the top song. */
export function recapLine(total: number, top: Top | null): string {
  const head = t("daily.recap", { time: fmtDuration(total) });
  if (!top?.title) return head;
  const lead = t("daily.recap_top", { time: fmtDuration(total) });
  return lead + clip(top.title, Math.max(6, NOTICE_MAX - [...lead].length));
}

/** Small text of the Music tile when nothing plays. */
export const tileLine = (total: number) => (total >= 60 ? t("daily.tile", { time: fmtDuration(total) }) : "");
