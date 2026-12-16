import { expect, test } from "bun:test";
import { batteryLevel, lowWarning } from "../src/battery";

test("battery steps and tones at the boundaries", () => {
  const want: [number, number, string][] = [
    [100, 1, "hi"], [76, 1, "hi"], [75, 0.75, "hi"], [51, 0.75, "hi"], [50, 0.5, "mid"],
    [26, 0.5, "mid"], [25, 0.25, "mid"], [21, 0.25, "mid"], [20, 0.2, "low"], [0, 0.2, "low"],
  ];
  for (const [p, frac, tone] of want) expect(batteryLevel(p)).toEqual({ frac, tone: tone as never });
});

test("low warning fires once per discharge cycle", () => {
  let armed = true;
  const step = (p: number) => { const r = lowWarning(armed, p); armed = r.armed; return r.warn; };
  expect([100, 40, 21].map(step)).toEqual([false, false, false]);
  expect(step(20)).toBe(true);   // crosses down: warn
  expect([19, 10, 20].map(step)).toEqual([false, false, false]); // no repeat
  expect([25, 30].map(step)).toEqual([false, false]); // 30 is not above 30: still disarmed
  expect(step(20)).toBe(false);
  expect(step(31)).toBe(false);  // re-armed
  expect(step(18)).toBe(true);   // second cycle warns again
});
