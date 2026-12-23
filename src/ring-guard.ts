// The Stop key and the keyboard: one Enter or Space typed in another window must not stop a ringing alarm.
// A key press counts only when (1) the ring is at least GUARD_MS old, (2) the Stop key has the focus, and (3) the keydown began after the focus
// (a held key repeats: e.repeat). A mouse or touch click (detail > 0) always counts. Pure rules; alarm-ring.ts has the DOM.
export const GUARD_MS = 800;

export function createGuard() {
  let since = 0, focusedAt = 0, downOk = false;
  return {
    /** The ring starts. hasFocus: the Stop key already has the focus (no focus event will come), so the focus time is now. */
    start(now: number, hasFocus = false) { since = now; focusedAt = hasFocus ? now : 0; downOk = false; },
    /** The Stop key got the focus. */
    focus(now: number) { focusedAt = now; downOk = false; },
    /** A keydown reached the Stop key: true when it may activate it. */
    keydown(now: number, repeat: boolean): boolean {
      downOk = !repeat && since > 0 && focusedAt > 0 && now >= focusedAt && now - since >= GUARD_MS;
      return downOk;
    },
    /** The click event: detail 0 is a key press (Enter, Space), which needs a good keydown. */
    click(detail: number): boolean {
      if (detail > 0) return true;
      const ok = downOk;
      downOk = false;
      return ok;
    },
  };
}
