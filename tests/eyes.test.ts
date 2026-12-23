import { expect, test } from "bun:test";
import { FAMILY, gaugeFill, looksUp, meterPair, pickEyeJob, snapAccent, squints, timerScale, volHeight, type JobIn } from "../src/eyes-util";

const base: JobIn = { mode: "idle", strip: null, musicPlaying: false, focusRunning: false, progress: null };
const job = (o: Partial<JobIn>) => pickEyeJob({ ...base, ...o });

test("jobs follow the strip kind", () => {
  expect(job({ mode: "mini", strip: "music" })).toBe("meter");
  expect(job({ mode: "mini", strip: "alarm" })).toBe("gauge");
  expect(job({ mode: "mini", strip: "timer" })).toBe("timer");
  expect(job({ mode: "mini", strip: "volume" })).toBe("volume");
});
test("panels: music card meters, alarm panel gauge, focus shrinks, progress ring", () => {
  expect(job({ mode: "card", musicPlaying: true })).toBe("meter");
  expect(job({ mode: "card", musicPlaying: false })).toBeNull();
  expect(job({ mode: "alarms" })).toBe("gauge");
  expect(job({ mode: "home", focusRunning: true })).toBe("timer");
  expect(job({ mode: "home", progress: 0.4 })).toBe("ring");
  expect(job({ mode: "home", progress: 0 })).toBe("ring");
});
test("ring and tucked never get a job; plain idle keeps its mood", () => {
  expect(job({ mode: "ring", strip: "music", progress: 0.5, focusRunning: true })).toBeNull();
  expect(job({ mode: "tucked", musicPlaying: true })).toBeNull();
  expect(job({})).toBeNull();
});
test("gauge fills from the soon stage to the ring", () => {
  expect(gaugeFill(10 * 60_000)).toBe(0);
  expect(gaugeFill(5 * 60_000)).toBeCloseTo(0.5);
  expect(gaugeFill(0)).toBe(1);
  expect(gaugeFill(-5)).toBe(1);
  expect(gaugeFill(3 * 3600_000)).toBe(0);
});
test("timer eyes shrink to 55 %", () => {
  expect(timerScale(0)).toBe(1);
  expect(timerScale(1)).toBeCloseTo(0.55);
  expect(timerScale(2)).toBeCloseTo(0.55);
});
test("volume height and squint", () => {
  expect(volHeight(0)).toBeCloseTo(0.2);
  expect(volHeight(1)).toBe(1);
  expect(squints(0.89)).toBe(false);
  expect(squints(0.9)).toBe(true);
});
test("look up only in the last 30 s", () => {
  expect(looksUp(30_000)).toBe(true);
  expect(looksUp(30_001)).toBe(false);
  expect(looksUp(0)).toBe(false);
});
test("meter pair is clamped and the right eye lags", () => {
  expect(meterPair(1.4, 0)[0]).toBe(1);
  const [l, r] = meterPair(1, 0);
  expect(l).toBe(1);
  expect(r).toBeCloseTo(0.55);
});
test("album colours snap to mint, coral or amber", () => {
  expect(snapAccent("#1DB954")).toBe(FAMILY.mint); // green
  expect(snapAccent("#2AA8A0")).toBe(FAMILY.mint); // teal
  expect(snapAccent("#E0568A")).toBe(FAMILY.coral); // pink
  expect(snapAccent("#D9381E")).toBe(FAMILY.coral); // red
  expect(snapAccent("#F2B01E")).toBe(FAMILY.amber); // yellow
  expect(snapAccent("#B9A24A")).toBe(FAMILY.amber);
  expect(snapAccent("#3A5BD9")).toBe(FAMILY.mint); // blue: nearer to mint (160) than coral (14)
  expect(snapAccent("hsl(140 60% 66%)")).toBe(FAMILY.mint); // music.ts format
  expect(snapAccent("hsl(330 60% 66%)")).toBe(FAMILY.coral);
  expect(snapAccent("hsl(50 70% 66%)")).toBe(FAMILY.amber);
  expect(snapAccent("#808080")).toBe(FAMILY.coral); // grey
  expect(snapAccent(null)).toBe(FAMILY.coral);
});
