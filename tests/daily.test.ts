import { expect, test } from "bun:test";
import { setPref } from "../src/i18n";
import { clip, fmtDuration, greetingLine, hello, recapLine, tileLine, NOTICE_MAX } from "../src/daily-text";

const top = (title: string) => ({ title, artist: "A", secs: 100 });

test("durations", () => {
  expect(fmtDuration(0)).toBe("<1 min");
  expect(fmtDuration(59)).toBe("<1 min");
  expect(fmtDuration(60)).toBe("1 min");
  expect(fmtDuration(42 * 60 + 5)).toBe("42 min");
  expect(fmtDuration(3600)).toBe("1 h");
  expect(fmtDuration(72 * 60)).toBe("1 h 12 min");
});

test("hello by hour", () => {
  expect(hello(5)).toBe("Good morning!");
  expect(hello(11)).toBe("Good morning!");
  expect(hello(12)).toBe("Good afternoon!");
  expect(hello(16)).toBe("Good afternoon!");
  expect(hello(17)).toBe("Good evening!");
  expect(hello(21)).toBe("Good evening!");
  for (const h of [22, 23, 0, 3, 4]) expect(hello(h)).toBe("Hi, late one!");
});

test("lines fit the notice", () => {
  expect(greetingLine(9, null)).toBe("Good morning!");
  expect(greetingLine(9, top("Song"))).toBe("Good morning! ♪ Song");
  const long = "A very very long song title that goes on and on";
  for (const h of [3, 9, 14, 19]) expect([...greetingLine(h, top(long))].length).toBeLessThanOrEqual(NOTICE_MAX);
  expect(greetingLine(9, top(long))).toContain("…");
  expect(recapLine(4320, top("Song"))).toBe("Today: 1 h 12 min · Top: Song");
  expect([...recapLine(4320, top(long))].length).toBeLessThanOrEqual(NOTICE_MAX);
  expect(recapLine(700, null)).toBe("Today: 11 min");
});

test("clip counts letters", () => {
  expect(clip("héllo wörld", 20)).toBe("héllo wörld");
  expect([...clip("😀".repeat(30), 10)].length).toBe(10);
  expect(clip("a  b\n c", 20)).toBe("a b c");
});

test("tile text", () => {
  expect(tileLine(59)).toBe("");
  expect(tileLine(3600 + 12 * 60)).toBe("today 1 h 12 min");
});

test("Russian words and lengths", () => {
  setPref("ru");
  expect(fmtDuration(72 * 60)).toBe("1 ч 12 мин");
  expect(hello(9)).toBe("Доброе утро!");
  expect([...recapLine(4320, top("A very very long song title that goes on and on"))].length).toBeLessThanOrEqual(NOTICE_MAX);
  setPref("en");
});
