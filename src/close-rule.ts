// When a quick click on an empty part must NOT close Mimi (gesture.ts). Pure (no DOM), so bun tests it.
// A button press can change the panel (it shrinks, the view switches). The second click of a double click then lands on empty space and would close Mimi.
// So the click is held back only for a short time after a button press that changed the panel, or on the same spot as that press. A normal quick close after Play/Pause or Stop works at once.
export const BTN_SETTLE_MS = 700;
export const SAME_SPOT_PX = 24;
export type BtnPress = { t: number; x: number; y: number; mode: string; w: string; h: string };
export type Panel = { mode: string; w: string; h: string };

export function holdClose(btn: BtnPress | null, click: { t: number; x: number; y: number }, now: Panel): boolean {
  if (!btn || click.t - btn.t > BTN_SETTLE_MS || click.t < btn.t) return false;
  const changed = btn.mode !== now.mode || btn.w !== now.w || btn.h !== now.h;
  const sameSpot = Math.hypot(click.x - btn.x, click.y - btn.y) < SAME_SPOT_PX;
  return changed || sameSpot;
}
