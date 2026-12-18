// When a pointer drag tucks Mimi away (pure, so tests can check it).
export const TUCK_RISE = 24; // px the pointer must move up from the press point (a click allows < 10 px, jitter < 12 px)
export const TUCK_EDGE = 4; // clientY at or above this counts as the screen's top edge

/** Tuck only on a deliberate upward drag that also reaches the top edge. The island sits at the top, so a press there is already near the edge: the edge alone is not enough. */
export function shouldTuck(pressY: number, y: number): boolean {
  return pressY - y >= TUCK_RISE && y <= TUCK_EDGE;
}
