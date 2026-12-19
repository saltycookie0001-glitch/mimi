import { expect, test } from "bun:test";
import * as press from "../src/press";

test("a press blocks the hover switch until the release", () => {
  expect(press.held(0)).toBe(false);
  press.down(100);
  expect(press.held(150)).toBe(true);
  press.up();
  expect(press.held(160)).toBe(false);
});

test("a release that never arrives expires", () => {
  press.down(1000);
  expect(press.held(1000 + press.MAX_HOLD_MS - 1)).toBe(true);
  expect(press.held(1000 + press.MAX_HOLD_MS)).toBe(false);
  press.up();
});
