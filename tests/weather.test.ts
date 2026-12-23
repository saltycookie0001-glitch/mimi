import { setPref } from "../src/i18n";
import { expect, test } from "bun:test";
import { COOLDOWN_MS, icon, kindOf, rainEpisode, rainText, tip, umbrella, unitFor, validWx, type Wx } from "../src/weather-util";

test("WMO codes map to a kind", () => {
  expect([0, 1, 3, 45, 53, 63, 73, 80, 86, 95, 99].map(kindOf)).toEqual(["clear", "partly", "cloud", "fog", "rain", "rain", "snow", "rain", "snow", "thunder", "thunder"]);
  expect(kindOf(999)).toBe("thunder");
});
test("every kind has an icon, and a clear night is a moon", () => {
  for (const k of ["clear", "partly", "cloud", "fog", "rain", "snow", "thunder"] as const) expect(icon(k, true)).toContain("<svg");
  expect(icon("clear", false)).not.toBe(icon("clear", true));
});
test("rain text and notice fit the 46 characters of a notice", () => {
  expect(rainText(40)).toBe("Rain in about 40 min");
  expect(rainText(2)).toBe("Rain is about to start");
  for (const m of [0, 4, 5, 40, 120]) expect(umbrella(m).length).toBeLessThanOrEqual(46);
});
test("one rain notice per episode and per 3 hours", () => {
  let s = { inRain: false, lastAt: 0 };
  const t0 = 10 * COOLDOWN_MS;
  let r = rainEpisode(s, 40, t0);
  expect(r.notify).toBe(true);
  s = r.next;
  expect(rainEpisode(s, 30, t0 + 60000).notify).toBe(false); // same episode
  s = rainEpisode(s, null, t0 + 120000).next; // dry again
  r = rainEpisode(s, 50, t0 + 600000);
  expect(r.notify).toBe(false); // new episode but inside 3 hours
  s = rainEpisode(r.next, null, t0 + 700000).next;
  expect(rainEpisode(s, 50, t0 + COOLDOWN_MS + 1).notify).toBe(true);
});
test("unit follows the region", () => {
  expect(unitFor("en-US")).toBe("f");
  expect(unitFor("en_us")).toBe("f");
  expect(unitFor("en-GB")).toBe("c");
  expect(unitFor("ru")).toBe("c");
  expect(unitFor("")).toBe("c");
});
test("tooltip is plain text with the place and the rain hint", () => {
  const w: Wx = { temp: 14, feels: 12, code: 3, is_day: true, rain_in_min: 40, unit: "c", name: "Tbilisi" };
  expect(tip(w)).toBe("Cloudy, 14 °C, feels 12 ° in Tbilisi. Rain in about 40 min");
  expect(tip({ ...w, rain_in_min: null, unit: "f" })).toBe("Cloudy, 14 °F, feels 12 ° in Tbilisi");
});

test("rain text in Russian fits a notice", () => {
  setPref("ru");
  try {
    expect(rainText(40)).toBe("Дождь примерно через 40 мин");
    for (const m of [0, 4, 5, 40, 120]) expect(umbrella(m).length).toBeLessThanOrEqual(46);
  } finally { setPref("en"); }
});

test("an empty or half-filled weather object is not shown", () => {
  expect(validWx({})).toBe(false);
  expect(validWx(null)).toBe(false);
  expect(validWx({ temp: 5, feels: 3 })).toBe(false);
  expect(validWx({ temp: 5, feels: 3, code: 0, is_day: true, rain_in_min: null, unit: "c", name: "x" })).toBe(true);
});
