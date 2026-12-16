import { expect, test } from "bun:test";
import { setPref } from "../src/i18n";
import { fmtLeft, lenOr, progress, starsText, streakText } from "../src/focus-util";

test("time left", () => {
  expect(fmtLeft(25 * 60_000)).toBe("25m");
  expect(fmtLeft(60_001)).toBe("2m");
  expect(fmtLeft(60_000)).toBe("1m");
  expect(fmtLeft(59_100)).toBe("1m");
  expect(fmtLeft(59_000)).toBe("59s");
  expect(fmtLeft(42_000)).toBe("42s");
  expect(fmtLeft(-5)).toBe("0s");
});

test("stars", () => {
  expect(starsText(0)).toBe("");
  expect(starsText(3)).toBe("⭐⭐⭐");
  expect(starsText(5)).toBe("⭐⭐⭐⭐⭐");
  expect(starsText(6)).toBe("⭐ x6");
});

test("progress and length", () => {
  expect(progress(2000, 1, 0)).toBeCloseTo(0.9667, 3);
  expect(progress(60_000, 1, 0)).toBe(0);
  expect(progress(60_000, 1, 60_000)).toBe(1);
  expect(progress(60_000, 1, 90_000)).toBe(1);
  expect(progress(1, 0, 0)).toBe(0);
  expect(lenOr("45")).toBe(45);
  expect(lenOr("7")).toBe(25);
  expect(lenOr("")).toBe(25);
});

test("streak text", () => {
  expect(streakText(0, 0)).toBe("No streak yet");
  expect(streakText(1, 1)).toBe("1 day in a row");
  expect(streakText(7, 9)).toBe("7 days in a row · best 9");
  expect(streakText(0, 4)).toBe("No streak now · best 4");
});

test("release notes stay short enough for a notice", () => {
  expect(("Time for a break! " + starsText(6)).length).toBeLessThan(46);
});

test("Russian plurals of the streak", () => {
  setPref("ru");
  expect(streakText(1, 1)).toBe("1 день подряд");
  expect(streakText(3, 3)).toBe("3 дня подряд");
  expect(streakText(5, 5)).toBe("5 дней подряд");
  expect(streakText(21, 30)).toBe("21 день подряд · рекорд 30");
  setPref("en");
});
