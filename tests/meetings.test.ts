import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { LIST_BASE, MAX_ROWS, ROW_H, clockText, daysAhead, dayText, listHeight } from "../src/meetings-util";
import { en } from "../src/i18n/en";
import { ru } from "../src/i18n/ru";

test("the list height grows with the rows and stops at the maximum", () => {
  expect(listHeight(0)).toBe(LIST_BASE + ROW_H); // the empty text needs one row
  expect(listHeight(2)).toBe(LIST_BASE + 2 * ROW_H);
  expect(listHeight(50)).toBe(LIST_BASE + MAX_ROWS * ROW_H);
});

test("days ahead are calendar days, not 24 h blocks", () => {
  const now = new Date(2027, 0, 15, 23, 30);
  expect(daysAhead(new Date(2027, 0, 15, 8, 0).getTime(), now)).toBe(0);
  expect(daysAhead(new Date(2027, 0, 16, 0, 5).getTime(), now)).toBe(1); // 35 minutes later, but tomorrow
  expect(daysAhead(new Date(2027, 0, 17, 12, 0).getTime(), now)).toBe(2);
  expect(daysAhead(new Date(2027, 0, 15, 22, 45).getTime(), now)).toBe(0); // running now
});

test("the start text has a clock and a day word", () => {
  const now = new Date(2027, 0, 15, 9, 0);
  expect(clockText(new Date(2027, 0, 15, 14, 5).getTime())).toMatch(/\d{1,2}:05/);
  expect(dayText(new Date(2027, 0, 15, 14, 5).getTime(), now)).toBe("Today");
  expect(dayText(new Date(2027, 0, 16, 14, 5).getTime(), now)).toBe("Tomorrow");
});

test("words exist in both languages and the panel has its ids", () => {
  for (const k of ["gc.meetings", "gc.join", "gc.no_meetings"] as const) { expect(en[k]).toBeTruthy(); expect(ru[k]).toBeTruthy(); }
  expect(en["gc.no_meetings"]).toBe("No meetings in the next 2 days");
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  for (const id of ["gc-meetings", "gc-list", "gc-rows", "gc-lback", "gc-lmsg"]) expect(html).toContain(`id="${id}"`);
});
