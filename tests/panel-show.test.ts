import { expect, test } from "bun:test";
import { createShow, FALLBACK_MS, FADE_AFTER_MS, type Sched } from "../src/panel-show";

/** A fake clock: timers run when time moves; rAF fires only when asked (or never). */
function fake(frames: boolean) {
  let now = 0, id = 0;
  const timers = new Map<number, { at: number; f: () => void }>(), rafs = new Map<number, () => void>();
  const s: Sched = {
    raf: (f) => { rafs.set(++id, f); return id; }, caf: (n) => void rafs.delete(n),
    set: (f, ms) => { timers.set(++id, { at: now + ms, f }); return id; }, clr: (n) => void timers.delete(n),
  };
  const advance = (ms: number) => {
    const end = now + ms;
    for (;;) {
      if (frames && rafs.size) { const [k, f] = [...rafs][0]; rafs.delete(k); f(); continue; }
      const next = [...timers].filter(([, t]) => t.at <= end).sort((a, b) => a[1].at - b[1].at)[0];
      if (!next) break;
      timers.delete(next[0]); now = Math.max(now, next[1].at); next[1].f();
    }
    now = end;
  };
  return { s, advance };
}
const el = () => { const c = new Set<string>(); return { classList: { add: (x: string) => void c.add(x) }, has: (x: string) => c.has(x) }; };

test("the ring panel shows at once, with no frame and no timer", () => {
  const { s } = fake(false), p = createShow(s), r = el();
  p.show(r, true);
  expect(r.has("show")).toBe(true);
});

test("with no frames at all (occluded, locked, waking), another panel still shows after the fallback", () => {
  const { s, advance } = fake(false), p = createShow(s), h = el();
  p.show(h, false);
  advance(FALLBACK_MS - 1);
  expect(h.has("show")).toBe(false);
  advance(2);
  expect(h.has("show")).toBe(true);
});

test("with frames, the fade starts after the frame and 40 ms (before the fallback)", () => {
  const { s, advance } = fake(true), p = createShow(s), h = el();
  p.show(h, false);
  advance(FADE_AFTER_MS - 1);
  expect(h.has("show")).toBe(false);
  advance(2);
  expect(h.has("show")).toBe(true);
});

test("a fast A-B-A switch: cancel stops every pending show of the old panel", () => {
  const { s, advance } = fake(false), p = createShow(s), a = el(), b = el();
  p.show(a, false);
  advance(30);
  p.cancel();
  p.show(b, false);
  advance(500);
  expect(a.has("show")).toBe(false);
  expect(b.has("show")).toBe(true);
});
