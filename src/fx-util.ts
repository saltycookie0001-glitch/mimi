// Weather and confetti particles: pure helpers (DOM-free, tested with bun).
export type FxKind = "rain" | "snow" | "thunder" | "confetti" | "";
export type Particle = { x: number; y: number; vx: number; vy: number; r: number; c: number; a: number };

export const CONFETTI_MS = 2500;
export const COLORS = ["#FF7AA8", "#FFC861", "#7CE8C3", "#8FB8FF", "#F4F1F8"];

/** How many particles fit the island: fewer on the small island, never more than 28 (rain), 24 (snow), 60 (confetti). */
export function count(kind: FxKind, w: number, h: number): number {
  if (kind === "") return 0;
  if (kind === "confetti") return 60;
  return Math.max(6, Math.min(kind === "snow" ? 24 : 28, Math.round((w * h) / 600)));
}

/** A new particle; `top` starts it above the island (a respawn), else anywhere inside. rnd is Math.random (a test passes its own). */
export function make(kind: FxKind, w: number, h: number, top: boolean, rnd: () => number): Particle {
  const x = rnd() * w, y = top ? -rnd() * 12 : rnd() * h;
  if (kind === "snow") return { x, y, vx: (rnd() - 0.5) * 10, vy: 16 + rnd() * 18, r: 0.8 + rnd() * 1.2, c: 0, a: rnd() * 6.28 };
  if (kind === "confetti") return { x, y: top ? -rnd() * h : y, vx: (rnd() - 0.5) * 50, vy: 50 + rnd() * 90, r: 1.6 + rnd() * 1.6, c: Math.floor(rnd() * COLORS.length), a: rnd() * 6.28 };
  return { x, y, vx: -45 - rnd() * 20, vy: 190 + rnd() * 120, r: 5 + rnd() * 4, c: 0, a: 0 }; // rain and thunder: r = streak length
}

/** Moves a particle `dt` seconds. Rain and snow wrap (re-enter from the top, the sides wrap); confetti is gone (null) at the bottom. */
export function step(p: Particle, dt: number, kind: FxKind, w: number, h: number, rnd: () => number): Particle | null {
  const d = Math.min(dt, 0.1);
  let { x, y, a } = p;
  a += d * 3;
  x += (p.vx + (kind === "snow" ? Math.sin(a) * 8 : 0)) * d;
  y += p.vy * d;
  if (y > h + 8) return kind === "confetti" ? null : { ...make(kind, w, h, true, rnd), x: rnd() * w };
  if (x < -8) x += w + 16;
  else if (x > w + 8) x -= w + 16;
  return { ...p, x, y, a };
}

/** Thunder: a faint flash at most once per 20 s (and so never more than 3 a minute). */
export function flashDue(now: number, last: number, roll: number): boolean {
  return now - last >= 20000 && roll < 0.01;
}
