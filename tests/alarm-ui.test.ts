import { expect, test } from "bun:test";
import { ALL_DAYS, CIRCLE_ORDER, countdown, dayChip, daysOfKind, duration, holdProgress, kindOf, laterOf, pickNext, ringsIn, slideDone, stepMins, targetAt, toggleDay, whenText, type Alarm } from "../src/alarm-util";
import { setPref } from "../src/i18n";

const al = (id: string, at: number, extra: Partial<Alarm> = {}): Alarm => ({ id, label: id, at, days: [], source: "manual", stage: 0, ...extra });
const now = new Date(2026, 11, 17, 10, 0, 0); // Thursday

test("next alarm: earliest one that is on and not ringing", () => {
  const list = [al("c", 300), al("off", 100, { off: true }), al("ring", 50, { stage: 3 }), al("a", 200), al("b", 250)];
  expect(pickNext(list)?.id).toBe("a");
  expect(pickNext([al("x", 1, { off: true })])).toBeUndefined();
  expect(laterOf(list, pickNext(list)).map((a) => a.id)).toEqual(["ring", "b", "c", "off"]);
});

test("countdown text", () => {
  setPref("en");
  expect(duration(48)).toBe("48 min");
  expect(duration(60)).toBe("1 h");
  expect(duration(125)).toBe("2 h 5 min");
  expect(duration(1440 + 180)).toBe("1 d 3 h");
  expect(countdown(48)).toBe("in 48 min");
  expect(countdown(0)).toBe("in less than a minute");
  expect(ringsIn(48)).toBe("Rings in 48 min");
  try { setPref("ru"); expect(countdown(48)).toBe("через 48 мин"); } finally { setPref("en"); }
});

test("day mask and chips", () => {
  expect(kindOf([])).toBe("once");
  expect(kindOf(ALL_DAYS)).toBe("daily");
  expect(kindOf([5, 4, 3, 2, 1])).toBe("weekdays");
  expect(kindOf([1, 3])).toBe("custom");
  expect(daysOfKind("weekdays")).toEqual([1, 2, 3, 4, 5]);
  expect(daysOfKind("once")).toEqual([]);
  expect(toggleDay([1, 3], 2)).toEqual([1, 2, 3]);
  expect(toggleDay([1, 2, 3], 2)).toEqual([1, 3]);
  expect(CIRCLE_ORDER.map(dayChip).join("")).toBe("MTWTFSS");
  expect(whenText({ days: [3, 1], at: 0 })).toBe("Mon, Wed");
  expect(whenText({ days: [], at: now.getTime() + 3600000 }, now)).toBe("Today");
  try { setPref("ru"); expect(CIRCLE_ORDER.map(dayChip).join(" ")).toBe("Пн Вт Ср Чт Пт Сб Вс"); } finally { setPref("en"); }
});

test("target time: one-off and repeat", () => {
  expect(new Date(targetAt(11 * 60, 0, [], now)).getDate()).toBe(17);
  expect(new Date(targetAt(11 * 60, 2, [], now)).getDate()).toBe(19);
  expect(targetAt(9 * 60, 0, [], now)).toBeLessThan(now.getTime()); // passed: the form says so
  const wd = new Date(targetAt(9 * 60, 0, [1, 2, 3, 4, 5], now)); // 09:00 already passed Thursday -> Friday
  expect([wd.getDate(), wd.getHours()]).toEqual([18, 9]);
  expect(new Date(targetAt(11 * 60, 0, [4], now)).getDate()).toBe(17); // Thursday 11:00 is still ahead
  expect(stepMins(0, -1)).toBe(1439);
  expect(stepMins(1439, 1)).toBe(0);
  expect(stepMins(30, 60)).toBe(90);
});

test("a one-off date counts from the day the form opened, not from today", () => {
  const opened = new Date(2026, 11, 17); // form opened on the 17th; now it is already the 18th
  const later = new Date(2026, 11, 18, 0, 30);
  expect(new Date(targetAt(8 * 60, 1, [], opened)).getDate()).toBe(18);
  expect(new Date(targetAt(8 * 60, 1, [], later)).getDate()).toBe(19); // what the old code would have given
});

test("slide threshold and hold progress", () => {
  expect(slideDone(84, 100)).toBe(false);
  expect(slideDone(85, 100)).toBe(true);
  expect(slideDone(10, 0)).toBe(false);
  expect(holdProgress(500)).toBe(0.5);
  expect(holdProgress(5000)).toBe(1);
  expect(holdProgress(-5)).toBe(0);
});
