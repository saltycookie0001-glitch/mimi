import { expect, test } from "bun:test";
import { DEFAULT_EYE, EYE_COLORS, contrast, eyeId, forced } from "../src/eyecolor-table";

test("six colours, mint first and the default", () => {
  expect(EYE_COLORS.length).toBe(6);
  expect(EYE_COLORS[0].id).toBe(DEFAULT_EYE);
  expect(new Set(EYE_COLORS.map((c) => c.id)).size).toBe(6);
  expect(new Set(EYE_COLORS.map((c) => c.hex)).size).toBe(6);
  for (const c of EYE_COLORS) expect(c.hex).toMatch(/^#[0-9A-F]{6}$/);
});

test("every colour reads well on the island", () => {
  for (const c of EYE_COLORS) expect(contrast(c.hex, "#141118")).toBeGreaterThanOrEqual(4.5);
  expect(contrast("#000000", "#ffffff")).toBeCloseTo(21, 0);
});

test("saved values", () => {
  expect(eyeId("rose")).toBe("rose");
  expect(eyeId("hot-pink")).toBe(DEFAULT_EYE);
  expect(eyeId("")).toBe(DEFAULT_EYE);
  expect(forced("mint")).toBeNull();
  expect(forced("nonsense")).toBeNull();
  expect(forced("sky")).toBe("#8FB8FF");
});
