import { t } from "./i18n";
// Live strips: which one-line strip the island shows (pure, tested with bun). Priority: update pill > alarm > timer > volume (short) > music.
export type StripKind = "update" | "alarm" | "timer" | "volume" | "music";
export type StripIn = { alarmSoon: boolean; timer: boolean; volumeUntil: number; musicPlaying: boolean; now: number; update?: boolean };
export const VOLUME_MS = 2000; // the volume strip stays this long after the last change

export function pickStrip(i: StripIn): StripKind | null {
  if (i.update) return "update"; // a running update (the pill) comes before the other strips; a ringing alarm and the notices are modes that come before every strip (layout.ts)
  if (i.alarmSoon) return "alarm";
  if (i.timer) return "timer";
  if (i.now < i.volumeUntil) return "volume";
  if (i.musicPlaying) return "music";
  return null;
}

type A = { stage: number; off?: boolean; at: number };
/** The alarm that is in its "soon" (10 min) or "near" (2 min, or snoozed) stage and not switched off: earliest first. A ringing one (stage 3) is the ring panel's job. */
export function soonAlarm<T extends A>(list: T[]): T | undefined {
  return list.filter((a) => !a.off && (a.stage === 1 || a.stage === 2)).sort((a, b) => a.at - b.at)[0];
}

const p2 = (n: number) => String(n).padStart(2, "0");
/** "12:40" from milliseconds (rounded up to a second), minutes may pass 59. */
export function fmtClock(ms: number): string {
  const s = Math.max(0, Math.ceil(ms / 1000));
  return p2(Math.floor(s / 60)) + ":" + p2(s % 60);
}
/** Time left of a song: "-01:56". Unknown length: "--:--". */
export const fmtRemain = (duration: number, pos: number) => (duration > 0 ? "-" + fmtClock(Math.max(0, duration - pos) * 1000) : "--:--");

/** Alarm countdown on the strip: "25m", "4m", "<1m" (minutes rounded up). */
export function fmtSoon(ms: number): string {
  return ms < 60_000 ? t("strip.lt_min") : t("focus.left_m", { n: Math.ceil(ms / 60_000) });
}
