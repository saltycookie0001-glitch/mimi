// Is a pointer button down on Mimi? While it is, the hover logic must not switch the window to click-through:
// the release would go to the desktop, and the press (a click, a drag, a slider) would be lost.
export const MAX_HOLD_MS = 20000; // a release that never arrives must not block the hover for ever

let downAt = 0;

export function down(now = performance.now()) { downAt = now; }
export function up() { downAt = 0; }
/** A press is open and young enough to block the hover switch. */
export function held(now = performance.now()): boolean { return downAt > 0 && now - downAt < MAX_HOLD_MS; }
/** A press was started and not ended yet (also an old one): its end must still run the release steps. */
export const pending = (): boolean => downAt > 0;
