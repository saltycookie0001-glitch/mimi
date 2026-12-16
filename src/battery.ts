// Battery chip look and low-battery rule (pure; tested in tests/).
export type Tone = "hi" | "mid" | "low";

/** Fill fraction: 76-100 full, 51-75 three quarters, 26-50 half, 21-25 a quarter, 0-20 a sliver (2.6 px of 13). */
export function batteryLevel(percent: number): { frac: number; tone: Tone } {
  const p = Math.min(100, Math.max(0, Math.round(Number(percent) || 0)));
  const frac = p > 75 ? 1 : p > 50 ? 0.75 : p > 25 ? 0.5 : p > 20 ? 0.25 : 0.2;
  const tone: Tone = p > 50 ? "hi" : p > 20 ? "mid" : "low";
  return { frac, tone };
}

/**
 * Low-battery warning, once per discharge cycle: warn when the level is 20 or lower and the warning
 * is armed; arm again only after the level is above 30. `armed` is the stored state of one device.
 */
export function lowWarning(armed: boolean, percent: number): { warn: boolean; armed: boolean } {
  if (percent > 30) return { warn: false, armed: true };
  if (percent <= 20 && armed) return { warn: true, armed: false };
  return { warn: false, armed };
}
