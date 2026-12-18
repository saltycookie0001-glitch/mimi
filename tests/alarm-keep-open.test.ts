import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { SNOOZE_MIN } from "../src/alarm-util";

const read = (p: string) => readFileSync(new URL(p, import.meta.url), "utf8");

test("snooze is 5 minutes and the code uses the constant", () => {
  expect(SNOOZE_MIN).toBe(5);
  expect(read("../src/alarm.ts")).toContain("minutes: SNOOZE_MIN");
});

test("gesture.ts ignores presses on alarm controls, so they never tuck or close Mimi", () => {
  const g = read("../src/gesture.ts"), html = read("../index.html");
  expect(g).toMatch(/closest\("button, input, label, \[data-keep\]/);
  for (const id of ["r-track", "alarms", "al-ev", "al-hero", "ae-h", "ae-m"]) expect(html).toMatch(new RegExp(`id="${id}"[^>]*data-keep`));
});

test("slide track and steppers stop pointerdown from reaching gesture.ts", () => {
  expect(read("../src/alarm-ring.ts")).toMatch(/pointerdown[\s\S]{0,120}stopPropagation/);
  expect(read("../src/alarm-edit.ts")).toMatch(/pointerdown[\s\S]{0,160}stopPropagation/);
});
