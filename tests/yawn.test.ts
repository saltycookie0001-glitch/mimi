import { expect, test } from "bun:test";
import { AFTER_MS, GAP_MS, YAWN_MS, shouldYawn, yawnMood } from "../src/yawn-util";

test("yawn only after 10 minutes away, when calm, at most every 30 minutes", () => {
  const now = 10 * GAP_MS;
  expect(shouldYawn(600, -1e9, now, true)).toBe(true);
  expect(shouldYawn(599, -1e9, now, true)).toBe(false);
  expect(shouldYawn(3000, -1e9, now, false)).toBe(false);
  expect(shouldYawn(3000, now - GAP_MS + 1, now, true)).toBe(false);
  expect(shouldYawn(3000, now - GAP_MS, now, true)).toBe(true);
});

test("mood during and after the yawn", () => {
  expect(yawnMood(1000, 999)).toBe("");
  expect(yawnMood(1000, 1000)).toBe("m-yawn");
  expect(yawnMood(1000, 1000 + YAWN_MS - 1)).toBe("m-yawn");
  expect(yawnMood(1000, 1000 + YAWN_MS)).toBe("m-happy");
  expect(yawnMood(1000, 1000 + YAWN_MS + AFTER_MS)).toBe("");
  expect(yawnMood(-1e9, 5)).toBe("");
});
