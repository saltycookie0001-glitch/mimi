import { expect, test } from "bun:test";
import { tips, nextStep } from "../src/tour-util";
import { setPref } from "../src/i18n";

test("nextStep walks the tips and ends with null", () => {
  expect(nextStep(0, 3)).toBe(1);
  expect(nextStep(1, 3)).toBe(2);
  expect(nextStep(2, 3)).toBeNull();
});
test("every tip fits two lines of the card (70 characters), in every language", () => {
  for (const lang of ["en", "ru", "az"] as const) {
    setPref(lang);
    expect(tips().length).toBe(3);
    for (const t of tips()) expect(t.length).toBeLessThanOrEqual(70);
  }
  setPref("en");
});
