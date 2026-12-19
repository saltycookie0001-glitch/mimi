import { expect, test } from "bun:test";
import { shouldTuck, shouldTuckOnRelease, TUCK_MIN_MS } from "../src/tuck-rule";

test("a click or small drift near the top edge never tucks", () => {
  expect(shouldTuck(2, 2)).toBe(false); // click at y=2, no move
  expect(shouldTuck(8, 5)).toBe(false);
  expect(shouldTuck(6, 3)).toBe(false); // 3 px up drift
  expect(shouldTuck(14, 2)).toBe(false); // 12 px, still jitter
  expect(shouldTuck(25, 2)).toBe(false); // 23 px
});

test("a deliberate drag up to the top edge tucks", () => {
  expect(shouldTuck(40, 2)).toBe(true);
  expect(shouldTuck(28, 4)).toBe(true);
  expect(shouldTuck(40, 20)).toBe(false); // moved up but not at the edge
  expect(shouldTuck(2, 40)).toBe(false); // downward
});

const press = { id: 1, y: 38, t: 1000 };
const up = (o: Partial<{ id: number; y: number; t: number; primary: boolean }> = {}) => ({ id: 1, y: 2, t: 1200, primary: true, ...o });

test("the tuck is decided at the release: same pointer, primary, held, at the edge", () => {
  expect(shouldTuckOnRelease(press, up())).toBe(true); // deliberate drag 38 -> 2
  expect(shouldTuckOnRelease(null, up())).toBe(false); // no press on Mimi
  expect(shouldTuckOnRelease(press, up({ id: 2 }))).toBe(false); // another pointer
  expect(shouldTuckOnRelease(press, up({ primary: false }))).toBe(false);
  expect(shouldTuckOnRelease(press, up({ t: 1000 + TUCK_MIN_MS - 1 }))).toBe(false); // a glitch, not a drag
  expect(shouldTuckOnRelease(press, up({ y: 20 }))).toBe(false); // released away from the edge
});

test("clicks with jitter never tuck at any top row", () => {
  for (let y = 0; y <= 40; y++) {
    for (const j of [-3, -2, -1, 0, 1, 2, 3]) {
      expect(shouldTuckOnRelease({ id: 1, y, t: 0 }, { id: 1, y: Math.max(0, y + j), t: 120, primary: true })).toBe(false);
    }
  }
});
