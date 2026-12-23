import { expect, test } from "bun:test";
import { GUARD_MS, createGuard } from "../src/ring-guard";

test("a key press in the first 0.8 s of the ring does not stop it", () => {
  const g = createGuard();
  g.start(1000); g.focus(1300);
  expect(g.keydown(1000 + GUARD_MS - 1, false)).toBe(false);
  expect(g.click(0)).toBe(false);
  expect(g.keydown(1000 + GUARD_MS, false)).toBe(true);
  expect(g.click(0)).toBe(true);
});

test("a key that was already down (it repeats) or began before the focus does not stop it", () => {
  const g = createGuard();
  g.start(1000);
  expect(g.keydown(3000, false)).toBe(false); // the Stop key has no focus yet
  g.focus(3500);
  expect(g.keydown(3600, true)).toBe(false); // a held key repeating
  expect(g.click(0)).toBe(false);
  expect(g.keydown(3000, false)).toBe(false); // a keydown time before the focus
});

test("a click with no good keydown (Space keyup, synthetic) is ignored; a mouse click always works", () => {
  const g = createGuard();
  g.start(1000); g.focus(1300);
  expect(g.click(0)).toBe(false);
  expect(g.click(1)).toBe(true); // mouse or touch, even in the first 0.8 s
  expect(g.keydown(2500, false)).toBe(true);
  expect(g.click(0)).toBe(true);
  expect(g.click(0)).toBe(false); // one key press, one stop
});

test("a new ring resets the guard", () => {
  const g = createGuard();
  g.start(1000); g.focus(1300);
  expect(g.keydown(2500, false)).toBe(true);
  g.start(5000); // another alarm rings
  expect(g.keydown(5100, false)).toBe(false);
});

test("the Stop key already had the focus when the ring began: keys work after 0.8 s", () => {
  const g = createGuard();
  g.start(1000, true); // no focus event follows
  expect(g.keydown(1000 + GUARD_MS - 1, false)).toBe(false);
  expect(g.keydown(1000 + GUARD_MS, false)).toBe(true);
  const h = createGuard();
  h.start(1000); // without the focus the key is refused
  expect(h.keydown(3000, false)).toBe(false);
});
