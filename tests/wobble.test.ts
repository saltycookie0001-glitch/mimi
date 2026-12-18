import { expect, test } from "bun:test";
import { shouldWobble, isExpanded } from "../src/wobble-util";
import { SIZE, type Mode } from "../src/consts";

test("no wobble when either side is a full panel", () => {
  for (const m of ["home", "settings", "alarms", "shelf", "card", "spotify", "ask", "convert"] as Mode[]) {
    expect(shouldWobble("idle", m)).toBe(false);
    expect(shouldWobble(m, "idle")).toBe(false);
    expect(shouldWobble("mini", m)).toBe(false);
  }
  expect(shouldWobble("home", "settings")).toBe(false);
});

test("small changes still wobble", () => {
  expect(shouldWobble("idle", "mini")).toBe(true);
  expect(shouldWobble("mini", "idle")).toBe(true);
  expect(shouldWobble("idle", "notice")).toBe(true);
  expect(shouldWobble("notice", "idle")).toBe(true);
  expect(shouldWobble("idle", "gulp")).toBe(true);
});

test("no wobble for idle<->sleep or tucked", () => {
  expect(shouldWobble("idle", "sleep")).toBe(false);
  expect(shouldWobble("sleep", "idle")).toBe(false);
  expect(shouldWobble("idle", "tucked")).toBe(false);
  expect(shouldWobble("tucked", "idle")).toBe(false);
});

test("expanded modes are the tall ones", () => {
  for (const m of Object.keys(SIZE) as Mode[]) if (SIZE[m].h >= 96 && m !== "gulp") expect(isExpanded(m)).toBe(true);
  expect(isExpanded("idle")).toBe(false);
  expect(isExpanded("notice")).toBe(false);
});
