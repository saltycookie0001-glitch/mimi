import { expect, test } from "bun:test";
import { setPref } from "../src/i18n";
import { BREAK_SECS, breakText } from "../src/break-text";

test("breakText counts down and never goes below 0", () => {
  expect(breakText(BREAK_SECS)).toContain("20 s");
  expect(breakText(1)).toContain("1 s");
  expect(breakText(-3)).toContain("0 s");
});

test("breakText in Russian", () => {
  setPref("ru");
  expect(breakText(5)).toContain("5 с");
  setPref("en");
});
