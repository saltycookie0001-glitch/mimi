import { expect, test } from "bun:test";
import { LONG_VERSION, MAX_TOTAL, fallback, noteText, notes } from "../src/whatsnew-notes";
import { setPref } from "../src/i18n";

test("noteText uses the release line or the fallback", () => {
  expect(noteText("0.2.7", { "0.2.7": "Hi" })).toBe("Updated to 0.2.7: Hi");
  expect(noteText("9.9.9", {})).toBe(`Updated to 9.9.9: ${fallback()}`);
});
test("every release line fits the notice (even with a long version number), in every language", () => {
  for (const lang of ["en", "ru", "az"] as const) {
    setPref(lang);
    for (const [v, line] of Object.entries(notes())) {
      expect(/^\d+\.\d+\.\d+$/.test(v)).toBe(true);
      expect(noteText(LONG_VERSION, { [LONG_VERSION]: line }).length).toBeLessThanOrEqual(MAX_TOTAL);
    }
    expect(noteText(LONG_VERSION, {}).length).toBeLessThanOrEqual(MAX_TOTAL);
  }
  setPref("en");
});
