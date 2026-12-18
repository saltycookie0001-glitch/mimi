import { expect, test } from "bun:test";
import { shouldTuck } from "../src/tuck-rule";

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
