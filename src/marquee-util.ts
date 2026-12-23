// A title wider than its box slides once (two passes: out and back), then rests at the start. Pure rules; marquee.ts does the DOM.
export const PASSES = 2; // out and back; the animation ends where it began

/** How far and how long to slide, or null when the text fits (2 px of slack). */
export function plan(textW: number, boxW: number): { shift: number; dur: number } | null {
  const over = textW - boxW;
  if (!(over > 2)) return null;
  return { shift: over + 14, dur: Math.round((3 + over / 32) * 10) / 10 };
}
