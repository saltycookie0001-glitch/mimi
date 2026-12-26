// Fades a panel in after a mode change. Pure (the clock is passed in), so bun tests it with a scheduler that never fires.
// The fade starts after the first style pass (rAF) plus 40 ms. A page that gets no frames (occluded, screen locked, waking from sleep) must still show the panel:
// a plain timer (about 100 ms) is the fallback, and the ring panel (a siren plays) is shown at once with no wait.
export type Sched = { raf: (f: () => void) => number; caf: (n: number) => void; set: (f: () => void, ms: number) => number; clr: (n: number) => void };
export const FADE_AFTER_MS = 40, FALLBACK_MS = 100;

export function createShow(s: Sched) {
  let r = 0, t = 0, f = 0;
  const cancel = () => { s.caf(r); s.clr(t); s.clr(f); r = t = f = 0; };
  return {
    cancel,
    /** el: the panel to show. now: show it at once (the ringing alarm). */
    show(el: { classList: { add(c: string): void } }, now: boolean) {
      if (now) return el.classList.add("show");
      const add = () => { cancel(); el.classList.add("show"); };
      r = s.raf(() => { t = s.set(add, FADE_AFTER_MS); });
      f = s.set(add, FALLBACK_MS);
    },
  };
}
