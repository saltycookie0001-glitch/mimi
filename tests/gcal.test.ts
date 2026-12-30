import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { LENGTHS, MAX_DAY, TITLE_MAX, bump, buttonKey, defaultWhen, newEventId, payload, startMs, stateKey } from "../src/gcal-util";

const at = (h: number, m: number) => new Date(2027, 0, 15, h, m);

test("the default start is 30 minutes ahead on a 5-minute mark", () => {
  expect(defaultWhen(at(10, 2))).toEqual({ day: 0, mins: 10 * 60 + 35 });
  expect(defaultWhen(at(23, 50))).toEqual({ day: 1, mins: 20 });
});

test("steps roll over and stay in range", () => {
  expect(bump({ day: 0, mins: 23 * 60 + 55 }, "m", 1)).toEqual({ day: 1, mins: 0 });
  expect(bump({ day: 1, mins: 0 }, "h", -1)).toEqual({ day: 0, mins: 23 * 60 });
  expect(bump({ day: 0, mins: 0 }, "h", -1)).toEqual({ day: 0, mins: 0 }); // not before today
  expect(bump({ day: 0, mins: 100 }, "d", -1).day).toBe(0);
  expect(bump({ day: MAX_DAY, mins: 1439 }, "m", 1)).toEqual({ day: MAX_DAY, mins: 1439 });
});

test("the start is local wall-clock time of that day", () => {
  const now = at(9, 0);
  expect(startMs({ day: 2, mins: 14 * 60 + 30 }, now)).toBe(new Date(2027, 0, 17, 14, 30).getTime());
});

test("the payload matches what Rust takes", () => {
  const p = payload("  Standup  ", { day: 0, mins: 600 }, 30, true, "mimif00", at(9, 0));
  expect(p).toMatchObject({ title: "Standup", minutes: 30, meet: true });
  expect(p.startMs).toBe(new Date(2027, 0, 15, 10, 0).getTime());
  expect(payload("x".repeat(500), { day: 0, mins: 0 }, 15, false, "mimif00").title.length).toBe(TITLE_MAX);
  expect(Object.keys(p).sort()).toEqual(["id", "meet", "minutes", "startMs", "title", "tz"]);
});

test("a second Save sends the same event id; a confirmed save and a fresh form get a new one", () => {
  const a = newEventId();
  expect(a).toMatch(/^mimif[0-9a-f]{32}$/);
  expect(newEventId()).not.toBe(a);
  const s = readFileSync(new URL("../src/gcal.ts", import.meta.url), "utf8");
  expect(s).toMatch(/payload\(name, when, len, meetSw\.checked, eventId\) \}\);\s*eventId = newEventId\(\);/); // only after the answer
  expect(s).toMatch(/function reset\(\) \{[^}]*eventId = newEventId\(\);/);
  expect([...s.matchAll(/eventId = newEventId\(\)/g)].length).toBe(3); // start, reset, confirmed save: not in the catch
});

test("state words", () => {
  expect(stateKey("off")).toBe("set.not_connected");
  expect(stateKey("on")).toBe("set.connected");
  expect(stateKey("expired")).toBe("gc.log_in_again");
  expect(buttonKey("on")).toBe("set.disconnect");
  expect(buttonKey("expired")).toBe("alarm.connect");
});

test("index.html has one chip for each length", () => {
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  const chips = [...html.matchAll(/id="gc-len"[^>]*>(.*?)<\/div>/g)][0][1].matchAll(/data-min="(\d+)"/g);
  expect([...chips].map((m) => Number(m[1]))).toEqual(LENGTHS);
});
