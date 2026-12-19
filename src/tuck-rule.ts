// When a pointer drag tucks Mimi away (pure, so tests can check it).
export const TUCK_RISE = 24; // px the pointer must move up from the press point (a click allows < 10 px, jitter < 12 px)
export const TUCK_EDGE = 4; // clientY at or above this counts as the screen's top edge
export const TUCK_MIN_MS = 40; // a press shorter than this is a click or a glitch, never a drag

/** Tuck only on a deliberate upward drag that also reaches the top edge. The island sits at the top, so a press there is already near the edge: the edge alone is not enough. */
export function shouldTuck(pressY: number, y: number): boolean {
  return pressY - y >= TUCK_RISE && y <= TUCK_EDGE;
}

export type PressPoint = { id: number; y: number; t: number };
export type ReleasePoint = { id: number; y: number; t: number; primary: boolean };

/** The tuck is decided once, when the button is released: same pointer as the press, the primary one, held for a moment, and the release point passes `shouldTuck`. One stray move event cannot tuck. */
export function shouldTuckOnRelease(p: PressPoint | null, r: ReleasePoint): boolean {
  return !!p && r.primary && p.id === r.id && r.t - p.t >= TUCK_MIN_MS && shouldTuck(p.y, r.y);
}
