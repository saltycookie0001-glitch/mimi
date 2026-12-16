import { expect, test } from "bun:test";
import { count, flashDue, make, step } from "../src/fx-util";

const seq = (...v: number[]) => { let i = 0; return () => v[i++ % v.length]; };

test("particle count follows the island area with caps", () => {
  expect(count("", 400, 200)).toBe(0);
  expect(count("rain", 132, 40)).toBe(9);
  expect(count("rain", 450, 200)).toBe(28);
  expect(count("snow", 450, 200)).toBe(24);
  expect(count("rain", 20, 10)).toBe(6);
  expect(count("confetti", 132, 40)).toBe(60);
});

test("rain falls and re-enters from the top; positions wrap sideways", () => {
  const p = { x: 5, y: 38, vx: -50, vy: 200, r: 6, c: 0, a: 0 };
  const n = step(p, 0.05, "rain", 132, 40, seq(0.5))!;
  expect(n.y).toBeGreaterThan(38);
  const gone = step({ ...p, y: 60 }, 0.05, "rain", 132, 40, seq(0.5))!;
  expect(gone.y).toBeLessThanOrEqual(0);
  const wrap = step({ ...p, x: -7.9, y: 10, vx: -200 }, 0.1, "rain", 132, 40, seq(0.5))!;
  expect(wrap.x).toBeGreaterThan(100);
});

test("confetti is removed at the bottom; a long frame is capped", () => {
  const p = make("confetti", 132, 40, false, seq(0.3));
  expect(step({ ...p, y: 60 }, 0.03, "confetti", 132, 40, seq(0.3))).toBeNull();
  const a = step({ ...p, y: 0, vy: 100 }, 5, "confetti", 132, 40, seq(0.3))!;
  expect(a.y).toBeLessThan(11); // dt is capped at 0.1 s
});

test("thunder flashes at most once per 20 s", () => {
  expect(flashDue(30000, 0, 0.005)).toBe(true);
  expect(flashDue(30000, 0, 0.5)).toBe(false);
  expect(flashDue(19999, 0, 0)).toBe(false);
  expect(flashDue(25000, 10000, 0)).toBe(false);
});
