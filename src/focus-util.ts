// Focus timer: pure helpers (tested with bun).
import { t, tp } from "./i18n";
export const LENGTHS = [15, 25, 45];
export type Focus = { end_at: number | null; len_min: number; stars_today: number; streak: number; best: number; crown: boolean; unseen: boolean };

/** "12m" while a minute or more is left (rounded up), else "42s". */
export function fmtLeft(ms: number): string {
  const s = Math.max(0, Math.ceil(ms / 1000));
  return s >= 60 ? t("focus.left_m", { n: Math.ceil(s / 60) }) : t("focus.left_s", { n: s });
}

/** Up to 5 stars, then "⭐ x6". */
export const starsText = (n: number) => (n <= 0 ? "" : n <= 5 ? "⭐".repeat(n) : "⭐ x" + n);

/** Share of the session that is over, 0 to 1. */
export function progress(end: number, lenMin: number, now: number): number {
  const total = lenMin * 60_000;
  return total > 0 ? Math.min(1, Math.max(0, 1 - (end - now) / total)) : 0;
}

/** A saved length is one of the three choices, else 25. */
export const lenOr = (v: string) => (LENGTHS.includes(Number(v)) ? Number(v) : 25);

export const streakText = (streak: number, best: number) =>
  streak <= 0 ? (best > 0 ? t("focus.nostreak_best", { n: best }) : t("focus.nostreak")) : tp("focus.streak", streak) + (best > streak ? t("focus.best_suffix", { n: best }) : "");
