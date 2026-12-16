import { expect, test } from "bun:test";
import { lateNight, pcMood, pcTip, type Pc } from "../src/pcmood-util";

const at = (h: number, m = 0) => new Date(2026, 11, 16, h, m);
const calm: Pc = { cpu: 10, ram: 40, strained: false, tired: false };

test("late night runs from 00:00 to 04:59", () => {
  expect(lateNight(at(0))).toBe(true);
  expect(lateNight(at(4, 59))).toBe(true);
  expect(lateNight(at(5))).toBe(false);
  expect(lateNight(at(23, 59))).toBe(false);
});

test("busy beats full RAM beats late", () => {
  const both: Pc = { cpu: 95, ram: 95, strained: true, tired: true };
  expect(pcMood("idle", both, at(2))).toBe("m-strained");
  expect(pcMood("idle", { ...both, strained: false }, at(2))).toBe("m-tired");
  expect(pcMood("idle", calm, at(2))).toBe("m-sleepy");
  expect(pcMood("idle", calm, at(14))).toBe("");
  expect(pcMood("idle", null, at(14))).toBe("");
});

test("only calm modes change the face", () => {
  const busy: Pc = { cpu: 95, ram: 40, strained: true, tired: false };
  for (const m of ["idle", "sleep", "home", "mini"]) expect(pcMood(m, busy, at(12))).toBe("m-strained");
  for (const m of ["ring", "notice", "alarms", "convert", "ask", "shelf", "card", "tucked"]) expect(pcMood(m, busy, at(2))).toBe("");
});

test("the hover text names the reason", () => {
  expect(pcTip("m-strained", { cpu: 92, ram: 1, strained: true, tired: false })).toBe("Busy PC: CPU 92%");
  expect(pcTip("m-tired", { cpu: 1, ram: 93, strained: false, tired: true })).toBe("RAM 93% used");
  expect(pcTip("m-sleepy", null)).toBe("It is late. Go to bed?");
  expect(pcTip("", null)).toBe("");
});
