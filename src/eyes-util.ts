// Eye jobs (pure, tested with bun): what the two eyes show, and the numbers for it.
export type EyeJob = "meter" | "gauge" | "timer" | "volume" | "ring";
export type JobIn = { mode: string; strip: string | null; musicPlaying: boolean; focusRunning: boolean; progress: number | null };

const clamp = (n: number, lo = 0, hi = 1) => Math.min(hi, Math.max(lo, n));

/** Which job the eyes do now, or null (then the moods and the eye colour setting rule). A ringing alarm always wins: it keeps its own look. */
export function pickEyeJob(i: JobIn): EyeJob | null {
  if (i.mode === "ring" || i.mode === "tucked") return null;
  if (i.mode === "alarms") return "gauge";
  if (i.mode === "mini") return i.strip === "alarm" ? "gauge" : i.strip === "timer" ? "timer" : i.strip === "volume" ? "volume" : i.strip === "music" ? "meter" : null;
  if (i.progress !== null) return "ring"; // a download or a tool set-up with a real progress value
  if (i.mode === "card") return i.musicPlaying ? "meter" : null;
  if (i.focusRunning && (i.mode === "home" || i.mode === "idle" || i.mode === "sleep")) return "timer";
  return null;
}

export const GAUGE_MS = 10 * 60_000; // the "soon" stage starts 10 minutes before
/** The alarm gauge: 0 at the start of the soon stage, 1 when it rings. */
export const gaugeFill = (msLeft: number) => clamp(1 - msLeft / GAUGE_MS);
/** Timer eyes: full size at the start, 55 % at the end. */
export const timerScale = (progress: number) => 1 - 0.45 * clamp(progress);
/** Volume eyes: eye height shows the level (never fully flat). */
export const volHeight = (v: number) => 0.2 + 0.8 * clamp(v);
export const squints = (v: number) => v >= 0.9;
/** Look up at the time in the last 30 s before an alarm. */
export const looksUp = (msLeft: number) => msLeft > 0 && msLeft <= 30_000;
/** Two meters from one level: the right one lags a little so they do not move as a copy. */
export const meterPair = (lvl: number, prev: number): [number, number] => [clamp(lvl), clamp(0.55 * lvl + 0.45 * prev)];

export const FAMILY = { mint: "#7CE8C3", coral: "#FF8A65", amber: "#FFC861" } as const;
const HUES = { mint: 160, coral: 14, amber: 42 } as const;

/** Hue 0 to 360 and saturation 0 to 1 of "#rrggbb". */
export function hueSat(hex: string): { h: number; s: number } {
  const hs = /^hsl\(\s*([\d.]+)\s+([\d.]+)%/i.exec(hex); // the album colour from music.ts is "hsl(h s% l%)"
  if (hs) return { h: Number(hs[1]) % 360, s: Number(hs[2]) / 100 };
  const v = /^#?([0-9a-f]{6})$/i.exec(hex)?.[1];
  if (!v) return { h: 0, s: 0 };
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(v.slice(i, i + 2), 16) / 255);
  const mx = Math.max(r, g, b), mn = Math.min(r, g, b), d = mx - mn;
  if (d === 0) return { h: 0, s: 0 };
  const h = mx === r ? ((g - b) / d) % 6 : mx === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return { h: (h * 60 + 360) % 360, s: d / (1 - Math.abs(mx + mn - 1) || 1) };
}

/** The album colour snapped to the nearest of mint, coral and amber by hue. A grey cover gives coral (the music colour). */
export function snapAccent(hex: string | null): string {
  if (!hex) return FAMILY.coral;
  const { h, s } = hueSat(hex);
  if (s < 0.15) return FAMILY.coral;
  let best: keyof typeof HUES = "coral", bd = 999;
  for (const k of Object.keys(HUES) as (keyof typeof HUES)[]) {
    const d = Math.min(Math.abs(h - HUES[k]), 360 - Math.abs(h - HUES[k]));
    if (d < bd) { bd = d; best = k; }
  }
  return FAMILY[best];
}
