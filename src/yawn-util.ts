// Wake-up yawn rules (pure, tested with bun).
export const AWAY_S = 600; // 10 minutes without input
export const GAP_MS = 30 * 60_000; // at most one yawn per 30 minutes
export const YAWN_MS = 1800;
export const AFTER_MS = 700; // happy eyes after the yawn

/** Yawn when the owner was away 10+ minutes, Mimi is calm and small, and the last yawn was 30+ minutes ago. */
export const shouldYawn = (idleSecs: number, lastAt: number, now: number, calm: boolean) => calm && idleSecs >= AWAY_S && now - lastAt >= GAP_MS;

/** The mood class during and right after a yawn that began at `start`. */
export function yawnMood(start: number, now: number): string {
  const t = now - start;
  return t < 0 ? "" : t < YAWN_MS ? "m-yawn" : t < YAWN_MS + AFTER_MS ? "m-happy" : "";
}
