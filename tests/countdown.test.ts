import { expect, test } from "bun:test";
import { HOME_DAYS_AT, homeCountdown } from "../src/alarm-util";

test("the menu countdown shows hours and minutes under 100 hours", () => {
  expect(homeCountdown(0)).toEqual({ text: "00:00", days: false });
  expect(homeCountdown(65)).toEqual({ text: "01:05", days: false });
  expect(homeCountdown(99 * 60 + 59)).toEqual({ text: "99:59", days: false });
});

test("from 100 hours it shows whole days, so the LED never lies", () => {
  expect(HOME_DAYS_AT).toBe(6000);
  expect(homeCountdown(6000)).toEqual({ text: "4d", days: true }); // 100 h = 4 days and 4 h
  expect(homeCountdown(3 * 1440 + 1440 * 2)).toEqual({ text: "5d", days: true });
  expect(homeCountdown(30 * 1440)).toEqual({ text: "30d", days: true });
  expect(homeCountdown(-5).days).toBe(false);
});
