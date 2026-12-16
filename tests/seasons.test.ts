import { expect, test } from "bun:test";
import { monthName } from "../src/seasons-util";
import { setPref } from "../src/i18n";
import { birthdayOf, cleanBirthday, look, topDeco } from "../src/seasons-util";

const d = (y: number, m: number, day: number) => new Date(y, m - 1, day, 12);

test("season boundaries", () => {
  expect(look(d(2026, 11, 30), "").season).toBe("autumn");
  expect(look(d(2026, 12, 1), "").season).toBe("winter");
  expect(look(d(2027, 2, 28), "").season).toBe("winter");
  expect(look(d(2027, 3, 1), "").season).toBe("spring");
  expect(look(d(2027, 5, 31), "").season).toBe("spring");
  expect(look(d(2027, 6, 1), "").season).toBe("summer");
  expect(look(d(2027, 8, 31), "").season).toBe("summer");
  expect(look(d(2027, 9, 1), "").season).toBe("autumn");
});

test("birthday", () => {
  expect(look(d(2026, 7, 14), "07-14").birthday).toBe(true);
  expect(look(d(2026, 7, 15), "07-14").birthday).toBe(false);
  expect(look(d(2026, 7, 14), "").birthday).toBe(false);
  expect(look(d(2026, 7, 14), "13-40").birthday).toBe(false);
});

test("29 February is celebrated on 28 February in a common year", () => {
  expect(look(d(2027, 2, 28), "02-29").birthday).toBe(true);
  expect(look(d(2027, 3, 1), "02-29").birthday).toBe(false);
  expect(look(d(2028, 2, 28), "02-29").birthday).toBe(false);
  expect(look(d(2028, 2, 29), "02-29").birthday).toBe(true);
});

test("new year", () => {
  expect(look(d(2027, 1, 1), "").newYear).toBe(true);
  expect(look(d(2027, 1, 2), "").newYear).toBe(false);
});

test("birthday text is checked", () => {
  expect(cleanBirthday("02-29")).toBe("02-29");
  expect(cleanBirthday("02-30")).toBe("");
  expect(cleanBirthday("00-10")).toBe("");
  expect(cleanBirthday("7-4")).toBe("");
  expect(birthdayOf(0, 5)).toBe("");
  expect(birthdayOf(2, 31)).toBe("02-29");
  expect(birthdayOf(7, 4)).toBe("07-04");
});

test("the party hat wins on a birthday; summer wears shades instead of a hat", () => {
  expect(topDeco(look(d(2026, 7, 14), "07-14"))).toBe("party");
  expect(topDeco(look(d(2026, 7, 15), "07-14"))).toBe("");
  expect(topDeco(look(d(2026, 12, 15), ""))).toBe("winter");
});

test("month names follow the language", () => {
  expect(monthName(1)).toBe("Jan");
  setPref("ru");
  expect(monthName(1).startsWith("янв")).toBe(true);
  setPref("en");
});
